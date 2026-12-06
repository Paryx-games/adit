import { html, icon, el, render, actions, server, invoke, attempt, confirm, ask, popup, dialog, bytes, when, toast } from "../core.js";
import { enterBlocks, pulse } from "../motion.js";

const join = (dir, name) => (dir ? `${dir}/${name}` : name);

export function filesPage(root, id) {
  let dir = "", entries = [], error = "", alive = true, open = null;
  const selected = new Set();
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Files</h1><p class="selectable">${server(id).dir}</p></div></div>
    <div class="fv-browse" style="display:contents">
      <div class="row"><div class="path grow"></div>
        <button class="btn sm stop" data-act="deleteSelected" hidden>${icon("trash")}Delete selected</button>
        <button class="btn sm" data-act="newFile">${icon("file")}New file</button>
        <button class="btn sm" data-act="newFolder">${icon("folder")}New folder</button>
        <button class="btn sm" data-act="upload">${icon("upload")}Add</button>
        <button class="btn sm icon" data-act="refresh" aria-label="Refresh" data-tip="Refresh">${icon("redo")}</button>
        <button class="btn sm icon" data-act="explorer" aria-label="Open in file manager" data-tip="Open in file manager">${icon("external")}</button></div>
      <section class="card" style="padding:6px"><table class="tbl"><thead><tr><th style="width:42px"><input type="checkbox" class="all" aria-label="Select all"></th><th>Name</th><th style="width:100px">Size</th><th style="width:180px">Modified</th><th style="width:52px"></th></tr></thead><tbody></tbody></table></section>
    </div>
    <div class="fv-edit" style="display:none">
      <div class="row"><button class="btn sm" data-act="close">${icon("chev-l")}Back</button><b class="grow fv-name" style="color:var(--contrast)"></b><span class="muted fv-dirty"></span><button class="btn sm go" data-act="save">${icon("save")}Save</button></div>
      <textarea class="editor" spellcheck="false" aria-label="File contents"></textarea>
    </div>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);
  const editor = q(".editor");
  const dirty = () => open && editor.value !== open.original;

  function draw() {
    const parts = dir ? dir.split("/") : [];
    render(q(".path"), html`<button data-act="go" data-path="">${server(id).name}</button>${parts.map((p, i) => html`${icon("chev-r")}<button data-act="go" data-path="${parts.slice(0, i + 1).join("/")}">${p}</button>`)}`);
    q('[data-act="deleteSelected"]').hidden = !selected.size;
    q(".all").checked = entries.length > 0 && selected.size === entries.length;
    const up = dir ? html`<tr><td></td><td colspan="4"><button class="name" data-act="go" data-path="${parts.slice(0, -1).join("/")}">${icon("chev-l")}<span>..</span></button></td></tr>` : "";
    render(q("tbody"), error
      ? html`${up}<tr><td></td><td colspan="4" class="muted">${error}</td></tr>`
      : html`${up}${entries.map((e) => html`<tr data-mk="${dir}/${e.name}" data-name="${e.name}" data-dir="${e.dir ? 1 : 0}">
          <td><input type="checkbox" class="pick-row" aria-label="Select ${e.name}" ${selected.has(e.name) ? "checked" : ""}></td>
          <td><button class="name" data-act="openRow">${icon(e.dir ? "folder" : "file", e.dir ? "dir" : "")}<span>${e.name}</span></button></td>
          <td class="muted">${e.dir ? "" : bytes(e.size)}</td><td class="muted">${when(e.modified)}</td>
          <td><button class="btn sm icon" data-act="menu" aria-label="Actions for ${e.name}">${icon("more")}</button></td></tr>`)}
        ${!entries.length ? html`<tr><td></td><td colspan="4" class="muted">This folder is empty. Drop files here to add them.</td></tr>` : ""}`);
  }

  async function load(next = dir) {
    if (next !== dir) selected.clear();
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
      const file = await invoke("files_read", { id, path });
      // textareas normalise line endings, so remember the original style
      const crlf = file.content.includes("\r\n");
      editor.value = file.content;
      open = { path, crlf, modified: file.modified, original: editor.value };
      q(".fv-name").textContent = path;
      mark();
      showEditor(true);
      editor.setSelectionRange(0, 0);
      editor.scrollTop = 0;
      editor.focus();
    });
  }

  async function save() {
    if (!open) return false;
    const value = editor.value;
    const content = open.crlf ? value.replace(/\n/g, "\r\n") : value;
    try {
      open.modified = await invoke("files_write", { id, path: open.path, content, expected: open.modified });
    } catch (e) {
      if (!String(e).includes("changed on disk")) { toast(String(e), true); return false; }
      if (!(await confirm("File changed", "It was modified on disk since you opened it. Overwrite it with your version?", "Overwrite", true))) return false;
      if (!(await attempt(async () => (open.modified = await invoke("files_write", { id, path: open.path, content, expected: null }))))) return false;
    }
    open.original = value;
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

  editor.addEventListener("input", mark);
  editor.addEventListener("keydown", (e) => {
    if (e.key === "Tab" && !e.shiftKey) {
      e.preventDefault();
      editor.setRangeText("  ", editor.selectionStart, editor.selectionEnd, "end");
      mark();
    }
  });
  const keys = (e) => {
    if (open && e.ctrlKey && e.key.toLowerCase() === "s") { e.preventDefault(); save(); }
  };
  document.addEventListener("keydown", keys);
  page.addEventListener("change", (e) => {
    if (e.target.classList.contains("all")) {
      selected.clear();
      if (e.target.checked) entries.forEach((x) => selected.add(x.name));
      draw();
    } else if (e.target.classList.contains("pick-row")) {
      const name = e.target.closest("tr").dataset.name;
      e.target.checked ? selected.add(name) : selected.delete(name);
      draw();
    }
  });

  actions(page, {
    go: (t) => load(t.dataset.path),
    openRow: (t) => {
      const tr = t.closest("tr");
      const path = join(dir, tr.dataset.name);
      tr.dataset.dir === "1" ? load(path) : edit(path);
    },
    menu: (t) => {
      const tr = t.closest("tr"), name = tr.dataset.name, isDir = tr.dataset.dir === "1";
      popup(t, [
        { label: isDir ? "Open" : "Edit", run: () => (isDir ? load(join(dir, name)) : edit(join(dir, name))) },
        { label: "Rename", run: async () => {
          const next = await ask("Rename", "New name", name, "Rename");
          if (next && next !== name) { await attempt(() => invoke("files_rename", { id, path: join(dir, name), name: next })); load(); }
        } },
        { label: "Show in file manager", run: () => attempt(() => invoke("reveal", { id, what: "server", path: join(dir, name) })) },
        { label: "Delete", danger: true, run: () => remove([name]) },
      ]);
    },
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
    close: async () => {
      if (!(await mayDiscard())) return;
      open = null;
      showEditor(false);
      load();
    },
  });

  load("");
  return {
    canLeave: mayDiscard,
    drop: addPaths,
    destroy() { alive = false; document.removeEventListener("keydown", keys); },
  };
}
