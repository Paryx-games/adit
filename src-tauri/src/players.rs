//! Whitelist, operators and bans, through commands while running and the JSON files while stopped.

use crate::core::{Core, Status};
use crate::util::{write_atomic, Ctx, R};
use crate::{download, props, runtime};
use md5::{Digest, Md5};
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, LazyLock};

static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\.?[A-Za-z0-9_]{1,16}$").unwrap());
static IP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9a-fA-F.:]{3,45}$").unwrap());

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Data {
    pub whitelist: Vec<Value>,
    pub ops: Vec<Value>,
    pub banned: Vec<Value>,
    pub banned_ips: Vec<Value>,
    pub known: Vec<Value>,
    pub whitelist_enabled: bool,
    pub online_mode: bool,
}

fn read_list(path: &Path) -> R<Vec<Value>> {
    match std::fs::read(path) {
        Ok(b) if b.iter().all(u8::is_ascii_whitespace) => Ok(vec![]),
        Ok(b) => serde_json::from_slice(&b).ctx(&format!(
            "{} is damaged",
            path.file_name().unwrap_or_default().to_string_lossy()
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(format!("Could not read player list: {e}")),
    }
}

fn write_list(path: &Path, list: &[Value]) -> R<()> {
    write_atomic(
        path,
        &serde_json::to_vec_pretty(list).ctx("Could not encode list")?,
    )
}

pub fn data(core: &Core, id: &str) -> R<Data> {
    let dir = core.server(id)?.dir;
    let p = props::read(&dir);
    Ok(Data {
        whitelist: read_list(&dir.join("whitelist.json"))?,
        ops: read_list(&dir.join("ops.json"))?,
        banned: read_list(&dir.join("banned-players.json"))?,
        banned_ips: read_list(&dir.join("banned-ips.json"))?,
        known: read_list(&dir.join("usercache.json"))?,
        whitelist_enabled: p.get("white-list").map(String::as_str) == Some("true"),
        online_mode: p.get("online-mode").map(String::as_str) != Some("false"),
    })
}

/// The UUID servers assign to a name when online mode is off.
pub fn offline_uuid(name: &str) -> String {
    let mut h: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}")).into();
    h[6] = (h[6] & 0x0f) | 0x30;
    h[8] = (h[8] & 0x3f) | 0x80;
    dashed(&download::hex(&h))
}

fn dashed(hex: &str) -> String {
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

async fn lookup(core: &Core, dir: &Path, name: &str) -> R<(String, String)> {
    let online = props::read(dir).get("online-mode").map(String::as_str) != Some("false");
    for entry in read_list(&dir.join("usercache.json"))? {
        if let (Some(n), Some(u)) = (entry["name"].as_str(), entry["uuid"].as_str()) {
            if n.eq_ignore_ascii_case(name) {
                return Ok((n.into(), u.into()));
            }
        }
    }
    if !online {
        return Ok((name.into(), offline_uuid(name)));
    }
    let res = core
        .http
        .get(format!(
            "https://api.mojang.com/users/profiles/minecraft/{name}"
        ))
        .send()
        .await
        .ctx("Could not reach Mojang")?;
    if matches!(res.status().as_u16(), 204 | 404) {
        return Err(format!("There is no Minecraft account called {name}"));
    }
    let v: Value = res
        .error_for_status()
        .ctx("Mojang lookup failed")?
        .json()
        .await
        .ctx("Mojang lookup failed")?;
    match (v["name"].as_str(), v["id"].as_str()) {
        (Some(n), Some(u)) if u.len() == 32 => Ok((n.into(), dashed(u))),
        _ => Err("Mojang sent an unexpected reply".into()),
    }
}

pub fn check_name(name: &str) -> R<()> {
    if NAME.is_match(name) {
        Ok(())
    } else {
        Err("That is not a valid player name".into())
    }
}

/// The UUID a server has already recorded for a name, or the offline one.
pub fn cached_uuid(dir: &Path, name: &str) -> Option<String> {
    for file in ["usercache.json", "ops.json", "whitelist.json"] {
        let found = read_list(&dir.join(file))
            .unwrap_or_default()
            .iter()
            .find(|e| {
                e["name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
            .and_then(|e| e["uuid"].as_str())
            .filter(|u| u.len() == 36 && u.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
            .map(str::to_string);
        if found.is_some() {
            return found;
        }
    }
    let offline = props::read(dir).get("online-mode").map(String::as_str) == Some("false");
    offline.then(|| offline_uuid(name))
}

fn one_line(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(200).collect()
}

pub async fn action(core: &Arc<Core>, id: &str, action: &str, target: &str, extra: &str) -> R<()> {
    let dir = core.server(id)?.dir;
    let extra = one_line(extra);
    let target = target.trim();
    let needs_target = !matches!(action, "whitelist-on" | "whitelist-off");
    if needs_target {
        let ok = match action {
            "ban-ip" | "pardon-ip" => IP.is_match(target),
            _ => NAME.is_match(target),
        };
        if !ok {
            return Err("That is not a valid player name or address".into());
        }
    }
    let status = core.live(id, |l| l.status);
    if status == Status::Running {
        let command = match action {
            "whitelist-add" => format!("whitelist add {target}"),
            "whitelist-remove" => format!("whitelist remove {target}"),
            "whitelist-on" => "whitelist on".into(),
            "whitelist-off" => "whitelist off".into(),
            "op" => format!("op {target}"),
            "deop" => format!("deop {target}"),
            "ban" => format!("ban {target} {extra}"),
            "pardon" => format!("pardon {target}"),
            "ban-ip" => format!("ban-ip {target} {extra}"),
            "pardon-ip" => format!("pardon-ip {target}"),
            "kick" => format!("kick {target} {extra}"),
            "kill" => format!("kill {target}"),
            "message" if !extra.is_empty() => format!("msg {target} {extra}"),
            "gamemode"
                if ["survival", "creative", "adventure", "spectator"].contains(&extra.as_str()) =>
            {
                format!("gamemode {extra} {target}")
            }
            _ => return Err("Unknown player action".into()),
        };
        return runtime::send(core, id, &command);
    }
    if status != Status::Stopped {
        return Err("Wait for the server to finish starting or stopping".into());
    }
    offline(core, &dir, action, target, &extra).await
}

async fn offline(core: &Core, dir: &Path, action: &str, target: &str, extra: &str) -> R<()> {
    let (file, key) = match action {
        "whitelist-on" | "whitelist-off" => {
            let mut c = BTreeMap::new();
            c.insert("white-list".into(), (action == "whitelist-on").to_string());
            return props::update(dir, &c);
        }
        "whitelist-add" | "whitelist-remove" => ("whitelist.json", "name"),
        "op" | "deop" => ("ops.json", "name"),
        "ban" | "pardon" => ("banned-players.json", "name"),
        "ban-ip" | "pardon-ip" => ("banned-ips.json", "ip"),
        _ => return Err("Start the server to do that".into()),
    };
    let path = dir.join(file);
    let mut list = read_list(&path)?;
    let matches = |v: &Value| {
        v[key]
            .as_str()
            .is_some_and(|n| n.eq_ignore_ascii_case(target))
    };
    let adding = matches!(action, "whitelist-add" | "op" | "ban" | "ban-ip");
    if !adding {
        list.retain(|v| !matches(v));
        return write_list(&path, &list);
    }
    if list.iter().any(matches) {
        return Ok(());
    }
    let created = chrono::Local::now()
        .format("%Y-%m-%d %H:%M:%S %z")
        .to_string();
    let reason = if extra.is_empty() {
        "Banned by an operator."
    } else {
        extra
    };
    let entry = match action {
        "ban-ip" => json!({ "ip": target, "created": created, "source": "Adit",
                            "expires": "forever", "reason": reason }),
        _ => {
            let (name, uuid) = lookup(core, dir, target).await?;
            match action {
                "op" => {
                    json!({ "uuid": uuid, "name": name, "level": 4, "bypassesPlayerLimit": false })
                }
                "ban" => json!({ "uuid": uuid, "name": name, "created": created, "source": "Adit",
                                 "expires": "forever", "reason": reason }),
                _ => json!({ "uuid": uuid, "name": name }),
            }
        }
    };
    list.push(entry);
    write_list(&path, &list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_java() {
        // UUID.nameUUIDFromBytes("OfflinePlayer:Notch")
        assert_eq!(
            offline_uuid("Notch"),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
    }

    #[test]
    fn names() {
        assert!(NAME.is_match("Steve_1"));
        assert!(NAME.is_match(".BedrockGuy"));
        for bad in ["a b", "@a", "x\ny", "", "seventeen_letters"] {
            assert!(!NAME.is_match(bad), "{bad}");
        }
    }
}
