// Window shell, routing and event wiring.

import { html, icon, render, state, server, invoke, listen, store, toast, modal, attempt, appWindow, pushLine, pushSample, dropFeed, resetHistory, announce, STATUS, statusOf, paint, fixLabel, applyFix, SERVER_TABS, popup, power, copy, ask, shareAddress, duplicateServer, removeServer, offerUpdate, software, openUrl, contentName, restartDialog, outdatedStrip, coded, banners, bannerActions, actions } from "./core.js";
import { THEMES, applyTheme, setTheme, onTheme } from "./theme.js";
import { tooltips } from "./tooltips.js";
import { watchControls } from "./ui.js";
import { commands, pick, commandRows } from "./commands.js";
import { motion, swapPage, reveal, dismiss, play, enterBlocks, OUT, still } from "./motion.js";
import { home } from "./pages/home.js";
import { newPage } from "./pages/new.js";
import { settingsPage } from "./pages/settings.js";
import { developerPage } from "./pages/developer.js";
import { accessPage } from "./pages/access.js";
import { bootScreen } from "./boot.js";
import { overview } from "./pages/overview.js";
import { consolePage } from "./pages/console.js";
import { playersPage } from "./pages/players.js";
import { contentPage } from "./pages/content.js";
import { filesPage } from "./pages/files.js";
import { backupsPage } from "./pages/backups.js";
import { optionsPage } from "./pages/options.js";
import { scriptsPage } from "./pages/scripts.js";
import { commandOptions } from "./pages/command.js";
import { worldsPage } from "./pages/worlds.js";
import { playerPage } from "./pages/player.js";

const $ = (id) => document.getElementById(id);

const PAGES = { overview, console: consolePage, players: playersPage, content: contentPage, worlds: worldsPage, files: filesPage, scripts: scriptsPage, backups: backupsPage, access: accessPage, options: optionsPage };
const TABS = SERVER_TABS.map((t) => [...t, PAGES[t[0]]]);

/** A command server has only the tabs that work without knowing what it runs. */
const tabsFor = (s) => (s?.unmanaged
  ? TABS.filter((t) => ["overview", "console", "players", "files", "scripts", "backups", "access", "options"].includes(t[0]))
  : TABS.map((t) => (t[0] === "content" ? [t[0], contentName(s), t[2], t[3]] : t)));

/* ---------- routing ---------- */

let route = null, page = null, currentHash = null, navigating = false;
// the tab each server was left on, so that opening it again goes back there until Adit is closed
const leftOn = new Map();

