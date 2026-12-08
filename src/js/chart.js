// Performance chart: every series is plotted as a percent of its own maximum so lines compare.

import { html, icon, el, feed, peek, store, server, state } from "./core.js";
import { unavailable } from "./na.js";

const WINDOW = 60000;
const RATES = [[500, "0.5 seconds", "120 points"], [1000, "1 second", "60 points"], [2000, "2 seconds", "30 points"], [5000, "5 seconds", "12 points"]];

export function chartView(id) {
  // a command server has no memory limit of its own, and its ticks cannot be read
  const external = !!server(id)?.command;
  const memMax = () => server(id)?.memoryMb || (external && state.system.memoryMb) || 4096;
  const ALL = [
    { k: "mem", name: "Memory", c: "#4f9cff", max: memMax, fmt: (v) => `${(v / 1024).toFixed(2)}${external ? "" : ` / ${(memMax() / 1024).toFixed(1)}`} GB`, desc: "Memory used by the server process" },
    { k: "cpu", name: "CPU", c: "#a97bff", max: () => 100, fmt: (v) => `${Math.round(v)}%`, desc: "Server CPU load across all cores" },
    { k: "tps", name: "TPS", c: "#1bd96a", max: () => 20, fmt: (v) => `${v.toFixed(1)} ticks/s`, desc: "Ticks per second, 20 is perfect" },
    { k: "mspt", name: "Tick time", c: "#ff6fae", max: () => 50, fmt: (v) => `${v.toFixed(1)} ms`, desc: "Average time per tick, 50 ms is the limit" },
  ];
  const SERIES = server(id)?.unmanaged ? ALL.slice(0, 2) : ALL;
  let enabled;
  try { enabled = JSON.parse(store.get("q-series3")); } catch {}
  enabled ||= { mem: true, cpu: true, tps: true, mspt: false };
  let rate = +store.get("q-rate");
  if (!RATES.some((r) => r[0] === rate)) rate = 1000;

  const root = el(html`<section class="card">
    <h2 class="fw"><span>Performance <small>last 60 seconds, click a metric to toggle it</small></span>
      <div class="dd"><button class="ddbtn" aria-haspopup="menu" aria-expanded="false" aria-label="Graph update rate" data-tip="Graph update rate">${icon("clock")}<span class="rl"></span>${icon("chev-d", "chev")}</button>
      <div class="menu sm" role="menu"><div class="hd">Update rate</div>${RATES.map(([ms, l, sub]) => html`<button role="menuitemradio" data-ms="${ms}"><div>${l}<small style="display:block;font-weight:500;font-size:11px;color:var(--muted)">${sub}</small></div>${icon("check", "ck")}</button>`)}</div></div>
    </h2>
    <div class="chart">
      <div class="legend">${SERIES.map((s) => html`<button style="--c:${s.c}" data-k="${s.k}" data-tip="${s.name}" data-sub="${s.desc}" aria-pressed="${!!enabled[s.k]}"><i></i><span>${s.name}</span><span class="v"></span></button>`)}</div>
      <div class="plot"><span class="yl" style="top:5%">100%</span><span class="yl" style="top:52%">50%</span><span class="yl" style="top:98.7%">0%</span>
        <svg viewBox="0 0 600 160" preserveAspectRatio="none" role="img" aria-label="Server performance over the last minute"></svg>
        <div class="none"></div><div class="xh"></div><div class="dotm"></div><div class="tip"></div>
      </div>
      <div class="xl"><span>60s ago</span><span>30s</span><span>now</span></div>
    </div>
  </section>`);
  const q = (s) => root.querySelector(s);
  const svg = q(".plot svg"), menu = q(".menu"), btn = q(".ddbtn");

  const pct = (s, v) => Math.min(100, Math.max(0, (v / s.max()) * 100));
  const yOf = (p) => 158 - p * 1.5;

  /** One value per time slot, null where nothing was measured. */
  function points() {
    const history = peek(id)?.history || [];
    const n = Math.round(WINDOW / rate) + 1;
    const end = history.at(-1)?.t ?? Date.now();
    const out = [];
    let i = 0;
    for (let j = 0; j < n; j++) {
      const t = end - (n - 1 - j) * rate;
      while (i + 1 < history.length && history[i + 1].t <= t + 100) i++;
      const s = history[i];
      out.push(s && s.t <= t + 100 && t - s.t < 1500 ? s : null);
    }
    return out;
  }

  // monotone cubic through the points, curved but never overshoots the data
  function smooth(p) {
    const n = p.length;
    if (n === 1) return `M${p[0][0]},${p[0][1]}h0.1`;
    const d = [], m = [];
    for (let i = 0; i < n - 1; i++) d[i] = (p[i + 1][1] - p[i][1]) / (p[i + 1][0] - p[i][0]);
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for (let i = 1; i < n - 1; i++) m[i] = d[i - 1] * d[i] <= 0 ? 0 : (2 * d[i - 1] * d[i]) / (d[i - 1] + d[i]);
    let s = `M${p[0][0].toFixed(1)},${p[0][1].toFixed(1)}`;
    for (let i = 0; i < n - 1; i++) {
      const [x0, y0] = p[i], [x1, y1] = p[i + 1], h = (x1 - x0) / 3;
      s += `C${(x0 + h).toFixed(1)},${(y0 + m[i] * h).toFixed(1)} ${(x1 - h).toFixed(1)},${(y1 - m[i + 1] * h).toFixed(1)} ${x1.toFixed(1)},${y1.toFixed(1)}`;
    }
    return s;
  }
  function segments(data, s) {
    const out = [];
    let cur = [];
    data.forEach((v, j) => {
      if (v && v[s.k] != null) cur.push([(j / (data.length - 1)) * 600, yOf(pct(s, v[s.k]))]);
      else if (cur.length) { out.push(cur); cur = []; }
    });
    if (cur.length) out.push(cur);
    return out;
  }

  let hoverPos = null;
  function draw() {
    const data = points();
    const notes = { tps: server(id)?.tpsNote, mspt: server(id)?.msptNote };
    const active = SERIES.filter((s) => enabled[s.k] && !notes[s.k]);
    const xh = q(".xh"), dot = q(".dotm"), tip = q(".tip");
    let hover = null;
    if (hoverPos) {
      const r = svg.getBoundingClientRect();
      const fx = Math.min(1, Math.max(0, (hoverPos.x - r.left) / r.width));
      const i = Math.round(fx * (data.length - 1));
      const my = ((hoverPos.y - r.top) / r.height) * 160;
      let bd = Infinity;
      for (const s of active) {
        const v = data[i]?.[s.k];
        if (v == null) continue;
        const d = Math.abs(yOf(pct(s, v)) - my);
        if (d < bd) { bd = d; hover = { s, i, v, r }; }
      }
    }
    let areas = "", lines = "", defs = "";
    for (const s of active) {
      const on = hover?.s === s;
      defs += `<linearGradient id="gr-${s.k}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${s.c}" stop-opacity=".4"/><stop offset="1" stop-color="${s.c}" stop-opacity="0"/></linearGradient>`;
      for (const seg of segments(data, s)) {
        const d = smooth(seg);
        areas += `<path d="${d}L${seg.at(-1)[0]},160L${seg[0][0]},160Z" fill="url(#gr-${s.k})" opacity="${hover ? (on ? 1 : 0.2) : 0.75}"/>`;
        lines += `<path d="${d}" fill="none" style="stroke:${s.c};opacity:${hover && !on ? 0.22 : 1}" stroke-width="${on ? 4 : 2.5}" stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke"/>`;
      }
    }
    const grid = [25, 50, 75].map((y) => `<line class="g" x1="0" x2="600" y1="${yOf(y)}" y2="${yOf(y)}" vector-effect="non-scaling-stroke"/>`).join("");
    svg.innerHTML = `${grid}<defs>${defs}</defs>${areas}${lines}`;

    const last = peek(id)?.history.at(-1);
    for (const s of SERIES) {
      const v = last?.[s.k], b = q(`.legend [data-k="${s.k}"]`), note = notes[s.k];
      b.querySelector(".v").textContent = note ? "N/A" : v == null ? "–" : s.fmt(v);
      if (!unavailable(b, `${s.name} not available`, note)) { b.dataset.tip = s.name; b.dataset.sub = s.desc; }
    }
    const st = server(id)?.status;
    q(".none").textContent = data.some(Boolean) ? "" : st === "stopped" ? "Start the server to see live metrics" : "Waiting for data";

    if (!hover) {
      xh.style.display = dot.style.display = tip.style.display = "none";
      return;
    }
    const { s, i, v, r } = hover;
    const px = (i / (data.length - 1)) * r.width, py = (yOf(pct(s, v)) / 160) * r.height;
    xh.style.cssText = `display:block;left:${px}px`;
    dot.style.cssText = `display:block;left:${px}px;top:${py}px;background:${s.c}`;
    const ago = Math.round((data.length - 1 - i) * rate) / 1000;
    const whenText = ago === 0 ? "now" : `${ago}s ago`;
    const big = s.k === "mem" || s.k === "cpu" ? `${Math.round(pct(s, v))}%` : v.toFixed(1);
    tip.innerHTML = String(html`<b><i style="background:${s.c}"></i>${s.name}</b><div class="big">${big}</div><small>${s.fmt(v)} - ${whenText}</small>`);
    tip.style.display = "block";
    tip.style.left = (px > r.width * 0.6 ? px - tip.offsetWidth - 14 : px + 14) + "px";
    tip.style.top = Math.min(r.height - tip.offsetHeight, Math.max(0, py - tip.offsetHeight / 2)) + "px";
  }

  q(".legend").onclick = (e) => {
    const b = e.target.closest("button");
    if (!b || b.classList.contains("na")) return;
    enabled[b.dataset.k] = !enabled[b.dataset.k];
    b.setAttribute("aria-pressed", enabled[b.dataset.k]);
    store.set("q-series3", JSON.stringify(enabled));
    draw();
  };
  q(".plot").addEventListener("pointermove", (e) => { hoverPos = { x: e.clientX, y: e.clientY }; draw(); });
  q(".plot").addEventListener("pointerleave", () => { hoverPos = null; draw(); });

  let timer;
  function setRate(ms) {
    rate = ms;
    store.set("q-rate", ms);
    q(".rl").textContent = `${ms / 1000}s`;
    menu.querySelectorAll("button").forEach((b) => b.setAttribute("aria-checked", +b.dataset.ms === ms));
    clearInterval(timer);
    timer = setInterval(draw, ms);
    draw();
  }
  const close = (e) => {
    if (e && btn.contains(e.target)) return;
    menu.classList.remove("open");
    btn.setAttribute("aria-expanded", false);
  };
  btn.onclick = () => btn.setAttribute("aria-expanded", menu.classList.toggle("open"));
  document.addEventListener("click", close);
  menu.onclick = (e) => {
    const b = e.target.closest("button");
    if (b) setRate(+b.dataset.ms);
  };

  let alive = true;
  setRate(rate);
  feed(id).then(() => alive && draw()).catch(() => {});

  return {
    node: root,
    refresh: draw,
    destroy() { alive = false; clearInterval(timer); document.removeEventListener("click", close); },
  };
}
