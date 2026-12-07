import { motdEditor } from "../motd.js";
import { html, icon, el, render, actions, server, state, invoke, attempt, confirm, ask, modal, dialog, toast, gb, iconPicker, pickPicture, refreshIcon, banners, bannerActions, powerActions, logo } from "../core.js";

// settings shown with friendly controls; anything else is in the full list below
const FIELDS = [
  ["server-port", "Port", "number"],
  ["max-players", "Player slots", "number"],
  ["gamemode", "Default gamemode", ["survival", "creative", "adventure", "spectator"]],
  ["difficulty", "Difficulty", ["peaceful", "easy", "normal", "hard"]],
  ["view-distance", "View distance", "number", "Chunks sent to players"],
  ["simulation-distance", "Simulation distance", "number", "Chunks that keep ticking"],
  ["spawn-protection", "Spawn protection", "number", "Radius only operators can edit"],
  ["level-name", "World folder", "text"],
  ["level-seed", "World seed", "text", "Only used when a world is generated"],
  ["online-mode", "Verify accounts with Mojang", "bool", "Turning this off lets anyone use any name"],
  ["pvp", "Player versus player", "bool"],
  ["hardcore", "Hardcore", "bool"],
  ["allow-flight", "Allow flight", "bool"],
  ["enable-command-block", "Command blocks", "bool"],
  ["white-list", "Whitelist", "bool"],
];
const ALWAYS = ["server-port", "max-players", "gamemode", "difficulty", "online-mode", "white-list"];
const AIKAR = "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 -XX:+UnlockExperimentalVMOptions -XX:+DisableExplicitGC -XX:+AlwaysPreTouch -XX:G1NewSizePercent=30 -XX:G1MaxNewSizePercent=40 -XX:G1HeapRegionSize=8M -XX:G1ReservePercent=20 -XX:G1HeapWastePercent=5 -XX:G1MixedGCCountTarget=4 -XX:InitiatingHeapOccupancyPercent=15 -XX:G1MixedGCLiveThresholdPercent=90 -XX:G1RSetUpdatingPauseTimePercent=5 -XX:SurvivorRatio=32 -XX:+PerfDisableSharedMem -XX:MaxTenuringThreshold=1";

