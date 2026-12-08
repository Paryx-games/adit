//! playit.gg: a free tunnel for people who cannot forward a port.
//!
//! Adit downloads the official `playitd` agent (checked against the SHA256 GitHub publishes for it), links
//! it to a playit account through playit's own browser approval, runs it hidden in the background, and
//! reads the tunnels it was given. Everything here talks to `api.playit.gg` with the agent's own key.

use crate::core::Core;
use crate::download::{self, Checksum};
use crate::util::{Ctx, R};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::oneshot;

/// Everything playit does is written to the dev log, so a problem in linking, the agent or the
/// tunnels can be followed step by step.
macro_rules! plog {
    ($($arg:tt)*) => {
        dev!("playit", $($arg)*)
    };
}

const API: &str = "https://api.playit.gg";
const RELEASE: &str = "https://api.github.com/repos/playit-cloud/playit-agent/releases/latest";
const ASSET: &str = "playitd-windows-x86_64-signed.exe";
const CLAIM_PATIENCE: Duration = Duration::from_secs(15 * 60);
const POLL: Duration = Duration::from_secs(20);
/// How often to look while a tunnel is still waiting for its address.
const EAGER: Duration = Duration::from_secs(2);
/// How long to keep looking that often.
const EAGER_FOR: Duration = Duration::from_secs(180);

#[derive(Default)]
struct Runtime {
    installing: Option<String>,
    claim: Option<Claim>,
    stop: Option<oneshot::Sender<()>>,
    running: bool,
    error: String,
    log: VecDeque<String>,
    /// Who the agent has just let in, with when, to tell tunnel visitors from people on this computer.
    peers: VecDeque<(Instant, String)>,
    data: Option<RunData>,
    /// The account's own tunnel list, which is where the address is first published.
    listed: Vec<Listed>,
    watcher: bool,
    eager_until: Option<Instant>,
    /// The tunnel picked for each server, so that a second tunnel for the same port cannot swap places with it.
    chosen: HashMap<String, String>,
    /// The saved choices have been read.
    loaded: bool,
    /// A tunnel is being created, so a second request must not make another.
    creating: bool,
    last_summary: String,
}

#[derive(Clone)]
struct Claim {
    code: String,
    state: &'static str,
}

static RT: LazyLock<Mutex<Runtime>> = LazyLock::new(Default::default);

fn rt() -> MutexGuard<'static, Runtime> {
    RT.lock().unwrap_or_else(|e| e.into_inner())
}

fn dir(core: &Core) -> PathBuf {
    core.root.join("playit")
}
fn exe(core: &Core) -> PathBuf {
    dir(core).join("playitd.exe")
}
fn secret_file(core: &Core) -> PathBuf {
    dir(core).join("secret.txt")
}

