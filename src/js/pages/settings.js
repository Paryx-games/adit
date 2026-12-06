import { html, icon, el, render, actions, state, invoke, attempt, dialog, gb, openUrl } from "../core.js";
import { THEMES, themePref, setTheme } from "../theme.js";
import { reveal } from "../motion.js";

export function settingsPage(root) {
  let javas = null, alive = true, installing = 0, keyed = null, saving = false;
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Settings</h1></div></div>
    <section class="card"><h2>Appearance</h2><div class="body themes"></div></section>
    <section class="card"><h2>Servers</h2><div class="body form st-form"></div></section>
    <section class="card"><h2>CurseForge</h2><div class="body form st-cf"></div></section>
    <section class="card"><h2>Java runtimes <button class="btn sm" data-act="rescan">${icon("redo")}Rescan</button></h2><ul class="rows st-java"></ul>
      <div class="body row st-get" style="padding-top:0"></div></section>
    <section class="card"><h2>About</h2><div class="body"><div class="setting"><div><b>Adit ${state.system.version}</b><small class="selectable">${state.system.dataDir}</small></div><button class="btn sm" data-act="data">${icon("folder")}Open data folder</button></div></div></section>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);

  function themes() {
    render(q(".themes"), html`${THEMES.map((t) => html`<button class="pick" data-act="theme" data-id="${t.id}" aria-pressed="${t.id === themePref()}"><span class="sw">${t.sw.map((c) => html`<i style="background:${c}"></i>`)}</span><b>${t.label}</b></button>`)}`);
  }
  function form() {
    const s = state.settings, max = state.system.memoryMb || 16384;
    render(q(".st-form"), html`
      <label class="field wide"><span>Default memory for new servers: <b class="st-mem">${gb(s.defaultMemoryMb)} GB</b></span><input type="range" name="mem" min="1024" max="${max - (max % 512)}" step="512" value="${s.defaultMemoryMb}"></label>
      <div class="field wide"><span>Folder for new servers</span><div class="row"><input class="input grow" name="dir" value="${s.serversDir}" placeholder="${state.system.serversDir}" style="width:auto" aria-label="Folder for new servers"><button class="btn" data-act="browse">${icon("folder")}Browse</button></div><small>Existing servers stay where they are.</small></div>
      <div class="setting wide"><div><b>Always confirm stop and restart</b><small>Otherwise Adit only asks while players are online.</small></div><label class="switch"><input type="checkbox" name="confirm" aria-label="Always confirm stop and restart" ${s.confirmStop ? "checked" : ""}><i></i></label></div>`);
  }
  async function save() {
    const settings = {
      defaultMemoryMb: +q('[name="mem"]').value,
      serversDir: q('[name="dir"]').value,
      confirmStop: q('[name="confirm"]').checked,
    };
    if (await attempt(() => invoke("save_settings", { settings }), "Settings saved"))
      state.system = await invoke("system_info");
  }
  function java() {
    render(q(".st-java"), !javas ? html`<li class="muted">Looking for Java...</li>` : javas.length
      ? html`${javas.map((j) => html`<li data-mk="${j.path}"><span class="bi">${icon("cpu")}</span><div class="grow"><b>Java ${j.version}${j.managed ? html`<span class="tag">Downloaded by Adit</span>` : ""}</b><small class="selectable">${j.path}</small></div></li>`)}`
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
  async function load(refresh) {
    javas = null;
    java();
    await attempt(async () => (javas = await invoke("java_list", { refresh })));
    javas ||= [];
    if (alive) java();
  }

  page.addEventListener("input", (e) => { if (e.target.name === "mem") q(".st-mem").textContent = `${gb(+e.target.value)} GB`; });
  page.addEventListener("change", (e) => { if (e.target.name && e.target.name !== "cfkey") save(); });
  page.addEventListener("keydown", (e) => { if (e.key === "Enter" && e.target.name === "cfkey" && e.target.value.trim()) setKey(e.target.value, "CurseForge key saved"); });
  actions(page, {
    theme: (t) => reveal(() => { setTheme(t.dataset.id); themes(); }),
    browse: async () => {
      const path = await dialog.open({ directory: true });
      if (path) { q('[name="dir"]').value = path; save(); }
    },
    rescan: () => load(true),
    cfSave: () => { const key = q('[name="cfkey"]').value.trim(); if (key) setKey(key, "CurseForge key saved"); },
    cfRemove: () => setKey("", "CurseForge key removed"),
    cfConsole: () => openUrl("https://console.curseforge.com/"),
    get: async (t) => {
      installing = +t.dataset.v;
      java();
      await attempt(() => invoke("java_install", { major: installing }), `Java ${installing} installed`);
      installing = 0;
      if (alive) load(false);
    },
    data: () => attempt(() => invoke("reveal", { id: null, what: "data", path: "" })),
  });
  themes();
  form();
  curseforge();
  invoke("curseforge_has_key").then((v) => { keyed = v; if (alive) curseforge(); }).catch(() => {});
  load(false);
  return { theme: themes, destroy() { alive = false; } };
}
