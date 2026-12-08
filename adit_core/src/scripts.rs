//! A server's own scripts, and the list of programs Adit is running besides Java.

use crate::config::{Script, Trigger};
use crate::core::{Core, Status};
use crate::util::{new_id, Ctx, R};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, Notify};
use tokio::time::{sleep, timeout, Duration, Instant};

const MAX_SCRIPTS: usize = 30;
const KEEP_LINES: usize = 500;
/// Output without a line break is cut into lines of this length.
const LONG_LINE: usize = 8000;

/// The latest run of each script, by server and script.
pub type Runs = Mutex<HashMap<(String, String), Run>>;

#[derive(Default)]
pub struct Run {
    name: String,
    event: Option<Trigger>,
    running: bool,
    /// Ended by Adit or the person, so its exit code says nothing.
    stopped: bool,
    code: Option<i32>,
    lines: VecDeque<String>,
    /// What each pipe has printed since its last line break, such as a question awaiting an answer.
    partial: [Vec<u8>; 2],
    input: Option<mpsc::UnboundedSender<String>>,
    kill: Arc<Notify>,
}

impl Run {
    fn push(&mut self, line: String) {
        if line.is_empty() {
            return;
        }
        if self.lines.len() >= KEEP_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    fn output(&self) -> Vec<String> {
        let waiting = self
            .partial
            .iter()
            .map(|p| text(p))
            .filter(|p| !p.is_empty());
        self.lines.iter().cloned().chain(waiting).collect()
    }

    /// Takes what a pipe printed, line by line.
    fn take(&mut self, pipe: usize, chunk: &[u8]) {
        self.partial[pipe].extend_from_slice(chunk);
        while let Some(end) = self.partial[pipe].iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.partial[pipe].drain(..=end).collect();
            self.push(text(&line));
        }
        if self.partial[pipe].len() > LONG_LINE {
            self.flush();
        }
    }

    /// Ends the lines still waiting for a line break.
    fn flush(&mut self) {
        for partial in std::mem::take(&mut self.partial) {
            self.push(text(&partial));
        }
    }

    fn state(&self) -> String {
        match (self.running, self.stopped, self.code) {
            (true, _, _) => "Running".into(),
            (_, true, _) => "Stopped".into(),
            (_, _, Some(0)) => "Finished".into(),
            (_, _, Some(code)) => format!("Failed (exit code {code})"),
            _ => "Failed".into(),
        }
    }
}

fn text(bytes: &[u8]) -> String {
    crate::playit::plain_line(&String::from_utf8_lossy(bytes))
}

fn runs(core: &Core) -> MutexGuard<'_, HashMap<(String, String), Run>> {
    core.runs.lock().unwrap_or_else(|e| e.into_inner())
}

fn key(id: &str, script: &str) -> (String, String) {
    (id.to_string(), script.to_string())
}

/// Adds a script, or replaces the one with the same id.
pub fn save(core: &Core, id: &str, mut script: Script) -> R<()> {
    script.name = script.name.trim().to_string();
    script.command = script.command.trim().to_string();
    if script.name.is_empty() || script.name.chars().count() > 40 {
        return Err("Give the script a name of up to 40 characters".into());
    }
    if script.command.is_empty() {
        return Err("Enter what to run".into());
    }
    if script.command.len() > 2000 || script.command.contains(['\r', '\n']) {
        return Err("Use a single line of up to 2000 characters".into());
    }
    script.when.retain(|t| *t != Trigger::Unknown);
    script.when.sort();
    script.when.dedup();
    let mut full = false;
    core.edit_server(id, |server| {
        let known = server.scripts.iter().position(|x| x.id == script.id);
        match known {
            Some(at) => server.scripts[at] = script,
            None if server.scripts.len() >= MAX_SCRIPTS => full = true,
            None => {
                script.id = new_id();
                server.scripts.push(script);
            }
        }
    })?;
    if full {
        return Err("That is as many scripts as one server can have".into());
    }
    core.changed();
    Ok(())
}

pub fn remove(core: &Core, id: &str, script: &str) -> R<()> {
    core.edit_server(id, |s| s.scripts.retain(|x| x.id != script))?;
    if let Some(run) = runs(core).remove(&key(id, script)) {
        run.kill.notify_one();
    }
    core.changed();
    Ok(())
}

/// Ends and drops everything a removed server had.
pub fn forget(core: &Core, id: &str) {
    runs(core).retain(|(server, _), run| {
        if server != id {
            return true;
        }
        run.kill.notify_one();
        false
    });
}

