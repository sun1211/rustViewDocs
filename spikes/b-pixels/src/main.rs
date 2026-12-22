//! Spike B: see `REPORT.md`.

mod measure;
mod offscreen;
mod painter;

use std::sync::{Arc, Mutex};

use eframe::egui;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let scale = args.iter().position(|a| a == "--scale").and_then(|i| args.get(i + 1)?.parse::<f32>().ok());
    let (Some(scale), true) = (scale, args.iter().any(|a| a == "--measure")) else {
        eprintln!("usage: spike-b --measure --scale <1|1.5|2>");
        std::process::exit(2);
    };
    let mut options = eframe::NativeOptions {
        // On top: macOS stops drawing a covered window, and the run would never finish
        viewport: egui::ViewportBuilder::default().with_inner_size([1400.0, 1000.0]).with_always_on_top(),
        // Dithering adds noise to every output pixel: page bitmaps must come out as they went in
        dithering: false,
        ..Default::default()
    };
    // Without vsync the interval between frames is the cost of a frame
    options.wgpu_options.surface.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
    // With 2 queued frames (eframe's default) the app waits for a free display buffer at 60 Hz, and that wait, not the
    // work of the frame, is what the interval shows (measured: p95 15-18 ms against 2.7 ms with 3)
    options.wgpu_options.surface.desired_maximum_frame_latency = Some(3);
    let failed = Arc::new(Mutex::new(false));
    let shared = Arc::clone(&failed);
    let run =
        eframe::run_native("spike-b", options, Box::new(move |_| Ok(Box::new(measure::Harness::new(scale, shared)))));
    // A window that could not run, or a missed bar, is a failed run
    if run.is_err() || failed.lock().map_or(true, |f| *f) {
        std::process::exit(1);
    }
}
