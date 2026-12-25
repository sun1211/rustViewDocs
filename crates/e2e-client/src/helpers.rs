//! What the specs do and look at, with the names of the v1.0 harness.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::app::LIMIT;
use crate::{App, Node, Result, check};

/// Opening a document may start the engine first.
const OPEN_LIMIT: Duration = Duration::from_secs(25);

impl App {
    // ── elements ─────────────────────────────────────────────────────────────────────────────────

    /// The first element with a test id.
    pub fn by_id(&mut self, id: &str) -> Result<Node> {
        self.tree()?.by_id(id).next().cloned().ok_or_else(|| format!("no element {id}"))
    }

    /// Every element with a test id.
    pub fn all_by_id(&mut self, id: &str) -> Result<Vec<Node>> {
        Ok(self.tree()?.by_id(id).cloned().collect())
    }

    /// Every element of a role, for the parts that have no test id.
    pub fn all_by_role(&mut self, role: &str) -> Result<Vec<Node>> {
        Ok(self.tree()?.0.into_iter().filter(|node| node.role() == role).collect())
    }

    /// How many elements have a test id.
    pub fn count(&mut self, id: &str) -> Result<usize> {
        Ok(self.tree()?.by_id(id).count())
    }

    /// What the first element with a test id says, with everything in it; nothing when there is none.
    pub fn text_of(&mut self, id: &str) -> Result<String> {
        let tree = self.tree()?;
        Ok(tree.by_id(id).next().map(|node| tree.text_of(node)).unwrap_or_default())
    }

    /// Waits until an element with this test id is there.
    pub fn wait_for(&mut self, id: &str) -> Result {
        self.wait_until(&format!("element {id}"), LIMIT, |app| Ok(app.count(id)? > 0))
    }

    /// Waits until no element with this test id is there.
    pub fn wait_gone(&mut self, id: &str) -> Result {
        self.wait_until(&format!("no element {id}"), LIMIT, |app| Ok(app.count(id)? == 0))
    }

    /// Waits until an element says something.
    pub fn wait_text(&mut self, id: &str, part: &str) -> Result {
        let waited = self.wait_until(&format!("\"{part}\" in {id}"), LIMIT, |app| Ok(app.text_of(id)?.contains(part)));
        waited.map_err(|error| format!("{error}, it says \"{}\"", self.text_of(id).unwrap_or_default()))
    }

    // ── input ────────────────────────────────────────────────────────────────────────────────────

    /// Waits for the element and clicks its middle.
    pub fn click(&mut self, id: &str) -> Result {
        self.wait_for(id)?;
        self.input("ui.clickId", &json!({ "id": id }))
    }

    /// Clicks the `nth` element with this test id, counted from 0.
    pub fn click_nth(&mut self, id: &str, nth: usize) -> Result {
        self.input("ui.clickId", &json!({ "id": id, "nth": nth }))
    }

    /// Clicks the `nth` element with the middle button.
    pub fn click_middle(&mut self, id: &str, nth: usize) -> Result {
        self.input("ui.clickId", &json!({ "id": id, "nth": nth, "button": "middle" }))
    }

    /// Clicks inside an element, in points from its top left corner. `held` names modifiers (`Shift`).
    pub fn click_at(&mut self, id: &str, x: f64, y: f64, held: Option<&str>) -> Result {
        self.input("ui.clickId", &json!({ "id": id, "x": x, "y": y, "held": held }))
    }

    pub fn double_click(&mut self, id: &str) -> Result {
        self.input("ui.dblClickId", &json!({ "id": id }))
    }

    pub fn hover(&mut self, id: &str) -> Result {
        self.input("ui.hover", &json!({ "id": id }))
    }

    /// Moves the mouse to a place in the window.
    pub fn move_mouse(&mut self, x: f64, y: f64) -> Result {
        self.input("ui.hover", &json!({ "x": x, "y": y }))
    }

    /// Turns the wheel over an element; positive `dy` shows what is further down.
    pub fn wheel(&mut self, id: &str, dy: f64, held: Option<&str>) -> Result {
        self.input("ui.wheel", &json!({ "id": id, "dx": 0.0, "dy": dy, "held": held }))
    }