function parse(hash) {
  const p = hash.replace(/^#\/?/, "").split("/");
  if (p[0] === "new") return { name: "new", mode: ["import", "command", "modpack"].includes(p[1]) ? p[1] : "create" };
  if (p[0] === "settings") return { name: "settings" };
  if (p[0] === "developer") return { name: "developer" };
  if (p[0] === "server" && server(p[1])) {
    // an address without a tab is "open this server": where you left it, or your chosen first tab
    const wanted = p[2] || leftOn.get(p[1]) || state.settings.serverTab;
    const tab = tabsFor(server(p[1])).some((t) => t[0] === wanted) ? wanted : "overview";
    const player = tab === "players" && /^\.?[A-Za-z0-9_]{1,16}$/.test(p[3] || "") ? p[3] : "";
    return { name: "server", id: p[1], tab, player };
  }
  return { name: "home" };
}

async function navigate() {
  const hash = location.hash || "#/";
  if (hash === currentHash || navigating) return;
  // asking to open the server you are already on keeps the tab you are looking at
  const asked = /^#\/server\/([^/]+)\/?$/.exec(hash)?.[1];
  if (asked && route?.id === asked) {
    history.replaceState(null, "", currentHash);
    return;
  }
  navigating = true;
  try {
    const gone = route?.name === "server" && !server(route.id);
    if (!gone && page?.canLeave && !(await page.canLeave())) {
      history.replaceState(null, "", currentHash);
      return;
    }
    currentHash = location.hash || "#/";
    const next = parse(currentHash);
    if (asked && next.name === "server") {
      currentHash = `#/server/${next.id}/${next.tab}`;
      history.replaceState(null, "", currentHash);
    }
    mount(next);
  } finally {
    navigating = false;
  }
  // the address may have moved on while a dialog was open
  if ((location.hash || "#/") !== currentHash) navigate();
}

const LABELS = { home: "Home", new: "New server", settings: "Settings", developer: "Developer" };
let firstMount = true;

function mount(next) {
  page?.destroy?.();
  page = null;
  // going from one server to another is a change of place, so it is shown
  const prev = route;
  const sameServer = prev?.name === "server" && next.name === "server" && prev.id === next.id;
  // moving between tabs of a server slides sideways, towards the tab that was chosen
  const along = sameServer ? Math.sign(TABS.findIndex((t) => t[0] === next.tab) - TABS.findIndex((t) => t[0] === prev.tab)) : 0;
  const changed = !!prev && (prev.name !== next.name || prev.id !== next.id || prev.tab !== next.tab || prev.player !== next.player);
  route = next;
  if (next.name === "server") leftOn.set(next.id, next.tab);
  document.querySelectorAll(".pop").forEach((m) => dismiss(m));
  const root = $("page");
  // a fresh container drops every listener the previous page attached
  const fresh = root.cloneNode(false);
  swapPage(root, fresh, () => {
    shell();
    if (route.player) page = playerPage(fresh, route.id, route.player);
    else if (route.name === "server" && route.tab === "options" && server(route.id)?.command) page = commandOptions(fresh, route.id);
    else if (route.name === "server") page = TABS.find((t) => t[0] === route.tab)[3](fresh, route.id);
    else page = { home, new: newPage, settings: settingsPage, developer: developerPage }[route.name](fresh, route);
    paint(fresh);
  });
  // every change of page slides in without ever starting invisible, then its blocks settle one after another
  if (changed && !still()) {
    play(fresh, [{ opacity: 0.5, translate: `${along * 20}px ${along ? 0 : 10}px` }, { opacity: 1, translate: "0 0" }], { duration: 220, easing: OUT });
    enterBlocks(fresh, ".card, .scard, .banner, .tbl, .stat, .mc, .set-nav");
  }
  // a page change has to be noticed without sight: say it, retitle the window and move focus to it
  const s = route.name === "server" ? server(route.id) : null;
  const where = s ? `${s.name}, ${tabsFor(s).find((t) => t[0] === route.tab)[1]}` : LABELS[route.name];
  document.title = `${where} - Adit`;
  if (firstMount) firstMount = false;
  else {
    announce(where);
    $("main").focus({ preventScroll: true });
  }
}

/* ---------- shell ---------- */

const cache = {};
function set(id, markup) {
  const s = String(markup);
  if (cache[id] !== s) render($(id), (cache[id] = s));
}

function shell() {
  set("railServers", html`${state.servers.map((s) => html`<a class="item ${route?.id === s.id ? "on" : ""} ${s.public?.stale ? "alert" : ""}" data-mk="${s.id}" href="#/server/${s.id}" data-server="${s.id}" data-tip="${s.name}" data-sub="${STATUS[statusOf(s)]}" data-kind="${s.kind}" data-kindlabel="${s.kindLabel}" ${s.command ? html`data-command` : ""} data-pos="right"><canvas data-icon="${s.icon}" data-sid="${s.id}"></canvas><span class="lbl">${s.name}</span><span class="dot" data-s="${statusOf(s)}" role="img" aria-label="${STATUS[statusOf(s)]}"></span></a>`)}`);
  document.querySelectorAll("[data-nav]").forEach((a) => a.classList.toggle("on", a.dataset.nav === route?.name));
  const s = route?.name === "server" ? server(route.id) : null;
  document.body.classList.toggle("no-side", !s);
  set("serverBanners", s ? html`${banners(s)}` : "");
  if (s) {
    set("sideHead", html`<canvas data-icon="${s.icon}" data-sid="${s.id}"></canvas><div><b>${s.name}</b><small>${software(s, `${s.kindLabel} ${s.mcVersion}`)}</small></div>`);
    set("sideNav", html`${tabsFor(s).map(([k, label, ic]) => html`<a class="item ${route.tab === k ? "on" : ""} ${k === "access" && s.public?.stale ? "alert" : ""}" data-mk="${k}" href="#/server/${s.id}/${k}" data-tip="${label}" data-when="side" data-pos="right" ${route.tab === k ? html`aria-current="page"` : ""}>${icon(ic)}<span class="lbl">${label}</span>${k === "access" && s.public?.stale ? html`<span class="sr-only"> (the address changed)</span>` : ""}</a>`)}`);
    const tab = tabsFor(s).find((t) => t[0] === route.tab)[1];
    set("crumb", html`<a href="#/">Servers</a>${icon("chev-r")}<a href="#/server/${s.id}/overview">${s.name}</a>${route.tab !== "overview" ? html`${icon("chev-r")}${route.player ? html`<a href="#/server/${s.id}/players">${tab}</a>${icon("chev-r")}${route.player}` : tab}` : ""}`);
  } else {
    set("crumb", html`${LABELS[route?.name] || ""}`);
  }
}

/** What a right click on a server in the sidebar offers. */
function serverMenu(id, at) {
  const s = server(id);
  if (!s) return;
  const idle = s.status === "stopped" && !s.task && s.installed;
  const item = (ic, label, run, extra) => ({ label: html`${icon(ic)}${label}`, run, ...extra });
  const open = (tab) => () => { location.hash = `#/server/${id}/${tab}`; };
  const save = (patch, done) => attempt(() => invoke("update_server", { id, patch }), done);
  const controls = s.status === "stopped" ? (s.installed && !s.task ? [item("play", "Start", () => power(id, "start"))] : [])
    : s.status === "running" ? [item("stop", "Stop", () => power(id, "stop")), item("redo", "Restart", () => power(id, "restart"))]
    : [item("x", "Force kill", () => power(id, "kill"), { danger: true })];
  const tabs = tabsFor(s).filter(([k]) => ["console", "players", "content", "files", "scripts", "backups", "options"].includes(k));
  popup(at, [
    ...controls,
    ...(controls.length ? [{ sep: true }] : []),
    ...tabs.map(([k, label, ic]) => item(ic, label, open(k))),
    { sep: true },
    item("archive", "Back up now", () => attempt(() => invoke("backup_create", { id, name: "Manual backup", scope: "full" }), "Backup created")),
    item("copy", "Copy address", () => copy(shareAddress(s))),
    item("folder", "Open folder", () => attempt(() => invoke("reveal", { id, what: "server", path: "" }))),
    item(s.autoStart ? "check" : "play", s.autoStart ? "Starts with Adit" : "Start with Adit", () => save({ autoStart: !s.autoStart }, s.autoStart ? "No longer starts with Adit" : "Starts with Adit")),
    item("file", "Rename", async () => {
      const name = (await ask("Rename server", "Name", s.name, "Rename"))?.trim();
      if (name && name !== s.name) await save({ name }, "Renamed");
    }),
    ...(idle && !s.unmanaged ? [item("copy", "Duplicate", () => duplicateServer(id))] : []),
    ...(s.status === "stopped" ? [{ sep: true }, s.unmanaged
      ? item("x", "Remove from Adit", () => removeServer(id), { danger: true })
      : item("trash", "Remove", () => removeServer(id), { danger: true })] : []),
  ], { start: true, cls: "server-menu" });
}

function layout() {
  document.body.classList.toggle("rail-open", store.get("q-rail") === "open");
  document.body.classList.toggle("side-collapsed", store.get("q-side") === "collapsed");
  $("railTog").dataset.tip = document.body.classList.contains("rail-open") ? "Collapse sidebar" : "Expand sidebar";
  $("sideTog").dataset.tip = document.body.classList.contains("side-collapsed") ? "Expand server menu" : "Collapse server menu";
}

function chrome() {
  $("railTog").onclick = () => { store.set("q-rail", document.body.classList.contains("rail-open") ? "closed" : "open"); layout(); };
  $("sideTog").onclick = () => { store.set("q-side", document.body.classList.contains("side-collapsed") ? "open" : "collapsed"); layout(); };
  $("navBack").onclick = () => history.back();
  $("railServers").addEventListener("contextmenu", (e) => {
    const a = e.target.closest("[data-server]");
    if (!a) return;
    e.preventDefault();
    // the menu key gives no pointer position, so the menu opens beside the server instead
    const r = a.getBoundingClientRect();
    const [x, y] = e.clientX || e.clientY ? [e.clientX, e.clientY] : [r.right, r.top];
    serverMenu(a.dataset.server, { getBoundingClientRect: () => ({ left: x, right: x, top: y, bottom: y, width: 0, height: 0 }) });
  });
  $("navFwd").onclick = () => history.forward();
  $("winMin").onclick = () => appWindow().minimize();
  $("winMax").onclick = () => appWindow().toggleMaximize();
  $("winClose").onclick = () => appWindow().close();
  actions($("serverBanners"), bannerActions);
  $("skip").onclick = () => $("main").focus();

  const menu = $("themeMenu"), button = $("themeBtn");
  render(menu, html`<div class="hd">Color theme</div>${THEMES.map((t) => html`<button role="menuitemradio" data-id="${t.id}"><span class="sw">${t.sw.map((c) => html`<i style="background:${c}"></i>`)}</span>${t.label}${icon("check", "ck")}</button>`)}`);
  onTheme((pref) => menu.querySelectorAll("button").forEach((b) => b.setAttribute("aria-checked", b.dataset.id === pref)));
  const closeTheme = () => { menu.classList.remove("open"); button.setAttribute("aria-expanded", false); };
  button.onclick = () => button.setAttribute("aria-expanded", menu.classList.toggle("open"));
  menu.onclick = (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    reveal(() => { setTheme(b.dataset.id); page?.theme?.(); });
  };
  document.addEventListener("click", (e) => { if (!menu.contains(e.target) && !button.contains(e.target)) closeTheme(); });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape") closeTheme(); });
  applyTheme();
  shellPanel();
  search();
}

/** What Adit is running besides the servers it manages, which have consoles of their own. */
function shellPanel() {
  const menu = $("shellMenu"), button = $("shellBtn");
  // `sample` is the developer page's made-up programs, which nothing is sent to
  let timer = 0, open = null, drawn = "", sample = null;
  const shown = () => menu.classList.contains("open");
  const link = (lines) => /https:\/\/playit\.gg\/[A-Za-z0-9/_-]+/.exec([...lines].reverse().find((l) => l.includes("https://playit.gg/")) || "")?.[0];

  function list(shells) {
    const next = String(shells.length
      ? html`${shells.map((s) => html`<button type="button" class="sh-item" data-mk="${s.id}" data-shell="${s.id}">
          <i class="sh-dot" data-on="${s.running}"></i><b>${s.name}</b><small>${s.running ? s.detail : `${s.state} · ${s.detail}`}</small>
          <code>${s.last || "No output yet."}</code></button>`)}`
      : html`<p class="muted">Nothing is running.</p>`);
    if (next !== drawn) render(menu, (drawn = next));
  }

  // the parts are filled in place, so redrawing never disturbs what is being typed
  function detail(s) {
    let view = menu.querySelector(".sh-view");
    if (view?.dataset.shell !== open) {
      drawn = "";
      menu.innerHTML = String(html`<div class="sh-view" data-shell="${open}">
        <div class="sh-head"><button type="button" class="iconbtn" data-back aria-label="All programs"><svg class="i"><use href="#chev-l"/></svg></button><div class="sh-name"><b></b><small></small></div>
          <button type="button" class="btn sm" data-url hidden>${icon("external")}Open link</button>
          <button type="button" class="btn sm stop" data-stop hidden>${icon("stop")}Stop</button></div>
        <pre class="mono selectable" tabindex="0"></pre>
        <form hidden><input class="input mono" aria-label="Input" placeholder="Type and press Enter" maxlength="1000" spellcheck="false" autocomplete="off"><button class="btn sm go">Send</button></form>
      </div>`);
      view = menu.firstElementChild;
      view.querySelector("form").onsubmit = async (e) => {
        e.preventDefault();
        if (sample) return;
        const field = e.target.querySelector("input"), text = field.value;
        if (await attempt(() => invoke("shell_input", { shell: view.dataset.shell, text }))) {
          if (field.value === text) field.value = "";
          draw();
        }
      };
    }
    const pre = view.querySelector("pre"), url = view.querySelector("[data-url]"), form = view.querySelector("form");
    // a program that has gone from the list keeps what was last seen of it
    if (s) {
      view.querySelector(".sh-name b").textContent = s.name;
      view.querySelector(".sh-name small").textContent = `${s.state} · ${s.detail}`;
      const text = s.lines.join("\n") || "No output yet.";
      if (pre.textContent !== text) {
        // follow new output, unless someone has scrolled up to read
        const follow = pre.scrollHeight - pre.scrollTop - pre.clientHeight < 8;
        pre.textContent = text;
        if (follow) pre.scrollTop = pre.scrollHeight;
      }
      url.dataset.url = link(s.lines) || "";
    } else {
      view.querySelector(".sh-name small").textContent = "Ended";
    }
    url.hidden = !url.dataset.url;
    view.querySelector("[data-stop]").hidden = !s?.stop;
    form.hidden = !s?.input;
  }

  async function draw() {
    const asked = open;
    let shells;
    try {
      shells = sample || await invoke("shells", { open: asked });
    } catch (e) {
      if (shown()) render(menu, (drawn = String(html`<p class="muted">${String(e)}</p>`)));
      return;
    }
    // an older reply must not replace what was opened since
    if (!shown() || asked !== open) return;
    if (open) detail(shells.find((s) => s.id === open));
    else list(shells);
  }
  const close = () => {
    if (sample) sample = open = null;
    clearInterval(timer);
    menu.classList.remove("open");
    button.setAttribute("aria-expanded", false);
  };
  const show = (shell = open) => {
    open = shell;
    drawn = "";
    if (!open && menu.querySelector(".sh-view")) menu.textContent = "";
    clearInterval(timer);
    menu.classList.add("open");
    button.setAttribute("aria-expanded", true);
    draw();
    timer = setInterval(draw, 1500);
  };
  button.onclick = () => (shown() ? close() : show());
  menu.onclick = (e) => {
    const t = e.target.closest("button");
    if (!t) return;
    if (t.dataset.url) openUrl(t.dataset.url);
    else if (t.dataset.shell) show(t.dataset.shell);
    else if (t.hasAttribute("data-back")) { menu.textContent = ""; show(null); }
    else if (t.hasAttribute("data-stop") && !sample) attempt(() => invoke("shell_stop", { shell: open })).then(draw);
  };
  // after the click that asked has finished, or it would close the panel again
  document.addEventListener("adit:shell", (e) => setTimeout(() => show(e.detail)));
  document.addEventListener("adit:shell-sample", (e) => setTimeout(() => { sample = e.detail; show(null); }));
  // the path is taken before a redraw can remove what was clicked
  document.addEventListener("click", (e) => { const path = e.composedPath(); if (!path.includes(menu) && !path.includes(button)) close(); });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape") close(); });
}

function search() {
  const input = $("serverSearch"), menu = $("searchMenu");
  let hits = [], sel = 0;
  const close = () => { menu.classList.remove("open"); input.setAttribute("aria-expanded", false); };
  const run = {
    open: (id, tab = "") => { location.hash = `#/server/${id}${tab ? `/${tab}` : ""}`; },
    power: (id, what) => power(id, what),
    backup: (id) => attempt(() => invoke("backup_create", { id, name: "Manual backup", scope: "full" }), "Backup created"),
    copy: (id) => server(id) && copy(shareAddress(server(id))),
    go: (hash) => { location.hash = hash; },
  };
  const go = (c) => { close(); input.value = ""; input.blur(); c.run(); };
  function draw() {
    const here = route?.name === "server" ? route.id : "";
    hits = pick(commands(state.servers, here, run), input.value, here);
    sel = Math.min(sel, Math.max(0, hits.length - 1));
    render(menu, commandRows(hits, sel));
    menu.querySelector(".sel")?.scrollIntoView({ block: "nearest" });
    menu.classList.add("open");
    input.setAttribute("aria-expanded", true);
  }
  input.addEventListener("focus", draw);
  input.addEventListener("input", () => { sel = 0; draw(); });
  input.addEventListener("blur", close);
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); sel = (sel + (e.key === "ArrowDown" ? 1 : -1) + hits.length) % (hits.length || 1); draw(); }
    else if (e.key === "Enter" && hits[sel]) { e.preventDefault(); go(hits[sel]); }
    else if (e.key === "Escape") input.blur();
  });
  menu.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    const b = e.target.closest("button");
    if (b) go(hits[+b.dataset.i]);
  });
  document.addEventListener("keydown", (e) => {
    if (e.ctrlKey && e.key.toLowerCase() === "k") { e.preventDefault(); input.focus(); input.select(); }
  });
}