/// Runs a script because the person asked.
pub fn run_now(core: &Arc<Core>, id: &str, script: &str) -> R<()> {
    let server = core.server(id)?;
    let script = server
        .scripts
        .iter()
        .find(|s| s.id == script)
        .ok_or("That script no longer exists")?;
    start(core, id, &server.dir, script, None, Vec::new())
}

/// Runs every script of a server that asks for `event`. `extra` is added to their environment.
pub fn fire(core: &Arc<Core>, id: &str, event: Trigger, extra: Vec<(&'static str, String)>) {
    let Ok(server) = core.server(id) else {
        return;
    };
    for script in server.scripts.iter().filter(|s| s.when.contains(&event)) {
        if let Err(e) = start(core, id, &server.dir, script, Some(event), extra.clone()) {
            core.log(id, "warn", format!("Script \"{}\": {e}", script.name));
        }
    }
}

fn start(
    core: &Arc<Core>,
    id: &str,
    dir: &Path,
    script: &Script,
    event: Option<Trigger>,
    extra: Vec<(&'static str, String)>,
) -> R<()> {
    if !dir.is_dir() {
        return Err("The server folder is missing".into());
    }
    let window = script.window;
    let (mut cmd, out) = if window {
        let cmd = crate::runtime::window_command(&script.command, dir);
        (cmd, Stdio::null as fn() -> Stdio)
    } else {
        let cmd = crate::runtime::shell_command(&script.command, dir);
        (cmd, Stdio::piped as fn() -> Stdio)
    };
    cmd.env("ADIT_SERVER_DIR", dir)
        .env("ADIT_EVENT", event.map_or("manual", Trigger::word))
        .envs(extra)
        .stdin(out())
        .stdout(out())
        .stderr(out())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);

    let at = key(id, &script.id);
    let kill = Arc::new(Notify::new());
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    // held across the spawn, which does not wait, so a double click cannot start it twice
    let mut child = {
        let mut all = runs(core);
        if all.get(&at).is_some_and(|r| r.running) {
            return Err("It is still running, so it was not started again".into());
        }
        let child = cmd.spawn().ctx("Could not run the script")?;
        let mut run = Run {
            name: script.name.clone(),
            event,
            running: true,
            // a window takes its own typing
            input: (!window).then_some(tx),
            kill: kill.clone(),
            ..Run::default()
        };
        if window {
            run.push(crate::runtime::IN_WINDOW.into());
        }
        all.insert(at.clone(), run);
        child
    };
    core.job.adopt(&child);
    core.log(id, "you", format!("Running script \"{}\"", script.name));

    if let Some(mut stdin) = child.stdin.take() {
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
    }
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        readers.push(tokio::spawn(read(core.clone(), at.clone(), 0, out)));
    }
    if let Some(err) = child.stderr.take() {
        readers.push(tokio::spawn(read(core.clone(), at.clone(), 1, err)));
    }

    let (core, id) = (core.clone(), id.to_string());
    tokio::spawn(async move {
        let status = loop {
            tokio::select! {
                s = child.wait() => break s,
                () = kill.notified() => {
                    if let Some(pid) = child.id() {
                        crate::runtime::kill_tree(pid);
                    }
                    let _ = child.start_kill();
                }
            }
        };
        for mut reader in readers {
            // something the script left behind can keep a pipe open for good
            if timeout(Duration::from_secs(3), &mut reader).await.is_err() {
                reader.abort();
            }
        }
        let code = status.ok().and_then(|s| s.code());
        let failed = {
            let mut all = runs(&core);
            // gone if the script or its server was removed meanwhile
            let Some(run) = all.get_mut(&at) else {
                return;
            };
            run.running = false;
            run.code = code;
            run.input = None;
            run.flush();
            (!run.stopped && code != Some(0)).then(|| (run.name.clone(), run.state()))
        };
        if let Some((name, state)) = failed {
            core.log(
                &id,
                "err",
                format!(
                    "Script \"{name}\" {}. See Running programs.",
                    state.to_lowercase()
                ),
            );
        }
    });
    Ok(())
}

async fn read(
    core: Arc<Core>,
    at: (String, String),
    pipe: usize,
    mut from: impl AsyncRead + Unpin,
) {
    let mut chunk = [0u8; 4096];
    while let Ok(n @ 1..) = from.read(&mut chunk).await {
        let mut all = runs(&core);
        let Some(run) = all.get_mut(&at) else {
            return;
        };
        run.take(pipe, &chunk[..n]);
    }
}

