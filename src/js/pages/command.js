/* Options for a command server: only what is needed to run it. Adit never changes its files. */
import { html, icon, el, render, actions, server, invoke, attempt, confirm, dialog, toast, bannerActions } from "../core.js";

export function commandOptions(root, id) {
  const s = server(id);
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Options</h1><p>Adit starts, stops and watches this server. Its files stay yours.</p></div></div>
    <section class="card"><h2>Run</h2><div class="body form">
      <label class="field wide"><span>Name</span><input class="input" name="name" maxlength="40" value="${s.name}"></label>
      <label class="field wide"><span>Command or script</span><input class="input mono" name="command" value="${s.command}" spellcheck="false"></label>
      <label class="field"><span>Stop command</span><input class="input mono" name="stopCommand" value="${s.stopCommand}" placeholder="Leave empty to end the process" spellcheck="false"></label>
      <div class="field"><span>Folder</span><div class="row"><span class="grow selectable">${s.dir}</span><button class="btn sm" data-act="open">${icon("folder")}Open</button></div></div>
      <div class="setting wide"><div><b>Start with the service</b><small>Runs it when Adit's service starts.</small></div><label class="switch"><input type="checkbox" name="autoStart" aria-label="Start with the service" ${s.autoStart ? "checked" : ""}><i></i></label></div>
      <div class="setting wide cmd-playit"></div>
      <div class="setting wide"><div><b>Restart after a crash</b><small>Starts it again if it ends on its own with an error.</small></div><label class="switch"><input type="checkbox" name="recovery" aria-label="Restart after a crash" ${s.recovery.enabled ? "checked" : ""}><i></i></label></div>
    </div></section>
    <section class="card danger-zone"><h2>Danger zone</h2><div class="body">
      <div class="setting"><div><b>Remove server</b><small>Takes it out of Adit. No files are deleted.</small></div><button class="btn sm danger" data-act="remove">${icon("trash")}Remove</button></div>
    </div></section>
  </div>`);
  root.appendChild(page);

  // redrawn on its own, so a newly chosen program shows without resetting the fields above
  let drawn = "";
  function playit() {
    const s = server(id);
    const next = String(html`<div><b>Run playit with the server</b><small class="selectable">${s.playitExe ? `Runs ${s.playitExe} while the server runs. Its output is under the terminal button at the top.` : "No playit program was found in its folder."}</small></div>
      <div class="row"><button class="btn sm" data-act="pickPlayit">${icon("file")}${s.playitExe ? "Change" : "Choose playit"}</button>
      ${s.playitExe ? html`<label class="switch"><input type="checkbox" name="runPlayit" aria-label="Run playit with the server" ${s.runPlayit ? "checked" : ""}><i></i></label>` : ""}</div>`);
    if (next !== drawn) render(page.querySelector(".cmd-playit"), (drawn = next));
  }
  playit();

  // each change is saved as it is made, so there is nothing to forget
  page.addEventListener("change", (e) => {
    const t = e.target;
    if (!t.name) return;
    if (t.name === "command" && !t.value.trim()) return toast("Enter what to run", true);
    const patch = t.name === "recovery"
      ? { recovery: { ...server(id).recovery, enabled: t.checked } }
      : { [t.name]: t.type === "checkbox" ? t.checked : t.value };
    attempt(() => invoke("update_server", { id, patch }), "Saved");
  });

  actions(page, {
    ...bannerActions,
    pickPlayit: async () => {
      const path = await dialog.open({ title: "Choose the playit program", filters: [{ name: "Programs", extensions: ["exe"] }] });
      // choosing one means wanting it run
      if (path) await attempt(() => invoke("update_server", { id, patch: { playitPath: path, runPlayit: true } }), "Saved");
    },
    open: () => attempt(() => invoke("reveal", { id, what: "server", path: "" })),
    remove: async () => {
      if (server(id).status !== "stopped") return toast("Stop the server first", true);
      if (!(await confirm("Remove server", `Take ${server(id).name} out of Adit? Its files stay.`, "Remove", true))) return;
      if (await attempt(() => invoke("delete_server", { id, deleteFiles: false }), "Server removed")) location.hash = "#/";
    },
  });
  return { state: playit };
}
