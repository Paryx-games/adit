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
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::oneshot;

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
    data: Option<RunData>,
    /// The account's own tunnel list, which is where the address is first published.
    listed: Vec<Listed>,
    watcher: bool,
    eager_until: Option<Instant>,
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
    let res = req.send().await.ctx("Could not reach playit.gg")?;
    if res.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("playit.gg asked us to slow down. Try again in a minute".into());
    }
    let text = res.text().await.ctx("Could not read playit.gg's answer")?;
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
    /// The Adit server this tunnel leads to, when its port matches one.
    pub server_id: Option<String>,
}

/// A tunnel as the account lists it. Its address may not be known yet.
#[derive(Clone, Debug)]
struct Listed {
    tunnel: Tunnel,
    /// Playit has not allocated an address yet.
    waiting: bool,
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
            let server_id = servers
                .iter()
                .find(|s| {
                    local && tcp && local_port != 0 && crate::props::port(&s.dir) == local_port
                })
                .map(|s| s.id.clone());
            Listed {
                waiting: host.is_empty() && t["alloc"]["status"] != "disabled",
                tunnel: Tunnel {
                    id: text(&t["id"]),
                    name: text(&t["name"]),
                    host,
                    port: allocated["port_start"].as_u64().unwrap_or(0) as u16,
                    local_port,
                    disabled: t["alloc"]["status"] == "disabled"
                        || t["active"] == false && t["alloc"]["status"] != "pending",
                    server_id,
                },
            }
        })
        .collect()
}

/// The tunnels that have an address. The account list comes first, then anything only the agent reports.
fn tunnels_of(core: &Core, data: Option<&RunData>, listed: &[Listed]) -> Vec<Tunnel> {
    let servers = core.servers();
    let mut all: Vec<Tunnel> = listed
        .iter()
        .filter(|l| !l.waiting && !l.tunnel.host.is_empty() && l.tunnel.port != 0)
        .map(|l| l.tunnel.clone())
        .collect();
    let known: Vec<String> = all.iter().map(|t| t.id.to_lowercase()).collect();
    let from_agent = data.into_iter().flat_map(|d| d.tunnels.iter());
    all.extend(
        from_agent
            // a tunnel that has no address yet is still being set up
            .filter(|t| {
                !t.assigned_domain.is_empty()
                    || t.custom_domain.as_ref().is_some_and(|d| !d.is_empty())
            })
            .filter(|t| !known.contains(&t.id.to_lowercase()))
            .map(|t| {
                let local =
                    t.local_ip == "127.0.0.1" || t.local_ip == "::1" || t.local_ip == "0.0.0.0";
                let tcp = t.proto == "tcp" || t.proto == "both";
                let server = servers
                    .iter()
                    .find(|s| local && tcp && crate::props::port(&s.dir) == t.local_port)
                    .map(|s| s.id.clone());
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
                    server_id: server,
                }
            }),
    );
    all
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
}

pub fn status(core: &Core) -> Status {
    let rt = rt();
    let account = rt
        .data
        .as_ref()
        .map(|d| d.account_status.clone())
        .unwrap_or_default();
    let tunnels = tunnels_of(core, rt.data.as_ref(), &rt.listed);
    let from_agent = rt.data.as_ref().map_or(0, |d| {
        d.pending.len()
            + d.tunnels
                .iter()
                .filter(|t| {
                    t.assigned_domain.is_empty()
                        && t.custom_domain.as_ref().is_none_or(|d| d.is_empty())
                })
                .count()
    });
    let pending = from_agent.max(rt.listed.iter().filter(|l| l.waiting).count());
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
    }
}

fn note(line: String) {
    let mut rt = rt();
    if rt.log.back() == Some(&line) {
        return;
    }
    if rt.log.len() >= 30 {
        rt.log.pop_front();
    }
    rt.log.push_back(line);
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
    let task_core = core.clone();
    tokio::spawn(async move {
        let result = download_agent(&task_core).await;
        rt().installing = None;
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
            Outcome::Done(s) if s == "UserAccepted" => break,
            Outcome::Done(s) if s == "UserRejected" => {
                set_claim("rejected");
                return Err("Linking was declined in the browser".into());
            }
            Outcome::Done(s) => {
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
                let line = line.trim().chars().take(300).collect::<String>();
                if line.is_empty() {
                    continue;
                }
                let mut rt = rt();
                if rt.log.len() >= 30 {
                    rt.log.pop_front();
                }
                rt.log.push_back(line);
            }
        });
    }
    let core2 = core.clone();
    tokio::spawn(async move {
        let code = tokio::select! {
            status = child.wait() => status.ok().and_then(|s| s.code()),
            _ = &mut rx => { let _ = child.kill().await; Some(0) }
        };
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
    if let Some(tx) = rt().stop.take() {
        let _ = tx.send(());
    }
    core.events.emit("playit", ());
}

/// Forgets the linked account and stops the agent.
pub fn unlink(core: &Core) -> R<()> {
    stop(core);
    match std::fs::remove_file(secret_file(core)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Could not remove the playit key: {e}")),
    }
    let mut rt = rt();
    rt.data = None;
    rt.claim = None;
    rt.error.clear();
    drop(rt);
    // an address that came from playit means nothing once the account is unlinked
    for server in core.servers() {
        if is_playit_address(&server.public_address) {
            let _ = core.edit_server(&server.id, |s| s.public_address.clear());
        }
    }
    core.events.emit("playit", ());
    Ok(())
}

fn is_playit_address(address: &str) -> bool {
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

/// Called when the service starts and ends.
pub fn start_if_wanted(core: &Arc<Core>) {
    if core.settings().playit_autostart && exe(core).is_file() && secret(core).is_some() {
        let _ = start(core);
    }
}

/* ---------- tunnels ---------- */

async fn refresh(core: &Arc<Core>) -> R<()> {
    let key = secret(core).ok_or("No playit account is linked")?;
    let data: RunData = ok(core, "/agents/rundata", Some(&key), json!({})).await?;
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
        Err(e) => note(format!("Could not read the tunnel list: {e}")),
    }
    Ok(())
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
        tunnels_of(core, rt.data.as_ref(), &rt.listed)
    };
    for server in core.servers() {
        let plan = &server.public;
        if plan.domain.is_empty() || plan.target_host.is_empty() || plan.stale {
            continue;
        }
        let Some(t) = tunnels
            .iter()
            .find(|t| t.server_id.as_deref() == Some(&server.id) && !t.disabled)
        else {
            continue;
        };
        if moved((&plan.target_host, plan.target_port), (&t.host, t.port)) {
            let _ = core.edit_server(&server.id, |s| s.public.stale = true);
            core.log(
                &server.id,
                "warn",
                format!(
                    "The playit address changed to {}:{}. Update the SRV record for {}.",
                    t.host, t.port, plan.domain
                ),
            );
            core.events.emit(
                "public-address",
                json!({ "id": server.id, "name": server.name, "host": t.host, "port": t.port, "domain": plan.domain }),
            );
            core.changed();
        }
    }
}