    /// Drags from a place inside an element.
    pub fn drag(&mut self, id: &str, from: (f64, f64), by: (f64, f64)) -> Result {
        self.input("ui.drag", &json!({ "id": id, "x": from.0, "y": from.1, "dx": by.0, "dy": by.1 }))
    }

    /// Presses a key: `Escape`, `ControlOrMeta+f`.
    pub fn press(&mut self, key: &str) -> Result {
        self.input("ui.key", &json!({ "key": key }))
    }

    /// Types into the element that has the focus.
    pub fn type_text(&mut self, text: &str) -> Result {
        self.input("ui.text", &json!({ "text": text }))
    }

    fn input(&mut self, method: &str, params: &Value) -> Result {
        self.call(method, params).map(drop)
    }

    // ── documents ────────────────────────────────────────────────────────────────────────────────

    /// The answer of the next file picker.
    pub fn pick(&mut self, paths: &[&Path]) -> Result {
        self.call("platform.fake.pick", &json!({ "paths": paths })).map(drop)
    }

    /// Opens a file through the scripted picker, with the button of the home screen or the key.
    pub fn open_file(&mut self, path: &Path) -> Result {
        // Scripted first: the picker is asked at once
        self.pick(&[path])?;
        if self.count("open-file-button")? > 0 {
            return self.click("open-file-button");
        }
        self.press("ControlOrMeta+o")
    }

    /// Files over the window, not let go yet.
    pub fn drag_over(&mut self, paths: &[&Path]) -> Result {
        self.input("ui.dragOver", &json!({ "paths": paths }))
    }

    /// The files are taken away again.
    pub fn drag_leave(&mut self) -> Result {
        self.input("ui.dragLeave", &Value::Null)
    }

    pub fn drop_files(&mut self, paths: &[&Path]) -> Result {
        self.input("ui.dropFiles", &json!({ "paths": paths }))
    }

    /// Waits until the top bar names this document.
    pub fn expect_document(&mut self, name: &str) -> Result {
        self.wait_until(&format!("the document {name}"), OPEN_LIMIT, |app| Ok(app.text_of("file-chip")?.contains(name)))
    }

    /// Opens a file and waits until its first page, grid or slide is there.
    pub fn open_and_wait(&mut self, path: &Path, name: &str, element: &str) -> Result {
        self.open_file(path)?;
        self.expect_document(name)?;
        self.wait_until(element, OPEN_LIMIT, |app| Ok(app.count(element)? > 0))?;
        // The notice about replaced fonts would cover the page
        self.dismiss_warnings()
    }

    /// Closes the notice about fonts or repairs, and those behind it, if there is one.
    pub fn dismiss_warnings(&mut self) -> Result {
        // It comes with the document, so once nothing happens it is there or will not come
        self.settle()?;
        while self.count("warnings-modal")? > 0 {
            self.click("warnings-ok")?;
            self.settle()?;
        }
        Ok(())
    }

    /// Closes every open document, so that the home screen shows.
    pub fn go_home(&mut self) -> Result {
        while self.count("file-chip")? > 0 {
            // A notice would cover the button
            self.dismiss_warnings()?;
            // One document at a time, as a user closes them
            self.click("file-chip")?;
            self.click("info-close-file")?;
            self.settle()?;
        }
        self.wait_for("empty-state")
    }

    /// Waits until the page box shows this number.
    pub fn expect_page(&mut self, page: usize) -> Result {
        let page = page.to_string();
        self.wait_until(&format!("page {page}"), LIMIT, |app| Ok(app.by_id("pager-input")?.value() == page))
    }

    // ── the window ───────────────────────────────────────────────────────────────────────────────

    /// Changes the size of the content and waits until the layout has it.
    pub fn resize(&mut self, width: f64, height: f64) -> Result {
        self.input("ui.resize", &json!({ "width": width, "height": height }))
    }

    /// The window goes to the task bar, or comes back.
    pub fn minimize(&mut self, is_minimized: bool) -> Result {
        self.input("ui.minimize", &json!({ "minimized": is_minimized }))
    }

