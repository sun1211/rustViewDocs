//! The server thread. Nothing here waits by time alone: a request waits for a signal, with a deadline.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{ColorImage, Context, Event, Modifiers, PointerButton, Pos2, ViewportCommand, vec2};
use serde_json::{Value, json};

use crate::plugin::{Drawn, Shared, State};
use crate::{Asked, Reply, input, lock, tree};

/// The longest wait for a frame, an answer of the app or a new window size.
const LIMIT: Duration = Duration::from_secs(10);
/// The longest wait until nothing happens any more: a large document may be opening.
const SETTLE_LIMIT: Duration = Duration::from_secs(30);
/// How long a still app may call itself busy before it is given a frame to look again.
const LOOK_AGAIN: Duration = Duration::from_millis(50);
/// A request longer than this is no request.
const MAX_LINE: usize = 1024 * 1024;
/// Larger than any screen, so the system does not cut the window to the size of the one it is on.
const ANY_SIZE: f32 = 10_000.0;

pub(crate) struct Server {
    pub shared: Arc<Shared>,
    pub ctx: Context,
    /// To the app's loop.
    pub app: Mutex<Sender<Asked>>,
    pub token: String,
}

impl Server {
    pub fn run(&self, listener: &TcpListener) {
        // One test drives one app
        for stream in listener.incoming().flatten() {
            self.serve(stream).ok();
        }
    }

    fn serve(&self, stream: TcpStream) -> std::io::Result<()> {
        // Requests are small and answered one by one
        stream.set_nodelay(true)?;
        let mut out = stream.try_clone()?;
        let mut is_known = false;
        let mut reader = BufReader::new(stream);
        // Until the test hangs up
        while let Some(line) = read_line(&mut reader)? {
            let request: Value = serde_json::from_str(&line).unwrap_or_default();
            let (method, params) = (request["method"].as_str().unwrap_or_default(), &request["params"]);
            // Without the token of this run nothing is answered
            if !is_known && (method != "auth" || params["token"].as_str() != Some(&self.token)) {
                return Ok(());
            }
            let reply = if is_known { self.call(method, params) } else { Ok(Value::Null) };
            is_known = true;
            let answer = match reply {
                Ok(result) => json!({ "ok": true, "result": result }),
                Err(error) => json!({ "ok": false, "error": error }),
            };
            writeln!(out, "{answer}")?;
        }
        Ok(())
    }

    fn call(&self, method: &str, params: &Value) -> Reply {
        match method {
            // What is there, and waiting
            "ui.inspect" => Ok(self.inspect()),
            "ui.waitFrame" => self.frame(),
            "ui.waitSettled" => self.settle(),
            "ui.clickId" | "ui.dblClickId" => self.click(params, if method == "ui.clickId" { 1 } else { 2 }),
            // Mouse and keyboard
            "ui.hover" => {
                let pos = self.still_place(params)?;
                self.send(vec![Event::PointerMoved(pos)])
            }
            "ui.wheel" => {
                let (pos, held) = (self.place(params)?, input::held(params["held"].as_str())?);
                self.send(input::wheel(pos, number(params, "dx")?, number(params, "dy")?, held))
            }
            "ui.drag" => self.drag(params),
            "ui.key" => self.send(input::key(text(params, "key")?)?),
            "ui.text" => self.send(input::typed(text(params, "text")?)),
            // Files over the window, let go or taken away
            "ui.dragOver" => self.files(params, |state, files| state.hovered = files),
            "ui.dragLeave" => self.with_state(|state| state.hovered.clear()),
            "ui.dropFiles" => self.files(params, |state, files| {
                state.hovered.clear();
                state.dropped = files;
            }),
            // Pixels and the window
            "ui.pixelAt" => self.pixel(params),
            "ui.screenshot" => self.png(),
            "ui.pictures" => Ok(self.pictures()),
            "ui.resize" => self.resize(number(params, "width")?, number(params, "height")?),
            "ui.setScale" => self.set_scale(number(params, "scale")?),
            "ui.minimize" => self.minimize(params["minimized"] == json!(true)),
            // The app as a whole
            "app.metrics" => self.metrics(),
            "app.quit" => {
                self.ctx.send_viewport_cmd(ViewportCommand::Close);
                self.ctx.request_repaint();
                Ok(Value::Null)
            }
            _ => self.ask_app(method, params),
        }
    }

