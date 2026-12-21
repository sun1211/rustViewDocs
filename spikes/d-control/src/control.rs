//! The control channel (ARCHITECTURE §17.4): loopback TCP, one JSON object per line, `auth` first. An egui plugin
//! injects input before a frame and reads the AccessKit tree after it. Nothing here waits by time alone: a request
//! waits on a condition variable that every finished frame signals.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, mpsc};
use std::time::Duration;

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, accesskit, pos2};
use serde_json::{Value, json};

/// Longest wait for a frame before a request fails.
const FRAME_LIMIT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct State {
    /// Events and dropped files for the next frame.
    events: Vec<Event>,
    dropped: Vec<PathBuf>,
    /// Files held over the window; re-applied every frame, as the OS keeps reporting them.
    hovered: Vec<PathBuf>,
    opens: Vec<String>,
    nodes: Vec<(accesskit::NodeId, accesskit::Node)>,
    frames: u64,
    repaint_delay: Duration,
    title: String,
    pixels_per_point: f32,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    frame_done: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic on another thread must not take the channel down with it
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

struct Plugin(Arc<Shared>);

impl egui::Plugin for Plugin {
    fn debug_name(&self) -> &'static str {
        "vd-control"
    }

    fn input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        let mut state = self.0.lock();
        // The window never has the OS focus in a test run; the app must behave as if it had
        input.focused = true;
        input.events.retain(|e| !matches!(e, Event::WindowFocused(_)));
        input.events.append(&mut state.events);
        let dropped = std::mem::take(&mut state.dropped);
        input.dropped_files.extend(dropped.into_iter().map(|p| Arc::new(Dropped(p)) as _));
        input
            .hovered_files
            .extend(state.hovered.iter().map(|p| egui::HoveredFile { path: Some(p.clone()), mime: String::new() }));
        if let Some(title) = input.viewports.get(&input.viewport_id).and_then(|v| v.title.clone()) {
            state.title = title;
        }
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        // A focus request would take the keyboard from whoever uses the machine
        for viewport in output.viewport_output.values_mut() {
            viewport.commands.retain(|c| !matches!(c, egui::ViewportCommand::Focus));
        }
        let mut state = self.0.lock();
        if let Some(update) = &output.platform_output.accesskit_update {
            state.nodes = update.nodes.clone();
        }
        state.repaint_delay =
            output.viewport_output.get(&egui::ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        state.pixels_per_point = ctx.pixels_per_point();
        state.frames += 1;
        drop(state);
        self.0.frame_done.notify_all();
    }
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

/// The running server.
pub struct Control(Arc<Shared>);

impl Control {
    /// Starts the server when `VIEWDOCS_CONTROL_TOKEN` is set, and prints the port it got.
    pub fn start(ctx: &egui::Context) -> std::io::Result<Option<Self>> {
        let Ok(token) = std::env::var("VIEWDOCS_CONTROL_TOKEN") else { return Ok(None) };
        let port = std::env::var("VIEWDOCS_CONTROL_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(0);
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let shared = Arc::new(Shared::default());
        ctx.add_plugin(Plugin(Arc::clone(&shared)));
        ctx.enable_accesskit();
        println!("control listening {}", listener.local_addr()?);
        let (server, ctx) = (Arc::clone(&shared), ctx.clone());
        std::thread::spawn(move || {
            // One client at a time is enough for a test run
            for stream in listener.incoming().flatten() {
                serve(stream, &token, &server, &ctx).ok();
            }
        });
        Ok(Some(Self(shared)))
    }

    /// The files the `engine.execute openFile` command asked for.
    pub fn take_opens(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().opens)
    }
}

fn serve(stream: TcpStream, token: &str, shared: &Shared, ctx: &egui::Context) -> std::io::Result<()> {
    let mut out = stream.try_clone()?;
    let mut authed = false;
    for line in BufReader::new(stream).lines() {
        let request: Value = serde_json::from_str(&line?).unwrap_or_default();
        let (method, params) = (request["method"].as_str().unwrap_or_default(), &request["params"]);
        // Nothing but a correct `auth` is answered before it
        if !authed {
            if method != "auth" || params["token"].as_str() != Some(token) {
                return Ok(());
            }
            authed = true;
            writeln!(out, "{}", json!({ "ok": true }))?;
            continue;
        }
        let reply = match call(method, params, shared, ctx) {
            Ok(result) => json!({ "ok": true, "result": result }),
            Err(error) => json!({ "ok": false, "error": error }),
        };
        writeln!(out, "{reply}")?;
    }
    Ok(())
}

/// Asks for a frame and waits until one that started after this call has finished.
fn frame(shared: &Shared, ctx: &egui::Context) -> Result<(), String> {
    let state = shared.lock();
    // Two frames: the running one may have started before the input was queued
    let target = state.frames + 2;
    ctx.request_repaint();
    let (state, timeout) = shared
        .frame_done
        .wait_timeout_while(state, FRAME_LIMIT, |s| {
            let waiting = s.frames < target;
            // Each finished frame must lead to the next one until the target is reached
            if waiting {
                ctx.request_repaint();
            }
            waiting
        })
        .map_err(|_| "poisoned")?;
    drop(state);
    if timeout.timed_out() { Err("no frame drawn".to_owned()) } else { Ok(()) }
}

fn settled(state: &State) -> bool {
    state.events.is_empty()
        && state.dropped.is_empty()
        && state.opens.is_empty()
        && state.repaint_delay == Duration::MAX
}

fn nodes(state: &State) -> Value {
    let list: Vec<Value> = state
        .nodes
        .iter()
        .map(|(id, node)| {
            json!({
                "node": id.0, "id": node.author_id(), "label": node.label(), "value": node.value(),
                "placeholder": node.placeholder(),
                "bounds": node.bounds().map(|r| [r.x0, r.y0, r.x1, r.y1]),
                "children": node.children().iter().map(|c| c.0).collect::<Vec<_>>(),
            })
        })
        .collect();
    Value::Array(list)
}

/// The centre, in points, of the element with test id `id`.
fn centre(state: &State, id: &str) -> Result<Pos2, String> {
    let (_, node) =
        state.nodes.iter().find(|(_, n)| n.author_id() == Some(id)).ok_or_else(|| format!("no element {id}"))?;
    let r = node.bounds().ok_or_else(|| format!("{id} has no bounds"))?;
    // AccessKit bounds are physical pixels; egui events are points
    let ppp = f64::from(state.pixels_per_point);
    Ok(pos2(((r.x0 + r.x1) / 2.0 / ppp) as f32, ((r.y0 + r.y1) / 2.0 / ppp) as f32))
}

/// `ControlOrMeta+g`, `Enter`: the `$SRC` key names.
fn key_events(spec: &str) -> Result<Vec<Event>, String> {
    let mut parts: Vec<&str> = spec.split('+').collect();
    let name = parts.pop().unwrap_or_default();
    let mut modifiers = Modifiers::NONE;
    for part in parts {
        match part {
            "ControlOrMeta" => modifiers |= Modifiers::COMMAND,
            "Shift" => modifiers |= Modifiers::SHIFT,
            "Alt" => modifiers |= Modifiers::ALT,
            other => return Err(format!("unknown modifier {other}")),
        }
    }
    let key = Key::from_name(name).or_else(|| Key::from_name(&name.to_uppercase()));
    let key = key.ok_or_else(|| format!("unknown key {name}"))?;
    Ok([true, false].map(|pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }).to_vec())
}

