//! Launching, watching and stopping server processes.

use crate::config::{Kind, Server, Trigger};
use crate::core::{Busy, Core, Player, Sample, Status, HISTORY_LIMIT};
use crate::parse::{self, Event};
use crate::rcon::Rcon;
use crate::util::{now_ms, random_secret, Ctx, R};
use crate::{java, logs, net, props, recovery};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, Notify};
use tokio::time::{sleep, timeout, Instant};

const STOP_GRACE: Duration = Duration::from_secs(90);

fn port_free(port: u16) -> bool {
    TcpListener::bind(("0.0.0.0", port)).is_ok()
}

/// Splits extra JVM arguments, honouring double quotes.
pub fn split_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn launch_args(server: &Server) -> Vec<String> {
    let mut args = vec![
        format!("-Xms{}M", server.memory_mb.min(1024)),
        format!("-Xmx{}M", server.memory_mb),
        "-Dfile.encoding=UTF-8".into(),
        "-Dstdout.encoding=UTF-8".into(),
        "-Dstderr.encoding=UTF-8".into(),
    ];
    // Forge and NeoForge read extra flags from this file in their own start scripts
    if server.jar.starts_with('@') && server.dir.join("user_jvm_args.txt").is_file() {
        args.insert(0, "@user_jvm_args.txt".into());
    }
    args.extend(split_args(&server.jvm_args));
    if server.jar.starts_with('@') {
        args.push(server.jar.clone());
    } else {
        args.push("-jar".into());
        args.push(server.jar.clone());
    }
    args.push("nogui".into());
    args
}

pub async fn javas(core: &Arc<Core>, refresh: bool) -> R<Vec<java::Runtime>> {
    if !refresh {
        if let Some(list) = core.javas.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Ok(list);
        }
    }
    let dir = core.java_dir();
    let list = tokio::task::spawn_blocking(move || java::detect(&dir))
        .await
        .ctx("Java detection failed")?;
    *core.javas.lock().unwrap_or_else(|e| e.into_inner()) = Some(list.clone());
    Ok(list)
}

/// Returns a java executable able to run the server, downloading one if needed.
pub async fn resolve_java(core: &Arc<Core>, server: &Server, busy: &mut Busy) -> R<PathBuf> {
    if !server.java_path.is_empty() {
        let path = PathBuf::from(&server.java_path);
        return if path.is_file() {
            Ok(path)
        } else {
            Err("The Java path set in Options does not exist".into())
        };
    }
    let list = javas(core, false).await?;
    if let Some(r) = java::pick(&list, server.java_major) {
        if PathBuf::from(&r.path).is_file() {
            return Ok(r.path.clone().into());
        }
    }
    let label = format!("Downloading Java {}", server.java_major);
    busy.step(&label);
    let path = java::install(&core.http, &core.java_dir(), server.java_major, |d, t| {
        busy.progress(&label, d, t)
    })
    .await?;
    javas(core, true).await?;
    Ok(path)
}

