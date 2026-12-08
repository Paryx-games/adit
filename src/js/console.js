// The console view: log lines plus a command box with history and completion.

import { html, icon, el, feed, invoke, attempt, server, store } from "./core.js";

const COMMANDS = ["ban", "ban-ip", "banlist", "clear", "deop", "difficulty", "effect", "enchant", "gamemode", "gamerule", "give", "help", "kick", "kill", "list", "me", "msg", "op", "pardon", "pardon-ip", "plugins", "reload", "save-all", "save-off", "save-on", "say", "seed", "setblock", "setworldspawn", "spawnpoint", "stop", "summon", "teleport", "tell", "tick query", "time set day", "time set night", "title", "tp", "tps", "version", "weather clear", "weather rain", "whitelist add", "whitelist list", "whitelist off", "whitelist on", "whitelist reload", "whitelist remove", "worldborder", "xp"];

const stamp = (t) => new Date(t).toLocaleTimeString("en-GB");
const SERVER_TIME = /^\[(?:\d{2}:\d{2}:\d{2}[^\]]*)\]:? ?/;

function lineNode(l) {
  const d = document.createElement("div");
  const time = document.createElement("span");
  time.className = "t";
  time.textContent = `[${stamp(l.t)}] `;
  const msg = document.createElement("span");
  msg.className = l.level;
  // the panel shows its own timestamp, so the server's one would be a duplicate
  msg.textContent = l.text.replace(SERVER_TIME, "");
  d.append(time, msg);
  return d;
}

export function consoleView(id, { full = false, filter = () => true, limit = 3000 } = {}) {
  const root = el(html`<div>
    <div class="term ${full ? "full" : ""}" role="log" aria-live="off" aria-label="Server console" tabindex="0"></div>
    <form class="cmd" autocomplete="off">${icon("term")}<input aria-label="Server command" spellcheck="false"><div class="suggest" hidden></div></form>
  </div>`);
  const term = root.querySelector(".term");
  const form = root.querySelector("form");
  const input = root.querySelector("input");
  const suggest = root.querySelector(".suggest");
  let follow = true, lines = [], picks = [], sel = 0, alive = true;
  const historyKey = `q-history-${id}`;
  let history = [];
  try { history = JSON.parse(store.get(historyKey)) || []; } catch {}
  let at = history.length;

  term.addEventListener("scroll", () => { follow = term.scrollHeight - term.scrollTop - term.clientHeight < 30; });
  const bottom = () => { if (follow) term.scrollTop = term.scrollHeight; };

  function redraw() {
    const shown = lines.filter(filter).slice(-limit);
    term.replaceChildren(...shown.map(lineNode));
    if (!shown.length) term.innerHTML = `<div class="empty">${lines.length ? "No lines match." : "No output yet. Start the server to see its log."}</div>`;
    bottom();
  }
  function add(l) {
    if (!filter(l)) return;
    term.querySelector(".empty")?.remove();
    term.appendChild(lineNode(l));
    while (term.childElementCount > limit) term.firstElementChild.remove();
    bottom();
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
    text: () => lines.filter(filter).map((l) => l.text).join("\n"),
    destroy() { alive = false; },
  };
}
