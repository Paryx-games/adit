//! Item names and pictures, read from the official client download for a server's version.

use crate::core::Core;
use crate::util::{Ctx, R};
use crate::{download, providers, skins};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

type Jar = ZipArchive<BufReader<File>>;

static FETCH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Serialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
}

async fn client(core: &Core, id: &str) -> R<PathBuf> {
    let wanted = core.server(id)?.mc_version;
    let dir = core.root.join("assets");
    let _one_at_a_time = FETCH.lock().await;
    let safe = wanted
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || " ._-".contains(c));
    let exact = dir.join(format!("client-{wanted}.jar"));
    if safe && exact.is_file() {
        return Ok(exact);
    }
    let (version, (url, sha1)) = match providers::client_jar(&core.http, &wanted).await {
        Ok(found) if safe => (wanted, found),
        // imported servers may have no known version
        _ => {
            let latest = providers::latest_release(&core.http).await?;
            let found = providers::client_jar(&core.http, &latest).await?;
            (latest, found)
        }
    };
    let path = dir.join(format!("client-{version}.jar"));
    if !path.is_file() {
        let sum = download::Checksum::Sha1(sha1);
        download::file(&core.http, &url, &path, sum, |_, _| {}).await?;
    }
    Ok(path)
}

fn open(path: &Path) -> R<Jar> {
    let file = File::open(path).ctx("Could not open the game files")?;
    ZipArchive::new(BufReader::new(file)).ctx("The game files are damaged")
}

fn bytes(jar: &mut Jar, name: &str) -> Option<Vec<u8>> {
    let entry = jar.by_name(name).ok()?;
    let mut out = Vec::new();
    entry.take(2_000_000).read_to_end(&mut out).ok()?;
    Some(out)
}

fn json(jar: &mut Jar, name: &str) -> Option<Value> {
    serde_json::from_slice(&bytes(jar, name)?).ok()
}

fn catalog_of(jar: &mut Jar) -> R<Vec<Entry>> {
    let lang = json(jar, "assets/minecraft/lang/en_us.json")
        .ok_or("This version is too old to list its items")?;
    let mut ids = BTreeSet::new();
    for file in jar.file_names().flatten() {
        // newer versions describe every item, older ones only have the models
        for prefix in ["assets/minecraft/items/", "assets/minecraft/models/item/"] {
            if let Some(id) = file
                .strip_prefix(prefix)
                .and_then(|f| f.strip_suffix(".json"))
            {
                ids.insert(id.to_string());
            }
        }
    }
    Ok(ids
        .into_iter()
        .filter(|id| id != "air")
        .filter_map(|id| {
            let name = ["item", "block"]
                .iter()
                .find_map(|k| lang[format!("{k}.minecraft.{id}")].as_str())?
                .to_string();
            Some(Entry {
                id: format!("minecraft:{id}"),
                name,
            })
        })
        .collect())
}

fn first_model(v: &Value) -> Option<&str> {
    match v {
        Value::Object(o) => o
            .get("model")
            .and_then(Value::as_str)
            .or_else(|| o.values().find_map(first_model)),
        Value::Array(a) => a.iter().find_map(first_model),
        _ => None,
    }
}

fn path_of(reference: &str) -> &str {
    reference.strip_prefix("minecraft:").unwrap_or(reference)
}

/// Follows an item's model chain and picks the texture that best stands for it.
fn texture_of(jar: &mut Jar, id: &str) -> Option<String> {
    let mut model = json(jar, &format!("assets/minecraft/items/{id}.json"))
        .as_ref()
        .and_then(first_model)
        .map(|m| path_of(m).to_string())
        .unwrap_or_else(|| format!("item/{id}"));
    let mut textures: HashMap<String, String> = HashMap::new();
    for _ in 0..8 {
        let Some(v) = json(jar, &format!("assets/minecraft/models/{model}.json")) else {
            break;
        };
        if let Some(map) = v["textures"].as_object() {
            for (k, t) in map {
                if let Some(t) = t.as_str().or_else(|| t["sprite"].as_str()) {
                    textures.entry(k.clone()).or_insert_with(|| t.to_string());
                }
            }
        }
        match v["parent"].as_str() {
            Some(p) => model = path_of(p).to_string(),
            None => break,
        }
    }
    let order = [
        "layer0", "front", "all", "side", "top", "end", "texture", "cross", "plant", "wool",
        "particle",
    ];
    let mut pick = order
        .iter()
        .find_map(|k| textures.get(*k))
        .or_else(|| textures.values().next())?
        .clone();
    for _ in 0..8 {
        match pick.strip_prefix('#') {
            Some(var) => pick = textures.get(var)?.clone(),
            None => break,
        }
    }
    Some(path_of(&pick).to_string())
}

fn icon_of(jar: &mut Jar, id: &str) -> Option<String> {
    let name = id.strip_prefix("minecraft:").unwrap_or(id);
    if name.contains(':') || name.contains("..") {
        return None;
    }
    let mut candidates = Vec::new();
    candidates.extend(texture_of(jar, name));
    candidates.push(format!("item/{name}"));
    candidates.push(format!("block/{name}"));
    candidates
        .iter()
        .find_map(|t| bytes(jar, &format!("assets/minecraft/textures/{t}.png")))
        .map(|png| skins::data_url(&png))
}

pub async fn catalog(core: &Core, id: &str) -> R<Vec<Entry>> {
    let path = client(core, id).await?;
    tokio::task::spawn_blocking(move || catalog_of(&mut open(&path)?))
        .await
        .ctx("Task failed")?
}

/// Pictures for the given item ids. Items without one (modded ones) are left out.
pub async fn icons(core: &Core, id: &str, items: Vec<String>) -> R<HashMap<String, String>> {
    let path = client(core, id).await?;
    tokio::task::spawn_blocking(move || {
        let mut jar = open(&path)?;
        Ok(items
            .into_iter()
            .take(400)
            .filter_map(|i| icon_of(&mut jar, &i).map(|url| (i, url)))
            .collect())
    })
    .await
    .ctx("Task failed")?
}
