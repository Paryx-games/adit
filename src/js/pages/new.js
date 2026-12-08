import { html, icon, el, render, actions, state, invoke, attempt, dialog, toast, gb, iconPicker, pickPicture, logo, glyph, paint, EULA_URL, actionsForLinks } from "../core.js";
import { enter, enterBlocks, dismiss } from "../motion.js";
import { stepRail, reviewSummary, RULES, ruleMenu, setRules, syncRules, chosenRules } from "../wizard.js";
import { typeOptions, generation, gamemodeOptions, difficultyOptions, readsRuleProperties } from "../worldgen.js";
import { motdEditor } from "../motd.js";

const TYPES = [
  ["paper", "Paper", "Fast and popular. Runs Bukkit and Spigot plugins."],
  ["vanilla", "Vanilla", "The official server from Mojang. Supports datapacks."],
  ["fabric", "Fabric", "Lightweight mod loader for Fabric mods."],
  ["purpur", "Purpur", "Paper with many extra settings."],
  ["neoforge", "NeoForge", "The modern successor to Forge."],
  ["forge", "Forge", "The long running mod loader with a huge library."],
  ["quilt", "Quilt", "Fabric compatible loader with extra features."],
];

const IMPORT_TYPES = [...TYPES.map(([k, l]) => [k, l]), ["custom", "Custom"]];

// flags widely used to smooth out garbage collection pauses (Aikar's flags)
const TUNED = "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 -XX:+UnlockExperimentalVMOptions -XX:+DisableExplicitGC -XX:+AlwaysPreTouch -XX:G1NewSizePercent=30 -XX:G1MaxNewSizePercent=40 -XX:G1HeapRegionSize=8M -XX:G1ReservePercent=20 -XX:G1HeapWastePercent=5 -XX:G1MixedGCCountTarget=4 -XX:InitiatingHeapOccupancyPercent=15 -XX:G1MixedGCLiveThresholdPercent=90 -XX:G1RSetUpdatingPauseTimePercent=5 -XX:SurvivorRatio=32 -XX:+PerfDisableSharedMem -XX:MaxTenuringThreshold=1";

const BASE = { kind: "paper", memory: 4096, slots: 20, gamemode: "survival", difficulty: "normal", world: "normal", structures: true, hardcore: false, motd: "", properties: {}, jvmArgs: "", icon: "grass" };
const PRESETS = [
  ["survival", "Survival", "A classic world with friends.", {}],
  ["creative", "Creative build", "Flat land, flight, no monsters.", { gamemode: "creative", difficulty: "peaceful", world: "flat", structures: false, icon: "sand", properties: { "allow-flight": "true" } }],
  ["hardcore", "Hardcore", "One life, hard difficulty.", { difficulty: "hard", hardcore: true, icon: "nether" }],
  ["void", "Empty void", "Nothing but sky, for skyblocks and maps.", { gamemode: "creative", world: "void", structures: false, icon: "end" }],
  ["minigames", "Minigames", "Adventure mode on a flat arena.", { gamemode: "adventure", difficulty: "peaceful", world: "flat", structures: false, slots: 50, icon: "wood", properties: { "allow-flight": "true", "enable-command-block": "true" } }],
  ["modded", "Modded", "NeoForge with room for a mod pack.", { kind: "neoforge", memory: 6144, icon: "stone", properties: { "allow-flight": "true" } }],
  ["light", "Low-end PC", "Short view distance, less memory.", { memory: 2048, slots: 8, icon: "snow", properties: { "view-distance": "6", "simulation-distance": "4" } }],
  ["busy", "Busy community", "More memory and tuned Java flags.", { memory: 8192, slots: 60, icon: "ocean", jvmArgs: TUNED, properties: { "view-distance": "8", "simulation-distance": "6" } }],
];


const PRESET_ICONS = { survival: "swords", creative: "hammer", hardcore: "skull", void: "cloud", minigames: "gamepad-2", modded: "puzzle", light: "leaf", busy: "castle" };

const STEPS = ["Preset", "Software", "World", "Customise", "Server", "Create"];
const LAST = STEPS.length - 1;
// the step that asks for the name
const NAMED = STEPS.indexOf("Server");
const RULE_KEYS = new Set(RULES.flatMap(([, rules]) => rules.map((r) => r[0])));
const EXPANDED = "adit.new.expanded";
const title = (word) => word.charAt(0).toUpperCase() + word.slice(1);

