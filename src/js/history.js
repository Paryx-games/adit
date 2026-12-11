// Who played when: the busiest hours of the week and each player's record.

import { html, when } from "./core.js";
import { cardHead } from "./settings-ui.js";

const DAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const pad = (h) => `${String(h).padStart(2, "0")}:00`;

/** Time played, in words. */
export function played(ms) {
  const m = Math.floor(ms / 60000);
  if (m < 1) return "under a minute";
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  return h < 48 ? `${h}h ${m % 60}m` : `${Math.floor(h / 24)}d ${h % 24}h`;
}

/** The busiest hour, said plainly, or null when nothing has been played. */
export function busiest(minutes) {
  const top = minutes.reduce((best, v, i) => (v > minutes[best] ? i : best), 0);
  if (!minutes[top]) return null;
  const byHour = Array.from({ length: 24 }, (_, h) => DAYS.reduce((n, _d, d) => n + (minutes[d * 24 + h] || 0), 0));
  const hour = byHour.indexOf(Math.max(...byHour));
  return `Busiest on ${DAYS[Math.floor(top / 24)]}s from ${pad(top % 24)}. Across the week, ${pad(hour)} to ${pad((hour + 1) % 24)} is the busiest hour.`;
}

/** Seven rows of 24 hours, darker where more was played. */
export function activityChart(minutes) {
  const most = Math.max(1, ...minutes);
  return html`<div class="hv-chart" role="img" aria-label="${busiest(minutes) || "No play time recorded yet"}">
    <span></span>${Array.from({ length: 24 }, (_, h) => html`<span class="hv-h">${h % 3 ? "" : pad(h).slice(0, 2)}</span>`)}
    ${DAYS.map((d, i) => html`<span class="hv-d">${d.slice(0, 3)}</span>${Array.from({ length: 24 }, (_, h) => {
      const v = minutes[i * 24 + h] || 0;
      return html`<i style="--a:${v ? (0.18 + 0.82 * v / most).toFixed(2) : 0}" data-tip="${d} ${pad(h)} to ${pad((h + 1) % 24)}: ${v ? played(v * 60000) : "nobody"}"></i>`;
    })}`)}
  </div>`;
}

/** The record of one player, for the History list. */
export function historyRow(p, link) {
  const name = link ? html`<a class="plink" href="${link}" aria-label="Open ${p.name}">${p.name}</a>` : html`<b>${p.name}</b>`;
  return html`<li data-mk="hist:${p.name}"><canvas data-head="${p.name}"></canvas>
    <div class="who grow"><div class="n">${name}${p.online ? html`<span class="tag">Online</span>` : ""}</div>
      <div class="d">${p.online ? "Playing now" : `Last seen ${when(p.lastSeen)}`} · first seen ${when(p.firstSeen)}</div></div>
    <div class="hv-stat"><b>${played(p.playedMs)}</b><small>${p.sessions} session${p.sessions === 1 ? "" : "s"}</small></div></li>`;
}

/** The whole History view: the chart, then everyone who has played. */
export function historyView(h, linkFor = () => "") {
  const says = busiest(h.minutes);
  return html`<section class="card">${cardHead("clock", "Busiest hours")}<div class="body">
      ${activityChart(h.minutes)}
      <p class="muted hv-says">${says || "Nothing recorded yet. Adit fills this in as people play."}${h.since ? ` Recorded since ${when(h.since)}.` : ""}</p>
    </div></section>
    <section class="card"><ul class="pl hv-list">${h.players.length
      ? h.players.map((p) => historyRow(p, linkFor(p.name)))
      : html`<li class="empty">Players appear here once they have joined while Adit was running the server.</li>`}</ul></section>`;
}

/** Made-up history for the developer page. */
export function sampleHistory() {
  const minutes = Array.from({ length: 168 }, (_, i) => {
    const h = i % 24, weekend = i >= 120;
    return h >= 17 && h <= 22 ? Math.round((weekend ? 50 : 25) * Math.sin(((h - 16) / 7) * Math.PI)) : weekend && h >= 11 && h < 17 ? 12 : 0;
  });
  const now = Date.now();
  return {
    since: now - 40 * 864e5, minutes,
    players: [
      { name: "Steve", uuid: "", online: true, firstSeen: now - 39 * 864e5, lastSeen: now - 3_600_000, playedMs: 61 * 3_600_000, sessions: 48 },
      { name: "Alex", uuid: "", online: false, firstSeen: now - 12 * 864e5, lastSeen: now - 864e5, playedMs: 9 * 3_600_000 + 1_200_000, sessions: 11 },
      { name: "Notch", uuid: "", online: false, firstSeen: now - 2 * 864e5, lastSeen: now - 2 * 864e5, playedMs: 40_000, sessions: 1 },
    ],
  };
}
