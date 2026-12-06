//! One player in detail: health, food, inventory and ender chest, and the commands that change them.

use crate::core::{Core, Status};
use crate::util::{Ctx, R};
use crate::{nbt, players, props, runtime};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Arc, LazyLock};

static ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([a-z0-9_.-]{1,64}:)?[a-z0-9_./-]{1,96}$").unwrap());

#[derive(Serialize)]
pub struct Item {
    /// Inventory numbering: 0-35 carried, 100-103 boots to helmet, -106 off hand.
    pub slot: i64,
    pub id: String,
    pub count: i64,
    pub name: String,
    pub enchants: Vec<(String, i64)>,
    pub damage: i64,
}

#[derive(Serialize)]
pub struct Effect {
    pub id: String,
    pub level: i64,
    /// -1 lasts forever.
    pub seconds: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub health: f64,
    pub max_health: f64,
    pub food: i64,
    pub saturation: f64,
    pub air: i64,
    pub xp_level: i64,
    pub xp_progress: f64,
    pub score: i64,
    pub gamemode: String,
    pub dimension: String,
    pub position: Vec<f64>,
    pub selected_slot: i64,
    pub inventory: Vec<Item>,
    pub ender: Vec<Item>,
    pub effects: Vec<Effect>,
}

#[derive(Serialize)]
pub struct Detail {
    pub name: String,
    pub uuid: String,
    pub online: bool,
    /// "live" from the running server, "saved" from the world folder, or "none".
    pub source: &'static str,
    pub note: String,
    pub stats: Option<Stats>,
}

/// Item text such as a custom name, which may be plain, JSON or a component.
fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => match serde_json::from_str::<Value>(s) {
            Ok(parsed @ (Value::Object(_) | Value::Array(_) | Value::String(_))) => plain(&parsed),
            _ => s.clone(),
        },
        Value::Array(parts) => parts.iter().map(plain).collect(),
        Value::Object(o) => {
            let mut out = o.get("text").map(plain).unwrap_or_default();
            if let Some(extra) = o.get("extra") {
                out.push_str(&plain(extra));
            }
            out
        }
        _ => String::new(),
    }
}

