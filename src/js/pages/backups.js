import { html, icon, el, render, actions, server, invoke, attempt, confirm, modal, bytes, when, banners, bannerActions } from "../core.js";

const KIND = { manual: "Manual", auto: "Automatic", safety: "Safety copy" };
const INTERVALS = [[0, "Off"], [1, "Every hour"], [3, "Every 3 hours"], [6, "Every 6 hours"], [12, "Every 12 hours"], [24, "Every day"], [168, "Every week"]];

export function backupsPage(root, id) {
  let list = null, error = "", alive = true, busy = !!server(id).task;
  const plan = server(id).backups;
  const page = el(html`<div style="display:contents">
    <div class="bv-banners" style="display:contents"></div>
    <div class="head"><div class="grow"><h1 class="title">Backups</h1><p class="bv-sub"></p></div>
      <button class="btn go" data-act="create">${icon("plus")}Create backup</button></div>
    <section class="card"><h2>Schedule <small>runs while Adit is open</small></h2><div class="body form" style="grid-template-columns:repeat(3,minmax(0,1fr))">
      <label class="field"><span>Automatic backups</span><select class="input" name="interval">${INTERVALS.map(([h, l]) => html`<option value="${h}" ${h === plan.intervalHours ? "selected" : ""}>${l}</option>`)}</select></label>
      <label class="field"><span>Automatic backups kept</span><input class="input" name="keep" type="number" min="1" max="100" value="${plan.keep}"></label>
      <label class="field"><span>What to save</span><select class="input" name="scope"><option value="full" ${plan.scope === "full" ? "selected" : ""}>Whole server</option><option value="world" ${plan.scope === "world" ? "selected" : ""}>Worlds only</option></select></label>
    </div></section>
    <section class="card"><ul class="rows bv-list"></ul></section>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);

  function draw() {
    const s = server(id);
    render(q(".bv-banners"), html`${banners(s)}`);
    q('[data-act="create"]').disabled = !!s.task || !s.installed || s.status === "starting" || s.status === "stopping";
    const size = list?.reduce((a, b) => a + b.size, 0) || 0;
    q(".bv-sub").textContent = list ? `${list.length} backup${list.length === 1 ? "" : "s"} · ${bytes(size)}` : "";
    const dis = s.task ? "disabled" : "";
    render(q(".bv-list"), !list
      ? html`<li class="muted">${error || "Loading..."}</li>`
      : list.length
        ? html`${list.map((b) => html`<li data-mk="${b.id}"><span class="bi">${icon("archive")}</span>
            <div class="grow"><b>${b.name}<span class="tag">${KIND[b.kind] || b.kind}</span></b><small>${when(b.created)} · ${bytes(b.size)} · ${b.scope === "world" ? "Worlds only" : "Whole server"}</small></div>
            <button class="btn sm" data-act="restore" data-bid="${b.id}" ${dis || (s.status !== "stopped" ? "disabled" : "")} ${s.status !== "stopped" ? html`data-tip="Stop the server to restore"` : ""}>Restore</button>
            <button class="btn sm icon" data-act="show" data-bid="${b.id}" aria-label="Show file" data-tip="Show file">${icon("folder")}</button>
            <button class="btn sm icon" data-act="remove" data-bid="${b.id}" ${dis} aria-label="Delete backup" data-tip="Delete">${icon("trash")}</button></li>`)}`
        : html`<li class="muted">No backups yet.</li>`);
  }

  async function load() {
    try {
      list = await invoke("backups_list", { id });
      error = "";
    } catch (e) {
      list = null;
      error = String(e);
    }
    if (alive) draw();
  }

  page.addEventListener("change", (e) => {
    if (!e.target.name) return;
    const v = (n) => q(`[name="${n}"]`).value;
    const next = { intervalHours: +v("interval"), keep: Math.max(1, +v("keep") || 1), scope: v("scope"), lastAuto: 0 };
    attempt(() => invoke("update_server", { id, patch: { backups: next } }), "Schedule saved");
  });

  actions(page, {
    ...bannerActions,
    create: async () => {
      const req = await modal({
        title: "Create backup",
        body: html`<div style="display:grid;gap:12px"><label class="field"><span>Name</span><input class="input" name="n" value="Manual backup" maxlength="80"></label>
          <label class="field"><span>What to save</span><select class="input" name="s"><option value="full">Whole server</option><option value="world">Worlds only</option></select></label></div>`,
        buttons: [{ label: "Cancel", value: null }, { label: "Create", cls: "go", submit: true, value: (n) => ({ name: n.querySelector("[name=n]").value, scope: n.querySelector("[name=s]").value }) }],
      });
      if (!req) return;
      await attempt(() => invoke("backup_create", { id, ...req }), "Backup created");
      load();
    },
    restore: async (t) => {
      const b = list.find((x) => x.id === t.dataset.bid);
      const what = b.scope === "world" ? "worlds" : "server files";
      if (!(await confirm("Restore backup", `Replace the current ${what} with "${b.name}" from ${when(b.created)}? A safety copy of the current files is made first.`, "Restore"))) return;
      await attempt(() => invoke("backup_restore", { id, backup: b.id }), "Backup restored");
      load();
    },
    remove: async (t) => {
      const b = list.find((x) => x.id === t.dataset.bid);
      if (!(await confirm("Delete backup", `"${b.name}" from ${when(b.created)} will be permanently deleted.`, "Delete", true))) return;
      await attempt(() => invoke("backup_delete", { id, backup: b.id }));
      load();
    },
    show: (t) => attempt(() => invoke("reveal", { id, what: "backup", path: t.dataset.bid })),
  });

  load();
  return {
    state() {
      const now = !!server(id).task;
      if (busy && !now) load();
      busy = now;
      draw();
    },
    task: draw,
    destroy() { alive = false; },
  };
}
