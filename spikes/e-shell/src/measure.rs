//! The measuring harness (card P0-08, Test): per variant and font, the macOS footprint at idle, with 20 textures of
//! 13 MiB and 30 s after dropping them, frames in 10 s of idle and the time to the first frame; screenshots and the
//! hairline check; and the control that keeps the textures.

use crate::{Options, fonts, load_page, native, theme::Theme, ui};
use eframe::egui;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RUNS: usize = 3;
const VARIANTS: [&str; 3] = ["wgpu", "wgpu-rs7", "glow"];
const FONTS: [&str; 2] = ["system", "inter"];
const TEXTURES: usize = 20;
/// egui draws follow-up frames after input; frames this soon after an event belong to it.
const INPUT_TAIL: f64 = 0.5;
/// §16.3: a median within 10 % of a limit gets this many more runs.
const MORE_RUNS: usize = 7;
/// Idle footprint of the shell allowed: 131 MB less the 39 MB of the v1.0 engine.
const IDLE_LIMIT: f64 = 131.0 - 39.0;
/// 1664 × 2048 × 4 bytes = 13 MiB.
const TEXTURE_SIZE: [usize; 2] = [1664, 2048];

fn out_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/vd/P0-08")
}

/// Shared between the window and the thread that runs the script.
#[derive(Default)]
struct Shared {
    frames: AtomicU64,
    /// Frames with no input behind them (a frame the user's mouse or focus caused is not an idle frame, RS3).
    own_frames: AtomicU64,
    /// Time of the last input event, in egui's seconds as bits.
    last_input: AtomicU64,
    textures: Mutex<Vec<egui::TextureHandle>>,
    /// Screenshot taken for the script thread to save.
    shot: Mutex<Option<Arc<egui::ColorImage>>>,
    want: Mutex<Want>,
}

#[derive(Default, Clone, Copy)]
struct Want {
    overlay: ui::Overlay,
    zoom: f32,
    screenshot: bool,
}

struct Scripted {
    theme: Theme,
    screen: ui::Screen,
    page: Option<egui::TextureHandle>,
    shared: Arc<Shared>,
}

impl eframe::App for Scripted {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.shared.frames.fetch_add(1, Ordering::SeqCst) == 0 {
            say("FIRSTFRAME");
        }
        let (now, input) = ui.input(|i| (i.time, !i.events.is_empty()));
        if input {
            self.shared.last_input.store(now.to_bits(), Ordering::SeqCst);
        } else if now - f64::from_bits(self.shared.last_input.load(Ordering::SeqCst)) > INPUT_TAIL {
            self.shared.own_frames.fetch_add(1, Ordering::SeqCst);
        }
        let want = {
            let mut w = self.shared.want.lock().unwrap_or_else(|e| e.into_inner());
            let now = *w;
            w.screenshot = false;
            now
        };
        self.screen.overlay = want.overlay;
        if want.zoom > 0.0 && ui.ctx().zoom_factor() != want.zoom {
            ui.ctx().set_zoom_factor(want.zoom);
        }
        self.screen.show(ui, &self.theme, self.page.as_ref());
        // Every held texture is drawn, so the GPU really holds it
        let textures = self.shared.textures.lock().unwrap_or_else(|e| e.into_inner());
        for (i, t) in textures.iter().enumerate() {
            let at = egui::pos2(300.0 + i as f32 * 12.0, 300.0);
            let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            ui.painter().image(t.id(), egui::Rect::from_min_size(at, egui::vec2(10.0, 12.0)), uv, egui::Color32::WHITE);
        }
        if want.screenshot {
            let shared = Arc::clone(&self.shared);
            // The picture arrives in a later frame, once the GPU has read it back
            ui.ctx().request_screenshot(move |image| {
                *shared.shot.lock().unwrap_or_else(|e| e.into_inner()) = Some(image);
            });
        }
    }
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// One scripted window: `--cycle` (memory and frames) or `--cycle --shots` (screenshots).
pub fn cycle(o: &Options) -> Result<(), String> {
    let keep = std::env::args().any(|a| a == "--keep");
    let shots = std::env::args().any(|a| a == "--shots");
    let shared = Arc::new(Shared::default());
    let app_shared = Arc::clone(&shared);
    let mut options = native(&o.variant);
    // A covered window draws nothing on macOS, which would leave textures un-uploaded
    // It does not take the focus and lets the mouse through, so whoever is using the machine disturbs it less
    options.viewport = options.viewport.with_always_on_top().with_active(false).with_mouse_passthrough(true);
    // The control of the frame count: something animates during the idle window
    let busy = std::env::args().any(|a| a == "--busy");
    let (dark, system) = (o.dark, o.system_font);
    eframe::run_native(
        "ViewDocs",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts::definitions(system)?);
            let ctx = cc.egui_ctx.clone();
            let script_shared = Arc::clone(&app_shared);
            std::thread::spawn(move || {
                let result = if shots {
                    take_shots(&ctx, &script_shared, dark)
                } else {
                    run_cycle(&ctx, &script_shared, keep, busy)
                };
                if let Err(e) = result {
                    say(&format!("FAILED {e}"));
                    std::process::exit(1);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                ctx.request_repaint();
            });
            let page = load_page(&cc.egui_ctx);
            Ok(Box::new(Scripted { theme: Theme::new(dark)?, screen: ui::Screen::default(), page, shared: app_shared }))
        }),
    )
    .map_err(|e| e.to_string())
}

