//! The window and how it uses the graphics card.

use std::sync::Arc;

use eframe::egui::ViewportBuilder;
use eframe::egui_wgpu::WgpuSetup;
use eframe::wgpu::{Backends, MemoryHints, PowerPreference};
use eframe::{NativeOptions, Renderer};
use vd_kernel::i18n::t;
use vd_ui_kit::style::app::{WINDOW_MIN_SIZE, WINDOW_SIZE};

/// Through which system the app reaches the graphics card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Graphics {
    /// Only OpenGL. The others open every card of the computer to look at it, and to wake the strong one of a laptop takes
    /// a second (P10-01: home screen after 0.28 s, 1.2 s with DirectX or Vulkan).
    OpenGl,
    /// Whatever works.
    Any,
}

/// The window of ARCHITECTURE §9.1 with the graphics settings of a viewer (RS7, measured by P0-08).
#[must_use]
pub fn window_options(graphics: Graphics) -> NativeOptions {
    let viewport = ViewportBuilder::default()
        .with_title(t("ui.app-name", &[]))
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(WINDOW_MIN_SIZE);
    // Dithering would change the pixels of a page by one level
    let mut options = NativeOptions { viewport, renderer: Renderer::Wgpu, dithering: false, ..Default::default() };
    // Pictures stand still: one frame in flight is enough
    options.wgpu_options.surface.desired_maximum_frame_latency = Some(1);
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        if graphics == Graphics::OpenGl {
            setup.instance_descriptor.backends = Backends::GL;
        }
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
