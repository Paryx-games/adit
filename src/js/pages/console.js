import { html, icon, el, render, actions, server, invoke, attempt, copy, dropFeed, peek, STATUS, powerButtons, powerActions, banners, bannerActions } from "../core.js";
import { consoleView } from "../console.js";

export function consolePage(root, id) {
  let level = "all", needle = "";
  const filter = (l) =>
    (level === "all" || (level === "warn" ? l.level === "warn" || l.level === "err" : l.level === "err")) &&
    (!needle || l.text.toLowerCase().includes(needle));
  const term = consoleView(id, { full: true, filter });
  const page = el(html`<div style="display:contents">
    <div class="cv-banners" style="display:contents"></div>
    <div class="head"><div class="grow"><h1 class="title">Console</h1></div><div class="row cv-power"></div></div>
    <div class="row">
      <div class="seg">${[["all", "All"], ["warn", "Warnings"], ["err", "Errors"]].map(([k, l]) => html`<button data-act="level" data-k="${k}" aria-pressed="${k === "all"}">${l}</button>`)}</div>
      <input class="input sm grow" type="search" placeholder="Filter lines" aria-label="Filter lines">
      <button class="btn sm" data-act="copy">${icon("copy")}Copy</button>
      <button class="btn sm" data-act="clear">${icon("trash")}Clear</button>
      <button class="btn sm" data-act="logs">${icon("folder")}Log files</button>
    </div>
    <section class="card cv-term" style="padding-top:0"></section>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);
  q(".cv-term").appendChild(term.node);
  q("input[type=search]").oninput = (e) => { needle = e.target.value.toLowerCase(); term.redraw(); };

  let bannerMarkup = "", powerMarkup = "";
  function update() {
    const s = server(id);
    const b = String(html`${banners(s)}`);
    if (b !== bannerMarkup) render(q(".cv-banners"), (bannerMarkup = b));
    const p = String(html`<span class="chip status" data-s="${s.status}">${STATUS[s.status]}</span>${powerButtons(s, true)}`);
    if (p !== powerMarkup) render(q(".cv-power"), (powerMarkup = p));
    term.refresh();
  }
  actions(page, {
    ...powerActions,
    ...bannerActions,
    level: (t) => {
      level = t.dataset.k;
      page.querySelectorAll(".seg button").forEach((b) => b.setAttribute("aria-pressed", b === t));
      term.redraw();
    },
    copy: () => copy(term.text()),
    clear: async () => {
      if (await attempt(() => invoke("clear_console", { id }))) {
        const f = peek(id);
        if (f) f.console = [];
        term.clear();
      }
    },
    logs: () => attempt(() => invoke("reveal", { id, what: "server", path: "logs" })),
  });
  update();
  return { state: update, task: update, console: (l) => term.line(l), destroy: () => term.destroy() };
}
