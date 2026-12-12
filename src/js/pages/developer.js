/* Tools for developing Adit: fake failures for the next server start, and a look at every notice,
   dialog, banner and component. Nothing here changes a server. */
import { html, icon, el, render, actions, invoke, attempt, confirm, modal, toast, unexpected, offlineNotice, banners, fixLabel, offerUpdate, software, uptime, removeCustomDialog, restartDialog, outdatedStrip, softwareUpdateBanner, missingBanner, coded } from "../core.js";
import { bootScreen } from "../boot.js";
import { roll } from "../motion.js";
import { exportDialog } from "../clientpack.js";
import { scriptDialog, playitDialog } from "./scripts.js";
import { stepRail, reviewSummary, ruleMenu } from "../wizard.js";
import { cardHead, fieldLabel, settingRow, switchRow, sectionNav } from "../settings-ui.js";
import { searchField } from "../ui.js";
import { gamemodeOptions, difficultyOptions, typeOptions } from "../worldgen.js";
import { SAMPLE_COMMANDS, pick, commandRows } from "../commands.js";
import { logOptions, problemCount } from "./console.js";
import { browseBackup, SAMPLE_BACKUP } from "../backup-browser.js";
import { historyView, sampleHistory } from "../history.js";
import { gameRulesCard, SAMPLE_RULES } from "../gamerules.js";
import { discordCard, webhookForm, SAMPLE_DISCORD } from "../discord.js";
import { sleepCard } from "../sleep.js";

const LOGS = [
  { name: "latest.log", from: "server", size: 48213, modified: Date.now() - 600_000 },
  { name: "2024-05-01-1.log.gz", from: "server", size: 9120, modified: Date.now() - 86_400_000 },
  { name: "console.log", from: "adit", size: 120334, modified: Date.now() - 60_000 },
];

// asked once each time Adit is open
let agreed = false;

const TOASTS = [
  ["ok", "Success", () => toast("Settings saved")],
  ["err", "Error", () => toast("Could not reach Modrinth: the request timed out", true)],
  ["act", "With a button", () => toast("Sodium installed", false, { label: "Restart", run: () => toast("Restart pressed") })],
  ["errAct", "Error with a button", () => toast("Test server crashed. It is not running.", true, { label: "Show", run: () => toast("Show pressed") })],
  ["long", "Long", () => toast("Could not move the folder to the Recycle Bin because a file in it is open in another program. Close it and try again, or move the folder by hand. ".repeat(2), true)],
  ["uncaught", "Something nobody caught", () => unexpected(new Error("Cannot read properties of undefined (reading 'name')"))],
  ["offline", "Internet lost", () => offlineNotice()],
  ["many", "Six at once", () => { for (let i = 1; i <= 6; i++) setTimeout(() => toast(`Notification ${i} of 6`, i % 3 === 0), i * 90); }],
];

const ALERTS = [
  ["Test server crashed", "It ran out of memory. Adit is starting it again."],
  ["Test server crashed", "It is not running."],
  ["Test server did not start", "Port 25565 is already in use."],
  ["Test server was not backed up", "There is not enough space on the disk."],
  ["Test server has a backup that was not copied", "The second folder could not be reached."],
];

const FIXES = [
  ["It ran out of memory", "It had 4 GB. Giving it 6 GB should help.", { kind: "memory", mb: 6144 }],
  ["Wrong Java version", "This needs Java 25. Adit can get it.", { kind: "java", major: 25 }],
  ["Its port is taken", "Another program, often another server, is using the same port.", { kind: "port", port: 25566 }],
  ["Something it needs is missing", "Not installed: fabric-api.", { kind: "install", projects: ["fabric-api"] }],
  ["A mod stopped the server", "testmod failed while the server was loading it.", { kind: "disable", file: "testmod.jar" }],
  ["The Minecraft EULA is not accepted", "Minecraft will not run until you agree to its licence.", { kind: "eula" }],
  ["The world could not be loaded", "It may be damaged. A backup can bring it back.", { kind: "backups" }],
  ["The world is already open", "Another copy of this server is still running.", null],
  ["timeout does not work in this script", "The `timeout` command needs a keyboard, which Adit does not give a script. To wait 5 seconds, use `ping -n 6 127.0.0.1 >nul` instead.", { kind: "script", file: "start.bat" }],
];