/// The tunnel for a server, if the agent has one.
pub fn tunnel_for(core: &Core, id: &str) -> Option<Tunnel> {
    let rt = rt();
    tunnels_of(core, rt.data.as_ref(), &rt.listed)
        .into_iter()
        .find(|t| t.server_id.as_deref() == Some(id) && !t.disabled)
}

fn ascii_name(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "server" } else { slug };
    format!("adit-{slug}").chars().take(32).collect()
}

/// Asks playit for a Minecraft Java tunnel to a server's port.
pub async fn create_tunnel(core: &Arc<Core>, id: &str) -> R<()> {
    let server = core.server(id)?;
    let key = secret(core).ok_or("Link a playit account first")?;
    if !rt().running {
        return Err("Start the playit agent first".into());
    }
    refresh(core).await?;
    let agent_id = rt()
        .data
        .as_ref()
        .map(|d| d.agent_id.clone())
        .unwrap_or_default();
    if agent_id.is_empty() {
        return Err("The agent has not registered with playit yet. Try again in a moment".into());
    }
    if tunnel_for(core, id).is_some() {
        return Ok(());
    }
    let port = crate::props::port(&server.dir);
    // one that was created a moment ago and has no address yet must not be created twice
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
    let body = json!({
        "name": ascii_name(&server.name),
        "tunnel_type": "minecraft-java",
        "port_type": "tcp",
        "port_count": 1,
        "origin": { "type": "agent", "data": { "agent_id": agent_id, "local_ip": "127.0.0.1", "local_port": port } },
        "enabled": true,
        "alloc": null,
        "firewall_id": null,
        "proxy_protocol": null,
    });
    if !waiting {
        match call::<Value>(core, "/tunnels/create", Some(&key), body).await? {
            Outcome::Done(made) => note(format!("Asked playit for a tunnel: {made}")),
            Outcome::Refused(why) => return Err(explain(&why)),
        }
    }
    // playit hands the address out a little after the tunnel exists, so look quickly for a while
    // and then leave the watcher to keep looking rather than reporting a failure
    rt().eager_until = Some(Instant::now() + EAGER_FOR);
    for _ in 0..10 {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        if refresh(core).await.is_ok() && tunnel_for(core, id).is_some() {
            break;
        }
    }
    core.events.emit("playit", ());
    Ok(())
}

fn explain(code: &str) -> String {
    match code {
        "RequiresVerifiedAccount" => "Verify your email on playit.gg first, then try again".into(),
        "RequiresPlayitPremium" => "That needs a playit premium plan".into(),
        "AgentVersionTooOld" => "The playit agent is too old. Download the latest one".into(),
        other => format!("playit.gg could not create the tunnel ({other})"),
    }
}

#[cfg(test)]
mod tests {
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
        let shown = tunnels_of(&core, None, &listed);
        assert_eq!(shown.len(), 1);
        assert_eq!(
            (shown[0].host.as_str(), shown[0].port),
            ("quick-fox.joinmc.link", 12345)
        );
        assert!(listed[1].waiting);
    }

    #[test]
    fn a_moved_address_is_noticed_but_dns_style_differences_are_not() {
        assert!(!moved(("a.playit.gg.", 1), ("A.playit.gg", 1)));
        assert!(moved(("a.playit.gg", 1), ("b.playit.gg", 1)));
        assert!(moved(("a.playit.gg", 1), ("a.playit.gg", 2)));
    }

    #[test]
    fn tunnel_names_are_short_ascii() {
        assert_eq!(ascii_name("My Server!"), "adit-My-Server");
        assert_eq!(ascii_name("日本"), "adit-server");
        assert!(ascii_name(&"x".repeat(80)).len() <= 32);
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
