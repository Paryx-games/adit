// The Sleep when empty card in Options, shared with the developer page.

import { html } from "./core.js";
import { cardHead, settingRow, switchRow } from "./settings-ui.js";

const after = (secs) => (secs % 60 ? `${secs} seconds` : secs === 60 ? "a minute" : `${secs / 60} minutes`);

/** `plan` is the server's sleep plan, `pauseAfter` the seconds before Minecraft pauses it on its own, if it does. */
export function sleepCard(plan, pauseAfter) {
  return html`<section class="card">${cardHead("moon", "Sleep when empty")}<div class="body">
    ${switchRow("power", "Sleep when nobody is online", "Stops the server to free its memory and CPU, and starts it again when someone tries to join. They wait about a minute and join again.", html`data-sleep="enabled"`, plan.enabled)}
    ${settingRow("hourglass", "Sleep after", "Minutes with nobody online.", html`<input class="input" type="number" min="1" max="1440" data-sleep="afterMins" aria-label="Minutes before sleeping" value="${plan.afterMins}" ${plan.enabled ? "" : "disabled"}>`, "sleep-mins")}
    ${pauseAfter > 0 ? html`<p class="muted sl-note">This server also pauses on its own ${after(pauseAfter)} after everyone leaves. That keeps the memory in use but lets people join at once, so sleeping is for freeing memory on this computer.</p>` : ""}
  </div></section>`;
}