/// Waits until a frame after this call has been drawn.
fn draw(ctx: &egui::Context, shared: &Shared) -> Result<(), String> {
    let from = shared.frames.load(Ordering::SeqCst);
    let start = Instant::now();
    ctx.request_repaint();
    while shared.frames.load(Ordering::SeqCst) < from + 2 {
        if start.elapsed() > Duration::from_secs(5) {
            return Err("no frame in 5 s (window covered?)".into());
        }
        ctx.request_repaint();
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

fn run_cycle(ctx: &egui::Context, shared: &Shared, keep: bool, busy: bool) -> Result<(), String> {
    // Let start-up work finish, then tell the parent to sample; it has 4 s
    let phase = |name: &str| {
        say(&format!("PHASE {name}"));
        std::thread::sleep(Duration::from_secs(4));
    };
    std::thread::sleep(Duration::from_secs(3));
    phase("idle");
    if busy {
        shared.want.lock().unwrap_or_else(|e| e.into_inner()).overlay = ui::Overlay::Busy;
        ctx.request_repaint();
    }
    let (all, own) = (shared.frames.load(Ordering::SeqCst), shared.own_frames.load(Ordering::SeqCst));
    std::thread::sleep(Duration::from_secs(10));
    say(&format!("FRAMES {}", shared.own_frames.load(Ordering::SeqCst) - own));
    say(&format!("ALLFRAMES {}", shared.frames.load(Ordering::SeqCst) - all));
    for i in 0..TEXTURES {
        let color = egui::Color32::from_gray((i * 12) as u8);
        let image = egui::ColorImage::filled(TEXTURE_SIZE, color);
        let handle = ctx.load_texture(format!("t{i}"), image, egui::TextureOptions::LINEAR);
        shared.textures.lock().unwrap_or_else(|e| e.into_inner()).push(handle);
        // One upload per frame, as pages arrive
        draw(ctx, shared)?;
    }
    phase("textures");
    if !keep {
        shared.textures.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    // Two more frames free them on the GPU; then 30 s of quiet
    draw(ctx, shared)?;
    draw(ctx, shared)?;
    std::thread::sleep(Duration::from_secs(30));
    phase("dropped");
    Ok(())
}

fn take_shots(ctx: &egui::Context, shared: &Shared, dark: bool) -> Result<(), String> {
    let theme = if dark { "dark" } else { "light" };
    let states = [
        ("screen", ui::Overlay::None, 1.0),
        ("menu", ui::Overlay::Menu, 1.0),
        ("dialog", ui::Overlay::Dialog, 1.0),
        ("empty", ui::Overlay::Empty, 1.0),
        ("busy", ui::Overlay::Busy, 1.0),
        ("zoom15", ui::Overlay::None, 1.5),
        ("zoom20", ui::Overlay::None, 2.0),
    ];
    std::thread::sleep(Duration::from_secs(1));
    for (name, overlay, zoom) in states {
        *shared.want.lock().unwrap_or_else(|e| e.into_inner()) = Want { overlay, zoom, screenshot: false };
        draw(ctx, shared)?;
        std::thread::sleep(Duration::from_millis(300));
        shared.want.lock().unwrap_or_else(|e| e.into_inner()).screenshot = true;
        let start = Instant::now();
        let image = loop {
            draw(ctx, shared)?;
            if let Some(i) = shared.shot.lock().unwrap_or_else(|e| e.into_inner()).take() {
                break i;
            }
            if start.elapsed() > Duration::from_secs(5) {
                return Err(format!("no screenshot of {name}"));
            }
        };
        let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
        save(&out_dir().join(format!("{name}.{theme}.png")), image.size[0], image.size[1], &rgba)?;
    }
    Ok(())
}

fn save(path: &Path, w: usize, h: usize, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(file, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut x| x.write_image_data(rgba)).map_err(|e| e.to_string())
}

fn load(path: &Path) -> Result<(usize, usize, Vec<u8>), String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("size")?];
    let info = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
    Ok((info.width as usize, info.height as usize, data))
}

/// What one memory run produced, in MB (of 10^6 as `footprint` prints) and milliseconds.
#[derive(Default, Clone, Copy)]
struct Sample {
    idle: f64,
    textures: f64,
    dropped: f64,
    frames: u64,
    all_frames: u64,
    first_frame: f64,
}

fn footprint(pid: u32) -> Result<f64, String> {
    let out = Command::new("footprint").arg(pid.to_string()).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let rest = text.split("Footprint:").nth(1).ok_or("no footprint line")?;
    let mut words = rest.split_whitespace();
    let value: f64 = words.next().and_then(|v| v.parse().ok()).ok_or("no number")?;
    Ok(match words.next() {
        Some("KB") => value / 1024.0,
        Some("GB") => value * 1024.0,
        _ => value,
    })
}

/// Attempts for one run; a window can be closed or interrupted from outside while it is being measured.
const ATTEMPTS: usize = 3;

/// One complete run. An incomplete one is reported and repeated, never counted.
fn child(variant: &str, font: &str, extra: &[&str]) -> Result<Sample, String> {
    let mut last = String::new();
    for attempt in 1..=ATTEMPTS {
        match attempt_run(variant, font, extra) {
            Ok(sample) => return Ok(sample),
            Err(e) => {
                println!("  repeat: {variant}/{font} attempt {attempt}: {e}");
                last = e;
            }
        }
    }
    Err(format!("{variant}/{font}: {last}"))
}

fn attempt_run(variant: &str, font: &str, extra: &[&str]) -> Result<Sample, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut process = Command::new(exe)
        .args(["--cycle", "--variant", variant, "--font", font])
        .args(extra)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let pid = process.id();
    let mut sample = Sample::default();
    let out = process.stdout.take().ok_or("no stdout")?;
    for line in BufReader::new(out).lines() {
        let line = line.map_err(|e| e.to_string())?;
        match line.split_once(' ').unwrap_or((&line, "")) {
            ("FIRSTFRAME", _) => sample.first_frame = start.elapsed().as_secs_f64() * 1000.0,
            ("PHASE", "idle") => sample.idle = footprint(pid)?,
            ("PHASE", "textures") => sample.textures = footprint(pid)?,
            ("PHASE", "dropped") => sample.dropped = footprint(pid)?,
            ("FRAMES", n) => sample.frames = n.parse().map_err(|_| "frames")?,
            ("ALLFRAMES", n) => sample.all_frames = n.parse().map_err(|_| "frames")?,
            ("FAILED", why) => return Err(why.into()),
            _ => {}
        }
    }
    let status = process.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("{variant}/{font}: {status}"));
    }
    // A memory run must have all three readings; the window may have closed before the script ended
    if !extra.contains(&"--shots") && (sample.idle == 0.0 || sample.textures == 0.0 || sample.dropped == 0.0) {
        return Err(format!(
            "incomplete: idle {:.0}, textures {:.0}, dropped {:.0} MB after {:.0} s",
            sample.idle,
            sample.textures,
            sample.dropped,
            start.elapsed().as_secs_f64()
        ));
    }
    Ok(sample)
}