const memoryField = (value) => {
  const max = state.system.memoryMb || 16384;
  return html`<label class="field wide"><span>Memory: <b class="mem-label">${gb(value)} GB</b></span><input type="range" name="memory" min="1024" max="${max - (max % 512)}" step="512" value="${value}"><small>This computer has ${gb(max)} GB.</small></label>`;
};

const eulaField = html`<label class="check wide"><input type="checkbox" name="eula"><span><b>I agree to the Minecraft EULA</b><small>Required by Mojang to run a server. <a class="link" data-url="${EULA_URL}">Read it</a></small></span></label>`;

export function newPage(root, route = {}) {
  let mode = ["import", "command", "modpack"].includes(route.mode) ? route.mode : "create", preset = "survival", extra = BASE, kind = "paper", picked = "grass", pickedFile = null, versions = [], versionError = "", run = 0, found = null, folder = "", alive = true;
  // the guide shows one step at a time, and Expand shows every setting on one page
  let expanded = localStorage.getItem(EXPANDED) === "1", step = 0, reached = 0;
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">New server</h1><p>Create one, start from a modpack, bring in a folder you already have, or run your own script.</p></div></div>
    <div class="row"><div class="seg"><button data-act="mode" data-k="create" aria-pressed="true">Create</button><button data-act="mode" data-k="modpack" aria-pressed="false">Modpack</button><button data-act="mode" data-k="import" aria-pressed="false">Import existing</button><button data-act="mode" data-k="command" aria-pressed="false">Run a server</button></div><span class="grow"></span><button class="btn sm nw-expand" data-act="expand"></button></div>
    <form class="nw-command" style="display:none" autocomplete="off">
      <section class="card"><h2>Your own server <small>Adit only starts, stops and watches it.</small></h2><div class="body form">
        <label class="field wide"><span>Name</span><input class="input" name="name" maxlength="40" required></label>
        <div class="field wide"><span>Command or script</span><div class="row"><input class="input grow mono" name="command" placeholder="start.bat, run.ps1 or a command" aria-label="Command or script" spellcheck="false" style="width:auto" required><button type="button" class="btn" data-act="pickScript">${icon("file")}Choose file</button></div></div>
        <div class="field wide"><span>Folder to run it in</span><div class="row"><input class="input grow" name="folder" aria-label="Folder to run it in" spellcheck="false" style="width:auto" required><button type="button" class="btn" data-act="pickRunFolder">${icon("folder")}Browse</button></div></div>
        <label class="field"><span>Stop command</span><input class="input mono" name="stopCommand" value="stop" spellcheck="false"><small>Typed into its console. Leave empty to end the process.</small></label>
      </div></section>
      <div class="row" style="justify-content:flex-end"><button class="btn go" type="submit">${icon("plus")}Add server</button></div>
    </form>
    <div class="nw-stage">
    <div class="nw-rail"></div>
    <form class="nw-create" style="display:contents" autocomplete="off" novalidate>
      <section class="card" data-step="0"><h2 tabindex="-1">Preset <small>Fills in the settings below. Change anything afterwards.</small></h2><div class="body"><div class="picks">${PRESETS.map(([k, l, d]) => html`<button type="button" class="pick tint" data-act="preset" data-k="${k}" aria-pressed="${k === preset}"><b>${glyph(PRESET_ICONS[k])}${l}</b><small>${d}</small></button>`)}</div></div></section>
      <section class="card" data-step="1"><h2 tabindex="-1">Software</h2><div class="body"><div class="picks kinds">${TYPES.map(([k, l, d]) => html`<button type="button" class="pick tint" data-act="kind" style="--tint: var(--sw-${k}, var(--contrast))" data-k="${k}" aria-pressed="${k === kind}"><b>${logo(k)}${l}</b><small>${d}</small></button>`)}</div></div></section>
      <section class="card" data-step="4"><h2 tabindex="-1">Server</h2><div class="body form">
        <label class="field"><span>Name</span><input class="input" name="name" maxlength="40" placeholder="survival-smp" required></label>
        <div class="field"><span>Minecraft version</span><select class="input" name="version" aria-label="Minecraft version"></select><label class="check adv"><input type="checkbox" name="snapshots"><small>Show snapshots and pre-releases</small></label></div>
        <div class="field wide"><span>Icon</span>${iconPicker(picked, { server: false })}</div>
        ${memoryField(Math.min(state.settings.defaultMemoryMb || 4096, state.system.memoryMb || 4096))}
        <div class="field wide adv"><label class="check"><input type="checkbox" name="elsewhere"><span><b>Store it somewhere else</b><small>Otherwise it goes in ${state.settings.serversDir || state.system.serversDir}.</small></span></label>
          <div class="row nw-where" hidden style="margin-top:8px"><input class="input grow" name="folder" placeholder="Folder to put the server in" aria-label="Folder to put the server in" spellcheck="false" style="width:auto"><button type="button" class="btn" data-act="pickFolder">${icon("folder")}Browse</button></div></div>
        <label class="field adv"><span>Port</span><input class="input" name="port" type="number" min="1024" max="65535" value="25565" required></label>
        <label class="field"><span>Player slots</span><input class="input" name="slots" type="number" min="1" max="1000" value="20" required></label>
        <label class="field wide adv"><span>Extra Java arguments</span><textarea class="input mono" name="jvm" rows="3" spellcheck="false"></textarea></label>
        <div class="setting wide wz-only"><div><b>Advanced settings</b><small>Snapshots, folder, port and Java arguments.</small></div><label class="switch"><input type="checkbox" name="advanced" aria-label="Advanced settings"><i></i></label></div>
      </div></section>
      <section class="card" data-step="2"><h2 tabindex="-1">World</h2><div class="body form">
        <label class="field"><span>Gamemode</span><select class="input" name="gamemode">${gamemodeOptions("survival")}</select></label>
        <label class="field"><span>Difficulty</span><select class="input" name="difficulty">${difficultyOptions("normal")}</select></label>
        <label class="field"><span>World type</span><select class="input" name="level" aria-label="World type"></select></label>
        <label class="field"><span>Seed</span><input class="input" name="seed" placeholder="Random"></label>
        <label class="check"><input type="checkbox" name="structures" checked><span><b>Structures</b><small>Villages, temples and more.</small></span></label>
        <label class="check"><input type="checkbox" name="hardcore"><span><b>Hardcore</b><small>Death means spectating.</small></span></label>
      </div></section>
      <section class="card" data-step="3"><h2 tabindex="-1">Customise <small>All of this can be changed later.</small></h2><div class="body rl">
        <div class="rl-group"><h3>Message of the day</h3><div class="nw-motd"></div></div>
        ${ruleMenu()}
        <div class="eula-home">${eulaField}</div>
      </div></section>
      <section class="card wz-only" data-step="5"><h2 tabindex="-1">Ready to create</h2><div class="body"><div class="rv-body"></div><div class="rv-eula"></div></div></section>
      <div class="row nw-foot"><button type="button" class="btn nw-back" data-act="wzBack">Back</button><span class="grow"></span><button type="button" class="btn go nw-next" data-act="wzNext">Next</button><button class="btn go nw-submit" type="submit">${icon("download")}Create server</button></div>
    </form>
    </div>
    <div class="nw-modpack" style="display:none">
      <section class="card"><h2>Modpack <small>From Modrinth, or a .mrpack file.</small></h2>
        <div class="body"><div class="row"><input class="input grow pk-q" type="search" placeholder="Search modpacks" aria-label="Search modpacks" spellcheck="false" style="width:auto"><button class="btn" data-act="pickPack">${icon("file")}Choose file</button></div></div>
        <ul class="rows pk-list"></ul></section>
      <form class="pk-form" style="display:contents" autocomplete="off"></form>
    </div>
    <div class="nw-import" style="display:none">
      <section class="card"><h2>Server folder</h2><div class="body"><div class="row"><input class="input grow nw-path" placeholder="Folder containing the server jar" aria-label="Server folder" spellcheck="false" style="width:auto"><button class="btn" data-act="browse">${icon("folder")}Browse</button><button class="btn" data-act="scan">Scan</button></div>
      <p class="muted" style="margin-top:10px">Adit copies this folder into its own servers folder and runs the copy, so the original stays exactly as it is. Stop the server first if something else is running it, so the copy is complete.</p></div></section>
      <form class="nw-form" style="display:contents" autocomplete="off"></form>
    </div>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);
  const create = q(".nw-create");
  const stage = q(".nw-stage");
  const eula = create.querySelector('[name="eula"]').closest("label");
  const eulaHome = eula.parentElement;
  const message = motdEditor({ name: "Your server", max: BASE.slots });
  const area = message.querySelector("textarea");
  area.name = "motd";
  area.maxLength = 200;
  q(".nw-motd").appendChild(message);
  const oldRules = () => readsRuleProperties(create.version.value);
  const section = (i) => create.querySelector(`[data-step="${i}"]`);
  actionsForLinks(page);

  /* ---------- the guide ---------- */

  function summary() {
    const f = create.elements;
    const software = TYPES.find((t) => t[0] === kind)[1];
    const version = create.version.value || versionError || "Loading...";
    const name = f.namedItem("name").value.trim();
    const world = create.level.selectedOptions[0]?.textContent || "";
    const changed = chosenRules(create, oldRules()).words;
    const values = [PRESETS.find((p) => p[0] === preset)[1], software, title(f.gamemode.value), changed.length ? `${changed.length} changed` : "Standard", name];
    const rows = [
      [0, "Preset", values[0]],
      [1, "Software", `${software} ${version}`],
      [2, "World", [title(f.gamemode.value), f.hardcore.checked ? "Hardcore" : title(f.difficulty.value), world].filter(Boolean).join(", ")],
      [3, "Customise", changed.join(", ") || "Standard settings"],
      [NAMED, "Server", `${gb(+f.memory.value)} GB memory, ${f.slots.value} players`],
    ];
    if (f.elsewhere.checked && f.folder.value.trim()) rows.push([NAMED, "Folder", f.folder.value.trim()]);
    return { values, review: { icon: picked === "file" ? "grass" : picked, picture: picked === "file" ? pickedFile?.data : "", title: name || "Unnamed server", detail: `${software} ${version}`, rows } };
  }

  function drawGuide() {
    const guided = !expanded;
    create.classList.toggle("guided", guided);
    create.classList.toggle("advanced", create.elements.advanced.checked);
    syncRules(create, oldRules());
    // the preview of the server list follows the name, icon and slots
    message.querySelector(".mc-name").textContent = create.elements.namedItem("name").value.trim() || "Your server";
    message.querySelector(".mc-count").textContent = `0/${create.elements.slots.value}`;
    const face = message.querySelector(".mc-icon");
    const look = picked === "file" ? "grass" : picked;
    if (face.dataset.icon !== look) { face.dataset.icon = look; paint(message); }
    create.querySelectorAll("[data-step]").forEach((s) => s.classList.toggle("on", +s.dataset.step === step));
    const home = guided ? q(".rv-eula") : eulaHome;
    if (eula.parentElement !== home) home.appendChild(eula);
    q(".nw-back").classList.toggle("off", !guided || step === 0);
    q(".nw-next").classList.toggle("off", !guided || step === LAST);
    q(".nw-submit").classList.toggle("off", guided && step !== LAST);
    const toggle = q(".nw-expand");
    toggle.setAttribute("aria-expanded", expanded);
    render(toggle, html`${icon(expanded ? "chev-d" : "chev-r")}${expanded ? "Fewer details" : "Expand"}`);
    const { values, review } = summary();
    render(q(".nw-rail"), guided ? stepRail(STEPS, values, step, reached) : html``);
    if (guided && step === LAST) render(q(".rv-body"), reviewSummary(review));
  }

  /** A fading copy of the step being left, kept out of the form so its fields are not counted twice. */
  function leaving(old, direction) {
    const ghost = old.cloneNode(true);
    ghost.querySelectorAll("[popover]").forEach((n) => n.remove());
    for (const n of [ghost, ...ghost.querySelectorAll("*")]) for (const a of ["name", "id", "for", "popovertarget", "data-act", "data-step"]) n.removeAttribute(a);
    ghost.classList.add("nw-ghost");
    Object.assign(ghost.style, { top: `${old.offsetTop}px`, left: `${old.offsetLeft}px`, width: `${old.offsetWidth}px` });
    stage.appendChild(ghost);
    paint(ghost);
    dismiss(ghost, [{ opacity: 1, translate: "0px 0px" }, { opacity: 0, translate: `${-direction * 24}px 0px` }]);
  }

  function go(to) {
    // the name is the one thing that has no default, so nothing gets past that step without it
    const name = create.elements.namedItem("name");
    if (to > NAMED && !name.value.trim()) {
      if (step === NAMED) { name.value = ""; return name.reportValidity(); }
      to = NAMED;
    }
    if (to === step) return;
    const direction = Math.sign(to - step);
    leaving(section(step), direction);
    step = to;
    reached = Math.max(reached, step);
    drawGuide();
    const now = section(step);
    enter(now, { x: direction * 24, y: 0 });
    enterBlocks(now, ".pick, .field, .check, .setting, .rv-row");
    (step === NAMED && !name.value ? name : now.querySelector("h2")).focus({ preventScroll: true });
    q(".nw-rail").scrollIntoView({ block: "nearest" });
  }

  let world = "normal";
  function drawWorlds() {
    render(create.level, typeOptions(create.version.value, world));
    create.level.value = [...create.level.options].some((o) => o.value === world) ? world : "normal";
  }

  function drawVersions() {
    const select = create.version;
    const all = create.snapshots.checked;
    const list = versions.filter((v) => all || v.stable);
    render(select, versionError ? html`<option value="">${versionError}</option>`
      : list.length ? html`${list.map((v) => html`<option>${v.id}</option>`)}` : html`<option value="">Loading...</option>`);
    q('.nw-create [type="submit"]').disabled = !list.length;
    drawWorlds();
    drawGuide();
  }
  async function loadVersions() {
    const mine = ++run;
    versions = [];
    versionError = "";
    drawVersions();
    try {
      const got = await invoke("versions", { kind });
      if (mine !== run || !alive) return;
      versions = got;
    } catch (e) {
      if (mine !== run || !alive) return;
      versionError = "Could not load versions";
      toast(String(e), true);
    }
    drawVersions();
  }

  page.addEventListener("input", (e) => {
    if (e.target.name === "memory") e.target.closest("label").querySelector(".mem-label").textContent = `${gb(+e.target.value)} GB`;
    if (e.target.name === "snapshots") drawVersions();
    if (e.target.name === "version") drawWorlds();
    if (e.target.name === "level") world = e.target.value;
    if (create.contains(e.target)) drawGuide();
  });
  page.addEventListener("change", (e) => { if (create.contains(e.target)) drawGuide(); });
  create.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || expanded || step === LAST || !e.target.matches("input:not([type=checkbox])")) return;
    e.preventDefault();
    go(step + 1);
  });

  create.onsubmit = async (e) => {
    e.preventDefault();
    const f = create;
    const button = f.querySelector('[type="submit"]');
    if (button.disabled) return;
    if (!expanded && step !== LAST) return go(step + 1);
    const bad = [...f.elements].find((x) => x.willValidate && !x.validity.valid);
    if (bad) {
      // an invalid field the guide is not showing is only reachable with everything open
      if (!expanded && bad.closest(".adv") && !f.elements.advanced.checked) setExpanded(true);
      else if (!expanded) go(+bad.closest("[data-step]").dataset.step);
      return bad.reportValidity();
    }
    if (!f.eula.checked) return toast("Agree to the Minecraft EULA to create a server", true);
    button.disabled = true;
    const request = {
      name: f.elements.name.value, kind, mcVersion: f.version.value, memoryMb: +f.memory.value, port: +f.port.value, icon: picked === "file" ? "grass" : picked,
      motd: f.motd.value, maxPlayers: +f.slots.value, onlineMode: f.elements.namedItem("rule-online-mode").checked, gamemode: f.gamemode.value,
      difficulty: f.difficulty.value, seed: f.seed.value, levelType: generation(f.level.value, f.version.value).levelType, acceptEula: true,
      jvmArgs: f.jvm.value.trim(), folder: f.elsewhere.checked ? f.folder.value.trim() : "",
      properties: {
        // the menu decides everything it offers, so a preset cannot override a switch turned back
        ...Object.fromEntries(Object.entries(extra.properties).filter(([k]) => !RULE_KEYS.has(k))),
        ...chosenRules(f, readsRuleProperties(f.version.value)).properties,
        "generate-structures": String(f.structures.checked),
        hardcore: String(f.hardcore.checked),
        ...(generation(f.level.value, f.version.value).generatorSettings ? { "generator-settings": generation(f.level.value, f.version.value).generatorSettings } : {}),
      },
    };
    await attempt(async () => {
      const id = await invoke("create_server", { request });
      if (picked === "file" && pickedFile) await invoke("server_icon_set", { id, data: pickedFile.data });
      location.hash = `#/server/${id}/overview`;
    });
    button.disabled = false;
  };

  /* ---------- modpacks ---------- */

  let packs = null, pack = null, packRun = 0, packTimer;
  const packForm = q(".pk-form");
  function drawPacks(problem = "") {
    render(q(".pk-list"), packs?.length
      ? html`${packs.map((p) => html`<li data-mk="pack-${p.project_id}">
          <span class="bi lg">${p.icon_url ? html`<img src="${p.icon_url}" alt="" loading="lazy">` : icon("box")}</span>
          <div class="grow"><b>${p.title}</b><small>${p.description}</small><small>by ${p.author}</small></div>
          <button type="button" class="btn sm ${pack?.project === p.project_id ? "" : "go"}" data-act="choosePack" data-project="${p.project_id}" data-title="${p.title}">${pack?.project === p.project_id ? html`${icon("check")}Chosen` : "Choose"}</button>
        </li>`)}`
      : html`<li class="muted">${problem || (packs ? "No modpacks found." : "Searching...")}</li>`);
  }
  async function searchPacks() {
    const mine = ++packRun;
    packs = null;
    drawPacks();
    try {
      const got = await invoke("modpack_search", { query: q(".pk-q").value, offset: 0 });
      if (mine !== packRun || !alive) return;
      packs = got.hits;
      drawPacks();
    } catch (e) {
      if (mine !== packRun || !alive) return;
      packs = [];
      drawPacks(String(e));
    }
  }
  q(".pk-q").oninput = () => { clearTimeout(packTimer); packTimer = setTimeout(searchPacks, 350); };
  function choose(next) {
    pack = next;
    const max = state.system.memoryMb || 16384;
    render(packForm, html`<section class="card"><h2>Details</h2><div class="body form">
      <label class="field wide"><span>Name</span><input class="input" name="name" maxlength="40" value="${pack.title.slice(0, 40)}" required></label>
      ${memoryField(Math.max(1024, Math.min(6144, max - 2048)))}
      ${eulaField}
    </div></section>
    <div class="row" style="justify-content:flex-end"><button class="btn go" type="submit">${icon("download")}Create server</button></div>`);
    // the same form is reused, so a name typed for another pack must not stay
    packForm.elements.namedItem("name").value = pack.title.slice(0, 40);
    if (packs) drawPacks();
    enterBlocks(packForm);
    packForm.elements.namedItem("name").focus();
  }
  packForm.onsubmit = async (e) => {
    e.preventDefault();
    const f = packForm;
    if (!f.eula.checked) return toast("Agree to the Minecraft EULA to create a server", true);
    const button = f.querySelector('[type="submit"]');
    button.disabled = true;
    const request = { name: f.elements.namedItem("name").value, memoryMb: +f.memory.value, acceptEula: true, project: pack.project, path: pack.path };
    await attempt(async () => {
      const id = await invoke("create_from_modpack", { request });
      location.hash = `#/server/${id}/overview`;
    });
    button.disabled = false;
  };

  const importForm = q(".nw-form");
  function drawImport() {
    if (!found) return render(importForm, html``);
    render(importForm, html`<section class="card"><h2>Details</h2><div class="body form">
      <label class="field"><span>Name</span><input class="input" name="name" maxlength="40" value="${found.name}" required></label>
      <label class="field"><span>Server jar</span><select class="input" name="jar">${found.jars.map((j) => html`<option ${j === found.jar ? "selected" : ""}>${j}</option>`)}</select></label>
      <label class="field"><span>Software</span><select class="input" name="kind">${IMPORT_TYPES.map(([k, l]) => html`<option value="${k}" ${k === found.kind ? "selected" : ""}>${l}</option>`)}</select></label>
      <label class="field"><span>Minecraft version</span><input class="input" name="version" value="${found.mcVersion}" placeholder="1.21.4"><small>${found.mcVersion ? `Detected from ${found.mcVersionSource}. Picks the right Java and filters Modrinth.` : "Could not be worked out from the folder. Enter it so Adit picks the right Java."}</small></label>
      <div class="field wide"><span>Icon</span>${iconPicker(picked)}</div>
      ${memoryField(Math.min(state.settings.defaultMemoryMb || 4096, state.system.memoryMb || 4096))}
      ${found.eula ? "" : eulaField}
    </div></section>
    <section class="card"><h2>Keep the original in step <span class="chip">${icon("folder")}Imported from this PC</span></h2><div class="body">
      <p class="muted" style="margin-bottom:10px">Optional. You can change these later in the server's options, or sync by hand. A sync only adds or replaces newer files and never deletes anything.</p>
      <label class="check"><input type="checkbox" name="pushOnStop"><span><b>Copy changes back after the server stops</b><small>Only after a clean stop, never after a crash.</small></span></label>
      <label class="check"><input type="checkbox" name="pullOnStart"><span><b>Pick up changes before the server starts</b><small>Copies files that are newer in the original folder.</small></span></label>
    </div></section>
    <div class="row" style="justify-content:flex-end"><button class="btn go" type="submit">${icon("download")}Copy and add server</button></div>`);
  }
  async function scan() {
    folder = q(".nw-path").value.trim();
    if (!folder) return;
    found = null;
    await attempt(async () => (found = await invoke("inspect_folder", { path: folder })));
    if (alive) { drawImport(); enterBlocks(importForm); }
  }
  q(".nw-path").addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); scan(); } });
  importForm.onsubmit = async (e) => {
    e.preventDefault();
    const f = importForm;
    const request = {
      path: folder, name: f.elements.name.value, jar: f.jar.value, kind: f.kind.value, mcVersion: f.version.value,
      memoryMb: +f.memory.value, icon: picked === "file" ? "grass" : picked, acceptEula: !!f.eula?.checked,
      sync: { pushOnStop: f.pushOnStop.checked, pullOnStart: f.pullOnStart.checked },
    };
    await attempt(async () => {
      const id = await invoke("import_server", { request });
      if (picked === "file" && pickedFile) await invoke("server_icon_set", { id, data: pickedFile.data });
      location.hash = `#/server/${id}/overview`;
    });
  };

  const pressed = (act, value) => page.querySelectorAll(`[data-act="${act}"]`).forEach((b) => b.setAttribute("aria-pressed", b.dataset[act === "icon" ? "iconName" : "k"] === value));

  function applyPreset(name) {
    preset = name;
    extra = { ...BASE, ...PRESETS.find((p) => p[0] === name)[3] };
    const f = create.elements;
    const max = state.system.memoryMb || 16384;
    // only a preset that asks for its own amount overrides the default from Settings
    const wanted = PRESETS.find((p) => p[0] === name)[3].memory ?? (state.settings.defaultMemoryMb || BASE.memory);
    f.memory.value = Math.min(wanted, max - (max % 512));
    f.memory.closest("label").querySelector(".mem-label").textContent = `${gb(+f.memory.value)} GB`;
    f.slots.value = extra.slots;
    f.jvm.value = extra.jvmArgs;
    setRules(create, extra.properties);
    f.gamemode.value = extra.gamemode;
    f.difficulty.value = extra.difficulty;
    f.structures.checked = extra.structures;
    f.hardcore.checked = extra.hardcore;
    world = extra.world;
    picked = extra.icon;
    pressed("preset", preset);
    pressed("icon", picked);
    if (kind !== extra.kind) {
      kind = extra.kind;
      pressed("kind", kind);
      loadVersions();
    } else drawWorlds();
    drawGuide();
  }

  function setExpanded(next) {
    expanded = next;
    localStorage.setItem(EXPANDED, next ? "1" : "0");
    drawGuide();
    enterBlocks(create);
  }

  const script = q(".nw-command");
  script.onsubmit = async (e) => {
    e.preventDefault();
    const f = script.elements;
    const request = { name: f.namedItem("name").value, command: f.command.value, folder: f.folder.value, stopCommand: f.stopCommand.value };
    try {
      const id = await invoke("add_command_server", { request });
      location.hash = `#/server/${id}/overview`;
    } catch (err) {
      toast(String(err), true);
    }
  };

  function setMode(next, animate) {
    mode = next;
    page.querySelectorAll('[data-act="mode"]').forEach((b) => b.setAttribute("aria-pressed", b.dataset.k === mode));
    stage.style.display = mode === "create" ? "" : "none";
    q(".nw-expand").hidden = mode !== "create";
    q(".nw-import").style.display = mode === "import" ? "contents" : "none";
    q(".nw-modpack").style.display = mode === "modpack" ? "contents" : "none";
    if (mode === "modpack" && !packs) searchPacks();
    script.style.display = mode === "command" ? "contents" : "none";
    if (animate) enterBlocks({ create: stage, modpack: q(".nw-modpack"), import: q(".nw-import"), command: script }[mode]);
  }
  setMode(mode, false);

  actions(page, {
    // the second half of a double click would land on whatever the next step put there
    preset: (t, e) => {
      if (expanded) return applyPreset(t.dataset.k);
      if (e.detail > 1) return;
      // picking the same preset again keeps what was changed since
      if (t.dataset.k !== preset) applyPreset(t.dataset.k);
      go(step + 1);
    },
    mode: (t) => setMode(t.dataset.k, true),
    kind: (t, e) => {
      if (!expanded && e.detail > 1) return;
      if (t.dataset.k !== kind) {
        kind = t.dataset.k;
        pressed("kind", kind);
        loadVersions();
      }
      if (!expanded) go(step + 1);
    },
    expand: () => setExpanded(!expanded),
    wzStep: (t) => go(+t.dataset.stepTo),
    wzBack: () => go(step - 1),
    wzNext: (t, e) => { if (e.detail <= 1) go(step + 1); },
    icon: async (t) => {
      const choice = t.dataset.iconName;
      if (choice === "file") {
        const file = await pickPicture();
        if (!file) return;
        pickedFile = file;
        t.dataset.tip = `Local file: ${file.name}`;
        t.querySelector(".blank")?.replaceChildren(Object.assign(new Image(), { src: file.data, width: 34, height: 34, alt: "" }));
      } else if (choice === "server" && !(await invoke("folder_icon", { path: folder }))) {
        return toast("That folder has no server-icon.png", true);
      }
      picked = choice;
      pressed("icon", picked);
      drawGuide();
    },
    browse: async () => {
      const path = await dialog.open({ directory: true, title: "Select a server folder" });
      if (path) { q(".nw-path").value = path; scan(); }
    },
    pickFolder: async () => {
      const path = await dialog.open({ directory: true, title: "Folder to put the server in" });
      if (path) { create.folder.value = path; drawGuide(); }
    },
    pickScript: async () => {
      const path = await dialog.open({ title: "Choose the script that starts the server", filters: [{ name: "Scripts", extensions: ["bat", "cmd", "ps1", "sh", "exe"] }, { name: "All files", extensions: ["*"] }] });
      if (!path) return;
      const cut = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
      const file = path.slice(cut + 1);
      script.elements.folder.value = path.slice(0, cut);
      // a script is run from its own folder, so its name is enough
      script.elements.command.value = /\s/.test(file) ? `"${file}"` : file;
      const name = script.elements.namedItem("name");
      if (!name.value) name.value = path.slice(0, cut).split(/[\\/]/).pop();
    },
    pickRunFolder: async () => {
      const path = await dialog.open({ directory: true, title: "Folder to run it in" });
      if (path) script.elements.folder.value = path;
    },
    scan,
    choosePack: (t) => choose({ project: t.dataset.project, path: "", title: t.dataset.title }),
    pickPack: async () => {
      const path = await dialog.open({ title: "Choose a modpack", filters: [{ name: "Modrinth modpack", extensions: ["mrpack"] }] });
      if (path) choose({ project: "", path, title: path.split(/[\\/]/).pop().replace(/\.mrpack$/i, "") });
    },
  });
  create.elsewhere.onchange = () => { q(".nw-where").hidden = !create.elsewhere.checked; if (create.elsewhere.checked) create.folder.focus(); };

  setRules(create, {});
  loadVersions();
  invoke("suggest_port").then((p) => { if (alive) create.port.value = p; }).catch(() => {});
  return { destroy() { alive = false; clearTimeout(packTimer); } };
}
