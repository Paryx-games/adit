// The console view: log lines plus a command box with history and completion.

import { html, icon, el, feed, invoke, attempt, server, store } from "./core.js";

const COMMANDS = ["ban", "ban-ip", "banlist", "clear", "deop", "difficulty", "effect", "enchant", "gamemode", "gamerule", "give", "help", "kick", "kill", "list", "me", "msg", "op", "pardon", "pardon-ip", "plugins", "reload", "save-all", "save-off", "save-on", "say", "seed", "setblock", "setworldspawn", "spawnpoint", "stop", "summon", "teleport", "tell", "tick query", "time set day", "time set night", "title", "tp", "tps", "version", "weather clear", "weather rain", "whitelist add", "whitelist list", "whitelist off", "whitelist on", "whitelist reload", "whitelist remove", "worldborder", "xp"];

const stamp = (t) => new Date(t).toLocaleTimeString("en-GB");
const SERVER_TIME = /^\[(?:\d{2}:\d{2}:\d{2}[^\]]*)\]:? ?/;

/** Puts each place the search text appears in a mark, without ever reading the line as markup. */
function marked(node, text, needle) {
  if (!needle) { node.textContent = text; return; }
  const lower = text.toLowerCase();
  let from = 0, at;
  while ((at = lower.indexOf(needle, from)) >= 0) {
    if (at > from) node.append(text.slice(from, at));
    const m = document.createElement("mark");
    m.textContent = text.slice(at, at + needle.length);
    node.append(m);
    from = at + needle.length;
  }
  if (from < text.length) node.append(text.slice(from));
}

function lineNode(l, needle) {
  const d = document.createElement("div");
  if (l.level === "warn" || l.level === "err") d.dataset.problem = l.level;
  const msg = document.createElement("span");
  msg.className = l.level;
  // a line from an earlier log keeps the server's own time, the live console shows its own
  if (l.t != null) {
    const time = document.createElement("span");
    time.className = "t";
    time.textContent = `[${stamp(l.t)}] `;
    d.append(time);
    marked(msg, l.text.replace(SERVER_TIME, ""), needle);
  } else {
    marked(msg, l.text, needle);
  }
  d.append(msg);
  return d;
}

