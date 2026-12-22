//! Drawn objects in the shape v1.0's export has them, so that the two can be compared key by key.

use serde_json::{Map, Value, json};
use vd_engine_base::crypto::sha256;

/// Drops what v1.0 leaves out when it is unset, and replaces the bytes of pictures by their digest and length.
#[must_use]
pub fn exported(value: Value) -> Value {
    // v1.0 omits these where they have no effect
    let unset = |key: &str, value: &Value| match key {
        "dash" | "flipH" | "flipV" => *value == json!(false),
        "anchor" => *value == json!("start"),
        _ => value.is_null(),
    };
    match value {
        Value::Array(list) => list.into_iter().map(exported).collect(),
        // Only the keys of objects are dropped: a null in a list is a value that is no number
        Value::Object(map) => {
            let kept = map.into_iter().filter(|(key, value)| !unset(key, value));
            let entry = |(key, value): (String, Value)| match &value {
                // The export kept no bytes
                Value::Array(list) if key == "bytes" => {
                    let bytes: Vec<u8> = list.iter().map(|b| b.as_u64().unwrap() as u8).collect();
                    let digest: String = sha256(&bytes).iter().map(|b| format!("{b:02x}")).collect();
                    (key, json!({ "sha256": digest, "length": bytes.len() }))
                }
                _ => (key, exported(value)),
            };
            Value::Object(kept.map(entry).collect::<Map<_, _>>())
        }
        other => other,
    }
}
