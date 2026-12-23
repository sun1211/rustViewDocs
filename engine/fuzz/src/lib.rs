//! What the fuzz targets do with a file: open it as the engine process does and ask everything the app asks. A panic, an
//! allocation over the cap, more memory or more time than the runner allows is a finding.
//!
//! The limits are those of the app where they bound work, and lower where they bound memory, so that a missing check
//! shows on this machine instead of filling it.

#[cfg(all(windows, fuzzing))]
mod sections;
pub mod targets;
mod zip;

use std::alloc::{GlobalAlloc, Layout, System};

pub use libfuzzer_sys;
pub use zip::mutate;

/// The largest single allocation any reader may ask for: a decoded picture of the most pixels the engine takes
/// (40 million) needs three times 16 bits for each, which is less than this.
const MAX_ALLOCATION: usize = 512 * 1024 * 1024;

/// The system allocator with a cap: asking for more is a missing check, wherever the size came from.
struct Capped;

#[global_allocator]
static ALLOCATOR: Capped = Capped;

fn check(size: usize) {
    if size > MAX_ALLOCATION {
        // Nothing may be allocated here, so the message is fixed
        eprintln!("vd-fuzz: allocation over the cap");
        stop();
    }
}

/// Ends the run so that the input is kept. On Windows `abort` ends the process past every handler and the input would be
/// lost; an instruction that does not exist reaches the handler of the fuzzer, which writes the input down.
fn stop() -> ! {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: the instruction only raises an exception, and nothing runs after it
    unsafe {
        std::arch::asm!("ud2", options(noreturn))
    }
    #[cfg(not(target_arch = "x86_64"))]
    std::process::abort()
}

/// Makes a panic a finding with its input kept. Called after the fuzzer has set its own hook, which this replaces.
pub fn keep_input_of_panics() {
    // The message and where it happened go to the log
    std::panic::set_hook(Box::new(|info| {
        eprintln!("vd-fuzz: {info}\n{}", std::backtrace::Backtrace::force_capture());
        stop();
    }));
}

// SAFETY: every call goes to the system allocator unchanged; the check before it only reads the size.
unsafe impl GlobalAlloc for Capped {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        check(layout.size());
        // SAFETY: the caller keeps the contract of `alloc`
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: `at` came from `System` with this layout
        unsafe { System.dealloc(at, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        check(layout.size());
        // SAFETY: the caller keeps the contract of `alloc_zeroed`
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        check(size);
        // SAFETY: `at` came from `System` with this layout
        unsafe { System.realloc(at, layout, size) }
    }
}

/// The body of a target file: `targets::<name>` on every input. Packages are taken apart before they are changed.
#[macro_export]
macro_rules! target {
    ($name:ident) => {
        $crate::libfuzzer_sys::fuzz_target!(init: $crate::keep_input_of_panics(), |data: &[u8]| {
            $crate::targets::$name(data)
        });
        $crate::libfuzzer_sys::fuzz_mutator!(|data: &mut [u8], size: usize, max: usize, seed: u32| {
            $crate::mutate(data, size, max, seed)
        });
    };
}
