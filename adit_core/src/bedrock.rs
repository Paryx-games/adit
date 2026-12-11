//! Letting Bedrock players (phones, consoles) join, using Geyser and Floodgate.

use crate::config::{Bedrock, Kind, Server};
use crate::content::{self, Slot};
use crate::core::{Busy, Core, Status};
use crate::download::{self, Checksum};
use crate::props;
use crate::util::{valid_file_name, Ctx, R};
use serde_json::Value;
use std::collections::BTreeMap;
use std::net::{TcpListener, UdpSocket};
use std::sync::Arc;

const DOWNLOADS: &str = "https://download.geysermc.org/v2/projects";
const SECURE: &str = "enforce-secure-profile";

fn supported(server: &Server) -> R<()> {
    match server.kind {
        Kind::Paper | Kind::Purpur | Kind::Fabric | Kind::NeoForge => Ok(()),
        _ => Err("Bedrock players need a Paper, Purpur, Fabric or NeoForge server".into()),
    }
}

/// Settings handed to Geyser when the server starts, which it never writes to its own file.
pub fn env(server: &Server) -> Vec<(&'static str, String)> {
    match server.bedrock.port {
        0 => Vec::new(),
        port => vec![
            ("GEYSER_BEDROCK_PORT", port.to_string()),
            ("GEYSER_JAVA_AUTH_TYPE", "floodgate".to_string()),
        ],
    }
}

/// A port no server uses. Geyser listens on it over both TCP and UDP.
pub fn free_port(core: &Core) -> R<u16> {
    let taken: Vec<u16> = core
        .servers()
        .iter()
        .flat_map(|s| [s.bedrock.port, props::port(&s.game_dir())])
        .collect();
    (19132..19232)
        .find(|p| {
            !taken.contains(p)
                && TcpListener::bind(("0.0.0.0", *p)).is_ok()
                && UdpSocket::bind(("0.0.0.0", *p)).is_ok()
        })
        .ok_or_else(|| "No free port for Bedrock".into())
}

/// Whether a jar of this project is already there, under any version's name.
fn present(files: &[String], project: &str) -> bool {
    files
        .iter()
        .any(|f| f.to_ascii_lowercase().starts_with(project))
}

fn jars(server: &Server, slot: Slot) -> R<Vec<String>> {
    Ok(std::fs::read_dir(slot.dir(server)?)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect())
}

/// The plugin builds come from GeyserMC, which publishes each one with its checksum.
async fn fetch_plugin(core: &Arc<Core>, server: &Server, project: &str) -> R<String> {
    let latest: Value = download::json(core.http.get(format!(
        "{DOWNLOADS}/{project}/versions/latest/builds/latest"
    )))
    .await?;
    let missing = || format!("GeyserMC has no {project} download right now");
    let version = latest["version"].as_str().ok_or_else(missing)?;
    let build = latest["build"].as_u64().ok_or_else(missing)?;
    let name = latest["downloads"]["spigot"]["name"]
        .as_str()
        .ok_or_else(missing)?;
    let sum = latest["downloads"]["spigot"]["sha256"]
        .as_str()
        .ok_or_else(missing)?;
    valid_file_name(name)?;
    let dir = Slot::Plugins.dir(server)?;
    std::fs::create_dir_all(&dir).ctx("Could not create the folder")?;
    let url = format!("{DOWNLOADS}/{project}/versions/{version}/builds/{build}/downloads/spigot");
    let mut busy = Busy::begin(core, &server.id, "Setting up Bedrock")?;
    let label = format!("Downloading {name}");
    download::file(
        &core.http,
        &url,
        &dir.join(name),
        Checksum::Sha256(sum.into()),
        |done, total| busy.progress(&label, done, total),
    )
    .await?;
    Ok(name.to_string())
}

pub async fn enable(core: &Arc<Core>, id: &str) -> R<()> {
    let server = core.server(id)?;
    supported(&server)?;
    if core.live(id, |l| l.status != Status::Stopped) {
        return Err("Stop the server first".into());
    }
    let slot = Slot::of(&server);
    let before = jars(&server, slot)?;
    let mut added = server.bedrock.files.clone();
    // ViaVersion lets Geyser talk to a server that is behind the newest Minecraft
    let wanted: &[&str] = if slot == Slot::Plugins {
        &["geyser", "floodgate", "viaversion"]
    } else {
        &["geyser", "floodgate"]
    };
    for project in wanted {
        if present(&before, project) {
            continue;
        }
        let files = if slot == Slot::Plugins && *project != "viaversion" {
            vec![fetch_plugin(core, &server, project).await?]
        } else {
            content::install(core, id, "modrinth", project).await?
        };
        // anything else that came along may be shared with other mods, so it is not tracked
        added.extend(
            files
                .into_iter()
                .filter(|f| f.to_ascii_lowercase().starts_with(project)),
        );
        // saved as it goes, so a later failure can still be turned off cleanly
        let files = added.clone();
        core.edit_server(id, |s| s.bedrock.files = files)?;
    }
    let port = match server.bedrock.port {
        0 => free_port(core)?,
        port => port,
    };
    let secure = props::read(&server.game_dir())
        .get(SECURE)
        .cloned()
        .unwrap_or_else(|| "true".into());
    props::update(
        &server.game_dir(),
        &BTreeMap::from([(SECURE.to_string(), "false".to_string())]),
    )?;
    core.edit_server(id, |s| {
        if s.bedrock.port == 0 {
            s.bedrock.secure_profile = secure;
        }
        s.bedrock.port = port;
    })?;
    core.log(
        id,
        "you",
        format!("Bedrock players can join on port {port}"),
    );
    Ok(())
}

/// Removes only the jars Adit added. Their settings folders stay.
pub fn disable(core: &Arc<Core>, id: &str) -> R<()> {
    let server = core.server(id)?;
    if core.live(id, |l| l.status != Status::Stopped) {
        return Err("Stop the server first".into());
    }
    let dir = Slot::of(&server).dir(&server)?;
    for file in &server.bedrock.files {
        valid_file_name(file)?;
        for path in [dir.join(file), dir.join(format!("{file}.disabled"))] {
            if path.is_file() {
                trash::delete(path).ctx("Could not move the file to the Recycle Bin")?;
            }
        }
    }
    if !server.bedrock.secure_profile.is_empty() {
        props::update(
            &server.game_dir(),
            &BTreeMap::from([(SECURE.to_string(), server.bedrock.secure_profile.clone())]),
        )?;
    }
    core.edit_server(id, |s| s.bedrock = Bedrock::default())?;
    core.log(id, "you", "Bedrock support turned off");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_existing_jar_is_recognised_by_its_name() {
        let files = vec!["Geyser-Spigot.jar".to_string(), "other.jar".to_string()];
        assert!(present(&files, "geyser"));
        assert!(!present(&files, "floodgate"));
    }
}