fn enchants(item: &Value) -> Vec<(String, i64)> {
    let components = &item["components"];
    for key in ["minecraft:enchantments", "minecraft:stored_enchantments"] {
        let e = &components[key];
        let levels = if e["levels"].is_object() {
            &e["levels"]
        } else {
            e
        };
        if let Some(map) = levels.as_object() {
            return map
                .iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_i64()?)))
                .collect();
        }
    }
    // before 1.20.5
    ["Enchantments", "StoredEnchantments", "ench"]
        .iter()
        .find_map(|k| item["tag"][*k].as_array())
        .map(|list| {
            list.iter()
                .filter_map(|e| {
                    let id = e["id"]
                        .as_str()
                        .map(str::to_string)
                        .or_else(|| e["id"].as_i64().map(|n| format!("enchantment {n}")))?;
                    Some((id, e["lvl"].as_i64()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn item(v: &Value, slot: Option<i64>) -> Option<Item> {
    let id = v["id"].as_str()?.to_string();
    let count = v["count"]
        .as_i64()
        .or_else(|| v["Count"].as_i64())
        .unwrap_or(1);
    if id == "minecraft:air" || count <= 0 {
        return None;
    }
    let components = &v["components"];
    let name = [
        &components["minecraft:custom_name"],
        &v["tag"]["display"]["Name"],
    ]
    .iter()
    .map(|n| plain(n))
    .find(|n| !n.is_empty())
    .unwrap_or_default();
    Some(Item {
        slot: slot.or_else(|| v["Slot"].as_i64()).unwrap_or(0),
        id,
        count,
        name,
        enchants: enchants(v),
        damage: components["minecraft:damage"]
            .as_i64()
            .or_else(|| v["tag"]["Damage"].as_i64())
            .unwrap_or(0),
    })
}

fn items(v: &Value) -> Vec<Item> {
    v.as_array()
        .map(|a| a.iter().filter_map(|i| item(i, None)).collect())
        .unwrap_or_default()
}

pub fn stats(v: &Value) -> Stats {
    let mut inventory = items(&v["Inventory"]);
    // from 1.21.5 worn items live beside the inventory
    for (key, slot) in [
        ("feet", 100),
        ("legs", 101),
        ("chest", 102),
        ("head", 103),
        ("offhand", -106),
    ] {
        if let Some(worn) = item(&v["equipment"][key], Some(slot)) {
            inventory.retain(|i| i.slot != slot);
            inventory.push(worn);
        }
    }
    let num = |k: &str| v[k].as_f64().unwrap_or(0.0);
    let int = |k: &str| v[k].as_i64().unwrap_or(0);
    let max_health = ["attributes", "Attributes"]
        .iter()
        .filter_map(|k| v[*k].as_array())
        .flatten()
        .find(|a| {
            ["id", "Name"]
                .iter()
                .filter_map(|k| a[*k].as_str())
                .any(|n| n.ends_with("max_health") || n.ends_with("maxHealth"))
        })
        .and_then(|a| a["base"].as_f64().or_else(|| a["Base"].as_f64()))
        .unwrap_or(20.0);
    let dimension = match &v["Dimension"] {
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_i64() {
            Some(-1) => "minecraft:the_nether".into(),
            Some(1) => "minecraft:the_end".into(),
            _ => "minecraft:overworld".into(),
        },
        _ => String::new(),
    };
    let effects = ["active_effects", "ActiveEffects"]
        .iter()
        .filter_map(|k| v[*k].as_array())
        .flatten()
        .map(|e| {
            let ticks = e["duration"]
                .as_i64()
                .or_else(|| e["Duration"].as_i64())
                .unwrap_or(0);
            Effect {
                id: e["id"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("effect {}", e["Id"].as_i64().unwrap_or(0))),
                level: e["amplifier"]
                    .as_i64()
                    .or_else(|| e["Amplifier"].as_i64())
                    .unwrap_or(0)
                    + 1,
                seconds: if ticks < 0 { -1 } else { ticks / 20 },
            }
        })
        .collect();
    Stats {
        health: num("Health"),
        max_health,
        food: int("foodLevel"),
        saturation: num("foodSaturationLevel"),
        air: int("Air"),
        xp_level: int("XpLevel"),
        xp_progress: num("XpP"),
        score: int("Score"),
        gamemode: ["survival", "creative", "adventure", "spectator"]
            .get(int("playerGameType") as usize)
            .unwrap_or(&"survival")
            .to_string(),
        dimension,
        position: v["Pos"]
            .as_array()
            .map(|p| p.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default(),
        selected_slot: int("SelectedItemSlot"),
        inventory,
        ender: items(&v["EnderItems"]),
        effects,
    }
}

fn saved(dir: &std::path::Path, uuid: &str) -> Option<std::path::PathBuf> {
    let world = dir.join(props::level_name(dir));
    ["players/data", "playerdata"]
        .iter()
        .map(|d| world.join(d).join(format!("{uuid}.dat")))
        .find(|p| p.is_file())
}

pub async fn detail(core: &Arc<Core>, id: &str, name: &str) -> R<Detail> {
    players::check_name(name)?;
    let server = core.server(id)?;
    let (running, online, live_uuid) = core.live(id, |l| {
        (
            l.status == Status::Running,
            l.players.contains_key(name),
            l.uuids.get(name).cloned(),
        )
    });
    let uuid = live_uuid
        .or_else(|| players::cached_uuid(&server.dir, name))
        .unwrap_or_default();
    let mut out = Detail {
        name: name.into(),
        uuid,
        online,
        source: "none",
        note: String::new(),
        stats: None,
    };
    if running && online {
        match live(core, id, name).await {
            Ok(v) => {
                out.source = "live";
                out.stats = Some(stats(&v));
                return Ok(out);
            }
            Err(e) => out.note = format!("Live data is unavailable ({e}). Showing the last save."),
        }
    }
    let file = if out.uuid.is_empty() {
        None
    } else {
        saved(&server.dir, &out.uuid)
    };
    match file {
        Some(path) => {
            out.stats = Some(stats(&nbt::read_file(&path)?));
            out.source = "saved";
        }
        None if out.note.is_empty() => {
            out.note = "There is no saved data for this player in the current world.".into();
        }
        None => {}
    }
    Ok(out)
}

/// Asks on the console, because long replies are cut short over RCON.
async fn live(core: &Core, id: &str, name: &str) -> R<Value> {
    let expected = format!("{name} has the following entity data: ");
    let command = format!("data get entity {name}");
    let reply = runtime::query(core, id, &command, &expected).await?;
    let start = reply
        .find('{')
        .ok_or("this version cannot report player data")?;
    nbt::text(&reply[start..])
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Change {
    Give {
        item: String,
        count: u32,
    },
    SetSlot {
        ender: bool,
        slot: i64,
        item: String,
        count: u32,
    },
    ClearSlot {
        ender: bool,
        slot: i64,
    },
    ClearInventory,
    ClearEnder,
    Heal,
    Feed,
    Starve,
    Hurt,
    Experience {
        levels: i32,
    },
    Effect {
        effect: String,
        seconds: u32,
        level: u32,
    },
    ClearEffects,
    Teleport {
        target: String,
    },
    Enchant {
        enchant: String,
        level: u32,
    },
}

fn checked(id: &str) -> R<&str> {
    if ID.is_match(id) {
        Ok(id)
    } else {
        Err(format!(
            "\"{id}\" is not a valid id, use the form minecraft:stone"
        ))
    }
}

fn slot_name(ender: bool, slot: i64) -> R<String> {
    Ok(match (ender, slot) {
        (true, 0..=26) => format!("enderchest.{slot}"),
        (false, 0..=35) => format!("container.{slot}"),
        (false, 100) => "armor.feet".into(),
        (false, 101) => "armor.legs".into(),
        (false, 102) => "armor.chest".into(),
        (false, 103) => "armor.head".into(),
        (false, -106) => "weapon.offhand".into(),
        _ => return Err("There is no such slot".into()),
    })
}

/// The console commands that carry out a change.
pub fn commands(name: &str, change: &Change) -> R<Vec<String>> {
    let one = |c: String| Ok(vec![c]);
    match change {
        Change::Give { item, count } => one(format!(
            "give {name} {} {}",
            checked(item)?,
            (*count).clamp(1, 6400)
        )),
        Change::SetSlot {
            ender,
            slot,
            item,
            count,
        } => one(format!(
            "item replace entity {name} {} with {} {}",
            slot_name(*ender, *slot)?,
            checked(item)?,
            (*count).clamp(1, 64)
        )),
        Change::ClearSlot { ender, slot } => one(format!(
            "item replace entity {name} {} with minecraft:air",
            slot_name(*ender, *slot)?
        )),
        Change::ClearInventory => one(format!("clear {name}")),
        Change::ClearEnder => (0..27)
            .map(|n| {
                Ok(format!(
                    "item replace entity {name} {} with minecraft:air",
                    slot_name(true, n)?
                ))
            })
            .collect(),
        Change::Heal => one(format!(
            "effect give {name} minecraft:instant_health 1 10 true"
        )),
        Change::Feed => one(format!("effect give {name} minecraft:saturation 1 20 true")),
        Change::Starve => one(format!("effect give {name} minecraft:hunger 10 200 true")),
        Change::Hurt => one(format!("damage {name} 2")),
        Change::Experience { levels } => one(format!(
            "experience add {name} {} levels",
            (*levels).clamp(-10_000, 10_000)
        )),
        Change::Effect {
            effect,
            seconds,
            level,
        } => one(format!(
            "effect give {name} {} {} {}",
            checked(effect)?,
            (*seconds).clamp(1, 1_000_000),
            (*level).clamp(1, 256) - 1
        )),
        Change::ClearEffects => one(format!("effect clear {name}")),
        Change::Teleport { target } => {
            let parts: Vec<&str> = target.split_whitespace().collect();
            match parts[..] {
                [who] => {
                    players::check_name(who)?;
                    one(format!("tp {name} {who}"))
                }
                [x, y, z]
                    if parts
                        .iter()
                        .all(|p| p.parse::<f64>().is_ok_and(|n| n.abs() <= 3e7)) =>
                {
                    one(format!("tp {name} {x} {y} {z}"))
                }
                _ => Err("Enter a player name, or three numbers for x y z".into()),
            }
        }
        Change::Enchant { enchant, level } => one(format!(
            "enchant {name} {} {}",
            checked(enchant)?,
            (*level).clamp(1, 255)
        )),
    }
}

fn refused(reply: &str) -> bool {
    reply.contains("<--[HERE]")
        || [
            "Unknown",
            "Incorrect argument",
            "Expected",
            "Invalid",
            "No player was found",
            "No entity was found",
            "Could not",
            "Can't",
            "Cannot",
        ]
        .iter()
        .any(|p| reply.starts_with(p))
}

pub async fn change(core: &Arc<Core>, id: &str, name: &str, change: Change) -> R<String> {
    players::check_name(name)?;
    let online = core.live(id, |l| {
        l.status == Status::Running && l.players.contains_key(name)
    });
    if !online {
        return Err(format!("{name} needs to be online for that"));
    }
    let list = commands(name, &change)?;
    match runtime::rcon_for(core, id).await {
        Ok(mut rcon) => {
            let mut reply = String::new();
            for command in &list {
                reply = rcon.command(command).await.ctx("The command failed")?;
                if refused(&reply) {
                    return Err(reply.replace("<--[HERE]", " (here)"));
                }
            }
            core.log(id, "you", format!("> {}", list[0]));
            Ok(reply)
        }
        // without live monitoring the console still works, only the reply is not seen
        Err(_) => {
            for command in &list {
                runtime::send(core, id, command)?;
            }
            Ok(String::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_real_reply_from_a_current_server_is_read() {
        let reply = r#"{Brain: {memories: {}}, post_effects: [], Invulnerable: 0b, abilities: {flySpeed: 0.05f}, recipeBook: {recipes: ["minecraft:charcoal"]}, UUID: [I; 879002252, 1743145219, -1811353579, -340528131], playerGameType: 0, SelectedItem: {count: 1, id: "minecraft:spruce_log"}, Motion: [0.0d, -0.0784000015258789d, 0.0d], Health: 20.0f, equipment: {}, Pos: [152.09d, 75.0d, 369.09d], XpP: 0.0f, EnderItems: [], attributes: [{id: "minecraft:waypoint_transmit_range", base: 6.0E7d}], foodLevel: 20, SelectedItemSlot: 0, Inventory: [{count: 1, Slot: 0b, id: "minecraft:spruce_log"}], foodTickTimer: 0}"#;
        let parsed = stats(&nbt::text(reply).unwrap());
        assert_eq!(parsed.inventory.len(), 1);
        assert_eq!(
            (
                parsed.inventory[0].slot,
                parsed.inventory[0].id.as_str(),
                parsed.inventory[0].count
            ),
            (0, "minecraft:spruce_log", 1)
        );
        assert!(parsed.ender.is_empty());
    }

    #[test]
    fn reads_old_and_new_player_data() {
        let new = stats(&json!({
            "Health": 14.0, "foodLevel": 7, "playerGameType": 1,
            "Inventory": [{"Slot": 0, "id": "minecraft:stone", "count": 12}],
            "equipment": {"head": {"id": "minecraft:iron_helmet", "count": 1,
                "components": {"minecraft:enchantments": {"minecraft:protection": 4}, "minecraft:damage": 3}}},
            "EnderItems": [{"Slot": 26, "id": "minecraft:diamond", "count": 64}]
        }));
        assert_eq!((new.food, new.gamemode.as_str()), (7, "creative"));
        assert_eq!(new.inventory[1].slot, 103);
        assert_eq!(
            new.inventory[1].enchants,
            vec![("minecraft:protection".to_string(), 4)]
        );
        assert_eq!(new.ender[0].count, 64);
        let old = stats(&json!({
            "Dimension": -1,
            "Inventory": [{"Slot": 100, "id": "minecraft:boots", "Count": 1,
                "tag": {"Damage": 5, "display": {"Name": "{\"text\":\"Old boots\"}"}}}]
        }));
        assert_eq!(old.dimension, "minecraft:the_nether");
        assert_eq!(old.inventory[0].name, "Old boots");
        assert_eq!(old.inventory[0].damage, 5);
    }

    #[test]
    fn commands_reject_injection() {
        let bad = Change::Give {
            item: "stone\nop me".into(),
            count: 1,
        };
        assert!(commands("Alex", &bad).is_err());
        let tp = Change::Teleport {
            target: "@a".into(),
        };
        assert!(commands("Alex", &tp).is_err());
        let slot = Change::ClearSlot {
            ender: true,
            slot: 27,
        };
        assert!(commands("Alex", &slot).is_err());
        let give = Change::Give {
            item: "minecraft:stone".into(),
            count: 999_999,
        };
        assert_eq!(
            commands("Alex", &give).unwrap(),
            ["give Alex minecraft:stone 6400"]
        );
    }
}
