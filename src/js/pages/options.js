import { html, icon, el, render, actions, server, state, invoke, attempt, confirm, modal, dialog, toast, gb, ICONS, banners, bannerActions, powerActions } from "../core.js";

// settings shown with friendly controls; anything else is in the full list below
const FIELDS = [
  ["motd", "Message of the day", "text", "Shown in the multiplayer server list", true],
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
const ALWAYS = ["motd", "server-port", "max-players", "gamemode", "difficulty", "online-mode", "white-list"];
const AIKAR = "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 -XX:+UnlockExperimentalVMOptions -XX:+DisableExplicitGC -XX:+AlwaysPreTouch -XX:G1NewSizePercent=30 -XX:G1MaxNewSizePercent=40 -XX:G1HeapRegionSize=8M -XX:G1ReservePercent=20 -XX:G1HeapWastePercent=5 -XX:G1MixedGCCountTarget=4 -XX:InitiatingHeapOccupancyPercent=15 -XX:G1MixedGCLiveThresholdPercent=90 -XX:G1RSetUpdatingPauseTimePercent=5 -XX:SurvivorRatio=32 -XX:+PerfDisableSharedMem -XX:MaxTenuringThreshold=1";

export function optionsPage(root, id) {
  let props = {}, javas = [], versions = null, alive = true;
  const changedProps = {}, changedServer = {};
  const s0 = server(id);
  const page = el(html`<div style="display:contents">
    <div class="ob-banners" style="display:contents"></div>
    <div class="head"><div class="grow"><h1 class="title">Options</h1><p class="ob-sub"></p></div></div>
    <div class="ob-body" style="display:contents"><div class="nothing">Loading...</div></div>
    <div class="savebar" hidden><span class="grow ob-note"></span><button class="btn sm" data-act="reset">Discard</button><button class="btn sm go" data-act="save">${icon("save")}Save changes</button></div>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);
  const dirty = () => Object.keys(changedProps).length + Object.keys(changedServer).length > 0;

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
        <label class="field"><span>Public address</span><input class="input" data-key="publicAddress" value="${s.publicAddress}" placeholder="play.example.net"><small>Shown on the overview for sharing. Port forwarding is set up on your router.</small></label>
        <div class="field wide"><span>Icon</span><div class="iconpick">${ICONS.map((i) => html`<button data-act="icon" data-icon-name="${i}" aria-pressed="${i === s.icon}" aria-label="${i}"><canvas data-icon="${i}"></canvas></button>`)}</div></div>
        <div class="wide">
          ${[["autoStart", "Start with Adit", "Boot this server when the app opens."], ["autoRestart", "Restart after a crash", "Gives up after three crashes in ten minutes."], ["monitoring", "Live monitoring", "TPS and player locations over RCON, protected by a random password. Applies on the next start."]].map(([k, l, h]) => html`<div class="setting"><div><b>${l}</b><small>${h}</small></div><label class="switch"><input type="checkbox" data-key="${k}" aria-label="${l}" ${s[k] ? "checked" : ""}><i></i></label></div>`)}
        </div></div></section>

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

      ${s.kind !== "custom" ? html`<section class="card"><h2>Software <small>${s.kindLabel} ${s.mcVersion}${s.build ? ` · build ${s.build}` : ""}</small></h2><div class="body">
        <p class="muted" style="margin-bottom:10px">Changing version backs the server up first. Going back to an older version can corrupt a world.</p>
        <div class="row"><select class="input ob-version" style="width:220px" aria-label="Version"><option>Loading versions...</option></select>
        <button class="btn" data-act="version" disabled>${icon("download")}Install version</button></div></div></section>` : ""}

      <section class="card danger-zone"><h2>Danger zone</h2><div class="body">
        <div class="setting"><div><b>Force kill</b><small>Ends a frozen server without saving.</small></div><button class="btn sm stop" data-act="kill" data-id="${id}" ${s.status === "stopped" ? "disabled" : ""}>Force kill</button></div>
        <div class="setting"><div><b>Remove server</b><small>${s.imported ? "Takes it out of Adit. You choose whether the files stay." : "Deletes this server. Files go to the Recycle Bin."}</small></div><button class="btn sm danger" data-act="delete" ${s.status !== "stopped" ? "disabled" : ""}>${icon("trash")}Remove</button></div>
      </div></section>`);
    loadVersions();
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
    } else if (t.dataset.key) {
      const key = t.dataset.key;
      let v = t.type === "checkbox" ? t.checked : t.value;
      if (key === "memoryMb" || key === "javaMajor") v = +v;
      if (key === "memoryMb") q(".ob-mem").textContent = `${gb(v)} GB`;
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
    for (const k in changedProps) delete changedProps[k];
    for (const k in changedServer) delete changedServer[k];
    body();
    bar();
  }

  async function save() {
    const ok = await attempt(async () => {
      if (Object.keys(changedServer).length) await invoke("update_server", { id, patch: changedServer });
      if (Object.keys(changedProps).length) await invoke("set_properties", { id, changes: changedProps });
    }, "Saved");
    if (ok) await load();
    return ok;
  }

  actions(page, {
    ...bannerActions,
    kill: powerActions.kill,
    icon: (t) => {
      page.querySelectorAll(".iconpick button").forEach((b) => b.setAttribute("aria-pressed", b === t));
      const v = t.dataset.iconName;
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
    reset: load,
    save,
    version: async () => {
      const v = q(".ob-version").value, s = server(id);
      if (v === s.mcVersion && s.installed) {
        if (!(await confirm("Reinstall", `Download the latest ${s.kindLabel} build for ${v}?`, "Download"))) return;
      } else if (!(await confirm("Change version", `Install ${s.kindLabel} ${v}? A backup is made first. Older versions may not load a newer world.`, "Install"))) return;
      await attempt(() => invoke("change_version", { id, version: v }), `Now on ${v}`);
      load();
    },
    delete: async () => {
      const s = server(id);
      const choice = await modal({
        title: `Remove ${s.name}`,
        body: html`<p>Type the server name to confirm.</p><input class="input" name="n" autocomplete="off" aria-label="Server name">
          <label class="check" style="margin-top:12px"><input type="checkbox" name="files" ${s.imported ? "" : "checked"}><span><b>Also delete files and backups</b><small>They are moved to the Recycle Bin.</small></span></label>`,
        buttons: [{ label: "Cancel", value: null }, { label: "Remove", cls: "danger", submit: true, value: (n) => {
          if (n.querySelector("[name=n]").value.trim() !== s.name) { toast("The name does not match", true); return undefined; }
          return { deleteFiles: n.querySelector("[name=files]").checked };
        } }],
      });
      if (!choice) return;
      for (const k in changedProps) delete changedProps[k];
      for (const k in changedServer) delete changedServer[k];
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
      // redrawing would throw away edits in progress
      if (!dirty() && (s.status !== status || !!s.task !== task) && javas) body();
      status = s.status;
      task = !!s.task;
    },
    task: refresh,
    async canLeave() {
      return !dirty() || confirm("Discard changes", "Your unsaved options will be lost.", "Discard", true);
    },
    destroy() { alive = false; },
  };
}
