//! Pure parsers for server log lines and command replies.

use regex::Regex;
use std::sync::LazyLock;

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}

// matches "[12:00:00] [Server thread/INFO]: msg" (vanilla, fabric) and "[12:00:00 INFO]: msg" (paper)
re!(
    PREFIX,
    r"^\[(?:\d{2}:\d{2}:\d{2}|[^\]]*\d{2}:\d{2}:\d{2}[^\]]*?)(?: (TRACE|DEBUG|INFO|WARN|ERROR|FATAL))?\](?: \[[^\]]*?/(TRACE|DEBUG|INFO|WARN|ERROR|FATAL)\])?(?: \[[^\]]*\])*: (.*)$"
);
re!(ANSI, r"\x1b\[[0-9;?]*[A-Za-z]|§[0-9a-fk-orxA-FK-ORX]");
re!(DONE, r"^Done \([\d.,]+s\)!");
re!(JOIN, r"^(\.?[A-Za-z0-9_]{1,16}) joined the game$");
re!(
    LOGIN,
    r"^(\.?[A-Za-z0-9_]{1,16})\[/?([^\]]+)\] logged in with entity id"
);
re!(LEAVE, r"^(\.?[A-Za-z0-9_]{1,16}) left the game$");
re!(
    UUID,
    r"^UUID of player (\.?[A-Za-z0-9_]{1,16}) is ([0-9a-fA-F-]{36})$"
);
re!(
    LIST,
    r"There are (\d+) (?:of a max(?: of)?|/) ?(\d+) players online:?(.*)$"
);
re!(MSPT, r"Average time per tick: ([\d.]+) ?ms");
re!(TARGET, r"Target tick rate: ([\d.]+)");
re!(PAPER_TPS, r"TPS from last 1m, 5m, 15m: \*?([\d.]+)");
re!(
    DIMENSION,
    r#"has the following entity data: "([a-z0-9_.:/-]+)""#
);

pub fn clean(line: &str) -> String {
    ANSI.replace_all(line.trim_end_matches(['\r', '\n']), "")
        .into_owned()
}

/// Splits a log line into its level and message. Lines without a log prefix have no level.
pub fn split(line: &str) -> (Option<&str>, &str) {
    match PREFIX.captures(line) {
        Some(c) => (
            c.get(1).or_else(|| c.get(2)).map(|m| m.as_str()),
            c.get(3).map_or("", |m| m.as_str()),
        ),
        None => (None, line),
    }
}

/// The text of a command's reply. Newer servers print replies as "System chat: ..." instead of the bare text.
pub fn reply(message: &str) -> &str {
    message.strip_prefix("System chat: ").unwrap_or(message)
}

/// "err", "warn" or "" for colouring the console.
pub fn level(line: &str, from_stderr: bool) -> &'static str {
    match split(line).0 {
        Some("ERROR" | "FATAL") => "err",
        Some("WARN") => "warn",
        Some(_) => "",
        None => {
            let t = line.trim_start();
            if from_stderr || t.starts_with("at ") || t.contains("Exception") {
                "err"
            } else {
                ""
            }
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Ready,
    Stopping,
    Join(String),
    Leave(String),
    /// A player got in, and the address their connection came from.
    Login(String, String),
    Uuid(String, String),
}

/// Only anchored matches on a prefixed log message count, so chat text cannot fake events.
pub fn event(line: &str) -> Option<Event> {
    let (lvl, msg) = split(line);
    lvl?;
    let msg = reply(msg);
    if DONE.is_match(msg) {
        return Some(Event::Ready);
    }
    if msg == "Stopping the server" || msg == "Stopping server" {
        return Some(Event::Stopping);
    }
    if let Some(c) = JOIN.captures(msg) {
        return Some(Event::Join(c[1].into()));
    }
    if let Some(c) = LOGIN.captures(msg) {
        return Some(Event::Login(c[1].into(), c[2].into()));
    }
    if let Some(c) = LEAVE.captures(msg) {
        return Some(Event::Leave(c[1].into()));
    }
    UUID.captures(msg)
        .map(|c| Event::Uuid(c[1].into(), c[2].to_lowercase()))
}

/// Parses the reply to `list` into the online player names.
pub fn player_list(reply: &str) -> Option<Vec<String>> {
    let reply = clean(reply);
    let c = LIST.captures(reply.trim())?;
    Some(
        c[3].split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.rsplit(' ').next().unwrap_or(s).to_string())
            .collect(),
    )
}