    // ── waiting ──────────────────────────────────────────────────────────────────────────────────

    /// Waits until `is_done`, looking again after every frame and every turn of the loop.
    fn wait(&self, limit: Duration, what: &str, mut is_done: impl FnMut(&State) -> bool) -> Reply {
        // Woken by a signal, never by a poll
        let state = self.shared.lock();
        let waited = self.shared.changed.wait_timeout_while(state, limit, |state| !is_done(state));
        let (state, time) = waited.map_err(|_| "the app has panicked")?;
        drop(state);
        if !time.timed_out() {
            return Ok(Value::Null);
        }
        // The usual reason on a computer that someone uses meanwhile
        let hint = if self.is_minimized() { ": the window is minimised" } else { "" };
        Err(format!("timeout: {what}{hint}"))
    }

    /// Whether the window is in the task bar, where nothing is drawn.
    fn is_minimized(&self) -> bool {
        self.ctx.input(|input| input.raw.viewport().minimized) == Some(true)
    }

    /// Asks for a frame and waits until one that began after this call has ended.
    fn frame(&self) -> Reply {
        // The one that is being drawn now may have begun before
        let target = self.shared.lock().frames + 2;
        self.ctx.request_repaint();
        self.wait(LIMIT, "a frame", |state| {
            let is_done = state.frames >= target;
            // Each frame must lead to the next one until the target is reached
            if !is_done {
                self.ctx.request_repaint();
            }
            is_done
        })
    }

    /// Nothing is queued, running or due, and no frame is on its way (§17.4).
    fn is_settled(&self, state: &State) -> bool {
        // Another thread can have asked for a frame since the last one; a frame that is due later says nothing new
        let is_awaited = state.repaint_delay == Duration::MAX && self.ctx.has_requested_repaint();
        state.is_kernel_settled && state.is_frame_settled() && !is_awaited
    }

    /// Waits for rest without asking for a frame, which would disturb it.
    fn settle(&self) -> Reply {
        let start = Instant::now();
        // In short waits, because the last signal may be missed
        while self.wait(LOOK_AGAIN, "rest", |state| self.is_settled(state)).is_err() {
            if start.elapsed() > SETTLE_LIMIT {
                return Err("timeout: rest".to_owned());
            }
            let is_still = self.shared.lock().is_frame_settled();
            // Workaround: a job can end right after the last frame looked at it, and nothing would look again
            if is_still {
                self.frame()?;
            }
        }
        Ok(Value::Null)
    }

    /// Runs a request in the app's loop.
    fn ask_app(&self, method: &str, params: &Value) -> Reply {
        let (answer, answered) = channel();
        let asked = Asked { method: method.to_owned(), params: params.clone(), answer };
        lock(&self.app).send(asked).map_err(|_| "the app has ended")?;
        // The loop runs with the next frame
        self.ctx.request_repaint();
        answered.recv_timeout(LIMIT).map_err(|_| format!("timeout: {method}"))?
    }

    // ── input ────────────────────────────────────────────────────────────────────────────────────

    /// Changes what the next frame gets, and answers after the frame that used it.
    fn with_state(&self, change: impl FnOnce(&mut State)) -> Reply {
        change(&mut self.shared.lock());
        self.frame()
    }

    fn send(&self, events: Vec<Event>) -> Reply {
        self.with_state(|state| state.events.extend(events))
    }

    fn files(&self, params: &Value, change: impl FnOnce(&mut State, Vec<PathBuf>)) -> Reply {
        let paths = params["paths"].as_array().ok_or("missing paths")?;
        let files = paths.iter().filter_map(Value::as_str).map(PathBuf::from).collect();
        self.with_state(|state| change(state, files))
    }

    /// The place a request names: `x` and `y` in points, inside the element `id` when there is one; its middle by default.
    fn place(&self, params: &Value) -> Result<Pos2, String> {
        let offset = number(params, "x").and_then(|x| number(params, "y").map(|y| vec2(x, y)));
        let Some(id) = params["id"].as_str() else { return Ok(offset?.to_pos2()) };
        // The first one, unless another was asked for
        let nth = params["nth"].as_u64().unwrap_or(0) as usize;
        let rect = tree::find(&self.shared.lock(), id, nth)?;
        Ok(offset.map_or(rect.center(), |offset| rect.min + offset))
    }

