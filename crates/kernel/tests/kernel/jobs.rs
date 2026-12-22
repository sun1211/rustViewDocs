//! I9 and "latest wins" (ARCHITECTURE §7.2, §20).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Instant;

use vd_contracts::Origin;
use vd_kernel::{CommandRequest, JobEnv, JobKey, JobSpec, Kernel, KernelParts, Pool, Progress};
use vd_platform::LogLevel;
use vd_platform::fake::FakePlatform;
use vd_test_support::kernel::FakeEngine;

use crate::common::{Done, NoteFeature, Notes, WAIT, job, kernel, notes, script, settle};

/// A job that says when it runs and then waits; returns the job, "it runs" and the button that lets it end.
fn held(key: Option<&str>, pool: Pool, name: &'static str) -> (CommandRequest, mpsc::Receiver<()>, mpsc::Sender<()>) {
    // Two channels: one tells the test that the job runs, the other lets it end
    let (started, starts) = mpsc::channel();
    let (open, gate) = mpsc::channel::<()>();
    let gate = Arc::new(Mutex::new(gate));
    // Its text tells whether it was cancelled meanwhile
    let request = job(key, pool, move |env| {
        started.send(()).unwrap();
        gate.lock().unwrap().recv_timeout(WAIT).unwrap();
        format!("{name} cancelled={}", env.cancel.is_cancelled())
    });
    (request, starts, open)
}

#[test]
fn i9_a_thousand_queued_jobs_with_one_key_run_once_with_the_last_input() {
    // Counts how many of them ever start
    let runs = Arc::new(AtomicUsize::new(0));
    let mut k = kernel();
    let counter = runs.clone();
    // All asked for by one command
    k.run(script(move |ctx| {
        for n in 0..1000 {
            // Each job knows its number
            let counter = counter.clone();
            let run = Box::new(move |_: &JobEnv<'_>| {
                counter.fetch_add(1, Ordering::SeqCst);
                CommandRequest::of::<Done>(format!("job {n}"))
            });
            ctx.start_job(JobSpec { pool: Pool::Io, key: Some(JobKey("render/1/0".into())), name: "test", run });
        }
        Ok(())
    }))
    .unwrap();
    assert_eq!((runs.load(Ordering::SeqCst), notes(&k)), (1, vec!["job 999".to_owned()]));
}

#[test]
fn i9_a_thousand_commands_that_ask_for_one_key_behind_a_busy_pool_run_one_job() {
    let mut k = kernel();
    // Both Cpu threads are held, so everything after them has to wait
    let (first, first_runs, open_first) = held(None, Pool::Cpu, "a");
    let (second, second_runs, open_second) = held(None, Pool::Cpu, "b");
    k.kernel.dispatch(first, Origin::Ui).unwrap();
    k.kernel.dispatch(second, Origin::Ui).unwrap();
    first_runs.recv_timeout(WAIT).unwrap();
    second_runs.recv_timeout(WAIT).unwrap();
    let runs = Arc::new(AtomicUsize::new(0));
    // Each command replaces the job of the one before
    for n in 0..1000 {
        let runs = runs.clone();
        let request = job(Some("find/1"), Pool::Cpu, move |_| {
            runs.fetch_add(1, Ordering::SeqCst);
            format!("find {n}")
        });
        k.kernel.dispatch(request, Origin::Ui).unwrap();
    }
    // The pool is free again and finds one live job
    open_first.send(()).unwrap();
    open_second.send(()).unwrap();
    k.settle().unwrap();
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    assert_eq!(notes(&k).iter().filter(|note| note.starts_with("find")).collect::<Vec<_>>(), ["find 999"]);
}

#[test]
fn i9_a_running_job_that_is_replaced_is_cancelled_and_its_completion_is_dropped() {
    let mut k = kernel();
    // The old one is certainly running, so it cannot just be skipped
    let (old, old_runs, open_old) = held(Some("render/1/0"), Pool::Io, "old");
    k.kernel.dispatch(old, Origin::Ui).unwrap();
    old_runs.recv_timeout(WAIT).unwrap();
    // The new one finishes first, and only then may the old one end
    k.kernel.dispatch(job(Some("render/1/0"), Pool::Io, |_| "new".into()), Origin::Ui).unwrap();
    let start = Instant::now();
    while notes(&k).is_empty() && start.elapsed() < WAIT {
        k.kernel.pump();
    }
    open_old.send(()).unwrap();
    k.settle().unwrap();
    assert_eq!(notes(&k), ["new"]);
}

#[test]
fn i9_a_completion_that_already_waits_is_dropped_when_a_newer_job_starts() {
    // A kernel whose wake-up tells the test that mail arrived; nothing pumps it meanwhile
    let (rang, rings) = mpsc::channel();
    let mut kernel = Kernel::new(KernelParts {
        platform: FakePlatform::default().platform(),
        engine: Arc::new(FakeEngine::default()),
        features: vec![Box::new(NoteFeature)],
        wake: Arc::new(move || rang.send(()).unwrap_or_default()),
    })
    .unwrap();
    kernel.dispatch(job(Some("hit"), Pool::Io, |_| "stale".into()), Origin::Ui).unwrap();
    rings.recv_timeout(WAIT).unwrap();
    // The completion waits in the inbox when the newer job is asked for
    kernel.dispatch(job(Some("hit"), Pool::Io, |_| "fresh".into()), Origin::Ui).unwrap();
    settle(&mut kernel);
    assert_eq!(kernel.read().slice::<Notes>().unwrap().0, ["fresh"]);
}

