//! The frame time of the card as the owner defined it (2026-12-22): the app's own CPU and GPU work, without the wait
//! for the display. The same scroll frames are built, painted into an offscreen texture and waited for one at a time,
//! so CPU and GPU do not overlap: the number is at least the work of a frame, never less.

use std::time::Instant;

use eframe::egui::{self, pos2};
use eframe::egui_wgpu::{self, Renderer, RendererOptions, ScreenDescriptor};
use eframe::wgpu;

use crate::painter::{bitmap, draw, exact_rect, lines, upload};

/// Milliseconds of each of `frames` scroll frames of `pages` textures of `page` pixels, in a target of `size` pixels.
pub fn scroll(
    state: &egui_wgpu::RenderState,
    scale: f32,
    size: [u32; 2],
    pages: usize,
    page: [usize; 2],
    frames: usize,
) -> Vec<f64> {
    let (device, queue) = (&state.device, &state.queue);
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(scale);
    // The same target format as the window, and no dithering, as the window has none
    let mut renderer =
        Renderer::new(device, state.target_format, RendererOptions { dithering: false, ..Default::default() });
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: state.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let screen = ScreenDescriptor { size_in_pixels: size, pixels_per_point: scale };
    let points = egui::vec2(size[0] as f32 / scale, size[1] as f32 / scale);
    let mut textures = Vec::new();
    let mut times = Vec::new();
    // Frame 0 uploads the pages and is not timed
    for frame in 0..=frames {
        let started = Instant::now();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), points)),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            if textures.is_empty() {
                textures = (0..pages)
                    .map(|i| upload(ui.ctx(), &format!("page{i}"), bitmap(page[0], page[1], |x, y| lines(x + i, y))))
                    .collect();
            }
            // The window's scroll: 40 device pixels per frame
            let offset = frame * 40;
            let step = page[1] + 12;
            for i in offset / step..pages.min((offset + size[1] as usize) / step + 1) {
                let top = (i * step) as f32 - offset as f32;
                draw(ui.painter(), &textures[i], exact_rect(pos2(20.0, top), page, scale));
            }
        });
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                renderer.update_texture(device, queue, *id, delta);
            }
        }
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let mut commands = renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        commands.push(encoder.finish());
        queue.submit(commands);
        // Returns when the GPU has finished this frame
        if device.poll(wgpu::PollType::wait_indefinitely()).is_err() {
            return Vec::new();
        }
        if frame > 0 {
            times.push(started.elapsed().as_secs_f64() * 1000.0);
        }
    }
    times
}
