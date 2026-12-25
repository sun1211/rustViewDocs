//! The test build (ARCHITECTURE §17.4): the control channel, scripted services in the place of those that would open a
//! dialog or touch the user's clipboard, and the `VIEWDOCS_E2E_*` hooks. Only the feature `e2e` compiles this file.

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use eframe::egui::{Context, Theme, Ui};
use serde_json::{Map, Value, json};
use vd_contracts::{AppTheme, EngineStatus, OpenDocument, OpenDocuments, PictureItem, ViewSettings};
use vd_control::{Control, Host, Recorded, Reply};
use vd_feature_documents::OpenState;
use vd_feature_engine::RemoteEngine;
use vd_feature_render::Pictures;
use vd_feature_slide_show::Show;
use vd_feature_view::View;
use vd_formats::{LimitOverrides, resolve_limits};
use vd_kernel::{Kernel, ReadView};
use vd_platform::fake::{
    FakeClipboard, FakeDialogs, FakeLinkLauncher, FakeMediaPlayer, FakeNativeMenu, FakePower, FakeSystemTheme,
};
use vd_platform::native::resident_bytes;
use vd_platform::{
    Clipboard, EngineChild, EngineHost, EngineProcess, ExitListener, LogLevel, LogSink, MenuItem, Platform, PowerEvent,
};

use crate::app::{App, Error, Setup, assemble};

