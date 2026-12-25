//! What only Linux does (P9-02): the engine child, files that are saved by a rename, and each native service.
//! Portal and logind are stand-ins on a bus of the test: nothing here reads or changes the desktop of the user.
#![allow(unsafe_code)]

mod desktop;
mod files;
mod process;
mod services;

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(20);

/// A message bus of the test alone, which the services take for that of the user and of the system.
struct Bus {
    daemon: Child,
    address: String,
}

impl Bus {
    /// Called first in a test: nextest gives each test a process, so no other thread reads the environment meanwhile.
    fn new() -> Self {
        let mut daemon = Command::new("dbus-daemon")
            .args([concat!("--config-file=", env!("CARGO_MANIFEST_DIR"), "/tests/contract/linux/bus.conf")])
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // It prints the address when it listens
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let address = address.trim().to_owned();
        for name in ["DBUS_SESSION_BUS_ADDRESS", "DBUS_SYSTEM_BUS_ADDRESS"] {
            // SAFETY: the only thread of this test
            unsafe { std::env::set_var(name, &address) };
        }
        Self { daemon, address }
    }

    fn connect(&self) -> zbus::blocking::connection::Builder<'_> {
        zbus::blocking::connection::Builder::address(self.address.as_str()).unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        self.daemon.kill().ok();
        self.daemon.wait().ok();
    }
}
