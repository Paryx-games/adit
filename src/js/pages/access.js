import { html, icon, el, render, actions, actionsForLinks, server, state, invoke, attempt, confirm, copy, toast, openUrl, pickPlayit } from "../core.js";

const CLAIM = {
  waiting: "Waiting for you to open the link.",
  approve: "Approve Adit in your browser, then come back here.",
  accepted: "Approved. Finishing up...",
  rejected: "It was declined in the browser. Start again to retry.",
  expired: "The link expired. Start again.",
};

// DNS panels want the name without the zone it is created in, so only the labels in front of it are shown
const recordName = (domain, zone) => {
  const own = zone && domain.endsWith(`.${zone}`) ? domain.slice(0, -zone.length - 1).split(".") : zone === domain ? [] : domain.split(".").slice(0, -2);
  return ["_minecraft", "_tcp", ...own].join(".");
};
const TIPS = {
  cloudflare: "Cloudflare: keep the proxy off (a grey cloud, not orange) on anything this record points to.",
};
const addrRow = (label, value) => html`<div class="addr"><span class="al">${label}</span><code class="selectable" title="${value}">${value}</code><button class="btn icon sm" data-act="copy" data-text="${value}" aria-label="Copy ${label}" data-tip="Copy">${icon("copy")}</button></div>`;

const copyRow = (label, value) => html`<tr><th scope="row">${label}</th><td><code class="selectable">${value}</code></td>
  <td><button class="btn icon sm" data-act="copy" data-text="${value}" aria-label="Copy ${label}" data-tip="Copy">${icon("copy")}</button></td></tr>`;

const STEPS = ["Choose", "Set up", "Domain", "Done"];