/// Returns (tps, mspt) from `tick query`.
pub fn tick_query(reply: &str) -> Option<(f32, f32)> {
    let reply = clean(reply);
    let mspt: f32 = MSPT.captures(&reply)?[1].parse().ok()?;
    let target: f32 = TARGET
        .captures(&reply)
        .and_then(|c| c[1].parse().ok())
        .unwrap_or(20.0);
    if reply.contains("frozen") {
        return Some((0.0, mspt));
    }
    let tps = if mspt <= 0.0 {
        target
    } else {
        target.min(1000.0 / mspt)
    };
    Some((tps, mspt))
}

/// Paper's `tps` command, used by versions without `tick query`.
pub fn paper_tps(reply: &str) -> Option<f32> {
    PAPER_TPS.captures(&clean(reply))?[1]
        .parse::<f32>()
        .ok()
        .map(|t| t.min(20.0))
}

pub fn dimension(reply: &str) -> Option<String> {
    let reply = clean(reply);
    let id = &DIMENSION.captures(&reply)?[1];
    Some(match id {
        "minecraft:overworld" => "Overworld".into(),
        "minecraft:the_nether" => "Nether".into(),
        "minecraft:the_end" => "The End".into(),
        other => other.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_from_both_log_formats() {
        assert_eq!(
            event(r#"[12:00:00] [Server thread/INFO]: Done (3.482s)! For help, type "help""#),
            Some(Event::Ready)
        );
        assert_eq!(
            event(r#"[12:00:00 INFO]: Done (12.1s)! For help, type "help""#),
            Some(Event::Ready)
        );
        assert_eq!(
            event("[12:00:00 INFO]: Steve_1 joined the game"),
            Some(Event::Join("Steve_1".into()))
        );
        assert_eq!(
            event("[12:00:00] [Server thread/INFO]: Steve left the game"),
            Some(Event::Leave("Steve".into()))
        );
        assert_eq!(
            event("[12:00:00] [User Authenticator #1/INFO]: UUID of player Steve is 8667BA71-B85A-4004-AF54-457A9734EED7"),
            Some(Event::Uuid("Steve".into(), "8667ba71-b85a-4004-af54-457a9734eed7".into()))
        );
    }

    #[test]
    fn chat_cannot_fake_events() {
        for l in [
            "[12:00:00 INFO]: <Eve> Bob joined the game",
            "[12:00:00 INFO]: [Not Secure] <Eve> Done (1.0s)!",
            "[12:00:00 INFO]: [Server] Stopping the server",
            "Bob joined the game",
        ] {
            assert_eq!(event(l), None, "{l}");
        }
    }

    #[test]
    fn levels() {
        assert_eq!(level("[12:00:00 WARN]: careful", false), "warn");
        assert_eq!(level("[12:00:00] [Server thread/ERROR]: bad", false), "err");
        assert_eq!(level("[12:00:00] [Server thread/INFO]: fine", false), "");
        assert_eq!(level("\tat net.minecraft.Foo(Foo.java:1)", false), "err");
    }

    #[test]
    fn replies() {
        assert_eq!(
            player_list("There are 2 of a max of 20 players online: Steve, Alex"),
            Some(vec!["Steve".into(), "Alex".into()])
        );
        assert_eq!(
            player_list("There are 0 of a max of 20 players online: "),
            Some(vec![])
        );
        let (tps, mspt) = tick_query("The game is running normallyTarget tick rate: 20.0 per second.\nAverage time per tick: 100.0ms (Target: 50.0ms)").unwrap();
        assert_eq!((tps, mspt), (10.0, 100.0));
        assert_eq!(
            paper_tps("§6TPS from last 1m, 5m, 15m: §a*20.0, §a20.0, §a20.0"),
            Some(20.0)
        );
        assert_eq!(
            dimension(r#"Steve has the following entity data: "minecraft:the_nether""#),
            Some("Nether".into())
        );
    }

    #[test]
    fn the_login_line_says_where_a_player_connected_from() {
        assert_eq!(
            event("[12:00:00] [Server thread/INFO]: Steve[/127.0.0.1:51234] logged in with entity id 7 at (1.0, 64.0, 2.0)"),
            Some(Event::Login("Steve".into(), "127.0.0.1:51234".into()))
        );
        assert_eq!(
            event("[12:00:00] [Server thread/INFO]: <Steve> Steve[/1.2.3.4:5] logged in with entity id 7"),
            None
        );
    }

    #[test]
    fn newer_servers_prefix_system_messages_with_system_chat() {
        assert_eq!(
            reply("System chat: Steve joined the game"),
            "Steve joined the game"
        );
        assert_eq!(reply("Steve joined the game"), "Steve joined the game");
        assert_eq!(
            event("[22:49:32] [Server thread/INFO]: System chat: ParyxGaming joined the game"),
            Some(Event::Join("ParyxGaming".into()))
        );
        assert_eq!(
            event("[22:50:00] [Server thread/INFO]: System chat: ParyxGaming left the game"),
            Some(Event::Leave("ParyxGaming".into()))
        );
    }
}
