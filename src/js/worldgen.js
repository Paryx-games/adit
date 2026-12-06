// World generation choices shared by the new server form and the Worlds tab.

import { html } from "./core.js";

const layers = (biome, ...list) => JSON.stringify({ layers: list.map(([block, height]) => ({ block: `minecraft:${block}`, height })), biome: `minecraft:${biome}`, structure_overrides: [] });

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

export const typeOptions = (version, selected) => html`${WORLD_TYPES.filter((t) => !t.layered || !old(version)).map((t) => html`<option value="${t.id}" ${t.id === selected ? "selected" : ""}>${t.label}</option>`)}`;