fn secret(core: &Core) -> Option<String> {
    let text = std::fs::read_to_string(secret_file(core)).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// What the playit API sends back for any call.
#[derive(Deserialize)]
#[serde(tag = "status", content = "data")]
enum Reply<T> {
    #[serde(rename = "success")]
    Success(T),
    #[serde(rename = "fail")]
    Fail(Value),
    #[serde(rename = "error")]
    Error(Value),
}

enum Outcome<T> {
    Done(T),
    /// A refusal the caller may want to act on, such as a claim that nobody approved yet.
    Refused(String),
}

async fn call<T: serde::de::DeserializeOwned>(
    core: &Core,
    path: &str,
    key: Option<&str>,
    body: Value,
) -> R<Outcome<T>> {
    let mut req = core
        .http
        .post(format!("{API}{path}"))
        .timeout(Duration::from_secs(30))
        .json(&body);
    if let Some(key) = key {
        req = req.header("Authorization", format!("Agent-Key {key}"));
    }
    let started = Instant::now();
    let res = req.send().await.map_err(|e| {
        plog!("POST {path} could not reach playit.gg: {e}");
        format!("Could not reach playit.gg: {e}")
    })?;
    let code = res.status();
    if code == reqwest::StatusCode::TOO_MANY_REQUESTS {
        plog!("POST {path} was rate limited (429)");
        return Err("playit.gg asked us to slow down. Try again in a minute".into());
    }
    let text = res.text().await.ctx("Could not read playit.gg's answer")?;
    let kind = text.split('"').nth(3).unwrap_or("?");
    // the answer to a key exchange holds the key, so only its outcome is written down
    let detail = if path == "/claim/exchange" || kind == "success" {
        String::new()
    } else {
        format!(": {}", text.chars().take(300).collect::<String>())
    };
    plog!(
        "POST {path} -> HTTP {} {kind} in {} ms{detail}",
        code.as_u16(),
        started.elapsed().as_millis()
    );
    parse_reply(&text)
}

fn parse_reply<T: serde::de::DeserializeOwned>(text: &str) -> R<Outcome<T>> {
    match serde_json::from_str::<Reply<T>>(text)
        .ctx("playit.gg sent an answer Adit does not understand")?
    {
        Reply::Success(v) => Ok(Outcome::Done(v)),
        Reply::Fail(v) => Ok(Outcome::Refused(
            v.as_str().map_or_else(|| v.to_string(), str::to_string),
        )),
        Reply::Error(v) => Err(format!("playit.gg reported an error: {v}")),
    }
}

async fn ok<T: serde::de::DeserializeOwned>(
    core: &Core,
    path: &str,
    key: Option<&str>,
    body: Value,
) -> R<T> {
    match call(core, path, key, body).await? {
        Outcome::Done(v) => Ok(v),
        Outcome::Refused(why) => Err(why),
    }
}

/* ---------- what the agent knows ---------- */

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct PortRange {
    from: u16,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct ApiTunnel {
    id: String,
    name: Option<String>,
    port: PortRange,
    proto: String,
    local_ip: String,
    local_port: u16,
    assigned_domain: String,
    custom_domain: Option<String>,
    disabled: Option<String>,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct RunData {
    agent_id: String,
    account_status: String,
    tunnels: Vec<ApiTunnel>,
    pending: Vec<Value>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Tunnel {
    pub id: String,
    pub name: String,
    /// The address players reach, such as `something.joinmc.link` or `name.gl.at.ply.gg`.
    pub host: String,
    pub port: u16,
    pub local_port: u16,
    pub disabled: bool,
    /// Every Adit server this tunnel leads to. Servers can share a port (only one runs at a time), so
    /// a tunnel can serve several, and each of them has to find it.
    pub servers: Vec<String>,
    /// The servers this tunnel is the one in use for. Others for the same server are duplicates.
    pub chosen_for: Vec<String>,
}

/// A tunnel as the account lists it. Its address may not be known yet.
#[derive(Clone, Debug)]
struct Listed {
    tunnel: Tunnel,
    /// Playit has not allocated an address yet.
    waiting: bool,
    created: String,
    /// The agent the tunnel is assigned to, when it has one.
    agent: String,
}

/// Reads `/tunnels/list` loosely, so a field playit adds or changes cannot hide every tunnel.
fn parse_listed(core: &Core, body: &Value) -> Vec<Listed> {
    let servers = core.servers();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    body["tunnels"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let allocated = &t["alloc"]["data"];
            let host = text(&allocated["assigned_domain"]);
            let local_ip = t["origin"]["data"]["local_ip"]
                .as_str()
                .unwrap_or("127.0.0.1");
            let local_port = t["origin"]["data"]["local_port"].as_u64().unwrap_or(0) as u16;
            let local = matches!(local_ip, "127.0.0.1" | "::1" | "0.0.0.0");
            let tcp = matches!(t["port_type"].as_str().unwrap_or("tcp"), "tcp" | "both");
            let serving = servers
                .iter()
                .filter(|s| {
                    local
                        && tcp
                        && local_port != 0
                        && crate::props::port(&s.game_dir()) == local_port
                })
                .map(|s| s.id.clone())
                .collect();
            Listed {
                waiting: host.is_empty() && t["alloc"]["status"] != "disabled",
                created: text(&t["created_at"]),
                agent: text(&t["origin"]["data"]["agent_id"]),
                tunnel: Tunnel {
                    id: text(&t["id"]),
                    name: text(&t["name"]),
                    host,
                    port: allocated["port_start"].as_u64().unwrap_or(0) as u16,
                    local_port,
                    // `active` follows whether the agent is connected at that moment and flickers while it
                    // reconnects, so only an explicit disabled allocation counts as disabled
                    disabled: t["alloc"]["status"] == "disabled",
                    servers: serving,
                    chosen_for: Vec::new(),
                },
            }
        })
        .collect()
}

/// The tunnels that have an address. What the agent reports comes first, because that is what the player
/// reaches; the account list adds anything the agent does not mention. Where a server has several tunnels
/// one is marked `chosen`, and it stays the same one from call to call.
fn tunnels_of(
    core: &Core,
    data: Option<&RunData>,
    listed: &[Listed],
    chosen: &HashMap<String, String>,
) -> Vec<Tunnel> {
    let servers = core.servers();
    let mut all: Vec<Tunnel> = data
        .into_iter()
        .flat_map(|d| d.tunnels.iter())
        // a tunnel that has no address yet is still being set up
        .filter(|t| {
            !t.assigned_domain.is_empty() || t.custom_domain.as_ref().is_some_and(|d| !d.is_empty())
        })
        .map(|t| {
            let local = t.local_ip == "127.0.0.1" || t.local_ip == "::1" || t.local_ip == "0.0.0.0";
            let tcp = t.proto == "tcp" || t.proto == "both";
            let serving = servers
                .iter()
                .filter(|s| local && tcp && crate::props::port(&s.game_dir()) == t.local_port)
                .map(|s| s.id.clone())
                .collect();
            Tunnel {
                id: t.id.clone(),
                name: t.name.clone().unwrap_or_default(),
                host: t
                    .custom_domain
                    .clone()
                    .filter(|d| !d.is_empty())
                    .unwrap_or_else(|| t.assigned_domain.clone()),
                port: t.port.from,
                local_port: t.local_port,
                disabled: t.disabled.is_some(),
                servers: serving,
                chosen_for: Vec::new(),
            }
        })
        .collect();
    // the account list is steady while the agent's own report comes and goes, so where both describe a
    // tunnel the account's view of which server it serves, and whether it is disabled, wins
    for t in &mut all {
        if let Some(l) = listed
            .iter()
            .find(|l| l.tunnel.id.eq_ignore_ascii_case(&t.id))
        {
            if !l.tunnel.servers.is_empty() {
                t.servers = l.tunnel.servers.clone();
            }
            t.disabled = l.tunnel.disabled;
        }
    }
    let known: Vec<String> = all.iter().map(|t| t.id.to_lowercase()).collect();
    all.extend(
        listed
            .iter()
            .filter(|l| !l.waiting && !l.tunnel.host.is_empty() && l.tunnel.port != 0)
            .filter(|l| !known.contains(&l.tunnel.id.to_lowercase()))
            .map(|l| l.tunnel.clone()),
    );
    let created = |id: &str| {
        listed
            .iter()
            .find(|l| l.tunnel.id.eq_ignore_ascii_case(id))
            .map_or("~".to_string(), |l| l.created.clone())
    };
    for server in &servers {
        let mut group: Vec<usize> = (0..all.len())
            .filter(|&i| all[i].servers.contains(&server.id))
            .collect();
        // working ones first, then the oldest, then by id, so the order never depends on what playit sends first
        group.sort_by_key(|&i| (all[i].disabled, created(&all[i].id), all[i].id.clone()));
        let sticky = chosen.get(&server.id).and_then(|id| {
            group
                .iter()
                .copied()
                .find(|&i| all[i].id == *id && !all[i].disabled)
        });
        if let Some(i) = sticky.or_else(|| group.first().copied()) {
            all[i].chosen_for.push(server.id.clone());
        }
    }
    all
}

fn chosen_file(core: &Core) -> PathBuf {
    dir(core).join("chosen.json")
}

/// Reads the tunnels chosen in earlier runs, once, so a restart does not change which one a server uses.
fn load_chosen(core: &Core) {
    let mut rt = rt();
    if rt.loaded {
        return;
    }
    rt.loaded = true;
    if let Some(saved) = std::fs::read_to_string(chosen_file(core))
        .ok()
        .and_then(|t| serde_json::from_str::<HashMap<String, String>>(&t).ok())
    {
        for (server, tunnel) in saved {
            rt.chosen.entry(server).or_insert(tunnel);
        }
    }
}

fn save_chosen(core: &Core) {
    let text = serde_json::to_string_pretty(&rt().chosen).unwrap_or_default();
    let _ = std::fs::create_dir_all(dir(core));
    if let Err(e) = std::fs::write(chosen_file(core), text) {
        plog!("could not save the chosen tunnels: {e}");
    }
}

/// Remembers which tunnel is in use for each server.
fn settle(core: &Core) {
    let mut rt = rt();
    let found = tunnels_of(core, rt.data.as_ref(), &rt.listed, &rt.chosen);
    for t in &found {
        for server in &t.chosen_for {
            if rt.chosen.get(server) != Some(&t.id) {
                drop(rt);
                plog!(
                    "server {server} uses tunnel {} ({}:{})",
                    t.id,
                    t.host,
                    t.port
                );
                rt = self::rt();
                rt.chosen.insert(server.clone(), t.id.clone());
                drop(rt);
                save_chosen(core);
                rt = self::rt();
            }
        }
    }
    drop(rt);
    // the address players are shown follows the tunnel, unless the person chose to use their own
    for server in core.servers() {
        if server.public_custom {
            continue;
        }
        let Some(t) = found
            .iter()
            .find(|t| t.chosen_for.contains(&server.id) && !t.disabled)
        else {
            continue;
        };
        let address = format!("{}:{}", t.host, t.port);
        if server.public_address != address {
            let _ = core.edit_server(&server.id, |s| s.public_address = address.clone());
        }
    }
}

/// True when a record pointing at `saved` no longer leads to `now`.
fn moved(saved: (&str, u16), now: (&str, u16)) -> bool {
    !saved
        .0
        .trim_end_matches('.')
        .eq_ignore_ascii_case(now.0.trim_end_matches('.'))
        || saved.1 != now.1
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub installed: bool,
    pub version: String,
    /// An account is linked, so the agent has a key.
    pub linked: bool,
    pub running: bool,
    /// Set while the agent is downloading.
    pub installing: String,
    pub claim_url: String,
    /// `waiting`, `approve`, `accepted`, `rejected` or `expired` while linking, otherwise empty.
    pub claim_state: String,
    pub account: String,
    pub error: String,
    pub log: Vec<String>,
    pub tunnels: Vec<Tunnel>,
    pub pending: usize,
    /// A tunnel is being created right now.
    pub creating: bool,
}

pub fn status(core: &Core) -> Status {
    let rt = rt();
    let account = rt
        .data
        .as_ref()
        .map(|d| d.account_status.clone())
        .unwrap_or_default();
    let tunnels = tunnels_of(core, rt.data.as_ref(), &rt.listed, &rt.chosen);
    // The agent's own "pending" count comes and goes while a finished tunnel reconnects, so what is still
    // waiting is judged from the account list, plus agent tunnels that have no address and are not listed.
    let unlisted = rt.data.as_ref().map_or(0, |d| {
        d.tunnels
            .iter()
            .filter(|t| {
                t.assigned_domain.is_empty()
                    && t.custom_domain.as_ref().is_none_or(|d| d.is_empty())
                    && !rt
                        .listed
                        .iter()
                        .any(|l| l.tunnel.id.eq_ignore_ascii_case(&t.id))
            })
            .count()
    });
    let pending = rt.listed.iter().filter(|l| l.waiting).count() + unlisted;
    Status {
        installed: exe(core).is_file(),
        version: std::fs::read_to_string(dir(core).join("version.txt"))
            .unwrap_or_default()
            .trim()
            .to_string(),
        linked: secret(core).is_some(),
        running: rt.running,
        installing: rt.installing.clone().unwrap_or_default(),
        claim_url: rt
            .claim
            .as_ref()
            .map(|c| format!("https://playit.gg/claim/{}", c.code))
            .unwrap_or_default(),
        claim_state: rt
            .claim
            .as_ref()
            .map(|c| c.state.to_string())
            .unwrap_or_default(),
        account,
        error: rt.error.clone(),
        log: rt.log.iter().cloned().collect(),
        tunnels,
        pending,
        creating: rt.creating,
    }
}

/// How many lines of a playit's output are kept.
const KEPT_LINES: usize = 200;

/// A line of output without the colour codes and control characters a terminal would act on.
pub fn plain_line(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // an escape sequence ends at its first letter
            if chars.next() == Some('[') {
                chars.by_ref().find(char::is_ascii_alphabetic);
            }
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out.trim().chars().take(300).collect()
}

pub fn keep_line(log: &mut VecDeque<String>, line: String) {
    if log.back() == Some(&line) {
        return;
    }
    if log.len() >= KEPT_LINES {
        log.pop_front();
    }
    log.push_back(line);
}

/// A playit that Adit is running, with what it has printed.
#[derive(Serialize)]
pub struct Shell {
    pub name: String,
    pub detail: String,
    pub lines: Vec<String>,
}

pub fn shells(core: &Core) -> Vec<Shell> {
    let mut out = Vec::new();
    {
        let rt = rt();
        if rt.running {
            out.push(Shell {
                name: "Playit".into(),
                detail: "Adit's agent".into(),
                lines: rt.log.iter().cloned().collect(),
            });
        }
    }
    for server in core.servers() {
        let lines = core.live(&server.id, |l| {
            l.companion
                .as_ref()
                .is_some_and(|c| !c.is_closed())
                .then(|| l.companion_log.iter().cloned().collect())
        });
        if let Some(lines) = lines {
            out.push(Shell {
                detail: server
                    .playit_exe()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .unwrap_or_default(),
                name: server.name,
                lines,
            });
        }
    }
    out
}

fn note(line: String) {
    let mut rt = rt();
    keep_line(&mut rt.log, line);
}

fn fail(core: &Core, text: impl Into<String>) {
    rt().error = text.into();
    core.events.emit("playit", ());
}

/* ---------- download ---------- */

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    #[serde(default)]
    digest: Option<String>,
    browser_download_url: String,
}

fn pick_asset(release: &Release) -> R<(&ReleaseAsset, String)> {
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == ASSET)
        .ok_or("This playit release has no Windows agent")?;
    let sum = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("GitHub published no checksum for the playit agent, so Adit will not install it")?;
    Ok((asset, sum.to_ascii_lowercase()))
}

/// Downloads the agent in the background.
pub fn install(core: &Arc<Core>) -> R<()> {
    {
        let mut rt = rt();
        if rt.installing.is_some() {
            return Err("The playit agent is already downloading".into());
        }
        rt.installing = Some("Looking up the latest playit agent".into());
        rt.error.clear();
    }
    plog!("downloading the playit agent");
    let task_core = core.clone();
    tokio::spawn(async move {
        let result = download_agent(&task_core).await;
        rt().installing = None;
        match &result {
            Ok(()) => plog!("the playit agent is installed"),
            Err(e) => plog!("the download failed: {e}"),
        }
        if let Err(e) = result {
            fail(
                &task_core,
                format!("Could not download the playit agent: {e}"),
            );
        }
        task_core.events.emit("playit", ());
    });
    core.events.emit("playit", ());
    Ok(())
}

async fn download_agent(core: &Arc<Core>) -> R<()> {
    let release: Release = download::json(core.http.get(RELEASE)).await?;
    let (asset, sum) = pick_asset(&release)?;
    if !asset
        .browser_download_url
        .starts_with("https://github.com/playit-cloud/playit-agent/releases/download/")
    {
        return Err("The download link is not from playit's GitHub releases".into());
    }
    plog!(
        "latest release is {}; asset {} with checksum {}",
        release.tag_name,
        asset.name,
        sum
    );
    rt().installing = Some(format!("Downloading playit {}", release.tag_name));
    let was_running = rt().running;
    if was_running {
        stop(core);
    }
    download::file(
        &core.http,
        &asset.browser_download_url,
        &exe(core),
        Checksum::Sha256(sum),
        |_, _| {},
    )
    .await?;
    std::fs::write(dir(core).join("version.txt"), &release.tag_name)
        .ctx("Could not save the version")?;
    if was_running {
        start(core)?;
    }
    Ok(())
}

/* ---------- linking an account ---------- */

fn claim_code() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 5];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Starts linking this PC to a playit account. The person approves it in their browser.
pub fn claim_start(core: &Arc<Core>) -> R<String> {
    if secret(core).is_some() {
        return Err("An account is already linked".into());
    }
    let code = claim_code();
    plog!(
        "linking started with code {code}; waiting for approval at https://playit.gg/claim/{code}"
    );
    {
        let mut rt = rt();
        if rt.claim.is_some() {
            return Err("Linking is already in progress".into());
        }
        rt.claim = Some(Claim {
            code: code.clone(),
            state: "waiting",
        });
        rt.error.clear();
    }
    let core = core.clone();
    let task_code = code.clone();
    tokio::spawn(async move {
        let result = claim(&core, &task_code).await;
        let mut rt = rt();
        match result {
            Ok(()) => rt.claim = None,
            Err(e) => {
                let state = rt.claim.as_ref().map_or("", |c| c.state);
                // a cancelled claim has already been cleared
                if rt.claim.is_some() {
                    rt.claim = if state == "rejected" || state == "expired" {
                        Some(Claim {
                            code: task_code,
                            state: if state == "rejected" {
                                "rejected"
                            } else {
                                "expired"
                            },
                        })
                    } else {
                        None
                    };
                    rt.error = e;
                }
            }
        }
        drop(rt);
        core.events.emit("playit", ());
    });
    Ok(format!("https://playit.gg/claim/{code}"))
}

