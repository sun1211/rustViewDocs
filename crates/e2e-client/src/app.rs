//! The app under test: the built program, its window and its data folder.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::connection::Connection;
use crate::node::Tree;
use crate::{Node, Result, check};

/// The size of the window's content that v1.0 tests with.
const CONTENT: (f64, f64) = (1280.0, 828.0);
const START_LIMIT: Duration = Duration::from_secs(30);
const END_LIMIT: Duration = Duration::from_secs(10);
/// How often a condition is looked at.
const LOOK: Duration = Duration::from_millis(20);
/// The longest wait for a condition, unless a helper says otherwise.
pub(crate) const LIMIT: Duration = Duration::from_secs(12);

/// How the app is started.
#[derive(Clone, Default)]
pub struct Launch {
    /// The test hooks of §17.4.
    pub env: Vec<(&'static str, String)>,
    /// Arguments, for documents that are opened at the start.
    pub args: Vec<String>,
    /// With the data folder of the run before: what quitting and opening again does.
    pub keep_data: bool,
    /// The system is dark; light by default, whatever the computer is set to.
    pub is_dark: bool,
    /// Pixels per point of a suite that is about one scale; the others run at the scale of the run.
    pub scale: Option<f64>,
}

/// The running app.
pub struct App {
    program: PathBuf,
    /// Where data folders are made.
    work: PathBuf,
    data_dir: PathBuf,
    scale: f64,
    runs: usize,
    running: Option<Running>,
}

struct Running {
    child: Child,
    connection: Connection,
    /// Every line the app wrote to its error output.
    errors: Receiver<String>,
    /// What it prints. A run that follows it prints to the same place.
    printed: Receiver<String>,
    token: String,
}

impl App {
    pub(crate) fn new(program: &Path, work: &Path, scale: f64) -> Self {
        let work = work.to_path_buf();
        Self { program: program.to_path_buf(), data_dir: work.clone(), work, scale, runs: 0, running: None }
    }

    /// Starts the app and waits for its first screen, in a window of the size the tests expect.
    pub fn launch(&mut self, options: &Launch) -> Result {
        self.quit()?;
        self.runs += 1;
        if !options.keep_data {
            self.data_dir = self.work.join(format!("data-{}", self.runs));
            std::fs::create_dir_all(&self.data_dir).map_err(|error| error.to_string())?;
        }
        // The token only keeps other programs out by accident
        let token = format!("{}-{}", std::process::id(), self.runs);
        let mut command = Command::new(&self.program);
        command.args(&options.args).env("VIEWDOCS_DATA_DIR", &self.data_dir);
        command.env("VIEWDOCS_CONTROL_PORT", "0").env("VIEWDOCS_CONTROL_TOKEN", &token);
        command.env("VIEWDOCS_E2E_SCHEME", if options.is_dark { "dark" } else { "light" });
        // Last, so that a test may replace what is above
        command.envs(options.env.iter().map(|(name, value)| (*name, value.as_str())));
        self.running = Some(start(command, &token)?);
        // The first screen, then the size: a layout depends on it
        self.call("ui.waitFrame", &Value::Null)?;
        self.call("ui.setScale", &json!({ "scale": self.scale }))?;
        self.resize(CONTENT.0, CONTENT.1)
    }

    /// Closes the app and starts it again with the same data folder.
    pub fn relaunch(&mut self, options: &Launch) -> Result {
        self.launch(&Launch { keep_data: true, ..options.clone() })
    }

    /// Closes the window, as its close button does, and waits until the program has ended.
    pub fn quit(&mut self) -> Result {
        let Some(mut running) = self.running.take() else { return Ok(()) };
        // Said by the app or not, the program has to end
        running.connection.call("app.quit", &Value::Null).ok();
        // Settings are written before it ends
        let start = Instant::now();
        loop {
            if let Some(status) = running.child.try_wait().map_err(|error| error.to_string())? {
                let errors: Vec<String> = running.errors.try_iter().collect();
                return check(status.success(), format!("the app ended with {status}: {}", errors.join("\n")));
            }
            if start.elapsed() > END_LIMIT {
                running.child.kill().ok();
                running.child.wait().ok();
                return Err("the app did not end".to_owned());
            }
            std::thread::sleep(LOOK);
        }
    }

    /// The app has been told to start itself again: waits until the old run has ended, and drives the new one. Call
    /// [`App::end_restarted`] when done with it: it is no child of this program.
    pub fn follow_restart(&mut self) -> Result {
        let running = self.running.as_mut().ok_or("the app is not running")?;
        let status = running.child.wait().map_err(|error| error.to_string())?;
        check(status.success(), format!("the app ended with {status}"))?;
        // The same data folder, token and output
        running.connection = connect(&running.printed, &running.token)?;
        self.call("ui.waitFrame", &Value::Null).map(drop)
    }

