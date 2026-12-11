//! Diagnostic output for development. Everything goes to the terminal Adit was started from, with a
//! time and an area, so a problem can be followed step by step. It is on in debug builds, and in a
//! release build when `ADIT_DEV` is set to anything but `0`.

use serde_json::Value;
use std::sync::OnceLock;

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        cfg!(debug_assertions) || std::env::var_os("ADIT_DEV").is_some_and(|v| v != "0")
    })
}

macro_rules! dev {
    ($area:expr, $($arg:tt)*) => {
        if $crate::devlog::on() {
            eprintln!(
                "[{} {}] {}",
                $area,
                chrono::Local::now().format("%H:%M:%S%.3f"),
                format!($($arg)*)
            )
        }
    };
}

pub fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let head: String = text.chars().take(max).collect();
    format!("{head}... ({} more characters)", text.chars().count() - max)
}

/// Compact JSON for a log line, with anything that looks like a secret or a file body hidden.
pub fn show(value: &Value, max: usize) -> String {
    fn hide(value: &mut Value) {
        match value {
            Value::Object(map) => {
                for (k, v) in map.iter_mut() {
                    let k = k.to_ascii_lowercase();
                    if ["secret", "key", "token", "password", "data", "webhook"]
                        .iter()
                        .any(|w| k.contains(w))
                    {
                        *v = Value::String("***".into());
                    } else {
                        hide(v);
                    }
                }
            }
            Value::Array(list) => list.iter_mut().for_each(hide),
            _ => {}
        }
    }
    let mut copy = value.clone();
    hide(&mut copy);
    shorten(&copy.to_string(), max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn secrets_and_file_bodies_are_hidden() {
        let shown = show(
            &json!({ "id": "a", "agentKey": "s3cret", "webhook": "https://hook", "nested": [{ "password": "x", "data": "AAAA" }] }),
            200,
        );
        assert!(shown.contains("\"id\":\"a\""));
        assert!(!shown.contains("s3cret") && !shown.contains("AAAA") && !shown.contains("\"x\""));
        assert!(!shown.contains("https://hook"));
    }

    #[test]
    fn long_text_is_cut() {
        assert!(shorten(&"a".repeat(50), 10).starts_with("aaaaaaaaaa..."));
    }
}
