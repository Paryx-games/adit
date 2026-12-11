//! server.properties reading and writing that keeps comments and ordering.

use crate::util::{write_atomic, R};
use std::collections::BTreeMap;
use std::path::Path;

fn unescape(v: &str) -> String {
    // unicode escapes are UTF-16 units, so characters outside the BMP arrive as pairs
    let mut units: Vec<u16> = Vec::new();
    let push = |units: &mut Vec<u16>, c: char| {
        let mut buf = [0u16; 2];
        units.extend_from_slice(c.encode_utf16(&mut buf));
    };
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            push(&mut units, c);
            continue;
        }
        match it.next() {
            Some('n') => push(&mut units, '\n'),
            Some('t') => push(&mut units, '\t'),
            Some('r') => push(&mut units, '\r'),
            Some('u') => {
                let hex: String = it.by_ref().take(4).collect();
                match u16::from_str_radix(&hex, 16) {
                    Ok(u) => units.push(u),
                    Err(_) => hex.chars().for_each(|c| push(&mut units, c)),
                }
            }
            Some(other) => push(&mut units, other),
            None => {}
        }
    }
    String::from_utf16_lossy(&units)
}

fn escape(v: &str) -> String {
    let mut out = String::new();
    for c in v.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ':' | '=' | '#' | '!' => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) > 126 => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04X}"));
                }
            }
            c => out.push(c),
        }
    }
    out
}

fn split(line: &str) -> Option<(&str, &str)> {
    let t = line.trim_start();
    if t.is_empty() || t.starts_with('#') || t.starts_with('!') {
        return None;
    }
    let (k, v) = t.split_once('=')?;
    Some((k.trim(), v.trim_start()))
}

pub fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(split)
        .map(|(k, v)| (k.to_string(), unescape(v)))
        .collect()
}

/// Applies `changes` to the text, leaving untouched lines exactly as they were.
pub fn merge(text: &str, changes: &BTreeMap<String, String>) -> String {
    let mut pending = changes.clone();
    let mut lines: Vec<String> = text
        .lines()
        .map(|line| match split(line) {
            Some((k, v)) => match pending.remove(k) {
                Some(new) if new != unescape(v) => format!("{k}={}", escape(&new)),
                _ => line.to_string(),
            },
            None => line.to_string(),
        })
        .collect();
    for (k, v) in pending {
        lines.push(format!("{k}={}", escape(&v)));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn read_text(path: &Path) -> String {
    std::fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

pub fn read(dir: &Path) -> BTreeMap<String, String> {
    parse(&read_text(&dir.join("server.properties")))
}

pub fn update(dir: &Path, changes: &BTreeMap<String, String>) -> R<()> {
    for k in changes.keys() {
        if k.is_empty() || k.contains(['=', '\n', '\r', '#']) {
            return Err(format!("Invalid property name \"{k}\""));
        }
    }
    // read, merged and written as one step, so two changes made at once both survive
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one_at_a_time = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let path = dir.join("server.properties");
    write_atomic(&path, merge(&read_text(&path), changes).as_bytes())
}

pub fn port(dir: &Path) -> u16 {
    read(dir)
        .get("server-port")
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or(25565)
}

pub fn max_players(dir: &Path) -> u32 {
    read(dir)
        .get("max-players")
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or(20)
}

pub fn level_name(dir: &Path) -> String {
    read(dir)
        .get("level-name")
        .filter(|v| !v.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| "world".into())
}

pub fn eula_accepted(dir: &Path) -> bool {
    parse(&read_text(&dir.join("eula.txt")))
        .get("eula")
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
}

pub fn write_eula(dir: &Path) -> R<()> {
    write_atomic(
        &dir.join("eula.txt"),
        b"# Accepted in Adit. https://aka.ms/MinecraftEULA\neula=true\n",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_comments_and_order() {
        let src = "#Minecraft server properties\nmotd=A Minecraft Server\nserver-port=25565\n";
        let mut c = BTreeMap::new();
        c.insert("server-port".to_string(), "25570".to_string());
        c.insert("pvp".to_string(), "false".to_string());
        assert_eq!(
            merge(src, &c),
            "#Minecraft server properties\nmotd=A Minecraft Server\nserver-port=25570\npvp=false\n"
        );
    }

    #[test]
    fn escaping_round_trips() {
        for v in [
            "a:b=c",
            "§aGreen é",
            "back\\slash",
            "two\nlines",
            "#x!",
            "😀",
        ] {
            let mut c = BTreeMap::new();
            c.insert("motd".to_string(), v.to_string());
            assert_eq!(parse(&merge("", &c))["motd"], v);
        }
    }

    #[test]
    fn rejects_injected_keys() {
        let d = tempfile::tempdir().unwrap();
        let mut c = BTreeMap::new();
        c.insert("a\nb".to_string(), "1".to_string());
        assert!(update(d.path(), &c).is_err());
    }

    #[test]
    fn eula() {
        let d = tempfile::tempdir().unwrap();
        assert!(!eula_accepted(d.path()));
        write_eula(d.path()).unwrap();
        assert!(eula_accepted(d.path()));
    }

    #[test]
    fn changes_made_at_once_all_survive() {
        let d = tempfile::tempdir().unwrap();
        let dir = std::sync::Arc::new(d.path().to_path_buf());
        let writers: Vec<_> = (0..16)
            .map(|n| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    update(&dir, &BTreeMap::from([(format!("key-{n}"), n.to_string())])).unwrap();
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        let all = read(&dir);
        assert!((0..16).all(|n| all.get(&format!("key-{n}")) == Some(&n.to_string())));
    }
}