#[test]
fn i9_a_cancelled_job_sends_no_completion_and_frees_its_key() {
    let mut k = kernel();
    // Cancelled while it runs
    let (request, runs, open) = held(Some("k"), Pool::Io, "gone");
    k.kernel.dispatch(request, Origin::Ui).unwrap();
    runs.recv_timeout(WAIT).unwrap();
    let cancel = script(|ctx| {
        ctx.cancel_job(&JobKey("k".into()));
        Ok(())
    });
    k.kernel.dispatch(cancel, Origin::Ui).unwrap();
    assert_eq!(k.kernel.progress(&JobKey("k".into())), None);
    open.send(()).unwrap();
    k.settle().unwrap();
    assert!(notes(&k).is_empty());
    // The key works again
    k.run(job(Some("k"), Pool::Io, |_| "next".into())).unwrap();
    assert_eq!(notes(&k), ["next"]);
}

#[test]
fn i9_jobs_with_different_keys_or_none_each_complete_once() {
    let mut k = kernel();
    k.run(script(|ctx| {
        // Twenty keyed, twenty without a key, over both pools
        for n in 0..40u32 {
            let key = (n % 2 == 0).then(|| JobKey(format!("page/{n}")));
            let pool = if n % 4 < 2 { Pool::Io } else { Pool::Cpu };
            let run = Box::new(move |_: &JobEnv<'_>| CommandRequest::of::<Done>(format!("{n:02}")));
            ctx.start_job(JobSpec { pool, key, name: "test", run });
        }
        Ok(())
    }))
    .unwrap();
    // The pools finish in any order; each job did so exactly once
    let mut done = notes(&k);
    done.sort();
    assert_eq!(done, (0..40).map(|n| format!("{n:02}")).collect::<Vec<_>>());
}

#[test]
fn i9_a_job_that_panics_ends_as_cancelled_and_the_pool_goes_on() {
    let mut k = kernel();
    // More panics than the pool has threads
    for n in 0..5 {
        let request = job(Some("p"), Pool::Cpu, move |_| panic!("secret text {n}"));
        k.run(request).unwrap();
    }
    assert!(notes(&k).is_empty());
    assert_eq!(k.kernel.progress(&JobKey("p".into())), None);
    k.run(job(Some("p"), Pool::Cpu, |_| "alive".into())).unwrap();
    assert_eq!(notes(&k), ["alive"]);
    // The log names the job and never the panic text (I15)
    let errors: Vec<_> = k.platform.log.lines().into_iter().filter(|(level, _)| *level == LogLevel::Error).collect();
    assert_eq!(errors, vec![(LogLevel::Error, "job test panicked".to_owned()); 5]);
}

#[test]
fn a_job_reports_its_progress_while_it_is_the_current_one() {
    let mut k = kernel();
    let (started, starts) = mpsc::channel();
    let (open, gate) = mpsc::channel::<()>();
    let gate = Arc::new(Mutex::new(gate));
    // Reports 3 of 10 and waits
    let request = job(Some("index/1"), Pool::Cpu, move |env| {
        env.progress.set(Progress { done: 3, total: 10 });
        started.send(()).unwrap();
        gate.lock().unwrap().recv_timeout(WAIT).unwrap();
        "indexed".into()
    });
    k.kernel.dispatch(request, Origin::Ui).unwrap();
    starts.recv_timeout(WAIT).unwrap();
    // Asked while the job runs, from another thread
    assert_eq!(k.kernel.progress(&JobKey("index/1".into())), Some(Progress { done: 3, total: 10 }));
    assert_eq!(k.kernel.progress(&JobKey("index/2".into())), None);
    // Done: there is nothing to report on any more
    open.send(()).unwrap();
    k.settle().unwrap();
    assert_eq!(k.kernel.progress(&JobKey("index/1".into())), None);
}

#[test]
fn dropping_the_kernel_cancels_its_jobs_and_does_not_wait_for_them() {
    let mut k = kernel();
    // The job tells its token only after the kernel is gone
    let (told, tells) = mpsc::channel();
    let (open, gate) = mpsc::channel::<()>();
    let gate = Arc::new(Mutex::new(gate));
    let (started, starts) = mpsc::channel();
    let request = job(None, Pool::Io, move |env| {
        started.send(()).unwrap();
        gate.lock().unwrap().recv_timeout(WAIT).unwrap();
        told.send(env.cancel.is_cancelled()).unwrap();
        String::new()
    });
    k.kernel.dispatch(request, Origin::Ui).unwrap();
    starts.recv_timeout(WAIT).unwrap();
    // Nothing will read the completion any more
    // The job still blocks, so a drop that waited for it would hang here
    drop(k);
    open.send(()).unwrap();
    assert!(tells.recv_timeout(WAIT).unwrap());
}