const sample = (extra) => ({ id: "", installed: true, task: null, error: null, problem: null, ...extra });
const BANNERS = [
  sample({ task: { label: "Downloading Java 25", progress: 0.42 } }),
  sample({ task: { label: "Preparing to start", progress: null } }),
  sample({ error: "The server stopped unexpectedly (exit code 1). Check the console." }),
  sample({ installed: false }),
  sample({ sleeping: true }),
  ...FIXES.map(([title, detail, fix]) => sample({ problem: { title, detail, fix } })),
];

const DIALOGS = [
  ["stop", "Stop with players online", () => confirm("Stop server", "2 players are online and will be disconnected.", "Stop")],
  ["kill", "Force kill", () => confirm("Force kill server", "Unsaved world changes will be lost.", "Kill", true)],
  ["restore", "Restore a backup", () => confirm("Restore backup", 'Replace the server files with "Manual backup"? A safety backup of the current files is made first.', "Restore")],
  ["problem", "A server failed", () => modal({ title: `Test server: ${FIXES[0][0]}`, body: html`<p>${coded(FIXES[0][1])}</p>`, buttons: [{ label: "Not now", value: null }, { label: fixLabel(FIXES[0][2]), cls: "go", value: "fix" }] })],
  ["update", "Update available", () => offerUpdate(
    { newer: true, latest: "9.9.9", url: "", notes: "### Test notes\n\n- Something **new**.\n- Something `fixed`." },
    () => toast("Nothing is installed in a test"),
  )],
  ["updateFailed", "Update failed", () => attempt(() => invoke("preview_update_failed"))],
  ["restart", "Older service running", restartDialog],
  ["export", "Export client mods", () => exportDialog({
    loader: "Fabric", mcVersion: "1.21.1",
    mods: [{ title: "Test Mod", version: "1.2.0" }, { title: "Test Library", version: "", extra: true }],
    serverOnly: ["Test Server Tool"], unavailable: ["Test Missing Mod"],
  })],
  ["remove", "Remove a custom server", () => removeCustomDialog({ name: "Test server" })],
  ["turnOff", "Turn off a needed mod", () => confirm("Turn off", "Test Mod may not load without Test Library.", "Turn off anyway")],
  ["script", "Add a script", () => scriptDialog({ id: "", name: "", command: "", when: [], window: false }, "")],
  ["deleteScript", "Delete a script", () => confirm("Delete script", 'Delete "Test script"? Any file it runs is left alone.', "Delete", true)],
  ["discordAdd", "Add Discord webhook", () => modal({ title: "Add webhook", body: webhookForm(null), buttons: [{ label: "Cancel", value: null }, { label: "Save webhook", cls: "go", value: true }] })],
  ["browse", "Pick files from a backup", () => browseBackup(SAMPLE_BACKUP.backup, { load: async (p) => SAMPLE_BACKUP.folders[p] || [], stopped: true }).then((paths) => paths && toast(`Would restore: ${paths.join(", ")}`))],
  ["browseRunning", "Pick files, server running", () => browseBackup(SAMPLE_BACKUP.backup, { load: async (p) => SAMPLE_BACKUP.folders[p] || [], stopped: false })],
  ["playit", "Playit settings", () => playitDialog({ runPlayit: true, playitWindow: false, playitExe: "C:\\Test\\playit.exe" }, () => toast("No program is chosen in a test"))],
];