/// Runs a loader's installer in the server folder, showing its output in the console.
pub async fn run_installer(
    core: &Arc<Core>,
    server: &Server,
    java: &std::path::Path,
    jar: &str,
    args: &[String],
) -> R<()> {
    let mut cmd = tokio::process::Command::new(java);
    cmd.arg("-jar")
        .arg(jar)
        .args(args)
        .current_dir(&server.dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = cmd.spawn().ctx("Could not start Java")?;
    core.job.adopt(&child);
    let run = core.live(&server.id, |l| l.run);
    let out = child.stdout.take().ok_or("No output pipe")?;
    let err = child.stderr.take().ok_or("No error pipe")?;
    let readers = [
        tokio::spawn(read_output(
            core.clone(),
            server.id.clone(),
            run,
            out,
            false,
        )),
        tokio::spawn(read_output(core.clone(), server.id.clone(), run, err, true)),
    ];
    let status = timeout(Duration::from_secs(1200), child.wait())
        .await
        .ctx("The installer took longer than 20 minutes")?
        .ctx("The installer could not be watched")?;
    for r in readers {
        let _ = timeout(Duration::from_secs(3), r).await;
    }
    if !status.success() {
        return Err("The installer failed. Check the console.".into());
    }
    Ok(())
}

/// Turns on a password protected RCON listener on a port no other server uses.
fn prepare_rcon(core: &Core, server: &Server) -> R<()> {
    let current = props::read(&server.dir);
    let taken: HashSet<u16> = core
        .servers()
        .iter()
        .filter(|s| s.id != server.id)
        .flat_map(|s| {
            let p = props::read(&s.dir);
            [
                p.get("rcon.port").and_then(|v| v.parse().ok()),
                Some(props::port(&s.dir)),
            ]
        })
        .flatten()
        .collect();
    let game = props::port(&server.dir);
    let usable = |p: u16| p != game && !taken.contains(&p) && port_free(p);
    let port = current
        .get("rcon.port")
        .and_then(|v| v.parse().ok())
        .filter(|p| usable(*p))
        .or_else(|| (25575..26575).find(|p| usable(*p)))
        .ok_or("No free port for RCON")?;
    let password = current
        .get("rcon.password")
        .filter(|p| !p.is_empty())
        .cloned()
        .unwrap_or_else(|| random_secret(32));
    let changes: BTreeMap<String, String> = [
        ("enable-rcon", "true".to_string()),
        ("rcon.port", port.to_string()),
        ("rcon.password", password),
        ("broadcast-rcon-to-ops", "false".to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    props::update(&server.dir, &changes)
}

/// Starts a server because someone asked to, which also forgives earlier crashes.
pub async fn start_user(core: &Arc<Core>, id: &str) -> R<()> {
    core.live(id, |l| l.crashes.clear());
    start(core, id).await
}

pub async fn start(core: &Arc<Core>, id: &str) -> R<()> {
    let server = core.server(id)?;
    // a sleeping server's stand-in holds the port
    crate::sleep::end(core, id).await;
    if !server.installed {
        return Err("This server has not finished installing".into());
    }
    let mut busy = Busy::begin(core, id, "Preparing to start")?;
    // checked before the pull below, which would otherwise copy files over a running server
    if core.live(id, |l| l.status != Status::Stopped) {
        return Err("The server is already running".into());
    }
    let fault = core.fault.lock().unwrap_or_else(|e| e.into_inner()).take();
    // a start that cannot proceed is still a fine moment to pick up edits made in the original folder
    if fault.is_none() {
        crate::sync::pull_before_start(core, id, &mut busy).await;
    }
    // reserve the slot before the first await so a double click cannot launch twice
    let run = core.live(id, |l| {
        if l.status != Status::Stopped {
            return Err("The server is already running".to_string());
        }
        l.status = Status::Starting;
        l.run += 1;
        l.run_seq = l.seq;
        l.faked = fault.is_some();
        l.stop_requested = false;
        l.to_sleep = false;
        l.empty_since = None;
        l.pause_after = None;
        l.paused = false;
        l.players.clear();
        l.uuids.clear();
        l.history.clear();
        l.tps = None;
        l.mspt = None;
        l.no_tick_query = false;
        l.started_at = None;
        Ok(l.run)
    })?;
    core.changed();
    let result = match fault {
        Some(fault) => pretend(core, &server, run, &mut busy, fault).await,
        None => launch(core, &server, run, &mut busy).await,
    };
    if let Err(e) = &result {
        core.live(id, |l| {
            l.status = Status::Stopped;
            l.error = Some(e.clone());
        });
        core.log(id, "err", e.clone());
        diagnosed(core, id, false);
    }
    drop(busy);
    result
}

/// Plays out a developer test in place of a launch. No process is started.
async fn pretend(
    core: &Arc<Core>,
    server: &Server,
    run: u64,
    busy: &mut Busy,
    fault: &'static str,
) -> R<()> {
    let id = server.id.clone();
    core.log(&id, "warn", "Developer test: this start is faked");
    if fault == "java_download" {
        for done in 1..=6u64 {
            busy.progress("Downloading Java", done, Some(10));
            sleep(Duration::from_millis(250)).await;
        }
    }
    if let Some(why) = crate::faults::refusal(fault, props::port(&server.game_dir())) {
        return Err(why);
    }
    let lines = crate::faults::output(fault, server.java_major);
    let print = |core: &Core, id: &str| {
        for line in &lines {
            core.log(id, parse::level(line, true), line.clone());
        }
    };
    let online = |core: &Core, id: &str| {
        core.live(id, |l| {
            l.status = Status::Running;
            l.started_at = Some(now_ms());
        });
        core.changed();
    };
    match fault {
        "stop_timeout" => {
            let (tx, mut rx) = mpsc::unbounded_channel::<String>();
            let kill = Arc::new(Notify::new());
            core.live(&id, |l| {
                l.stdin = Some(tx);
                l.kill = Some(kill.clone());
            });
            online(core, &id);
            let core = core.clone();
            tokio::spawn(async move {
                tokio::select! {
                    _ = kill.notified() => {}
                    _ = rx.recv() => {
                        sleep(Duration::from_secs(4)).await;
                        core.log(&id, "err", "The server did not stop in time and was killed");
                    }
                }
                core.live(&id, |l| l.stop_requested = true);
                exited(&core, &id, run, Some(1));
            });
        }
        "missing_plugin" => {
            online(core, &id);
            print(core, &id);
            diagnosed(core, &id, true);
            core.live(&id, |l| l.stop_requested = true);
            exited(core, &id, run, Some(0));
        }
        "crash" | "gave_up" => {
            core.want_running(&id, true);
            online(core, &id);
            let core = core.clone();
            tokio::spawn(async move {
                sleep(Duration::from_secs(2)).await;
                for line in &lines {
                    core.log(&id, "err", line.clone());
                }
                exited(&core, &id, run, Some(1));
                if fault == "gave_up" {
                    let why =
                        "Not restarting again: 3 restarts in the last 10 minutes did not help.";
                    core.log(&id, "err", why);
                    core.alert(&id, "crashed", why);
                }
            });
        }
        _ => {
            print(core, &id);
            core.want_running(&id, true);
            exited(core, &id, run, Some(1));
        }
    }
    Ok(())
}

/// Posts a crash to Discord, with what Adit recognised and what happens next.
fn crashed(core: &Core, id: &str, faked: bool, reason: &str, next: &str) {
    if faked {
        return;
    }
    let mut lines = Vec::new();
    let reason = reason.trim().trim_end_matches('.');
    if !reason.is_empty() {
        lines.push(format!(
            "**What happened:** {}",
            crate::discord::safe_text(reason, 200)
        ));
    }
    lines.push(next.to_string());
    crate::discord::notify(core, id, crate::discord::Event::Crashed, "crashed", lines);
}

/// Records why a run went wrong, if its output says.
fn diagnosed(core: &Core, id: &str, running: bool) -> Option<crate::diagnose::Problem> {
    let found = crate::diagnose::check(core, id, running)?;
    core.live(id, |l| l.problem = Some(found.clone()));
    core.changed();
    Some(found)
}

/// A start nobody is watching, so a failure has to find them.
async fn start_unattended(core: &Arc<Core>, id: &str) {
    if let Err(e) = start(core, id).await {
        let line = format!("**Why:** {}", crate::discord::safe_text(&e, 200));
        crate::discord::notify(
            core,
            id,
            crate::discord::Event::Crashed,
            "did not start",
            vec![line],
        );
        core.alert(id, "did not start", e);
    }
}

async fn launch(core: &Arc<Core>, server: &Server, run: u64, busy: &mut Busy) -> R<()> {
    let id = server.id.as_str();
    if !server.dir.is_dir() {
        return Err(format!(
            "The server folder is missing: {}",
            server.dir.display()
        ));
    }
    if server.external() {
        core.log(id, "you", format!("Running {}", server.command));
        let cmd = shell_command(&server.command, &server.dir);
        supervise(core, id, run, cmd, "Could not run the command")?;
        // there is no known line that says it is ready, so a started process counts as running
        core.live(id, |l| {
            if l.run == run && l.status == Status::Starting {
                l.status = Status::Running;
                l.started_at = Some(now_ms());
            }
        });
        core.changed();
        start_playit(core, server);
        crate::scripts::fire(core, id, Trigger::Start, Vec::new());
        return Ok(());
    }
    if !server.jar.starts_with('@') && !server.dir.join(&server.jar).is_file() {
        return Err(format!("{} is missing from the server folder", server.jar));
    }
    if !props::eula_accepted(&server.dir) {
        return Err("The Minecraft EULA has not been accepted for this server".into());
    }
    let managed = !server.unmanaged();
    if managed {
        crate::motd::apply(core, &server.id);
    }
    let port = props::port(&server.dir);
    if !port_free(port) {
        return Err(format!(
            "Port {port} is already in use. Stop whatever is using it or change the port in Options."
        ));
    }
    let cap = u64::from(core.settings().server_log_mb) << 20;
    if managed {
        logs::prune_server_logs(&server.dir, cap);
    }
    let java = resolve_java(core, server, busy).await?;
    if managed && server.monitoring {
        prepare_rcon(core, server)?;
    }

    start_playit(core, server);
    let args = launch_args(server);
    core.log(
        id,
        "you",
        format!("Starting {} {}", server.kind.label(), server.mc_version),
    );
    dev!(
        "server",
        "{id}: launching {} in {} on port {port}: {} {}",
        java.display(),
        server.dir.display(),
        args.len(),
        crate::devlog::shorten(&args.join(" "), 300)
    );
    let mut cmd = tokio::process::Command::new(&java);
    cmd.args(&args)
        .envs(crate::bedrock::env(server))
        .current_dir(&server.dir);
    supervise(core, id, run, cmd, "Could not start Java")?;
    crate::scripts::fire(core, id, Trigger::Start, Vec::new());
    Ok(())
}

/// Their own playit replaces Adit's, as two of them would knock each other off.
fn start_playit(core: &Arc<Core>, server: &Server) {
    if server.unmanaged() && server.run_playit {
        start_own_playit(core, server);
    } else {
        crate::playit::start_for_server(core);
    }
}

/// Runs the playit chosen for a custom server and keeps what it prints. It ends with the server, and
/// one already running from the same file is left alone.
fn start_own_playit(core: &Arc<Core>, server: &Server) {
    let id = server.id.clone();
    let Some(exe) = server.playit_exe() else {
        return core.log(&id, "warn", "No playit program was found with this server");
    };
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::Always),
    );
    if sys.processes().values().any(|p| p.exe() == Some(&exe)) {
        return core.log(&id, "you", "Playit is already running");
    }
    let window = server.playit_window;
    let mut child = match spawn_playit(core, &exe, true, window) {
        Ok(c) => c,
        Err(e) => return core.log(&id, "warn", format!("Could not start playit: {e}")),
    };
    let (tx, mut rx) = tokio::sync::oneshot::channel::<()>();
    core.live(&id, |l| {
        l.companion = Some(tx);
        l.companion_log.clear();
        if window {
            l.companion_log.push_back(IN_WINDOW.into());
        }
    });
    core.log(&id, "you", "Started playit");
    let core = core.clone();
    tokio::spawn(async move {
        let mut plain = true;
        loop {
            let readers = read_playit(&core, &id, &mut child);
            let status = tokio::select! {
                status = child.wait() => status.ok(),
                _ = &mut rx => {
                    if let Some(pid) = child.id() {
                        kill_tree(pid);
                    }
                    let _ = child.kill().await;
                    return;
                }
            };
            for r in readers {
                let _ = timeout(Duration::from_secs(1), r).await;
            }
            // an older playit does not know the flag, so it is run once more without it
            let refused = core.live(&id, |l| {
                l.companion_log
                    .iter()
                    .any(|l| l.contains("--stdout") && l.starts_with("error:"))
            });
            if plain && refused {
                plain = false;
                core.live(&id, |l| l.companion_log.clear());
                if let Ok(next) = spawn_playit(&core, &exe, false, false) {
                    child = next;
                    continue;
                }
            }
            if !status.is_some_and(|s| s.success()) {
                core.log(&id, "warn", "Playit stopped on its own");
            }
            return;
        }
    });
}

fn spawn_playit(
    core: &Core,
    exe: &std::path::Path,
    stdout_flag: bool,
    window: bool,
) -> std::io::Result<tokio::process::Child> {
    let mut cmd = if window {
        let mut cmd = in_window(&exe.display().to_string(), "");
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
        cmd
    } else {
        let mut cmd = tokio::process::Command::new(exe);
        if stdout_flag {
            // plain lines instead of its full screen view
            cmd.arg("--stdout");
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd
    };
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let child = cmd.spawn()?;
    core.job.adopt(&child);
    Ok(child)
}

fn read_playit(
    core: &Arc<Core>,
    id: &str,
    child: &mut tokio::process::Child,
) -> Vec<tokio::task::JoinHandle<()>> {
    let mut pipes: Vec<Box<dyn tokio::io::AsyncRead + Unpin + Send>> = Vec::new();
    if let Some(out) = child.stdout.take() {
        pipes.push(Box::new(out));
    }
    if let Some(err) = child.stderr.take() {
        pipes.push(Box::new(err));
    }
    pipes
        .into_iter()
        .map(|pipe| {
            let (core, id) = (core.clone(), id.to_string());
            tokio::spawn(async move {
                let mut lines = BufReader::new(pipe).split(b'\n');
                while let Ok(Some(bytes)) = lines.next_segment().await {
                    let line = crate::playit::plain_line(&String::from_utf8_lossy(&bytes));
                    if line.is_empty() {
                        continue;
                    }
                    core.live(&id, |l| {
                        crate::playit::keep_line(&mut l.companion_log, line);
                    });
                }
            })
        })
        .collect()
}

/// The process for a command server: a `.ps1` or `.sh` file goes to its shell, anything else is
/// run as a command line.
pub(crate) fn shell_command(command: &str, dir: &std::path::Path) -> tokio::process::Command {
    let bare = command.trim_matches('"');
    let script = dir.join(bare);
    let ends = |ext: &str| bare.to_ascii_lowercase().ends_with(ext) && script.is_file();
    let mut cmd = if ends(".ps1") {
        let mut c = tokio::process::Command::new("powershell");
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script);
        c
    } else if ends(".sh") {
        let mut c = tokio::process::Command::new("bash");
        c.arg(&script);
        c
    } else {
        line_command(&located(command, dir))
    };
    cmd.current_dir(dir);
    cmd
}

/// What is listed for a program whose output is in a window rather than in Adit.
pub(crate) const IN_WINDOW: &str = "Running in its own window";

/// Opens `program` in a terminal window of its own, which is Windows Terminal where that is the
/// default. A hidden PowerShell opens it and waits, so it can still be stopped and its exit code read:
/// opening it directly would hand the new window the service's own empty input and output.
fn in_window(program: &str, args: &str) -> tokio::process::Command {
    const OPEN: &str = "$ErrorActionPreference = 'Stop'; \
        $run = @{ FilePath = $env:ADIT_PROGRAM; PassThru = $true; Wait = $true }; \
        if ($env:ADIT_ARGS) { $run.ArgumentList = $env:ADIT_ARGS }; \
        exit (Start-Process @run).ExitCode";
    let mut c = tokio::process::Command::new("powershell");
    // passed through the environment, so nothing in a path or command is read as PowerShell
    c.args(["-NoProfile", "-NonInteractive", "-Command", OPEN])
        .env("ADIT_PROGRAM", program)
        .env("ADIT_ARGS", args);
    c
}

/// `shell_command`, but in a window the person can see and type into.
pub(crate) fn window_command(command: &str, dir: &std::path::Path) -> tokio::process::Command {
    let bare = command.trim_matches('"');
    let script = dir.join(bare);
    let ends = |ext: &str| bare.to_ascii_lowercase().ends_with(ext) && script.is_file();
    let mut cmd = if ends(".ps1") {
        in_window(
            "powershell",
            &format!(
                "-NoProfile -ExecutionPolicy Bypass -File \"{}\"",
                script.display()
            ),
        )
    } else if ends(".sh") {
        in_window("bash", &format!("\"{}\"", script.display()))
    } else {
        in_window(
            "cmd.exe",
            &format!("/d /s /c \"{}\"", located(command, dir)),
        )
    };
    cmd.current_dir(dir);
    cmd
}

/// Says where a script in the run folder is, as `cmd` does not always look in the current folder.
fn located(command: &str, dir: &std::path::Path) -> String {
    if !cfg!(windows) {
        return command.to_string();
    }
    let whole = dir.join(command.trim_matches('"'));
    if whole.is_file() {
        return format!("\"{}\"", whole.display());
    }
    match command.split_whitespace().next() {
        Some(first) if dir.join(first).is_file() => format!(".\\{command}"),
        _ => command.to_string(),
    }
}

#[cfg(windows)]
fn line_command(command: &str) -> tokio::process::Command {
    let mut c = tokio::process::Command::new("cmd");
    // passed raw so the quotes the person typed reach the shell unchanged
    c.raw_arg(format!("/d /s /c \"{command}\""));
    c
}

#[cfg(not(windows))]
fn line_command(command: &str) -> tokio::process::Command {
    let mut c = tokio::process::Command::new("sh");
    c.args(["-c", command]);
    c
}

/// Ends a process and everything it started, which a script's server is part of.
pub(crate) fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(0x0800_0000)
            .output();
    }
    #[cfg(not(windows))]
    let _ = std::process::Command::new("pkill")
        .args(["-KILL", "-P", &pid.to_string()])
        .output();
}

