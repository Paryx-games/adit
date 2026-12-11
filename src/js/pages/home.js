import { html, icon, el, render, actions, state, gb, STATUS, statusOf, STATUS_TIPS, powerButtons, powerActions, bannerActions, software } from "../core.js";

export function home(root) {
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Your servers</h1><p class="hm-sub"></p></div>
      <div class="row"><a class="btn icon" href="#/new/import" style="text-decoration:none" aria-label="Import server" data-tip="Import server" data-sub="Copy a server folder from this PC into Adit">${icon("upload")}</a>
      <a class="btn go" href="#/new" style="text-decoration:none">${icon("plus")}New server</a></div></div>
    <section class="stats hm-stats"></section>
    <div class="hm-list"></div>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);
  let last = "";

  function totals() {
    const live = state.servers.filter((s) => s.status !== "stopped");
    const players = state.servers.reduce((a, s) => a + s.players.length, 0);
    const mem = live.reduce((a, s) => a + (s.last?.mem || 0), 0);
    const cpu = live.reduce((a, s) => a + (s.last?.cpu || 0), 0);
    const total = state.system.memoryMb || 1;
    const card = (label, ic, c, value, ratio) => html`<div class="card stat" style="--c:var(${c})"><div class="top"><span class="ic">${icon(ic)}</span>${label}</div><strong>${value}</strong><div class="track"><i style="--p:${Math.min(1, Math.max(0, ratio))}"></i></div></div>`;
    render(q(".hm-stats"), html`
      ${card("Running", "pulse", "--brand", html`${live.length} <small>/ ${state.servers.length}</small>`, state.servers.length ? live.length / state.servers.length : 0)}
      ${card("Players online", "users", "--orange", players, players / 20)}
      ${card("Server memory", "disk", "--blue", html`${gb(mem)} <small>/ ${gb(total)} GB</small>`, mem / total)}
      ${card("Server CPU", "cpu", "--purple", `${Math.round(cpu)}%`, cpu / 100)}`);
  }

  function draw() {
    q(".hm-stats").style.display = state.servers.length ? "" : "none";
    q(".hm-sub").textContent = state.servers.length ? "Local Minecraft servers managed by Adit." : "";
    totals();
    const markup = String(state.servers.length
      ? html`<div class="grid">${state.servers.map((s) => html`<article class="card scard" data-mk="${s.id}">
          <a href="#/server/${s.id}"><canvas data-icon="${s.icon}" data-sid="${s.id}"></canvas><div><b>${s.name}</b><span class="muted">${software(s, [s.kindLabel, s.mcVersion].filter(Boolean).join(" "))} · port ${s.port}</span></div></a>
          <div class="chips" style="margin:0"><span class="chip status" data-swap data-s="${statusOf(s)}" ${STATUS_TIPS[statusOf(s)] ? html`data-tip="${STATUS_TIPS[statusOf(s)]}"` : ""}>${STATUS[statusOf(s)]}</span>${s.origin ? html`<span class="chip" data-tip="Imported from this PC" data-sub="${s.origin.path}">${icon("folder")}Imported</span>` : ""}<span class="chip">${icon("users")}${s.players.length} / ${s.maxPlayers}</span>
          ${s.task ? html`<span class="chip">${s.task.label}${s.task.progress != null ? ` ${Math.round(s.task.progress * 100)}%` : ""}</span>` : ""}${s.error ? html`<span class="chip" style="color:var(--red)" data-tip="${s.error}">${icon("alert")}Problem</span>` : ""}</div>
          <div class="actions">${!s.installed && !s.task ? html`<button class="btn sm go" data-act="retry" data-id="${s.id}">Retry install</button>` : powerButtons(s, true)}</div>
        </article>`)}</div>`
      : html`<section class="card hero-empty"><canvas data-icon="grass"></canvas><h1 class="title">Create your first server</h1><p class="muted">Adit downloads the server software and Java for you, or copies a folder you already have.</p><div class="row" style="justify-content:center"><a class="btn go" href="#/new" style="text-decoration:none">${icon("plus")}New server</a><a class="btn" href="#/new/import" style="text-decoration:none">${icon("upload")}Import server</a></div></section>`);
    if (markup !== last) render(q(".hm-list"), (last = markup));
  }

  actions(page, { ...powerActions, ...bannerActions });
  draw();
  return { state: draw, task: draw, players: draw, metrics: totals };
}
