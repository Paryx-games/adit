/* Options for a command server: only what is needed to run it. Adit never changes its files. */
import { html, icon, el, render, actions, server, invoke, attempt, toast, removeServer, pickPlayit } from "../core.js";
import { mark, cardHead, fieldLabel, settingRow, switchRow } from "../settings-ui.js";

export function commandOptions(root, id) {
  const s = server(id);
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Options</h1><p>Adit starts, stops and watches this server. Its files stay yours.</p></div></div>
    <section class="card">${cardHead("square-terminal", "Run")}<div class="body form">
      <label class="field wide">${fieldLabel("flag", "Name")}<input class="input" name="name" maxlength="40" value="${s.name}"></label>
      <label class="field wide">${fieldLabel("term", "Command or script")}<input class="input mono" name="command" value="${s.command}" spellcheck="false"></label>
      <label class="field">${fieldLabel("stop", "Stop command")}<input class="input mono" name="stopCommand" value="${s.stopCommand}" placeholder="Leave empty to end the process" spellcheck="false"></label>
      <div class="field">${fieldLabel("folder", "Folder")}<div class="row"><span class="grow selectable">${s.dir}</span><button class="btn sm" data-act="open">${icon("folder")}Open</button></div></div>
      <div class="wide">
        ${switchRow("play", "Start with the service", "Runs it when Adit's service starts.", html`name="autoStart"`, s.autoStart)}
        <div class="setting opt cmd-playit"></div>
        ${switchRow("redo", "Restart after a crash", "Starts it again if it ends on its own with an error.", html`name="recovery"`, s.recovery.enabled)}
      </div>
    </div></section>
    <section class="card">${cardHead("trash", "Remove from Adit")}<div class="body">
      ${settingRow("trash", "Take it off the list", "Your files and backups are not deleted.", html`<button class="btn sm stop" data-act="remove">${icon("trash")}Remove</button>`)}
    </div></section>
  </div>`);
  root.appendChild(page);

  // redrawn on its own, so a newly chosen program shows without resetting the fields above
  let drawn = "";
  function playit() {
    const s = server(id);
    const next = String(html`${mark("globe")}<div class="grow"><b>Run playit with the server</b><small class="selectable">${s.playitExe ? `Runs ${s.playitExe} while the server runs, ${s.playitWindow ? "in a terminal window" : "hidden"}. Change that on the Scripts page.` : "No playit program was found in its folder."}</small></div>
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
    pickPlayit: () => pickPlayit(id),
    open: () => attempt(() => invoke("reveal", { id, what: "server", path: "" })),
    remove: () => {
      if (server(id).status !== "stopped") return toast("Stop the server first", true);
      return removeServer(id);
    },
  });
  return { state: playit };
}
