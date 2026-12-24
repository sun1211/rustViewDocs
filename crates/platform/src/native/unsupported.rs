//! The services of later steps (macOS in P4-07): each says it is not available here.

use std::path::PathBuf;

use vd_contracts::{AppTheme, EngineError};

use crate::{
    ArgsListener, Clipboard, Dialogs, InstanceRole, LinkLauncher, MenuListener, MenuModel, NativeMenu, PickRequest,
    Power, PowerListener, Result, SingleInstance, SystemTheme,
};

fn unsupported<T>(feature: &str) -> Result<T> {
    Err(EngineError::UnsupportedOnPlatform { feature: feature.to_owned() })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnsupportedDialogs;

impl Dialogs for UnsupportedDialogs {
    fn pick_files(&self, _request: &PickRequest) -> Result<Option<Vec<PathBuf>>> {
        unsupported("dialogs")
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnsupportedLinkLauncher;

impl LinkLauncher for UnsupportedLinkLauncher {
    fn open(&self, _url: &str) -> Result<()> {
        unsupported("links")
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnsupportedClipboard;

impl Clipboard for UnsupportedClipboard {
    fn write_text(&self, _text: &str) -> Result<()> {
        unsupported("clipboard")
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnsupportedSingleInstance;

impl SingleInstance for UnsupportedSingleInstance {
    fn acquire(&self, _args: &[String], _on_args: ArgsListener) -> Result<InstanceRole> {
        unsupported("single-instance")
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnsupportedPower;

impl Power for UnsupportedPower {
    fn subscribe(&self, _listener: PowerListener) -> Result<()> {
        unsupported("power")
    }

    fn idle_seconds(&self) -> Result<u64> {
        unsupported("power")
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnsupportedSystemTheme;

impl SystemTheme for UnsupportedSystemTheme {
    fn theme(&self) -> Result<AppTheme> {
        unsupported("system-theme")
    }

    fn is_motion_reduced(&self) -> Result<bool> {
        unsupported("system-theme")
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnsupportedNativeMenu;

impl NativeMenu for UnsupportedNativeMenu {
    fn install(&self, _menu: &MenuModel, _on_click: MenuListener) -> Result<()> {
        unsupported("menu")
    }
}
