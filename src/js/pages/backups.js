import { html, icon, el, render, actions, server, invoke, attempt, confirm, modal, bytes, when, toast } from "../core.js";
import { browseBackup } from "../backup-browser.js";

const SCOPE = { world: "Worlds only", full: "Whole server", files: "Some files" };

const KIND = { manual: "Manual", auto: "Automatic", safety: "Safety copy" };
const UNITS = [["minutes", 1], ["hours", 60], ["days", 1440]];
const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

export function backupsPage(root, id) {
  let list = null, error = "", alive = true, busy = !!server(id).task;
  const plan = server(id).backups;
  const every = plan.everyMins || plan.intervalHours * 60;
  const unit = [...UNITS].reverse().find(([, m]) => every && every % m === 0)?.[1] || 60;
  const amount = every ? every / unit : 6;
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Backups</h1><p class="bv-sub"></p></div>
      <button class="btn go" data-act="create">${icon("plus")}Create backup</button></div>
    <section class="card"><h2>When to back up <small>runs while Adit is open</small></h2><div class="body form bv-plan">
      <div class="setting wide"><div><b>Automatic backups</b><small>Saved on their own, newest ones kept.</small></div><label class="switch"><input type="checkbox" name="auto" aria-label="Automatic backups" ${every ? "checked" : ""}><i></i></label></div>
      <div class="field wide bv-more" data-more><span>Back up every</span><div class="row"><input class="input" name="amount" type="number" min="1" max="999" value="${amount}" aria-label="Interval"><select class="input" name="unit" aria-label="Interval unit">${UNITS.map(([n, m]) => html`<option value="${m}" ${m === unit ? "selected" : ""}>${n}</option>`)}</select></div><small>At least 5 minutes.</small></div>
      <fieldset class="field wide" data-more><legend>On</legend><div class="row" style="flex-wrap:wrap">${DAYS.map((d, i) => html`<label class="check"><input type="checkbox" name="day" value="${i}" ${!plan.days.length || plan.days.includes(i) ? "checked" : ""}><span>${d}</span></label>`)}</div></fieldset>
      <div class="setting wide" data-more><div><b>Only at certain hours</b><small>Backups outside this window wait for it.</small></div><label class="switch"><input type="checkbox" name="windowed" aria-label="Only at certain hours" ${plan.from ? "checked" : ""}><i></i></label></div>
      <div class="field wide" data-more data-window><span>Between</span><div class="row"><input class="input" type="time" name="from" value="${plan.from || "02:00"}" aria-label="From"><span>and</span><input class="input" type="time" name="to" value="${plan.to || "06:00"}" aria-label="To"></div></div>
      <label class="field" data-more><span>Players</span><select class="input" name="players"><option value="any" ${plan.players === "any" ? "selected" : ""}>Whether or not anyone is online</option><option value="online" ${plan.players === "online" ? "selected" : ""}>Only while someone is online</option><option value="empty" ${plan.players === "empty" ? "selected" : ""}>Only while nobody is online</option></select></label>
      <div class="setting" data-more><div><b>Skip if nothing changed</b><small>No new copy when no file is newer.</small></div><label class="switch"><input type="checkbox" name="changed" aria-label="Skip if nothing changed" ${plan.onlyChanged ? "checked" : ""}><i></i></label></div>
      <div class="setting wide"><div><b>Also after the server stops</b><small>Only after a clean stop.</small></div><label class="switch"><input type="checkbox" name="onStop" aria-label="Also after the server stops" ${plan.onStop ? "checked" : ""}><i></i></label></div>
      <label class="field"><span>Automatic backups kept</span><input class="input" name="keep" type="number" min="1" max="100" value="${plan.keep}"></label>
      <label class="field" ${server(id).unmanaged ? "hidden" : ""}><span>What to save</span><select class="input" name="scope"><option value="full" ${plan.scope === "full" ? "selected" : ""}>Whole server</option><option value="world" ${plan.scope === "world" ? "selected" : ""}>Worlds only</option></select></label>
      <div class="setting wide"><div><b>Prune old automatic backups</b><small>Removes extras on a timer, not only when a new backup is made. The newest always stays.</small></div><label class="switch"><input type="checkbox" name="prune" aria-label="Prune old automatic backups" ${plan.pruneHours ? "checked" : ""}><i></i></label></div>
      <div class="field" data-prune><span>Prune every (hours)</span><input class="input" name="pruneHours" type="number" min="1" max="720" value="${plan.pruneHours || 24}"></div>
      <div class="field" data-prune><span>Remove older than (days, 0 for never)</span><input class="input" name="maxAge" type="number" min="0" max="3650" value="${plan.maxAgeDays}"></div>
      <div class="row wide" data-prune><button class="btn sm" data-act="pruneNow">${icon("trash")}Prune now</button></div>
    </div></section>
    <section class="card"><ul class="rows bv-list"></ul></section>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);

  function draw() {
    const s = server(id);
    q('[data-act="create"]').disabled = !!s.task || !s.installed || s.status === "starting" || s.status === "stopping";
    const size = list?.reduce((a, b) => a + b.size, 0) || 0;
    q(".bv-sub").textContent = list ? `${list.length} backup${list.length === 1 ? "" : "s"} · ${bytes(size)}` : "";
    const dis = s.task ? "disabled" : "";
    render(q(".bv-list"), !list
      ? html`<li class="muted">${error || "Loading..."}</li>`
      : list.length
        ? html`${list.map((b) => html`<li data-mk="${b.id}"><span class="bi">${icon("archive")}</span>
            <div class="grow"><b>${b.name}<span class="tag">${KIND[b.kind] || b.kind}</span></b><small>${when(b.created)} · ${bytes(b.size)} · ${SCOPE[b.scope] || SCOPE.full}</small></div>
            <button class="btn sm" data-act="browse" data-bid="${b.id}" ${dis} data-tip="Look inside and bring back only some files or folders">${icon("file")}Pick files</button>
            <button class="btn sm" data-act="restore" data-bid="${b.id}" ${dis || (s.status !== "stopped" ? "disabled" : "")} ${s.status !== "stopped" ? html`data-tip="Stop the server to restore"` : ""}>${icon("restore")}Restore</button>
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

  /** Shows only the controls that matter for what is switched on. */
  function layout() {
    const on = q('[name="auto"]').checked;
    page.querySelectorAll("[data-more]").forEach((x) => { x.hidden = !on; });
    q("[data-window]").hidden = !on || !q('[name="windowed"]').checked;
    page.querySelectorAll("[data-prune]").forEach((x) => { x.hidden = !q('[name="prune"]').checked; });
  }
  layout();
  page.addEventListener("change", (e) => {
    if (!e.target.name || !e.target.closest(".bv-plan")) return;
    layout();
    const v = (n) => q(`[name="${n}"]`);
    const days = [...page.querySelectorAll('[name="day"]:checked')].map((x) => +x.value);
    const minutes = v("auto").checked ? Math.max(5, Math.round((+v("amount").value || 1) * +v("unit").value)) : 0;
    const windowed = v("windowed").checked;
    const next = {
      intervalHours: 0, everyMins: minutes, keep: Math.max(1, +v("keep").value || 1), scope: v("scope").value, lastAuto: 0,
      days: days.length === 7 || !days.length ? [] : days,
      from: windowed ? v("from").value : "", to: windowed ? v("to").value : "",
      players: v("players").value, onlyChanged: v("changed").checked, onStop: v("onStop").checked,
      pruneHours: v("prune").checked ? Math.max(1, +v("pruneHours").value || 24) : 0, maxAgeDays: Math.max(0, +v("maxAge").value || 0), lastPrune: 0,
    };
    attempt(() => invoke("update_server", { id, patch: { backups: next } }), "Backup schedule saved");
  });

  actions(page, {
    pruneNow: async () => {
      try {
        const n = await invoke("backups_prune", { id });
        toast(n ? `Removed ${n} old backup${n === 1 ? "" : "s"}` : "Nothing to prune");
        if (n) load();
      } catch (e) { toast(String(e), true); }
    },
    create: async () => {
      const req = await modal({
        title: "Create backup",
        body: html`<div style="display:grid;gap:12px"><label class="field"><span>Name</span><input class="input" name="n" value="Manual backup" maxlength="80"></label>
          <label class="field" ${server(id).unmanaged ? "hidden" : ""}><span>What to save</span><select class="input" name="s"><option value="full">Whole server</option><option value="world">Worlds only</option></select></label></div>`,
        buttons: [{ label: "Cancel", value: null }, { label: "Create", cls: "go", submit: true, value: (n) => ({ name: n.querySelector("[name=n]").value, scope: n.querySelector("[name=s]").value }) }],
      });
      if (!req) return;
      await attempt(() => invoke("backup_create", { id, ...req }), "Backup created");
      load();
    },
    restore: async (t) => {
      const b = list.find((x) => x.id === t.dataset.bid);
      const text = b.scope === "files"
        ? `Put the files in "${b.name}" from ${when(b.created)} back over the current ones? A safety copy of what they replace is made first.`
        : `Replace the current ${b.scope === "world" ? "worlds" : "server files"} with "${b.name}" from ${when(b.created)}? A safety copy of the current files is made first.`;
      if (!(await confirm("Restore backup", text, "Restore"))) return;
      await attempt(() => invoke("backup_restore", { id, backup: b.id }), "Backup restored");
      load();
    },
    browse: async (t) => {
      const b = list.find((x) => x.id === t.dataset.bid);
      const paths = await browseBackup(b, {
        load: (path) => invoke("backup_browse", { id, backup: b.id, path }),
        stopped: server(id)?.status === "stopped",
      });
      if (!paths) return;
      const n = await attempt(() => invoke("backup_restore_files", { id, backup: b.id, paths }));
      if (n) toast(`Restored ${n} file${n === 1 ? "" : "s"}`);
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