/* ---------- backend events ---------- */

const mine = (id) => route?.name !== "server" || route.id === id;

function onState(snapshot) {
  const before = new Set(state.servers.map((s) => s.id));
  state.servers = snapshot.servers;
  state.settings = snapshot.settings;
  for (const s of state.servers) before.delete(s.id);
  before.forEach(dropFeed);
  resetHistory();
  if (route?.name === "server" && !server(route.id)) {
    location.hash = "#/";
    currentHash = null;
    navigate();
    return;
  }
  shell();
  page?.state?.();
  popProblems();
}

// each problem pops up once, and its banner stays for later
const told = new Map();

async function popProblems() {
  if (!booted || document.querySelector(".modal-bg:not(.closing)")) return;
  for (const s of state.servers) {
    const p = s.problem;
    if (!p) {
      if (s.status === "running") told.delete(s.id);
      continue;
    }
    const key = `${p.title} ${p.detail}`;
    if (told.get(s.id) === key) continue;
    told.set(s.id, key);
    const label = fixLabel(p.fix);
    const choice = await modal({
      title: `${s.name}: ${p.title}`,
      body: html`<p>${coded(p.detail)}</p>`,
      buttons: [
        { label: "Not now", value: null },
        label ? { label, cls: "go", value: "fix" } : { label: "Show console", cls: "go", value: "console" },
      ],
    });
    if (choice === "fix") await applyFix(s.id);
    if (choice === "console") location.hash = `#/server/${s.id}/console`;
    return;
  }
}

