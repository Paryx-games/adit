// What Ctrl K finds: servers to open and things to do, matched as you type.

import { html, icon, SERVER_TABS, STATUS, statusOf } from "./core.js";

/** Tabs a server without Adit managing it still has. */
const UNMANAGED_TABS = ["overview", "console", "players", "files", "scripts", "backups", "access", "options"];

/** Every server, and every action that makes sense right now. `here` is the server on screen. */
export function commands(servers, here, run) {
  const list = [];
  for (const s of servers) {
    list.push({ kind: "server", id: `open-${s.id}`, label: s.name, hint: `${s.kindLabel} ${s.mcVersion}`, server: s, words: STATUS[statusOf(s)], run: () => run.open(s.id) });
  }
  for (const s of servers) {
    const add = (key, ic, label, go, words = "") => list.push({ kind: "action", id: `${key}-${s.id}`, icon: ic, label, hint: s.name, words, mine: s.id === here, run: go });
    const ready = s.installed && !s.task;
    if (s.status === "stopped" && ready) add("start", "play", `Start ${s.name}`, () => run.power(s.id, "start"), "run launch turn on wake");
    if (s.status === "running") {
      add("stop", "stop", `Stop ${s.name}`, () => run.power(s.id, "stop"), "shut down turn off");
      add("restart", "redo", `Restart ${s.name}`, () => run.power(s.id, "restart"), "reboot");
    }
    add("backup", "archive", `Back up ${s.name} now`, () => run.backup(s.id), "save snapshot");
    for (const [tab, label, ic] of SERVER_TABS) {
      if (tab === "overview" || (s.unmanaged && !UNMANAGED_TABS.includes(tab))) continue;
      add(`tab-${tab}`, ic, `Open ${s.name} ${label.toLowerCase()}`, () => run.open(s.id, tab), "go show");
    }
    add("copy", "copy", `Copy ${s.name} address`, () => run.copy(s.id), "share ip join");
  }
  const app = (key, ic, label, hash, words) => list.push({ kind: "action", id: key, icon: ic, label, words, run: () => run.go(hash) });
  app("new", "plus", "New server", "#/new", "create make add");
  app("import", "download", "Import a server", "#/new/import", "add existing folder");
  app("script", "square-terminal", "Run a server from a script", "#/new/command", "add command batch custom");
  app("modpack", "box", "New server from a modpack", "#/new/modpack", "create curseforge modrinth");
  app("settings", "gear", "Settings", "#/settings", "preferences options");
  app("home", "home", "All servers", "#/", "home list");
  return list;
}

/** How well `item` fits the words typed, or 0 when it does not. Every word has to be found. */
export function score(item, query) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const label = item.label.toLowerCase();
  const all = `${label} ${(item.hint || "").toLowerCase()} ${item.words || ""}`;
  if (!words.length) return 1;
  let total = 0;
  for (const w of words) {
    const at = all.indexOf(w);
    if (at < 0) return 0;
    // the start of a word counts for more than the middle of one
    total += at === 0 ? 4 : /\s/.test(all[at - 1]) ? 3 : 1;
    if (label.includes(w)) total += 2;
  }
  if (label.startsWith(words.join(" "))) total += 5;
  return total + (item.kind === "server" ? 2 : 0) + (item.mine ? 2 : 0);
}

/** The best few, servers first, then actions. Nothing typed shows servers and what you can do here. */
export function pick(list, query, here) {
  const typed = query.trim();
  let found;
  if (!typed) {
    const mine = list.filter((c) => c.kind === "action" && (here ? c.mine : !c.hint));
    found = [...list.filter((c) => c.kind === "server").slice(0, 5), ...mine.slice(0, 7)];
  } else {
    found = list
      .map((c) => [c, score(c, typed)])
      .filter(([, n]) => n > 0)
      .sort((a, b) => b[1] - a[1])
      .slice(0, 10)
      .map(([c]) => c);
  }
  return [...found.filter((c) => c.kind === "server"), ...found.filter((c) => c.kind === "action")];
}

/** The rows of the menu, with a heading above each group. */
export function commandRows(found, sel) {
  if (!found.length) return html`<div class="hd">Nothing found</div>`;
  const row = (c, i) => html`<button type="button" role="option" data-mk="${c.id}" data-i="${i}" class="${i === sel ? "sel" : ""}" aria-selected="${i === sel}">${c.kind === "server"
    ? html`<canvas data-icon="${c.server.icon}" data-sid="${c.server.id}"></canvas>`
    : icon(c.icon, "cmd-i")}<span class="cmd-l">${c.label}${c.kind === "server" ? html`<small>${c.hint}</small>` : ""}</span></button>`;
  const servers = found.filter((c) => c.kind === "server").length;
  return html`${servers ? html`<div class="hd">Servers</div>` : ""}${found.slice(0, servers).map((c, i) => row(c, i))}${found.length > servers ? html`<div class="hd">Actions</div>` : ""}${found.slice(servers).map((c, i) => row(c, i + servers))}`;
}

/** Made-up servers for the developer page. */
export const SAMPLE_COMMANDS = () => commands(
  [
    { id: "dev-a", name: "Survival", kindLabel: "Paper", mcVersion: "1.21.4", status: "running", installed: true, icon: "grass", players: [] },
    { id: "dev-b", name: "Creative", kindLabel: "Fabric", mcVersion: "1.20.1", status: "stopped", installed: true, icon: "stone", players: [] },
  ],
  "dev-a",
  { open() {}, power() {}, backup() {}, copy() {}, go() {} },
);
