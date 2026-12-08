/* A server's own scripts: when they run, and running them by hand. */
import { html, icon, el, render, actions, server, invoke, attempt, confirm, modal, dialog, toast, pickPlayit } from "../core.js";

const WHEN = [
  ["start", "When the server starts"],
  ["online", "When it is ready for players"],
  ["stop", "When it stops"],
  ["crash", "When it crashes"],
  ["restart", "When it restarts"],
  ["backup", "After a backup"],
  ["join", "When a player joins"],
  ["leave", "When a player leaves"],
];

const BLANK = { id: "", name: "", command: "", when: [], window: false };

/** Resolves with what to save, or nothing. `dir` is where Browse starts. */
export function scriptDialog(script, dir) {
  return modal({
    title: script.id ? "Edit script" : "Add script",
    body: html`<label class="field"><span>Name</span><input class="input" name="name" maxlength="40" value="${script.name}" spellcheck="false"></label>
      <label class="field" style="margin-top:10px"><span>Command or file</span><div class="row"><input class="input mono grow" name="command" value="${script.command}" spellcheck="false"><button class="btn sm" type="button" data-browse>Browse</button></div></label>
      <fieldset class="sc-when"><legend>Run it</legend>${WHEN.map(([key, label]) => html`<label><input type="checkbox" value="${key}" ${script.when.includes(key) ? "checked" : ""}>${label}</label>`)}</fieldset>
      <label class="check" style="margin-bottom:10px"><input type="checkbox" name="window" ${script.window ? "checked" : ""}><span><b>Show in a terminal window</b><small>Otherwise it runs hidden, and you watch and type under Running programs.</small></span></label>
      <p class="muted">It runs in the server folder, and you can always run it by hand. Ones started with the server or for a player end when the server stops.</p>`,
    buttons: [
      { label: "Cancel", value: null },
      {
        label: "Save", cls: "go", submit: true, value: (n) => {
          const name = n.querySelector("[name=name]").value.trim(), command = n.querySelector("[name=command]").value.trim();
          if (!name || !command) return void toast("Enter a name and what to run", true);
          return { id: script.id, name, command, window: n.querySelector("[name=window]").checked, when: [...n.querySelectorAll(".sc-when input:checked")].map((c) => c.value) };
        },
      },
    ],
    setup: (n) => {
      n.querySelector("[data-browse]").onclick = async () => {
        const path = await dialog.open({ title: "Choose a script or program", defaultPath: dir, filters: [{ name: "Scripts and programs", extensions: ["bat", "cmd", "ps1", "exe", "sh"] }] });
        if (!path) return;
        n.querySelector("[name=command]").value = `"${path}"`;
        const name = n.querySelector("[name=name]");
        if (!name.value) name.value = path.split(/[\\/]/).pop().slice(0, 40);
      };
    },
  });
}

async function edit(id, script = BLANK) {
  const result = await scriptDialog(script, server(id).dir);
  if (result) await attempt(() => invoke("script_save", { id, script: result }), "Saved");
}

export function playitDialog(s, change) {
  return modal({
    title: "Playit",
    body: html`<label class="check"><input type="checkbox" name="run" ${s.runPlayit ? "checked" : ""}><span><b>Run it with the server</b><small class="selectable">${s.playitExe}</small></span></label>
      <label class="check" style="margin-top:12px"><input type="checkbox" name="window" ${s.playitWindow ? "checked" : ""}><span><b>Show in a terminal window</b><small>Otherwise it runs hidden, and you watch it under Running programs.</small></span></label>
      <p class="muted">Changes apply the next time the server starts.</p>
      <button class="btn sm" type="button" data-change>${icon("file")}Change program</button>`,
    buttons: [
      { label: "Cancel", value: null },
      { label: "Save", cls: "go", submit: true, value: (n) => ({ runPlayit: n.querySelector("[name=run]").checked, playitWindow: n.querySelector("[name=window]").checked }) },
    ],
    setup: (n) => { n.querySelector("[data-change]").onclick = change; },
  });
}

async function editPlayit(id) {
  const result = await playitDialog(server(id), () => pickPlayit(id));
  if (result) await attempt(() => invoke("update_server", { id, patch: result }), "Saved");
}

