//! Discord notifications: what happened to a server, posted to the webhooks chosen for it.
//!
//! The webhook links hold a secret, so they are kept beside the CurseForge key in panel.json and
//! never sent to the interface or written to a log. Messages wait in a queue and go out one at a
//! time, so a burst of players joining cannot get the webhook rate limited.

use crate::core::Core;
use crate::util::{new_id, now_ms, R};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Event {
    Online,
    Stopped,
    Crashed,
    Joined,
    Left,
    BackupFailed,
}

impl Event {
    pub const ALL: [Self; 6] = [
        Self::Online,
        Self::Stopped,
        Self::Crashed,
        Self::Joined,
        Self::Left,
        Self::BackupFailed,
    ];
}

const fn yes() -> bool {
    true
}

/// Which events are sent at all. A webhook then picks which of those it receives.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Events {
    pub online: bool,
    pub stopped: bool,
    pub crashed: bool,
    pub joined: bool,
    pub left: bool,
    pub backup_failed: bool,
}

impl Default for Events {
    fn default() -> Self {
        Self {
            online: true,
            stopped: false,
            crashed: true,
            joined: false,
            left: false,
            backup_failed: true,
        }
    }
}

impl Events {
    fn on(&self, event: Event) -> bool {
        match event {
            Event::Online => self.online,
            Event::Stopped => self.stopped,
            Event::Crashed => self.crashed,
            Event::Joined => self.joined,
            Event::Left => self.left,
            Event::BackupFailed => self.backup_failed,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Webhook {
    pub id: String,
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "all_events")]
    pub events: Vec<Event>,
    /// Only in panel.json, never in a reply.
    #[serde(default)]
    pub url: String,
}

fn all_events() -> Vec<Event> {
    Event::ALL.to_vec()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub enabled: bool,
    pub events: Events,
    pub webhooks: Vec<Webhook>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            events: Events::default(),
            webhooks: Vec::new(),
        }
    }
}

impl Config {
    /// The links an event goes to, each once.
    fn routes(&self, event: Event) -> Vec<String> {
        if !self.enabled || !self.events.on(event) {
            return Vec::new();
        }
        let mut urls: Vec<String> = Vec::new();
        for w in &self.webhooks {
            if w.enabled && w.events.contains(&event) && !w.url.is_empty() && !urls.contains(&w.url)
            {
                urls.push(w.url.clone());
            }
        }
        urls
    }
}

const MAX_WEBHOOKS: usize = 16;
const QUEUE: usize = 128;

pub const BLUE: u32 = 0x3E63F6;
pub const GREEN: u32 = 0x3FB27F;
pub const AMBER: u32 = 0xE0A93E;
pub const RED: u32 = 0xE0555A;
pub const GREY: u32 = 0x8A8A93;