pub fn claim_cancel(core: &Core) {
    rt().claim = None;
    core.events.emit("playit", ());
}

fn set_claim(state: &'static str) -> bool {
    match rt().claim.as_mut() {
        Some(c) => {
            c.state = state;
            true
        }
        None => false,
    }
}

async fn claim(core: &Arc<Core>, code: &str) -> R<()> {
    let end = std::time::Instant::now() + CLAIM_PATIENCE;
    loop {
        if rt().claim.as_ref().is_none_or(|c| c.code != code) {
            return Err("Linking was cancelled".into());
        }
        if std::time::Instant::now() > end {
            set_claim("expired");
            return Err("The link was not approved in time. Start again".into());
        }
        let setup: Outcome<String> = call(
            core,
            "/claim/setup",
            None,
            json!({ "code": code, "agent_type": "self-managed", "version": format!("adit {}", env!("CARGO_PKG_VERSION")) }),
        )
        .await?;
        match setup {
            Outcome::Done(s) if s == "UserAccepted" => {
                plog!("linking was approved");
                break;
            }
            Outcome::Done(s) if s == "UserRejected" => {
                set_claim("rejected");
                return Err("Linking was declined in the browser".into());
            }
            Outcome::Done(s) => {
                if rt().claim.as_ref().is_some_and(|c| {
                    c.state
                        != if s == "WaitingForUser" {
                            "approve"
                        } else {
                            "waiting"
                        }
                }) {
                    plog!("linking state: {s}");
                }
                set_claim(if s == "WaitingForUser" {
                    "approve"
                } else {
                    "waiting"
                });
            }
            Outcome::Refused(why) => {
                set_claim("expired");
                return Err(format!("playit.gg refused the link ({why}). Start again"));
            }
        }
        core.events.emit("playit", ());
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    set_claim("accepted");
    core.events.emit("playit", ());
    #[derive(Deserialize)]
    struct Key {
        secret_key: String,
    }
    let key = loop {
        if rt().claim.is_none() {
            return Err("Linking was cancelled".into());
        }
        match call::<Key>(core, "/claim/exchange", None, json!({ "code": code })).await? {
            Outcome::Done(k) => break k.secret_key,
            Outcome::Refused(_) => tokio::time::sleep(Duration::from_secs(2)).await,
        }
    };
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("playit.gg sent a key Adit does not recognise".into());
    }
    std::fs::create_dir_all(dir(core)).ctx("Could not create the playit folder")?;
    std::fs::write(secret_file(core), key).ctx("Could not save the playit key")?;
    plog!("the key was saved; the account is linked");
    if exe(core).is_file() {
        let _ = start(core);
    }
    Ok(())
}