    /// The same, once the element stands still: the first frame of a dialog lays it out somewhere else, and nobody can click
    /// that. Playwright, which drove v1.0, waits in the same way.
    fn still_place(&self, params: &Value) -> Result<Pos2, String> {
        let start = Instant::now();
        let mut before = self.place(params)?;
        // A place in the window has no element that could move
        while params["id"].is_string() {
            self.frame()?;
            let now = self.place(params)?;
            // Two frames alike: it stands
            if now == before {
                break;
            }
            if start.elapsed() > LIMIT {
                return Err("timeout: the element does not stand still".to_owned());
            }
            before = now;
        }
        Ok(before)
    }

    fn click(&self, params: &Value, count: u64) -> Reply {
        let button = match params["button"].as_str() {
            None => PointerButton::Primary,
            Some("right") => PointerButton::Secondary,
            Some("middle") => PointerButton::Middle,
            Some(other) => return Err(format!("unknown button {other}")),
        };
        // Where, and with which modifiers
        let (pos, held) = (self.still_place(params)?, input::held(params["held"].as_str())?);
        // The pointer first: what is under it is known one frame later
        self.send(vec![Event::PointerMoved(pos)])?;
        self.send(input::clicks(pos, button, count, held))
    }

    /// Press, move in steps, let go: each in a frame of its own, as a hand does it.
    fn drag(&self, params: &Value) -> Reply {
        let from = self.place(params)?;
        let by = vec2(number(params, "dx")?, number(params, "dy")?);
        // A few steps, so that a drag is not taken for a click
        let steps = params["steps"].as_u64().unwrap_or(5).max(1);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.send(vec![Event::PointerMoved(from)])?;
        self.send(vec![button(from, true)])?;
        // On the way
        for step in 1..=steps {
            self.send(vec![Event::PointerMoved(from + by * (step as f32 / steps as f32))])?;
        }
        self.send(vec![button(from + by, false)])
    }

    // ── what is shown ────────────────────────────────────────────────────────────────────────────

    fn inspect(&self) -> Value {
        let state = self.shared.lock();
        // The elements
        json!({
            "nodes": tree::nodes(&state),
            "frame": state.frames,
            "dueInMs": state.due.map(|due| due.saturating_duration_since(Instant::now()).as_millis() as u64),
            "settled": self.is_settled(&state),
            // The window
            "title": state.title,
            "received": state.received,
            "realInput": state.real_input,
            "hovering": state.hovering,
            "size": state.size,
            "minimized": self.is_minimized(),
            "scale": state.pixels_per_point,
            // That of the screen, by which the system measures
            "screenScale": self.ctx.native_pixels_per_point(),
        })
    }

    /// Frames and textures from here, the rest from the app.
    fn metrics(&self) -> Reply {
        let mut metrics = self.ask_app("app.metrics", &Value::Null)?;
        // Textures that are let go are not counted
        let manager = self.ctx.tex_manager();
        let textures = manager.read();
        // Kept by `egui` for the screen now
        metrics["textures"] = json!(textures.num_allocated());
        metrics["textureBytes"] = json!(textures.allocated().map(|(_, meta)| meta.bytes_used()).sum::<usize>());
        metrics["frames"] = json!(self.shared.lock().frames);
        Ok(metrics)
    }

    /// The pixels of the window. They come some frames after they were asked for, so frames are drawn until they do.
    fn screenshot(&self) -> Result<Arc<ColorImage>, String> {
        // The window calls back when it has them
        let (send, receive) = channel();
        self.ctx.request_screenshot(move |image| {
            send.send(image).ok();
        });
        let start = Instant::now();
        loop {
            self.frame()?;
            if let Ok(image) = receive.try_recv() {
                return Ok(image);
            }
            // A window that shows nothing has no pixels
            if start.elapsed() > LIMIT {
                return Err("timeout: a screenshot".to_owned());
            }
        }
    }

