// Game and world choices shared by the new server setup, the Options page and the Worlds tab.

import { html } from "./core.js";

const layers = (biome, ...list) => JSON.stringify({ layers: list.map(([block, height]) => ({ block: `minecraft:${block}`, height })), biome: `minecraft:${biome}`, structure_overrides: [] });

const GAMEMODES = [["survival", "Survival"], ["creative", "Creative"], ["adventure", "Adventure"], ["spectator", "Spectator"]];
const DIFFICULTIES = [["peaceful", "Peaceful", "flower"], ["easy", "Easy", "shield"], ["normal", "Normal", "swords"], ["hard", "Hard", "skull"]];
const WORLD_GLYPHS = { normal: "tree-pine", large: "map", amplified: "mountain", flat: "leaf", void: "cloud", desert: "sun", snow: "snowflake", ocean: "fish" };

// a value written by hand into server.properties stays selectable
const other = (list, selected) => (selected && !list.some(([v]) => v === selected) ? html`<option selected>${selected}</option>` : "");
export const gamemodeOptions = (selected) => html`${other(GAMEMODES, selected)}${GAMEMODES.map(([v, label]) => html`<option value="${v}" data-icon="gm-${v}" ${v === selected ? "selected" : ""}>${label}</option>`)}`;
export const difficultyOptions = (selected) => html`${other(DIFFICULTIES, selected)}${DIFFICULTIES.map(([v, label, art]) => html`<option value="${v}" data-glyph="${art}" ${v === selected ? "selected" : ""}>${label}</option>`)}`;

/**
 * Minecraft 1.21.9 turned PvP and command blocks into game rules and stopped reading them from
 * server.properties. Anything not recognisably older counts as newer.
 */
export function readsRuleProperties(version) {
  const release = /^1\.(\d+)(?:\.(\d+))?/.exec(version);
  if (release) return +release[1] < 21 || (+release[1] === 21 && +(release[2] || 0) < 9);
  const snapshot = /^(\d\d)w(\d\d)/.exec(version);
  return !!snapshot && +(snapshot[1] + snapshot[2]) < 2531;
}

export const WORLD_TYPES = [
  { id: "normal", label: "Default", type: "normal", settings: "" },
  { id: "large", label: "Large biomes", type: "large_biomes", settings: "" },
  { id: "amplified", label: "Amplified (tall mountains)", type: "amplified", settings: "" },
  { id: "flat", label: "Superflat: classic", type: "flat", settings: "" },
  { id: "void", label: "Superflat: empty void", type: "flat", settings: layers("the_void", ["air", 1]), layered: true },
  { id: "desert", label: "Superflat: redstone desert", type: "flat", settings: layers("desert", ["bedrock", 1], ["stone", 3], ["sandstone", 52]), layered: true },
  { id: "snow", label: "Superflat: snowy plains", type: "flat", settings: layers("snowy_plains", ["bedrock", 1], ["dirt", 3], ["grass_block", 1], ["snow", 1]), layered: true },
  { id: "ocean", label: "Superflat: water world", type: "flat", settings: layers("ocean", ["bedrock", 1], ["sand", 4], ["water", 58]), layered: true },
];

/** Releases before 1.19 spell the level types differently and use other layer settings. */
const old = (version) => /^1\.(\d+)/.test(version) && +version.split(".")[1] < 19;
const OLD_NAMES = { normal: "default", large_biomes: "largeBiomes", amplified: "amplified", flat: "flat" };

export function generation(id, version) {
  const w = WORLD_TYPES.find((t) => t.id === id) || WORLD_TYPES[0];
  return { levelType: old(version) ? OLD_NAMES[w.type] : `minecraft:${w.type}`, generatorSettings: old(version) ? "" : w.settings };
}

export const typeOptions = (version, selected) => html`${WORLD_TYPES.filter((t) => !t.layered || !old(version)).map((t) => html`<option value="${t.id}" data-glyph="${WORLD_GLYPHS[t.id]}" ${t.id === selected ? "selected" : ""}>${t.label}</option>`)}`;