/* ---------- running the agent ---------- */

pub fn start(core: &Arc<Core>) -> R<()> {
    if !exe(core).is_file() {
        return Err("Download the playit agent first".into());
    }
    if secret(core).is_none() {
        return Err("Link a playit account first".into());
    }
    {
        let mut rt = rt();
        if rt.running {
            return Ok(());
        }
        rt.running = true;
        rt.error.clear();
    }
    plog!("starting the agent {}", exe(core).display());
    end_stale_agents(core);
    let mut cmd = Command::new(exe(core));
    cmd.arg("--secret-path")
        .arg(secret_file(core))
        // our own pipe, so an agent installed from playit's site is left alone
        .arg("--socket-path")
        .arg(format!(r"\\.\pipe\adit-playit-{}", std::process::id()))
        .current_dir(dir(core))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            rt().running = false;
            return Err(format!("Could not start the playit agent: {e}"));
        }
    };
    core.job.adopt(&child);
    plog!(
        "the agent is running as process {}",
        child.id().map_or("?".to_string(), |p| p.to_string())
    );
    let (tx, mut rx) = oneshot::channel();
    rt().stop = Some(tx);
    let pipes: Vec<Box<dyn tokio::io::AsyncRead + Unpin + Send>> = vec![
        Box::new(child.stdout.take().expect("piped")),
        Box::new(child.stderr.take().expect("piped")),
    ];
    for pipe in pipes {
        tokio::spawn(async move {
            let mut lines = BufReader::new(pipe).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = plain_line(&line);
                if line.is_empty() {
                    continue;
                }
                plog!("agent: {line}");
                let mut rt = rt();
                if let Some(peer) = line
                    .split("peer_addr: ")
                    .nth(1)
                    .and_then(|r| r.split(',').next())
                {
                    if rt.peers.len() >= 20 {
                        rt.peers.pop_front();
                    }
                    rt.peers
                        .push_back((Instant::now(), peer.trim().to_string()));
                }
                keep_line(&mut rt.log, line);
            }
        });
    }
    let core2 = core.clone();
    tokio::spawn(async move {
        let code = tokio::select! {
            status = child.wait() => status.ok().and_then(|s| s.code()),
            _ = &mut rx => { let _ = child.kill().await; Some(0) }
        };
        plog!(
            "the agent exited (code {})",
            code.map_or("unknown".to_string(), |c| c.to_string())
        );
        {
            let mut rt = rt();
            rt.running = false;
            rt.stop = None;
            rt.data = None;
            if code != Some(0) {
                rt.error = format!(
                    "The playit agent stopped (exit code {})",
                    code.map_or("unknown".into(), |c| c.to_string())
                );
            }
        }
        core2.events.emit("playit", ());
    });
    watch(core);
    core.events.emit("playit", ());
    Ok(())
}

pub fn stop(core: &Core) {
    plog!("stopping the agent");
    if let Some(tx) = rt().stop.take() {
        let _ = tx.send(());
    }
    core.events.emit("playit", ());
}

/// Forgets the linked account and stops the agent.
pub fn unlink(core: &Core) -> R<()> {
    plog!("unlinking the account");
    stop(core);
    match std::fs::remove_file(secret_file(core)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Could not remove the playit key: {e}")),
    }
    forget_tunnels(core);
    let mut rt = rt();
    rt.claim = None;
    rt.error.clear();
    drop(rt);
    core.events.emit("playit", ());
    Ok(())
}

/// Drops everything that depended on the account: the tunnels, the choice between them, the address shown to
/// players and any SRV record set up to point at a tunnel. A record that still exists in DNS is ignored, as
/// if it were not there, and a record or address that merely matches a tunnel's address counts as the
/// tunnel's. One that leads somewhere else, such as a router, is not touched.
fn forget_tunnels(core: &Core) {
    let found = {
        let rt = rt();
        tunnels_of(core, rt.data.as_ref(), &rt.listed, &rt.chosen)
    };
    {
        let mut rt = rt();
        rt.data = None;
        rt.listed.clear();
        rt.chosen.clear();
    }
    let _ = std::fs::remove_file(chosen_file(core));
    for server in core.servers() {
        let hosts: Vec<&str> = found
            .iter()
            .filter(|t| t.servers.contains(&server.id))
            .map(|t| t.host.as_str())
            .collect();
        let theirs = |address: &str| {
            let host = address
                .split(':')
                .next()
                .unwrap_or("")
                .trim_end_matches('.');
            !host.is_empty()
                && (is_playit_address(host) || hosts.iter().any(|h| h.eq_ignore_ascii_case(host)))
        };
        let record = theirs(&server.public.target_host);
        let address = theirs(&server.public_address);
        if record || address {
            let _ = core.edit_server(&server.id, |s| {
                if record {
                    s.public = crate::config::PublicPlan::default();
                }
                if address {
                    s.public_address.clear();
                    s.public_custom = false;
                }
            });
        }
    }
}