/// Runs a server process and wires its console, kill switch and exit into the live state.
fn supervise(
    core: &Arc<Core>,
    id: &str,
    run: u64,
    mut cmd: tokio::process::Command,
    failure: &str,
) -> R<()> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = cmd.spawn().ctx(failure)?;
    dev!("server", "{id}: process started, pid {:?}", child.id());
    core.job.adopt(&child);

    let mut stdin = child.stdin.take().ok_or("No input pipe")?;
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        while let Some(line) = rx.recv().await {
            if stdin
                .write_all(format!("{line}\n").as_bytes())
                .await
                .is_err()
                || stdin.flush().await.is_err()
            {
                break;
            }
        }
    });

    let out = child.stdout.take().ok_or("No output pipe")?;
    let err = child.stderr.take().ok_or("No error pipe")?;
    let readers = [
        tokio::spawn(read_output(core.clone(), id.to_string(), run, out, false)),
        tokio::spawn(read_output(core.clone(), id.to_string(), run, err, true)),
    ];

    let kill = Arc::new(Notify::new());
    core.want_running(id, true);
    core.live(id, |l| {
        l.pid = child.id();
        l.stdin = Some(tx);
        l.kill = Some(kill.clone());
    });

    let (core, id) = (core.clone(), id.to_string());
    let tree = core.server(&id).is_ok_and(|s| s.external());
    tokio::spawn(async move {
        let status = loop {
            tokio::select! {
                s = child.wait() => break s,
                _ = kill.notified() => {
                    if let Some(pid) = child.id().filter(|_| tree) {
                        kill_tree(pid);
                    }
                    let _ = child.start_kill();
                }
            }
        };
        for r in readers {
            let _ = timeout(Duration::from_secs(3), r).await;
        }
        exited(&core, &id, run, status.ok().and_then(|s| s.code()));
    });
    Ok(())
}

