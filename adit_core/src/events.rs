//! The channel the runtime reports changes through. The service forwards it to every interface.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::broadcast;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub name: String,
    pub payload: Value,
}

#[derive(Clone)]
pub struct Events(broadcast::Sender<Event>);

impl Default for Events {
    fn default() -> Self {
        Self::new()
    }
}

impl Events {
    pub fn new() -> Self {
        Self(broadcast::channel(2048).0)
    }

    pub fn emit(&self, name: &str, payload: impl Serialize) {
        // nobody listening is fine, the service keeps running without an interface
        let _ = self.0.send(Event {
            name: name.to_string(),
            payload: serde_json::to_value(payload).unwrap_or(Value::Null),
        });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.0.subscribe()
    }
}