pub(crate) fn is_playit_address(address: &str) -> bool {
    let host = address.split(':').next().unwrap_or("").to_ascii_lowercase();
    [".ply.gg", ".playit.gg", ".joinmc.link", ".playit.plus"]
        .iter()
        .any(|suffix| host.ends_with(suffix))
}

/// Ends agents left over from an earlier run. Two of them sharing one key keep knocking each other off.
fn end_stale_agents(core: &Core) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let path = exe(core).display().to_string().replace('\'', "''");
        let script = format!(
            "Get-CimInstance Win32_Process -Filter \"Name='playitd.exe'\" | Where-Object {{ $_.ExecutablePath -eq '{path}' }} | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force }}"
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(0x0800_0000)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    let _ = core;
}

/// Says where a connection came from. The playit agent hands tunnel visitors to the server from this
/// computer, so a connection from here is matched with the agent's own record of who it just let in.
pub fn describe_origin(addr: &str) -> String {
    let Ok(socket) = addr.parse::<std::net::SocketAddr>() else {
        return addr.to_string();
    };
    let ip = socket.ip();
    if ip.is_loopback() {
        let recent = rt()
            .peers
            .iter()
            .rev()
            .find(|(at, _)| at.elapsed() < Duration::from_secs(10))
            .map(|(_, peer)| peer.clone());
        return match recent {
            Some(peer) => format!(
                "Tunnel ({})",
                peer.rsplit_once(':').map_or(peer.as_str(), |(h, _)| h)
            ),
            None => "This computer".into(),
        };
    }
    let private = match ip {
        std::net::IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
        std::net::IpAddr::V6(v6) => (v6.segments()[0] & 0xfe00) == 0xfc00,
    };
    if private {
        format!("Local network ({ip})")
    } else {
        format!("Direct ({ip})")
    }
}

/// Called when the service starts and ends.
pub fn start_if_wanted(core: &Arc<Core>) {
    let (auto, downloaded, linked) = (
        core.settings().playit_autostart,
        exe(core).is_file(),
        secret(core).is_some(),
    );
    plog!(
        "service started: start with the service is {}, agent downloaded: {downloaded}, account linked: {linked}",
        if auto { "on" } else { "off" }
    );
    if auto && downloaded && linked {
        if let Err(e) = start(core) {
            plog!("could not start the agent: {e}");
        }
    }
}

/// A tunnel only carries players while the agent runs, so starting a server brings it up when an
/// account is linked, whatever the start-with-the-service setting says.
pub fn start_for_server(core: &Arc<Core>) {
    if !exe(core).is_file() || secret(core).is_none() {
        plog!("a server is starting; playit is not set up (agent downloaded: {}, account linked: {}), so there is no tunnel", exe(core).is_file(), secret(core).is_some());
        return;
    }
    if rt().running {
        plog!("a server is starting; the agent is already running");
        return;
    }
    plog!("a server is starting, so starting the agent for its tunnel");
    if let Err(e) = start(core) {
        plog!("could not start the agent: {e}");
    }
}

/* ---------- tunnels ---------- */

/// Playit turned the key down, for example because the agent was deleted on playit.gg.
fn key_refused(core: &Core, why: &str) {
    plog!("the stored key was refused ({why}); forgetting it so the account can be linked again");
    stop(core);
    let _ = std::fs::remove_file(secret_file(core));
    forget_tunnels(core);
    let mut rt = rt();
    rt.error = "playit.gg no longer accepts this link, probably because the agent was deleted on playit.gg. Link your account again".into();
    drop(rt);
    core.events.emit("playit", ());
}

async fn refresh(core: &Arc<Core>) -> R<()> {
    let key = secret(core).ok_or("No playit account is linked")?;
    load_chosen(core);
    let data: RunData = match ok(core, "/agents/rundata", Some(&key), json!({})).await {
        Ok(d) => d,
        Err(e) => {
            if e.contains("InvalidAgentKey") {
                key_refused(core, &e);
                // the key is already dropped and the page told, so the raw API reply is not worth showing
                return Err(explain("InvalidAgentKey"));
            }
            return Err(e);
        }
    };
    rt().data = Some(data);
    // the account list is what the dashboard shows, so it is where a new address appears first
    match ok::<Value>(
        core,
        "/tunnels/list",
        Some(&key),
        json!({ "tunnel_id": null, "agent_id": null }),
    )
    .await
    {
        Ok(body) => {
            let listed = parse_listed(core, &body);
            rt().listed = listed;
        }
        Err(e) => {
            plog!("could not read the tunnel list: {e}");
            note(format!("Could not read the tunnel list: {e}"));
        }
    }
    settle(core);
    summarise(core);
    if crate::devlog::on() {
        probe_origins().await;
    }
    Ok(())
}

static LAST_PROBE: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new(String::new()));

/// Dev log only: whether anything is listening where each tunnel hands connections to, which is
/// the usual reason a tunnel that looks healthy lets nobody in.
async fn probe_origins() {
    let mut ports: Vec<u16> = rt()
        .listed
        .iter()
        .filter(|l| !l.tunnel.disabled && l.tunnel.local_port != 0)
        .map(|l| l.tunnel.local_port)
        .collect();
    ports.sort_unstable();
    ports.dedup();
    let mut line = String::new();
    for port in ports {
        let up = tokio::time::timeout(
            Duration::from_millis(600),
            tokio::net::TcpStream::connect(("127.0.0.1", port)),
        )
        .await
        .is_ok_and(|r| r.is_ok());
        line += &format!(
            "127.0.0.1:{port} {}; ",
            if up {
                "accepts connections"
            } else {
                "is NOT accepting connections, so the tunnel has nowhere to send players (is the server running?)"
            }
        );
    }
    let mut last = LAST_PROBE.lock().unwrap_or_else(|e| e.into_inner());
    if !line.is_empty() && *last != line {
        plog!("tunnel destinations: {line}");
        *last = line;
    }
}

/// Writes what playit currently reports, but only when it differs from the last time.
fn summarise(core: &Core) {
    let mut rt = rt();
    let agent = rt
        .data
        .as_ref()
        .map(|d| d.agent_id.clone())
        .unwrap_or_default();
    let line = format!(
        "agent {agent}: agent reports {} tunnel(s), {} pending; account lists {}{}",
        rt.data.as_ref().map_or(0, |d| d.tunnels.len()),
        rt.data.as_ref().map_or(0, |d| d.pending.len()),
        rt.listed.len(),
        rt.listed
            .iter()
            .map(|l| format!(
                "\n    {} {:?} {}:{} -> local {} ({}{}{})",
                l.tunnel.id,
                l.tunnel.name,
                if l.tunnel.host.is_empty() {
                    "<no address yet>"
                } else {
                    &l.tunnel.host
                },
                l.tunnel.port,
                l.tunnel.local_port,
                if l.waiting { "waiting" } else { "allocated" },
                if !l.tunnel.servers.is_empty() {
                    ", matches a server"
                } else {
                    ""
                },
                if l.tunnel.disabled { ", disabled" } else { "" },
            ))
            .collect::<String>()
    );
    let _ = core;
    if rt.last_summary != line {
        rt.last_summary = line.clone();
        drop(rt);
        plog!("{line}");
    }
}

