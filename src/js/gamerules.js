// Game rules as switches with plain explanations, shared by the Options page and the developer page.

import { html } from "./core.js";
import { cardHead, settingRow, switchRow } from "./settings-ui.js";

/** Each rule: its key, a picture, what it is called and what it does. Grouped as on screen. */
export const RULE_GROUPS = [
  ["Dying and health", [
    ["keep_inventory", "gem", "Keep inventory", "Players keep their items and experience when they die."],
    ["immediate_respawn", "heart", "Respawn straight away", "Skips the death screen."],
    ["natural_health_regeneration", "apple", "Health regenerates", "Health comes back over time when players are fed."],
    ["fall_damage", "mountain", "Fall damage", "Falling hurts."],
    ["fire_damage", "flame", "Fire damage", "Fire and lava hurt."],
    ["drowning_damage", "fish", "Drowning", "Running out of air hurts."],
    ["show_death_messages", "skull", "Death messages", "Says in chat when someone dies."],
  ]],
  ["World", [
    ["advance_time", "sun", "Day and night", "Off keeps the time of day where it is."],
    ["advance_weather", "cloud", "Weather changes", "Off keeps the weather as it is."],
    ["mob_griefing", "bomb", "Mobs change blocks", "Creepers blow up blocks, endermen pick them up and so on."],
    ["tnt_explodes", "zap", "TNT explodes", "Off makes TNT do nothing."],
    ["random_tick_speed", "leaf", "Growth speed", "How fast crops and trees grow. 3 is normal, 0 stops it."],
  ]],
  ["Mobs and players", [
    ["spawn_mobs", "ghost", "Mobs spawn", "Animals and monsters appear on their own."],
    ["spawn_phantoms", "moon", "Phantoms", "Phantoms come for players who have not slept."],
    ["raids", "castle", "Raids", "Villages can be raided."],
    ["players_sleeping_percentage", "house", "Players needed to sleep", "Percentage who must sleep to skip the night. 0 means one is enough."],
    ["show_advancement_messages", "trophy", "Advancement messages", "Says in chat when someone gets an advancement."],
  ]],
];

/**
 * The game rules card. `values` maps a rule's key to "true", "false" or a number, and leaves out
 * rules the server does not have. `note` replaces the rules when there is nothing to show.
 */
export function gameRulesCard(values, note = "") {
  const known = values ? RULE_GROUPS.map(([name, rules]) => [name, rules.filter(([k]) => k in values)]).filter(([, rules]) => rules.length) : [];
  return html`<section class="card gr">${cardHead("sliders", "Game rules", html`<small>Applied at once, saved with the world</small>`)}<div class="body rl">
    ${known.length
      ? known.map(([name, rules]) => html`<div class="rl-group"><h3>${name}</h3>${rules.map(([key, glyph, label, help]) => /^\d+$/.test(values[key])
        ? settingRow(glyph, label, help, html`<input class="input gr-num" type="number" min="0" max="${key === "players_sleeping_percentage" ? 100 : 1000}" data-rule="${key}" aria-label="${label}" value="${values[key]}">`, key)
        : switchRow(glyph, label, help, html`data-rule="${key}"`, values[key] === "true"))}</div>`)
      : html`<p class="muted">${note || "Loading..."}</p>`}
  </div></section>`;
}

/** Made-up rules for the developer page. */
export const SAMPLE_RULES = {
  keep_inventory: "true", immediate_respawn: "false", natural_health_regeneration: "true", fall_damage: "true", fire_damage: "true", drowning_damage: "true", show_death_messages: "true",
  advance_time: "true", advance_weather: "false", mob_griefing: "false", tnt_explodes: "true", random_tick_speed: "3",
  spawn_mobs: "true", spawn_phantoms: "false", raids: "true", players_sleeping_percentage: "50", show_advancement_messages: "true",
};