fn exited(core: &Arc<Core>, id: &str, run: u64, code: Option<i32>) {
    let plan = core.server(id).map(|s| s.recovery).unwrap_or_default();
    let outcome = core.live(id, |l| {
        if l.run != run {
            return None;
        }
        let during_startup = l.status == Status::Starting;
        let asked = l.stop_requested;
        let failed = !asked && (during_startup || code != Some(0));
        let sleepy = std::mem::take(&mut l.to_sleep) && asked && !failed;
        l.empty_since = None;
        l.paused = false;
        l.status = Status::Stopped;
        l.pid = None;
        l.stdin = None;
        l.kill = None;
        l.companion = None;
        l.started_at = None;
        l.players.clear();
        l.history.clear();
        // a crash while starting is retried too, but a clean exit only when the plan says so
        let wanted = failed || (!asked && plan.on_clean_exit);
        let mut next = None;
        let mut gave_up = false;
        if failed {
            let code = code.map_or("unknown".into(), |c| c.to_string());
            l.error = Some(if during_startup {
                format!("The server exited while starting (exit code {code}). Check the console.")
            } else {
                format!("The server stopped unexpectedly (exit code {code}). Check the console.")
            });
        }
        if wanted && plan.enabled {
            next = recovery::next_attempt(&plan, &mut l.crashes, now_ms());
            gave_up = next.is_none();
        }
        Some((failed, next, gave_up, l.error.clone(), sleepy))
    });
    let Some((failed, next, gave_up, error, sleepy)) = outcome else {
        return;
    };
    match (failed, error) {
        (true, Some(e)) => core.log(id, "err", e),
        _ => core.log(id, "you", "Server stopped"),
    }
    let reason = failed
        .then(|| diagnosed(core, id, false))
        .flatten()
        .map(|p| format!("{}. ", p.title))
        .unwrap_or_default();
    let faked = core.live(id, |l| l.faked);
    if !faked {
        crate::scripts::server_stopped(core, id);
        crate::scripts::fire(core, id, Trigger::Stop, Vec::new());
        if failed {
            crate::scripts::fire(core, id, Trigger::Crash, Vec::new());
        }
    }
    if !failed && !faked {
        let what = if sleepy {
            "is asleep until someone joins"
        } else {
            "stopped"
        };
        crate::discord::notify(core, id, crate::discord::Event::Stopped, what, vec![]);
        crate::sync::push_after_stop(core, id);
        crate::backups::after_stop(core, id);
    }
    core.players_changed(id);
    core.changed();
    if !faked {
        logs_after_stop(core, id);
    }
    if sleepy {
        // the port stays open to the internet, so friends can wake it
        crate::sleep::begin(core, id);
    } else {
        let (core, id) = (core.clone(), id.to_string());
        tokio::spawn(async move { net::close_for(&core, &id).await });
    }
    match next {
        Some(delay) => {
            let attempt = core.live(id, |l| l.crashes.len());
            // one alert for the first crash, and another only if restarting does not help
            if failed && attempt == 1 {
                core.alert(id, "crashed", format!("{reason}Adit is starting it again."));
                crashed(core, id, faked, &reason, "Adit is starting it again.");
            }
            core.log(
                id,
                "warn",
                format!(
                    "Restarting in {} (attempt {attempt} of {})",
                    wait_text(delay),
                    plan.max_restarts
                ),
            );
            let (core, id) = (core.clone(), id.to_string());
            tokio::spawn(async move {
                sleep(delay).await;
                let still_down = core.live(&id, |l| l.run == run && l.status == Status::Stopped);
                if still_down && core.is_wanted(&id) {
                    start_unattended(&core, &id).await;
                }
            });
        }
        None => {
            if gave_up {
                core.alert(
                    id,
                    "is stopped",
                    format!("{reason}Adit gave up restarting it."),
                );
                crashed(core, id, faked, &reason, "Adit gave up restarting it.");
            } else if failed {
                core.alert(id, "crashed", format!("{reason}It is not running."));
                crashed(core, id, faked, &reason, "It is not running.");
            }
            if gave_up {
                core.log(
                    id,
                    "err",
                    format!(
                        "Not restarting again: {} restarts in the last {} minutes did not help.",
                        plan.max_restarts, plan.window_mins
                    ),
                );
            }
            // a server that stopped and will not be restarted is no longer wanted
            core.want_running(id, false);
        }
    }
}