/// A test hook of the environment.
fn hook(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// The value of a hook; one that cannot be read must stop the test, not be ignored.
fn parsed<T: FromStr>(name: &str) -> Result<Option<T>, Error> {
    hook(name).map(|value| value.parse().map_err(|_| format!("bad {name}").into())).transpose()
}

/// Whether the engine process is to die at its start.
#[must_use]
pub fn is_engine_broken() -> bool {
    hook("VIEWDOCS_E2E_ENGINE_CRASH").as_deref() == Some("boot")
}

/// The limits and waiting times of this run (`$SRC` `VIEWDOCS_E2E_LIMITS`, `VIEWDOCS_E2E_RELEASE_MS`).
fn hooked(mut setup: Setup) -> Result<Setup, Error> {
    // Only what a hook names is changed
    if let Some(value) = parsed::<Value>("VIEWDOCS_E2E_LIMITS")? {
        setup.limits = resolve_limits(setup.limits, &overrides(&value)?);
    }
    // Waiting half a minute would only make a test slow
    if let Some(ms) = parsed("VIEWDOCS_E2E_RELEASE_MS")? {
        setup.hidden_delay = Duration::from_millis(ms);
    }
    Ok(setup)
}

/// `{"maxFileBytes": 1000}`. A name that is not known would make a test check nothing.
fn overrides(value: &Value) -> Result<LimitOverrides, Error> {
    let mut limits = LimitOverrides::default();
    for (name, value) in value.as_object().into_iter().flatten() {
        // The names of `OpenLimits`
        let limit = match name.as_str() {
            "maxFileBytes" => &mut limits.max_file_bytes,
            "softFileBytes" => &mut limits.soft_file_bytes,
            "maxOpenMillis" => &mut limits.max_open_millis,
            "maxPages" => &mut limits.max_pages,
            "maxBitmapSide" => &mut limits.max_bitmap_side,
            "maxRenderScale" => &mut limits.max_render_scale,
            "maxCellWindow" => &mut limits.max_cell_window,
            "maxSearchResults" => &mut limits.max_search_results,
            "maxMediaBytes" => &mut limits.max_media_bytes,
            // Of the package
            "maxZipEntries" => &mut limits.max_zip_entries,
            "maxPartBytes" => &mut limits.max_part_bytes,
            "maxTotalBytes" => &mut limits.max_total_bytes,
            "maxCompressionRatio" => &mut limits.max_compression_ratio,
            "maxXmlDepth" => &mut limits.max_xml_depth,
            "maxXmlNodes" => &mut limits.max_xml_nodes,
            "maxDecodedImageBytes" => &mut limits.max_decoded_image_bytes,
            _ => return Err(format!("VIEWDOCS_E2E_LIMITS: no limit {name}").into()),
        };
        // A value that is no number changes nothing, as in settings
        *limit = value.as_f64();
    }
    Ok(limits)
}

/// The app with the channel beside it.
pub struct Driven {
    app: App,
    /// Without a token in the environment the build is an ordinary app, for a person to try.
    control: Option<Control>,
    services: Services,
}

/// What a test scripts and reads.
struct Services {
    dialogs: Arc<FakeDialogs>,
    clipboard: Arc<FakeClipboard>,
    links: Arc<FakeLinkLauncher>,
    power: Arc<FakePower>,
    theme: Arc<FakeSystemTheme>,
    menu: Arc<FakeNativeMenu>,
    engines: Arc<WatchedEngines>,
    log: Arc<WatchedLog>,
    engine: Arc<RemoteEngine>,
}

/// Builds the app of a test run.
pub fn build(ctx: &Context, mut platform: Platform, setup: Setup) -> Result<Driven, Error> {
    let port = parsed("VIEWDOCS_CONTROL_PORT")?.unwrap_or(0);
    let token = hook("VIEWDOCS_CONTROL_TOKEN");
    // Scripted, or a dialog would wait for a person and the clipboard of the user would change
    let (dialogs, clipboard) = (Arc::new(FakeDialogs::default()), Arc::new(FakeClipboard::default()));
    let (links, power) = (Arc::new(FakeLinkLauncher::default()), Arc::new(FakePower::default()));
    platform.dialogs = dialogs.clone();
    platform.clipboard = clipboard.clone();
    platform.links = links.clone();
    // No player of this computer opens during a test
    platform.media = Arc::new(FakeMediaPlayer::default());
    platform.power = power.clone();
    // A test reads and clicks the menu here, and the window keeps the size that it was given
    let menu = Arc::new(FakeNativeMenu::default());
    platform.menu = menu.clone();
    // Not the theme of this computer: the pictures of a test must not depend on it
    let is_dark = hook("VIEWDOCS_E2E_SCHEME").as_deref() == Some("dark");
    let theme = FakeSystemTheme::default();
    theme.set(if is_dark { AppTheme::Dark } else { AppTheme::Light });
    let theme = Arc::new(theme);
    platform.theme = theme.clone();
    // The real ones, watched
    let engines = Arc::new(WatchedEngines { host: platform.engine_host.clone(), started: Mutex::default() });
    let log = Arc::new(WatchedLog { sink: platform.log.clone(), errors: Mutex::default() });
    platform.engine_host = engines.clone();
    platform.log = log.clone();
    if let Some(path) = hook("VIEWDOCS_E2E_PICK") {
        dialogs.answer(Some(vec![PathBuf::from(path)]));
    }
    let (app, engine) = assemble(ctx, platform, hooked(setup)?)?;
    let control = token.map(|token| Control::start(ctx, port, token)).transpose()?;
    if let Some(control) = &control {
        // Known before the first frame: a new install saves the theme it starts with
        control.recorded().set_system_theme(if is_dark { Theme::Dark } else { Theme::Light });
    }
    let services = Services { dialogs, clipboard, links, power, theme, menu, engines, log, engine };
    Ok(Driven { app, control, services })
}

impl eframe::App for Driven {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.app.logic(ctx, frame);
        // After the app's own turn, so that "settled" means this moment
        if let Some(control) = &self.control {
            let recorded = control.recorded();
            control.run(&mut Turn { app: &mut self.app, services: &self.services, recorded });
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
    }
}

/// The app during one turn of its loop.
struct Turn<'a> {
    app: &'a mut App,
    services: &'a Services,
    recorded: Recorded,
}

