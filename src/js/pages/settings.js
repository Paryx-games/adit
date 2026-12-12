import { html, icon, el, render, actions, state, invoke, attempt, confirm, dialog, modal, popup, toast, optimistic, gb, openUrl, duration, announce, SERVER_TABS, releaseNotes, installUpdate, offerUpdate, actionsForLinks } from "../core.js";
import { THEMES, themePref, setTheme } from "../theme.js";
import { reveal, enterBlocks } from "../motion.js";
import { discordCard, webhookForm, routeLabel } from "../discord.js";
import { mark } from "../settings-ui.js";

const SECTIONS = [["appearance", "Appearance", "sun"], ["servers", "Servers", "grid"], ["service", "Background service", "server"], ["updates", "Updates and about", "download"], ["integrations", "Integrations", "box"], ["developer", "Developer", "term"]];
let lastSection = "appearance";

export function settingsPage(root) {
  let javas = null, alive = true, installing = 0, keyed = null, saving = false, checking = false;
  let copyDir = state.settings.backupCopyDir;
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Settings</h1></div></div>
    <div class="set-layout">
      <nav class="set-nav" aria-label="Settings sections"></nav>
      <div class="set-pages">
        <div class="set-sec" data-sec="appearance"><section class="card"><h2>Appearance</h2><div class="body themes"></div></section></div>
        <div class="set-sec" data-sec="servers" hidden>
          <section class="card"><h2>Servers</h2><div class="body form st-form"></div></section>
          <section class="card"><h2>Java runtimes <button class="btn sm" data-act="rescan">${icon("redo")}Rescan</button></h2><ul class="rows st-java"></ul>
            <div class="body row st-get" style="padding-top:0"></div></section>
        </div>
        <div class="set-sec" data-sec="service" hidden>
          <section class="card"><h2>Background service</h2><div class="body form st-svc"></div></section>
          <section class="card"><h2>Logs</h2><div class="body form st-logs"></div></section>
        </div>
        <div class="set-sec" data-sec="updates" hidden>
          <section class="card"><h2>Updates</h2><div class="body st-upd"></div></section>
          <section class="card"><h2>About</h2><div class="body"><div class="setting"><div><b>Adit ${state.system.version}</b><small class="selectable">${state.system.dataDir}</small></div><button class="btn sm" data-act="data">${icon("folder")}Open data folder</button></div></div></section>
        </div>
        <div class="set-sec" data-sec="integrations" hidden><section class="card"><h2>Discord</h2><div class="body st-dc"></div></section><section class="card"><h2>CurseForge</h2><div class="body form st-cf"></div></section></div>
      </div>
    </div>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);

  function sections() {
    render(q(".set-nav"), html`${SECTIONS.map(([k, label, ic]) => html`<button class="set-link ${k === lastSection ? "on" : ""}" data-act="sec" data-sec="${k}" ${k === lastSection ? html`aria-current="page"` : ""}>${mark(ic)}<span class="lbl">${label}</span></button>`)}`);
    page.querySelectorAll(".set-sec").forEach((x) => { x.hidden = x.dataset.sec !== lastSection; });
  }

  function themes() {
    render(q(".themes"), html`${THEMES.map((t) => html`<button class="pick" data-act="theme" data-id="${t.id}" aria-pressed="${t.id === themePref()}"><span class="sw">${t.sw.map((c) => html`<i style="background:${c}"></i>`)}</span><b>${t.label}</b></button>`)}`);
  }
  function form() {
    const s = state.settings, max = state.system.memoryMb || 16384;
    render(q(".st-form"), html`
      <label class="field wide"><span>Default memory for new servers: <b class="st-mem">${gb(s.defaultMemoryMb)} GB</b></span><input type="range" name="mem" min="1024" max="${max - (max % 512)}" step="512" value="${s.defaultMemoryMb}"></label>
      <div class="field wide"><span>Folder for new servers</span><div class="row"><input class="input grow" name="dir" value="${s.serversDir}" placeholder="${state.system.serversDir}" style="width:auto" aria-label="Folder for new servers"><button class="btn" data-act="browse">${icon("folder")}Browse</button></div><small>Existing servers stay where they are.</small></div>
      <label class="field wide"><span>Open servers on</span><select class="input" name="serverTab" aria-label="Open servers on">${SERVER_TABS.map(([k, label]) => html`<option value="${k}" ${k === s.serverTab ? "selected" : ""}>${label}</option>`)}</select><small>The first time you open a server after starting Adit. After that it opens where you left it.</small></label>
      <div class="setting wide"><div><b>Always confirm stop and restart</b><small>Otherwise Adit only asks while players are online.</small></div><label class="switch"><input type="checkbox" name="confirm" aria-label="Always confirm stop and restart" ${s.confirmStop ? "checked" : ""}><i></i></label></div>
      ${toggle("copyBackups", "Copy backups to a second folder", "A folder that syncs online keeps them safe if this computer fails. Only new backups are copied.", !!copyDir)}
      ${copyDir ? html`<div class="setting wide" data-mk="copy-dir"><div><b>Copies go to</b><small class="selectable">${copyDir}</small></div><button class="btn sm" data-act="copyDir">${icon("folder")}Change</button></div>` : ""}`);
  }
  async function save() {
    const v = (n) => q(`[name="${n}"]`);
    const settings = {
      ...state.settings,
      defaultMemoryMb: +v("mem").value,
      serversDir: v("dir").value,
      confirmStop: v("confirm").checked,
      serverTab: v("serverTab").value,
      backupCopyDir: copyDir,
      keepRunning: v("keepRunning").checked,
      startAtLogin: v("startAtLogin").checked,
      restoreAfterCrash: v("restoreAfterCrash").checked,
      checkUpdates: v("checkUpdates").checked,
      logFileMb: +v("logFileMb").value,
      logFiles: +v("logFiles").value,
      serverLogMb: +v("serverLogMb").value,
    };
    if (await attempt(() => invoke("save_settings", { settings }), "Settings saved")) {
      state.settings = settings;
      state.system = await invoke("system_info");
      // signing in forces the service to stay, and the service says what it really kept
      if (settings.startAtLogin) state.settings.keepRunning = true;
    }
    copyDir = state.settings.backupCopyDir;
    if (alive) { form(); service(); logs(); updates(); }
  }
  async function copyBackups(on) {
    copyDir = on ? state.system.cloudDir || (await dialog.open({ directory: true })) || "" : "";
    form();
    save();
  }
  const toggle = (name, label, help, on, disabled = false) => html`<div class="setting wide"><div><b>${label}</b><small>${help}</small></div><label class="switch"><input type="checkbox" name="${name}" aria-label="${label}" ${on ? "checked" : ""} ${disabled ? "disabled" : ""}><i></i></label></div>`;
  function service() {
    const s = state.settings, y = state.system;
    render(q(".st-svc"), html`
      ${y.pid ? html`<p class="wide muted selectable">The service has been running for ${duration(y.startedAt)} (process ${y.pid}).</p>` : ""}
      ${toggle("keepRunning", "Keep servers running when the window closes", "Servers, schedules and backups carry on after you close the window.", s.keepRunning, s.startAtLogin)}
      ${toggle("startAtLogin", "Start Adit in the tray when I sign in to Windows", "Starts without a window, so schedules and auto-start servers run.", s.startAtLogin)}
      ${toggle("restoreAfterCrash", "Start servers again if Adit stopped unexpectedly", "After a crash or power loss, servers that were running start again.", s.restoreAfterCrash)}`);
  }
  function logs() {
    const s = state.settings;
    render(q(".st-logs"), html`
      <label class="field"><span>Start a new console log at (MB)</span><input class="input" type="number" name="logFileMb" min="0" max="1024" value="${s.logFileMb}"></label>
      <label class="field"><span>Console logs kept per server</span><input class="input" type="number" name="logFiles" min="1" max="100" value="${s.logFiles}"></label>
      <label class="field wide"><span>Limit for a server's own logs folder (MB)</span><input class="input" type="number" name="serverLogMb" min="0" max="100000" value="${s.serverLogMb}"><small>0 means no limit.</small></label>`);
  }
  function updates() {
    const u = state.update;
    render(q(".st-upd"), html`
      <div class="setting"><div><b>Adit ${state.system.version}</b><small>${u ? (u.newer ? `Version ${u.latest} is available.` : "You are on the latest version.") : "Not checked yet."}</small></div>
        <button class="btn sm" data-act="checkUpdate" ${checking ? "disabled" : ""}>${icon("redo")}${checking ? "Checking..." : "Check for updates"}</button></div>
      ${u?.newer ? html`<div class="update-box"><b>What is new in ${u.latest}</b>${releaseNotes(u)}
        <div class="row"><button class="btn go" data-act="installUpdate">${icon("download")}Install and restart</button><button class="btn" data-act="viewUpdate">${icon("external")}View release</button></div>
        <small class="muted">Installing stops your servers cleanly first. The installer is checked against the checksum published with the release.</small></div>` : ""}
      ${toggle("checkUpdates", "Check for updates when Adit opens", "Asks GitHub for the newest release. Nothing is installed without you pressing the button.", state.settings.checkUpdates)}`);
  }
  function java() {
    render(q(".st-java"), !javas ? html`<li class="muted">Looking for Java...</li>` : javas.length
      ? html`${javas.map((j) => html`<li data-mk="${j.path}"><div class="grow"><b>Java ${j.version}${j.managed ? html`<span class="tag">Downloaded by Adit</span>` : ""}</b><small class="selectable">${j.path}</small></div></li>`)}`
      : html`<li class="muted">No Java found. Adit downloads it when a server needs it.</li>`);
    render(q(".st-get"), html`<span class="muted">Download Temurin:</span>${[8, 17, 21, 25].map((v) => html`<button class="btn sm" data-act="get" data-v="${v}" ${installing || javas?.some((j) => j.major === v) ? "disabled" : ""}>${installing === v ? "Downloading..." : `Java ${v}`}</button>`)}`);
  }
  function curseforge() {
    render(q(".st-cf"), html`
      <div class="field wide"><span>API key${keyed ? html`<span class="tag">Added</span>` : ""}</span>
        <div class="row"><input class="input grow" type="password" name="cfkey" autocomplete="off" spellcheck="false" placeholder="${keyed ? "Paste a new key to replace it" : "Paste your key"}" style="width:auto" aria-label="CurseForge API key">
          <button class="btn go" data-act="cfSave" ${saving ? "disabled" : ""}>${saving ? "Checking..." : "Save key"}</button>
          ${keyed ? html`<button class="btn" data-act="cfRemove">Remove</button>` : ""}</div>
        <small>Needed to browse, install and recognise CurseForge mods and plugins. Stored on this computer and sent only to CurseForge.</small></div>
      <div class="wide"><button class="btn sm" data-act="cfConsole">${icon("external")}Get a key from CurseForge</button></div>`);
  }
  async function setKey(key, done) {
    saving = true;
    curseforge();
    if (await attempt(() => invoke("curseforge_set_key", { key }), done)) {
      keyed = !!key;
      const box = q('[name="cfkey"]');
      if (box) box.value = "";
    }
    saving = false;
    if (alive) curseforge();
  }
  // Discord: the links never come back from the service, only names and choices
  let dc = null, dcError = "";
  const dcBusy = new Set();
  function discord() {
    const box = q(".st-dc");
    if (!box) return;
    if (!dc) return render(box, html`<p class="muted">${dcError || "Loading..."}</p>`);
    render(box, discordCard(dc, dcBusy));
  }
  const choices = (v) => ({ enabled: v.enabled, events: v.events, webhooks: v.webhooks.map(({ id, name, enabled, events }) => ({ id, name, enabled, events })) });
  async function saveDiscord(next) {
    const before = dc;
    let got;
    await optimistic({
      apply: () => { dc = next; discord(); },
      request: async () => { got = await invoke("discord_save", { choices: choices(next) }); },
      verify: () => JSON.stringify(choices(got)) === JSON.stringify(choices(next)),
      undo: () => { dc = got || before; discord(); },
      failure: "Discord settings were not saved",
    });
    if (got && alive) { dc = got; discord(); }
  }
  async function editWebhook(w) {
    let sent = false;
    const result = await modal({
      title: w ? `Change ${w.name}` : "Add webhook",
      body: webhookForm(w),
      buttons: [{ label: "Cancel", value: null }, { label: w ? "Save" : "Save webhook", cls: "go", value: (d) => ({ name: d.querySelector('[name="dcName"]').value.trim(), webhook: d.querySelector('[name="dcUrl"]').value.trim() }) }],
      setup(node) {
        const said = node.querySelector(".dc-said"), btn = node.querySelector("[data-dc-try]");
        btn.onclick = async () => {
          const webhook = node.querySelector('[name="dcUrl"]').value.trim();
          if (!webhook && !w) { said.textContent = "Paste the webhook link first."; return; }
          btn.disabled = true;
          said.textContent = "Sending...";
          try {
            await invoke("discord_test", { hookId: w?.id ?? null, webhook: webhook || null });
            said.textContent = "Sent. Check the channel.";
            sent = true;
          } catch (e) {
            said.textContent = String(e);
          }
          btn.disabled = false;
        };
        node.querySelector('[name="dcName"]').focus();
      },
    });
    if (!result) return;
    if (!result.name) return toast("Give the webhook a name", true);
    const got = await attempt(() => invoke("discord_put", { hookId: w?.id ?? null, name: result.name, webhook: result.webhook || null }), w ? "Webhook saved" : sent ? "Webhook added" : "Webhook added. Send a test to check it");
    if (got && alive) { dc = got; discord(); }
  }
  async function loadDiscord() {
    try { dc = await invoke("discord_get"); } catch (e) { dcError = String(e); }
    if (alive) discord();
  }

  async function load(refresh) {
    javas = null;
    java();
    await attempt(async () => (javas = await invoke("java_list", { refresh })));
    javas ||= [];
    if (alive) java();
  }

  page.addEventListener("input", (e) => { if (e.target.name === "mem") q(".st-mem").textContent = `${gb(+e.target.value)} GB`; });
  page.addEventListener("change", (e) => {
    const d = e.target.dataset;
    if (dc && (d.dc || d.dcHook || d.dcEv)) {
      const next = structuredClone(dc), on = e.target.checked;
      if (d.dc) next.enabled = on;
      else if (d.dcHook) next.webhooks.find((w) => w.id === d.dcHook).enabled = on;
      else next.events[d.dcEv] = on;
      saveDiscord(next);
      return;
    }
    if (e.target.name === "copyBackups") copyBackups(e.target.checked);
    else if (e.target.name && e.target.name !== "cfkey") save();
  });
  page.addEventListener("keydown", (e) => { if (e.key === "Enter" && e.target.name === "cfkey" && e.target.value.trim()) setKey(e.target.value, "CurseForge key saved"); });
  actionsForLinks(q(".st-upd"));
  actions(page, {
    sec: (t) => {
      // a page of its own, which warns before it shows anything
      if (t.dataset.sec === "developer") {
        location.hash = "#/developer";
        return;
      }
      if (lastSection === t.dataset.sec) return;
      lastSection = t.dataset.sec;
      sections();
      enterBlocks(page.querySelector(`.set-sec[data-sec="${lastSection}"]`), ".card, .setting, .pick, li");
    },
    theme: (t) => reveal(() => { setTheme(t.dataset.id); themes(); }),
    browse: async () => {
      const path = await dialog.open({ directory: true });
      if (path) { q('[name="dir"]').value = path; save(); }
    },
    copyDir: async () => {
      const path = await dialog.open({ directory: true });
      if (path) { copyDir = path; save(); }
    },
    rescan: () => load(true),
    cfSave: () => { const key = q('[name="cfkey"]').value.trim(); if (key) setKey(key, "CurseForge key saved"); },
    cfRemove: () => setKey("", "CurseForge key removed"),
    cfConsole: () => openUrl("https://console.curseforge.com/"),
    dcAdd: () => editWebhook(null),
    dcTest: async (t) => {
      const id = t.dataset.id;
      dcBusy.add(id);
      discord();
      const ok = await attempt(() => invoke("discord_test", { hookId: id, webhook: null }), "Test sent. Check the channel");
      dcBusy.delete(id);
      // a failure is also kept against the webhook, so the list shows it
      if (alive) ok ? discord() : loadDiscord();
    },
    dcMore: (t) => {
      const w = dc?.webhooks.find((x) => x.id === t.dataset.id);
      if (!w) return;
      popup(t, [
        { label: "Rename or replace link", run: () => editWebhook(w) },
        { label: "Remove", danger: true, run: async () => {
          if (!(await confirm("Remove webhook", `Adit stops posting to "${w.name}". The webhook itself stays in Discord.`, "Remove", true))) return;
          const got = await attempt(() => invoke("discord_remove", { hookId: w.id }), "Webhook removed");
          if (got && alive) { dc = got; discord(); }
        } },
      ]);
    },
    dcRoute: (t) => {
      const key = t.dataset.k;
      // one tick per webhook, kept open so several can be changed
      popup(t, dc.webhooks.map((w) => ({
        label: w.name,
        checked: w.events.includes(key),
        run: (on) => {
          const next = structuredClone(dc);
          const hook = next.webhooks.find((x) => x.id === w.id);
          hook.events = on ? [...new Set([...hook.events, key])] : hook.events.filter((k) => k !== key);
          if (on) next.events[key] = true;
          saveDiscord(next).then(() => {
            const b = page.querySelector(`[data-act="dcRoute"][data-k="${key}"]`);
            if (b) b.firstChild.textContent = routeLabel(dc, key);
          });
        },
      })), { cls: "dc-route" });
    },
    get: async (t) => {
      installing = +t.dataset.v;
      java();
      await attempt(() => invoke("java_install", { major: installing }), `Java ${installing} installed`);
      installing = 0;
      if (alive) load(false);
    },
    data: () => attempt(() => invoke("reveal", { id: null, what: "data", path: "" })),
    checkUpdate: async () => {
      checking = true;
      updates();
      await attempt(async () => { state.update = await invoke("update_check"); });
      checking = false;
      if (alive) { updates(); announce(state.update?.newer ? `Version ${state.update.latest} is available` : "You are on the latest version"); }
      offerUpdate();
    },
    viewUpdate: () => state.update?.url?.startsWith("https://github.com/") && openUrl(state.update.url),
    installUpdate: async () => {
      const u = state.update;
      if (!u?.newer) return;
      if (!(await confirm("Install update", `Adit ${u.latest} will download, then Adit stops your servers, closes, installs and reopens. Players are disconnected.`, "Install and restart"))) return;
      await installUpdate(u.latest);
    },
  });
  sections();
  themes();
  form();
  service();
  logs();
  updates();
  curseforge();
  loadDiscord();
  invoke("curseforge_has_key").then((v) => { keyed = v; if (alive) curseforge(); }).catch(() => {});
  load(false);
  return { theme: themes, destroy() { alive = false; } };
}
