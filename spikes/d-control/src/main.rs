//! Spike D: the fake viewer, plus the control channel in an `e2e` build.

#[cfg(feature = "e2e")]
mod control;
mod ui;

use eframe::egui;

struct App {
    viewer: ui::FakeViewer,
    #[cfg(feature = "e2e")]
    control: Option<control::Control>,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Commands sent over the control channel run at the start of a frame, like any other input
        #[cfg(feature = "e2e")]
        if let Some(control) = &self.control {
            for path in control.take_opens() {
                self.viewer.open(&path);
            }
        }
        self.viewer.ui(ui);
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        // `$SRC` E2E content size
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 828.0]).with_title("ViewDocs"),
        dithering: false,
        ..Default::default()
    };
    eframe::run_native(
        "ViewDocs",
        options,
        Box::new(|cc| {
            Ok(Box::new(App {
                viewer: ui::FakeViewer::default(),
                #[cfg(feature = "e2e")]
                control: control::Control::start(&cc.egui_ctx)?,
            }))
        }),
    )
}
