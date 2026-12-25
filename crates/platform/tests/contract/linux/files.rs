//! Documents that are saved by a rename, that are reached through a link, and a computer that has no watches left.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use vd_contracts::CancelToken;
use vd_platform::native::StdFileSource;
use vd_platform::{FileSource, OpenedFile, WatchHandle};

use super::WAIT;
use crate::TempDir;

const STUB: &str = env!("CARGO_BIN_EXE_vd-platform-engine-stub");
/// Longer than the 300 ms debounce by a wide margin.
const QUIET: Duration = Duration::from_millis(1200);

fn read(file: &OpenedFile) -> Vec<u8> {
    StdFileSource.read(file, 1024, &CancelToken::default()).unwrap()
}

fn watch(file: &OpenedFile) -> (WatchHandle, Receiver<()>) {
    let (send, changes) = channel();
    // A test that has ended listens no more
    let listener = Box::new(move || {
        send.send(()).ok();
    });
    (StdFileSource.watch(file, listener), changes)
}

#[test]
fn each_save_by_a_rename_is_seen() {
    let dir = TempDir::new();
    let path = dir.path().join("report.docx");
    std::fs::write(&path, "one").unwrap();
    let file = StdFileSource.describe(&path).unwrap();
    let (_handle, changes) = watch(&file);
    // Twice: the file that was watched first is gone after the first one
    for text in ["two", "three"] {
        let new = dir.path().join("~report.tmp");
        std::fs::write(&new, text).unwrap();
        std::fs::rename(&new, &path).unwrap();
        // Told once, and the new bytes are there by then
        changes.recv_timeout(WAIT).unwrap();
        assert_eq!(read(&file), text.as_bytes());
    }
    assert!(changes.recv_timeout(QUIET).is_err(), "one save, one call");
}

#[test]
fn a_change_of_another_file_in_the_folder_is_not_one_of_the_document() {
    let dir = TempDir::new();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "one").unwrap();
    let (_handle, changes) = watch(&StdFileSource.describe(&path).unwrap());
    // The folder is watched, and only the document counts
    std::fs::write(dir.path().join("b.txt"), "x").unwrap();
    assert!(changes.recv_timeout(QUIET).is_err());
    // It does listen
    std::fs::write(&path, "two").unwrap();
    changes.recv_timeout(WAIT).unwrap();
}

#[test]
fn a_document_behind_a_link_is_watched_where_it_lies() {
    let (dir, other) = (TempDir::new(), TempDir::new());
    let (path, link) = (other.path().join("real.txt"), dir.path().join("link.txt"));
    std::fs::write(&path, "one").unwrap();
    // The save happens in the folder of the file, not in that of the link
    std::os::unix::fs::symlink(&path, &link).unwrap();
    // Opened by the name of the link
    let (_handle, changes) = watch(&StdFileSource.describe(&link).unwrap());
    std::fs::write(&path, "two").unwrap();
    changes.recv_timeout(WAIT).unwrap();
}

/// A user namespace has a limit of its own, so that of this computer stays as it is.
#[test]
fn without_a_free_watch_a_change_is_still_seen() {
    let dir = TempDir::new();
    let path = dir.path().join("w.txt");
    std::fs::write(&path, "one").unwrap();
    let limited = "echo 0 > /proc/sys/user/max_inotify_watches && exec \"$0\" --watch \"$1\"";
    // Root there, but only there
    let mut watching = Command::new("unshare")
        .args(["--user", "--map-root-user", "sh", "-c", limited, STUB])
        .arg(&path)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Read on a thread, so that a watcher that says nothing fails the test instead of stopping it
    let (send, lines) = channel();
    let output = BufReader::new(watching.stdout.take().unwrap());
    std::thread::spawn(move || output.lines().map_while(Result::ok).for_each(|line| drop(send.send(line))));
    let watches = lines.recv_timeout(WAIT);
    // Twice, the second time by a rename, with as many letters and the same time
    std::fs::write(&path, "two").unwrap();
    let first = lines.recv_timeout(WAIT);
    let time = std::fs::metadata(&path).unwrap().modified().unwrap();
    let new = std::fs::File::create(dir.path().join("new")).unwrap();
    (&new).write_all(b"six").unwrap();
    new.set_modified(time).unwrap();
    std::fs::rename(dir.path().join("new"), &path).unwrap();
    let second = lines.recv_timeout(WAIT);
    let more = lines.recv_timeout(QUIET * 3);
    watching.kill().unwrap();
    watching.wait().unwrap();
    // The first line proves that there really was no watch to have
    assert_eq!(watches.as_deref(), Ok("watching, limit 0"));
    assert_eq!((first.as_deref(), second.as_deref()), (Ok("changed"), Ok("changed")));
    assert!(more.is_err(), "nothing has changed since");
}
