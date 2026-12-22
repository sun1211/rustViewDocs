//! Spike E: the Word screen in egui.
//!   spike-e [--variant wgpu|wgpu-rs7|glow] [--font system|inter] [--dark]     show the window
//!   spike-e --measure                                                         measure every variant

mod fonts;
mod measure;
mod paint;
mod theme;
mod ui;

use eframe::egui;

/// What to run.
#[derive(Clone)]
pub struct Options {
    pub variant: String,
    pub system_font: bool,
    pub dark: bool,
}

/// Window settings of a variant (RS7: one frame of latency, low-power adapter, memory-saving hints).
pub fn native(variant: &str) -> eframe::NativeOptions {
    let mut o = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 828.0])
            .with_resizable(false)
            .with_title("ViewDocs"),
        renderer: if variant == "glow" { eframe::Renderer::Glow } else { eframe::Renderer::Wgpu },
        // egui's dithering shifts page pixels by a level (spike B)
        dithering: false,
        ..Default::default()
    };
    if variant == "wgpu-rs7" {
        o.wgpu_options.surface.desired_maximum_frame_latency = Some(1);
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut o.wgpu_options.wgpu_setup {
            setup.power_preference = eframe::wgpu::PowerPreference::LowPower;
            let base = setup.device_descriptor.clone();
            setup.device_descriptor = std::sync::Arc::new(move |adapter| {
                let mut d = base(adapter);
                d.memory_hints = eframe::wgpu::MemoryHints::MemoryUsage;
                d
            });
        }
    }
    o
}

/// The page picture: v1.0's own rendering of a Word page from the oracle.
pub fn load_page(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let path =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/oracle/word/Long report-fa558943.docx/pixels/0@2.png");
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    let mut reader = decoder.read_info().ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut rgba).ok()?;
    let image = egui::ColorImage::from_rgba_unmultiplied([info.width as usize, info.height as usize], &rgba);
    Some(ctx.load_texture("page", image, egui::TextureOptions::LINEAR))
}

struct Viewer {
    theme: theme::Theme,
    screen: ui::Screen,
    page: Option<egui::TextureHandle>,
}

impl eframe::App for Viewer {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.screen.show(ui, &self.theme, self.page.as_ref());
    }
}

fn show(o: &Options) -> Result<(), String> {
    let (dark, system) = (o.dark, o.system_font);
    eframe::run_native(
        "ViewDocs",
        native(&o.variant),
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts::definitions(system)?);
            let page = load_page(&cc.egui_ctx);
            Ok(Box::new(Viewer { theme: theme::Theme::new(dark)?, screen: ui::Screen::default(), page }))
        }),
    )
    .map_err(|e| e.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let options = Options {
        variant: value("--variant").unwrap_or_else(|| "wgpu-rs7".into()),
        system_font: value("--font").as_deref() != Some("inter"),
        dark: args.iter().any(|a| a == "--dark"),
    };
    let result = if args.iter().any(|a| a == "--measure") {
        measure::run()
    } else if args.iter().any(|a| a == "--cycle") {
        measure::cycle(&options)
    } else {
        show(&options)
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
