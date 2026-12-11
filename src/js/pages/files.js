import { html, icon, el, render, actions, server, invoke, attempt, confirm, ask, popup, dialog, bytes, when, toast, copy, contentName, wanted } from "../core.js";
import { searchField } from "../ui.js";
import { enterBlocks, pulse } from "../motion.js";
import { loadMonaco, languageOf } from "../monaco.js";

const join = (dir, name) => (dir ? `${dir}/${name}` : name);

// folders that have a page of their own for adding things
const HINTS = {
  mods: ["Add mods from the Mods page", "Search Modrinth and CurseForge there, and Adit puts the files in this folder for you."],
  plugins: ["Add plugins from the Plugins page", "Search Modrinth and CurseForge there, and Adit puts the files in this folder for you."],
};
const dismissed = () => new Set(JSON.parse(localStorage.getItem("adit.files.hints") || "[]"));

const ICON_BY_EXT = { jar: "box", zip: "archive" };
const SORTS = {
  name: (a, b) => a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: "base" }),
  size: (a, b) => a.size - b.size,
  modified: (a, b) => a.modified - b.modified,
};

export function filesPage(root, id) {
  let dir = "", entries = [], error = "", alive = true, open = null, monaco = null, ed = null, filter = "";
  let sortKey = localStorage.getItem("adit.files.sort") || "name", sortDir = localStorage.getItem("adit.files.dir") === "desc" ? -1 : 1;
  const selected = new Set();
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Files</h1><p class="selectable">${server(id).dir}</p></div></div>
    <div class="fv-browse" style="display:contents">
      <div class="fv-hint" style="display:contents"></div>
      <div class="row"><div class="path grow"></div>
        ${searchField({ cls: "fv-filter", placeholder: "Filter", label: "Filter files", sm: true, style: "width:180px" })}
        <button class="btn sm stop" data-act="deleteSelected" hidden>${icon("trash")}Delete selected</button>
        <button class="btn sm" data-act="newFile">${icon("file")}New file</button>
        <button class="btn sm" data-act="newFolder">${icon("folder")}New folder</button>
        <button class="btn sm" data-act="upload">${icon("upload")}Add</button>
        <button class="btn sm icon" data-act="refresh" aria-label="Refresh" data-tip="Refresh">${icon("redo")}</button>
        <button class="btn sm icon" data-act="explorer" aria-label="Open in file manager" data-tip="Open in file manager">${icon("external")}</button></div>
      <section class="card" style="padding:6px"><table class="tbl"><thead><tr><th style="width:42px"><input type="checkbox" class="all" aria-label="Select all"></th><th><button class="th" data-act="sort" data-key="name">Name<i></i></button></th><th style="width:100px"><button class="th" data-act="sort" data-key="size">Size<i></i></button></th><th style="width:180px"><button class="th" data-act="sort" data-key="modified">Modified<i></i></button></th><th style="width:52px"></th></tr></thead><tbody></tbody></table></section>
    </div>
    <div class="fv-edit" style="display:none">
      <div class="row"><button class="btn sm" data-act="close">${icon("chev-l")}Back</button><b class="grow fv-name" style="color:var(--contrast)"></b><span class="muted fv-dirty"></span><button class="btn sm" data-act="find" data-tip="Find (Ctrl+F)">${icon("search")}Find</button><button class="btn sm" data-act="wrap" aria-pressed="${localStorage.getItem("adit.files.wrap") === "1"}" data-tip="Wrap long lines">Wrap</button><button class="btn sm" data-act="format" data-tip="Format the document (Shift+Alt+F)">Format</button><button class="btn sm go" data-act="save">${icon("save")}Save</button></div>
      <div class="fv-code" role="group" aria-label="File contents"><div class="nothing">Loading the editor...</div></div>
      <div class="row fv-status muted"><span class="fv-lang"></span><span class="grow"></span><span class="fv-pos"></span></div>
    </div>
  </div>`);
  root.appendChild(page);
  // a banner's "Open start.bat" lands here
  async function openWanted() {
    if (wanted.file?.id !== id) return;
    const { path } = wanted.file;
    wanted.file = null;
    if (await mayDiscard()) edit(path);
  }
  window.addEventListener("adit:file", openWanted);
  queueMicrotask(openWanted);
  const q = (s) => page.querySelector(s);
  const dirty = () => open && ed && ed.getValue() !== open.original;
  const visible = () => entries
    .filter((e) => !filter || e.name.toLowerCase().includes(filter))
    .sort((a, b) => (b.dir - a.dir) || sortDir * SORTS[sortKey](a, b));

  function hint() {
    const box = q(".fv-hint");
    const info = !server(id)?.unmanaged && !dir.includes("/") && HINTS[dir.toLowerCase()];
    if (!info || dismissed().has(dir.toLowerCase())) return render(box, html``);
    render(box, html`<div class="banner progress" role="note">${icon("box")}<div class="grow"><b>${info[0]}</b>${info[1]}</div>
      <a class="btn sm go" href="#/server/${id}/content">Open ${contentName(server(id))}</a><button class="btn sm icon" data-act="hideHint" aria-label="Dismiss" data-tip="Dismiss">${icon("x")}</button></div>`);
  }

  function draw() {
    const parts = dir ? dir.split("/") : [];
    render(q(".path"), html`<button data-act="go" data-path="">${server(id).name}</button>${parts.map((p, i) => html`${icon("chev-r")}<button data-act="go" data-path="${parts.slice(0, i + 1).join("/")}">${p}</button>`)}`);
    q('[data-act="deleteSelected"]').hidden = !selected.size;
    const shown = visible();
    q(".all").checked = shown.length > 0 && shown.every((e) => selected.has(e.name));
    page.querySelectorAll(".th").forEach((b) => { b.querySelector("i").textContent = b.dataset.key === sortKey ? (sortDir > 0 ? " \u2191" : " \u2193") : ""; });
    hint();
    const up = dir ? html`<tr><td></td><td colspan="4"><button class="name" data-act="go" data-path="${parts.slice(0, -1).join("/")}">${icon("chev-l")}<span>..</span></button></td></tr>` : "";
    render(q("tbody"), error
      ? html`${up}<tr><td></td><td colspan="4" class="muted">${error}</td></tr>`
      : html`${up}${shown.map((e) => html`<tr data-mk="${dir}/${e.name}" data-name="${e.name}" data-dir="${e.dir ? 1 : 0}">
          <td><input type="checkbox" class="pick-row" aria-label="Select ${e.name}" ${selected.has(e.name) ? "checked" : ""}></td>
          <td><button class="name" data-act="openRow">${icon(e.dir ? "folder" : ICON_BY_EXT[e.name.split(".").pop().toLowerCase()] || "file", e.dir ? "dir" : "")}<span>${e.name}</span></button></td>
          <td class="muted">${e.dir ? "" : bytes(e.size)}</td><td class="muted">${when(e.modified)}</td>
          <td><button class="btn sm icon" data-act="menu" aria-label="Actions for ${e.name}">${icon("more")}</button></td></tr>`)}
        ${!shown.length ? html`<tr><td></td><td colspan="4" class="muted">${entries.length ? "Nothing matches the filter." : "This folder is empty. Drop files here to add them."}</td></tr>` : ""}`);
  }

  async function load(next = dir) {
    if (next !== dir) { selected.clear(); filter = ""; q(".fv-filter").value = ""; }
    try {
      const list = await invoke("files_list", { id, path: next });
      if (!alive) return;
      dir = next;
      entries = list;
      error = "";
      for (const n of selected) if (!list.some((e) => e.name === n)) selected.delete(n);
    } catch (e) {
      dir = next;
      entries = [];
      error = String(e);
    }
    if (alive) draw();
  }

  function showEditor(on) {
    q(".fv-browse").style.display = on ? "none" : "contents";
    q(".fv-edit").style.display = on ? "contents" : "none";
    enterBlocks(q(on ? ".fv-edit" : ".fv-browse"));
  }
  function mark() { q(".fv-dirty").textContent = dirty() ? "Unsaved changes" : ""; }

  async function edit(path) {
    await attempt(async () => {
      const [file, m] = await Promise.all([invoke("files_read", { id, path }), loadMonaco()]);
      monaco = m;
      const language = languageOf(path);
      open = { path, modified: file.modified, original: file.content };
      q(".fv-name").textContent = path;
      showEditor(true);
      const box = q(".fv-code");
      box.replaceChildren();
      // the model keeps the file's own line endings, so saving does not rewrite them
      const model = monaco.editor.createModel(file.content, language);
      ed?.dispose();
      ed = monaco.editor.create(box, {
        model, theme: "adit", automaticLayout: true, minimap: { enabled: false }, fontFamily: "'JetBrains Mono', Consolas, monospace",
        fontSize: 13, scrollBeyondLastLine: false, tabSize: 2, wordWrap: localStorage.getItem("adit.files.wrap") === "1" ? "on" : "off",
        formatOnPaste: true, renderWhitespace: "selection", smoothScrolling: true, bracketPairColorization: { enabled: true },
      });
      ed.onDidChangeModelContent(mark);
      ed.onDidChangeCursorPosition((e) => { q(".fv-pos").textContent = `Line ${e.position.lineNumber}, column ${e.position.column}`; });
      ed.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => save());
      q(".fv-lang").textContent = `${language}${model.getEOL() === "\r\n" ? " - CRLF" : " - LF"}`;
      mark();
      ed.focus();
    });
  }

  function closeEditor() {
    const model = ed?.getModel();
    ed?.dispose();
    model?.dispose();
    ed = null;
    open = null;
  }

  async function save() {
    if (!open || !ed) return false;
    const content = ed.getValue();
    try {
      open.modified = await invoke("files_write", { id, path: open.path, content, expected: open.modified });
    } catch (e) {
      if (!String(e).includes("changed on disk")) { toast(String(e), true); return false; }
      if (!(await confirm("File changed", "It was modified on disk since you opened it. Overwrite it with your version?", "Overwrite", true))) return false;
      if (!(await attempt(async () => (open.modified = await invoke("files_write", { id, path: open.path, content, expected: null }))))) return false;
    }
    open.original = content;
    mark();
    pulse(q('[data-act="save"]'));
    toast(server(id).status === "stopped" ? "Saved" : "Saved. A restart may be needed to apply it.");
    return true;
  }

  async function mayDiscard() {
    return !dirty() || confirm("Discard changes", "Your unsaved edits will be lost.", "Discard", true);
  }

  async function remove(names) {
    const what = names.length === 1 ? `"${names[0]}"` : `${names.length} items`;
    if (!(await confirm("Delete", `Move ${what} to the Recycle Bin?`, "Delete", true))) return;
    await attempt(() => invoke("files_delete", { id, paths: names.map((n) => join(dir, n)) }));
    selected.clear();
    load();
  }

  async function create(folder) {
    const name = await ask(folder ? "New folder" : "New file", "Name", "", "Create");
    if (!name) return;
    if (await attempt(() => invoke("files_create", { id, path: dir, name, folder }))) {
      await load();
      if (!folder) edit(join(dir, name));
    }
  }

  async function addPaths(sources) {
    if (open) return toast("Close the editor before adding files", true);
    await attempt(async () => {
      const n = await invoke("files_import", { id, path: dir, sources });
      toast(`Added ${n} file${n === 1 ? "" : "s"}`);
    });
    load();
  }

  page.querySelector(".fv-filter").addEventListener("input", (e) => { filter = e.target.value.trim().toLowerCase(); draw(); });
  const keys = (e) => {
    if (open && e.ctrlKey && e.key.toLowerCase() === "s") { e.preventDefault(); save(); }
    if (!open && e.key === "Delete" && selected.size && !/INPUT|TEXTAREA/.test(document.activeElement?.tagName)) remove([...selected]);
  };
  document.addEventListener("keydown", keys);
  page.addEventListener("change", (e) => {
    if (e.target.classList.contains("all")) {
      selected.clear();
      if (e.target.checked) visible().forEach((x) => selected.add(x.name));
      draw();
    } else if (e.target.classList.contains("pick-row")) {
      const name = e.target.closest("tr").dataset.name;
      e.target.checked ? selected.add(name) : selected.delete(name);
      draw();
    }
  });

  function rowMenu(anchor, tr) {
    const name = tr.dataset.name, isDir = tr.dataset.dir === "1";
    popup(anchor, [
      { label: isDir ? "Open" : "Edit", run: () => (isDir ? load(join(dir, name)) : edit(join(dir, name))) },
      { label: "Rename", run: async () => {
        const next = await ask("Rename", "New name", name, "Rename");
        if (next && next !== name) { await attempt(() => invoke("files_rename", { id, path: join(dir, name), name: next })); load(); }
      } },
      { label: "Copy path", run: () => copy(join(dir, name)) },
      { label: "Show in file manager", run: () => attempt(() => invoke("reveal", { id, what: "server", path: join(dir, name) })) },
      { label: "Delete", danger: true, run: () => remove([name]) },
    ]);
  }
  page.addEventListener("contextmenu", (e) => {
    const tr = e.target.closest("tbody tr[data-name]");
    if (!tr || open) return;
    e.preventDefault();
    rowMenu({ getBoundingClientRect: () => ({ left: e.clientX, right: e.clientX, top: e.clientY, bottom: e.clientY, width: 0, height: 0 }) }, tr);
  });
  page.addEventListener("dblclick", (e) => {
    const tr = e.target.closest("tbody tr[data-name]");
    if (tr && !e.target.closest("button, input")) tr.querySelector(".name")?.click();
  });

  actions(page, {
    go: (t) => load(t.dataset.path),
    openRow: (t) => {
      const tr = t.closest("tr");
      const path = join(dir, tr.dataset.name);
      tr.dataset.dir === "1" ? load(path) : edit(path);
    },
    menu: (t) => rowMenu(t, t.closest("tr")),
    deleteSelected: () => remove([...selected]),
    newFile: () => create(false),
    newFolder: () => create(true),
    refresh: () => load(),
    explorer: () => attempt(() => invoke("reveal", { id, what: "server", path: dir })),
    upload: (t) => popup(t, [
      { label: "Add files", run: async () => { const p = await dialog.open({ multiple: true }); if (p) addPaths([].concat(p)); } },
      { label: "Add a folder", run: async () => { const p = await dialog.open({ directory: true }); if (p) addPaths([p]); } },
    ]),
    save,
    sort: (t) => {
      sortDir = sortKey === t.dataset.key ? -sortDir : 1;
      sortKey = t.dataset.key;
      localStorage.setItem("adit.files.sort", sortKey);
      localStorage.setItem("adit.files.dir", sortDir > 0 ? "asc" : "desc");
      draw();
    },
    hideHint: () => {
      localStorage.setItem("adit.files.hints", JSON.stringify([...dismissed(), dir.toLowerCase()]));
      hint();
    },
    format: async () => {
      const action = ed?.getAction("editor.action.formatDocument");
      if (!action?.isSupported()) return toast("This type of file has no formatter", true);
      await action.run();
    },
    wrap: (t) => {
      const on = ed?.getOption(monaco.editor.EditorOption.wordWrap) !== "on";
      ed?.updateOptions({ wordWrap: on ? "on" : "off" });
      localStorage.setItem("adit.files.wrap", on ? "1" : "0");
      t.setAttribute("aria-pressed", on);
    },
    find: () => ed?.getAction("actions.find")?.run(),
    close: async () => {
      if (!(await mayDiscard())) return;
      closeEditor();
      showEditor(false);
      load();
    },
  });

  load("");
  return {
    canLeave: mayDiscard,
    drop: addPaths,
    destroy() { alive = false; closeEditor(); document.removeEventListener("keydown", keys); window.removeEventListener("adit:file", openWanted); },
  };
}