fn wait_text(delay: Duration) -> String {
    let s = delay.as_secs();
    match s {
        0..=89 => format!("{s} seconds"),
        _ => format!("{} minutes", s.div_ceil(60)),
    }
}

/// Keeps a server's own log folder inside the size cap once it has let go of its files.
fn logs_after_stop(core: &Arc<Core>, id: &str) {
    if let Some(server) = core.server(id).ok().filter(|s| !s.external()) {
        let cap = u64::from(core.settings().server_log_mb) << 20;
        let (removed, _) = logs::prune_server_logs(&server.dir, cap);
        if removed > 0 {
            core.log(
                id,
                "you",
                format!("Deleted {removed} old log file(s) to stay under the size limit"),
            );
        }
    }
}

async fn read_output(
    core: Arc<Core>,
    id: String,
    run: u64,
    pipe: impl AsyncRead + Unpin,
    stderr: bool,
) {
    let mut reader = BufReader::new(pipe);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = parse::clean(&String::from_utf8_lossy(&buf));
        // jline prints a bare prompt when it has no terminal
        if line.trim().is_empty() || line.trim() == ">" {
            continue;
        }
        let line = line.strip_prefix("> ").unwrap_or(&line).to_string();
        // the monitor connects over RCON, its connection notices are noise
        if line.contains("Thread RCON Client /127.0.0.1") {
            continue;
        }
        if answer(&core, &id, &line) {
            continue;
        }
        core.log(&id, parse::level(&line, stderr), line.clone());
        if let Some(event) = parse::event(&line) {
            handle(&core, &id, run, event);
        }
    }
}