pub async fn refresh_now(core: &Arc<Core>) -> R<()> {
    refresh(core).await?;
    notice_moves(core);
    core.events.emit("playit", ());
    Ok(())
}

fn watch(core: &Arc<Core>) {
    {
        let mut rt = rt();
        if rt.watcher {
            return;
        }
        rt.watcher = true;
    }
    let core = core.clone();
    tokio::spawn(async move {
        loop {
            if !rt().running {
                break;
            }
            // the agent needs a moment to register before it has anything to report
            if let Err(e) = refresh(&core).await {
                plog!("refresh failed: {e}");
                rt().error = e;
            } else {
                rt().error.clear();
                notice_moves(&core);
            }
            core.events.emit("playit", ());
            let eager = rt().eager_until.is_some_and(|t| Instant::now() < t);
            tokio::time::sleep(if eager { EAGER } else { POLL }).await;
        }
        rt().watcher = false;
    });
}

/// Flags every server whose custom domain still points at an address its tunnel no longer has.
fn notice_moves(core: &Arc<Core>) {
    let tunnels = {
        let rt = rt();
        tunnels_of(core, rt.data.as_ref(), &rt.listed, &rt.chosen)
    };
    for server in core.servers() {
        let plan = &server.public;
        if plan.domain.is_empty() || plan.target_host.is_empty() || plan.stale {
            continue;
        }
        let Some(t) = tunnels
            .iter()
            .find(|t| t.servers.contains(&server.id) && !t.disabled)
        else {
            continue;
        };
        if moved((&plan.target_host, plan.target_port), (&t.host, t.port)) {
            let _ = core.edit_server(&server.id, |s| {
                s.public.stale = true;
                s.public.detected = false;
            });
            core.log(
                &server.id,
                "warn",
                format!(
                    "The playit address changed to {}:{}. Update the SRV record for {}.",
                    t.host, t.port, plan.domain
                ),
            );
            core.alert(
                &server.id,
                "has a new playit address",
                format!(
                    "{}:{}. Update the SRV record for {}.",
                    t.host, t.port, plan.domain
                ),
            );
            core.changed();
        }
    }
}

/// The tunnel for a server, if the agent has one.
pub fn tunnel_for(core: &Core, id: &str) -> Option<Tunnel> {
    let rt = rt();
    tunnels_of(core, rt.data.as_ref(), &rt.listed, &rt.chosen)
        .into_iter()
        .find(|t| t.chosen_for.iter().any(|s| s == id) && !t.disabled)
}

/// Seven random lowercase letters and digits that mark a tunnel as one Adit made.
fn tag() -> String {
    use rand::Rng;
    const SET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    (0..7)
        .map(|_| char::from(SET[rng.gen_range(0..SET.len())]))
        .collect()
}

fn ascii_name(name: &str, tag: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "server" } else { slug };
    format!("adit-{tag}-{slug}").chars().take(32).collect()
}

/// Clears the "creating" flag however the request ends.
struct Creating;
impl Drop for Creating {
    fn drop(&mut self) {
        rt().creating = false;
    }
}

/// Asks playit for a Minecraft Java tunnel to a server's port, unless one is already there or on its way.
pub async fn create_tunnel(core: &Arc<Core>, id: &str, force: bool) -> R<()> {
    let server = core.server(id)?;
    let key = secret(core).ok_or("Link a playit account first")?;
    if !rt().running {
        return Err("Start the playit agent first".into());
    }
    {
        let mut rt = rt();
        if rt.creating {
            plog!(
                "a tunnel for {} is already being created; not asking for another",
                server.name
            );
            return Ok(());
        }
        rt.creating = true;
    }
    let _guard = Creating;
    plog!(
        "tunnel wanted for {} (port {})",
        server.name,
        crate::props::port(&server.game_dir())
    );
    refresh(core).await?;
    let agent_id = rt()
        .data
        .as_ref()
        .map(|d| d.agent_id.clone())
        .unwrap_or_default();
    if agent_id.is_empty() {
        return Err("The agent has not registered with playit yet. Try again in a moment".into());
    }
    if let Some(t) = tunnel_for(core, id) {
        plog!(
            "{} already has a tunnel, {}:{}; nothing to create",
            server.name,
            t.host,
            t.port
        );
        return Ok(());
    }
    let port = crate::props::port(&server.game_dir());
    // an automatic request never adds to tunnels the account already has, whatever the agent happens to be
    // reporting at that moment, because the person is offered those first
    if !force {
        let existing = rt().listed.iter().any(|l| !l.tunnel.disabled);
        if existing {
            plog!("the account already has tunnels; not creating another unless asked to");
            return Ok(());
        }
    }
    // one made a moment ago that has no address yet must not be made twice
    let waiting = {
        let rt = rt();
        rt.listed
            .iter()
            .any(|l| l.waiting && l.tunnel.local_port == port)
            || rt.data.as_ref().is_some_and(|d| {
                d.tunnels
                    .iter()
                    .any(|t| t.local_port == port && t.assigned_domain.is_empty())
            })
    };
    if waiting {
        plog!("a tunnel for port {port} exists but has no address yet; waiting for it instead of creating another");
    } else {
        let tag = tag();
        let body = json!({
            "name": ascii_name(&server.name, &tag),
            "tunnel_type": "minecraft-java",
            "port_type": "tcp",
            "port_count": 1,
            "origin": { "type": "agent", "data": { "agent_id": agent_id, "local_ip": "127.0.0.1", "local_port": port } },
            "enabled": true,
            "alloc": null,
            "firewall_id": null,
            "proxy_protocol": null,
        });
        plog!("creating a tunnel: {body}");
        match call::<Value>(core, "/tunnels/create", Some(&key), body).await? {
            Outcome::Done(made) => {
                plog!("playit created it with tag {tag}: {made}");
                // the id is known now, so this tunnel is the one used whatever else is on the account
                if let Some(tid) = made["id"].as_str() {
                    rt().chosen.insert(id.to_string(), tid.to_string());
                    save_chosen(core);
                }
                note(format!("Asked playit for a tunnel: {made}"));
            }
            Outcome::Refused(why) => {
                plog!("playit refused: {why}");
                return Err(explain(&why));
            }
        }
    }
    // playit hands the address out a little after the tunnel exists, so look quickly for a while
    // and then leave the watcher to keep looking rather than reporting a failure
    rt().eager_until = Some(Instant::now() + EAGER_FOR);
    for round in 1..=10 {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        if refresh(core).await.is_ok() && tunnel_for(core, id).is_some() {
            plog!("the address arrived after {round} look(s)");
            break;
        }
    }
    core.events.emit("playit", ());
    Ok(())
}

