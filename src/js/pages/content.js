import { html, icon, el, render, actions, server, invoke, attempt, confirm, modal, dialog, openUrl, bytes, toast, banners, bannerActions, contentName } from "../core.js";
import { exportMods } from "../clientpack.js";
import { enterBlocks, pulse } from "../motion.js";
import { importFolder } from "../folder.js";

const compact = new Intl.NumberFormat("en", { notation: "compact" });
const SOURCE = { modrinth: "Modrinth", curseforge: "CurseForge" };
const NOUN = { paper: "plugin", purpur: "plugin", fabric: "mod", quilt: "mod", forge: "mod", neoforge: "mod", vanilla: "datapack" };

export function contentPage(root, id) {
  /** Mods and plugins are only read when the server starts, so a running one has to be restarted to use them. */
  function offerRestart(what) {
    const s = server(id);
    if (s.status !== "running" && s.status !== "starting") return;
    toast(`${what} needs a restart to load`, false, { label: "Restart", run: () => attempt(() => invoke("restart_server", { id }), "Restarting") });
  }
  let source = "modrinth", hasKey = null;
  let tab = "installed", listing = null, error = "", checked = false, alive = true;
  let query = "", sort = "relevance", hits = [], total = 0, searching = false, searchError = "", searchRun = 0, timer;
  const guess = NOUN[server(id).kind] || "content";
  const noun = () => listing?.noun || guess;

  const page = el(html`<div style="display:contents">
    <div class="ct-banners" style="display:contents"></div>
    <div class="head"><div class="grow"><h1 class="title">${contentName(server(id))}</h1><p class="ct-sub"></p></div>
      ${contentName(server(id)) === "Mods" ? html`<button class="btn sm" data-act="export">${icon("download")}Export client mods</button>` : ""}
      <button class="btn sm" data-act="add">${icon("upload")}Add file</button>
      <button class="btn sm" data-act="upload">${icon("folder")}Upload folder</button>
      <button class="btn sm" data-act="folder">${icon("external")}Open folder</button></div>
    <div class="row"><div class="seg">
      <button data-act="tab" data-k="installed" aria-pressed="true">Installed</button>
      <button data-act="tab" data-k="browse" aria-pressed="false">Browse</button></div>
      <span class="grow"></span>
      <span class="ct-tools row">
        <button class="btn sm" data-act="check">${icon("redo")}Check for updates</button>
        <button class="btn sm go" data-act="updateAll" hidden>${icon("download")}Update all</button></span></div>
    <div class="ct-installed" style="display:contents">
      <div class="ct-missing" style="display:contents"></div>
      <div class="row"><span class="grow muted ct-count"></span></div>
      <section class="card"><ul class="rows ct-list"></ul></section>
    </div>
    <div class="ct-browse" style="display:none">
      <div class="row"><div class="seg ct-source">
        <button data-act="source" data-k="modrinth" aria-pressed="true">Modrinth</button>
        <button data-act="source" data-k="curseforge" aria-pressed="false">CurseForge</button></div></div>
      <section class="card ct-nokey" style="display:none"><div class="body setting"><div><b>CurseForge needs your own API key</b><small>Create one in the CurseForge developer console, then paste it in Adit's settings.</small></div><a class="btn sm go" href="#/settings">Open settings</a></div></section>
      <div class="row ct-search"><input class="input grow ct-q" type="search" placeholder="Search Modrinth" aria-label="Search Modrinth" spellcheck="false">
        <select class="input ct-sort" style="width:170px" aria-label="Sort by"><option value="relevance">Relevance</option><option value="downloads">Downloads</option><option value="follows">Followers</option><option value="newest">Newest</option><option value="updated">Recently updated</option></select></div>
      <section class="card ct-results"><ul class="rows ct-hits"></ul></section>
      <div class="row" style="justify-content:center"><button class="btn sm" data-act="more" hidden>Load more</button></div>
    </div>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);

  const locked = () => noun() !== "datapack" && server(id).status !== "stopped";

  // warnings Adit was not sure of that the person has waved away, per server
  const dismissKey = `adit.not-needed.${id}`;
  const dismissed = () => {
    try { return JSON.parse(localStorage.getItem(dismissKey)) || []; } catch { return []; }
  };

  function drawInstalled() {
    const s = server(id);
    q(".ct-sub").textContent = `${noun()[0].toUpperCase() + noun().slice(1)}s for ${s.kindLabel} ${s.mcVersion}`
      + (locked() ? ". Stop the server to remove, disable or update files." : noun() !== "datapack" && s.kind !== "custom" ? ". New files load on the next start." : "");
    if (!listing) {
      render(q(".ct-list"), html`<li class="muted">${error || "Reading files..."}</li>`);
      return;
    }
    const hidden = dismissed();
    render(q(".ct-missing"), html`${(listing.missing || []).filter((m) => !(m.unsure && hidden.includes(m.projectId))).map((m) => html`<div class="banner" data-mk="missing-${m.projectId}">${icon("alert")}<div class="grow"><b>${m.title} is ${m.disabledFile ? "turned off" : "missing"}</b>${m.unsure ? `Adit can't tell if your server needs it for ${m.neededBy.join(", ")}.` : `${m.neededBy.join(", ")} may not load without it.`}</div>
      <button class="btn sm go" data-act="need" data-project="${m.projectId}" data-title="${m.title}" data-file="${m.disabledFile || ""}" ${s.task || (m.disabledFile && locked()) ? "disabled" : ""}>${m.disabledFile ? "Turn on" : "Install"}</button>
      ${m.unsure ? html`<button class="btn sm" data-act="notNeeded" data-project="${m.projectId}" data-tip="It may only be needed on players' computers">Dismiss</button>` : ""}</div>`)}`);
    const items = listing.items;
    const updates = items.filter((i) => i.update);
    q(".ct-count").textContent = `${items.length} installed`
      + (listing.curseforgeError ? ` · CurseForge: ${listing.curseforgeError}` : "")
      + (!listing.online ? " · Modrinth is unreachable" : checked ? ` · ${updates.length} update${updates.length === 1 ? "" : "s"} available` : "");
    q('[data-act="updateAll"]').hidden = updates.length < 2;
    q('[data-act="updateAll"]').disabled = locked() || !!s.task;
    const dis = locked() || s.task ? "disabled" : "";
    render(q(".ct-list"), items.length
      ? html`${items.map((it) => html`<li class="${it.enabled ? "" : "off"}" data-mk="${it.file.replace(/\.disabled$/, "")}">
          <span class="bi lg">${it.icon ? html`<img src="${it.icon}" alt="">` : icon("box")}</span>
          <div class="grow"><b>${it.title}</b><small>${[it.version, it.file, bytes(it.size)].filter(Boolean).join(" · ")}</small></div>
          ${it.update ? html`<button class="btn sm go" data-act="update" data-file="${it.file}" ${dis} data-tip="Update to ${it.update.number}">${icon("download")}Update</button>` : ""}
          ${it.url ? html`<button class="btn sm" data-act="page" data-url="${it.url}" data-tip="Open the ${SOURCE[it.source]} page">${icon("external")}${SOURCE[it.source]}</button>` : ""}
          <label class="switch" data-tip="${it.enabled ? "Enabled" : "Disabled"}"><input type="checkbox" data-file="${it.file}" aria-label="Enable ${it.title}" ${it.enabled ? "checked" : ""} ${dis}><i></i></label>
          <button class="btn sm icon" data-act="remove" data-file="${it.file}" ${dis} aria-label="Delete ${it.title}" data-tip="Delete">${icon("trash")}</button>
        </li>`)}`
      : html`<li class="muted">Nothing installed yet. Browse Modrinth or add a file.</li>`);
  }

  function drawHits() {
    const s = server(id);
    const nokey = source === "curseforge" && hasKey === false;
    q(".ct-nokey").style.display = nokey ? "" : "none";
    q(".ct-search").style.display = q(".ct-results").style.display = nokey ? "none" : "";
    q(".ct-q").placeholder = `Search ${SOURCE[source]}`;
    q(".ct-q").setAttribute("aria-label", `Search ${SOURCE[source]}`);
    if (nokey) { q('[data-act="more"]').hidden = true; return; }
    const have = new Set(listing?.items.filter((i) => i.source === source).map((i) => i.projectId));
    q('[data-act="more"]').hidden = searching || hits.length >= total;
    if (!hits.length) {
      render(q(".ct-hits"), html`<li class="muted">${searchError || (searching ? "Searching..." : "No results for this server version.")}</li>`);
      return;
    }
    render(q(".ct-hits"), html`${hits.map((h) => html`<li data-mk="hit-${source}-${h.project_id}">
      <span class="bi lg">${h.icon_url ? html`<img src="${h.icon_url}" alt="" loading="lazy">` : icon("box")}</span>
      <div class="grow"><b>${h.title}<span class="tag">${compact.format(h.downloads)} downloads</span></b><small>${h.description}</small><small>by ${h.author}${h.blocked ? " · only downloadable from CurseForge" : ""}</small></div>
      <button class="btn sm icon" data-act="page" data-url="${h.url}" aria-label="Open on ${SOURCE[source]}" data-tip="Open on ${SOURCE[source]}">${icon("external")}</button>
      ${have.has(h.project_id)
        ? html`<button class="btn sm" disabled>${icon("check")}Installed</button>`
        : h.blocked ? html`<button class="btn sm" data-act="page" data-url="${h.url}">${icon("external")}Get it</button>`
        : html`<button class="btn sm go" data-act="install" data-project="${h.project_id}" data-title="${h.title}" ${s.task ? "disabled" : ""}>${icon("download")}Install</button>`}
    </li>`)}`);
  }

  async function load(check = checked) {
    try {
      const next = await invoke("content_list", { id, checkUpdates: check });
      if (!alive) return;
      listing = next;
      checked = check && next.online;
      error = "";
    } catch (e) {
      listing = null;
      error = String(e);
    }
    if (alive) { drawInstalled(); drawHits(); }
  }

  async function search(append = false) {
    const run = ++searchRun;
    searching = true;
    searchError = "";
    if (!append) hits = [];
    drawHits();
    try {
      if (source === "curseforge") {
        hasKey = await invoke("curseforge_has_key");
        if (run !== searchRun || !alive) return;
        if (!hasKey) { searching = false; return drawHits(); }
      }
      const r = await invoke("content_search", { id, source, query, sort, offset: append ? hits.length : 0 });
      if (run !== searchRun || !alive) return;
      hits = append ? hits.concat(r.hits) : r.hits;
      total = r.total_hits;
    } catch (e) {
      if (run !== searchRun || !alive) return;
      searchError = String(e);
    }
    searching = false;
    drawHits();
  }

  /** Enabled files that stop loading without this one. */
  const dependants = (it) => listing.items.filter((o) => o !== it && o.enabled && it.projectId && o.requires?.includes(it.projectId)).map((o) => o.title);

  /** Shows what comes along with a project. Gives the optional ones picked, or null to call it off. */
  async function review(project, title) {
    // without the list the install still brings what is required, so a failed lookup is not in the way
    const plan = await invoke("content_plan", { id, source, project }).catch(() => null);
    if (!plan || !(plan.required.length || plan.optional.length || plan.clashes.length)) return [];
    return modal({
      title: `Install ${title}`,
      body: html`${plan.clashes.length ? html`<p><b>Does not work with ${plan.clashes.join(", ")}</b>, which you have installed.</p>` : ""}
        ${plan.required.length ? html`<p>Also installs what it needs: <b>${plan.required.map((d) => d.title).join(", ")}</b>.</p>` : ""}
        ${plan.optional.length ? html`<p class="muted">Optional extras:</p>${plan.optional.map((d) => html`<label class="check"><input type="checkbox" value="${d.projectId}"><span><b>${d.title}</b></span></label>`)}` : ""}`,
      buttons: [
        { label: "Cancel", value: null },
        { label: plan.clashes.length ? "Install anyway" : "Install", cls: "go", submit: true, value: (n) => [...n.querySelectorAll("input:checked")].map((box) => box.value) },
      ],
    });
  }

  const update = (it) => invoke("content_update", { id, file: it.file, source: it.source, project: it.projectId, version: it.update.versionId });

  page.addEventListener("change", async (e) => {
    const box = e.target.closest(".ct-list input[type=checkbox]");
    if (!box) return;
    const it = listing.items.find((i) => i.file === box.dataset.file);
    const others = !box.checked && it ? dependants(it) : [];
    if (others.length && !(await confirm("Turn off", `${others.join(", ")} may not load without ${it.title}.`, "Turn off anyway"))) {
      box.checked = true;
      return;
    }
    await attempt(() => invoke("content_toggle", { id, file: box.dataset.file }));
    load();
  });
  q(".ct-q").oninput = (e) => {
    query = e.target.value;
    clearTimeout(timer);
    timer = setTimeout(() => search(), 350);
  };
  q(".ct-sort").onchange = (e) => { sort = e.target.value; search(); };

  actions(page, {
    ...bannerActions,
    tab: (t) => {
      tab = t.dataset.k;
      t.parentElement.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", b === t));
      q(".ct-tools").hidden = tab !== "installed";
      q(".ct-installed").style.display = tab === "installed" ? "contents" : "none";
      q(".ct-browse").style.display = tab === "browse" ? "contents" : "none";
      enterBlocks(q(`.ct-${tab}`));
      if (tab === "browse" && !hits.length) search();
    },
    check: async (t) => {
      t.disabled = true;
      await load(true);
      t.disabled = false;
      if (listing && !listing.online) toast("Modrinth is unreachable", true);
      if (listing?.curseforgeError) toast(`CurseForge: ${listing.curseforgeError}`, true);
    },
    update: async (t) => {
      const it = listing.items.find((i) => i.file === t.dataset.file);
      await attempt(() => update(it), `${it.title} updated`);
      load(true);
    },
    updateAll: async () => {
      const due = listing.items.filter((i) => i.update);
      const ok = await modal({
        title: `Update ${due.length} ${noun()}s`,
        body: html`${due.map((i) => html`<p><b>${i.title}</b> <span class="muted">${i.version} to ${i.update.number}</span></p>`)}`,
        buttons: [{ label: "Cancel", value: null }, { label: "Update all", cls: "go", value: true }],
      });
      if (!ok) return;
      for (const it of due) if (!(await attempt(() => update(it)))) break;
      load(true);
    },
    remove: async (t) => {
      const it = listing.items.find((i) => i.file === t.dataset.file);
      const others = it ? dependants(it) : [];
      const warning = others.length ? ` ${others.join(", ")} may not load without it.` : "";
      if (!(await confirm("Delete file", `Move ${t.dataset.file} to the Recycle Bin?${warning}`, "Delete", true))) return;
      await attempt(() => invoke("content_remove", { id, file: t.dataset.file }));
      load();
    },
    notNeeded: (t) => {
      localStorage.setItem(dismissKey, JSON.stringify([...dismissed(), t.dataset.project]));
      drawInstalled();
    },
    need: async (t) => {
      const { project, title, file } = t.dataset;
      t.disabled = true;
      if (await attempt(() => (file ? invoke("content_toggle", { id, file }) : invoke("content_install", { id, source: "modrinth", project })))) {
        offerRestart(title);
      }
      load();
    },
    install: async (t) => {
      t.disabled = true;
      const extras = await review(t.dataset.project, t.dataset.title);
      if (!extras) {
        t.disabled = false;
        return;
      }
      let added = [];
      const run = async () => {
        added = await invoke("content_install", { id, source, project: t.dataset.project });
        for (const project of extras) added.push(...(await invoke("content_install", { id, source, project })));
      };
      if (await attempt(run)) {
        pulse(t);
        toast(added.length > 1 ? `Installed ${t.dataset.title} and ${added.length - 1} dependencies` : `Installed ${t.dataset.title}`);
        load();
        return offerRestart(t.dataset.title);
      }
      load();
    },
    export: (t) => exportMods(id, t),
    more: () => search(true),
    page: (t) => openUrl(t.dataset.url),
    source: (t) => {
      if (source === t.dataset.k) return;
      source = t.dataset.k;
      q(".ct-source").querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", b === t));
      hits = [];
      total = 0;
      search();
    },
    upload: async () => {
      const picked = await dialog.open({ directory: true, title: "Folder to import from" });
      if (picked) fromFolder(picked);
    },
    folder: () => attempt(() => invoke("reveal", { id, what: "server", path: listing?.folder || "" })),
    add: async () => {
      const ext = noun() === "datapack" ? "zip" : "jar";
      const picked = await dialog.open({ multiple: true, filters: [{ name: `${noun()} files`, extensions: [ext] }] });
      if (picked) addFiles([].concat(picked));
    },
  });

  async function fromFolder(path) {
    if ((await importFolder(id, path)) && alive) load();
  }
  async function addFiles(paths) {
    let added = 0;
    // a single dropped item without a known extension is treated as a folder
    if (paths.length === 1 && !/\.(jar|zip)$/i.test(paths[0])) return fromFolder(paths[0]);
    await attempt(async () => {
      const n = await invoke("content_add", { id, paths });
      toast(`Added ${n} file${n === 1 ? "" : "s"}`);
      added = n;
    });
    load();
    if (added) offerRestart(added === 1 ? "The new file" : "The new files");
  }

  drawInstalled();
  load(false);
  let lastStatus = server(id).status, bannerMarkup = "";
  function refresh() {
    const s = server(id);
    const b = String(html`${banners(s)}`);
    if (b !== bannerMarkup) render(q(".ct-banners"), (bannerMarkup = b));
    if (s.status !== lastStatus) { lastStatus = s.status; drawInstalled(); }
  }
  refresh();
  return {
    state() { refresh(); drawInstalled(); drawHits(); },
    task: refresh,
    drop: addFiles,
    destroy() { alive = false; clearTimeout(timer); },
  };
}
