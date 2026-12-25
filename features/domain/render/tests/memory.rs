//! RS1: what one page costs the app process on its way from the engine to the screen. Alone in its binary, because it
//! counts every byte the process allocates.
#![allow(clippy::unwrap_used, clippy::expect_used, unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::pipe;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use vd_contracts::{
    EngineCapabilities, EngineError, KindCapabilities, OpenDocuments, Origin, PictureItem, PictureList,
};
use vd_feature_documents::{DocumentsFeature, Open, OpenParams};
use vd_feature_engine::{EngineFeature, RemoteEngine, Start};
use vd_feature_interaction::InteractionFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_render::{Pictures, Plan, PlanParams, RenderFeature};
use vd_feature_settings::SettingsFeature;
use vd_formats::{LimitsProfile, limits_for};
use vd_ipc::{EngineStats, serve};
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_platform::{EngineChild, EngineExit, EngineHost, EngineProcess, ExitListener};
use vd_test_support::documents::{FakePaged, blank_bitmap};
use vd_test_support::kernel::{FakeEngine, TestKernelBuilder};

/// Bytes held now, and the most since the last reset.
static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

/// Bytes held once no other thread gives any back. The threads of the engine still hold the 64 KiB of the last request for a
/// moment after its answer; counted in, they would be missing from the page that is measured next.
fn held_at_rest() -> usize {
    let mut held = HELD.load(Ordering::SeqCst);
    loop {
        // Far longer than a thread needs to drop a buffer
        std::thread::sleep(Duration::from_millis(50));
        let now = HELD.load(Ordering::SeqCst);
        // The same twice: nothing is on its way
        if now == held {
            return held;
        }
        held = now;
    }
}

/// The system allocator with a tally.
struct Counting;

// SAFETY: every call is passed to the system allocator unchanged; only the sizes are tallied
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let held = HELD.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
        PEAK.fetch_max(held, Ordering::SeqCst);
        // SAFETY: the caller's layout, as given
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Ordering::SeqCst);
        // SAFETY: `ptr` came from `System` with this layout
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The engine on a thread behind the pipes of a child process. Its pages exist before they are asked for, so what is
/// counted while one is drawn belongs to the app.
struct ThreadHost(FakePaged);

struct Thread;

impl EngineProcess for Thread {
    fn id(&self) -> u32 {
        0
    }

    fn kill(&self) -> Result<(), EngineError> {
        Ok(())
    }
}

impl EngineHost for ThreadHost {
    fn spawn(&self, on_exit: ExitListener) -> Result<EngineChild, EngineError> {
        let (engine_in, to_engine) = pipe().unwrap();
        let (from_engine, engine_out) = pipe().unwrap();
        let document = self.0.clone();
        std::thread::spawn(move || {
            let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
            let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
            // The real protocol, a scripted document
            let engine =
                FakeEngine::default().with_capabilities(capabilities).with_open(move |_, _| Ok(document.open()));
            serve(&engine, &EngineStats::default, engine_in, engine_out, move || on_exit(EngineExit::Code(0)));
        });
        // It ends when the pipes close
        Ok(EngineChild {
            to_engine: Box::new(to_engine),
            from_engine: Box::new(from_engine),
            process: Box::new(Thread),
        })
    }
}

#[test]
fn a_page_costs_twice_its_bytes_on_the_way_and_nothing_after_the_upload() {
    // A letter page on a retina screen: 2448 × 3168 pixels
    let mut word = FakePaged::word(3);
    let bitmap = blank_bitmap(612.0, 792.0, 4.0);
    let bytes = bitmap.rgba.len();
    word.picture = Some(bitmap);
    let platform = FakePlatform::default();
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    platform.files.add("/a.docx", "a.docx", &file);
    // The app as the composition root puts it together
    let engine = Arc::new(RemoteEngine::new(Arc::new(ThreadHost(word)), platform.clock.clone()));
    let limits = limits_for(LimitsProfile::Desktop);
    let builder = TestKernelBuilder::default().platform(platform).engine(engine.clone());
    let builder = builder.feature(EngineFeature { engine: engine.clone() }).feature(DocumentsFeature::new(limits));
    let builder = builder.feature(InteractionFeature).feature(SettingsFeature).feature(RecentsFeature);
    let mut k = builder.feature(RenderFeature::new(limits)).build().unwrap();
    engine.report_to(k.kernel.inbox());
    k.kernel.inbox().post(CommandRequest::of::<Start>(()), Origin::Launch);
    k.settle().unwrap();
    k.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
    let document = k.kernel.read().slice::<OpenDocuments>().unwrap().list[0].clone();
    // One page, from the request to the picture
    let item = PictureItem { index: 0, scale: 4.0, area: None, step: None, is_visible: true };
    let plan = PlanParams { doc: document.id, list: PictureList::Pages, items: vec![item] };
    let before = held_at_rest();
    PEAK.store(before, Ordering::SeqCst);
    k.run(CommandRequest::of::<Plan>(plan)).unwrap();
    // The body of the answer and the pixels taken out of it. The description beside the pixels is a few bytes, and
    // the buffers of a request take 64 KiB
    let peak = PEAK.load(Ordering::SeqCst) - before;
    assert!(peak >= bytes && peak <= 2 * bytes + 128 * 1024, "{peak} for a page of {bytes}");
    // Until the UI takes them, the pixels are there once
    let kept = HELD.load(Ordering::SeqCst) - before;
    assert!(kept >= bytes && kept < bytes + 128 * 1024, "{kept} for a page of {bytes}");
    // The upload: a texture lives in the graphics card, so here it is only a number
    let read = k.kernel.read();
    let picture = read.slice::<Pictures>().unwrap().get(&document, &item).unwrap().clone();
    let texture = picture.show(|bitmap| Some(bitmap.rgba.len())).unwrap();
    assert_eq!(*texture, bytes);
    let left = HELD.load(Ordering::SeqCst).saturating_sub(before);
    assert!(left < 128 * 1024, "{left} bytes are left after the upload");
    // Shown again without pixels: they are gone, and the budget still counts the texture
    assert_eq!(picture.show(|_| None::<usize>).as_deref(), Some(&bytes));
    assert_eq!(read.slice::<Pictures>().unwrap().bytes(), bytes as u64);
}

#[test]
fn a_picture_that_could_not_be_uploaded_is_not_asked_twice() {
    let picture = vd_contracts::Picture::new(blank_bitmap(4.0, 2.0, 1.0));
    assert_eq!((picture.width, picture.height, picture.bytes()), (4, 2, 32));
    // The pixels went with the first call, so a second one has nothing to try with
    let mut calls = 0;
    for _ in 0..2 {
        let shown = picture.show(|_| {
            calls += 1;
            None::<u8>
        });
        assert!(shown.is_none());
    }
    assert_eq!(calls, 1);
    // The debug text says the size and no pixel
    assert_eq!(format!("{picture:?}"), "Picture(4x2)");
}