export function optionsPage(root, id) {
  let props = {}, javas = [], versions = null, alive = true;
  const changedProps = {}, changedServer = {}, changedRec = {}, changedUpnp = {}, changedSync = {};
  const s0 = server(id);
  const page = el(html`<div style="display:contents">
    <div class="ob-banners" style="display:contents"></div>
    <div class="head"><div class="grow"><h1 class="title">Options</h1><p class="ob-sub"></p></div></div>
    <div class="ob-body" style="display:contents"><div class="nothing">Loading...</div></div>
    <div class="savebar" hidden><span class="grow ob-note"></span><button class="btn sm" data-act="reset">Discard</button><button class="btn sm go" data-act="save">${icon("save")}Save changes</button></div>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);
  const dirty = () => Object.keys(changedProps).length + Object.keys(changedServer).length + Object.keys(changedRec).length + Object.keys(changedUpnp).length + Object.keys(changedSync).length > 0;

  function bar() {
    q(".savebar").hidden = !dirty();
    q(".ob-note").textContent = server(id).status === "stopped" ? "You have unsaved changes." : "Unsaved changes. They apply after a restart.";
  }

  function field([key, label, type, help, wide]) {
    const v = props[key] ?? "";
    if (type === "bool")
      return html`<div class="setting"><div><b>${label}</b>${help ? html`<small>${help}</small>` : ""}</div><label class="switch"><input type="checkbox" data-prop="${key}" aria-label="${label}" ${v === "true" ? "checked" : ""}><i></i></label></div>`;
    const control = Array.isArray(type)
      ? html`<select class="input" data-prop="${key}">${(v && !type.includes(v) ? [v, ...type] : type).map((o) => html`<option ${o === v ? "selected" : ""}>${o}</option>`)}</select>`
      : html`<input class="input" type="${type}" data-prop="${key}" value="${v}">`;
    return html`<label class="field ${wide ? "wide" : ""}"><span>${label}</span>${control}${help ? html`<small>${help}</small>` : ""}</label>`;
  }

  function body() {
    const s = server(id);
    const shown = FIELDS.filter((f) => f[0] in props || ALWAYS.includes(f[0]));
    const maxMb = state.system.memoryMb || 16384;
    render(q(".ob-body"), html`
      <section class="card"><h2>General</h2><div class="body form">
        <label class="field"><span>Name</span><input class="input" data-key="name" value="${s.name}" maxlength="40"></label>
        <div class="setting wide"><div><b>Use my own public address</b><small>Normally the address on the Overview is the playit one, and Adit keeps it up to date. Turn this on only if you use port forwarding or your own domain.</small></div><label class="switch"><input type="checkbox" data-key="publicCustom" aria-label="Use my own public address" ${s.publicCustom ? "checked" : ""}><i></i></label></div>
        <label class="field wide"><span>Public address</span><input class="input" data-key="publicAddress" value="${s.publicAddress}" placeholder="play.example.net" ${s.publicCustom ? "" : "disabled"}><small>Shown on the Overview for sharing.</small></label>
        <div class="field wide"><span>Icon</span>${iconPicker(s.icon, { sid: id })}</div>
        <div class="wide">
          ${[["autoStart", "Start with the service", "Starts this server whenever the Adit service starts, which is when you sign in if that is switched on in Settings."], ["monitoring", "Live monitoring", "TPS and player locations over RCON, protected by a random password. Applies on the next start."]].map(([k, l, h]) => html`<div class="setting"><div><b>${l}</b><small>${h}</small></div><label class="switch"><input type="checkbox" data-key="${k}" aria-label="${l}" ${s[k] ? "checked" : ""}><i></i></label></div>`)}
        </div></div></section>

      <section class="card"><h2>Message of the day <button class="btn sm" data-act="uploadIcon">${icon("upload")}Upload server icon</button></h2><div class="body ob-motd"></div></section>

      ${s.origin ? html`<section class="card"><h2>Original folder <span class="chip">${icon("folder")}Imported from this PC</span></h2><div class="body form">
        <p class="muted wide">Adit runs its own copy of this server. The folder it was imported from, <b class="mono">${s.origin.path}</b>, is left alone unless you sync. A sync only adds or replaces newer files and never deletes anything.</p>
        <div class="setting wide"><div><b>Copy changes back after the server stops</b><small>Runs after a clean stop, not after a crash, so a damaged world is not copied over the original.</small></div><label class="switch"><input type="checkbox" data-sync="pushOnStop" aria-label="Copy changes back after the server stops" ${s.origin.sync.pushOnStop ? "checked" : ""}><i></i></label></div>
        <div class="setting wide"><div><b>Pick up changes before the server starts</b><small>Copies files that are newer in the original folder, for example after editing it by hand. Stop anything running there first.</small></div><label class="switch"><input type="checkbox" data-sync="pullOnStart" aria-label="Pick up changes before the server starts" ${s.origin.sync.pullOnStart ? "checked" : ""}><i></i></label></div>
        <div class="row wide"><button class="btn" data-act="syncPull" ${s.status !== "stopped" || s.task ? "disabled" : ""}>${icon("download")}Update from original</button><button class="btn" data-act="syncPush" ${s.status !== "stopped" || s.task ? "disabled" : ""}>${icon("upload")}Copy to original</button></div>
        <p class="muted wide" role="status">${s.origin.lastResult ? html`${s.origin.lastResult}${s.origin.lastSync ? html` · ${new Date(s.origin.lastSync).toLocaleString()}` : ""}` : "Not synced yet."}</p>
      </div></section>` : ""}

      <section class="card"><h2>Crash recovery</h2><div class="body form">
        <div class="setting wide"><div><b>Restart after a crash</b><small>Starts the server again when it stops without being asked to. Stopping it yourself never restarts it.</small></div><label class="switch"><input type="checkbox" data-rec="enabled" aria-label="Restart after a crash" ${s.recovery.enabled ? "checked" : ""}><i></i></label></div>
        <label class="field"><span>Wait before restarting (seconds)</span><input class="input" type="number" min="1" max="3600" data-rec="delaySecs" value="${s.recovery.delaySecs}"></label>
        <label class="field"><span>Give up after this many restarts</span><input class="input" type="number" min="1" max="50" data-rec="maxRestarts" value="${s.recovery.maxRestarts}"></label>
        <label class="field"><span>Counted within (minutes)</span><input class="input" type="number" min="1" max="1440" data-rec="windowMins" value="${s.recovery.windowMins}"><small>A server that keeps crashing is left stopped, with the reason in its console.</small></label>
        <div class="setting wide"><div><b>Wait longer after each crash</b><small>Doubles the wait every time, up to 15 minutes.</small></div><label class="switch"><input type="checkbox" data-rec="backoff" aria-label="Wait longer after each crash" ${s.recovery.backoff ? "checked" : ""}><i></i></label></div>
        <div class="setting wide"><div><b>Also restart after a clean exit</b><small>For a server that shuts itself down without being asked, for example from a plugin.</small></div><label class="switch"><input type="checkbox" data-rec="onCleanExit" aria-label="Also restart after a clean exit" ${s.recovery.onCleanExit ? "checked" : ""}><i></i></label></div>
      </div></section>

      <section class="card"><h2>Schedules <button class="btn sm" data-act="addSchedule">${icon("plus")}Add</button></h2>
        <ul class="rows ob-sched"></ul>
        <div class="body muted">Times are in this computer's time zone. Schedules run while the Adit service runs, so keep it running in the background (Settings) for them to work with the window closed.</div></section>

      <section class="card"><h2>Public access</h2><div class="body"><div class="setting"><div><b>Let friends join from outside your network</b><small>Port forwarding and UPnP, playit.gg, and a custom domain are set up on this server's Public access tab.</small></div><a class="btn sm" href="#/server/${id}/access" style="text-decoration:none">${icon("globe")}Open Public access</a></div></div></section>

      <section class="card"><h2>Java and memory</h2><div class="body form">
        <label class="field wide"><span>Memory: <b class="ob-mem">${gb(s.memoryMb)} GB</b></span><input type="range" data-key="memoryMb" min="512" max="${maxMb - (maxMb % 512)}" step="512" value="${s.memoryMb}"><small>This computer has ${gb(maxMb)} GB. Leave a few GB for the system.</small></label>
        <label class="field wide"><span>Java runtime</span><div class="row"><select class="input grow" data-key="javaPath" style="width:auto">
          <option value="">Automatic (Java ${s.javaMajor}, downloaded if missing)</option>
          ${javas.map((j) => html`<option value="${j.path}" ${j.path === s.javaPath ? "selected" : ""}>Java ${j.version} - ${j.path}</option>`)}
          ${s.javaPath && !javas.some((j) => j.path === s.javaPath) ? html`<option value="${s.javaPath}" selected>${s.javaPath}</option>` : ""}
        </select><button class="btn sm" data-act="browseJava">Browse</button></div></label>
        <label class="field"><span>Required Java version</span><input class="input" type="number" min="8" max="99" data-key="javaMajor" value="${s.javaMajor}"></label>
        ${s.imported ? html`<label class="field"><span>Server jar</span><input class="input" data-key="jar" value="${s.jar}"></label>` : html`<div></div>`}
        <label class="field wide"><span>Extra JVM arguments</span><textarea class="input mono" rows="3" data-key="jvmArgs" spellcheck="false">${s.jvmArgs}</textarea><small><a class="link" data-act="aikar">Use Aikar's flags</a>, a common garbage collector tuning for Minecraft.</small></label>
      </div></section>

      <section class="card"><h2>Game settings <small>server.properties</small></h2><div class="body">
        <div class="form">${shown.filter((f) => f[2] !== "bool").map(field)}</div>
        <div style="margin-top:12px">${shown.filter((f) => f[2] === "bool").map(field)}</div>
      </div></section>

      <section class="card"><h2>All properties <button class="btn sm" data-act="toggleAll">Show</button></h2><div class="body ob-all" hidden></div></section>
      <div style="display:none"></div>

      ${s.kind !== "custom" ? html`<section class="card"><h2>Software <small>${logo(s.kind)}${s.kindLabel} ${s.mcVersion}${s.build ? ` · build ${s.build}` : ""}</small></h2><div class="body">
        <p class="muted" style="margin-bottom:10px">Changing version backs the server up first. Going back to an older version can corrupt a world.</p>
        <div class="row"><select class="input ob-version" style="width:220px" aria-label="Version"><option>Loading versions...</option></select>
        <button class="btn" data-act="version" disabled>${icon("download")}Install version</button></div></div></section>` : ""}

      ${s.origin ? "" : html`<section class="card"><h2>Server folder</h2><div class="body">
        <div class="setting"><div><b class="selectable">${s.dir}</b><small>The server's files. Adit's own settings and backups stay in Adit's data folder.</small></div>
        <div class="row"><button class="btn sm" data-act="openDir">${icon("folder")}Open</button><button class="btn sm" data-act="moveDir" ${s.status !== "stopped" ? "disabled" : ""}>Move...</button></div></div></div></section>`}

      ${s.command ? "" : html`<section class="card"><h2>Copy</h2><div class="body">
        <div class="setting"><div><b>Duplicate this server</b><small>Makes a second server with the same world, add-ons and settings, for example to try an update.</small></div>
        <button class="btn sm" data-act="duplicate" ${s.status !== "stopped" || s.task || !s.installed ? "disabled" : ""}>${icon("copy")}Duplicate</button></div></div></section>`}

      <section class="card danger-zone"><h2>Danger zone</h2><div class="body">
        <div class="setting"><div><b>Force kill</b><small>Ends a frozen server without saving.</small></div><button class="btn sm stop" data-act="kill" data-id="${id}" ${s.status === "stopped" ? "disabled" : ""}>Force kill</button></div>
        <div class="setting"><div><b>Remove server</b><small>${s.origin ? "Removes this server from Adit. The original folder it was imported from is never touched." : s.imported ? "Takes it out of Adit. You choose whether the files stay." : "Deletes this server. Files go to the Recycle Bin."}</small></div><button class="btn sm danger" data-act="delete" ${s.status !== "stopped" ? "disabled" : ""}>${icon("trash")}Remove</button></div>
      </div></section>`);
    loadVersions();
    schedules();
    motdCard();
  }

  /* ---------- message of the day ---------- */

  let rot = null;
  const UNITS = [["minutes", 1], ["hours", 60], ["days", 1440]];
  function motdCard() {
    const box = q(".ob-motd");
    if (!box) return;
    rot ||= structuredClone(server(id).motdRotation || { enabled: false, intervalMin: 60, entries: [], anchor: 0 });
    if (!rot.intervalMin) rot.intervalMin = 60;
    const unit = [...UNITS].reverse().find(([, m]) => rot.intervalMin % m === 0) || UNITS[0];
    const touch = () => {
      const saved = server(id).motdRotation;
      const clean = { ...rot, entries: rot.entries.filter((e) => e.trim()) };
      JSON.stringify({ ...clean, anchor: 0 }) === JSON.stringify({ ...saved, anchor: 0 }) ? delete changedServer.motdRotation : (changedServer.motdRotation = clean);
      bar();
    };
    render(box, html`
      <div class="mo-one"></div>
      <div class="setting" style="margin-top:12px"><div><b>Rotate between several messages</b><small>Each message is used for a while, then the next one.</small></div>
        <label class="switch"><input type="checkbox" data-mrot="enabled" aria-label="Rotate between several messages" ${rot.enabled ? "checked" : ""}><i></i></label></div>
      <div class="mo-rot" ${rot.enabled ? "" : "hidden"}>
        <div class="row" style="margin:12px 0"><span>Change every</span> <input class="input sm" type="number" min="1" style="width:84px" data-mrot="amount" value="${rot.intervalMin / unit[1]}" aria-label="Interval">
          <select class="input sm" style="width:110px" data-mrot="unit" aria-label="Unit">${UNITS.map(([n, m]) => html`<option value="${m}" ${m === unit[1] ? "selected" : ""}>${n}</option>`)}</select></div>
        <div class="mo-list"></div>
        <div class="row" style="margin-top:10px"><button class="btn sm" data-act="motdAdd">${icon("plus")}Add a message</button></div>
        <p class="muted" style="margin-top:10px">Minecraft only reads the message when the server starts. Adit puts the right one in place before every start, so a restart schedule keeps it fresh.</p>
      </div>`);
    const look = { name: server(id).name, iconName: server(id).icon, sid: id, max: props["max-players"] || 20 };
    const main = motdEditor({ value: props.motd ?? "", prop: "motd", ...look });
    q(".mo-one").appendChild(main);
    q(".mo-one").hidden = rot.enabled;
    const list = q(".mo-list");
    if (rot.enabled) {
      if (rot.entries.length < 2) rot.entries.push(...Array(2 - rot.entries.length).fill(""));
      rot.entries.forEach((text, i) => {
        const row = document.createElement("div");
        row.className = "mo-entry";
        row.appendChild(motdEditor({ value: text, label: `Message ${i + 1}`, ...look, onInput: (v) => { rot.entries[i] = v; touch(); } }));
        const drop = document.createElement("button");
        drop.type = "button";
        drop.className = "btn icon sm";
        drop.dataset.tip = "Remove";
        drop.setAttribute("aria-label", `Remove message ${i + 1}`);
        drop.innerHTML = String(icon("trash"));
        drop.onclick = () => { rot.entries.splice(i, 1); touch(); motdCard(); };
        row.appendChild(drop);
        list.appendChild(row);
      });
    }
    const onRotation = (e) => {
      const t = e.target.closest("[data-mrot]");
      if (!t) return;
      if (t.dataset.mrot === "enabled") {
        if (e.type === "input") return;
        rot.enabled = t.checked;
        if (!rot.anchor) rot.anchor = Date.now();
        // the message already in use becomes the first of the list
        if (rot.enabled && !rot.entries.some((x) => x.trim())) rot.entries = [props.motd ?? "", ""];
        touch();
        motdCard();
      }
      else {
        const m = +q('[data-mrot="unit"]').value;
        rot.intervalMin = Math.max(5, Math.round((+q('[data-mrot="amount"]').value || 1) * m));
        touch();
      }
    };
    box.onchange = onRotation;
    box.oninput = onRotation;
    box.querySelector('[data-act="motdAdd"]')?.addEventListener("click", () => { if (rot.entries.length < 20) { rot.entries.push(""); touch(); motdCard(); } });
  }

  /* ---------- schedules ---------- */

  const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
  const WHAT = { restart: "Restart", start: "Start", stop: "Stop", backup: "Back up", command: "Run command" };
  const span = (m) => (m % 1440 === 0 ? `${m / 1440} day${m === 1440 ? "" : "s"}` : m % 60 === 0 ? `${m / 60} hour${m === 60 ? "" : "s"}` : `${m} minutes`);
  function describe(x) {
    const what = x.action === "command" ? `Run /${x.command}` : WHAT[x.action];
    const when = x.repeat === "daily" ? `every day at ${x.time}` : x.repeat === "weekly" ? `${x.days.map((d) => DAYS[d]).join(", ")} at ${x.time}` : `every ${span(x.everyMins)}`;
    return `${what}, ${when}${x.warnMins?.length ? `, warns players ${x.warnMins.join(", ")} min before` : ""}`;
  }
  function schedules() {
    const list = server(id).schedules || [];
    const box = q(".ob-sched");
    if (!box) return;
    render(box, list.length
      ? html`${list.map((x) => html`<li data-mk="${x.id}"><span class="bi">${icon("clock")}</span><div class="grow"><b>${x.label || WHAT[x.action]}</b><small>${describe(x)}</small></div>
          <label class="switch"><input type="checkbox" data-sched="${x.id}" aria-label="${x.label || WHAT[x.action]} enabled" ${x.enabled ? "checked" : ""}><i></i></label>
          <button class="btn sm" data-act="editSchedule" data-sid="${x.id}">Edit</button>
          <button class="btn sm icon" data-act="deleteSchedule" data-sid="${x.id}" aria-label="Delete ${x.label || WHAT[x.action]}" data-tip="Delete">${icon("trash")}</button></li>`)}`
      : html`<li class="muted">Nothing scheduled. Add a nightly restart, a backup or a command.</li>`);
  }
  const saveSchedules = (list, done) => attempt(() => invoke("update_server", { id, patch: { schedules: list } }), done).then((ok) => ok && schedules());

  async function editSchedule(existing) {
    const x = existing || { label: "", enabled: true, action: "restart", command: "", repeat: "daily", time: "04:00", days: [0, 1, 2, 3, 4, 5, 6], everyMins: 360, warnMins: [5, 1], lastRun: 0, id: "" };
    const pick = (name, list, value) => html`<select class="input" name="${name}">${list.map(([v, l]) => html`<option value="${v}" ${v === value ? "selected" : ""}>${l}</option>`)}</select>`;
    const out = await modal({
      title: existing ? "Edit schedule" : "New schedule",
      body: html`<div class="form">
        <label class="field wide"><span>Name</span><input class="input" name="label" maxlength="80" value="${x.label}" placeholder="Nightly restart"></label>
        <label class="field"><span>What to do</span>${pick("action", Object.entries(WHAT), x.action)}</label>
        <label class="field" data-for="command"><span>Command</span><input class="input mono" name="command" value="${x.command}" placeholder="say Saving soon" spellcheck="false"></label>
        <label class="field"><span>How often</span>${pick("repeat", [["daily", "Every day"], ["weekly", "On certain days"], ["every", "Every so often"]], x.repeat)}</label>
        <label class="field" data-for="time"><span>At</span><input class="input" type="time" name="time" value="${x.time || "04:00"}"></label>
        <label class="field" data-for="every"><span>Every (minutes)</span><input class="input" type="number" name="every" min="5" max="10080" value="${x.everyMins || 360}"></label>
        <fieldset class="field wide" data-for="days"><legend>On</legend><div class="row" style="flex-wrap:wrap">${DAYS.map((d, i) => html`<label class="check"><input type="checkbox" name="day" value="${i}" ${x.days.includes(i) ? "checked" : ""}><span>${d}</span></label>`)}</div></fieldset>
        <label class="field wide" data-for="warn"><span>Warn players (minutes before, separated by commas)</span><input class="input" name="warn" value="${(x.warnMins || []).join(", ")}" placeholder="10, 5, 1"><small>Sent to chat as "Server will restart in 5 minutes".</small></label>
      </div>`,
      setup: (n) => {
        const sync = () => {
          const f = Object.fromEntries(new FormData(n.querySelector("form")));
          const show = { command: f.action === "command", time: f.repeat !== "every", every: f.repeat === "every", days: f.repeat === "weekly", warn: f.action === "restart" || f.action === "stop" };
          n.querySelectorAll("[data-for]").forEach((e) => { e.hidden = !show[e.dataset.for]; });
        };
        n.addEventListener("change", sync);
        sync();
      },
      buttons: [{ label: "Cancel", value: null }, { label: existing ? "Save" : "Add", cls: "go", submit: true, value: (n) => {
        const f = new FormData(n.querySelector("form"));
        const warn = String(f.get("warn") || "").split(/[\s,]+/).filter(Boolean).map(Number);
        if (warn.some((m) => !Number.isInteger(m))) { toast("Warnings are whole numbers of minutes", true); return undefined; }
        return {
          ...x,
          label: String(f.get("label")).trim(),
          action: f.get("action"),
          command: String(f.get("command") || ""),
          repeat: f.get("repeat"),
          time: f.get("time") || "04:00",
          everyMins: +f.get("every") || 0,
          days: f.getAll("day").map(Number),
          warnMins: warn,
        };
      } }],
    });
    if (!out) return;
    const list = server(id).schedules || [];
    await saveSchedules(existing ? list.map((y) => (y.id === x.id ? out : y)) : [...list, out], existing ? "Schedule saved" : "Schedule added");
  }

  function allProps() {
    const keys = Object.keys(props).sort();
    render(q(".ob-all"), html`<input class="input sm ob-find" type="search" placeholder="Filter properties" aria-label="Filter properties">
      <table class="tbl" style="margin-top:8px"><tbody>${keys.map((k) => html`<tr data-row="${k}"><td class="selectable" style="width:45%">${k}</td><td><input class="input sm mono" data-raw="${k}" value="${changedProps[k] ?? props[k]}" type="${k.includes("password") || k.includes("secret") ? "password" : "text"}" aria-label="${k}"></td></tr>`)}</tbody></table>
      ${!keys.length ? html`<p class="muted">The file is filled in on the first start.</p>` : ""}
      <form class="row ob-newprop" style="margin-top:10px"><input class="input sm" name="k" placeholder="new-property" style="width:220px" aria-label="New property name"><input class="input sm grow" name="v" placeholder="value" aria-label="New property value" style="width:auto"><button class="btn sm">Add</button></form>`);
    q(".ob-find").oninput = (e) => {
      const n = e.target.value.toLowerCase();
      page.querySelectorAll("[data-row]").forEach((r) => (r.hidden = !r.dataset.row.toLowerCase().includes(n)));
    };
    q(".ob-newprop").onsubmit = (e) => {
      e.preventDefault();
      const k = e.target.k.value.trim();
      if (!k || /[=#\s]/.test(k)) return toast("Property names cannot contain spaces, = or #", true);
      props[k] ??= "";
      changedProps[k] = e.target.v.value;
      allProps();
      bar();
    };
  }

  async function loadVersions() {
    const select = q(".ob-version");
    if (!select) return;
    const s = server(id);
    try {
      versions ||= await invoke("versions", { kind: s.kind });
    } catch (e) {
      select.innerHTML = String(html`<option>Could not load versions</option>`);
      return;
    }
    if (!alive || !select.isConnected) return;
    const list = versions.filter((v) => v.stable || v.id === s.mcVersion);
    render(select, html`${list.map((v) => html`<option ${v.id === s.mcVersion ? "selected" : ""}>${v.id}</option>`)}`);
    q('[data-act="version"]').disabled = s.status !== "stopped" || !!s.task;
  }

  function record(e) {
    const t = e.target;
    const value = t.type === "checkbox" ? String(t.checked) : t.value;
    if (t.dataset.prop || t.dataset.raw) {
      const key = t.dataset.prop || t.dataset.raw;
      if (value === (props[key] ?? (t.type === "checkbox" ? "false" : ""))) delete changedProps[key];
      else changedProps[key] = value;
      // keep the friendly control and the raw row in step
      page.querySelectorAll(`[data-prop="${key}"], [data-raw="${key}"]`).forEach((o) => {
        if (o !== t) o.type === "checkbox" ? (o.checked = value === "true") : (o.value = value);
      });
    } else if (t.dataset.rec || t.dataset.upnp) {
      const group = t.dataset.rec ? "recovery" : "upnp", key = t.dataset.rec || t.dataset.upnp;
      const target = t.dataset.rec ? changedRec : changedUpnp;
      const v = t.type === "checkbox" ? t.checked : +t.value;
      v === server(id)[group][key] ? delete target[key] : (target[key] = v);
    } else if (t.dataset.sync) {
      const key = t.dataset.sync;
      t.checked === server(id).origin.sync[key] ? delete changedSync[key] : (changedSync[key] = t.checked);
    } else if (t.dataset.sched) {
      const list = (server(id).schedules || []).map((x) => (x.id === t.dataset.sched ? { ...x, enabled: t.checked } : x));
      saveSchedules(list);
      return;
    } else if (t.dataset.key) {
      const key = t.dataset.key;
      let v = t.type === "checkbox" ? t.checked : t.value;
      if (key === "memoryMb" || key === "javaMajor") v = +v;
      if (key === "memoryMb") q(".ob-mem").textContent = `${gb(v)} GB`;
      if (key === "publicCustom") q('[data-key="publicAddress"]').disabled = !v;
      v === server(id)[key] ? delete changedServer[key] : (changedServer[key] = v);
    } else return;
    bar();
  }
  page.addEventListener("input", record);
  page.addEventListener("change", record);

  async function load() {
    await attempt(async () => {
      [props, javas] = await Promise.all([invoke("get_properties", { id }), invoke("java_list", { refresh: false })]);
    });
    if (!alive) return;
    rot = null;
    for (const k in changedProps) delete changedProps[k];
    for (const k in changedServer) delete changedServer[k];
    for (const k in changedRec) delete changedRec[k];
    for (const k in changedUpnp) delete changedUpnp[k];
    for (const k in changedSync) delete changedSync[k];
    body();
    bar();
  }

  async function save() {
    if (changedProps["online-mode"] === "false" && !(await confirm("Turn off account checks", "Anyone who can reach the server can join under any name, including yours with its operator rights.", "Turn off", true))) return false;
    const ok = await attempt(async () => {
      const patch = { ...changedServer };
      if (Object.keys(changedRec).length) patch.recovery = { ...server(id).recovery, ...changedRec };
      if (Object.keys(changedUpnp).length) patch.upnp = { ...server(id).upnp, ...changedUpnp };
      if (Object.keys(changedSync).length) patch.sync = { ...server(id).origin.sync, ...changedSync };
      if (Object.keys(patch).length) await invoke("update_server", { id, patch });
      if (Object.keys(changedProps).length) await invoke("set_properties", { id, changes: changedProps });
    }, "Saved");
    if (ok) await load();
    return ok;
  }

  /** Picks a picture, makes it the server's icon at once, and shows it in the preview and the icon list. */
  async function uploadIcon() {
    const file = await pickPicture();
    if (!file) return;
    if (!(await attempt(() => invoke("server_icon_set", { id, data: file.data }), "Icon changed"))) return;
    delete changedServer.icon;
    page.querySelectorAll(".mc-icon").forEach((c) => { c.dataset.icon = "file"; c.dataset.sid = id; });
    refreshIcon(id);
    page.querySelectorAll(".iconpick [data-icon-name]").forEach((b) => b.setAttribute("aria-pressed", b.dataset.iconName === "file"));
    bar();
  }

  actions(page, {
    ...bannerActions,
    kill: powerActions.kill,
    uploadIcon: () => uploadIcon(),
    openDir: () => attempt(() => invoke("reveal", { id, what: "server", path: "" })),
    moveDir: async () => {
      const to = await dialog.open({ directory: true, title: "Move the server into this folder" });
      if (!to) return;
      if (!(await confirm("Move server", `Move ${server(id).name} into ${to}? Its files are moved and it keeps its settings and backups.`, "Move"))) return;
      await attempt(() => invoke("move_server", { id, folder: to }), "Server moved");
    },
    duplicate: async () => {
      const name = await ask("Duplicate server", "Name for the copy", `${server(id).name.slice(0, 33)} (copy)`, "Duplicate");
      if (!name) return;
      await attempt(async () => {
        const copy = await invoke("duplicate_server", { id, name });
        location.hash = `#/server/${copy}/overview`;
      }, "Server duplicated");
    },
    icon: async (t) => {
      const v = t.dataset.iconName;
      if (v === "file") return uploadIcon();
      if (v === "server" && !(await invoke("folder_icon", { path: server(id).dir }))) return toast("This server has no server-icon.png yet. Start it once, or add one in Files.", true);
      page.querySelectorAll(".iconpick [data-icon-name]").forEach((b) => b.setAttribute("aria-pressed", b.dataset.iconName === v));
      v === server(id).icon ? delete changedServer.icon : (changedServer.icon = v);
      bar();
    },
    aikar: () => {
      const box = q('[data-key="jvmArgs"]');
      box.value = AIKAR;
      box.dispatchEvent(new Event("input", { bubbles: true }));
    },
    browseJava: async () => {
      const path = await dialog.open({ title: "Select java.exe", filters: [{ name: "Java", extensions: ["exe"] }] });
      if (!path) return;
      const select = q('[data-key="javaPath"]');
      select.add(new Option(path, path));
      select.value = path;
      select.dispatchEvent(new Event("change", { bubbles: true }));
    },
    toggleAll: (t) => {
      const box = q(".ob-all");
      box.hidden = !box.hidden;
      t.textContent = box.hidden ? "Show" : "Hide";
      if (!box.hidden) allProps();
    },
    syncPull: async () => {
      if (!(await confirm("Update from the original folder", "Files that are newer in the original folder replace Adit's copy. Nothing is deleted.", "Update"))) return;
      await attempt(() => invoke("sync_now", { id, direction: "pull" }), "Updated from the original folder");
      if (!dirty()) body();
    },
    syncPush: async () => {
      if (!(await confirm("Copy to the original folder", "Files that are newer in Adit's copy replace the ones in the original folder. Nothing is deleted. Stop anything running from that folder first.", "Copy"))) return;
      await attempt(() => invoke("sync_now", { id, direction: "push" }), "Copied to the original folder");
      if (!dirty()) body();
    },
    reset: load,
    save,
    addSchedule: () => editSchedule(null),
    editSchedule: (t) => editSchedule((server(id).schedules || []).find((x) => x.id === t.dataset.sid)),
    deleteSchedule: async (t) => {
      const x = (server(id).schedules || []).find((y) => y.id === t.dataset.sid);
      if (x && (await confirm("Delete schedule", `Remove "${x.label || WHAT[x.action]}"?`, "Delete", true)))
        saveSchedules((server(id).schedules || []).filter((y) => y.id !== x.id), "Schedule deleted");
    },
    version: async () => {
      const v = q(".ob-version").value, s = server(id);
      if (v === s.mcVersion && s.installed) {
        if (!(await confirm("Reinstall", `Download the latest ${s.kindLabel} build for ${v}?`, "Download"))) return;
      } else {
        const lost = await invoke("content_without_build", { id, version: v }).catch(() => []);
        const names = lost.slice(0, 5).join(", ") + (lost.length > 5 ? ` and ${lost.length - 5} more` : "");
        const warning = lost.length ? ` No build for ${v} yet: ${names}. ${lost.length === 1 ? "It" : "They"} may stop working.` : "";
        if (!(await confirm("Change version", `Install ${s.kindLabel} ${v}? A backup is made first. Older versions may not load a newer world.${warning}`, "Install"))) return;
      }
      await attempt(() => invoke("change_version", { id, version: v }), `Now on ${v}`);
      load();
    },
    delete: async () => {
      const s = server(id);
      const choice = await modal({
        title: `Remove ${s.name}`,
        body: html`<p>Type the server name to confirm.</p><input class="input" name="n" autocomplete="off" aria-label="Server name">
          <label class="check" style="margin-top:12px"><input type="checkbox" name="files" ${s.imported && !s.origin ? "" : "checked"}><span><b>Also delete files and backups</b><small>${s.origin ? "Adit's copy goes to the Recycle Bin. The original folder stays." : "They are moved to the Recycle Bin."}</small></span></label>`,
        buttons: [{ label: "Cancel", value: null }, { label: "Remove", cls: "danger", submit: true, value: (n) => {
          if (n.querySelector("[name=n]").value.trim() !== s.name) { toast("The name does not match", true); return undefined; }
          return { deleteFiles: n.querySelector("[name=files]").checked };
        } }],
      });
      if (!choice) return;
      for (const k in changedProps) delete changedProps[k];
      for (const k in changedServer) delete changedServer[k];
      for (const k in changedRec) delete changedRec[k];
      for (const k in changedUpnp) delete changedUpnp[k];
      for (const k in changedSync) delete changedSync[k];
      if (await attempt(() => invoke("delete_server", { id, deleteFiles: choice.deleteFiles }), "Server removed")) location.hash = "#/";
    },
  });

  let status = s0.status, task = !!s0.task;
  function refresh() {
    const s = server(id);
    render(q(".ob-banners"), html`${banners(s)}`);
    q(".ob-sub").textContent = s.dir;
    bar();
  }
  refresh();
  load();
  return {
    state() {
      const s = server(id);
      refresh();
      schedules();
      // redrawing would throw away edits in progress
      if (!dirty() && (s.status !== status || !!s.task !== task) && javas) body();
      status = s.status;
      task = !!s.task;
    },
    task: refresh,
    async canLeave() {
      if (!dirty()) return true;
      const choice = await modal({
        title: "Unsaved changes",
        body: html`<p>You changed these options but have not saved them.</p>`,
        buttons: [{ label: "Stay", value: null }, { label: "Discard", cls: "danger", value: "discard" }, { label: "Save changes", cls: "go", value: "save" }],
      });
      if (choice === "save") return save();
      return choice === "discard";
    },
    destroy() { alive = false; },
  };
}