const PROGRAMS = [
  { id: "test:server", name: "Test server", detail: "run.bat", state: "Running", running: true, input: true, stop: true, last: "Done (3.2s)!", lines: ["Starting", "Done (3.2s)!"] },
  { id: "test:script", name: "Test script", detail: "check.ps1", state: "Failed (exit code 1)", running: false, input: false, stop: false, last: "Access denied", lines: ["Access denied"] },
];

const MISSING = [
  { projectId: "a", title: "Test Library", neededBy: ["Test Mod"] },
  { projectId: "b", title: "Test Library", neededBy: ["Test Mod"], disabledFile: "library.jar" },
  { projectId: "c", title: "Test Library", neededBy: ["Test Mod"], unsure: true },
];

/** Shows a screen or strip for a few seconds, then puts things back. */
const SCREENS = [
  ["outdated", "Older service strip", () => {
    const box = document.getElementById("svcBanner");
    render(box, outdatedStrip());
    box.hidden = false;
    setTimeout(() => { box.hidden = true; }, 4000);
  }],
  ["programs", "Running programs", () => document.dispatchEvent(new CustomEvent("adit:shell-sample", { detail: PROGRAMS }))],
  ["service", "Lost the service", () => {
    const box = document.getElementById("svcBanner");
    render(box, html`${icon("alert")}<span>Lost the connection to the Adit service. Your servers are not affected. Reconnecting...</span>`);
    box.hidden = false;
    setTimeout(() => { box.hidden = true; }, 4000);
  }],
  ["boot", "Start-up screen", () => {
    bootScreen.show();
    bootScreen.service("wait", "Connecting...");
    setTimeout(() => { bootScreen.service("ok", "Connected"); bootScreen.hide(); }, 2500);
  }],
  ["bootFail", "Start-up failure", () => {
    bootScreen.show();
    bootScreen.service("wait", "Connecting...");
    setTimeout(() => bootScreen.fail("Could not reach the service: connection refused", () => { bootScreen.service("ok", "Connected"); bootScreen.hide(); }), 900);
  }],
];

const buttons = (act, list) => html`<div class="row" style="flex-wrap:wrap">${list.map(([key, label]) => html`<button class="btn sm" data-act="${act}" data-k="${key}">${label}</button>`)}</div>`;

