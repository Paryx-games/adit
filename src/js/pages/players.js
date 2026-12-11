import { html, icon, el, render, actions, server, invoke, attempt, confirm, ask, popup, duration, when } from "../core.js";
import { historyView, played } from "../history.js";

export function playersPage(root, id) {
  let tab = "online", data = null, error = "", alive = true, history = null;
  // a server Adit only runs has no list files to read, only what the console says
  const bare = !!server(id).unmanaged;
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Players</h1><p class="pv-sub"></p></div></div>
    <div class="seg pv-tabs"></div>
    <div class="pv-tools" style="display:contents"></div>
    <section class="card pv-main"><ul class="pl pv-list"></ul></section>
    <div class="pv-history" style="display:none"></div>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);

  const same = (a, b) => (a || "").toLowerCase() === (b || "").toLowerCase();
  const isOp = (n) => data?.ops.some((o) => same(o.name, n));
  const isListed = (n) => data?.whitelist.some((o) => same(o.name, n));
  const isBanned = (n) => data?.banned.some((o) => same(o.name, n));

  const who = (name, sub, key) => html`<canvas data-head="${key}"></canvas><div class="who"><div class="n">${name}${isOp(name) ? html`<span class="tag">OP</span>` : ""}</div><div class="d">${sub}</div></div>`;
  // addresses have no player page to open
  const linkable = (name) => !bare && /^\.?[A-Za-z0-9_]{1,16}$/.test(name);
  const row = (name, sub, buttons, key = name) => html`<li data-mk="${tab}:${key}">${linkable(name) ? html`<a class="plink" href="#/server/${id}/players/${name}" aria-label="Open ${name}">${who(name, sub, key)}</a>` : html`<span class="plink">${who(name, sub, key)}</span>`}<div class="acts">${buttons}</div></li>`;
  const button = (act, label, name, cls = "") => html`<button class="btn sm ${cls}" data-act="${act}" data-name="${name}">${label}</button>`;
  const more = (name) => html`<button class="btn sm icon" data-act="more" data-name="${name}" aria-label="More actions for ${name}">${icon("more")}</button>`;

  function rows() {
    const s = server(id);
    if (tab === "online") {
      if (!s.players.length) return html`<li class="empty">${s.status === "running" ? "Nobody is online." : "The server is offline."}</li>`;
      return html`${s.players.map((p) => row(p.name, [p.dimension, p.from, `online ${duration(p.joinedAt)}`].filter(Boolean).join(" · "),
        bare ? "" : html`${button("message", "Message", p.name)}${button("kick", "Kick", p.name)}${more(p.name)}`))}`;
    }
    if (tab === "history") return "";
    if (!data) return html`<li class="empty">${error || "Loading..."}</li>`;
    if (tab === "whitelist")
      return data.whitelist.length ? html`${data.whitelist.map((p) => row(p.name, p.uuid, button("whitelist-remove", "Remove", p.name)))}` : html`<li class="empty">The whitelist is empty.</li>`;
    if (tab === "ops")
      return data.ops.length ? html`${data.ops.map((p) => row(p.name, `Level ${p.level ?? 4}`, button("deop", "Remove operator", p.name)))}` : html`<li class="empty">There are no operators.</li>`;
    if (tab === "banned") {
      const all = [
        ...data.banned.map((p) => row(p.name, p.reason || "", button("pardon", "Unban", p.name))),
        ...data.bannedIps.map((p) => row(p.ip, p.reason || "", button("pardon-ip", "Unban", p.ip))),
      ];
      return all.length ? html`${all}` : html`<li class="empty">Nobody is banned.</li>`;
    }
    const seen = (n) => history?.players.find((h) => same(h.name, n));
    const about = (p) => {
      const h = seen(p.name);
      const status = isBanned(p.name) ? "Banned" : isListed(p.name) ? "Whitelisted" : "";
      return [status, h ? `last seen ${when(h.lastSeen)}, ${played(h.playedMs)} played` : status ? "" : p.uuid].filter(Boolean).join(" · ");
    };
    return data.known.length
      ? html`${data.known.map((p) => row(p.name, about(p), more(p.name)))}`
      : html`<li class="empty">Players appear here after they have joined once.</li>`;
  }

  const ADD = {
    whitelist: ["whitelist-add", "Add to whitelist", "Player name"],
    ops: ["op", "Make operator", "Player name"],
    banned: ["ban", "Ban", "Player name or IP address"],
  };

  let toolsFor = "";
  function tools() {
    const key = `${tab}|${data?.whitelistEnabled}`;
    if (key === toolsFor) return;
    toolsFor = key;
    const add = ADD[tab];
    render(q(".pv-tools"), html`
      ${tab === "whitelist" && data ? html`<section class="card body"><div class="setting"><div><b>Enforce the whitelist</b><small>Only listed players can join.</small></div><label class="switch"><input type="checkbox" class="wl" aria-label="Enforce the whitelist" ${data.whitelistEnabled ? "checked" : ""}><i></i></label></div></section>` : ""}
      ${add ? html`<form class="row pv-add"><input class="input grow" placeholder="${add[2]}" aria-label="${add[2]}" spellcheck="false" maxlength="45"><button class="btn go">${icon("plus")}${add[1]}</button></form>` : ""}`);
    const wl = q(".wl");
    if (wl) wl.onchange = () => act(wl.checked ? "whitelist-on" : "whitelist-off", "");
    const form = q(".pv-add");
    if (form) form.onsubmit = async (e) => {
      e.preventDefault();
      const input = form.querySelector("input"), v = input.value.trim();
      if (!v) return;
      const isIp = tab === "banned" && /^[\d.]+$|:/.test(v);
      if (await act(isIp ? "ban-ip" : add[0], v)) input.value = "";
    };
  }

  let listMarkup = "", historyMarkup = "";
  function draw() {
    const s = server(id);
    const counts = { online: s.players.length, whitelist: data?.whitelist.length, ops: data?.ops.length, banned: data ? data.banned.length + data.bannedIps.length : undefined, known: data?.known.length };
    const tabs = [["online", "Online"], ["whitelist", "Whitelist"], ["ops", "Operators"], ["banned", "Banned"], ["known", "Seen before"], ["history", "History"]].filter(([k]) => !bare || k === "online" || k === "history");
    render(q(".pv-tabs"), html`${tabs.map(([k, l]) => html`<button data-act="tab" data-k="${k}" aria-pressed="${k === tab}">${l}${counts[k] != null ? ` (${counts[k]})` : ""}</button>`)}`);
    q(".pv-sub").textContent = tab === "history" ? "Recorded by Adit from players joining and leaving." : bare ? "Read from the server's console." : s.status === "running" ? "Changes apply immediately." : s.status === "stopped" ? "Server offline. Changes apply on the next start." : "The server is busy starting or stopping.";
    tools();
    q(".pv-main").hidden = tab === "history";
    // it holds two cards, which have to sit in the page like its others
    q(".pv-history").style.display = tab === "history" ? "contents" : "none";
    if (tab === "history") {
      const next = String(history ? historyView(history, (n) => (linkable(n) ? `#/server/${id}/players/${n}` : "")) : html`<section class="card"><p class="muted body">Loading...</p></section>`);
      if (next !== historyMarkup) render(q(".pv-history"), (historyMarkup = next));
      return;
    }
    const next = String(rows());
    if (next !== listMarkup) render(q(".pv-list"), (listMarkup = next));
  }

  async function load() {
    const [got, seen] = await Promise.allSettled([bare ? Promise.resolve(null) : invoke("player_data", { id }), invoke("player_history", { id })]);
    if (got.status === "fulfilled") { data = got.value; error = ""; }
    else { data = null; error = String(got.reason); }
    if (seen.status === "fulfilled") history = seen.value;
    if (alive) draw();
  }

  async function act(action, target, extra = "") {
    const ok = await attempt(() => invoke("player_action", { id, action, target, extra }));
    // a running server rewrites its list files a moment after the command
    await load();
    setTimeout(() => alive && load(), 1200);
    return ok;
  }

  async function withReason(action, name, verb) {
    const reason = await ask(`${verb} ${name}`, "Reason (optional)", "", verb);
    if (reason !== null) act(action, name, reason);
  }

  actions(page, {
    tab: (t) => { tab = t.dataset.k; draw(); },
    message: async (t) => {
      const text = await ask(`Message ${t.dataset.name}`, "Message", "", "Send");
      if (text) act("message", t.dataset.name, text);
    },
    kick: (t) => withReason("kick", t.dataset.name, "Kick"),
    "whitelist-remove": (t) => act("whitelist-remove", t.dataset.name),
    deop: (t) => act("deop", t.dataset.name),
    pardon: (t) => act("pardon", t.dataset.name),
    "pardon-ip": (t) => act("pardon-ip", t.dataset.name),
    more: (t) => {
      const name = t.dataset.name, s = server(id);
      const online = s.players.some((p) => p.name === name);
      popup(t, [
        { label: isOp(name) ? "Remove operator" : "Make operator", run: () => act(isOp(name) ? "deop" : "op", name) },
        { label: isListed(name) ? "Remove from whitelist" : "Add to whitelist", run: () => act(isListed(name) ? "whitelist-remove" : "whitelist-add", name) },
        ...(online ? ["survival", "creative", "adventure", "spectator"].map((m) => ({ label: `Gamemode: ${m}`, run: () => act("gamemode", name, m) })) : []),
        ...(online ? [{ label: "Kill", danger: true, run: async () => (await confirm(`Kill ${name}`, "The player dies and drops their items.", "Kill", true)) && act("kill", name) }] : []),
        isBanned(name) ? { label: "Unban", run: () => act("pardon", name) } : { label: "Ban", danger: true, run: () => withReason("ban", name, "Ban") },
      ]);
    },
  });

  draw();
  load();
  let last = "";
  return {
    state() {
      const s = server(id);
      draw();
      if (s.status !== last) load();
      last = s.status;
    },
    players() { draw(); load(); },
    task: draw,
    destroy() { alive = false; },
  };
}