/// Scripts often end in `pause`, which would hold a stopped server open. Empty lines let it finish.
async fn release_pause(core: Arc<Core>, id: String, run: u64) {
    loop {
        sleep(Duration::from_secs(3)).await;
        let waiting = core.live(&id, |l| {
            l.run == run
                && l.status != Status::Stopped
                && l.stdin
                    .as_ref()
                    .is_some_and(|stdin| stdin.send(String::new()).is_ok())
        });
        if !waiting {
            break;
        }
    }
}

/// Hands a log line to whoever asked for it, keeping it out of the console.
fn answer(core: &Core, id: &str, line: &str) -> bool {
    let (level, message) = parse::split(line);
    // only real log messages count, and chat always starts with the speaker
    if level.is_none() {
        return false;
    }
    let message = parse::reply(message);
    core.live(id, |l| {
        let mut taken = false;
        let mut i = 0;
        while i < l.waiting.len() {
            if message.starts_with(&l.waiting[i].0) {
                let (wanted, to) = l.waiting.swap_remove(i);
                taken |= to.send(message.to_string()).is_ok();
                if !wanted.contains("entity data") {
                    dev!(
                        "server",
                        "{id}: reply to {wanted:?} taken: {}",
                        crate::devlog::shorten(message, 200)
                    );
                }
            } else {
                i += 1;
            }
        }
        if !taken && !l.waiting.iter().all(|w| w.0.contains("entity data")) {
            dev!(
                "server",
                "{id}: waiting for {:?}, this line is not it: {}",
                l.waiting.iter().map(|w| w.0.as_str()).collect::<Vec<_>>(),
                crate::devlog::shorten(message, 160)
            );
        }
        taken
    })
}

/// Runs a command on the server console and waits for the reply that starts with `reply`.
pub async fn query(core: &Core, id: &str, command: &str, reply: &str) -> R<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // the live player view asks for this every few seconds
    if !command.starts_with("data get entity") {
        dev!(
            "server",
            "{id}: console query {command:?}, expecting {reply:?}"
        );
    }
    core.live(id, |l| {
        l.waiting.retain(|(_, to)| !to.is_closed());
        let sent = l
            .stdin
            .as_ref()
            .is_some_and(|stdin| stdin.send(command.to_string()).is_ok());
        if !sent {
            return Err("The server is offline".to_string());
        }
        l.waiting.push((reply.to_string(), tx));
        Ok(())
    })?;
    let got = timeout(Duration::from_secs(4), rx).await;
    if got.is_err() {
        dev!("server", "{id}: no reply to {command:?} within 4 s");
    }
    got.ctx("the server did not answer")?
        .ctx("the server did not answer")
}

fn handle(core: &Arc<Core>, id: &str, run: u64, event: Event) {
    match event {
        Event::Ready => {
            dev!("server", "{id}: ready");
            // a command server already counts as running, and this line says it is open to players
            let external = core.server(id).is_ok_and(|s| s.external());
            let ready = core.live(id, |l| {
                let expected =
                    l.status == Status::Starting || (external && l.status == Status::Running);
                if l.run != run || !expected {
                    return false;
                }
                l.status = Status::Running;
                l.started_at.get_or_insert_with(now_ms);
                if l.players.is_empty() {
                    l.empty_since.get_or_insert_with(now_ms);
                }
                true
            });
            if ready {
                core.changed();
                if !core.live(id, |l| l.faked) {
                    crate::scripts::fire(core, id, Trigger::Online, Vec::new());
                    let version = core.server(id).map(|s| s.mc_version).unwrap_or_default();
                    let lines = if version.is_empty() {
                        vec![]
                    } else {
                        vec![format!(
                            "**Version:** {}",
                            crate::discord::safe_text(&version, 40)
                        )]
                    };
                    crate::discord::notify(
                        core,
                        id,
                        crate::discord::Event::Online,
                        "is online",
                        lines,
                    );
                }
                // a plugin that cannot load leaves the server running without it
                diagnosed(core, id, true);
                if core.server(id).is_ok_and(|s| s.upnp.enabled) {
                    let (core, id) = (core.clone(), id.to_string());
                    tokio::spawn(async move { net::open_for(&core, &id).await });
                }
                if core
                    .server(id)
                    .is_ok_and(|s| s.monitoring && !s.unmanaged())
                {
                    tokio::spawn(monitor(core.clone(), id.to_string(), run));
                }
            }
        }
        Event::Stopping => {
            core.live(id, |l| {
                if l.run == run && l.status != Status::Stopped {
                    l.status = Status::Stopping;
                    l.stop_requested = true;
                }
            });
            core.changed();
            if core.server(id).is_ok_and(|s| s.external()) {
                tokio::spawn(release_pause(core.clone(), id.to_string(), run));
            }
        }
        Event::Join(name) => {
            dev!("server", "{id}: {name} joined");
            crate::scripts::fire(core, id, Trigger::Join, player_env(&name));
            core.live(id, |l| {
                let uuid = l.uuids.get(&name).cloned().unwrap_or_default();
                let from = l.origins.remove(&name).unwrap_or_default();
                l.players.insert(
                    name.clone(),
                    Player {
                        name,
                        uuid,
                        joined_at: now_ms(),
                        dimension: String::new(),
                        from,
                    },
                );
            });
            core.players_changed(id);
            core.changed();
        }
        Event::Leave(name) => {
            dev!("server", "{id}: {name} left");
            crate::scripts::fire(core, id, Trigger::Leave, player_env(&name));
            core.live(id, |l| l.players.remove(&name));
            core.players_changed(id);
            core.changed();
        }
        Event::Login(name, addr) => {
            let from = crate::playit::describe_origin(&addr);
            dev!("server", "{id}: {name} connected from {addr}: {from}");
            core.live(id, |l| {
                l.origins.insert(name, from);
            });
        }
        Event::Uuid(name, uuid) => core.live(id, |l| {
            l.uuids.insert(name, uuid);
        }),
    }
}

