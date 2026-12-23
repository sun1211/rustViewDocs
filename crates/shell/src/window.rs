//! The window and how it uses the graphics card.

use std::sync::Arc;

use eframe::egui::ViewportBuilder;
use eframe::egui_wgpu::WgpuSetup;
use eframe::wgpu::{MemoryHints, PowerPreference};
use eframe::{NativeOptions, Renderer};
use vd_kernel::i18n::t;
use vd_ui_kit::style::app::{WINDOW_MIN_SIZE, WINDOW_SIZE};

/// The window of ARCHITECTURE §9.1 with the graphics settings of a viewer (RS7, measured by P0-08).
#[must_use]
pub fn window_options() -> NativeOptions {
    let viewport = ViewportBuilder::default()
        .with_title(t("ui.app-name", &[]))
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(WINDOW_MIN_SIZE);
    // Dithering would change the pixels of a page by one level
    let mut options = NativeOptions { viewport, renderer: Renderer::Wgpu, dithering: false, ..Default::default() };
    // Pictures stand still: one frame in flight is enough
    options.wgpu_options.surface.desired_maximum_frame_latency = Some(1);
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        // The saving graphics card of a laptop with two
        setup.power_preference = PowerPreference::LowPower;
        let describe = setup.device_descriptor.clone();
        setup.device_descriptor = Arc::new(move |adapter| {
            // Small blocks of memory rather than fast ones
            let mut device = describe(adapter);
            device.memory_hints = MemoryHints::MemoryUsage;
            device
        });
    }
    options
}
