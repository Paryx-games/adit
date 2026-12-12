import { html, icon, el, render, actions, server, invoke, attempt, copy, dropFeed, peek, STATUS, statusOf, STATUS_TIPS, powerButtons, powerActions, bytes, when, toast } from "../core.js";
import { consoleView } from "../console.js";
import { searchField } from "../ui.js";

/** The picker of logs to read: the live console first, then the server's files and Adit's copies. */
export function logOptions(files, chosen = "") {
  const group = (from, label) => {
    const list = files.filter((f) => f.from === from);
    return list.length ? html`<optgroup label="${label}">${list.map((f) => html`<option value="${from}:${f.name}" ${chosen === `${from}:${f.name}` ? "selected" : ""}>${f.name} · ${when(f.modified)} · ${bytes(f.size)}</option>`)}</optgroup>` : "";
  };
  return html`<option value="" ${chosen ? "" : "selected"}>Live console</option>${group("server", "Server logs")}${group("adit", "Adit's copy of the console")}`;
}

/** The count beside the jump buttons, in words. */
export function problemCount({ warn, err }) {
  if (!warn && !err) return "No warnings or errors";
  const part = (n, one) => `${n} ${one}${n === 1 ? "" : "s"}`;
  return [err && part(err, "error"), warn && part(warn, "warning")].filter(Boolean).join(", ");
}

export function consolePage(root, id) {
  let level = "all", needle = "", files = [], reading = "";
  const filter = (l) =>
    (level === "all" || (level === "warn" ? l.level === "warn" || l.level === "err" : l.level === "err")) &&
    (!needle || l.text.toLowerCase().includes(needle));
  const term = consoleView(id, { full: true, filter, needle: () => needle });
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Console</h1></div><div class="row cv-power"></div></div>
    <div class="cv-bar">
      <select class="input sm cv-pick" aria-label="Log to read">${logOptions([])}</select>
      <button class="btn sm cv-live" data-act="live" hidden>${icon("skip")}Back to live</button>
      <div class="seg sm" role="group" aria-label="Show">${[["all", "All"], ["warn", "Warnings"], ["err", "Errors"]].map(([k, l]) => html`<button data-act="level" data-k="${k}" aria-pressed="${k === "all"}">${l}</button>`)}</div>
      ${searchField({ cls: "cv-q", placeholder: "Search lines", sm: true, grow: true, attrs: html`aria-keyshortcuts="Control+F"` })}
      <div class="cv-jump" role="group" aria-label="Warnings and errors">
        <small class="cv-count" aria-live="polite"></small>
        <button class="btn sm icon" data-act="jump" data-k="-1" aria-label="Previous warning or error" data-tip="Previous warning or error (Shift+F8)">${icon("chev-u")}</button>
        <button class="btn sm icon" data-act="jump" data-k="1" aria-label="Next warning or error" data-tip="Next warning or error (F8)">${icon("chev-d")}</button>
      </div>
      <div class="cv-acts">
        <button class="btn sm icon" data-act="copy" aria-label="Copy" data-tip="Copy the lines shown">${icon("copy")}</button>
        <button class="btn sm icon cv-clear" data-act="clear" aria-label="Clear" data-tip="Clear the console">${icon("trash")}</button>
        <button class="btn sm icon" data-act="logs" aria-label="Open the logs folder" data-tip="Open the logs folder">${icon("external")}</button>
      </div>
    </div>
    <section class="card cv-term"></section>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);
  q(".cv-term").appendChild(term.node);
  const find = q(".cv-q");

  // the terminal fills the window below the toolbar, however tall the window is
  function fit() {
    const card = q(".cv-term"), main = page.closest("main") || page.parentElement;
    if (!card?.isConnected || !main) return;
    const top = card.getBoundingClientRect().top - main.getBoundingClientRect().top + main.scrollTop;
    const pad = parseFloat(getComputedStyle(main).paddingBottom) || 0;
    const height = `${Math.max(320, Math.floor(main.clientHeight - top - pad))}px`;
    if (card.style.height !== height) card.style.height = height;
  }
  const fitSoon = () => requestAnimationFrame(fit);
  window.addEventListener("resize", fitSoon);
  find.oninput = (e) => { needle = e.target.value.toLowerCase(); redraw(); };

  let counting = 0;
  function count() {
    if (counting) return;
    counting = requestAnimationFrame(() => {
      counting = 0;
      const n = term.problems();
      q(".cv-count").textContent = problemCount(n);
      page.querySelectorAll("[data-act=jump]").forEach((b) => { b.disabled = !n.warn && !n.err; });
    });
  }
  function redraw() { term.redraw(); count(); }

  async function loadFiles() {
    const got = await invoke("logs_list", { id }).catch((e) => { toast(`Could not list the old logs: ${e?.message ?? e}`, true); return null; });
    if (!got || !page.isConnected) return;
    files = got;
    render(q(".cv-pick"), logOptions(files, reading));
  }

  async function read(value) {
    if (!value) return live();
    const at = value.indexOf(":");
    const [from, name] = [value.slice(0, at), value.slice(at + 1)];
    const lines = await attempt(() => invoke("logs_read", { id, from, name }));
    // the picker may have moved on while this was read
    if (!lines || q(".cv-pick").value !== value) return;
    reading = value;
    term.show(lines.map((l) => ({ ...l, t: null })));
    q(".cv-live").hidden = false;
    q(".cv-clear").disabled = true;
    count();
  }
  function live() {
    reading = "";
    term.show(null);
    q(".cv-pick").value = "";
    q(".cv-live").hidden = true;
    q(".cv-clear").disabled = false;
    count();
    loadFiles();
  }
  q(".cv-pick").addEventListener("change", (e) => { if (e.target.value !== reading) read(e.target.value); });

  function keys(e) {
    if (e.ctrlKey && e.key.toLowerCase() === "f") { e.preventDefault(); find.focus(); find.select(); }
    else if (e.key === "F8") { e.preventDefault(); term.jump(e.shiftKey ? -1 : 1); }
  }
  document.addEventListener("keydown", keys);

  let powerMarkup = "";
  function update() {
    const s = server(id);
    const p = String(html`<span class="chip status" data-s="${statusOf(s)}" ${STATUS_TIPS[statusOf(s)] ? html`data-tip="${STATUS_TIPS[statusOf(s)]}"` : ""}>${STATUS[statusOf(s)]}</span>${powerButtons(s, true)}`);
    if (p !== powerMarkup) render(q(".cv-power"), (powerMarkup = p));
    term.refresh();
    fitSoon();
  }
  actions(page, {
    ...powerActions,
    level: (t) => {
      level = t.dataset.k;
      page.querySelectorAll(".seg button").forEach((b) => b.setAttribute("aria-pressed", b === t));
      redraw();
    },
    jump: (t) => { if (!term.jump(+t.dataset.k)) toast("No warnings or errors to jump to"); },
    copy: () => copy(term.text()),
    clear: async () => {
      if (await attempt(() => invoke("clear_console", { id }))) {
        const f = peek(id);
        if (f) f.console = [];
        term.clear();
        count();
      }
    },
    live,
    logs: () => attempt(() => invoke("reveal", { id, what: "server", path: "logs" })),
  });
  update();
  count();
  loadFiles();
  return {
    state: update,
    task: update,
    console: (l) => { term.line(l); if (!reading) count(); },
    destroy: () => { term.destroy(); document.removeEventListener("keydown", keys); window.removeEventListener("resize", fitSoon); cancelAnimationFrame(counting); },
  };
}
