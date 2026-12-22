//! `--measure --scale S`: read-back of the framebuffer against the source bitmaps, a scripted scroll, a tile seam check
//! and an idle frame count. One window, one phase after another.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, ColorImage, TextureHandle, pos2};
use eframe::egui_wgpu;

use crate::painter::{bitmap, checker, draw, exact_rect, lines, upload};

/// Card: 200 cached page textures.
const PAGES: usize = 200;
/// A retina-sized page is not needed to time scrolling: 600×800 is 1.9 MB, 384 MB for the 200.
const PAGE: [usize; 2] = [600, 800];
const TILE: usize = 512;
const SCROLL_FRAMES: usize = 600;
/// Frames given to each still picture before it is read back.
const SETTLE: usize = 5;
const IDLE: Duration = Duration::from_secs(10);
/// egui draws follow-up frames after input; a frame this soon after an event belongs to it, not to the app.
const INPUT_TAIL: f64 = 0.5;

/// Where a bitmap was asked to be drawn, in device pixels (deliberately between pixels).
const CHECKER_AT: [f32; 2] = [10.37, 12.61];
const LINES_AT: [f32; 2] = [340.5, 17.49];
const TILES_AT: [f32; 2] = [8.0, 8.0];
/// Scroll offset of the zoomed page under the tiles, device pixels.
const ZOOM_OFFSET: [usize; 2] = [700, 900];

enum Phase {
    Still,
    Scroll,
    Tiles,
    Idle,
}

pub struct Harness {
    scale: f32,
    phase: Phase,
    frame: usize,
    shot: Arc<Mutex<Option<Arc<ColorImage>>>>,
    asked: bool,
    textures: Vec<TextureHandle>,
    pages: Vec<TextureHandle>,
    intervals: Vec<f64>,
    cpu: Vec<f64>,
    last: Instant,
    idle_since: Option<Instant>,
    idle_frames: usize,
    /// Frames nobody in the app asked for: the operating system wanted the window drawn again.
    os_frames: usize,
    /// When the last input event arrived, in egui seconds.
    last_input: f64,
    reported: bool,
    failed: Arc<Mutex<bool>>,
}

impl Harness {
    pub fn new(scale: f32, failed: Arc<Mutex<bool>>) -> Self {
        Self {
            scale,
            phase: Phase::Still,
            frame: 0,
            shot: Arc::default(),
            asked: false,
            textures: Vec::new(),
            pages: Vec::new(),
            intervals: Vec::new(),
            cpu: Vec::new(),
            last: Instant::now(),
            idle_since: None,
            idle_frames: 0,
            os_frames: 0,
            last_input: f64::NEG_INFINITY,
            reported: false,
            failed,
        }
    }

    fn check(&self, name: &str, ok: bool) {
        println!("{} {name}", if ok { "PASS" } else { "FAIL" });
        if !ok && let Ok(mut failed) = self.failed.lock() {
            *failed = true;
        }
    }