async function events() {
  await listen("state", onState);
  await listen("playit", () => page?.playit?.());
  await listen("alert", ({ id, title, body }) => {
    toast(`${title}. ${body}`, true, { label: "Show", run: () => { location.hash = `#/server/${id}/overview`; } });
  });
  await listen("console", ({ id, line }) => {
    pushLine(id, line);
    if (route?.id === id) page?.console?.(line);
  });
  await listen("metrics", ({ id, sample }) => {
    pushSample(id, sample);
    const s = server(id);
    if (s) s.last = sample;
    if (mine(id)) page?.metrics?.(sample);
  });
  await listen("players", ({ id, players }) => {
    const s = server(id);
    if (!s) return;
    s.players = players;
    if (mine(id)) page?.players?.();
  });
  await listen("task", ({ id, task }) => {
    const s = server(id);
    if (!s) return;
    s.task = task;
    if (mine(id)) page?.task?.();
  });
  let asking = false;
  await listen("close-requested", async () => {
    if (asking) return;
    asking = true;
    try { await closeFlow(); } finally { asking = false; }
  });
  let wasUp = false;
  await listen("service-status", (status) => {
    banner(status);
    if (!booted) bootScreen.service("wait", status.connected ? "Connected" : status.error ? `Starting the service (${status.error})` : "Starting the service...");
    // coming back after losing the service: what happened meanwhile was missed, so start the page over
    if (status.connected && wasUp === false && booted && !page?.canLeave) {
      mount(route);
    }
    wasUp = status.connected;
  });
  await listen("tauri://drag-enter", () => page?.drop && document.body.classList.add("dropping"));
  await listen("tauri://drag-leave", () => document.body.classList.remove("dropping"));
  await listen("tauri://drag-drop", ({ paths }) => {
    document.body.classList.remove("dropping");
    if (paths?.length) page?.drop?.(paths);
  });
}