export function accessPage(root, id) {
  const key = `adit.access.${id}`;
  let alive = true, st = null, busy = false, step = 0, way = "";
  // where the guide was, and whether a tunnel was being made, survive leaving the page
  const wzKey = `adit.access.wz.${id}`, makingKey = `adit.access.making.${id}`, choiceKey = `adit.access.choice.${id}`;
  try {
    const saved = JSON.parse(localStorage.getItem(wzKey) || "null");
    if (saved) { step = Math.min(3, Math.max(0, saved.step | 0)); way = ["forward", "playit", "lan"].includes(saved.way) ? saved.way : ""; }
  } catch { /* an unreadable note is the same as none */ }
  const saveWz = () => localStorage.setItem(wzKey, JSON.stringify({ step, way }));
  // the playit address as last seen, kept for a minute so a flicker in what playit reports does not show
  let known = null, startedAgent = false, attempts = 0, shownError = "", provider = null;
  const waitFor = document.createElement("div");
  let wantTunnel = Date.now() - +(localStorage.getItem(makingKey) || 0) < 10 * 60 * 1000;
  const want = (on) => {
    wantTunnel = on;
    on ? localStorage.setItem(makingKey, String(Date.now())) : localStorage.removeItem(makingKey);
  };
  const initial = server(id);
  // a custom server gets the settings only: no guide, no Bedrock, and its own playit if it has one
  const unmanaged = !!initial?.unmanaged;
  // a server that already has something set up opens on its settings, the rest on the guide
  let mode = unmanaged ? "config" : localStorage.getItem(key) || (initial?.upnp.enabled || initial?.public.domain || initial?.publicAddress ? "config" : "wizard");
  const chosen = id;
  // the guide shows short steps, and Expand opens everything
  let expanded = localStorage.getItem("adit.access.expanded") === "1";
  const simple = () => mode === "wizard" && !expanded;
  const toggle = () => mode === "wizard" ? html`<button class="btn sm" data-act="expand" aria-expanded="${expanded}">${icon(expanded ? "chev-d" : "chev-r")}${expanded ? "Fewer details" : "Expand"}</button>` : "";

  const stepRow = (letter, title, text, action = "", done = false, on = false, extra = "") => html`<li class="ps ${done ? "done" : on ? "on" : ""}">
    <span class="pn" aria-hidden="true">${done ? icon("check") : letter}</span>
    <div class="grow"><b><span class="sr-only">Step ${letter}: </span>${title}</b><small>${text}</small>${extra}</div><div class="pa">${action}</div></li>`;
  const page = el(html`<div style="display:contents">
    <div class="head"><div class="grow"><h1 class="title">Public access</h1><p class="nw-sub"></p></div><div class="nw-mode"></div></div>
    <div class="nw-stale" style="display:contents"></div>
    <div class="nw-body" style="display:contents"></div>
    <div class="nw-bedrock" style="display:contents"></div>
  </div>`);
  root.appendChild(page);
  actionsForLinks(page);
  const q = (s) => page.querySelector(s);
  const current = () => server(id);
  // which tunnel this server uses is the person's choice, remembered as a tunnel id ("new" while one is being made)
  const freshKey = `adit.access.fresh.${id}`, reqKey = `adit.access.req.${id}`;
  const picked = () => localStorage.getItem(choiceKey);
  const setChoice = (v) => (v ? localStorage.setItem(choiceKey, v) : localStorage.removeItem(choiceKey));
  const usable = () => (st?.tunnels || []).filter((x) => !x.disabled);
  const confirmed = () => usable().find((x) => x.id === picked());
  const tunnel = () => {
    const live = st?.linked ? confirmed() : null;
    if (live) known = { t: live, at: Date.now() };
    else if (!st?.linked) known = null;
    return live || (known && Date.now() - known.at < 60000 ? known.t : undefined);
  };

  /* a full window message while the tunnel is being made, which can take a minute */
  function waiting(on) {
    waitFor.className = "fullwait";
    waitFor.hidden = !on;
    // it covers the page only, so the sidebars and title bar stay as they are
    const area = document.getElementById("main")?.getBoundingClientRect();
    if (area) Object.assign(waitFor.style, { top: `${area.top}px`, left: `${area.left}px` });
    if (!waitFor.isConnected) document.body.appendChild(waitFor);
    if (on && !waitFor.dataset.on) {
      waitFor.dataset.on = "1";
      waitFor.setAttribute("role", "status");
      render(waitFor, html`<i class="spinner big" aria-hidden="true"></i><b>Creating your tunnel</b><small>Playit is handing out an address. This can take a minute.</small><button class="btn" data-act="hideWait">Keep working meanwhile</button>`);
    }
    if (!on) delete waitFor.dataset.on;
  }
  waitFor.addEventListener("click", (e) => { if (e.target.closest('[data-act="hideWait"]')) { waitFor.hidden = true; hidden = true; } });
  let hidden = false;

  function stale() {
    const s = current();
    const t = tunnel();
    render(q(".nw-stale"), html`${s?.public.stale ? html`<div class="banner" role="alert">${icon("alert")}<div class="grow"><b>The address for ${s.name} changed</b>
        ${t ? html`Your playit tunnel is now <code class="selectable">${t.host}:${t.port}</code>.` : "Its tunnel no longer matches."} Update the SRV record for <code class="selectable">${s.public.domain}</code>, then confirm it.</div>
        ${mode === "wizard" ? html`<button class="btn sm go" data-act="settings" data-to="domain">Show the record</button>` : ""}</div>` : ""}`);
  }

  /* ---------- Bedrock ---------- */

  let switching = false;
  function bedrock() {
    const s = current();
    if (!s || s.unmanaged) return;
    const port = s.bedrock?.port || 0;
    const fits = ["paper", "purpur", "fabric", "neoforge"].includes(s.kind);
    const stopped = s.status === "stopped" && !s.task && s.installed;
    const note = !fits ? "Needs a Paper, Purpur, Fabric or NeoForge server."
      : !stopped && !switching ? "Stop the server to change this."
      : "Adds Geyser and Floodgate, so people on phones and consoles can join without a Java account.";
    render(q(".nw-bedrock"), html`<section class="card"><h2>Bedrock players</h2><div class="body">
      <div class="setting"><div><b>Let Bedrock players join</b><small>${note}</small></div>
        <label class="switch"><input type="checkbox" data-act="bedrock" aria-label="Let Bedrock players join" ${port || switching ? "checked" : ""} ${fits && stopped && !switching ? "" : "disabled"}><i></i></label></div>
      ${port ? html`<p class="muted">On your network they join <code class="selectable">${state.system.lanIp || "this PC"}</code>, port <code class="selectable">${port}</code>. From the internet, that port has to be forwarded for both TCP and UDP${s.upnp.enabled ? ", which Adit asks your router to do" : ""}. A playit tunnel only carries Java players.</p>` : ""}
    </div></section>`);
  }

  /* ---------- port forwarding ---------- */

  function forward() {
    const s = current();
    const box = q(".nw-forward");
    if (!s || !box) return;
    if (simple()) return forwardSimple(box, s);
    render(box, html`
      <div class="setting"><div><b>Open the port automatically</b><small>Uses UPnP while the server runs. Many routers keep it off.</small></div>
        <label class="switch"><input type="checkbox" data-act="upnp" aria-label="Open the port automatically" ${s.upnp.enabled ? "checked" : ""}><i></i></label></div>
      <div class="row" style="margin-top:12px"><button class="btn" data-act="check">${icon("pulse")}Check connection</button><button class="btn" data-act="checkNet">${icon("globe")}Test from the internet</button></div>
      <details class="guide"><summary>Forward the port by hand</summary>${handGuide(s)}</details>`);
  }

  const handGuide = (s) => html`<ol>
      <li>Open your router's page in a browser. The address is often <code>192.168.0.1</code> or <code>192.168.1.1</code>, and the login is usually printed on the router.</li>
      <li>Find <b>Port forwarding</b>. Some routers call it Virtual server, NAT or Applications.</li>
      <li>Add a rule for <b>TCP</b> port <code class="selectable">${s.port}</code> to this PC${state.system.lanIp ? html`, <code class="selectable">${state.system.lanIp}</code>` : ""}. Give this PC a fixed address in the router so the rule keeps working.</li>
      <li>If Windows asks, allow ${s.unmanaged ? "the server" : "Java"} through the firewall.</li>
      <li>Start the server and use <b>Test from the internet</b>. Friends join with your public address and the port.</li>
    </ol>
    ${s.unmanaged ? "" : html`<p class="muted">Never forward the RCON port (25575 and up).</p>`}`;

  function forwardSimple(box, s) {
    render(box, html`<ol class="ps-list">
        ${stepRow("a", "Open the port automatically", "Uses UPnP while the server runs. Many routers keep it off.", html`<label class="switch"><input type="checkbox" data-act="upnp" aria-label="Open the port on my router automatically" ${s.upnp.enabled ? "checked" : ""}><i></i></label>`, s.upnp.enabled)}
        ${stepRow("b", "Or forward it by hand", `TCP port ${s.port} to this PC. Only if a does not work.`, "", false, false, html`<details class="guide"><summary>Show how</summary>${handGuide(s)}</details>`)}
        ${stepRow("c", "Test it", "Checks the server and your router.", html`<button class="btn sm" data-act="check">${icon("pulse")}Check</button><button class="btn sm" data-act="checkNet">${icon("globe")}From the internet</button>`)}
      </ol>`);
  }

  async function check(internet) {
    toast("Checking...");
    try {
      const r = await invoke("port_report", { id: chosen, internet });
      for (const f of r.findings) toast(f.text, f.level === "bad" || f.level === "warn");
    } catch (e) {
      toast(String(e), true);
    }
  }

  /* ---------- playit ---------- */

  function playit() {
    const box = q(".nw-playit");
    if (!box) return;
    if (!st) return render(box, html`<p class="muted">Loading...</p>`);
    const s = current();
    const t = tunnel();
    const others = st.tunnels.filter((x) => !x.servers.includes(chosen));
    const head = st.running ? html`<span class="chip status" data-s="running">Running</span>` : html`<span class="chip status" data-s="stopped">Stopped</span>`;
    if (simple()) return playitSimple(box, s, t);
    let main;
    if (st.installing) {
      main = html`<p role="status">${st.installing}...</p>`;
    } else if (!st.installed) {
      main = html`<p class="muted">Adit downloads the official agent and checks it against the checksum GitHub publishes.</p>
        <div class="row"><button class="btn go" data-act="install">${icon("download")}Download the playit agent</button></div>`;
    } else if (!st.linked && st.claimUrl) {
      main = html`<p>Open this link and approve Adit with your playit account:</p>
        <div class="copy" style="margin-top:8px"><code class="selectable">${st.claimUrl}</code><button class="btn icon" data-act="copy" data-text="${st.claimUrl}" aria-label="Copy link" data-tip="Copy link">${icon("copy")}</button></div>
        <div class="row" style="margin-top:10px"><button class="btn go" data-act="openClaim" data-url="${st.claimUrl}">${icon("external")}Open in browser</button><button class="btn" data-act="cancelClaim">Cancel</button></div>
        <p class="muted" role="status" style="margin-top:10px">${CLAIM[st.claimState] || ""}</p>`;
    } else if (!st.linked) {
      main = html`<p class="muted">Link a free playit account. Adit never sees your password, only a key for this agent.</p>
        <div class="row"><button class="btn go" data-act="claim">${icon("globe")}Link my playit account</button></div>
        ${st.claimState === "rejected" || st.claimState === "expired" ? html`<p class="muted" role="status">${CLAIM[st.claimState]}</p>` : ""}`;
    } else {
      main = html`
        <div class="setting"><div><b>Agent</b><small>${st.running ? (st.account && st.account !== "ready" ? `Account status: ${st.account}. Finish setup on playit.gg.` : "Connected to playit.") : "Not running. Tunnels are offline."}</small></div>
          <div class="row">${head}${st.running ? html`<button class="btn sm" data-act="stop">Stop</button>` : html`<button class="btn sm go" data-act="start">Start</button>`}</div></div>
        <div class="setting"><div><b>Start with the service</b><small>Starts the agent whenever the Adit service starts.</small></div>
          <label class="switch"><input type="checkbox" data-act="auto" aria-label="Start the playit agent with the service" ${state.settings.playitAutostart ? "checked" : ""}><i></i></label></div>
        ${s ? (t ? html`<div class="setting"><div><b>${s.name}</b><small>Players join at</small>
            <div class="copy" style="margin-top:8px"><code class="selectable">${t.host}:${t.port}</code><button class="btn icon" data-act="copy" data-text="${t.host}:${t.port}" aria-label="Copy address" data-tip="Copy address">${icon("copy")}</button></div></div>
            </div>`
          : html`<div class="setting"><div><b>${s.name}</b><small>${st.running ? (st.pending || st.creating ? "Waiting for playit to hand out an address..." : choosing() ? "You already have tunnels. Use one, or make a new one." : `No tunnel for port ${s.port} yet.`) : "Start the agent to create a tunnel."}</small>${choosing() ? chooser() : ""}</div>
            ${choosing() ? "" : html`<button class="btn sm go" data-act="tunnel" ${st.running && !busy && !st.creating ? "" : "disabled"}>${icon("plus")}Create tunnel</button>`}</div>`) : ""}
        ${t ? dupes() : ""}
        ${others.length ? html`<p class="muted" style="margin-top:8px">Other tunnels on this account: ${others.map((x) => `${x.name || x.host}:${x.port}`).join(", ")}</p>` : ""}
        <div class="row" style="margin-top:10px"><button class="btn sm" data-act="refresh" ${st.running ? "" : "disabled"}>${icon("redo")}Refresh</button><button class="btn sm danger" data-act="unlink">Unlink account</button></div>`;
    }
    render(box, html`<p class="muted" style="margin-bottom:12px">Free, and works behind any router. It adds a little delay.${st.installed ? ` Agent ${st.version}.` : ""}</p>
      ${main}
      ${st.log.length ? html`<details class="guide"><summary>Agent log</summary><pre class="mono selectable" style="white-space:pre-wrap;margin:8px 0 0">${st.log.join("\n")}</pre></details>` : ""}
      <details class="guide"><summary>Set it up yourself</summary><ol>
        <li>Make a free account at <a class="link" data-url="https://playit.gg">playit.gg</a> and install its program.</li>
        <li>Add a <b>Minecraft Java</b> tunnel to <code>127.0.0.1</code>, port <code>${s ? s.port : 25565}</code>.</li>
        <li>Friends join with the address playit shows.</li>
      </ol></details>`);
  }

  function playitSimple(box, s, t) {
    const done = [st.installed, st.linked, !!t];
    const now = done.findIndex((d) => !d);
    const claiming = !st.linked && st.claimUrl;
    const waitingNow = !t && (busy || st.creating || st.pending > 0);
    render(box, html`<ol class="ps-list">
        ${stepRow("a", "Download the playit agent", st.installed ? `Installed (${st.version}).` : "The official agent, checked against GitHub's checksum.",
          st.installing ? html`<span role="status" class="muted">${st.installing}...</span>` : st.installed ? "" : html`<button class="btn sm go" data-act="install">${icon("download")}Download</button>`, done[0], now === 0)}
        ${stepRow("b", "Link your playit account", st.linked ? "Linked." : "Approve Adit in your browser. It never sees your password.",
          st.linked ? "" : claiming ? html`<button class="btn sm" data-act="cancelClaim">Cancel</button>` : html`<button class="btn sm go" data-act="claim" ${st.installed ? "" : "disabled"}>${icon("globe")}Link account</button>`, done[1], now === 1,
          claiming ? html`<div class="copy" style="padding:8px 0 0"><code class="selectable">${st.claimUrl}</code><button class="btn icon" data-act="copy" data-text="${st.claimUrl}" aria-label="Copy link" data-tip="Copy link">${icon("copy")}</button><button class="btn sm go" data-act="openClaim" data-url="${st.claimUrl}">${icon("external")}Open</button></div><small role="status">${CLAIM[st.claimState] || ""}</small>` : (st.claimState === "rejected" || st.claimState === "expired") ? html`<small role="status">${CLAIM[st.claimState]}</small>` : "")}
        ${stepRow("c", s ? `Create a tunnel for ${s.name}` : "Create a tunnel", t ? "Players can join at this address." : waitingNow ? "Waiting for playit to hand out an address." : choosing() ? "You already have tunnels. Use one, or make a new one." : "Done for you once the agent is ready.",
          t ? "" : waitingNow ? html`<i class="spinner" role="status" aria-label="Waiting"></i>` : choosing() ? "" : html`<button class="btn sm go" data-act="tunnel" ${st.linked ? "" : "disabled"}>${icon("plus")}Create now</button>`, done[2], now === 2,
          t ? html`<div class="copy" style="padding:8px 0 0"><code class="selectable">${t.host}:${t.port}</code><button class="btn icon" data-act="copy" data-text="${t.host}:${t.port}" aria-label="Copy address" data-tip="Copy address">${icon("copy")}</button></div>${dupes()}` : choosing() ? chooser() : "")}
      </ol>`);
  }

  /* ---------- a custom server's own playit ---------- */

  let drawnOwn = "";
  function own() {
    const s = current();
    const box = q(".nw-own");
    if (!box || !s) return;
    const next = String(html`<div class="setting"><div><b>Your own playit program</b><small class="selectable">${s.playitExe || "Optional. Runs while the server does."}</small></div>
        <div class="row"><button class="btn sm" data-act="pickPlayit">${icon("file")}${s.playitExe ? "Change" : "Choose"}</button>
        ${s.playitExe || s.runPlayit ? html`<label class="switch"><input type="checkbox" name="runPlayit" aria-label="Run playit with the server" ${s.runPlayit ? "checked" : ""}><i></i></label>` : ""}</div></div>
      ${s.runPlayit ? html`<p class="muted">Adit's own playit is not used for this server. ${s.playitWindow ? "It shows in a terminal window." : "Output is under the terminal button at the top."}</p>` : ""}`);
    if (box.innerHTML === "" || next !== drawnOwn) render(box, (drawnOwn = next));
    // two agents would knock each other off, so only one of them is offered
    q(".nw-playit").hidden = s.runPlayit;
  }
  page.addEventListener("change", (e) => {
    if (e.target.name === "runPlayit") attempt(() => invoke("update_server", { id, patch: { runPlayit: e.target.checked } }), "Saved");
  });

  async function loadPlayit() {
    try {
      st = await invoke("playit_status");
    } catch (e) {
      st = null;
      toast(String(e), true);
    }
    if (!alive) return;
    // a problem is said once, as a notification, rather than left sitting in the page
    if (st?.error && st.error !== shownError) toast(st.error, true);
    shownError = st?.error || "";
    playit();
    stale();
    suggest();
    if (mode === "wizard" && step === 1 && way === "playit") q(".wz-nav .go")?.toggleAttribute("disabled", !tunnel());
    automate();
  }

  // every tunnel on the account is offered, with the ones already leading to this server marked
  const offers = () => usable();
  const extras = () => (picked() && confirmed() ? usable().filter((x) => x.servers.includes(chosen) && x.id !== picked()) : []);
  const choosing = () => !!st?.linked && st.running && !tunnel() && !busy && !st.creating && st.pending === 0 && offers().length > 0 && picked() !== "new";

  /** Once the agent is downloaded and linked, starts it and asks for the tunnel without another click. */
  function automate() {
    if (unmanaged && current()?.runPlayit) return waiting(false);
    // a tunnel this page asked for that has now appeared becomes the chosen one
    if (wantTunnel && st?.linked && !confirmed() && localStorage.getItem(reqKey)) {
      let before = [];
      try { before = JSON.parse(localStorage.getItem(freshKey) || "[]"); } catch { /* none */ }
      const made = usable().find((x) => x.chosenFor.includes(chosen) && !before.includes(x.id));
      if (made) setChoice(made.id);
    }
    const t = tunnel();
    const making = !t && !choosing() && (busy || st?.creating || st?.pending > 0);
    waiting(!!making && !hidden);
    if (t) { hidden = false; want(false); localStorage.removeItem(reqKey); localStorage.removeItem(freshKey); }
    if (!wantTunnel || !st?.installed || !st.linked || t || busy || st.creating) return;
    if (!st.running) {
      if (!startedAgent) {
        startedAgent = true;
        invoke("playit_start", { id: chosen }).catch(() => {});
      }
      return;
    }
    // with tunnels already on the account the person picks; with none, one is made without asking
    if (choosing()) return;
    if (picked() !== "new" && offers().length > 0) return;
    if (Date.now() - +(localStorage.getItem(reqKey) || 0) < 90000 || st.pending > 0) return;
    if (attempts < 3) {
      attempts += 1;
      // the agent needs a moment to register before playit will take a tunnel for it
      setTimeout(() => alive && createTunnel(), 2500);
    }
  }

  const chooser = () => html`<div class="choose-tunnel" role="group" aria-label="Tunnels already on your playit account">
    ${offers().map((x) => html`<div class="ct"><div class="grow"><b class="mono">${x.host}:${x.port}</b><small>${x.name || "Unnamed"}, ${x.servers.includes(chosen) ? "already leads to this server" : `leads to port ${x.localPort}`}</small></div>
      <button class="btn sm" data-act="useExisting" data-tid="${x.id}">Use this</button></div>`)}
    <div class="row"><button class="btn sm go" data-act="newTunnel">${icon("plus")}Create a new tunnel instead</button></div></div>`;
  const dupes = () => extras().length ? html`<div class="row" style="margin-top:8px"><small class="muted grow">${extras().length} other tunnel${extras().length === 1 ? "" : "s"} on your account also lead${extras().length === 1 ? "s" : ""} to this server.</small><button class="btn sm" data-act="removeExtras">Remove ${extras().length === 1 ? "it" : "them"}</button></div>` : "";

  async function createTunnel() {
    if (busy || tunnel() || st?.creating) return;
    if (offers().length > 0 && picked() !== "new") return;
    localStorage.setItem(freshKey, JSON.stringify(usable().map((x) => x.id)));
    localStorage.setItem(reqKey, String(Date.now()));
    busy = true;
    playit();
    waiting(true);
    try {
      await invoke("playit_tunnel", { id: chosen, force: picked() === "new" });
    } catch (e) {
      toast(String(e), true);
    }
    busy = false;
    loadPlayit();
  }

  /* ---------- cloudflare ---------- */

  function cloudflare() {
    const box = q(".nw-cloudflare");
    if (box) render(box, html`
    <p class="muted">Hides your home address, but every player has to run <code>cloudflared</code> on their own PC to connect, so it is rarely worth it. Prefer port forwarding or playit.gg.</p>
    <ol class="guide" style="margin-top:8px;padding-left:20px">
      <li>Add your domain to <a class="link" data-url="https://dash.cloudflare.com">Cloudflare</a> and install <a class="link" data-url="https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/">cloudflared</a> here.</li>
      <li>In Zero Trust, make a tunnel with a public hostname such as <code>mc.example.com</code> and the service <code>tcp://localhost:${current()?.port || 25565}</code>.</li>
      <li>Each player runs <code>cloudflared access tcp --hostname mc.example.com --url localhost:${current()?.port || 25565}</code> and joins <code>localhost:${current()?.port || 25565}</code>.</li>
    </ol>`);
  }

  /* ---------- custom domain ---------- */

  function domain() {
    const s = current();
    const box = q(".nw-domain");
    if (!s || !box) return;
    const p = s.public;
    if (srvFound(p) && !editingDomain) {
      render(box, html`<div class="setting"><div><b>${p.domain}</b><small>The SRV record is set up and leads to <code class="selectable">${p.targetHost}:${p.targetPort}</code>. Players join with just the name.</small></div>
        <div class="row"><span class="chip status" data-s="running">Detected</span><button class="btn sm" data-act="checkRecord">${icon("pulse")}Check again</button><button class="btn sm" data-act="editDomain">Change</button></div></div>`);
      return;
    }
    render(box, html`
      <p class="muted">Players type a name you own, with no port, through an SRV record that points at your address.</p>
      <div class="form" style="margin-top:12px">
        <label class="field wide"><span>Domain players will type</span><input class="input" name="domain" value="${p.domain}" placeholder="mc.example.com" spellcheck="false" autocomplete="off"></label>
        <label class="field"><span>Points to (host)</span><input class="input" name="host" value="${p.targetHost}" placeholder="your-playit-host.playit.gg" spellcheck="false" autocomplete="off"></label>
        <label class="field"><span>Port</span><input class="input" name="port" type="number" min="1" max="65535" value="${p.targetPort || ""}" placeholder="12345"></label>
      </div>
      <p class="muted nw-suggest" style="margin-top:8px"></p>
      <div class="nw-record"></div>
      <div class="row" style="margin-top:12px"><button class="btn go" data-act="saveDomain">${icon("save")}Save</button>
        <button class="btn" data-act="checkRecord">${icon("pulse")}Check the record</button>
        ${p.stale ? html`<button class="btn" data-act="updated">I updated the record</button>` : ""}</div>`);
    record();
    suggest();
  }

  // what the form says, or what is saved while the form is not shown
  const fields = () => {
    const p = current()?.public;
    const typed = (name) => q(`[name="${name}"]`)?.value;
    return { domain: (typed("domain") ?? p?.domain ?? "").trim().toLowerCase(), host: (typed("host") ?? p?.targetHost ?? "").trim().toLowerCase(), port: +(typed("port") ?? p?.targetPort ?? 0) };
  };
  // the service looks the record up whenever it starts, and a check here updates it too
  const srvFound = (p) => !!p.domain && p.detected && !p.stale;
  let editingDomain = false;

  function record() {
    const box = q(".nw-record");
    if (!box) return;
    const { domain: d, host, port } = fields();
    if (!d || !d.includes(".")) return render(box, html``);
    const zone = provider?.domain === d ? provider.zone : "";
    render(box, html`<table class="tbl srv" style="margin-top:12px"><tbody>
      ${copyRow("Type", "SRV")}
      ${copyRow("Name", recordName(d, zone))}
      ${copyRow("Priority", "0")}
      ${copyRow("Weight", "5")}
      ${copyRow("Port", port ? String(port) : "(the tunnel's port)")}
      ${copyRow("Target", host || "(the tunnel's host)")}
    </tbody></table>
    ${provider?.domain === d && TIPS[provider.kind] ? html`<p class="muted" style="margin-top:8px">${TIPS[provider.kind]}</p>` : ""}`);
  }

  function suggest() {
    const note = q(".nw-suggest");
    if (!note) return;
    const t = tunnel();
    const { host, port } = fields();
    if (!t) return render(note, html``);
    const same = host === t.host.toLowerCase() && port === t.port;
    render(note, same ? html`These match your playit tunnel.` : html`Your playit tunnel is <code class="selectable">${t.host}:${t.port}</code>. <button class="btn sm" data-act="useTunnel">Use these</button>`);
  }

  async function saveDomain(extra = {}) {
    const f = fields();
    const target = { host: f.host, port: f.port, ...extra };
    // a record only counts as found if it was seen for exactly what is being saved
    const was = current()?.public;
    const unchanged = !!was && !was.stale && was.domain === f.domain && was.targetHost === target.host && was.targetPort === target.port;
    const detected = extra.detected ?? (unchanged && was.detected);
    const done = await attempt(() => invoke("update_server", { id: chosen, patch: { public: { domain: f.domain, targetHost: target.host, targetPort: target.port, stale: false, detected } } }), "Saved");
    if (done !== false) editingDomain = false;
    return done;
  }

  /* ---------- events ---------- */

  page.addEventListener("input", (e) => {
    if (e.target.closest(".nw-domain")) { record(); suggest(); }
  });
  // switches are checkboxes, so they are handled on change
  page.addEventListener("change", async (e) => {
    const t = e.target.closest("input[data-act]");
    if (!t) return;
    if (t.dataset.act === "bedrock") {
      switching = true;
      const on = t.checked;
      bedrock();
      await attempt(() => invoke("set_bedrock", { id: chosen, on }), on ? "Bedrock players can join after the next start" : "Bedrock support removed");
      switching = false;
      if (alive) bedrock();
    } else if (t.dataset.act === "upnp") {
      const s = current();
      await attempt(() => invoke("update_server", { id: chosen, patch: { upnp: { ...s.upnp, enabled: t.checked } } }), "Saved");
    } else if (t.dataset.act === "auto") {
      await attempt(() => invoke("save_settings", { settings: { ...state.settings, playitAutostart: t.checked } }), "Saved");
      state.settings.playitAutostart = t.checked;
    }
  });

  const playitCall = async (name, done) => {
    await attempt(() => invoke(name, { id: chosen }), done);
    loadPlayit();
  };

  actions(page, {
    pickPlayit: () => pickPlayit(id),
    copy: (t) => copy(t.dataset.text),
    check: () => check(false),
    checkNet: async () => {
      const s = current();
      const host = s.publicAddress || "your public address";
      if (await confirm("Test from the internet", `A public service (api.mcsrvstat.us) will try to connect to ${host}:${s.port}. That sends it the address and port. The server has to be running.`, "Test")) check(true);
    },
    install: () => { want(true); playitCall("playit_install"); },
    claim: async () => {
      want(true);
      let url = "";
      await attempt(async () => { url = await invoke("playit_claim"); });
      if (url) openUrl(url);
      loadPlayit();
    },
    expand: () => {
      expanded = !expanded;
      localStorage.setItem("adit.access.expanded", expanded ? "1" : "0");
      view();
    },
    cancelClaim: () => playitCall("playit_claim_cancel"),
    start: () => playitCall("playit_start", "Starting the agent"),
    stop: () => playitCall("playit_stop", "Agent stopped"),
    refresh: () => playitCall("playit_refresh"),
    tunnel: async () => {
      want(true);
      setChoice("new");
      localStorage.removeItem(reqKey);
      attempts = 0;
      if (!st?.running) {
        await invoke("playit_start", { id: chosen }).catch((e) => toast(String(e), true));
        await new Promise((done) => setTimeout(done, 3000));
      }
      createTunnel();
    },
    unlink: async () => {
      if (!(await confirm("Unlink playit", "The agent stops and Adit forgets its key. Your tunnels stay on your playit account, and you can link it again later.", "Unlink", true))) return;
      known = null;
      want(false);
      for (const k of [choiceKey, reqKey, freshKey]) localStorage.removeItem(k);
      await playitCall("playit_unlink", "Account unlinked");
    },
    useTunnel: () => {
      const t = tunnel();
      if (!t) return;
      q('[name="host"]').value = t.host;
      q('[name="port"]').value = t.port;
      record();
      suggest();
    },
    saveDomain: () => saveDomain(),
    editDomain: () => { editingDomain = true; domain(); },
    updated: async () => {
      const t = tunnel();
      if (t) { q('[name="host"]').value = t.host; q('[name="port"]').value = t.port; }
      if (await saveDomain()) { stale(); domain(); }
    },
    checkRecord: async () => {
      const f = fields();
      if (!f.domain || !f.host || !f.port) return toast("Fill in the domain, host and port first", true);
      if (!(await confirm("Check the record", `Cloudflare's public DNS (1.1.1.1) will be asked about ${f.domain}, which sends it the name.`, "Check"))) return;
      try {
        const [r, who] = await Promise.all([invoke("srv_check", { domain: f.domain, host: f.host, port: f.port }), invoke("dns_provider", { domain: f.domain })]);
        provider = { ...who, domain: f.domain };
        record();
        if (r.matches) toast("The record leads to this address");
        else toast(r.records.length ? "A record exists but it does not lead to this address yet" : "No SRV record found yet. New records can take a few minutes to appear", true);
        for (const x of r.records) toast(`Found ${r.name}: ${x.priority} ${x.weight} ${x.port} ${x.target}`);
        if (r.matches) {
          // a record that leads to the address settles the domain, so it is saved and the page shows it as done
          if (await saveDomain({ detected: true })) {
            stale();
            domain();
            navLabel();
          }
        } else if (current()?.public.detected) {
          // it was there before and is not now
          await saveDomain({ detected: false });
          domain();
          navLabel();
        }
      } catch (e) {
        toast(String(e), true);
      }
    },
    way: (t) => {
      way = t.dataset.way;
      step = way === "lan" ? 3 : 1;
      if (way === "playit") want(true);
      saveWz();
      view();
      automate();
    },
    back: () => { step = way === "lan" && step === 3 ? 0 : step - 1; saveWz(); view(); },
    next: () => { if (step === 3) { saveWz(); return switchTo("config"); } step += 1; saveWz(); view(); },
    useExisting: async (t) => {
      busy = true;
      playit();
      const done = await attempt(() => invoke("playit_use_tunnel", { id: chosen, tunnelId: t.dataset.tid }));
      if (done !== false) { setChoice(t.dataset.tid); want(false); }
      busy = false;
      loadPlayit();
    },
    newTunnel: () => {
      want(true);
      setChoice("new");
      localStorage.removeItem(reqKey);
      attempts = 0;
      loadPlayit();
    },
    removeExtras: async () => {
      const list = extras();
      if (!(await confirm("Remove extra tunnels", `${list.length} other tunnel${list.length === 1 ? "" : "s"} on your playit account point at this server. They are deleted from playit.gg. The one in use stays.`, "Remove", true))) return;
      for (const x of list) await attempt(() => invoke("playit_delete_tunnel", { tunnelId: x.id }));
      loadPlayit();
    },
    settings: (t) => {
      switchTo("config");
      if (t.dataset.to === "domain") q(".nw-domain")?.scrollIntoView({ block: "center" });
    },
    guide: () => { step = 0; way = ""; saveWz(); switchTo("wizard"); },
    notSure: () => check(false),
  });

  function switchTo(next) {
    mode = next;
    localStorage.setItem(key, mode);
    view();
  }

  /* ---------- the two views: a guided setup and the settings ---------- */

  const choice = (value, title, text, chip = "") => html`<button class="wz-opt" data-act="way" data-way="${value}"><b>${title}${chip ? html` <span class="chip">${icon("check")}${chip}</span>` : ""}</b><small>${text}</small></button>`;

  function wizardMarkup() {
    const s = current();
    const steps = html`<ol class="wz-steps" aria-label="Progress">${STEPS.map((label, i) => html`<li class="${i === step ? "on" : i < step ? "done" : ""}" ${i === step ? html`aria-current="step"` : ""}><span>${i + 1}</span>${label}</li>`)}</ol>`;
    const nav = (next, label = "Next", off = false) => html`<div class="row wz-nav"><button class="btn" data-act="back">Back</button>${next ? html`<button class="btn go" data-act="next" ${off ? "disabled" : ""}>${label}</button>` : ""}</div>`;
    if (step === 0) {
      return html`${steps}<section class="card"><h2>How should friends join ${s.name}?</h2><div class="body">
        <div class="wz-opts">
          ${choice("forward", "Forward a port on my router", "Free and fast. Easiest if you can sign in to your router.", "Easiest")}
          ${choice("playit", "I cannot use my router", "playit.gg, a free tunnel that Adit sets up for you. Works on shared networks.", "Recommended if you cannot forward")}
          ${choice("lan", "Only my home network", "Nothing to set up.")}
        </div>
        <div class="row" style="margin-top:12px"><button class="btn" data-act="notSure">${icon("pulse")}Not sure? Check my connection</button></div>
      </div></section>`;
    }
    if (step === 1 && way === "forward") return html`${steps}<section class="card"><h2>Port forwarding ${toggle()}</h2><div class="body nw-forward"></div></section>${nav(true)}`;
    if (step === 1) return html`${steps}<section class="card"><h2>playit.gg ${toggle()}</h2><div class="body nw-playit"></div></section>${nav(true, "Next", !tunnel())}`;
    if (step === 2) return html`${steps}<section class="card"><h2>Your own domain <span class="chip">Optional</span></h2><div class="body nw-domain"></div></section>${nav(true, srvFound(current()?.public || {}) ? "Next" : "Skip for now")}`;
    // the last step says what to share
    const t = tunnel();
    const lines = [];
    if (way === "lan") lines.push(["On your home network", `${state.system.lanIp || "this PC's address"}:${s.port}`]);
    if (way === "forward") lines.push(["From the internet", `${s.publicAddress || "your public IP address"}${s.publicAddress?.includes(":") ? "" : `:${s.port}`}`]);
    if (way === "playit") lines.push(["From the internet", t ? `${t.host}:${t.port}` : "create the tunnel in the previous step"]);
    if (s.public.domain) lines.push(["Your domain", s.public.domain]);
    lines.unshift(["On this PC", `localhost:${s.port}`]);
    return html`${steps}<section class="card"><h2>You are set</h2><div class="body">
      <p class="muted">Friends join ${s.name} here once it is running.</p>
      <div class="addrs">${lines.map(([label, value]) => addrRow(label, value))}</div>
    </div></section>${nav(true, "Finish")}`;
  }

  function configMarkup() {
    if (unmanaged) return html`
    <section class="card"><h2>playit.gg</h2><div class="body"><div class="nw-own"></div><div class="nw-playit"></div></div></section>
    <section class="card"><h2>Port forwarding</h2><div class="body nw-forward"></div></section>
    <section class="card"><h2>Your own domain</h2><div class="body nw-domain"></div></section>`;
    return html`
    <section class="card"><h2>Port forwarding</h2><div class="body nw-forward"></div></section>
    <section class="card"><h2>playit.gg</h2><div class="body nw-playit"></div></section>
    <section class="card"><h2>Your own domain</h2><div class="body nw-domain"></div></section>
    <section class="card"><div class="body"><details class="guide" style="margin:0"><summary>Advanced: Cloudflare Tunnel</summary><div class="nw-cloudflare" style="margin-top:10px"></div></details></div></section>`;
  }

  // the domain step can be skipped until the record for a domain has been found
  function navLabel() {
    if (mode === "wizard" && step === 2) {
      const go = q(".wz-nav .go");
      if (go) go.textContent = srvFound(current()?.public || {}) ? "Next" : "Skip for now";
    }
  }

  function view() {
    const wizard = mode === "wizard";
    render(q(".nw-mode"), unmanaged ? html`` : wizard ? html`<button class="btn" data-act="settings">Skip to settings</button>` : html`<button class="btn" data-act="guide">${icon("redo")}Setup guide</button>`);
    render(q(".nw-body"), wizard ? wizardMarkup() : configMarkup());
    forward();
    playit();
    own();
    domain();
    cloudflare();
    stale();
    bedrock();
    // a playit step cannot move on until it has a tunnel
    if (wizard && step === 1 && way === "playit") q(".wz-nav .go")?.toggleAttribute("disabled", !tunnel());
    note();
  }

  function note() {
    const s = current();
    q(".nw-sub").textContent = s ? `${s.name}, port ${s.port}` : "";
  }

  view();
  loadPlayit();
  let lastPublic = JSON.stringify(current()?.public);
  return {
    state() {
      note();
      stale();
      bedrock();
      own();
      navLabel();
      // forms keep what is being typed, only the parts that mirror saved state are redrawn
      if (!q(".nw-domain input:focus")) {
        const s = current();
        if (s && JSON.stringify(s.public) !== lastPublic) { lastPublic = JSON.stringify(s.public); domain(); }
      }
    },
    playit: loadPlayit,
    destroy() { alive = false; waitFor.remove(); },
  };
}
