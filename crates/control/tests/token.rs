//! Who may talk to the channel: only the test that started the app.
#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::time::Duration;

use eframe::egui::Context;
use vd_control::Control;

/// Sends lines on a connection of their own and returns all that is answered.
fn answers(port: u16, lines: &[&str]) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    // A channel that neither answers nor hangs up must fail the test, not stop it
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    stream.write_all(lines.concat().as_bytes()).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    let mut answers = Vec::new();
    // It may hang up with unread requests, which some systems report as an error
    stream.read_to_end(&mut answers).ok();
    String::from_utf8(answers).unwrap()
}

#[test]
fn nothing_is_answered_without_the_token_of_the_run() {
    // A free port: the channel prints the one it takes, for the test that starts it
    let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let _control = Control::start(&Context::default(), port, "right".to_owned()).unwrap();
    let ask = "{\"method\":\"ui.inspect\",\"params\":{}}\n";
    // Not at all, with another one, and with none in the request
    let (wrong, none) =
        ("{\"method\":\"auth\",\"params\":{\"token\":\"wrong\"}}\n", "{\"method\":\"auth\",\"params\":{}}\n");
    for lines in [vec![ask], vec![wrong, ask], vec![none, ask]] {
        assert_eq!(answers(port, &lines), "", "{lines:?}");
    }
    let right = "{\"method\":\"auth\",\"params\":{\"token\":\"right\"}}\n";
    // Known for the rest of the connection
    let known = answers(port, &[right, ask]);
    assert_eq!(known.lines().count(), 2, "{known}");
    assert!(known.lines().last().unwrap().contains("\"nodes\""), "{known}");
}