/// Points an existing tunnel at a server's port so it can be used instead of making a new one.
pub async fn use_tunnel(core: &Arc<Core>, id: &str, tunnel_id: &str) -> R<()> {
    let server = core.server(id)?;
    let key = secret(core).ok_or("Link a playit account first")?;
    refresh(core).await?;
    let (agent_id, theirs) = {
        let rt = rt();
        (
            rt.data
                .as_ref()
                .map(|d| d.agent_id.clone())
                .unwrap_or_default(),
            rt.listed
                .iter()
                .find(|l| l.tunnel.id.eq_ignore_ascii_case(tunnel_id))
                .map(|l| l.agent.clone()),
        )
    };
    let theirs = theirs.ok_or("That tunnel is not on this account any more")?;
    let port = crate::props::port(&server.game_dir());
    plog!(
        "pointing tunnel {tunnel_id} at port {port} for {}",
        server.name
    );
    let body = json!({
        "tunnel_id": tunnel_id,
        "local_ip": "127.0.0.1",
        "local_port": port,
        // playit does not allow moving a tunnel to another agent, so it is only named when it is already ours
        "agent_id": if theirs == agent_id { Some(agent_id.clone()) } else { None },
        "enabled": true,
    });
    match call::<Value>(core, "/tunnels/update", Some(&key), body).await? {
        Outcome::Done(_) => {}
        Outcome::Refused(why) => {
            plog!("playit would not update the tunnel: {why}");
            return Err(match why.as_str() {
                "ChangingAgentIdNotAllowed" | "CannotUpdateLocalAddressForUnassignedTunnel" => {
                    "That tunnel belongs to a different agent, so playit will not move it here. Create a new tunnel, or delete the old one on playit.gg".to_string()
                }
                other => explain(other),
            });
        }
    }
    rt().chosen.insert(id.to_string(), tunnel_id.to_string());
    save_chosen(core);
    refresh(core).await?;
    core.events.emit("playit", ());
    Ok(())
}

/// Deletes a tunnel from the account.
pub async fn delete_tunnel(core: &Arc<Core>, tunnel_id: &str) -> R<()> {
    let key = secret(core).ok_or("Link a playit account first")?;
    plog!("deleting tunnel {tunnel_id}");
    match call::<Value>(
        core,
        "/tunnels/delete",
        Some(&key),
        json!({ "tunnel_id": tunnel_id }),
    )
    .await?
    {
        Outcome::Done(_) => {}
        Outcome::Refused(why) => return Err(explain(&why)),
    }
    refresh(core).await?;
    core.events.emit("playit", ());
    Ok(())
}