    /// Asks for a screenshot once the picture has been still for a few frames; returns it when it arrives.
    fn screenshot(&mut self, ctx: &egui::Context) -> Option<Arc<ColorImage>> {
        if self.frame >= SETTLE && !self.asked {
            let (slot, repaint) = (Arc::clone(&self.shot), ctx.clone());
            ctx.request_screenshot(move |image| {
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(image);
                }
                repaint.request_repaint();
            });
            self.asked = true;
        }
        let image = self.shot.lock().ok()?.take();
        if image.is_some() {
            self.asked = false;
        }
        image
    }

    fn next(&mut self, phase: Phase) {
        self.phase = phase;
        self.frame = 0;
        self.textures.clear();
    }

    /// Pixels of the screenshot that differ from the source, for a bitmap asked to be at `at`.
    fn differing(shot: &ColorImage, at: [f32; 2], size: [usize; 2], source: impl Fn(usize, usize) -> Color32) -> usize {
        let (left, top) = (at[0].round() as usize, at[1].round() as usize);
        let mut wrong = 0;
        for y in 0..size[1] {
            for x in 0..size[0] {
                // A pixel outside the screenshot counts as wrong: the window must show the whole bitmap
                let seen = shot.pixels.get((top + y) * shot.size[0] + left + x);
                wrong += usize::from(seen != Some(&source(x, y)) || left + x >= shot.size[0]);
            }
        }
        wrong
    }

    /// Phase 1: the checkerboard and the page of lines, each placed between device pixels.
    fn still(&mut self, ui: &egui::Ui) {
        let ppp = ui.ctx().pixels_per_point();
        if self.textures.is_empty() {
            self.textures.push(upload(ui.ctx(), "checker", bitmap(301, 211, checker)));
            self.textures.push(upload(ui.ctx(), "lines", bitmap(500, 700, lines)));
        }
        for (texture, at) in self.textures.iter().zip([CHECKER_AT, LINES_AT]) {
            draw(ui.painter(), texture, exact_rect(pos2(at[0], at[1]), texture.size(), ppp));
        }
        if let Some(shot) = self.screenshot(ui.ctx()) {
            println!("framebuffer {}x{} device px, pixels_per_point {ppp}", shot.size[0], shot.size[1]);
            let checker_wrong = Self::differing(&shot, CHECKER_AT, [301, 211], checker);
            let lines_wrong = Self::differing(&shot, LINES_AT, [500, 700], lines);
            println!(
                "differing pixels: checkerboard {checker_wrong} of {}, lines {lines_wrong} of {}",
                301 * 211,
                500 * 700
            );
            self.check("0 differing pixels", checker_wrong == 0 && lines_wrong == 0 && ppp == self.scale);
            self.next(Phase::Scroll);
        }
    }

    /// Phase 2: a continuous list of 200 cached page textures, 40 device pixels per frame.
    fn scroll(&mut self, ui: &egui::Ui, cpu: Option<f32>, render: Option<&egui_wgpu::RenderState>) {
        let ppp = ui.ctx().pixels_per_point();
        if self.pages.is_empty() {
            self.pages = (0..PAGES)
                .map(|i| upload(ui.ctx(), &format!("page{i}"), bitmap(PAGE[0], PAGE[1], |x, y| lines(x + i, y))))
                .collect();
        }
        // The first frames pay for the uploads and are not part of scrolling
        if self.frame > SETTLE {
            self.intervals.push(self.last.elapsed().as_secs_f64() * 1000.0);
            self.cpu.extend(cpu.map(|s| f64::from(s) * 1000.0));
        }
        self.last = Instant::now();
        // Fast enough to cross many pages: 600 frames cover 24 000 device pixels
        let offset = self.frame * 40;
        let step = PAGE[1] + 12;
        let height = (ui.ctx().content_rect().height() * ppp) as usize;
        for i in offset / step..PAGES.min((offset + height) / step + 1) {
            let top = (i * step) as f32 - offset as f32;
            draw(ui.painter(), &self.pages[i], exact_rect(pos2(20.0, top), PAGE, ppp));
        }
        if self.frame == SCROLL_FRAMES + SETTLE {
            let p95 = |v: &mut Vec<f64>| {
                v.sort_by(f64::total_cmp);
                v[(v.len() * 95).div_ceil(100) - 1]
            };
            let (interval, cpu) = (p95(&mut self.intervals), p95(&mut self.cpu));
            // The median tells whether the display paces the frames; a gap of 1.5 refreshes is a dropped one
            let median = self.intervals[self.intervals.len() / 2];
            let dropped = self.intervals.iter().filter(|i| **i > 25.0).count();
            println!("interval p50 {median:.2} ms, {dropped} intervals over 25 ms");
            println!(
                "scroll over {} frames, vsync off: frame interval p95 {interval:.2} ms, cpu p95 {cpu:.2} ms",
                self.intervals.len()
            );
            // Judged: the whole frame's work, CPU and GPU, without the display (owner, 2026-12-22). The interval and
            // the CPU time above are reported only
            let size = ui.ctx().content_rect().size() * ppp;
            let size = [size.x.round() as u32, size.y.round() as u32];
            let mut work = render
                .map_or_else(Vec::new, |state| crate::offscreen::scroll(state, ppp, size, PAGES, PAGE, SCROLL_FRAMES));
            let measured = work.len() == SCROLL_FRAMES;
            let work = if measured { p95(&mut work) } else { f64::NAN };
            println!("offscreen {}x{} over {SCROLL_FRAMES} frames: cpu+gpu p95 {work:.2} ms", size[0], size[1]);
            self.check("scroll p95 frame time < 16.7 ms", measured && work < 16.7);
            self.pages.clear();
            self.next(Phase::Tiles);
        }
    }

    /// Phase 3: 4× zoom, a red stretched base with exact tiles over it: a gap between tiles would show red.
    fn tiles(&mut self, ui: &egui::Ui) {
        let ppp = ui.ctx().pixels_per_point();
        let screen = ui.ctx().content_rect();
        let size = [(screen.width() * ppp) as usize - 16, (screen.height() * ppp) as usize - 16];
        let (cols, rows) = (size[0].div_ceil(TILE) + 1, size[1].div_ceil(TILE) + 1);
        let (first_col, first_row) = (ZOOM_OFFSET[0] / TILE, ZOOM_OFFSET[1] / TILE);
        if self.textures.is_empty() {
            self.textures.push(upload(ui.ctx(), "base", bitmap(PAGE[0], PAGE[1], |_, _| Color32::RED)));
            for row in 0..rows {
                for col in 0..cols {
                    let (ox, oy) = ((first_col + col) * TILE, (first_row + row) * TILE);
                    let tile = bitmap(TILE, TILE, |x, y| lines(ox + x, oy + y));
                    self.textures.push(upload(ui.ctx(), &format!("tile{row}_{col}"), tile));
                }
            }
        }
        // The zoomed page's corner, in device pixels of the window
        let origin = [TILES_AT[0] - ZOOM_OFFSET[0] as f32, TILES_AT[1] - ZOOM_OFFSET[1] as f32];
        let clip = exact_rect(pos2(TILES_AT[0], TILES_AT[1]), size, ppp);
        let painter = ui.painter().with_clip_rect(clip);
        draw(&painter, &self.textures[0], exact_rect(pos2(origin[0], origin[1]), [PAGE[0] * 4, PAGE[1] * 4], ppp));
        for row in 0..rows {
            for col in 0..cols {
                let at =
                    pos2(origin[0] + ((first_col + col) * TILE) as f32, origin[1] + ((first_row + row) * TILE) as f32);
                draw(&painter, &self.textures[1 + row * cols + col], exact_rect(at, [TILE, TILE], ppp));
            }
        }
        if let Some(shot) = self.screenshot(ui.ctx()) {
            let wrong = Self::differing(&shot, TILES_AT, size, |x, y| lines(ZOOM_OFFSET[0] + x, ZOOM_OFFSET[1] + y));
            println!(
                "tiles: {cols}x{rows} of {TILE} px over a 4x base, {wrong} differing pixels of {}",
                size[0] * size[1]
            );
            self.check("no seams between tiles", wrong == 0);
            self.next(Phase::Idle);
        }
    }

    /// Phase 4: after a second to settle, count the frames of ten untouched seconds.
    fn idle(&mut self, ctx: &egui::Context) {
        // Frames still arrive while the window closes: report once
        if self.reported {
            return;
        }
        let now = Instant::now();
        let Some(since) = self.idle_since else {
            self.idle_since = Some(now + Duration::from_secs(1));
            // One wake-up after the window, from outside the frame loop, so that waiting itself asks for nothing
            let repaint = ctx.clone();
            std::thread::spawn(move || {
                std::thread::sleep(IDLE + Duration::from_millis(1100));
                repaint.request_repaint();
            });
            return;
        };
        if now < since {
            return;
        }
        // The card counts an untouched window: whoever moves the mouse or changes the focus is touching it
        let (time, input) = ctx.input(|i| (i.time, !i.events.is_empty()));
        if input {
            self.last_input = time;
        }
        if now.duration_since(since) < IDLE {
            // A frame with no repaint cause was not requested by the app; it is reported apart, not judged
            if time - self.last_input > INPUT_TAIL {
                if ctx.repaint_causes().is_empty() {
                    self.os_frames += 1;
                } else {
                    self.idle_frames += 1;
                }
            }
        } else {
            self.reported = true;
            println!("idle: {} frames in {} s", self.idle_frames, IDLE.as_secs());
            println!("redraws asked for by the system in that time: {}", self.os_frames);
            self.check("untouched window draws 0 frames", self.idle_frames == 0);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for Harness {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // The ratio asked for; on a 1x display it stands in for a HiDPI screen
        if ctx.pixels_per_point() != self.scale {
            ctx.set_pixels_per_point(self.scale);
            ctx.request_repaint();
            return;
        }
        self.frame += 1;
        match self.phase {
            Phase::Still => self.still(ui),
            Phase::Scroll => self.scroll(ui, frame.info().cpu_usage, frame.wgpu_render_state()),
            Phase::Tiles => self.tiles(ui),
            Phase::Idle => return self.idle(&ctx),
        }
        ctx.request_repaint();
    }
}
