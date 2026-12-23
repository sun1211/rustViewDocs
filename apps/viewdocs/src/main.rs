//! ViewDocs desktop app. P0-01: an empty window; `--smoke-exit` closes it after the first frame.

mod engine_host;

use std::process::ExitCode;

/// The window of the skeleton app.
struct App {
    /// Close after the first frame: proves a window can be created, drawn and closed, then exits 0
    smoke_exit: bool,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
        // Ask for the close from inside the first frame, so the frame has really been built
        if self.smoke_exit {
            ui.ctx().send_viewport_cmd(eframe::egui::ViewportCommand::Close);
        }
    }
}

fn main() -> ExitCode {
    // The same program is the engine process (§9.1 step 1); it never opens a window
    if std::env::args().nth(1).as_deref() == Some(vd_platform::native::ENGINE_HOST_ARG) {
        return engine_host::run();
    }
    let smoke_exit = std::env::args().any(|arg| arg == "--smoke-exit");
    // Window sizes of ARCHITECTURE §9.1: 1280×860, never smaller than 480×360
    let viewport =
        eframe::egui::ViewportBuilder::default().with_inner_size([1280.0, 860.0]).with_min_inner_size([480.0, 360.0]);
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let run = eframe::run_native("ViewDocs", options, Box::new(move |_| Ok(Box::new(App { smoke_exit }))));
    // A window or GPU failure must be a non-zero exit, or the smoke test proves nothing
    match run {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("viewdocs: cannot open the window: {error}");
            ExitCode::FAILURE
        }
    }
}