export function consoleView(id, { full = false, filter = () => true, limit = 3000, needle = () => "" } = {}) {
  const root = el(html`<div class="termbox ${full ? "full" : ""}">
    <div class="term-wrap"><div class="term ${full ? "full" : ""}" role="log" aria-live="off" aria-label="Server console" tabindex="0"></div>
      <button type="button" class="btn sm icon term-latest" aria-label="Jump to the newest line" data-tip="Jump to the newest line" hidden>${icon("chev-d")}</button></div>
    <form class="cmd" autocomplete="off">${icon("term")}<input aria-label="Server command" spellcheck="false"><div class="suggest" hidden></div></form>
  </div>`);
  const term = root.querySelector(".term");
  const form = root.querySelector("form");
  const input = root.querySelector("input");
  const suggest = root.querySelector(".suggest");
  const latest = root.querySelector(".term-latest");
  let follow = true, lines = [], picks = [], sel = 0, alive = true;
  // an earlier log being read instead of the live console
  let old = null;
  const historyKey = `q-history-${id}`;
  let history = [];
  try { history = JSON.parse(store.get(historyKey)) || []; } catch {}
  let at = history.length;

  term.addEventListener("scroll", () => {
    follow = term.scrollHeight - term.scrollTop - term.clientHeight < 30;
    if (latest.hidden !== follow) latest.hidden = follow;
  });
  const bottom = () => { if (follow) term.scrollTop = term.scrollHeight; };
  // a terminal that is resized, such as when the page fits it to the window, stays on the newest line
  const sized = new ResizeObserver(() => bottom());
  sized.observe(term);
  latest.onclick = () => { follow = true; latest.hidden = true; term.scrollTop = term.scrollHeight; };

  function redraw() {
    const all = old || lines;
    const shown = all.filter(filter).slice(old ? -20000 : -limit);
    const n = needle();
    term.replaceChildren(...shown.map((l) => lineNode(l, n)));
    if (!shown.length) term.innerHTML = `<div class="empty">${all.length ? "No lines match." : old ? "This log is empty." : "No output yet. Start the server to see its log."}</div>`;
    bottom();
  }
  function add(l) {
    if (old || !filter(l)) return;
    term.querySelector(".empty")?.remove();
    term.appendChild(lineNode(l, needle()));
    while (term.childElementCount > limit) term.firstElementChild.remove();
    bottom();
  }

  /** Scrolls to the next warning or error below the top of the view, or the one above it. */
  function jump(dir) {
    const found = [...term.querySelectorAll("[data-problem]")];
    if (!found.length) return false;
    const top = term.scrollTop + 4;
    const next = dir > 0
      ? found.find((d) => d.offsetTop > top) || found[0]
      : found.findLast((d) => d.offsetTop < top - 8) || found.at(-1);
    follow = false;
    term.scrollTop = next.offsetTop - 8;
    term.querySelector(".hit")?.classList.remove("hit");
    next.classList.add("hit");
    return true;
  }

  function refresh() {
    const s = server(id);
    const online = s && s.status !== "stopped";
    input.disabled = !online;
    input.placeholder = !online ? "Server is offline" : s.unmanaged ? "Send a command" : "Send a command, Tab to complete";
  }

  function candidates() {
    const v = input.value.replace(/^\//, "");
    // Minecraft's commands mean nothing to someone's own script
    if (!v || server(id)?.unmanaged) return [];
    const players = (server(id)?.players || []).map((p) => p.name);
    const cut = v.lastIndexOf(" ");
    const word = v.slice(cut + 1).toLowerCase(), head = v.slice(0, cut + 1);
    const cmds = COMMANDS.filter((c) => c.startsWith(v.toLowerCase()) && c !== v);
    const names = cut >= 0 ? players.filter((p) => p.toLowerCase().startsWith(word) && p.toLowerCase() !== word).map((p) => head + p) : [];
    return [...cmds, ...names].slice(0, 8);
  }
  function showSuggest() {
    picks = candidates();
    sel = 0;
    suggest.hidden = !picks.length;
    drawSuggest();
  }
  function drawSuggest() {
    suggest.replaceChildren(...picks.map((p, i) => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = p;
      if (i === sel) b.className = "sel";
      b.onpointerdown = (e) => { e.preventDefault(); accept(i); };
      return b;
    }));
    suggest.children[sel]?.scrollIntoView({ block: "nearest" });
  }
  function accept(i) {
    input.value = picks[i] + " ";
    suggest.hidden = true;
    picks = [];
    input.focus();
  }

  input.addEventListener("input", () => { at = history.length; showSuggest(); });
  input.addEventListener("blur", () => { suggest.hidden = true; });
  input.addEventListener("keydown", (e) => {
    const open = !suggest.hidden;
    if (e.key === "Tab" && open) { e.preventDefault(); accept(sel); }
    else if (e.key === "Escape" && open) { suggest.hidden = true; }
    else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      e.preventDefault();
      const d = e.key === "ArrowUp" ? -1 : 1;
      if (open) { sel = (sel + d + picks.length) % picks.length; drawSuggest(); return; }
      at = Math.min(history.length, Math.max(0, at + d));
      input.value = history[at] ?? "";
    }
  });
  form.onsubmit = async (e) => {
    e.preventDefault();
    const v = input.value.trim();
    if (!v) return;
    suggest.hidden = true;
    if (await attempt(() => invoke("send_command", { id, command: v }))) {
      if (history.at(-1) !== v) history.push(v);
      history = history.slice(-50);
      at = history.length;
      store.set(historyKey, JSON.stringify(history));
      input.value = "";
      follow = true;
      bottom();
    }
  };

  feed(id).then((f) => {
    if (!alive) return;
    lines = f.console.slice();
    redraw();
  }).catch(() => {});
  refresh();

  return {
    node: root,
    line(l) {
      if (lines.length && l.seq <= lines.at(-1).seq) return;
      lines.push(l);
      if (lines.length > 3000) lines.shift();
      add(l);
    },
    refresh,
    redraw,
    clear() { lines = []; redraw(); },
    text: () => (old || lines).filter(filter).map((l) => l.text).join("\n"),
    jump,
    /** How many warnings and errors pass the filter. */
    problems() {
      const shown = (old || lines).filter(filter);
      return { warn: shown.filter((l) => l.level === "warn").length, err: shown.filter((l) => l.level === "err").length };
    },
    /** Reads an earlier log in place of the live console, or goes back to it with null. */
    show(earlier) {
      old = earlier;
      form.hidden = !!earlier;
      // a log is read from its end, where a crash or a stop is
      follow = true;
      redraw();
    },
    destroy() { alive = false; sized.disconnect(); },
  };
}