/// The framebuffer of the next frame. eframe hands the pixels over in a later frame, so frames are drawn until it came.
fn screenshot(shared: &Shared, ctx: &egui::Context) -> Result<Arc<egui::ColorImage>, String> {
    let (send, receive) = mpsc::channel();
    ctx.request_screenshot(move |image| {
        send.send(image).ok();
    });
    // Bounded by frames: each round draws at least one
    for _ in 0..60 {
        if let Ok(image) = receive.try_recv() {
            return Ok(image);
        }
        frame(shared, ctx)?;
    }
    Err("no screenshot".to_owned())
}

/// Waits until nothing is queued and no repaint is pending. It asks for no frame itself: asking would unsettle the app.
fn settle(shared: &Shared) -> Result<(), String> {
    let state = shared.lock();
    let (state, timeout) =
        shared.frame_done.wait_timeout_while(state, FRAME_LIMIT, |s| !settled(s)).map_err(|_| "poisoned")?;
    drop(state);
    if timeout.timed_out() { Err("never settled".to_owned()) } else { Ok(()) }
}

fn call(method: &str, params: &Value, shared: &Shared, ctx: &egui::Context) -> Result<Value, String> {
    let text = |name: &str| params[name].as_str().map(str::to_owned).ok_or_else(|| format!("missing {name}"));
    let paths = || -> Result<Vec<PathBuf>, String> {
        let list = params["paths"].as_array().ok_or("missing paths")?;
        list.iter().map(|p| p.as_str().map(PathBuf::from).ok_or_else(|| "a path is not text".to_owned())).collect()
    };
    match method {
        "ui.inspect" => {
            let state = shared.lock();
            return Ok(json!({ "nodes": nodes(&state), "frames": state.frames, "settled": settled(&state),
                "title": state.title, "pixelsPerPoint": state.pixels_per_point }));
        }
        "ui.waitFrame" => return frame(shared, ctx).map(|()| Value::Null),
        "ui.waitSettled" => return settle(shared).map(|()| Value::Null),
        "ui.clickId" => {
            let mut state = shared.lock();
            let pos = centre(&state, &text("id")?)?;
            state.events.push(Event::PointerMoved(pos));
            for pressed in [true, false] {
                state.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
        }
        "ui.key" => {
            let events = key_events(&text("key")?)?;
            shared.lock().events.extend(events);
        }
        "ui.text" => shared.lock().events.push(Event::Text(text("text")?)),
        "ui.dragOver" => shared.lock().hovered = paths()?,
        "ui.dragLeave" => shared.lock().hovered.clear(),
        "ui.dropFiles" => {
            let files = paths()?;
            let mut state = shared.lock();
            state.hovered.clear();
            state.dropped = files;
        }
        "engine.execute" => match params["command"].as_str() {
            Some("openFile") => shared.lock().opens.push(text("path")?),
            _ => return Err("unknown command".to_owned()),
        },
        "ui.pixelAt" => {
            let image = screenshot(shared, ctx)?;
            let ppp = shared.lock().pixels_per_point;
            let at = |name: &str| params[name].as_f64().map(|v| (v * f64::from(ppp)) as usize);
            let (x, y) = (at("x").ok_or("missing x")?, at("y").ok_or("missing y")?);
            if x >= image.size[0] || y >= image.size[1] {
                return Err("outside the window".to_owned());
            }
            return Ok(json!(image.pixels[y * image.size[0] + x].to_array()));
        }
        "ui.screenshot" => {
            let image = screenshot(shared, ctx)?;
            let path = text("path")?;
            let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
            let mut encoder = png::Encoder::new(file, image.size[0] as u32, image.size[1] as u32);
            encoder.set_color(png::ColorType::Rgba);
            let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
            encoder.write_header().and_then(|mut w| w.write_image_data(&bytes)).map_err(|e| e.to_string())?;
            return Ok(json!(image.size));
        }
        other => return Err(format!("unknown method {other}")),
    }
    // Input was queued: answer after the frames that consumed it
    frame(shared, ctx).map(|()| Value::Null)
}