/// Median, min and max of one field over the runs.
fn spread(samples: &[Sample], f: impl Fn(&Sample) -> f64) -> (f64, f64, f64) {
    let mut v: Vec<f64> = samples.iter().map(f).collect();
    v.sort_by(f64::total_cmp);
    (v[v.len() / 2], v[0], v[v.len() - 1])
}

/// Width in pixels of the hairline along the top of the status bar, read from a screenshot.
fn hairline_width(shot: &Path, border: egui::Color32) -> Result<usize, String> {
    let (w, h, data) = load(shot)?;
    // A column inside the status bar, clear of its text; scan upwards from below the bar
    let x = w / 2;
    let is = |y: usize| data[(y * w + x) * 4..][..3] == border.to_array()[..3];
    let rows: Vec<usize> = (h - 90..h).filter(|y| is(*y)).collect();
    // The topmost run of border pixels in the lowest 90 rows is the bar's top edge
    let first = *rows.first().ok_or("no border pixel")?;
    Ok(rows.iter().enumerate().take_while(|(i, y)| **y == first + i).count())
}

pub fn run() -> Result<(), String> {
    std::fs::create_dir_all(out_dir()).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let size = std::fs::metadata(&exe).map_err(|e| e.to_string())?.len();
    println!("stripped release binary: {:.1} MiB", size as f64 / 1_048_576.0);
    println!(
        "{:<9} {:<7} {:>18} {:>18} {:>18} {:>7} {:>9} {:>16} {:>4}",
        "variant", "font", "idle MB", "textures MB", "dropped MB", "frames", "all", "first frame ms", "runs"
    );
    let mut verdicts = Vec::new();
    for variant in VARIANTS {
        for font in FONTS {
            let mut samples: Vec<Sample> = (0..RUNS).map(|_| child(variant, font, &[])).collect::<Result<_, _>>()?;
            if (spread(&samples, |s| s.idle).0 - IDLE_LIMIT).abs() <= IDLE_LIMIT * 0.1 {
                for _ in 0..MORE_RUNS {
                    samples.push(child(variant, font, &[])?);
                }
            }
            let show = |s: (f64, f64, f64)| format!("{:.0} ({:.0}-{:.0})", s.0, s.1, s.2);
            let idle = spread(&samples, |s| s.idle);
            let textures = spread(&samples, |s| s.textures);
            let dropped = spread(&samples, |s| s.dropped);
            let first = spread(&samples, |s| s.first_frame);
            let frames = samples.iter().map(|s| s.frames).max().unwrap_or(0);
            let all = samples.iter().map(|s| s.all_frames).max().unwrap_or(0);
            println!(
                "{variant:<9} {font:<7} {:>18} {:>18} {:>18} {frames:>7} {all:>9} {:>16} {:>4}",
                show(idle),
                show(textures),
                show(dropped),
                show(first),
                samples.len()
            );
            // Card P0-08 Evaluate 1: idle + 39 MB (the v1.0 engine) ≤ 131 MB, after the drop ≤ idle + 20, no idle frame
            verdicts.push((variant, font, idle.0 <= IDLE_LIMIT, dropped.0 <= idle.0 + 20.0, frames == 0));
        }
    }
    println!();
    for (variant, font, a, b, c) in &verdicts {
        let mark = |ok: &bool| if *ok { "met" } else { "NOT met" };
        println!(
            "{variant:<9} {font:<7} idle+39≤131 {}, dropped≤idle+20 {}, 0 idle frames {}",
            mark(a),
            mark(b),
            mark(c)
        );
    }
    // The control: keeping the textures must show up, or the measurement sees nothing
    let kept = child("wgpu-rs7", "system", &["--keep"])?;
    println!(
        "\ncontrol (textures kept): idle {:.0}, textures {:.0}, after 30 s {:.0} MB",
        kept.idle, kept.textures, kept.dropped
    );
    if kept.dropped < kept.idle + 100.0 {
        return Err("the control failed: kept textures do not show in the footprint".into());
    }
    for variant in VARIANTS {
        let busy = child(variant, "system", &["--busy"])?;
        println!("control (spinner running), {variant}: {} idle frames in 10 s", busy.frames);
        if busy.frames < 20 {
            return Err("the control failed: an animating window is not counted".into());
        }
    }
    // Screenshots, then the hairline at 1x, 1.5x and 2x
    for dark in [false, true] {
        let extra: &[&str] = if dark { &["--shots", "--dark"] } else { &["--shots"] };
        child("wgpu-rs7", "inter", extra)?;
        let name = if dark { "dark" } else { "light" };
        let border = Theme::new(dark)?.color("border");
        let widths: Vec<usize> = ["screen", "zoom15", "zoom20"]
            .iter()
            .map(|s| hairline_width(&out_dir().join(format!("{s}.{name}.png")), border))
            .collect::<Result<_, _>>()?;
        println!(
            "hairline width, {name}: 1x {} px, 1.5x {} px, 2x {} px (want 1, 1, 2)",
            widths[0], widths[1], widths[2]
        );
        side_by_side(name)?;
    }
    println!("screenshots in {}", out_dir().display());
    Ok(())
}

/// v1.0's picture on the left, the spike on the right.
fn side_by_side(theme: &str) -> Result<(), String> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../apps/desktop/e2e/visual/baselines/darwin/word-single.{theme}.png"));
    let (a, b) = (load(&base)?, load(&out_dir().join(format!("screen.{theme}.png")))?);
    let (w, h) = (a.0 + 16 + b.0, a.1.max(b.1));
    let mut data = vec![128u8; w * h * 4];
    for (image, x) in [(&a, 0), (&b, a.0 + 16)] {
        for y in 0..image.1 {
            let row = &image.2[y * image.0 * 4..(y + 1) * image.0 * 4];
            data[(y * w + x) * 4..(y * w + x + image.0) * 4].copy_from_slice(row);
        }
    }
    save(&out_dir().join(format!("side-by-side.{theme}.png")), w, h, &data)
}