fn end(run: &mut Run) {
    if run.running {
        run.stopped = true;
        run.kill.notify_one();
    }
}

/// Ends the scripts that were only meant to run alongside the server.
pub fn server_stopped(core: &Core, id: &str) {
    use Trigger::{Join, Leave, Online, Start};
    for ((server, _), run) in runs(core).iter_mut() {
        if server == id && matches!(run.event, Some(Start | Online | Join | Leave)) {
            end(run);
        }
    }
}

/// Gives scripts set to run on stopping a moment to finish, then ends every one.
pub async fn shut_down(core: &Core) {
    let until = Instant::now() + Duration::from_secs(60);
    sleep(Duration::from_millis(300)).await;
    while Instant::now() < until
        && runs(core)
            .values()
            .any(|r| r.running && matches!(r.event, Some(Trigger::Stop | Trigger::Backup)))
    {
        sleep(Duration::from_millis(200)).await;
    }
    for run in runs(core).values_mut() {
        end(run);
    }
}

/// Closing or updating Adit would cut a running script off.
pub fn any_running(core: &Core) -> bool {
    runs(core).values().any(|r| r.running)
}

/// One program in the list of what Adit is running.
#[derive(Serialize)]
pub struct Shell {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub state: String,
    pub running: bool,
    /// The newest thing it printed.
    pub last: String,
    /// Everything kept, sent only for the one being looked at.
    pub lines: Vec<String>,
    pub input: bool,
    pub stop: bool,
}

impl Shell {
    fn new(id: String, name: String, detail: String, lines: Vec<String>) -> Self {
        Shell {
            id,
            name,
            detail,
            state: "Running".into(),
            running: true,
            last: lines.last().cloned().unwrap_or_default(),
            lines,
            input: false,
            stop: false,
        }
    }
}

/// Playit, script servers and scripts. Servers run by Adit have consoles of their own.
pub fn shells(core: &Core, open: Option<&str>) -> Vec<Shell> {
    let mut out = Vec::new();
    if let Some(lines) = crate::playit::agent_output() {
        out.push(Shell::new(
            "playit".into(),
            "Playit".into(),
            "Adit's agent".into(),
            lines,
        ));
    }
    let mut finished = Vec::new();
    for server in core.servers() {
        let id = &server.id;
        let (console, companion) = core.live(id, |l| {
            let console = (server.external() && l.status != Status::Stopped).then(|| {
                let skip = l.console.len().saturating_sub(KEEP_LINES);
                l.console
                    .iter()
                    .skip(skip)
                    .map(|line| line.text.clone())
                    .collect()
            });
            let companion = l
                .companion
                .as_ref()
                .is_some_and(|c| !c.is_closed())
                .then(|| l.companion_log.iter().cloned().collect());
            (console, companion)
        });
        if let Some(lines) = console {
            let mut shell = Shell::new(
                format!("server:{id}"),
                server.name.clone(),
                server.command.clone(),
                lines,
            );
            (shell.input, shell.stop) = (true, true);
            out.push(shell);
        }
        if let Some(lines) = companion {
            let file = server
                .playit_exe()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default();
            let mut shell = Shell::new(format!("companion:{id}"), file, server.name.clone(), lines);
            shell.stop = true;
            out.push(shell);
        }
        let all = runs(core);
        for script in &server.scripts {
            let Some(run) = all.get(&key(id, &script.id)) else {
                continue;
            };
            let mut shell = Shell::new(
                format!("script:{id}:{}", script.id),
                script.name.clone(),
                server.name.clone(),
                run.output(),
            );
            shell.state = run.state();
            shell.running = run.running;
            (shell.input, shell.stop) = (run.input.is_some(), run.running);
            if run.running {
                out.push(shell);
            } else {
                finished.push(shell);
            }
        }
    }
    out.append(&mut finished);
    for shell in &mut out {
        if open != Some(shell.id.as_str()) {
            shell.lines = Vec::new();
        }
    }
    out
}

/// Types a line into a program that takes input.
pub fn input(core: &Core, shell: &str, text: &str) -> R<()> {
    if text.len() > 1000 || text.contains(['\r', '\n']) {
        return Err("Send a single line".into());
    }
    if let Some(id) = shell.strip_prefix("server:") {
        return crate::runtime::send(core, id, text);
    }
    let (id, script) = shell
        .strip_prefix("script:")
        .and_then(|rest| rest.split_once(':'))
        .ok_or("That program takes no input")?;
    let mut all = runs(core);
    let run = all
        .get_mut(&key(id, script))
        .filter(|r| {
            r.input
                .as_ref()
                .is_some_and(|tx| tx.send(text.into()).is_ok())
        })
        .ok_or("The script has already ended")?;
    // the question being answered stays above the answer
    run.flush();
    run.push(format!("> {text}"));
    Ok(())
}