    fn pixel(&self, params: &Value) -> Reply {
        let pos = self.place(params)?;
        let image = self.screenshot()?;
        let scale = self.shared.lock().pixels_per_point;
        // From points to pixels
        let [x, y] = [pos.x, pos.y].map(|at| (at * scale).max(0.0) as usize);
        let [width, height] = image.size;
        if x >= width || y >= height {
            return Err("outside the window".to_owned());
        }
        // Without the alpha: a window has none
        let colour = image.pixels.get(y * width + x).ok_or("outside the window")?;
        Ok(json!([colour.r(), colour.g(), colour.b()]))
    }

    /// The bitmaps on the screen: their size, and left, top, width and height of their place, all in device pixels.
    fn pictures(&self) -> Value {
        let state = self.shared.lock();
        // Points become pixels
        let scale = f64::from(state.pixels_per_point);
        let one = |drawn: &Drawn| {
            let place = drawn.place;
            let place = [place.left(), place.top(), place.width(), place.height()].map(|at| f64::from(at) * scale);
            json!({ "size": drawn.size, "place": place })
        };
        // Of the last frame
        state.pictures.iter().map(one).collect()
    }

    /// A PNG file as hexadecimal text: the test saves it, this process writes no file.
    fn png(&self) -> Reply {
        let bytes = encode_png(&*self.screenshot()?).map_err(|error| error.to_string())?;
        let text: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(json!(text))
    }

    // ── the window ───────────────────────────────────────────────────────────────────────────────

    /// The size of the content, in points.
    fn resize(&self, width: f32, height: f32) -> Reply {
        // Without a largest size Windows cuts the window to the screen
        self.ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(vec2(ANY_SIZE, ANY_SIZE)));
        self.ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(width, height)));
        self.ctx.request_repaint();
        // The system answers later, and rounds to whole pixels
        let is_there = |size: [f32; 2]| (size[0] - width).abs() < 1.0 && (size[1] - height).abs() < 1.0;
        let waited = self.wait(LIMIT, "the new size", |state| is_there(state.size));
        let size = self.shared.lock().size;
        waited.map_err(|error| format!("{error}: the window is {} by {}", size[0], size[1]))?;
        self.frame()
    }

    /// To the task bar, as its button does, or back. No frame is waited for: a minimised window may draw none.
    fn minimize(&self, is_minimized: bool) -> Reply {
        self.ctx.send_viewport_cmd(ViewportCommand::Minimized(is_minimized));
        self.ctx.request_repaint();
        Ok(Value::Null)
    }

    /// Pixels per point, whatever the screen has; the content keeps its size in points.
    fn set_scale(&self, scale: f32) -> Reply {
        let size = self.shared.lock().size;
        // `egui` counts from the scale of the screen
        let of_screen = self.ctx.native_pixels_per_point().unwrap_or(1.0);
        self.ctx.set_zoom_factor(scale / of_screen);
        self.wait(LIMIT, "the new scale", |state| (state.pixels_per_point - scale).abs() < 0.01)?;
        // The frame that takes the scale still has its size from before; `resize` would take that for the size it asks for
        self.frame()?;
        self.resize(size[0], size[1])
    }
}

/// One line without its end; `None` at the end of the stream or when it is too long.
fn read_line(reader: &mut BufReader<TcpStream>) -> std::io::Result<Option<String>> {
    let mut line = Vec::new();
    // Bounded, although only a test with the token gets this far
    let count = std::io::Read::take(&mut *reader, MAX_LINE as u64).read_until(b'\n', &mut line)?;
    if count == 0 || line.last() != Some(&b'\n') {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&line).into_owned()))
}

fn text<'a>(params: &'a Value, name: &str) -> Result<&'a str, String> {
    params[name].as_str().ok_or_else(|| format!("missing {name}"))
}

fn number(params: &Value, name: &str) -> Result<f32, String> {
    params[name].as_f64().map(|value| value as f32).ok_or_else(|| format!("missing {name}"))
}

fn encode_png(image: &ColorImage) -> Result<Vec<u8>, png::EncodingError> {
    let [width, height] = image.size.map(|side| u32::try_from(side).unwrap_or(u32::MAX));
    let mut file = Vec::new();
    // Written to memory
    let mut encoder = png::Encoder::new(&mut file, width, height);
    // The window has no transparency
    encoder.set_color(png::ColorType::Rgb);
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|pixel| [pixel.r(), pixel.g(), pixel.b()]).collect();
    encoder.write_header()?.write_image_data(&bytes)?;
    Ok(file)
}