    /// Pixels per point of the screen.
    pub fn set_scale(&mut self, scale: f64) -> Result {
        self.input("ui.setScale", &json!({ "scale": scale }))
    }

    /// The colour of one pixel, in points from the top left corner of an element.
    pub fn pixel_at(&mut self, id: &str, x: f64, y: f64) -> Result<[u8; 3]> {
        let colour = self.call("ui.pixelAt", &json!({ "id": id, "x": x, "y": y }))?;
        serde_json::from_value(colour).map_err(|error| error.to_string())
    }

    /// The bitmaps inside an element, each with its size and the left, top, width and height that it covers, in pixels.
    pub fn pictures_in(&mut self, id: &str, nth: usize) -> Result<Vec<([f64; 2], [f64; 4])>> {
        let scale = self.window()?["scale"].as_f64().ok_or("no scale")?;
        // Where the element is, in pixels
        let element = self.all_by_id(id)?.get(nth).and_then(Node::bounds).ok_or_else(|| format!("no {id} {nth}"))?;
        let [left, top, width, height] = element.map(|side| side * scale);
        let pictures = self.call("ui.pictures", &Value::Null)?;
        let mut found = Vec::new();
        for picture in pictures.as_array().into_iter().flatten() {
            let read = |key: &str| serde_json::from_value::<Vec<f64>>(picture[key].clone()).ok();
            let size = read("size").and_then(|size| size.try_into().ok()).ok_or("no size")?;
            let place: [f64; 4] = read("place").and_then(|place| place.try_into().ok()).ok_or("no place")?;
            // By its middle: a tile may reach a pixel past the page
            let (x, y) = (place[0] + place[2] / 2.0, place[1] + place[3] / 2.0);
            if x > left && x < left + width && y > top && y < top + height {
                found.push((size, place));
            }
        }
        Ok(found)
    }

    /// The window as a PNG file.
    pub fn screenshot(&mut self) -> Result<Vec<u8>> {
        let answer = self.call("ui.screenshot", &Value::Null)?;
        let text = answer.as_str().unwrap_or_default().as_bytes();
        // Two hexadecimal digits per byte
        let digit = |byte: u8| (byte as char).to_digit(16);
        let byte = |pair: &[u8]| Some((digit(*pair.first()?)? * 16 + digit(*pair.get(1)?)?) as u8);
        text.chunks(2).map(byte).collect::<Option<Vec<u8>>>().ok_or_else(|| "bad picture".to_owned())
    }

    /// Saves the window for a person to look at.
    pub fn shot(&mut self, path: &Path) -> Result {
        let picture = self.screenshot()?;
        std::fs::write(path, picture).map_err(|error| error.to_string())
    }

    // ── the system around it ─────────────────────────────────────────────────────────────────────

    /// What the app has put on the clipboard.
    pub fn clipboard_text(&mut self) -> Result<String> {
        let text = self.call("platform.fake.clipboard", &Value::Null)?;
        Ok(text.as_str().unwrap_or_default().to_owned())
    }

    /// The addresses the app has asked the system to open.
    pub fn opened_links(&mut self) -> Result<Vec<String>> {
        let links = self.call("platform.fake.links", &Value::Null)?;
        serde_json::from_value(links).map_err(|error| error.to_string())
    }

    /// What the app has asked of the window: full screen, or back.
    pub fn full_screen_wishes(&mut self) -> Result<Vec<bool>> {
        let wishes = self.call("platform.fake.fullScreen", &Value::Null)?;
        serde_json::from_value(wishes).map_err(|error| error.to_string())
    }

    /// Kills the engine process, as a crash does.
    pub fn kill_engine(&mut self) -> Result {
        self.call("engine.kill", &Value::Null).map(drop)
    }

    /// Fails unless the window is `width` by `height` points.
    pub fn expect_size(&mut self, width: f64, height: f64) -> Result {
        let window = self.window()?;
        let is = |index: usize, side: f64| window["size"][index].as_f64().is_some_and(|size| (size - side).abs() < 1.0);
        check(is(0, width) && is(1, height), format!("the window is {}", window["size"]))
    }
}