pub fn stop(core: &Arc<Core>, shell: &str) -> R<()> {
    if let Some(id) = shell.strip_prefix("server:") {
        return crate::runtime::stop(core, id);
    }
    if let Some(id) = shell.strip_prefix("companion:") {
        core.live(id, |l| l.companion = None);
        return Ok(());
    }
    let (id, script) = shell
        .strip_prefix("script:")
        .and_then(|rest| rest.split_once(':'))
        .ok_or("That program cannot be stopped here")?;
    let mut all = runs(core);
    let run = all
        .get_mut(&key(id, script))
        .filter(|r| r.running)
        .ok_or("The script has already ended")?;
    end(run);
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    async fn until(core: &Core, what: impl Fn(&Shell) -> bool, open: &str) -> Shell {
        for _ in 0..200 {
            if let Some(shell) = shells(core, Some(open))
                .into_iter()
                .find(|s| s.id == open && what(s))
            {
                return shell;
            }
            sleep(Duration::from_millis(50)).await;
        }
        panic!("the script never got there");
    }

    #[tokio::test]
    async fn a_script_runs_on_its_event_takes_input_and_reports_how_it_ended() {
        let tmp = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::new(
            tmp.path().join("data"),
            crate::config::Store::default(),
        ));
        let folder = tmp.path().join("server");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("ask.bat"),
            "@echo off\r\necho %ADIT_EVENT% %ADIT_PLAYER%\r\nset /p name=Who? \r\necho hello %name%\r\nexit /b 3",
        )
        .unwrap();
        let id = crate::manage::add_command(
            &core,
            crate::manage::CommandServer {
                name: "Scripted".into(),
                command: "echo".into(),
                folder: folder.display().to_string(),
                stop_command: String::new(),
            },
        )
        .unwrap();
        let script = |name: &str, command: &str| Script {
            id: String::new(),
            name: name.into(),
            command: command.into(),
            when: vec![Trigger::Join],
            window: false,
        };
        assert!(save(&core, &id, script("", "ask.bat")).is_err());
        assert!(save(&core, &id, script("Ask", "a\nb")).is_err());
        save(&core, &id, script("Ask", "ask.bat")).unwrap();
        let sid = core.server(&id).unwrap().scripts[0].id.clone();
        let shell = format!("script:{id}:{sid}");

        fire(
            &core,
            &id,
            Trigger::Join,
            vec![("ADIT_PLAYER", "Alex".into())],
        );
        let asked = until(&core, |s| s.last.starts_with("Who?"), &shell).await;
        assert_eq!(asked.lines[0], "join Alex");
        assert!(asked.input);
        assert!(core.active(), "a running script keeps the service busy");
        assert!(run_now(&core, &id, &sid).is_err(), "already running");

        input(&core, &shell, "Sam").unwrap();
        let done = until(&core, |s| !s.running, &shell).await;
        assert_eq!(done.state, "Failed (exit code 3)");
        assert!(done.lines.contains(&"> Sam".to_string()));
        assert!(done.lines.contains(&"hello Sam".to_string()));
        assert!(input(&core, &shell, "late").is_err());

        // one started alongside the server ends with it, one run by hand does not
        std::fs::write(folder.join("ask.bat"), "@ping -n 60 127.0.0.1 >nul").unwrap();
        fire(&core, &id, Trigger::Join, Vec::new());
        server_stopped(&core, &id);
        assert_eq!(until(&core, |s| !s.running, &shell).await.state, "Stopped");
        run_now(&core, &id, &sid).unwrap();
        server_stopped(&core, &id);
        assert!(until(&core, |s| s.running, &shell).await.stop);
        stop(&core, &shell).unwrap();
        until(&core, |s| !s.running, &shell).await;

        remove(&core, &id, &sid).unwrap();
        assert!(shells(&core, None).is_empty());
    }

    #[test]
    fn scripts_saved_before_the_window_choice_stay_hidden() {
        let old = r#"{"id":"a","name":"Ask","command":"ask.bat","when":[]}"#;
        assert!(!serde_json::from_str::<Script>(old).unwrap().window);
    }
}
