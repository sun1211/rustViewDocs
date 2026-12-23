//! One line of JSON out, one line back.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::{Value, json};

use crate::Result;

/// Longer than the longest wait of the server, so its reason arrives.
const ANSWER_LIMIT: Duration = Duration::from_secs(45);

pub(crate) struct Connection {
    reader: BufReader<TcpStream>,
}

impl Connection {
    pub fn open(address: &str, token: &str) -> Result<Self> {
        // The app listens before it prints its port
        let stream = TcpStream::connect(address).map_err(|error| format!("no control channel: {error}"))?;
        stream.set_read_timeout(Some(ANSWER_LIMIT)).and_then(|()| stream.set_nodelay(true)).map_err(text)?;
        let mut connection = Self { reader: BufReader::new(stream) };
        connection.call("auth", &json!({ "token": token }))?;
        Ok(connection)
    }

    pub fn call(&mut self, method: &str, params: &Value) -> Result<Value> {
        // One request at a time
        let request = json!({ "method": method, "params": params });
        writeln!(self.reader.get_mut(), "{request}").map_err(text)?;
        let mut line = String::new();
        self.reader.read_line(&mut line).map_err(|error| format!("{method}: no answer: {error}"))?;
        // An empty line is the end: the app is gone
        let answer: Value = serde_json::from_str(&line).map_err(|_| format!("{method}: the app has ended"))?;
        if answer["ok"] == json!(true) {
            return Ok(answer["result"].clone());
        }
        Err(format!("{method}: {}", answer["error"].as_str().unwrap_or("no reason")))
    }
}

fn text(error: std::io::Error) -> String {
    error.to_string()
}
