//! L4: test-only control channel (ARCHITECTURE §17.4): loopback TCP, one JSON object per line, `auth` first.
//! An `egui` plugin puts input into a frame and reads the accessibility tree after it; what needs the app itself runs in
//! the app's own loop. Only a build with the feature `e2e` contains this crate (I14).

mod input;
mod plugin;
mod server;
mod tree;

use std::net::TcpListener;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::Context;
use serde_json::{Value, json};
use vd_contracts::Origin;
use vd_kernel::{CommandRequest, Kernel};

pub use plugin::Recorded;
use plugin::{Plugin, Shared};

/// The answer to one request: a value, or the reason in words.
pub type Reply = Result<Value, String>;

/// What the channel asks the app for.
pub trait Host {
    fn kernel(&mut self) -> &mut Kernel;

    /// The state as JSON, one key per feature.
    fn state(&self) -> Value;

    /// The methods only the app can answer (`platform.fake.*`, `engine.kill`, its part of `app.metrics`); `None` for one
    /// it does not know.
    fn call(&mut self, method: &str, params: &Value) -> Option<Reply>;
}

/// A request that waits for the app's loop.
struct Asked {
    method: String,
    params: Value,
    answer: Sender<Reply>,
}

/// The running channel.
pub struct Control {
    shared: Arc<Shared>,
    asked: Receiver<Asked>,
}

impl Control {
    /// Listens on this computer only, and prints the port (0 lets the system choose one).
    pub fn start(ctx: &Context, port: u16, token: String) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let shared = Arc::new(Shared::default());
        ctx.add_plugin(Plugin(Arc::clone(&shared)));
        // The tree is only built for a screen reader otherwise
        ctx.enable_accesskit();
        println!("control listening {}", listener.local_addr()?);
        // The app answers between frames, the rest needs no app
        let (send, asked) = channel();
        let server = server::Server { shared: Arc::clone(&shared), ctx: ctx.clone(), app: Mutex::new(send), token };
        std::thread::spawn(move || server.run(&listener));
        Ok(Self { shared, asked })
    }

    /// Where the plugin puts what `egui` would have given to the system.
    #[must_use]
    pub fn recorded(&self) -> Recorded {
        Recorded(Arc::clone(&self.shared))
    }

    /// Runs what was asked for. Called in every turn of the app's loop, after the kernel has run.
    pub fn run(&self, host: &mut dyn Host) {
        let run = |Asked { method, params, answer }| (answer, app_call(&method, &params, host));
        let answers: Vec<_> = self.asked.try_iter().map(run).collect();
        let is_settled = host.kernel().is_settled();
        self.shared.lock().is_kernel_settled = is_settled;
        // Only now: whoever is answered may ask at once whether the app is at rest
        for (answer, reply) in answers {
            // Nobody waits any more when the test has ended
            answer.send(reply).ok();
        }
        self.shared.changed.notify_all();
    }
}

/// The methods that run between two frames.
fn app_call(method: &str, params: &Value, host: &mut dyn Host) -> Reply {
    match method {
        "engine.commands" => {
            let commands = host.kernel().commands();
            Ok(commands.map(|command| json!(command.id)).collect())
        }
        "engine.execute" => {
            let id = params["command"].as_str().ok_or("missing command")?;
            let request = CommandRequest::named(id, params["params"].clone());
            // The kind only, as in the log
            host.kernel().dispatch(request, Origin::Control).map_err(|error| error.kind().to_owned())
        }
        "state.inspect" => {
            let state = host.state();
            // One feature, or everything
            Ok(params["feature"].as_str().map_or(state.clone(), |feature| state[feature].clone()))
        }
        // What the composition root knows
        _ => host.call(method, params).unwrap_or_else(|| Err(format!("unknown method {method}"))),
    }
}

/// A lock that a panic elsewhere does not take away.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
