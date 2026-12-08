// The pieces of the guided "New server" setup, shared with the developer page.
import { html, icon, glyph } from "./core.js";

// [property, label, help, glyph, Minecraft's default, range, only on versions before 1.21.9]
export const RULES = [
  ["Players", [
    ["online-mode", "Verify accounts with Mojang (Online mode)", "Turning this off lets anyone use any name.", "shield", true],
    ["white-list", "Whitelist", "Only people you add on the Players page can join.", "crown", false],
    ["hide-online-players", "Hide who is online", "The server list shows no player names.", "ghost", false],
  ]],
  ["Gameplay", [
    ["allow-flight", "Allow flight", "Stops players being kicked for flying, for example with mods.", "bird", false],
    ["force-gamemode", "Keep the gamemode", "Puts players back in the default gamemode when they join.", "gamepad-2", false],
    ["pvp", "Player versus player", "Players can hurt each other.", "swords", true, null, true],
    ["enable-command-block", "Command blocks", "Lets command blocks run.", "puzzle", false, null, true],
  ]],
  ["Limits", [
    ["spawn-protection", "Spawn protection", "Blocks around spawn that only operators can change.", "house", 16, [0, 256]],
    ["player-idle-timeout", "Kick idle players", "Minutes without moving. 0 never kicks.", "moon", 0, [0, 1440]],
  ]],
  ["Performance", [
    ["view-distance", "View distance", "Chunks players can see. Lower is easier on this computer.", "mountain", 10, [3, 32], false, true],
    ["simulation-distance", "Simulation distance", "Chunks around players where things keep happening.", "compass", 10, [3, 32], false, true],
  ]],
];
const ALL_RULES = RULES.flatMap(([, rules]) => rules);

function control([key, label, , , fallback, range, , slider]) {
  if (!range) return html`<label class="switch"><input type="checkbox" name="rule-${key}" aria-label="${label}" ${fallback ? "checked" : ""}><i></i></label>`;
  if (slider) return html`<div class="rl-slide"><input type="range" name="rule-${key}" aria-label="${label}" min="${range[0]}" max="${range[1]}" value="${fallback}"><output>${fallback}</output></div>`;
  return html`<input class="input rl-num" type="number" name="rule-${key}" aria-label="${label}" min="${range[0]}" max="${range[1]}" value="${fallback}" required>`;
}

/** Every game setting that can be chosen before a server exists, grouped. */
export const ruleMenu = () => html`${RULES.map(([group, rules]) => html`<div class="rl-group"><h3>${group}</h3>${rules.map((r) => html`<div class="setting" data-rule="${r[0]}">
  ${glyph(r[3])}<div class="grow"><b>${r[1]}</b><small>${r[2]}</small></div>${control(r)}</div>`)}</div>`)}`;

/** Puts the menu in the state a preset asks for; whatever it does not mention goes back to Minecraft's default. */
export function setRules(form, properties) {
  for (const [key, , , , fallback, range] of ALL_RULES) {
    const input = form.elements.namedItem(`rule-${key}`);
    const value = properties[key] ?? String(fallback);
    if (range) input.value = value;
    else input.checked = value === "true";
  }
}

/** Hides what this version of Minecraft would ignore, and keeps the numbers beside the sliders right. */
export function syncRules(form, oldRules) {
  for (const [key, , , , , , legacy, slider] of ALL_RULES) {
    const input = form.elements.namedItem(`rule-${key}`);
    if (legacy) input.closest("[data-rule]").hidden = !oldRules;
    if (slider) input.nextElementSibling.textContent = input.value;
  }
}

/** The choices that differ from Minecraft's defaults, as server.properties values and as words. */
export function chosenRules(form, oldRules) {
  const properties = {}, words = [];
  for (const [key, label, , , fallback, range, legacy] of ALL_RULES) {
    if (legacy && !oldRules) continue;
    const input = form.elements.namedItem(`rule-${key}`);
    const value = range ? input.value : String(input.checked);
    if (value === String(fallback) || value === "") continue;
    properties[key] = value;
    const short = label.replace(/ \(.*\)/, "");
    words.push(range ? `${short} ${value}` : `${short} ${input.checked ? "on" : "off"}`);
  }
  return { properties, words };
}

/** Progress along the top. A step already reached can be pressed to go back to it. */
export const stepRail = (labels, values, current, reached) => html`<ol class="wzr" aria-label="Progress">${labels.map((label, i) => {
  const done = i !== current && i < reached;
  return html`<li class="${i === current ? "on" : done ? "done" : ""}">
    <button type="button" data-act="wzStep" data-step-to="${i}" ${i === current ? html`aria-current="step"` : ""} ${i > reached ? "disabled" : ""}>
      <span class="wzr-n">${done ? icon("check") : i + 1}</span><b>${label}</b><small>${i <= reached ? values[i] || "" : ""}</small>
    </button></li>`;
})}</ol>`;

/** What is about to be made. Each row goes back to the step that set it. */
export const reviewSummary = ({ icon: name, picture, title, detail, rows }) => html`
  <div class="rv-head">${picture ? html`<img src="${picture}" alt="">` : html`<canvas data-icon="${name}"></canvas>`}<div><b>${title}</b><small>${detail}</small></div></div>
  <dl class="rv">${rows.map(([step, label, value]) => html`<div class="rv-row"><dt>${label}</dt><dd>${value}</dd><button type="button" class="btn sm" data-act="wzStep" data-step-to="${step}" aria-label="Change ${label.toLowerCase()}">Change</button></div>`)}</dl>`;