    /// Closes the run that followed another one, and waits until it is gone.
    pub fn end_restarted(&mut self) -> Result {
        let Some(mut running) = self.running.take() else { return Ok(()) };
        running.connection.call("app.quit", &Value::Null).ok();
        // Its output ends with it
        match running.printed.recv_timeout(END_LIMIT) {
            Err(RecvTimeoutError::Disconnected) => Ok(()),
            other => Err(format!("the new run did not end: {other:?}")),
        }
    }

    #[must_use]
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// The process of the running app.
    #[must_use]
    pub fn pid(&self) -> Option<u32> {
        self.running.as_ref().map(|running| running.child.id())
    }

    /// The data folder of the running app.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// What went wrong without a test noticing: errors in the log, panics, lines on the error output.
    pub fn problems(&mut self) -> Result<Vec<String>> {
        // The app remembers its error lines
        let metrics = self.metrics()?;
        let logged = metrics["errors"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned);
        let mut problems: Vec<String> = logged.collect();
        let printed = self.running.iter().flat_map(|running| running.errors.try_iter());
        problems.extend(printed.filter(|line| line.contains("panic")));
        Ok(problems)
    }

    pub fn metrics(&mut self) -> Result<Value> {
        self.call("app.metrics", &Value::Null)
    }

    /// Any method of the channel.
    pub fn call(&mut self, method: &str, params: &Value) -> Result<Value> {
        let running = self.running.as_mut().ok_or("the app is not running")?;
        running.connection.call(method, params)
    }

    /// Runs a command of the app, as a menu item does.
    pub fn execute(&mut self, command: &str, params: Value) -> Result<Value> {
        self.call("engine.execute", &json!({ "command": command, "params": params }))
    }

    /// The state of one feature.
    pub fn state(&mut self, feature: &str) -> Result<Value> {
        self.call("state.inspect", &json!({ "feature": feature }))
    }

    /// The window: its title, `size` in points and `scale`.
    pub fn window(&mut self) -> Result<Value> {
        let mut inspected = self.call("ui.inspect", &Value::Null)?;
        // The elements have helpers of their own
        inspected["nodes"] = Value::Null;
        Ok(inspected)
    }

    pub(crate) fn tree(&mut self) -> Result<Tree> {
        Ok(Tree::read(&self.call("ui.inspect", &Value::Null)?))
    }

    /// Every element of the window.
    pub fn nodes(&mut self) -> Result<Vec<Node>> {
        Ok(self.tree()?.0)
    }

    /// Waits until nothing is queued, running or drawn.
    pub fn settle(&mut self) -> Result {
        self.call("ui.waitSettled", &Value::Null).map(drop)
    }

    /// Looks again and again until `is_so` holds. The error says what was waited for.
    pub fn wait_until(
        &mut self,
        what: &str,
        limit: Duration,
        mut is_so: impl FnMut(&mut Self) -> Result<bool>,
    ) -> Result {
        // Looked at before the first pause
        let start = Instant::now();
        while !is_so(self)? {
            check(start.elapsed() < limit, format!("timeout: {what}"))?;
            std::thread::sleep(LOOK);
        }
        Ok(())
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // A test that failed half-way leaves no window behind
        if let Some(mut running) = self.running.take() {
            running.child.kill().ok();
            running.child.wait().ok();
        }
    }
}

/// Starts the program and connects to the port it prints.
fn start(mut command: Command, token: &str) -> Result<Running> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot start the app: {error}"))?;
    // Both streams are read from the start, or the app could block on a full pipe
    let errors = lines(child.stderr.take());
    let printed = lines(child.stdout.take());
    // It prints its port when it listens
    match connect(&printed, token) {
        Ok(connection) => Ok(Running { child, connection, errors, printed, token: token.to_owned() }),
        Err(error) => {
            // Never leave it running alone
            child.kill().ok();
            child.wait().ok();
            Err(format!("{error}: {}", errors.try_iter().collect::<Vec<_>>().join("\n")))
        }
    }
}

/// The connection to the app that prints its port next.
fn connect(printed: &Receiver<String>, token: &str) -> Result<Connection> {
    // It does so when it listens
    let line = printed.recv_timeout(START_LIMIT).map_err(|_| "the app has not opened its control channel")?;
    Connection::open(line.trim_start_matches("control listening "), token)
}

/// The lines of a stream, read on a thread of their own so that the app never waits for a reader.
fn lines(stream: Option<impl Read + Send + 'static>) -> Receiver<String> {
    // Ends with the stream
    let (send, receive) = channel();
    if let Some(stream) = stream {
        std::thread::spawn(move || {
            // Until the stream ends; nobody has to listen
            for line in BufReader::new(stream).lines().map_while(std::io::Result::ok) {
                send.send(line).ok();
            }
        });
    }
    receive
}