/// The name comes from the server's output and may reach a shell, so anything unusual is left out.
fn player_env(name: &str) -> Vec<(&'static str, String)> {
    let plain = name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c));
    plain
        .then(|| ("ADIT_PLAYER", name.to_string()))
        .into_iter()
        .collect()
}

pub async fn rcon_for(core: &Core, id: &str) -> R<Rcon> {
    let p = props::read(&core.server(id)?.dir);
    if core.server(id)?.unmanaged() {
        return Err("Adit does not use RCON with a custom server".into());
    }
    if p.get("enable-rcon").map(String::as_str) != Some("true") {
        return Err("RCON is off".into());
    }
    let port = p
        .get("rcon.port")
        .and_then(|v| v.parse().ok())
        .ok_or("No RCON port")?;
    Rcon::connect(port, p.get("rcon.password").map_or("", String::as_str)).await
}

/// Polls tick timing and player details while a server is running.
async fn monitor(core: Arc<Core>, id: String, run: u64) {
    let alive = || core.live(&id, |l| l.run == run && l.status == Status::Running);
    let kind = core.server(&id).map(|s| s.kind).unwrap_or(Kind::Custom);
    let mut rcon: Option<Rcon> = None;
    let mut failures = 0;
    let mut tick_query = true;
    let mut round = 0u64;
    sleep(Duration::from_millis(500)).await;
    while alive() {
        if rcon.is_none() {
            match rcon_for(&core, &id).await {
                Ok(r) => {
                    dev!("monitor", "{id}: RCON connected");
                    rcon = Some(r);
                }
                Err(e) => {
                    failures += 1;
                    dev!("monitor", "{id}: RCON attempt {failures} failed: {e}");
                    if failures == 5 {
                        core.log(&id, "warn", format!("Live monitoring is unavailable: {e}"));
                    }
                    sleep(Duration::from_secs(if failures < 5 { 2 } else { 20 })).await;
                    continue;
                }
            }
        }
        let Some(conn) = rcon.as_mut() else { continue };
        match poll(
            &core,
            &id,
            run,
            kind,
            conn,
            &mut tick_query,
            round.is_multiple_of(2),
        )
        .await
        {
            Ok(()) => failures = 0,
            Err(e) => {
                dev!("monitor", "{id}: a poll failed, reconnecting: {e}");
                rcon = None;
            }
        }
        round += 1;
        sleep(Duration::from_secs(2)).await;
    }
}

async fn poll(
    core: &Arc<Core>,
    id: &str,
    run: u64,
    kind: Kind,
    rcon: &mut Rcon,
    tick_query: &mut bool,
    players: bool,
) -> R<()> {
    let mut timing = None;
    if *tick_query {
        match parse::tick_query(&rcon.command("tick query").await?) {
            Some((tps, mspt)) => timing = Some((Some(tps), Some(mspt))),
            None => {
                *tick_query = false;
                core.live(id, |l| l.no_tick_query = true);
                core.changed();
            }
        }
    } else if matches!(kind, Kind::Paper | Kind::Purpur) {
        timing = Some((parse::paper_tps(&rcon.command("tps").await?), None));
    }
    if let Some((tps, mspt)) = timing {
        core.live(id, |l| {
            l.tps = tps;
            l.mspt = mspt;
        });
    }
    if !players {
        return Ok(());
    }
    let Some(names) = parse::player_list(&rcon.command("list").await?) else {
        return Ok(());
    };
    let mut dims = HashMap::new();
    for name in names.iter().take(40) {
        // data get needs 1.13 or newer, older replies simply do not parse
        let reply = rcon
            .command(&format!("data get entity {name} Dimension"))
            .await?;
        if let Some(d) = parse::dimension(&reply) {
            dims.insert(name.clone(), d);
        }
    }
    let changed = core.live(id, |l| {
        if l.run != run {
            return false;
        }
        let before: Vec<(String, String)> = l
            .players
            .values()
            .map(|p| (p.name.clone(), p.dimension.clone()))
            .collect();
        l.players.retain(|n, _| names.contains(n));
        for name in &names {
            let uuid = l.uuids.get(name).cloned().unwrap_or_default();
            let p = l.players.entry(name.clone()).or_insert_with(|| Player {
                name: name.clone(),
                uuid,
                joined_at: now_ms(),
                dimension: String::new(),
                from: String::new(),
            });
            if let Some(d) = dims.get(name) {
                p.dimension = d.clone();
            }
        }
        before
            != l.players
                .values()
                .map(|p| (p.name.clone(), p.dimension.clone()))
                .collect::<Vec<_>>()
    });
    if changed {
        core.players_changed(id);
        core.changed();
    }
    Ok(())
}

pub fn send(core: &Core, id: &str, command: &str) -> R<()> {
    let command = command.trim().trim_start_matches('/');
    if command.is_empty() {
        return Ok(());
    }
    if command.contains(['\n', '\r']) {
        return Err("A command must be a single line".into());
    }
    let sent = core.live(id, |l| {
        l.stdin
            .as_ref()
            .is_some_and(|tx| tx.send(command.to_string()).is_ok())
    });
    if !sent {
        return Err("The server is offline. Start it first.".into());
    }
    core.log(id, "you", format!("> {command}"));
    Ok(())
}

