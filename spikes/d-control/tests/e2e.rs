//! The three `$SRC` cases (`01-shell`, `02-word`) and the two card checks, against the running app.
#![cfg(feature = "e2e")]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// Longest a condition may take.
const WAIT: Duration = Duration::from_secs(8);

struct App {
    child: Child,
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Drop for App {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

impl App {
    fn launch() -> Self {
        let token = format!("t{}-{}", std::process::id(), Instant::now().elapsed().as_nanos());
        let mut child = Command::new(env!("CARGO_BIN_EXE_spike-d"))
            .env("VIEWDOCS_CONTROL_TOKEN", &token)
            .env("VIEWDOCS_CONTROL_PORT", "0")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut first = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut first).unwrap();
        let address = first.trim().strip_prefix("control listening ").unwrap().to_owned();
        let writer = TcpStream::connect(address).unwrap();
        let reader = BufReader::new(writer.try_clone().unwrap());
        let mut app = Self { child, reader, writer };
        app.call("auth", json!({ "token": token }));
        app.call("ui.waitSettled", json!({}));
        app.wait("the home screen", |ui| find(ui, "empty-state").is_some());
        app
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        writeln!(self.writer, "{}", json!({ "method": method, "params": params })).unwrap();
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        let mut reply = self.request(method, params);
        assert_eq!(reply["ok"], true, "{method}: {reply}");
        reply["result"].take()
    }

    /// Waits for a condition on the tree; each round is one drawn frame, never a fixed time.
    fn wait(&mut self, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        loop {
            let ui = self.call("ui.inspect", json!({}));
            if done(&ui) {
                return ui;
            }
            assert!(start.elapsed() < WAIT, "timed out waiting for {what}: {ui}");
            self.call("ui.waitFrame", json!({}));
        }
    }

    fn inspect(&mut self) -> Value {
        self.call("ui.inspect", json!({}))
    }
}

fn nodes(ui: &Value) -> &[Value] {
    ui["nodes"].as_array().map_or(&[], Vec::as_slice)
}

fn find<'a>(ui: &'a Value, id: &str) -> Option<&'a Value> {
    nodes(ui).iter().find(|n| n["id"] == id)
}

fn count(ui: &Value, id: &str) -> usize {
    nodes(ui).iter().filter(|n| n["id"] == id).count()
}

/// `textContent`: the labels and values of the element and everything under it.
fn text_of(ui: &Value, id: &str) -> String {
    let mut out = String::new();
    let mut queue: Vec<&Value> = find(ui, id).into_iter().collect();
    while let Some(node) = queue.pop() {
        out.push_str(node["label"].as_str().unwrap_or_default());
        out.push_str(node["value"].as_str().unwrap_or_default());
        for child in node["children"].as_array().into_iter().flatten().rev() {
            queue.extend(nodes(ui).iter().find(|n| n["node"] == *child));
        }
    }
    out
}

fn value(ui: &Value, id: &str) -> String {
    find(ui, id).and_then(|n| n["value"].as_str()).unwrap_or_default().to_owned()
}

#[test]
fn f_desk_01_the_home_screen_has_the_drop_zone_the_three_formats_an_open_button_and_nothing_else() {
    let mut app = App::launch();
    let ui = app.inspect();
    assert!(text_of(&ui, "open-file-button").contains("Open file"), "open button");
    let formats: String = text_of(&ui, "formats").split_whitespace().collect();
    assert!(formats.contains("WordExcelPowerPoint"), "three formats: {formats}");
    assert_eq!(count(&ui, "recent-list"), 0, "no recent files on first run");
    assert_eq!(count(&ui, "pager-input") + count(&ui, "more-button") + count(&ui, "search-toggle"), 0);
    let text = text_of(&ui, "app").to_lowercase();
    assert!(!text.is_empty(), "the app text was read");
    for banned in ["upgrade", "cloud", "sign in", "premium", "assistant", "share"] {
        assert!(!text.contains(banned), "no \"{banned}\" copy");
    }
    assert_eq!(ui["title"], "ViewDocs", "window title");
}

