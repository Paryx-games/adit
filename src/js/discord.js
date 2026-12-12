// Discord notifications in Settings: the webhooks, and which events go to which of them.

import { html, icon } from "./core.js";
import { settingRow, switchRow } from "./settings-ui.js";

/** Each event: its key, a picture, what it is called and when it is sent. */
export const DISCORD_EVENTS = [
  ["online", "play", "Server online", "When a server has started and players can join."],
  ["stopped", "stop", "Server stopped", "When a server stops normally."],
  ["crashed", "alert", "Crashed or did not start", "With what Adit recognised, and whether it is restarting the server."],
  ["joined", "log-in", "Player joined", "Each time someone joins, with how many are online."],
  ["left", "log-out", "Player left", "Each time someone leaves."],
  ["backupFailed", "archive", "Backup failed", "When an automatic backup could not be made."],
];

/** Who an event goes to, in words. */
export function routeLabel(view, key) {
  if (!view.webhooks.some((w) => w.enabled)) return "No webhooks";
  const on = view.webhooks.filter((w) => w.enabled && w.events.includes(key)).length;
  if (!view.events[key] || !on) return "Not sent";
  return on === view.webhooks.filter((w) => w.enabled).length ? "All webhooks" : `${on} webhook${on === 1 ? "" : "s"}`;
}

/** The Discord card. `busy` holds the ids of webhooks being tested. */
export function discordCard(view, busy = new Set()) {
  const hooks = view.webhooks;
  return html`
    ${switchRow("bell", "Discord notifications", "Post what happens to your servers in a Discord channel, through a webhook. Messages are sent while the Adit service is running.", html`data-dc="enabled"`, view.enabled)}
    <div class="dc-body" ${view.enabled ? "" : "hidden"}>
      <h3 class="dc-h">Webhooks</h3>
      <ul class="rows dc-hooks">${hooks.length
        ? hooks.map((w) => {
          const n = w.events.length;
          return html`<li data-mk="dc:${w.id}">
            <label class="switch"><input type="checkbox" data-dc-hook="${w.id}" aria-label="Send to ${w.name}" ${w.enabled ? "checked" : ""}><i></i></label>
            <div class="grow"><b>${w.name}</b>${w.problem
              ? html`<small class="dc-problem">${icon("alert")}${w.problem}</small>`
              : html`<small>${n === DISCORD_EVENTS.length ? "All events" : `${n} event${n === 1 ? "" : "s"}`}</small>`}</div>
            <button class="btn sm" data-act="dcTest" data-id="${w.id}" ${busy.has(w.id) ? "disabled" : ""}>${icon("upload")}${busy.has(w.id) ? "Sending..." : "Send test"}</button>
            <button class="btn sm icon" data-act="dcMore" data-id="${w.id}" aria-label="More for ${w.name}">${icon("more")}</button>
          </li>`;
        })
        : html`<li class="muted">No webhooks yet. In Discord, open a channel's settings, then Integrations, Webhooks, New Webhook, and copy its link.</li>`}</ul>
      <div class="row"><button class="btn sm" data-act="dcAdd" ${hooks.length >= 16 ? "disabled" : ""}>${icon("plus")}Add webhook</button></div>
      <h3 class="dc-h">What to send</h3>
      ${DISCORD_EVENTS.map(([key, glyph, label, help]) => settingRow(glyph, label, help, html`<div class="row dc-ev">
        <button class="btn sm" data-act="dcRoute" data-k="${key}" ${hooks.length ? "" : "disabled"} aria-haspopup="menu">${routeLabel(view, key)}${icon("chev-d")}</button>
        <label class="switch"><input type="checkbox" data-dc-ev="${key}" aria-label="${label}" ${view.events[key] ? "checked" : ""}><i></i></label></div>`, `dc-ev:${key}`))}
    </div>`;
}

/** The body of the Add or Change webhook dialog. */
export function webhookForm(w) {
  return html`<div class="form dc-form">
    <label class="field wide"><span>Name</span><input class="input" name="dcName" maxlength="40" value="${w?.name || ""}" placeholder="Friends server" autocomplete="off"></label>
    <label class="field wide"><span>Webhook link</span><input class="input mono" type="password" name="dcUrl" autocomplete="off" spellcheck="false" placeholder="${w ? "Leave empty to keep the current link" : "https://discord.com/api/webhooks/..."}">
      <small>Kept on this computer and sent only to Discord. Anyone with the link can post in that channel.</small></label>
    <div class="wide row"><button type="button" class="btn sm" data-dc-try>${icon("upload")}Send test</button><span class="muted dc-said" aria-live="polite"></span></div>
  </div>`;
}

/** Made-up settings for the developer page. */
export const SAMPLE_DISCORD = {
  enabled: true,
  events: { online: true, stopped: false, crashed: true, joined: true, left: false, backupFailed: true },
  webhooks: [
    { id: "a", name: "Friends server", enabled: true, events: ["online", "stopped", "crashed", "joined", "left", "backupFailed"] },
    { id: "b", name: "Admins", enabled: true, events: ["crashed", "backupFailed"], problem: "Discord no longer accepts this webhook. It may have been deleted, so replace it" },
  ],
};