/* ---------- closing the window ---------- */

async function shutDown() {
  modal({ title: "Shutting down", body: html`<p>Finishing up, saving worlds and stopping servers...</p>`, buttons: [], locked: true });
  attempt(() => invoke("quit"));
}

async function closeFlow() {
  let info;
  try { info = await invoke("can_close"); } catch { return invoke("close_window"); }
  const running = state.servers.filter((s) => s.status !== "stopped").map((s) => s.name).join(", ");
  const scripts = (await invoke("shells", { open: null }).catch(() => [])).filter((x) => x.running && x.id.startsWith("script:"));
  const working = [...state.servers.filter((s) => s.task).map((s) => `${s.task.label} (${s.name})`), ...scripts.map((x) => `${x.name} (${x.detail})`)].join(", ");
  if (info.keepRunning) {
    // nothing would be lost, so there is no reason to leave a background process behind
    if (!info.needsService) return invoke("quit");
    const choice = await modal({
      title: "Adit keeps running in the background",
      body: html`<p>${running ? html`<b>${running}</b> keeps running.` : "Scheduled backups and tasks keep running."} ${working ? html`Adit also keeps working on: ${working}.` : ""} Open Adit again any time to manage ${running ? "it" : "them"}.</p>
        <p class="muted">You can change this in Settings, under Background service.</p>`,
      buttons: [
        { label: "Cancel", value: null },
        { label: running ? "Stop servers and quit" : "Quit completely", value: "quit" },
        { label: "Close window", cls: "go", value: "close" },
      ],
    });
    if (choice === "close") return invoke("close_window", { running });
    if (choice === "quit") return shutDown();
    return;
  }
  const ok = await modal({
    title: running ? "Servers are still running" : "Still working",
    body: html`${working ? html`<p>Adit waits for this to finish first: ${working}.</p>` : ""}${running ? html`<p>Stop ${running} and quit Adit? Worlds are saved first.</p>` : ""}`,
    buttons: [{ label: "Minimize instead", value: "min" }, { label: "Cancel", value: null }, { label: running ? "Stop and quit" : "Finish and quit", cls: "go", value: "quit" }],
  });
  if (ok === "min") appWindow().minimize();
  if (ok === "quit") shutDown();
}

