// The Sleep when empty card in Options, shared with the developer page.

import { html } from "./core.js";
import { cardHead, settingRow, switchRow } from "./settings-ui.js";

/** `plan` is the server's sleep plan, `pauses` whether its Minecraft pauses on its own. */
export function sleepCard(plan, pauses) {
  return html`<section class="card">${cardHead("moon", "Sleep when empty")}<div class="body">
    ${switchRow("moon", "Sleep when nobody is online", "Stops the server to free its memory and CPU, and starts it again when someone tries to join. They wait about a minute and join again.", html`data-sleep="enabled"`, plan.enabled)}
    ${settingRow("clock", "Sleep after", "Minutes with nobody online.", html`<input class="input" type="number" min="1" max="1440" data-sleep="afterMins" aria-label="Minutes before sleeping" value="${plan.afterMins}" ${plan.enabled ? "" : "disabled"}>`, "sleep-mins")}
    ${pauses ? html`<p class="muted sl-note">This Minecraft version also pauses on its own a minute after everyone leaves. That keeps the memory in use but lets people join at once, so sleeping is for freeing memory on this computer.</p>` : ""}
  </div></section>`;
}