export function scriptsPage(root, id) {
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Scripts</h1><p>Run your own programs alongside this server.</p></div><button class="btn go" data-act="add">${icon("plus")}Add script</button></div>
    <section class="card"><ul class="rows sc-list"></ul></section>
  </div>`);
  root.appendChild(page);
  let shells = [], gone = false;

  function draw() {
    const s = server(id);
    if (!s) return;
    const running = new Set(shells.filter((x) => x.running).map((x) => x.id));
    const shown = new Set(shells.map((x) => x.id));
    const output = (shell) => shown.has(shell) ? html`<button class="btn sm" data-act="output" data-shell="${shell}">${icon("term")}Output</button>` : "";
    // the script that is the server is listed too, though Start and Stop are what run it
    const main = s.command ? html`<li data-mk="main"><div class="grow"><b>Server script</b><small class="mono">${s.command}</small><small>Runs when you start the server</small></div>
      ${output(`server:${id}`)}<a class="btn sm" href="#/server/${id}/options" style="text-decoration:none">Edit</a></li>` : "";
    const how = !s.runPlayit ? "Off" : s.playitWindow ? "Runs with the server, in a terminal window" : "Runs with the server, hidden";
    // the playit chosen for a custom server is one of the things it runs
    const playit = s.unmanaged ? html`<li data-mk="playit"><div class="grow"><b>Playit</b><small class="mono">${s.playitExe || "No program chosen"}</small><small>${s.playitExe ? how : "Optional"}</small></div>
      ${output(`companion:${id}`)}<button class="btn sm" data-act="${s.playitExe ? "playit" : "choose"}">${s.playitExe ? "Edit" : "Choose"}</button></li>` : "";
    render(page.querySelector(".sc-list"), html`${main}${playit}${s.scripts.map((x) => {
      const shell = `script:${id}:${x.id}`;
      const when = WHEN.filter(([key]) => x.when.includes(key)).map(([, label]) => label).join(" · ");
      return html`<li data-mk="${x.id}"><div class="grow"><b>${x.name}</b><small class="mono">${x.command}</small><small>${when || "Only when you run it"}${x.window ? " · In a terminal window" : ""}</small></div>
        ${running.has(shell)
          ? html`<button class="btn sm stop" data-act="stop" data-shell="${shell}">${icon("stop")}Stop</button>`
          : html`<button class="btn sm" data-act="run" data-script="${x.id}">${icon("play")}Run</button>`}
        ${output(shell)}
        <button class="btn sm" data-act="edit" data-script="${x.id}">Edit</button>
        <button class="btn sm stop" data-act="remove" data-script="${x.id}" aria-label="Delete ${x.name}" data-tip="Delete">${icon("trash")}</button></li>`;
    })}${!s.unmanaged && !s.scripts.length ? html`<li class="empty">No scripts yet.</li>` : ""}`);
  }

  async function refresh() {
    try {
      shells = await invoke("shells", { open: null });
    } catch {
      return; // the connection banner already says the service is gone
    }
    if (!gone) draw();
  }

  const find = (t) => server(id).scripts.find((x) => x.id === t.dataset.script);
  const show = (shell) => document.dispatchEvent(new CustomEvent("adit:shell", { detail: shell }));
  actions(page, {
    add: () => edit(id),
    playit: () => editPlayit(id),
    choose: () => pickPlayit(id),
    edit: (t) => edit(id, find(t)),
    run: async (t) => {
      if (await attempt(() => invoke("script_run", { id, script: t.dataset.script }))) {
        await refresh();
        show(`script:${id}:${t.dataset.script}`);
      }
    },
    stop: async (t) => { await attempt(() => invoke("shell_stop", { shell: t.dataset.shell })); refresh(); },
    output: (t) => show(t.dataset.shell),
    remove: async (t) => {
      const script = find(t);
      if (!script || !(await confirm("Delete script", `Delete "${script.name}"? Any file it runs is left alone.`, "Delete", true))) return;
      await attempt(() => invoke("script_remove", { id, script: script.id }), "Deleted");
    },
  });

  draw();
  refresh();
  const timer = setInterval(refresh, 1500);
  return { state: draw, destroy() { gone = true; clearInterval(timer); } };
}
