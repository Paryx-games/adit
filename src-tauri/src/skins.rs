//! Player skins from Mojang, cached on disk.

use crate::core::Core;
use crate::util::{write_atomic, Ctx, R};
use crate::{download, players};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

const FRESH: Duration = Duration::from_secs(24 * 3600);

pub fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(png))
}

fn fresh(path: &Path) -> bool {
    path.metadata()
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < FRESH))
}

async fn fetch(core: &Core, name: &str) -> R<Option<Vec<u8>>> {
    let res = core
        .http
        .get(format!(
            "https://api.mojang.com/users/profiles/minecraft/{name}"
        ))
        .send()
        .await
        .ctx("Could not reach Mojang")?;
    if matches!(res.status().as_u16(), 204 | 404) {
        return Ok(None);
    }
    let found: Value = res
        .error_for_status()
        .ctx("Mojang lookup failed")?
        .json()
        .await
        .ctx("Mojang lookup failed")?;
    let uuid = found["id"]
        .as_str()
        .filter(|u| u.len() == 32 && u.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or("Mojang sent an unexpected reply")?;
    let profile: Value = download::json(core.http.get(format!(
        "https://sessionserver.mojang.com/session/minecraft/profile/{uuid}"
    )))
    .await?;
    let Some(packed) = profile["properties"][0]["value"].as_str() else {
        return Ok(None);
    };
    let decoded = STANDARD.decode(packed).ctx("Bad profile")?;
    let textures: Value = serde_json::from_slice(&decoded).ctx("Bad profile")?;
    let Some(url) = textures["textures"]["SKIN"]["url"].as_str() else {
        return Ok(None);
    };
    let path = url
        .split_once("textures.minecraft.net/")
        .ok_or("Unexpected skin address")?
        .1;
    let bytes = core
        .http
        .get(format!("https://textures.minecraft.net/{path}"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .ctx("Skin download failed")?
        .bytes()
        .await
        .ctx("Skin download failed")?;
    if bytes.len() > 256 * 1024 || !bytes.starts_with(b"\x89PNG") {
        return Err("The skin is not a valid image".into());
    }
    Ok(Some(bytes.to_vec()))
}

/// The skin for a name as a data URL, or None when there is no such account.
pub async fn skin(core: &Core, name: &str) -> R<Option<String>> {
    // Bedrock players joining through a proxy have no Java account
    if name.starts_with('.') {
        return Ok(None);
    }
    players::check_name(name)?;
    let dir = core.root.join("skins");
    // the prefix keeps names like "con" from colliding with Windows devices
    let stem = format!("p-{}", name.to_ascii_lowercase());
    let png = dir.join(format!("{stem}.png"));
    let none = dir.join(format!("{stem}.none"));
    if fresh(&png) {
        return Ok(std::fs::read(&png).ok().map(|b| data_url(&b)));
    }
    if fresh(&none) {
        return Ok(None);
    }
    match fetch(core, name).await {
        Ok(found) => {
            std::fs::create_dir_all(&dir).ctx("Could not create the skin cache")?;
            match &found {
                Some(bytes) => write_atomic(&png, bytes)?,
                None => write_atomic(&none, b"")?,
            }
            Ok(found.map(|b| data_url(&b)))
        }
        // offline or rate limited: an old copy is better than none
        Err(e) => match std::fs::read(&png) {
            Ok(b) => Ok(Some(data_url(&b))),
            Err(_) => Err(e),
        },
    }
}
