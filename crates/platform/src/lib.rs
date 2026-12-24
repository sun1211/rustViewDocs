//! L1: OS services behind traits, with fakes (ARCHITECTURE §7.4). The only crate, with `apps/viewdocs`, that
//! touches the file system, processes and OS APIs. Traits decide nothing; policy lives above (RULES §3 rule 2).

mod clipboard;
mod clock;
mod dialogs;
mod engine_host;
mod file_source;
mod font_provider;
mod key_value_store;
mod link_launcher;
mod log_sink;
mod media_player;
mod native_menu;
mod paths;
mod power;
mod single_instance;
mod system_theme;

#[cfg(feature = "fake")]
pub mod fake;
pub mod native;

use std::sync::Arc;

pub use clipboard::Clipboard;
pub use clock::Clock;
pub use dialogs::{Dialogs, PickRequest};
pub use engine_host::{EngineChild, EngineExit, EngineHost, EngineProcess, ExitListener};
pub use file_source::{ChangeListener, FileSource, OpenedFile, WatchHandle};
pub use font_provider::FontProvider;
pub use key_value_store::KeyValueStore;
pub use link_launcher::LinkLauncher;
pub use log_sink::{LogLevel, LogSink};
pub use media_player::MediaPlayer;
pub use native_menu::{Menu, MenuItem, MenuListener, MenuModel, NativeMenu};
pub use paths::Paths;
pub use power::{Power, PowerEvent, PowerListener};
pub use single_instance::{ArgsListener, InstanceRole, SingleInstance};
pub use system_theme::SystemTheme;

/// Every platform operation fails with the app's typed errors.
pub type Result<T> = std::result::Result<T, vd_contracts::EngineError>;

/// The one bundle of OS services the kernel is given; each field is native or a fake.
#[derive(Clone)]
pub struct Platform {
    pub files: Arc<dyn FileSource>,
    pub dialogs: Arc<dyn Dialogs>,
    pub engine_host: Arc<dyn EngineHost>,
    pub fonts: Arc<dyn FontProvider>,
    pub links: Arc<dyn LinkLauncher>,
    pub media: Arc<dyn MediaPlayer>,
    pub clipboard: Arc<dyn Clipboard>,
    pub store: Arc<dyn KeyValueStore>,
    pub single_instance: Arc<dyn SingleInstance>,
    pub power: Arc<dyn Power>,
    pub theme: Arc<dyn SystemTheme>,
    pub menu: Arc<dyn NativeMenu>,
    pub log: Arc<dyn LogSink>,
    pub clock: Arc<dyn Clock>,
    pub paths: Arc<dyn Paths>,
}