impl Host for Turn<'_> {
    fn kernel(&mut self) -> &mut Kernel {
        self.app.kernel_mut()
    }

    fn state(&self) -> Value {
        state(&self.app.read())
    }

    fn call(&mut self, method: &str, params: &Value) -> Option<Reply> {
        // The names of ARCHITECTURE §17.4
        let services = self.services;
        let answer = match method {
            "platform.fake.pick" => services.pick(params),
            // What `egui` copied and what the app did is one clipboard
            "platform.fake.clipboard" => {
                self.recorded.take_copied().iter().for_each(|text| drop(services.clipboard.write_text(text)));
                json!(services.clipboard.text())
            }
            "platform.fake.links" => json!(services.links.opened()),
            // Asked of the window: `true` for each entry, `false` for each end
            "platform.fake.fullScreen" => json!(self.recorded.full_screen()),
            "platform.fake.menu" => services.menu(),
            "platform.fake.menuClick" => {
                params["id"].as_str().into_iter().for_each(|id| services.menu.click(id));
                Value::Null
            }
            "platform.fake.power" => return Some(services.emit_power(params)),
            "platform.fake.theme" => {
                let is_dark = params["theme"].as_str() == Some("dark");
                self.recorded.set_system_theme(if is_dark { Theme::Dark } else { Theme::Light });
                Value::Null
            }
            "platform.fake.motion" => {
                services.theme.reduce_motion(params["reduced"] == json!(true));
                Value::Null
            }
            "platform.smallestWindow" => smallest_window(),
            // These two can fail
            "engine.kill" => return Some(services.engines.kill()),
            "app.metrics" => services.metrics(&self.app.read()),
            _ => return None,
        };
        Some(Ok(answer))
    }
}

impl Services {
    /// `paths` is the answer of the next picker; without it the user cancels.
    fn pick(&self, params: &Value) -> Value {
        let paths = params["paths"].as_array();
        // Whatever is no text is no path
        let paths = paths.map(|paths| paths.iter().filter_map(Value::as_str).map(PathBuf::from).collect());
        self.dialogs.answer(paths);
        Value::Null
    }

    /// The menu bar as it is now: the name of each menu and its entries.
    fn menu(&self) -> Value {
        let entry = |item: &MenuItem| match item {
            MenuItem::Command { id, label, accelerator } => {
                Some(json!({ "id": id, "label": label, "accelerator": accelerator }))
            }
            // A line between entries has no name
            MenuItem::Separator => None,
        };
        let newest = self.menu.installed().pop();
        // No menu yet is an empty bar
        let menus = newest.into_iter().flat_map(|model| model.menus);
        menus
            .map(
                |menu| json!({ "label": menu.label, "items": menu.items.iter().filter_map(entry).collect::<Vec<_>>() }),
            )
            .collect()
    }

    fn emit_power(&self, params: &Value) -> Reply {
        // A minute without input, or what the system says at once
        match params["event"].as_str() {
            Some("suspend") => self.power.emit(PowerEvent::Suspend),
            Some("lock") => self.power.emit(PowerEvent::LockScreen),
            Some("idle") => self.power.set_idle_seconds(params["seconds"].as_u64().unwrap_or(0)),
            _ => return Err("unknown event".to_owned()),
        }
        // The listeners have posted their commands by now
        Ok(Value::Null)
    }

    fn metrics(&self, view: &ReadView) -> Value {
        let engine = self.engines.newest().and_then(|process| resident_bytes(process.id()));
        // The engine may be gone, then it has no numbers
        let stats = self.engine.stats().ok();
        json!({
            "engineStarts": self.engines.count(),
            "engineRss": engine,
            "rss": resident_bytes(std::process::id()),
            "documents": stats.as_ref().map(|stats| stats.documents),
            "pictureBytes": stats.as_ref().map(|stats| stats.picture_bytes),
            "mediaBytes": stats.as_ref().map(|stats| stats.media_bytes),
            // Asked of the engine since the start, and now
            "renders": self.engine.renders(),
            "waiting": self.engine.foreground(),
            "pages": view.slice::<Pictures>().map_or(0, Pictures::count),
            "errors": lock(&self.log.errors).clone(),
        })
    }
}

