import { html, icon, el, render, actions, actionsForLinks, server, state, invoke, attempt, confirm, copy, toast, openUrl } from "../core.js";

const LEVEL = { ok: ["OK", "check"], info: ["Note", "pulse"], warn: ["Check", "alert"], bad: ["Problem", "alert"] };
const CLAIM = {
  waiting: "Waiting for you to open the link.",
  approve: "Approve Adit in your browser, then come back here.",
  accepted: "Approved. Finishing up...",
  rejected: "It was declined in the browser. Start again to retry.",
  expired: "The link expired. Start again.",
};

// the record is created under the domain's zone, so most DNS panels want the name without it
const zoneName = (domain) => ["_minecraft", "_tcp", ...domain.split(".").slice(0, -2)].join(".");

const copyRow = (label, value, hint = "") => html`<tr><th scope="row">${label}</th><td><code class="selectable">${value}</code>${hint ? html`<small class="muted"> ${hint}</small>` : ""}</td>
  <td><button class="btn icon sm" data-act="copy" data-text="${value}" aria-label="Copy ${label}" data-tip="Copy">${icon("copy")}</button></td></tr>`;

const STEPS = ["Choose", "Set up", "Domain", "Done"];

export function accessPage(root, id) {
  const key = `adit.access.${id}`;
  let alive = true, st = null, busy = false, step = 0, way = "";
  const initial = server(id);
  // a server that already has something set up opens on its settings, the rest on the guide
  let mode = localStorage.getItem(key) || (initial?.upnp.enabled || initial?.public.domain || initial?.publicAddress ? "config" : "wizard");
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
  </div>`);
  root.appendChild(page);
  actionsForLinks(page);
  const q = (s) => page.querySelector(s);
  const current = () => server(id);
  const tunnel = () => st?.tunnels.find((t) => t.serverId === chosen && !t.disabled);

  function stale() {
    const s = current();
    const t = tunnel();
    render(q(".nw-stale"), html`${s?.public.stale ? html`<div class="banner" role="alert">${icon("alert")}<div class="grow"><b>The address for ${s.name} changed</b>
        ${t ? html`Your playit tunnel is now <code class="selectable">${t.host}:${t.port}</code>.` : "Its tunnel no longer matches."} Update the SRV record for <code class="selectable">${s.public.domain}</code>, then confirm it.</div>
        ${mode === "wizard" ? html`<button class="btn sm go" data-act="settings" data-to="domain">Show the record</button>` : ""}</div>` : ""}`);
  }

  /* ---------- port forwarding ---------- */

  function forward() {
    const s = current();
    const box = q(".nw-forward");
    if (!s || !box) return;
    if (simple()) return forwardSimple(box, s);
    render(box, html`
      <div class="setting"><div><b>Open the port on my router automatically</b><small>Uses UPnP when the server starts and closes the port when it stops. Many routers keep UPnP switched off, and then the port has to be forwarded by hand.</small></div>
        <label class="switch"><input type="checkbox" data-act="upnp" aria-label="Open the port on my router automatically" ${s.upnp.enabled ? "checked" : ""}><i></i></label></div>
      <div class="row" style="margin-top:10px"><button class="btn" data-act="check">${icon("pulse")}Check connection</button><button class="btn" data-act="checkNet">${icon("globe")}Test from the internet</button></div>
      <ul class="findings nw-find" aria-live="polite"></ul>
      <details class="guide"><summary>How to forward the port by hand</summary>${handGuide(s)}</details>`);
  }

  const handGuide = (s) => html`<ol>
      <li>Open your router's page in a browser. The address is often <code>192.168.0.1</code> or <code>192.168.1.1</code>, and the login is usually printed on the router.</li>
      <li>Find <b>Port forwarding</b>. Some routers call it Virtual server, NAT or Applications.</li>
      <li>Add a rule for <b>TCP</b> port <code class="selectable">${s.port}</code> to this PC${state.system.lanIp ? html`, <code class="selectable">${state.system.lanIp}</code>` : ""}. Give this PC a fixed address in the router so the rule keeps working.</li>
      <li>If Windows asks, allow Java through the firewall.</li>
      <li>Start the server and use <b>Test from the internet</b>. Friends join with your public address and the port.</li>
    </ol>
    <p class="muted">Do not forward the RCON port (25575 and up). Adit uses it only on this PC.</p>`;

  function forwardSimple(box, s) {
    render(box, html`<div class="row"><span class="muted grow">Free and fast. Try the automatic way first.</span>${toggle()}</div>
      <ol class="ps-list">
        ${stepRow("a", "Open the port automatically", "Uses UPnP while the server runs. Many routers keep it off, and then use step b.", html`<label class="switch"><input type="checkbox" data-act="upnp" aria-label="Open the port on my router automatically" ${s.upnp.enabled ? "checked" : ""}><i></i></label>`, s.upnp.enabled)}
        ${stepRow("b", "Or forward it by hand", `TCP port ${s.port} to this PC. Only needed if step a does not work.`, "", false, false, html`<details class="guide"><summary>Show how</summary>${handGuide(s)}</details>`)}
        ${stepRow("c", "Test it", "Checks the server, your router and your internet connection.", html`<button class="btn sm" data-act="check">${icon("pulse")}Check</button><button class="btn sm" data-act="checkNet">${icon("globe")}From the internet</button>`)}
      </ol>
      <ul class="findings nw-find" aria-live="polite"></ul>`);
  }

  async function check(internet) {
    const list = q(".nw-find");
    render(list, html`<li class="muted">Checking...</li>`);
    try {
      const r = await invoke("port_report", { id: chosen, internet });
      render(list, html`${r.findings.map((f) => html`<li class="finding ${f.level}"><span class="lvl">${icon(LEVEL[f.level][1])}${LEVEL[f.level][0]}</span><span class="selectable">${f.text}</span></li>`)}`);
    } catch (e) {
      render(list, html`<li class="finding bad"><span class="lvl">${icon("alert")}Problem</span><span>${String(e)}</span></li>`);
    }
  }

  /* ---------- playit ---------- */

  function playit() {
    const box = q(".nw-playit");
    if (!box) return;
    if (!st) return render(box, html`<p class="muted">Loading...</p>`);
    const s = current();
    const t = tunnel();
    const others = st.tunnels.filter((x) => x !== t);
    const head = st.running ? html`<span class="chip status" data-s="running">Running</span>` : html`<span class="chip status" data-s="stopped">Stopped</span>`;
    if (simple()) return playitSimple(box, s, t);
    let main;
    if (st.installing) {
      main = html`<p role="status">${st.installing}...</p>`;
    } else if (!st.installed) {
      main = html`<p class="muted">Adit downloads the official playit agent from playit's GitHub releases and checks it against the checksum GitHub publishes before it is used. It runs in the background without a window, only while you want it to.</p>
        <div class="row"><button class="btn go" data-act="install">${icon("download")}Download the playit agent</button></div>`;
    } else if (!st.linked && st.claimUrl) {
      main = html`<p>Open this link, sign in or create a free playit account, and approve Adit:</p>
        <div class="copy"><code class="selectable">${st.claimUrl}</code><button class="btn icon" data-act="copy" data-text="${st.claimUrl}" aria-label="Copy link" data-tip="Copy link">${icon("copy")}</button></div>
        <div class="row" style="margin-top:10px"><button class="btn go" data-act="openClaim" data-url="${st.claimUrl}">${icon("external")}Open in browser</button><button class="btn" data-act="cancelClaim">Cancel</button></div>
        <p class="muted" role="status" style="margin-top:10px">${CLAIM[st.claimState] || ""}</p>`;
    } else if (!st.linked) {
      main = html`<p class="muted">Link a free playit account so Adit can start the agent and create tunnels for you. Adit never sees your playit password, only a key for this agent, kept in the playit folder of Adit's data folder.</p>
        <div class="row"><button class="btn go" data-act="claim">${icon("globe")}Link my playit account</button></div>
        ${st.claimState === "rejected" || st.claimState === "expired" ? html`<p class="muted" role="status">${CLAIM[st.claimState]}</p>` : ""}`;
    } else {
      main = html`
        <div class="setting"><div><b>Agent</b><small>${st.running ? (st.account && st.account !== "ready" ? `Account status: ${st.account}. Finish setup on playit.gg.` : "Connected to playit.") : "Not running. Tunnels are offline."}</small></div>
          <div class="row">${head}${st.running ? html`<button class="btn sm" data-act="stop">Stop</button>` : html`<button class="btn sm go" data-act="start">Start</button>`}</div></div>
        <div class="setting"><div><b>Start with the service</b><small>Starts the agent whenever the Adit service starts.</small></div>
          <label class="switch"><input type="checkbox" data-act="auto" aria-label="Start the playit agent with the service" ${state.settings.playitAutostart ? "checked" : ""}><i></i></label></div>
        ${s ? (t ? html`<div class="setting"><div><b>${s.name}</b><small>Players can join at:</small>
            <div class="copy" style="margin-top:6px"><code class="selectable">${t.host}:${t.port}</code><button class="btn icon" data-act="copy" data-text="${t.host}:${t.port}" aria-label="Copy address" data-tip="Copy address">${icon("copy")}</button></div></div>
            <button class="btn sm" data-act="useAddress" data-text="${t.host}:${t.port}" ${s.publicAddress === `${t.host}:${t.port}` ? "disabled" : ""}>Show on Overview</button></div>`
          : html`<div class="setting"><div><b>${s.name}</b><small>${st.running ? (st.pending ? "Waiting for playit to hand out an address..." : `No tunnel for port ${s.port} yet.`) : "Start the agent to create a tunnel."}</small></div>
            <button class="btn sm go" data-act="tunnel" ${st.running && !busy ? "" : "disabled"}>${icon("plus")}Create tunnel</button></div>`) : ""}
        ${others.length ? html`<p class="muted" style="margin-top:8px">Other tunnels on this account: ${others.map((x) => `${x.name || x.host}:${x.port}`).join(", ")}</p>` : ""}
        <div class="row" style="margin-top:10px"><button class="btn sm" data-act="refresh" ${st.running ? "" : "disabled"}>${icon("redo")}Refresh</button><button class="btn sm danger" data-act="unlink">Unlink account</button></div>`;
    }
    render(box, html`<div class="row" style="margin-bottom:12px"><span class="muted grow">Free, and works behind any router. A third party carries your traffic, so it adds a little delay.</span>${st.installed ? html`<span class="muted">${st.version}</span>` : ""}${toggle()}</div>
      ${main}
      ${st.error ? html`<p class="finding bad" role="alert"><span class="lvl">${icon("alert")}Problem</span><span class="selectable">${st.error}</span></p>` : ""}
      ${st.log.length ? html`<details class="guide"><summary>Agent log</summary><pre class="mono selectable" style="white-space:pre-wrap;margin:8px 0 0">${st.log.join("\n")}</pre></details>` : ""}
      <details class="guide"><summary>Prefer to set it up yourself?</summary><ol>
        <li>Create a free account at <a class="link" data-url="https://playit.gg">playit.gg</a> and install the playit program from its download page.</li>
        <li>In the playit dashboard add a tunnel of type <b>Minecraft Java</b> and point it at <code>127.0.0.1</code>, port <code>${s ? s.port : 25565}</code>.</li>
        <li>Friends join with the address playit shows. The server has to be running.</li>
      </ol></details>`);
  }

  function playitSimple(box, s, t) {
    const done = [st.installed, st.linked, !!t];
    const now = done.findIndex((d) => !d);
    const claiming = !st.linked && st.claimUrl;
    const waiting = !t && (busy || st.pending > 0);
    render(box, html`<div class="row"><span class="muted grow">Free, and works behind any router. Three short steps.</span>${toggle()}</div>
      <ol class="ps-list">
        ${stepRow("a", "Download the playit agent", st.installed ? `Installed (${st.version}).` : "Adit downloads the official agent and checks it against the checksum GitHub publishes.",
          st.installing ? html`<span role="status" class="muted">${st.installing}...</span>` : st.installed ? "" : html`<button class="btn sm go" data-act="install">${icon("download")}Download</button>`, done[0], now === 0)}
        ${stepRow("b", "Link your playit account", st.linked ? "Linked." : "Approve Adit in your browser with a free playit account. Adit never sees your password.",
          st.linked ? "" : claiming ? html`<button class="btn sm" data-act="cancelClaim">Cancel</button>` : html`<button class="btn sm go" data-act="claim" ${st.installed ? "" : "disabled"}>${icon("globe")}Link account</button>`, done[1], now === 1,
          claiming ? html`<div class="copy" style="padding:8px 0 0"><code class="selectable">${st.claimUrl}</code><button class="btn icon" data-act="copy" data-text="${st.claimUrl}" aria-label="Copy link" data-tip="Copy link">${icon("copy")}</button><button class="btn sm go" data-act="openClaim" data-url="${st.claimUrl}">${icon("external")}Open</button></div><small role="status">${CLAIM[st.claimState] || ""}</small>` : (st.claimState === "rejected" || st.claimState === "expired") ? html`<small role="status">${CLAIM[st.claimState]}</small>` : "")}
        ${stepRow("c", s ? `Create a tunnel for ${s.name}` : "Create a tunnel", t ? "Players can join at the address below." : waiting ? "Waiting for playit to hand out an address. This can take a minute." : "Starts the agent if needed, then asks playit for an address.",
          t ? html`<button class="btn sm" data-act="useAddress" data-text="${t.host}:${t.port}" ${s.publicAddress === `${t.host}:${t.port}` ? "disabled" : ""}>Show on Overview</button>` : waiting ? html`<i class="spinner" role="status" aria-label="Waiting"></i>` : html`<button class="btn sm go" data-act="tunnel" ${st.linked ? "" : "disabled"}>${icon("plus")}Create</button>`, done[2], now === 2,
          t ? html`<div class="copy" style="padding:8px 0 0"><code class="selectable">${t.host}:${t.port}</code><button class="btn icon" data-act="copy" data-text="${t.host}:${t.port}" aria-label="Copy address" data-tip="Copy address">${icon("copy")}</button></div>` : "")}
      </ol>
      ${st.error ? html`<p class="finding bad" role="alert"><span class="lvl">${icon("alert")}Problem</span><span class="selectable">${st.error}</span></p>` : ""}`);
  }

  async function loadPlayit() {
    try {
      st = await invoke("playit_status");
    } catch (e) {
      st = null;
      toast(String(e), true);
    }
    if (!alive) return;
    playit();
    stale();
    suggest();
    if (mode === "wizard" && step === 1 && way === "playit") q(".wz-nav .go")?.toggleAttribute("disabled", !tunnel());
  }

  /* ---------- cloudflare ---------- */

  function cloudflare() {
    const box = q(".nw-cloudflare");
    if (box) render(box, html`
    <p class="muted">A Cloudflare Tunnel (<code>cloudflared</code>) leaves nothing open on your router and hides your home address. The catch is that every player has to install and run <code>cloudflared</code> on their own PC to reach it, because a normal Minecraft client cannot connect to the tunnel's address alone. That is not worth it for most servers, so use port forwarding or playit.gg unless you have a small group who are happy to do it.</p>
    <p style="margin-top:8px"><b>Setup, for you and each player:</b></p><ol class="guide" style="margin-top:4px;padding-left:20px">
      <li>Add your domain to <a class="link" data-url="https://dash.cloudflare.com">Cloudflare</a> and install <a class="link" data-url="https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/">cloudflared</a> on this PC.</li>
      <li>In Zero Trust, create a tunnel and add a public hostname such as <code>mc.example.com</code> with the service <code>tcp://localhost:25565</code> (use your server's port).</li>
      <li>Each player runs <code>cloudflared access tcp --hostname mc.example.com --url localhost:25565</code>, then joins <code>localhost:25565</code> in Minecraft.</li>
    </ol>
    <p class="muted" style="margin-top:8px">If you want a plain address everyone can use without extra software, use port forwarding or playit.gg and give it your own domain below. Cloudflare is a good place to host that domain's DNS.</p>`);
  }

  /* ---------- custom domain ---------- */

  function domain() {
    const s = current();
    const box = q(".nw-domain");
    if (!s || !box) return;
    const p = s.public;
    render(box, html`
      <p class="muted">Players can type a name you own, like <code>mc.example.com</code>, with no port. It works through an <b>SRV record</b> at your DNS provider that points to your tunnel's address. Tunnel addresses can change, and when playit's does, Adit tells you to update the record.</p>
      <div class="form" style="margin-top:12px">
        <label class="field wide"><span>Domain players will type</span><input class="input" name="domain" value="${p.domain}" placeholder="mc.example.com" spellcheck="false" autocomplete="off"></label>
        <label class="field"><span>Points to (host)</span><input class="input" name="host" value="${p.targetHost}" placeholder="your-playit-host.playit.gg" spellcheck="false" autocomplete="off"></label>
        <label class="field"><span>Port</span><input class="input" name="port" type="number" min="1" max="65535" value="${p.targetPort || ""}" placeholder="12345"></label>
      </div>
      <p class="muted nw-suggest" style="margin-top:8px"></p>
      <div class="nw-record"></div>
      <div class="row" style="margin-top:12px"><button class="btn go" data-act="saveDomain">${icon("save")}Save</button>
        <button class="btn" data-act="checkRecord">${icon("pulse")}Check the record</button>
        ${p.stale ? html`<button class="btn" data-act="updated">I updated the record</button>` : ""}</div>
      <ul class="findings nw-dns" aria-live="polite"></ul>`);
    record();
    suggest();
  }

  const fields = () => ({ domain: q('[name="domain"]')?.value.trim().toLowerCase() || "", host: q('[name="host"]')?.value.trim().toLowerCase() || "", port: +(q('[name="port"]')?.value || 0) });

  function record() {
    const box = q(".nw-record");
    if (!box) return;
    const { domain: d, host, port } = fields();
    if (!d || !d.includes(".")) return render(box, html``);
    render(box, html`<table class="tbl srv" style="margin-top:12px"><tbody>
      ${copyRow("Type", "SRV")}
      ${copyRow("Name", zoneName(d), `or ${`_minecraft._tcp.${d}`} in full`)}
      ${copyRow("Priority", "0")}
      ${copyRow("Weight", "5")}
      ${copyRow("Port", port ? String(port) : "(the tunnel's port)")}
      ${copyRow("Target", host || "(the tunnel's host)")}
    </tbody></table>
    <p class="muted" style="margin-top:6px">Leave TTL on automatic. If your domain ends in something like <code>.co.uk</code>, the name your DNS panel wants has one more label removed. Do not put the target behind Cloudflare's orange cloud proxy.</p>`);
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
    return attempt(() => invoke("update_server", { id: chosen, patch: { public: { domain: f.domain, targetHost: target.host, targetPort: target.port, stale: false } } }), "Saved");
  }

  /* ---------- events ---------- */

  page.addEventListener("input", (e) => {
    if (e.target.closest(".nw-domain")) { record(); suggest(); }
  });
  // switches are checkboxes, so they are handled on change
  page.addEventListener("change", async (e) => {
    const t = e.target.closest("input[data-act]");
    if (!t) return;
    if (t.dataset.act === "upnp") {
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
    copy: (t) => copy(t.dataset.text),
    check: () => check(false),
    checkNet: async () => {
      const s = current();
      const host = s.publicAddress || "your public address";
      if (await confirm("Test from the internet", `A public service (api.mcsrvstat.us) will try to connect to ${host}:${s.port}. That sends it the address and port. The server has to be running.`, "Test")) check(true);
    },
    install: () => playitCall("playit_install"),
    claim: async () => {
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
      busy = true;
      playit();
      await attempt(async () => {
        if (!st?.running) {
          await invoke("playit_start", { id: chosen });
          // the agent needs a moment to register before playit will take a tunnel for it
          await new Promise((done) => setTimeout(done, 3000));
        }
        await invoke("playit_tunnel", { id: chosen });
      });
      busy = false;
      loadPlayit();
    },
    unlink: async () => {
      if (!(await confirm("Unlink playit", "The agent stops and Adit forgets its key. Your tunnels stay on your playit account, and you can link it again later.", "Unlink", true))) return;
      playitCall("playit_unlink", "Account unlinked");
    },
    useAddress: async (t) => {
      await attempt(() => invoke("update_server", { id: chosen, patch: { publicAddress: t.dataset.text } }), "Shown on the Overview");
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
    updated: async () => {
      const t = tunnel();
      if (t) { q('[name="host"]').value = t.host; q('[name="port"]').value = t.port; }
      if (await saveDomain()) { stale(); domain(); }
    },
    checkRecord: async () => {
      const f = fields();
      if (!f.domain || !f.host || !f.port) return toast("Fill in the domain, host and port first", true);
      if (!(await confirm("Check the record", `A public DNS service (Cloudflare, 1.1.1.1) will be asked for the SRV record of ${f.domain}. That sends it the domain name.`, "Check"))) return;
      const list = q(".nw-dns");
      render(list, html`<li class="muted">Looking up the record...</li>`);
      try {
        const r = await invoke("srv_check", { domain: f.domain, host: f.host, port: f.port });
        render(list, html`<li class="finding ${r.matches ? "ok" : "warn"}"><span class="lvl">${icon(r.matches ? "check" : "alert")}${r.matches ? "OK" : "Check"}</span><span>${r.matches ? "The record leads to this address." : r.records.length ? "A record exists but it does not lead to this address yet." : "No SRV record was found yet. New records can take a few minutes to appear."}</span></li>
          ${r.records.map((x) => html`<li class="finding info"><span class="lvl">${icon("pulse")}Found</span><span class="selectable">${r.name}: ${x.priority} ${x.weight} ${x.port} ${x.target}</span></li>`)}`);
        if (r.matches && current()?.public.stale) { await saveDomain(); stale(); domain(); }
      } catch (e) {
        render(list, html`<li class="finding bad"><span class="lvl">${icon("alert")}Problem</span><span>${String(e)}</span></li>`);
      }
    },
    way: (t) => { way = t.dataset.way; step = way === "lan" ? 3 : 1; view(); },
    back: () => { step = way === "lan" && step === 3 ? 0 : step - 1; view(); },
    next: () => { if (step === 3) return switchTo("config"); step += 1; view(); },
    settings: (t) => {
      switchTo("config");
      if (t.dataset.to === "domain") q(".nw-domain")?.scrollIntoView({ block: "center" });
    },
    guide: () => { step = 0; way = ""; switchTo("wizard"); },
    notSure: async () => {
      const list = q(".nw-find");
      render(list, html`<li class="muted">Checking...</li>`);
      await check(false);
    },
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
          ${choice("forward", "I can forward a port on my router", "Free, fast and nothing extra to run. The easiest way if you can sign in to your router.", "Easiest")}
          ${choice("playit", "I cannot, or would rather not, touch my router", "Use playit.gg, a free tunnel. Adit sets it up for you. Works on carrier-grade NAT, shared and rented networks.", "Recommended if you cannot forward")}
          ${choice("lan", "Only people on my home network", "Nothing to set up. Friends on the same Wi-Fi or wired network join with this PC's address.")}
        </div>
        <div class="row" style="margin-top:12px"><button class="btn" data-act="notSure">${icon("pulse")}Not sure? Check my connection</button></div>
        <ul class="findings nw-find" aria-live="polite"></ul>
        <p class="muted" style="margin-top:8px">If the check says your internet provider shares one address between customers (carrier-grade NAT), port forwarding cannot work and playit.gg is the way to go.</p>
      </div></section>`;
    }
    if (step === 1 && way === "forward") return html`${steps}<section class="card"><h2>Port forwarding</h2><div class="body nw-forward"></div></section>${nav(true)}`;
    if (step === 1) return html`${steps}<section class="card"><h2>playit.gg</h2><div class="body nw-playit"></div></section>${nav(true, "Next", !tunnel())}`;
    if (step === 2) return html`${steps}<section class="card"><h2>Your own domain <span class="chip">Optional</span></h2><div class="body nw-domain"></div></section>${nav(true, current()?.public.domain ? "Next" : "Skip for now")}`;
    // the last step says what to share
    const t = tunnel();
    const lines = [];
    if (way === "lan") lines.push(["On your home network", `${state.system.lanIp || "this PC's address"}:${s.port}`]);
    if (way === "forward") lines.push(["From the internet", `${s.publicAddress || "your public IP address"}${s.publicAddress?.includes(":") ? "" : `:${s.port}`}`]);
    if (way === "playit") lines.push(["From the internet", t ? `${t.host}:${t.port}` : "create the tunnel in the previous step"]);
    if (s.public.domain) lines.push(["Your domain", s.public.domain]);
    return html`${steps}<section class="card"><h2>You are set</h2><div class="body">
      <p class="muted">Friends can join ${s.name} at the address below once the server is running.</p>
      <table class="tbl srv" style="margin-top:10px"><tbody>${lines.map(([label, value]) => copyRow(label, value))}</tbody></table>
      ${way === "forward" ? html`<p class="muted" style="margin-top:8px">Not sure the port is open? Use <b>Test from the internet</b> in the settings.</p>` : ""}
    </div></section>${nav(true, "Finish")}`;
  }

  function configMarkup() {
    return html`
    <section class="card"><h2>Which way should I use?</h2><div class="body nw-choose">
      <div class="setting"><div><b>Port forwarding <span class="chip">${icon("check")}Easiest</span></b><small>Free, fast and nothing extra to run. You tell your router to pass the game port to this PC. Start here if you can sign in to your router.</small></div></div>
      <div class="setting"><div><b>playit.gg <span class="chip">${icon("check")}No router needed</span></b><small>Free tunnel run by a third party. Use it when you cannot port forward, for example on carrier-grade NAT, shared or rented networks, or a router you cannot open. Adit can set it up for you below.</small></div></div>
    </div></section>
    <section class="card"><h2>Port forwarding</h2><div class="body nw-forward"></div></section>
    <section class="card"><h2>playit.gg</h2><div class="body nw-playit"></div></section>
    <section class="card"><h2>Your own domain</h2><div class="body nw-domain"></div></section>
    <section class="card"><div class="body"><details class="guide" style="margin:0"><summary>Advanced: Cloudflare Tunnel</summary><div class="nw-cloudflare" style="margin-top:10px"></div></details></div></section>`;
  }

  function view() {
    const wizard = mode === "wizard";
    render(q(".nw-mode"), wizard ? html`<button class="btn" data-act="settings">Skip to settings</button>` : html`<button class="btn" data-act="guide">${icon("redo")}Setup guide</button>`);
    render(q(".nw-body"), wizard ? wizardMarkup() : configMarkup());
    forward();
    playit();
    domain();
    cloudflare();
    stale();
    // a playit step cannot move on until it has a tunnel
    if (wizard && step === 1 && way === "playit") q(".wz-nav .go")?.toggleAttribute("disabled", !tunnel());
    note();
  }

  function note() {
    const s = current();
    q(".nw-sub").textContent = s ? `Let friends outside your home network join ${s.name} (port ${s.port}).${s.status === "stopped" ? " It is stopped, so some checks need it running." : ""}` : "";
  }

  view();
  loadPlayit();
  let lastPublic = JSON.stringify(current()?.public);
  return {
    state() {
      note();
      stale();
      // forms keep what is being typed, only the parts that mirror saved state are redrawn
      if (!q(".nw-domain input:focus")) {
        const s = current();
        if (s && JSON.stringify(s.public) !== lastPublic) { lastPublic = JSON.stringify(s.public); domain(); }
      }
    },
    playit: loadPlayit,
    destroy() { alive = false; },
  };
}