pub fn stop(core: &Arc<Core>, id: &str) -> R<()> {
    if crate::sleep::is_sleeping(core, id) {
        let (core, id) = (core.clone(), id.to_string());
        tokio::spawn(async move { crate::sleep::cancel(&core, &id).await });
        return Ok(());
    }
    // stopping a server that is waiting to be restarted cancels the restart
    if core.live(id, |l| l.status == Status::Stopped) && core.is_wanted(id) {
        core.want_running(id, false);
        core.log(id, "warn", "Cancelled the pending restart");
        core.changed();
        return Ok(());
    }
    let server = core.server(id)?;
    let word = if server.external() {
        server.stop_command
    } else {
        "stop".to_string()
    };
    let (run, kill) = core.live(id, |l| match (l.status, &l.stdin) {
        (Status::Stopped, _) => Err("The server is not running".to_string()),
        (_, None) => Err("The server is still preparing, try again in a moment".to_string()),
        (_, Some(tx)) => {
            l.stop_requested = true;
            l.status = Status::Stopping;
            if word.is_empty() {
                if let Some(k) = &l.kill {
                    k.notify_one();
                }
            } else {
                let _ = tx.send(word.clone());
            }
            Ok((l.run, l.kill.clone()))
        }
    })?;
    core.want_running(id, false);
    core.log(id, "warn", "Stopping the server");
    core.changed();
    let (core, id) = (core.clone(), id.to_string());
    tokio::spawn(async move {
        sleep(STOP_GRACE).await;
        if core.live(&id, |l| l.run == run && l.status != Status::Stopped) {
            core.log(&id, "err", "The server did not stop in time and was killed");
            if let Some(k) = kill {
                k.notify_one();
            }
        }
    });
    Ok(())
}

pub fn kill(core: &Core, id: &str) -> R<()> {
    let kill = core.live(id, |l| {
        l.stop_requested = true;
        l.kill.clone()
    });
    core.want_running(id, false);
    kill.ok_or("The server is not running")?.notify_one();
    core.log(id, "err", "Force killing the server");
    Ok(())
}

pub async fn wait_stopped(core: &Core, id: &str, limit: Duration) -> R<()> {
    let end = Instant::now() + limit;
    while core.live(id, |l| l.status != Status::Stopped) {
        if Instant::now() > end {
            return Err("The server took too long to stop".into());
        }
        sleep(Duration::from_millis(200)).await;
    }
    Ok(())
}

pub async fn restart(core: &Arc<Core>, id: &str) -> R<()> {
    stop(core, id)?;
    wait_stopped(core, id, STOP_GRACE + Duration::from_secs(10)).await?;
    crate::scripts::fire(core, id, Trigger::Restart, Vec::new());
    start(core, id).await
}

/// Lets backups, restores and installs finish, then stops every server.
pub async fn shut_down(core: &Arc<Core>) {
    let ids: Vec<String> = core.servers().into_iter().map(|s| s.id).collect();
    let end = Instant::now() + Duration::from_secs(900);
    while ids.iter().any(|id| core.live(id, |l| l.task.is_some())) && Instant::now() < end {
        sleep(Duration::from_millis(300)).await;
    }
    stop_all(core).await;
    crate::scripts::shut_down(core).await;
    net::close_all(core).await;
    crate::playit::stop(core);
    recovery::save_desired(&core.root, &[]);
}

/// Starts what should be running when the service comes up: servers set to start with it, and
/// servers that were running when the previous service ended without a chance to stop them.
pub async fn startup(core: &Arc<Core>) {
    crate::playit::start_if_wanted(core);
    let looking = core.clone();
    tokio::spawn(async move { crate::srv::verify_all(&looking).await });
    let restore = core.settings().restore_after_crash;
    let was_running = core.desired();
    let servers = core.servers();
    let mut launch: Vec<String> = servers
        .iter()
        .filter(|s| s.auto_start && s.installed)
        .map(|s| s.id.clone())
        .collect();
    for id in &was_running {
        let known = servers
            .iter()
            .find(|s| &s.id == id)
            .is_some_and(|s| s.installed);
        if restore && known && !launch.contains(id) {
            core.log(
                id,
                "warn",
                "Adit stopped unexpectedly while this server was running. Starting it again.",
            );
            launch.push(id.clone());
        } else if !launch.contains(id) {
            core.want_running(id, false);
        }
    }
    for id in launch {
        let core = core.clone();
        tokio::spawn(async move {
            core.live(&id, |l| l.crashes.clear());
            start_unattended(&core, &id).await;
        });
    }
}

async fn stop_all(core: &Arc<Core>) {
    for id in core.running() {
        if stop(core, &id).is_err() {
            let _ = kill(core, &id);
        }
    }
    for id in core.running() {
        if wait_stopped(core, &id, STOP_GRACE + Duration::from_secs(5))
            .await
            .is_err()
        {
            let _ = kill(core, &id);
        }
    }
}

/// Samples memory and CPU of every running server twice a second.
pub async fn sampler(core: Arc<Core>) {
    let mut sys = System::new();
    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let targets: Vec<(String, u32)> = core
            .running()
            .into_iter()
            .filter_map(|id| core.live(&id, |l| l.pid).map(|pid| (id, pid)))
            .collect();
        if targets.is_empty() {
            continue;
        }
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let mut children: HashMap<Pid, Vec<Pid>> = HashMap::new();
        for (pid, p) in sys.processes() {
            if let Some(parent) = p.parent() {
                children.entry(parent).or_default().push(*pid);
            }
        }
        for (id, root) in targets {
            let (mut mem, mut cpu) = (0u64, 0f32);
            let mut queue = vec![Pid::from_u32(root)];
            let mut seen = HashSet::new();
            while let Some(pid) = queue.pop() {
                if !seen.insert(pid) {
                    continue;
                }
                if let Some(p) = sys.process(pid) {
                    mem += p.memory();
                    cpu += p.cpu_usage();
                    queue.extend(children.get(&pid).into_iter().flatten());
                }
            }
            let sample = core.live(&id, |l| {
                let s = Sample {
                    t: now_ms(),
                    mem: mem as f32 / 1_048_576.0,
                    cpu: (cpu / cpus).min(100.0),
                    tps: l.tps,
                    mspt: l.mspt,
                    players: l.players.len() as u32,
                };
                l.history.push_back(s);
                while l.history.len() > HISTORY_LIMIT {
                    l.history.pop_front();
                }
                s
            });
            core.events
                .emit("metrics", serde_json::json!({ "id": id, "sample": sample }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_args() {
        assert_eq!(
            split_args(r#"-XX:+UseG1GC  -Dname="two words" "#),
            ["-XX:+UseG1GC", "-Dname=two words"]
        );
        assert!(split_args("  ").is_empty());
    }
}