/// The state that tests look at, one key per feature. Never a path or a password.
fn state(view: &ReadView) -> Value {
    let documents = view.slice::<OpenDocuments>().cloned().unwrap_or_default();
    let opening = view.slice::<OpenState>();
    // In the order of the tabs
    let list: Vec<Value> = documents.list.iter().map(|document| document_state(view, document)).collect();
    // Added to when a test needs more
    let mut state = Map::new();
    state.insert("engine".into(), json!(view.slice::<EngineStatus>().map(|status| format!("{status:?}"))));
    state.insert("settings".into(), json!(view.slice::<ViewSettings>()));
    state.insert(
        "documents".into(),
        json!({
            "list": list,
            "active": documents.active.map(|id| id.0),
            "opening": opening.map_or(0, |state| state.opening.len()),
            "hasFailed": opening.is_some_and(|state| state.failure.is_some()),
            // Another number for each failure
            "failure": opening.and_then(|state| state.failure.as_ref()).map(|failure| failure.number),
        }),
    );
    // Where the slide show is; no key while none runs
    let show = view.slice::<Show>().and_then(|show| show.running.as_ref());
    let show = show.map(|show| json!({ "slide": show.step.slide, "click": show.step.click }));
    state.extend(show.map(|show| ("show".to_owned(), show)));
    // A missing key is `null` for whoever asks
    Value::Object(state)
}

fn document_state(view: &ReadView, document: &OpenDocument) -> Value {
    let shown = view.document::<View>(document.id);
    // The longest side of a picture of a whole page, in pixels
    let side = |view: &View, item: &PictureItem| {
        let size = view.sizes.get(usize::try_from(item.index).ok()?)?;
        Some(size.w.max(size.h) * item.scale)
    };
    let largest = shown.map(|view| {
        let whole = view.pictures.iter().filter(|item| item.area.is_none());
        whole.filter_map(|item| side(view, item)).fold(0.0, f64::max)
    });
    // What the top bar shows
    json!({
        "id": document.id.0,
        "name": document.name,
        "kind": document.kind,
        "count": document.count,
        // Where the reader is
        "page": shown.map(|view| view.current),
        "zoom": shown.map(|view| view.zoom),
        "sheet": shown.map(|view| view.sheet),
        "largestPicture": largest,
    })
}

/// The engine processes, so that a test can end one.
struct WatchedEngines {
    host: Arc<dyn EngineHost>,
    started: Mutex<Vec<Arc<dyn EngineProcess>>>,
}

impl WatchedEngines {
    fn newest(&self) -> Option<Arc<dyn EngineProcess>> {
        lock(&self.started).last().cloned()
    }

    fn count(&self) -> usize {
        lock(&self.started).len()
    }

    fn kill(&self) -> Reply {
        let process = self.newest().ok_or("no engine has started")?;
        process.kill().map_err(|error| error.kind().to_owned())?;
        Ok(Value::Null)
    }
}

impl EngineHost for WatchedEngines {
    fn spawn(&self, on_exit: ExitListener) -> vd_platform::Result<EngineChild> {
        let mut child = self.host.spawn(on_exit)?;
        // The app and the test hold the same process
        let process: Arc<dyn EngineProcess> = Arc::from(child.process);
        child.process = Box::new(Held(process.clone()));
        lock(&self.started).push(process);
        Ok(child)
    }
}

struct Held(Arc<dyn EngineProcess>);

impl EngineProcess for Held {
    fn id(&self) -> u32 {
        self.0.id()
    }

    fn kill(&self) -> vd_platform::Result<()> {
        self.0.kill()
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // The app lets go of an engine to end it, and the test still holds it
        self.0.kill().ok();
    }
}

/// The log as it is, with the errors kept: every suite ends with none.
struct WatchedLog {
    sink: Arc<dyn LogSink>,
    errors: Mutex<Vec<String>>,
}

impl LogSink for WatchedLog {
    fn write(&self, level: LogLevel, line: &str) {
        // Lines are redacted before they come here
        if level == LogLevel::Error {
            lock(&self.errors).push(line.to_owned());
        }
        self.sink.write(level, line);
    }
}

/// A lock that a panic elsewhere does not take away.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the system is told about the smallest size, in device pixels; `null` where nobody can be asked.
#[cfg(any(windows, target_os = "linux"))]
fn smallest_window() -> Value {
    json!(vd_platform::native::smallest_window())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn smallest_window() -> Value {
    Value::Null
}