export function developerPage(root) {
  let faults = [], armed = null, delay = 0, alive = true, clock = 0;
  const since = Date.now() - 3_590_000;
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Developer</h1><p>For testing Adit. Nothing here changes a server.</p></div><a class="btn" href="#/settings">Back to Settings</a></div>
    <section class="card"><h2>Next server start <small class="dv-armed"></small></h2><div class="body dv-faults" style="display:grid;gap:14px"></div></section>
    <section class="card"><h2>Notifications</h2><div class="body" style="display:grid;gap:14px">
      <div class="field"><span>In Adit</span>${buttons("toast", TOASTS)}</div>
      <div class="setting"><div><b>Wait 5 seconds first</b><small>Switch to another window to see the Windows notification.</small></div><label class="switch"><input type="checkbox" name="delay" aria-label="Wait 5 seconds first"><i></i></label></div>
      <div class="field"><span>Alerts from the service</span>${buttons("alert", ALERTS.map(([title, body], i) => [i, `${title.replace("Test server ", "")}${i === 1 ? ", not restarting" : ""}`]))}</div>
    </div></section>
    <section class="card"><h2>Dialogs</h2><div class="body">${buttons("dialog", DIALOGS)}</div></section>
    <section class="card"><h2>Screens</h2><div class="body">${buttons("screen", SCREENS)}</div></section>
    <section class="card"><h2>Components</h2><div class="body" style="display:grid;gap:14px;justify-items:start">
      <label class="check"><input type="checkbox"><span><b>Check box</b><small>With a line under it.</small></span></label>
      <button class="btn sm stop" type="button">${icon("trash")}Remove from Adit</button>
      <div class="row">${software({ kind: "custom", command: "run.bat" }, "Script")}${software({ kind: "custom", command: "" }, "Custom")}</div>
      <div class="field"><span>Uptime</span><b class="dv-uptime"></b></div>
      <div class="field" style="justify-self:stretch"><span>New server steps</span>${stepRail(["Preset", "Software", "World", "Customise", "Server", "Create"], ["Survival", "Paper", "Survival", "Standard", "test-server"], 2, 4)}</div>
      <div style="justify-self:stretch">${reviewSummary({ icon: "grass", title: "test-server", detail: "Paper 1.21.4", rows: [[0, "Preset", "Survival"], [1, "Software", "Paper 1.21.4"], [4, "Server", "4 GB memory, 20 players"]] })}</div>
      <div class="field" style="justify-self:stretch"><span>Dropdowns with icons</span><div class="row"><select class="input" aria-label="Test gamemode" style="width:200px">${gamemodeOptions("survival")}</select><select class="input" aria-label="Test difficulty" style="width:200px">${difficultyOptions("normal")}</select><select class="input" aria-label="Test world type" style="width:260px">${typeOptions("1.21.4", "normal")}</select></div></div>
      <div class="rl" style="justify-self:stretch">${ruleMenu()}</div>
      <div class="field" style="justify-self:stretch"><span>Console tools</span><div class="row" style="flex-wrap:wrap"><select class="input sm" aria-label="Test log" style="min-width:300px">${logOptions(LOGS, "server:latest.log")}</select><div class="cv-jump"><small class="cv-count">${problemCount({ warn: 5, err: 2 })}</small><button class="btn sm icon" type="button" aria-label="Previous">${icon("chev-u")}</button><button class="btn sm icon" type="button" aria-label="Next">${icon("chev-d")}</button></div><small class="muted">${problemCount({ warn: 1, err: 0 })} · ${problemCount({ warn: 0, err: 0 })}</small></div>
        <div class="term" style="height:auto;margin:0"><div data-problem="warn" class="hit"><span class="warn">[12:00:01] [Server thread/WARN]: Can't keep up! Is the server <mark>overloaded</mark>?</span></div><div><span>[12:00:02] [Server thread/INFO]: Steve joined the game</span></div></div></div>
      <div class="field"><span>Ctrl K, nothing typed and after typing "back"</span><div class="row" style="align-items:start;flex-wrap:wrap">${["", "back"].map((q) => html`<div class="menu cmd-menu open" style="position:static;width:340px">${commandRows(pick(SAMPLE_COMMANDS(), q, "dev-a"), 0)}</div>`)}</div></div>
      <div class="field" style="justify-self:stretch"><span>Search boxes, empty and with something typed</span><div class="row" style="flex-wrap:wrap">${searchField({ placeholder: "Search Modrinth", label: "Test search" })}${searchField({ placeholder: "Filter", label: "Test filter", sm: true, value: "latest", style: "width:200px" })}</div></div>
      <div class="set-nav" style="position:static">${sectionNav([["general", "General", "home"], ["game", "Game settings", "gamepad-2"], ["java", "Java and memory", "cpu"]], "game")}</div>
      <section class="card" style="justify-self:stretch">${cardHead("gamepad-2", "Options card", html`<small>Made-up settings</small>`)}<div class="body">
        <label class="field">${fieldLabel("flag", "Name")}<input class="input" value="test-server" aria-label="Test name"></label>
        ${switchRow("shield", "Test switch", "With an icon beside it.", html`data-test="a"`, true)}
        ${settingRow("copy", "Test action", "A row with a button.", html`<button type="button" class="btn sm">${icon("copy")}Duplicate</button>`)}
      </div></section>
    </div></section>
    <section class="card"><h2>Sleep when empty <small>On, for a server that also pauses on its own, then off.</small></h2><div class="body" style="display:grid;gap:14px">${sleepCard({ enabled: true, afterMins: 15 }, 60)}${sleepCard({ enabled: false, afterMins: 15 }, null)}
      <div class="chips"><span class="chip status" data-s="sleeping">Sleeping</span><span class="chip status" data-s="paused">Paused</span><span class="chip status" data-s="running">Online</span></div></div></section>
    <section class="card"><h2>Discord notifications <small>Made-up webhooks, one with a delivery problem. Nothing is sent.</small></h2><div class="body">${discordCard(SAMPLE_DISCORD)}</div></section>
    <section class="card"><h2>Game rules <small>Made-up values, then a stopped server.</small></h2><div class="body" style="display:grid;gap:14px">${gameRulesCard(SAMPLE_RULES)}${gameRulesCard(null, "Start the server to change its game rules.")}</div></section>
    <section class="card"><h2>Player history <small>Made-up players.</small></h2><div class="body" style="display:grid;gap:14px">${historyView(sampleHistory())}${historyView({ since: 0, minutes: Array(168).fill(0), players: [] })}</div></section>
    <section class="card"><h2>Banners <small>Their buttons do nothing here.</small></h2><div class="body" style="display:grid;gap:10px">${BANNERS.map((s) => banners(s))}${softwareUpdateBanner("Paper", true)}${softwareUpdateBanner("Paper", false)}${MISSING.map((m) => missingBanner(m, false))}</div></section>
  </div>`);

  function draw() {
    const groups = [...new Set(faults.map((f) => f.group))];
    const chosen = faults.find((f) => f.id === armed);
    page.querySelector(".dv-armed").textContent = chosen ? `Waiting: ${chosen.label}` : "Starts normally";
    render(page.querySelector(".dv-faults"), html`
      <p class="muted" style="margin:0">Pick one, then start any server. It is used once. The server is not run and fix buttons change nothing. If it restarts after a crash, that restart is real.</p>
      ${groups.map((g) => html`<div class="field"><span>${g}</span><div class="row" style="flex-wrap:wrap">${faults.filter((f) => f.group === g).map((f) => html`<button class="btn sm ${f.id === armed ? "go" : ""}" aria-pressed="${f.id === armed}" data-act="arm" data-k="${f.id}">${f.label}</button>`)}</div></div>`)}`);
  }
  async function load() {
    await attempt(async () => {
      const got = await invoke("dev_faults");
      faults = got.faults;
      armed = got.armed;
    });
    if (alive) draw();
  }

  async function open() {
    // drawn first, so the warning dims the page it is guarding
    root.appendChild(page);
    const count = () => roll(page.querySelector(".dv-uptime"), uptime(since));
    count();
    clock = setInterval(count, 1000);
    load();
    if (agreed) return;
    agreed = !!(await modal({
      title: "For developers only",
      body: html`<p>These tools are for testing Adit. Touching things here may break the application.</p>`,
      buttons: [{ label: "Go back", value: false }, { label: "I understand", cls: "go", value: true }],
    }));
    if (alive && !agreed) location.hash = "#/settings";
  }

  page.addEventListener("change", (e) => { if (e.target.name === "delay") delay = e.target.checked ? 5 : 0; });
  actions(page, {
    // picking the armed one again clears it
    arm: async (t) => {
      const next = armed === t.dataset.k ? null : t.dataset.k;
      if (await attempt(() => invoke("dev_arm", { fault: next || "" }))) {
        armed = next;
        draw();
      }
    },
    toast: (t) => TOASTS.find((x) => x[0] === t.dataset.k)[2](),
    alert: (t) => {
      const [title, body] = ALERTS[+t.dataset.k];
      attempt(() => invoke("dev_alert", { title, body, delay }));
    },
    dialog: (t) => DIALOGS.find((x) => x[0] === t.dataset.k)[2](),
    screen: (t) => SCREENS.find((x) => x[0] === t.dataset.k)[2](),
  });
  open();
  return { destroy() { alive = false; clearInterval(clock); } };
}