#[test]
fn f_desk_02_dragging_files_over_the_window_highlights_the_drop_zone_and_leaving_removes_it() {
    let mut app = App::launch();
    app.call("ui.dragOver", json!({ "paths": ["/tmp/a.docx"] }));
    app.wait("the highlight", |ui| text_of(ui, "drop-zone").contains("Release to open"));
    app.call("ui.dragLeave", json!({}));
    app.wait("no highlight", |ui| !text_of(ui, "drop-zone").contains("Release to open"));
    // A drag that carries no file is ignored: winit reports only files, so it is an empty list here
    app.call("ui.dragOver", json!({ "paths": [] }));
    assert!(!text_of(&app.inspect(), "drop-zone").contains("Release to open"), "text drags do not highlight");
}

#[test]
fn f_desk_24_go_to_opens_a_popover_jumps_to_a_page_and_shakes_on_a_wrong_number() {
    let mut app = App::launch();
    app.call("engine.execute", json!({ "command": "openFile", "path": "/tmp/report.docx" }));
    app.wait("the document", |ui| value(ui, "pager-input") == "1");
    app.call("ui.key", json!({ "key": "ControlOrMeta+g" }));
    let ui = app.wait("the popover", |ui| find(ui, "goto-popover").is_some());
    assert_eq!(find(&ui, "goto-input").unwrap()["placeholder"], "Page number", "page placeholder");
    app.call("ui.text", json!({ "text": "999" }));
    assert_eq!(value(&app.inspect(), "goto-input"), "999", "typed");
    app.call("ui.key", json!({ "key": "Enter" }));
    let ui = app.wait("the cleared field", |ui| value(ui, "goto-input").is_empty());
    assert_eq!(count(&ui, "goto-popover"), 1, "popover stays open on invalid input");
    app.call("ui.text", json!({ "text": "5" }));
    app.call("ui.key", json!({ "key": "Enter" }));
    app.wait("page 5", |ui| find(ui, "goto-popover").is_none() && value(ui, "pager-input") == "5");
    app.call("ui.key", json!({ "key": "ControlOrMeta+g" }));
    app.wait("the popover again", |ui| find(ui, "goto-popover").is_some());
    app.call("ui.key", json!({ "key": "Escape" }));
    app.wait("closed on Escape", |ui| find(ui, "goto-popover").is_none());
    assert_eq!(value(&app.inspect(), "pager-input"), "5");
}

#[test]
fn a_drop_of_two_real_files_reaches_the_app_with_their_paths() {
    let dir = std::env::temp_dir().join(format!("vd-spike-d-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let paths = [dir.join("one.docx"), dir.join("two words.pdf")];
    for path in &paths {
        std::fs::write(path, b"x").unwrap();
    }
    let text: Vec<&str> = paths.iter().filter_map(|p| Path::to_str(p)).collect();
    let mut app = App::launch();
    app.call("ui.dropFiles", json!({ "paths": text }));
    let ui = app.wait("two chips", |ui| count(ui, "file-chip") == 2);
    let shown: Vec<&str> =
        nodes(&ui).iter().filter(|n| n["id"] == "file-chip").filter_map(|n| n["label"].as_str()).collect();
    assert_eq!(shown, text);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pixel_at_equals_the_framebuffer() {
    let mut app = App::launch();
    let ui = app.inspect();
    let ppp = ui["pixelsPerPoint"].as_f64().unwrap();
    let bounds = &find(&ui, "swatch").unwrap()["bounds"];
    let at = |i: usize| bounds[i].as_f64().unwrap();
    let (x, y) = ((at(0) + at(2)) / 2.0 / ppp, (at(1) + at(3)) / 2.0 / ppp);
    let pixel = app.call("ui.pixelAt", json!({ "x": x, "y": y }));
    assert_eq!(pixel, json!([210, 40, 120, 255]), "the painted colour");
    let path = std::env::temp_dir().join(format!("vd-spike-d-{}.png", std::process::id()));
    app.call("ui.screenshot", json!({ "path": path }));
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    let offset = (((y * ppp) as u32 * info.width + (x * ppp) as u32) * 4) as usize;
    assert_eq!(data[offset..offset + 4], [210, 40, 120, 255], "the same pixel in the screenshot");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_wrong_token_is_refused() {
    let mut app = App::launch();
    let address = app.writer.peer_addr().unwrap();
    // The server handles one client at a time: release the first before the second connects
    app.writer.shutdown(std::net::Shutdown::Both).unwrap();
    let mut other = TcpStream::connect(address).unwrap();
    writeln!(other, "{}", json!({ "method": "auth", "params": { "token": "wrong" } })).unwrap();
    let mut reply = String::new();
    BufReader::new(other).read_line(&mut reply).unwrap();
    assert_eq!(reply, "", "closed without an answer");
}