/// Only Discord's own webhook links, with nothing that could send the request elsewhere.
pub fn valid_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://discord.com/api/webhooks/")
        .or_else(|| url.strip_prefix("https://discordapp.com/api/webhooks/"))
        .or_else(|| url.strip_prefix("https://ptb.discord.com/api/webhooks/"))
        .or_else(|| url.strip_prefix("https://canary.discord.com/api/webhooks/"));
    let Some((id, token)) = rest.and_then(|r| r.split_once('/')) else {
        return false;
    };
    (17..=20).contains(&id.len())
        && id.chars().all(|c| c.is_ascii_digit())
        && (1..=100).contains(&token.len())
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Text that came from a server or a player, made safe to put in a message: no mentions, links or
/// formatting it could use to look like something Adit wrote.
pub fn safe_text(value: &str, limit: usize) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .map(|c| {
            if "\\`*_~<>[]()#@|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// One Components V2 container, as Discord draws a card with a coloured edge.
fn frame(accent: u32, text: String) -> serde_json::Value {
    serde_json::json!({
        "username": "Adit",
        "flags": 32768,
        "allowed_mentions": { "parse": [] },
        "components": [{ "type": 17, "accent_color": accent, "components": [{ "type": 10, "content": text }] }]
    })
}

fn footer(at_ms: i64) -> String {
    format!(
        "-# <t:{}:f> - Adit {}",
        at_ms / 1000,
        env!("CARGO_PKG_VERSION")
    )
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub event: Event,
    pub title: String,
    pub lines: Vec<String>,
    pub at: i64,
}

impl Notice {
    fn accent(&self) -> u32 {
        match self.event {
            Event::Online => GREEN,
            Event::Joined => BLUE,
            Event::Stopped | Event::Left => GREY,
            Event::Crashed => RED,
            Event::BackupFailed => AMBER,
        }
    }

    pub fn message(&self) -> serde_json::Value {
        let mut text = vec![format!("# {}", self.title)];
        text.extend(self.lines.iter().cloned());
        text.push(footer(self.at));
        frame(self.accent(), text.join("\n"))
    }
}

/// Messages waiting to go out, and the last thing that went wrong with each webhook.
#[derive(Default)]
pub struct Queue {
    waiting: Mutex<VecDeque<Notice>>,
    ready: tokio::sync::Notify,
    /// Webhook id to the reason its last message failed.
    failed: Mutex<std::collections::HashMap<String, String>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Says what happened to a server. Cheap: it only queues the message if anything wants it.
pub fn notify(core: &Core, id: &str, event: Event, what: &str, lines: Vec<String>) {
    let Ok(server) = core.server(id) else { return };
    if core.discord_config().routes(event).is_empty() {
        return;
    }
    let name = safe_text(&server.name, 60);
    let title = match event {
        Event::Joined | Event::Left => format!(
            "{} {}",
            safe_text(what, 32),
            if event == Event::Joined {
                format!("joined {name}")
            } else {
                format!("left {name}")
            }
        ),
        _ => format!("{name} {what}"),
    };
    let mut waiting = lock(&core.discord.waiting);
    if waiting.len() >= QUEUE {
        dev!("discord", "queue full, dropped: {title}");
        return;
    }
    waiting.push_back(Notice {
        event,
        title,
        lines,
        at: now_ms(),
    });
    drop(waiting);
    core.discord.ready.notify_one();
}

fn client() -> R<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Could not reach Discord".to_string())
}

async fn send(client: &reqwest::Client, url: &str, message: &serde_json::Value) -> R<()> {
    if !valid_url(url) {
        return Err("This is not a Discord webhook link".into());
    }
    let reply = client
        .post(format!("{url}?wait=true&with_components=true"))
        .json(message)
        .send()
        .await
        .map_err(|_| "Could not reach Discord. Check your connection".to_string())?;
    let status = reply.status();
    if status.is_success() {
        return Ok(());
    }
    Err(match status.as_u16() {
        401 | 403 | 404 => {
            "Discord no longer accepts this webhook. It may have been deleted, so replace it".into()
        }
        429 => "Discord asked Adit to slow down. Some messages were not sent".into(),
        code => format!("Discord refused the message (HTTP {code})"),
    })
}

/// Delivers queued messages for as long as the service runs, which owns this task.
pub async fn run(core: Arc<Core>) {
    let Ok(client) = client() else { return };
    loop {
        let next = lock(&core.discord.waiting).pop_front();
        let Some(notice) = next else {
            // not waiting on `core.shutdown` too: it wakes one waiter, which has to be the service
            core.discord.ready.notified().await;
            continue;
        };
        let config = core.discord_config();
        let message = notice.message();
        for hook in config
            .webhooks
            .iter()
            .filter(|w| config.routes(notice.event).contains(&w.url))
        {
            // a link removed or turned off while this waited is skipped
            if !core
                .discord_config()
                .routes(notice.event)
                .contains(&hook.url)
            {
                continue;
            }
            let result = send(&client, &hook.url, &message).await;
            if let Err(e) = &result {
                dev!("discord", "{}: {e}", hook.name);
            }
            // the guard is a block's, so it never lives across the pause below
            {
                let mut failed = lock(&core.discord.failed);
                match result {
                    Ok(()) => drop(failed.remove(&hook.id)),
                    Err(e) => drop(failed.insert(hook.id.clone(), e)),
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
}

/// What the interface may see: everything but the links themselves.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub enabled: bool,
    pub events: Events,
    pub webhooks: Vec<WebhookView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookView {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub events: Vec<Event>,
    /// The last thing that went wrong sending to it, cleared by the next success.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

pub fn view(core: &Core) -> View {
    let config = core.discord_config();
    let failed = lock(&core.discord.failed).clone();
    View {
        enabled: config.enabled,
        events: config.events,
        webhooks: config
            .webhooks
            .into_iter()
            .map(|w| WebhookView {
                problem: failed.get(&w.id).cloned(),
                id: w.id,
                name: w.name,
                enabled: w.enabled,
                events: w.events,
            })
            .collect(),
    }
}

fn clean_name(name: &str) -> R<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("Give the webhook a name of up to 40 characters".into());
    }
    Ok(name.to_string())
}

fn unique(events: Vec<Event>) -> Vec<Event> {
    Event::ALL
        .into_iter()
        .filter(|e| events.contains(e))
        .collect()
}

/// The choices from the interface: which events, and each webhook's name, switch and events.
/// Links are never part of this, so they stay as they are.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    pub enabled: bool,
    pub events: Events,
    pub webhooks: Vec<WebhookChoice>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookChoice {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub events: Vec<Event>,
}

pub fn save(core: &Core, choices: Choices) -> R<View> {
    core.edit(|s| {
        let c = &mut s.discord;
        let mut next = Vec::new();
        for choice in choices.webhooks {
            let Some(old) = c.webhooks.iter().find(|w| w.id == choice.id) else {
                continue;
            };
            next.push(Webhook {
                name: clean_name(&choice.name)?,
                enabled: choice.enabled,
                events: unique(choice.events),
                ..old.clone()
            });
        }
        // a webhook the interface did not mention was added meanwhile, so it stays
        for w in &c.webhooks {
            if !next.iter().any(|n| n.id == w.id) {
                next.push(w.clone());
            }
        }
        c.enabled = choices.enabled;
        c.events = choices.events;
        c.webhooks = next;
        Ok(())
    })?;
    Ok(view(core))
}

/// Adds a webhook, or renames one and replaces its link when a new one is given.
pub fn put(core: &Core, id: Option<String>, name: &str, webhook: Option<String>) -> R<View> {
    let name = clean_name(name)?;
    let url = webhook
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty());
    if url.as_deref().is_some_and(|u| !valid_url(u)) {
        return Err(
            "Paste a Discord webhook link. It starts with https://discord.com/api/webhooks/".into(),
        );
    }
    let changed = id.clone();
    core.edit(|s| {
        let hooks = &mut s.discord.webhooks;
        match id {
            Some(id) => {
                let w = hooks
                    .iter_mut()
                    .find(|w| w.id == id)
                    .ok_or("That webhook was removed")?;
                w.name = name;
                if let Some(url) = url {
                    w.url = url;
                }
            }
            None => {
                if hooks.len() >= MAX_WEBHOOKS {
                    return Err(format!("Adit keeps up to {MAX_WEBHOOKS} webhooks"));
                }
                let url = url.ok_or("Paste the webhook link")?;
                hooks.push(Webhook {
                    id: new_id(),
                    name,
                    enabled: true,
                    events: Event::ALL.to_vec(),
                    url,
                });
            }
        }
        Ok(())
    })?;
    if let Some(id) = changed {
        lock(&core.discord.failed).remove(&id);
    }
    Ok(view(core))
}

pub fn remove(core: &Core, id: &str) -> R<View> {
    core.edit(|s| {
        s.discord.webhooks.retain(|w| w.id != id);
        Ok(())
    })?;
    lock(&core.discord.failed).remove(id);
    Ok(view(core))
}

/// Sends a test message to a saved webhook, or to a link that has not been saved yet.
pub async fn test(core: &Core, id: Option<String>, webhook: Option<String>) -> R<()> {
    let url = match webhook
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
    {
        Some(url) => url,
        None => {
            let id = id.ok_or("Paste the webhook link")?;
            core.discord_config()
                .webhooks
                .into_iter()
                .find(|w| w.id == id)
                .map(|w| w.url)
                .ok_or("That webhook was removed")?
        }
    };
    if !valid_url(&url) {
        return Err(
            "Paste a Discord webhook link. It starts with https://discord.com/api/webhooks/".into(),
        );
    }
    let notice = Notice {
        event: Event::Online,
        title: "Webhook connected".into(),
        lines: vec![
            "Adit will post here about your Minecraft servers.".into(),
            String::new(),
            "Choose which events in Adit's Settings, under Integrations.".into(),
        ],
        at: now_ms(),
    };
    let mut message = notice.message();
    message["components"][0]["accent_color"] = BLUE.into();
    send(&client()?, &url, &message).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "https://discord.com/api/webhooks/123456789012345678/abc_DEF-123";

    #[test]
    fn only_discord_webhook_links_are_accepted() {
        assert!(valid_url(LINK));
        assert!(valid_url(
            "https://canary.discord.com/api/webhooks/123456789012345678/x"
        ));
        for bad in [
            "http://discord.com/api/webhooks/123456789012345678/abc",
            "https://discord.com.evil.net/api/webhooks/123456789012345678/abc",
            "https://evil.net/https://discord.com/api/webhooks/123456789012345678/abc",
            "https://user@discord.com/api/webhooks/123456789012345678/abc",
            "https://discord.com/api/webhooks/123456789012345678/abc?wait=false",
            "https://discord.com/api/webhooks/123456789012345678/abc/../x",
            "https://discord.com/api/webhooks/12345/abc",
            "https://discord.com/api/webhooks/123456789012345678/",
            "",
        ] {
            assert!(!valid_url(bad), "{bad}");
        }
    }

    #[test]
    fn names_cannot_mention_or_format() {
        assert_eq!(
            safe_text("@everyone **hi** [x](y)", 100),
            " everyone   hi    x  y "
        );
        assert_eq!(safe_text("a\nb", 100), "ab");
        assert_eq!(safe_text("abcdef", 3), "abc");
    }

    #[test]
    fn events_go_only_where_they_are_wanted() {
        let hook = |id: &str, url: &str, events: Vec<Event>| Webhook {
            id: id.into(),
            name: id.into(),
            enabled: true,
            events,
            url: url.into(),
        };
        let mut c = Config {
            webhooks: vec![
                hook("a", LINK, Event::ALL.to_vec()),
                hook(
                    "b",
                    "https://discord.com/api/webhooks/223456789012345678/z",
                    vec![Event::Crashed],
                ),
                // the same link twice gets one message
                hook("c", LINK, vec![Event::Crashed]),
            ],
            ..Config::default()
        };
        assert_eq!(c.routes(Event::Crashed).len(), 2);
        assert_eq!(c.routes(Event::Online), vec![LINK.to_string()]);
        // joins are off until chosen
        assert!(c.routes(Event::Joined).is_empty());
        c.events.joined = true;
        assert_eq!(c.routes(Event::Joined).len(), 1);
        c.webhooks[0].enabled = false;
        assert!(c.routes(Event::Joined).is_empty());
        c.enabled = false;
        assert!(c.routes(Event::Crashed).is_empty());
    }

    #[test]
    fn messages_follow_discord_components() {
        let n = Notice {
            event: Event::Crashed,
            title: "Survival crashed".into(),
            lines: vec!["**What happened:** Out of memory".into()],
            at: 1_700_000_000_000,
        };
        let m = n.message();
        assert_eq!(m["flags"], 32768);
        assert_eq!(m["allowed_mentions"]["parse"], serde_json::json!([]));
        assert_eq!(m["components"][0]["type"], 17);
        assert_eq!(m["components"][0]["accent_color"], RED);
        let text = m["components"][0]["components"][0]["content"]
            .as_str()
            .unwrap();
        assert!(text.starts_with(
            "# Survival crashed\n**What happened:** Out of memory\n-# <t:1700000000:f> - Adit "
        ));
    }

    #[test]
    fn older_settings_files_load() {
        let c: Config =
            serde_json::from_str(r#"{"webhooks":[{"id":"a","name":"Friends","url":"x"}]}"#)
                .unwrap();
        assert!(c.enabled && c.events.crashed && !c.events.joined);
        assert_eq!(c.webhooks[0].events.len(), Event::ALL.len());
        assert!(c.webhooks[0].enabled);
    }
}