fn explain(code: &str) -> String {
    match code {
        "RequiresVerifiedAccount" => "Verify your email on playit.gg first, then try again".into(),
        "RequiresPlayitPremium" => "That needs a playit premium plan".into(),
        "InvalidAgentKey" => {
            "playit.gg does not accept this link any more. Unlink and link the account again".into()
        }
        "AgentVersionTooOld" => "The playit agent is too old. Download the latest one".into(),
        other => format!("playit.gg could not create the tunnel ({other})"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn terminal_codes_are_taken_out_of_playit_output() {
        assert_eq!(
            super::plain_line("\u{1b}[32mtunnel running\u{1b}[0m\r\u{7}"),
            "tunnel running"
        );
    }

    use super::*;

    #[test]
    fn claim_codes_are_ten_hex_characters() {
        let code = claim_code();
        assert_eq!(code.len(), 10);
        assert!(code.bytes().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn replies_are_told_apart() {
        let done: Outcome<String> =
            parse_reply(r#"{"status":"success","data":"UserAccepted"}"#).unwrap();
        assert!(matches!(done, Outcome::Done(s) if s == "UserAccepted"));
        let refused: Outcome<String> =
            parse_reply(r#"{"status":"fail","data":"NotAccepted"}"#).unwrap();
        assert!(matches!(refused, Outcome::Refused(s) if s == "NotAccepted"));
        assert!(parse_reply::<String>(r#"{"status":"error","data":{"type":"x"}}"#).is_err());
        assert!(parse_reply::<String>("<html>").is_err());
    }

    #[test]
    fn run_data_is_read_even_with_extra_fields() {
        let json = r#"{"status":"success","data":{"agent_id":"a1","agent_type":"self-managed","account_status":"ready",
          "tunnels":[{"id":"t1","internal_id":1,"name":"adit-survival","ip_num":5,"region_num":1,"port":{"from":12345,"to":12346},
          "proto":"tcp","local_ip":"127.0.0.1","local_port":25565,"tunnel_type":"minecraft-java",
          "assigned_domain":"quick-fox.joinmc.link","custom_domain":null,"disabled":null,"proxy_protocol":null,"agent_config":{}}],
          "pending":[],"account_features":{"regional_tunnels":false}}}"#;
        let Outcome::Done(data): Outcome<RunData> = parse_reply(json).unwrap() else {
            panic!("expected data")
        };
        assert_eq!(data.account_status, "ready");
        assert_eq!(data.tunnels[0].port.from, 12345);
        assert_eq!(data.tunnels[0].assigned_domain, "quick-fox.joinmc.link");
    }

    #[test]
    fn the_account_list_gives_the_address_even_when_the_agent_reports_none() {
        let data = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::new(
            data.path().to_path_buf(),
            crate::config::Store::default(),
        ));
        let body: Value = serde_json::from_str(
            r#"{"tunnels":[
              {"id":"t1","name":"adit-a","port_type":"tcp","active":true,"alloc":{"status":"allocated","data":{"assigned_domain":"quick-fox.joinmc.link","port_start":12345,"port_end":12345}},
               "origin":{"type":"agent","data":{"agent_id":"a1","local_ip":"127.0.0.1","local_port":25565}}},
              {"id":"t2","name":"adit-b","port_type":"tcp","active":false,"alloc":{"status":"pending"},
               "origin":{"type":"agent","data":{"agent_id":"a1","local_ip":"127.0.0.1","local_port":25566}}}]}"#,
        )
        .unwrap();
        let listed = parse_listed(&core, &body);
        assert_eq!(listed.len(), 2);
        let shown = tunnels_of(&core, None, &listed, &HashMap::new());
        assert_eq!(shown.len(), 1);
        assert_eq!(
            (shown[0].host.as_str(), shown[0].port),
            ("quick-fox.joinmc.link", 12345)
        );
        assert!(listed[1].waiting);
    }

    #[tokio::test]
    async fn several_tunnels_for_one_server_give_one_steady_choice() {
        let data = tempfile::tempdir().unwrap();
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("paper-1.21.4-1.jar"), "x").unwrap();
        std::fs::write(
            src.path().join("server.properties"),
            "server-port=25570
",
        )
        .unwrap();
        let core = Arc::new(Core::new(
            data.path().to_path_buf(),
            crate::config::Store::default(),
        ));
        let id = crate::api::call(
            &core,
            "import_server",
            json!({ "request": { "path": src.path(), "name": "Mine", "jar": "paper-1.21.4-1.jar", "kind": "paper",
                "mcVersion": "", "memoryMb": 2048, "icon": "grass", "acceptEula": true, "sync": {} } }),
        )
        .await
        .unwrap();
        let id = id.as_str().unwrap().to_string();
        for _ in 0..100 {
            if core.server(&id).unwrap().installed {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let one = |tid: &str, created: &str, host: &str| {
            json!({"id": tid, "name": "adit-mine", "port_type": "tcp", "active": true, "created_at": created,
              "alloc": {"status": "allocated", "data": {"assigned_domain": host, "port_start": 1000}},
              "origin": {"type": "agent", "data": {"agent_id": "a1", "local_ip": "127.0.0.1", "local_port": 25570}}})
        };
        let body = json!({ "tunnels": [one("t3", "2026-03-01", "c.example"), one("t1", "2026-01-01", "a.example"), one("t2", "2026-02-01", "b.example")] });
        let listed = parse_listed(&core, &body);
        let shown = tunnels_of(&core, None, &listed, &HashMap::new());
        let chosen: Vec<_> = shown.iter().filter(|t| !t.chosen_for.is_empty()).collect();
        assert_eq!(chosen.len(), 1);
        assert_eq!(chosen[0].host, "a.example", "the oldest tunnel wins");
        // whatever order playit sends them in, the same one is picked
        let mut reversed = listed.clone();
        reversed.reverse();
        let again = tunnels_of(&core, None, &reversed, &HashMap::new());
        assert_eq!(
            again
                .iter()
                .find(|t| !t.chosen_for.is_empty())
                .unwrap()
                .host,
            "a.example"
        );
        // and a tunnel that was already in use stays in use
        let sticky = HashMap::from([(id.clone(), "t2".to_string())]);
        let kept = tunnels_of(&core, None, &listed, &sticky);
        assert_eq!(
            kept.iter().find(|t| !t.chosen_for.is_empty()).unwrap().host,
            "b.example"
        );

        // the agent reports t1 in a form that would not match the server on its own (an odd protocol
        // name and a disabled flag), yet the account list says it serves the server, and that wins
        let report = r#"{"agent_id":"a1","agent_type":"self-managed","account_status":"ready","pending":[],
          "tunnels":[{"id":"t1","name":"n","port":{"from":1000,"to":1000},"proto":"other","local_ip":"10.0.0.9",
          "local_port":25570,"assigned_domain":"a.example","custom_domain":null,"disabled":"ByUser"}]}"#;
        let Outcome::Done(data): Outcome<RunData> =
            parse_reply(&format!(r#"{{"status":"success","data":{report}}}"#)).unwrap()
        else {
            panic!("expected data")
        };
        let merged = tunnels_of(&core, Some(&data), &listed, &HashMap::new());
        let t1 = merged.iter().find(|t| t.id == "t1").unwrap();
        assert_eq!(t1.servers, vec![id.clone()]);
        assert!(!t1.disabled);
        assert_eq!(t1.chosen_for, vec![id.clone()]);

        // a second server on the same port is served by the same tunnel, and finds it too
        let other_src = tempfile::tempdir().unwrap();
        std::fs::write(other_src.path().join("paper-1.21.4-1.jar"), "x").unwrap();
        std::fs::write(
            other_src.path().join("server.properties"),
            "server-port=25570\n",
        )
        .unwrap();
        let other = crate::api::call(
            &core,
            "import_server",
            json!({ "request": { "path": other_src.path(), "name": "Twin", "jar": "paper-1.21.4-1.jar", "kind": "paper",
                "mcVersion": "", "memoryMb": 2048, "icon": "grass", "acceptEula": true, "sync": {} } }),
        )
        .await
        .unwrap();
        let other = other.as_str().unwrap().to_string();
        for _ in 0..100 {
            if core.server(&other).unwrap().installed {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let both = tunnels_of(&core, None, &parse_listed(&core, &body), &HashMap::new());
        for server in [&id, &other] {
            let mine: Vec<_> = both
                .iter()
                .filter(|t| t.chosen_for.contains(server))
                .collect();
            assert_eq!(mine.len(), 1, "every server on the port has a tunnel");
            assert_eq!(mine[0].host, "a.example");
        }
    }

    #[tokio::test]
    async fn unlinking_forgets_records_and_addresses_that_lead_to_playit_only() {
        let data = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::new(
            data.path().to_path_buf(),
            crate::config::Store::default(),
        ));
        let mut ids = Vec::new();
        for name in ["Tunnelled", "Routed"] {
            let src = tempfile::tempdir().unwrap();
            std::fs::write(src.path().join("paper-1.21.4-1.jar"), "x").unwrap();
            std::fs::write(
                src.path().join("server.properties"),
                "server-port=25575
",
            )
            .unwrap();
            let id = crate::api::call(
                &core,
                "import_server",
                json!({ "request": { "path": src.path(), "name": name, "jar": "paper-1.21.4-1.jar", "kind": "paper",
                    "mcVersion": "", "memoryMb": 2048, "icon": "grass", "acceptEula": true, "sync": {} } }),
            )
            .await
            .unwrap();
            ids.push(id.as_str().unwrap().to_string());
        }
        let plan = |host: &str| crate::config::PublicPlan {
            domain: "mc.example.com".into(),
            target_host: host.into(),
            target_port: 1000,
            stale: true,
            detected: false,
        };
        core.edit_server(&ids[0], |s| {
            s.public = plan("quick-fox.joinmc.link");
            s.public_address = "quick-fox.joinmc.link:1000".into();
        })
        .unwrap();
        core.edit_server(&ids[1], |s| {
            s.public = plan("router.example.net");
            s.public_address = "router.example.net".into();
            s.public_custom = true;
        })
        .unwrap();
        forget_tunnels(&core);
        let gone = core.server(&ids[0]).unwrap();
        assert_eq!(gone.public, crate::config::PublicPlan::default());
        assert!(gone.public_address.is_empty());
        let kept = core.server(&ids[1]).unwrap();
        assert_eq!(kept.public.target_host, "router.example.net");
        assert_eq!(kept.public_address, "router.example.net");
        assert!(kept.public_custom);
    }

    #[test]
    fn a_moved_address_is_noticed_but_dns_style_differences_are_not() {
        assert!(!moved(("a.playit.gg.", 1), ("A.playit.gg", 1)));
        assert!(moved(("a.playit.gg", 1), ("b.playit.gg", 1)));
        assert!(moved(("a.playit.gg", 1), ("a.playit.gg", 2)));
    }

    #[test]
    fn tunnel_names_are_short_ascii() {
        assert_eq!(
            ascii_name("My Server!", "k3x9a2f"),
            "adit-k3x9a2f-My-Server"
        );
        assert_eq!(ascii_name("日本", "k3x9a2f"), "adit-k3x9a2f-server");
        assert!(ascii_name(&"x".repeat(80), "k3x9a2f").len() <= 32);
        let t = tag();
        assert!(
            t.len() == 7
                && t.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        );
    }

    #[test]
    fn only_an_agent_with_a_published_checksum_is_accepted() {
        let release = |digest: Option<&str>| Release {
            tag_name: "v1".into(),
            assets: vec![ReleaseAsset {
                name: ASSET.into(),
                digest: digest.map(str::to_string),
                browser_download_url:
                    "https://github.com/playit-cloud/playit-agent/releases/download/v1/x".into(),
            }],
        };
        assert!(pick_asset(&release(None)).is_err());
        assert!(pick_asset(&release(Some("sha256:abc"))).is_err());
        let good = format!("sha256:{}", "A".repeat(64));
        assert_eq!(pick_asset(&release(Some(&good))).unwrap().1, "a".repeat(64));
    }
}