/* ---------- the background service ---------- */

let booted = false;

function banner(status) {
  const box = $("svcBanner");
  box.hidden = status.connected;
  if (!status.connected) {
    render(box, html`${icon("alert")}<span>Lost the connection to the Adit service. Your servers are not affected. Reconnecting${status.error ? html`: ${status.error}` : "..."}</span>`);
  } else {
    outdatedBanner();
  }
}

// asked once each time the window opens; the banner stays for later
let askedRestart = false;
// it floats over the page, so it can be put away until the window is next opened
let putAway = false;

async function askRestart() {
  askedRestart = true;
  const yes = await restartDialog();
  if (yes) attempt(() => invoke("restart_service"));
}

/** Only shows while servers keep an older service alive; an idle one is replaced without asking. */
async function outdatedBanner() {
  if (!(await invoke("service_outdated").catch(() => false)) || putAway) return;
  const box = $("svcBanner");
  render(box, outdatedStrip());
  box.querySelector("button").onclick = askRestart;
  box.querySelector("[data-close]").onclick = () => { putAway = true; box.hidden = true; };
  box.hidden = false;
  // not over the loading screen, which boot() clears before asking again
  if (booted && !askedRestart) askRestart();
}

/* ---------- updates ---------- */

async function checkUpdate() {
  if (!state.settings.checkUpdates) return;
  try {
    state.update = await invoke("update_check");
    offerUpdate();
  } catch {
    // no network or GitHub is down, which is not worth a message
  }
}

