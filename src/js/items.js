// Minecraft item names and pictures, and the picker for handing them out.
import { searchField } from "./ui.js";

import { html, render, invoke, modal } from "./core.js";

const catalogs = new Map(), pictures = new Map();

const shortName = (id) => id.replace(/^minecraft:/, "").replace(/_/g, " ").replace(/^./, (c) => c.toUpperCase());

export function catalog(server) {
  if (!catalogs.has(server)) {
    catalogs.set(server, invoke("item_catalog", { id: server }).then((list) => ({ list, names: new Map(list.map((e) => [e.id, e.name])) })).catch((e) => { catalogs.delete(server); throw e; }));
  }
  return catalogs.get(server);
}

const cache = (server) => {
  if (!pictures.has(server)) pictures.set(server, new Map());
  return pictures.get(server);
};

/** Fetches any pictures not seen yet. Resolves to true when something new arrived. */
export async function loadIcons(server, ids) {
  const known = cache(server);
  const missing = [...new Set(ids)].filter((i) => !known.has(i));
  if (!missing.length) return false;
  missing.forEach((i) => known.set(i, ""));
  try {
    const got = await invoke("item_icons", { id: server, items: missing });
    Object.entries(got).forEach(([k, v]) => known.set(k, v));
    return Object.keys(got).length > 0;
  } catch {
    missing.forEach((i) => known.delete(i));
    return false;
  }
}

export function picture(server, id) {
  const url = cache(server).get(id);
  return url ? html`<img class="itemimg" src="${url}" alt="" draggable="false">` : html`<span class="itemtext">${shortName(id)}</span>`;
}

export const itemName = (names, id) => names?.get(id) || shortName(id);

/** Resolves with {item, count}, or null when cancelled. */
export function pickItem(server, { title, label = "Give", count = 1, max = 6400 }) {
  let chosen = "", list = [];
  return modal({
    title,
    body: html`${searchField({ cls: "pk-search", placeholder: "Search items, or type an id", label: "Search items" })}
      <div class="pk-grid"><p class="nothing">Loading items. The first time downloads the game files, about 30 MB.</p></div>
      <p class="muted pk-chosen">Nothing selected</p>
      <label class="field"><span>Amount</span><input class="input pk-count" type="number" min="1" max="${max}" value="${count}"></label>`,
    setup: (node) => {
      node.querySelector(".modal").classList.add("wide");
      const search = node.querySelector(".pk-search"), grid = node.querySelector(".pk-grid");
      let names;
      const mark = () => {
        grid.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", b.dataset.id === chosen));
        node.querySelector(".pk-chosen").textContent = chosen ? `${itemName(names, chosen)} (${chosen})` : "Nothing selected";
      };
      const draw = async () => {
        const words = search.value.trim().toLowerCase();
        const hits = list.filter((e) => e.name.toLowerCase().includes(words) || e.id.includes(words.replace(/ /g, "_"))).slice(0, 120);
        const paint = () => {
          render(grid, hits.length ? html`${hits.map((e) => html`<button type="button" class="slot" data-id="${e.id}" data-tip="${e.name}">${picture(server, e.id)}</button>`)}` : html`<p class="nothing">No items match. You can still type a full id such as modname:item.</p>`);
          mark();
        };
        paint();
        if (await loadIcons(server, hits.map((e) => e.id))) paint();
      };
      grid.onclick = (e) => {
        const b = e.target.closest("button[data-id]");
        if (!b) return;
        chosen = b.dataset.id;
        mark();
      };
      search.oninput = () => {
        // a typed id counts as the choice, so modded items work too
        const typed = search.value.trim();
        chosen = /^[a-z0-9_.-]+:[a-z0-9_./-]+$/.test(typed) ? typed : "";
        draw();
      };
      catalog(server).then((c) => { list = c.list; names = c.names; draw(); })
        .catch((e) => render(grid, html`<p class="nothing">${String(e)} Type a full id such as minecraft:stone.</p>`));
    },
    buttons: [
      { label: "Cancel", value: null },
      {
        label, cls: "go", submit: true,
        value: (n) => {
          const typed = n.querySelector(".pk-search").value.trim().toLowerCase().replace(/ /g, "_");
          const exact = list.find((e) => e.id === typed || e.id === `minecraft:${typed}`)?.id;
          const item = chosen || exact;
          if (!item) return undefined;
          return { item, count: Math.min(max, Math.max(1, +n.querySelector(".pk-count").value || 1)) };
        },
      },
    ],
  });
}
