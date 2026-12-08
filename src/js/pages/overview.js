import { html, icon, el, render, actions, server, state, invoke, attempt, confirm, copy, duration, gb, when, dialog, bytes, STATUS, powerButtons, powerActions, banners, bannerActions, software } from "../core.js";
import { consoleView } from "../console.js";
import { chartView } from "../chart.js";
import { unavailable } from "../na.js";

export function overview(root, id) {
  // a command server has no version or memory limit of its own; no custom server has tick timing
  const external = !!server(id).command;
  const unmanaged = server(id).unmanaged;
  const term = consoleView(id, { limit: 200 });
  const chart = chartView(id);
  const page = el(html`<div style="display:contents">
    <div class="ov-banners" style="display:contents"></div>
    <section class="card hero"></section>
    <section class="stats" aria-label="Live stats">
      ${[["players", "Players", "users", "--brand"], ["tps", "TPS", "pulse", "--orange"], ["ram", "Memory", "disk", "--blue"], ["cpu", "CPU", "cpu", "--purple"]].map(([k, label, ic, c]) => html`<div class="card stat" data-stat="${k}" style="--c:var(${c})"><div class="top"><span class="ic">${icon(ic)}</span>${label}</div><strong></strong><div class="track"><i></i></div></div>`)}
    </section>
    <div class="cols">
      <div class="stack"><section class="card ov-console"><h2>Console <a class="link" href="#/server/${id}/console">Open full console</a></h2></section></div>
      <div class="stack">
        <section class="card"><h2>Players <small class="plc"></small></h2><ul class="pl"></ul></section>
        <section class="card ov-connect"></section>
        <section class="card ov-playit" hidden></section>
        <section class="card ov-saves"><h2>Backups <a class="link" href="#/server/${id}/backups">Manage</a></h2><ul class="rows ov-backups"></ul>
          <div class="body" style="padding-top:0"><button class="btn sm" data-act="backup">${icon("archive")}Back up now</button></div></section>
      </div>
    </div>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);
  q(".ov-console").appendChild(term.node);
  q(".cols .stack").appendChild(chart.node);
  if (unmanaged) {
    q('[data-stat="tps"]').hidden = true;
    q(".stats").style.gridTemplateColumns = "repeat(3, minmax(0, 1fr))";
  }

  function hero() {
    const s = server(id);
    render(q(".hero"), html`<canvas data-icon="${s.icon}" data-sid="${s.id}"></canvas>
      <div class="info"><h1>${s.name}</h1><div class="chips">
        <span class="chip status" data-swap data-s="${s.status}">${STATUS[s.status]}</span>
        ${external ? html`<span class="chip">${software(s, s.kindLabel)}</span>` : html`<span class="chip">${software(s, `${s.kindLabel} ${s.mcVersion}`)}</span>
        <span class="chip">Java ${s.javaMajor}</span>`}
        ${s.origin ? html`<span class="chip" data-tip="Imported from this PC" data-sub="${s.origin.path}">${icon("folder")}Imported</span>` : ""}
        <span class="chip" data-tip="Uptime" data-sub="Time since the last start">${icon("clock")}<span class="up">${s.startedAt ? duration(s.startedAt) : "Offline"}</span></span>
      </div></div>
      <div class="actions">${powerButtons(s)}</div>`);
  }
  function stats() {
    const s = server(id);
    const live = s.status === "running" || s.status === "starting" || s.status === "stopping";
    const m = live ? s.last : null;
    const set = (k, value, ratio) => {
      const card = q(`[data-stat="${k}"]`);
      const strong = card.querySelector("strong"), markup = String(value);
      if (strong.innerHTML !== markup) strong.innerHTML = markup;
      card.querySelector(".track i").style.setProperty("--p", Math.min(1, Math.max(0, ratio)));
    };
    set("players", html`${s.players.length} <small>/ ${s.maxPlayers}</small>`, s.players.length / s.maxPlayers);
    if (!unmanaged) set("tps", s.tpsNote ? html`N/A <small>not available</small>` : m?.tps != null ? html`${m.tps.toFixed(1)} <small>${m.mspt != null ? `${m.mspt.toFixed(1)} ms/tick` : ""}</small>` : html`–`, s.tpsNote ? 0 : (m?.tps ?? 0) / 20);
    if (!unmanaged) unavailable(q('[data-stat="tps"]'), "TPS not available", s.tpsNote);
    const total = external ? state.system.memoryMb || 16384 : s.memoryMb;
    set("ram", html`${m ? gb(m.mem) : 0} <small>${external ? "GB" : `/ ${gb(total)} GB`}</small>`, (m?.mem ?? 0) / total);
    set("cpu", html`${m ? Math.round(m.cpu) : 0}%`, (m?.cpu ?? 0) / 100);
    const up = q(".hero .up");
    if (up) up.textContent = s.startedAt ? duration(s.startedAt) : "Offline";
  }
  function players() {
    const s = server(id);
    q(".plc").textContent = `${s.players.length} online`;
    render(q(".pl"), s.players.length
      ? html`${s.players.map((p) => html`<li data-mk="${p.name}"><canvas data-head="${p.name}"></canvas><div class="who"><div class="n">${p.name}</div><div class="d">${[p.dimension || "Online", p.from].filter(Boolean).join(" · ")}</div></div><span class="ping">${duration(p.joinedAt)}</span></li>`)}`
      : html`<li class="empty">Nobody is online.</li>`);
  }
  let showMore = localStorage.getItem("adit.overview.more") === "1";
  function connect() {
    const s = server(id);
    const rows = [["This computer", `localhost:${s.port}`]];
    if (state.system.lanIp) rows.push(["Your network", `${state.system.lanIp}:${s.port}`]);
    // a domain whose SRV record was found is what players should type, and the tunnel address is behind Expand
    const domain = s.public?.domain && s.public.detected && !s.public.stale ? s.public.domain : "";
    const hasMore = !!domain && !!s.publicAddress;
    if (domain) rows.push(["Public", domain]);
    if (hasMore && showMore) rows.push(["Tunnel", s.publicAddress]);
    if (!domain && s.publicAddress) rows.push(["Public", s.publicAddress]);
    if (s.bedrock?.port && state.system.lanIp) rows.push(["Bedrock, on your network", `${state.system.lanIp}:${s.bedrock.port}`]);
    const toggle = hasMore ? html`<button class="btn sm" data-act="moreAddress" aria-expanded="${showMore}">${icon(showMore ? "chev-d" : "chev-r")}${showMore ? "Fewer details" : "Expand"}</button>` : "";
    render(q(".ov-connect"), html`<h2>Connect ${toggle}</h2>${rows.map(([label, address]) => html`<div class="copy-label">${label}</div><div class="copy"><code title="${address}">${address}</code><button class="btn icon" data-act="copy" data-text="${address}" aria-label="Copy ${label} address" data-tip="Copy address">${icon("copy")}</button></div>`)}<div style="height:10px"></div>`);
  }
  let tunnels = null, drawnPlayit = "", looked = false;
  async function loadPlayit() {
    try {
      tunnels = await invoke("playit_status");
      // the agent may not have been asked yet, so the account is read once
      if (tunnels.linked && !looked) {
        looked = true;
        await invoke("playit_refresh");
        tunnels = await invoke("playit_status");
      }
    } catch {}
    if (page.isConnected) playit();
  }
  function playit() {
    const s = server(id);
    const box = q(".ov-playit");
    const mine = (tunnels?.tunnels || []).filter((t) => t.servers.includes(id) && !t.disabled);
    box.hidden = !unmanaged && !(tunnels?.linked);
    if (box.hidden) return;
    const state = s.playitRunning ? "Running" : unmanaged && s.runPlayit ? "Starts with the server" : tunnels?.running ? "Running" : "Off";
    const own = !unmanaged ? "" : s.playitExe
      ? html`<div class="setting"><div><b>Run with the server</b><small class="selectable">${s.playitExe.split(/[\\/]/).pop()}</small></div><div class="row"><button class="btn sm" data-act="pickPlayit">Change</button><label class="switch"><input type="checkbox" name="runPlayit" aria-label="Run playit with the server" ${s.runPlayit ? "checked" : ""}><i></i></label></div></div>`
      : html`<div class="setting"><div><b>Your own playit</b><small>Optional. Runs with the server.</small></div><button class="btn sm" data-act="pickPlayit">${icon("file")}Choose</button></div>`;
    const addresses = mine.length
      ? mine.map((t) => html`<div class="copy-label">Tunnel</div><div class="copy"><code title="${t.host}:${t.port}">${t.host}:${t.port}</code><button class="btn icon" data-act="copy" data-text="${t.host}:${t.port}" aria-label="Copy tunnel address" data-tip="Copy address">${icon("copy")}</button></div>`)
      : html`<p class="muted body" style="margin:0">${tunnels?.linked ? `No tunnel leads to port ${s.port}.` : "Link your playit account in Access to see the tunnel address."}</p>`;
    const next = String(html`<h2>Playit <small>${state}</small> <a class="link" href="#/server/${id}/access">Manage</a></h2>${own ? html`<div class="body" style="padding-bottom:0">${own}</div>` : ""}${addresses}<div style="height:10px"></div>`);
    if (next !== drawnPlayit) render(box, (drawnPlayit = next));
  }
  page.addEventListener("change", (e) => {
    if (e.target.name === "runPlayit") attempt(() => invoke("update_server", { id, patch: { runPlayit: e.target.checked } }), "Saved");
  });

  async function backups() {
    let list = [];
    try { list = await invoke("backups_list", { id }); } catch {}
    if (!page.isConnected) return;
    render(q(".ov-backups"), list.length
      ? html`${list.slice(0, 3).map((b) => html`<li data-mk="${b.id}"><span class="bi">${icon("archive")}</span><div class="grow"><b>${b.name}</b><small>${when(b.created)} - ${bytes(b.size)}</small></div><button class="btn sm" data-act="restore" data-bid="${b.id}" data-name="${b.name}">Restore</button></li>`)}`
      : html`<li class="muted">No backups yet.</li>`);
  }

  let newer = null, asked = "", updating = false;
  const skipped = () => localStorage.getItem(`adit.skip-build.${id}`);
  /** Asks once for each installed build; no answer just means no offer. */
  async function loadSoftware() {
    const s = server(id);
    const key = `${s.mcVersion} ${s.build}`;
    if (!s.installed || key === asked) return;
    asked = key;
    newer = null;
    const found = await invoke("software_update", { id }).catch(() => null);
    if (!page.isConnected || asked !== key || !found) return;
    newer = found;
    update();
  }
  function softwareBanner(s) {
    if (!newer || newer === skipped() || s.task || updating) return "";
    const stopped = s.status === "stopped";
    return html`<div class="banner" data-mk="banner-software">${icon("download")}<div class="grow"><b>${s.kindLabel} has an update</b>${stopped ? "Your server is backed up first." : "Stop the server to install it."}</div>
      ${stopped ? html`<button class="btn sm go" data-act="updateSoftware">Update</button>` : ""}
      <button class="btn sm" data-act="skipSoftware">Skip</button></div>`;
  }

  let bannerMarkup = "", busy = false;
  function update() {
    const s = server(id);
    loadSoftware();
    const next = String(html`${banners(s)}${softwareBanner(s)}`);
    if (next !== bannerMarkup) render(q(".ov-banners"), (bannerMarkup = next));
    hero();
    stats();
    players();
    connect();
    playit();
    term.refresh();
    if (busy && !s.task) backups();
    busy = !!s.task;
  }

  actions(page, {
    ...powerActions,
    ...bannerActions,
    updateSoftware: async () => {
      if (updating) return;
      updating = true;
      update();
      await attempt(() => invoke("change_version", { id, version: server(id).mcVersion }), "Updated");
      updating = false;
      if (page.isConnected) { update(); backups(); }
    },
    skipSoftware: () => {
      localStorage.setItem(`adit.skip-build.${id}`, newer);
      update();
    },
    copy: (t) => copy(t.dataset.text),
    pickPlayit: async () => {
      const path = await dialog.open({ title: "Choose the playit program", filters: [{ name: "Programs", extensions: ["exe"] }] });
      if (path) await attempt(() => invoke("update_server", { id, patch: { playitPath: path, runPlayit: true } }), "Saved");
    },
    moreAddress: () => {
      showMore = !showMore;
      localStorage.setItem("adit.overview.more", showMore ? "1" : "0");
      connect();
    },
    backup: async () => { if (await attempt(() => invoke("backup_create", { id, name: "Manual backup", scope: "full" }), "Backup created")) backups(); },
    restore: async (t) => {
      if (server(id).status !== "stopped") return attempt(() => Promise.reject("Stop the server before restoring"));
      if (!(await confirm("Restore backup", `Replace the server files with "${t.dataset.name}"? A safety backup of the current files is made first.`, "Restore"))) return;
      if (await attempt(() => invoke("backup_restore", { id, backup: t.dataset.bid }), "Backup restored")) backups();
    },
  });

  update();
  backups();
  loadPlayit();
  const timer = setInterval(() => { stats(); players(); }, 15000);

  return {
    state: update,
    playit: loadPlayit,
    task: update,
    players() { players(); stats(); },
    console: (line) => term.line(line),
    metrics: stats,
    destroy() { clearInterval(timer); term.destroy(); chart.destroy(); },
  };
}