/* ---------- boot ---------- */

let started = false, listening = false;

async function boot() {
  bootScreen.show();
  bootScreen.service("wait", "Connecting...");
  if (!started) {
    started = true;
    tooltips();
    motion();
    watchControls();
    chrome();
    layout();
    const stack = $("toasts");
    stack.addEventListener("mouseenter", () => stack.classList.add("open"));
    stack.addEventListener("mouseleave", () => stack.classList.remove("open"));
  }
  bootScreen.gui("ok", "Ready");
  try {
    if (!listening) {
      listening = true;
      await events();
    }
    const [snapshot, system] = await Promise.all([invoke("snapshot"), invoke("system_info")]);
    state.system = system;
    state.servers = snapshot.servers;
    state.settings = snapshot.settings;
    bootScreen.service("ok", "Connected");
    window.addEventListener("hashchange", navigate);
    await navigate();
    booted = true;
    popProblems();
    bootScreen.hide();
    // a window opened after the service connected has missed that news
    outdatedBanner();
    checkUpdate();
  } catch (e) {
    bootScreen.fail(`Could not reach the service: ${e}`, boot);
  }
}

// the webview's own context menu and file drop navigation make no sense in an app
document.addEventListener("contextmenu", (e) => { if (!e.target.closest("input, textarea, .term, .selectable")) e.preventDefault(); });
window.addEventListener("keydown", (e) => {
  if (e.key === "F5" || (e.ctrlKey && e.key.toLowerCase() === "r")) e.preventDefault();
});

boot();
