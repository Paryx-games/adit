// One player: vitals, inventory, ender chest and everything that can be done to them.

import { html, icon, el, render, actions, server, invoke, attempt, confirm, ask, modal, toast, popup } from "../core.js";
import { catalog, loadIcons, picture, pickItem, itemName } from "../items.js";

const EFFECTS = ["speed", "slowness", "haste", "mining_fatigue", "strength", "jump_boost", "nausea", "regeneration", "resistance", "fire_resistance", "water_breathing", "invisibility", "blindness", "night_vision", "hunger", "weakness", "poison", "wither", "health_boost", "absorption", "saturation", "glowing", "levitation", "slow_falling", "conduit_power", "darkness"];
const ENCHANTS = ["sharpness", "smite", "knockback", "fire_aspect", "looting", "sweeping_edge", "efficiency", "silk_touch", "fortune", "unbreaking", "mending", "protection", "fire_protection", "blast_protection", "projectile_protection", "feather_falling", "respiration", "aqua_affinity", "thorns", "depth_strider", "frost_walker", "swift_sneak", "power", "punch", "flame", "infinity", "loyalty", "riptide", "channeling", "multishot", "piercing", "quick_charge"];
const ARMOR = [[103, "Helmet"], [102, "Chestplate"], [101, "Leggings"], [100, "Boots"], [-106, "Off hand"]];
const range = (from, n) => Array.from({ length: n }, (_, i) => from + i);
const pretty = (id) => id.replace(/^minecraft:/, "").replace(/_/g, " ");

export function playerPage(root, id, name) {
  let detail = null, error = "", names = null, alive = true, loading = false, timer = 0;
  const page = el(html`<div style="display:contents">
    <div class="head pd-head"><a class="btn sm icon" href="#/server/${id}/players" aria-label="Back to players">${icon("chev-l")}</a><canvas data-head="${name}"></canvas><div class="grow"><h1 class="title">${name}</h1><p class="pd-sub"></p></div><div class="row pd-acts"></div></div>
    <div class="pd-body" style="display:contents"></div>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);

  const online = () => server(id).players.some((p) => p.name === name);
  const live = () => detail?.source === "live" && online();

  const meter = (kind, label, value, max, text) => html`<div class="vital" data-mk="${kind}"><div class="row"><b class="grow">${label}</b><span>${text}</span></div><div class="track ${kind}"><i style="width:${Math.max(0, Math.min(100, (value / max) * 100))}%"></i></div></div>`;

  function slot(list, n, ender, label, selected) {
    const it = list.find((i) => i.slot === n);
    const title = it ? `${it.name || itemName(names, it.id)}${it.count > 1 ? ` x${it.count}` : ""}` : label || "Empty";
    return html`<button type="button" class="slot ${selected ? "held-item" : ""} ${it?.enchants.length ? "shiny" : ""}" data-mk="${ender ? "e" : "i"}${n}" data-act="slot" data-slot="${n}" data-ender="${ender ? "1" : ""}" data-tip="${title}" aria-label="${title}">
      ${it ? html`${picture(id, it.id)}${it.count > 1 ? html`<span class="qty">${it.count}</span>` : ""}` : label ? html`<span class="hint">${label}</span>` : ""}</button>`;
  }

  function body() {
    if (!detail) return html`<section class="card"><p class="nothing">${error || "Loading..."}</p></section>`;
    const s = detail.stats;
    const note = detail.note ? html`<div class="banner" data-mk="note">${icon("alert")}<div class="grow">${detail.note}</div></div>` : "";
    if (!s) return note;
    const on = live() ? "" : "disabled";
    const act = (what, label, cls = "") => html`<button class="btn sm ${cls}" data-act="${what}" ${on}>${label}</button>`;
    return html`${note}
      <section class="card" data-mk="vitals"><h2>Vitals</h2><div class="body">
        <div class="vitals">
          ${meter("health", "Health", s.health, s.maxHealth, `${+s.health.toFixed(1)} / ${s.maxHealth}`)}
          ${meter("food", "Food", s.food, 20, `${s.food} / 20`)}
          ${meter("saturation", "Saturation", s.saturation, 20, `${+s.saturation.toFixed(1)}`)}
          ${meter("xp", `Level ${s.xpLevel}`, s.xpProgress, 1, `${Math.round(s.xpProgress * 100)}%`)}
        </div>
        <div class="row">${act("heal", "Heal")}${act("hurt", "Damage")}${act("feed", "Feed")}${act("starve", "Make hungry")}${act("xp", "Add levels")}${act("effect", "Add effect")}${act("clear-effects", "Clear effects")}</div>
        ${s.effects.length ? html`<div class="row pd-effects">${s.effects.map((e) => html`<span class="chip" data-mk="${e.id}">${pretty(e.id)} ${e.level} · ${e.seconds < 0 ? "forever" : `${e.seconds}s`}</span>`)}</div>` : ""}
      </div></section>
      <section class="card" data-mk="where"><h2>Gamemode and position</h2><div class="body">
        <div class="row"><div class="seg">${["survival", "creative", "adventure", "spectator"].map((m) => html`<button data-act="gamemode" data-mode="${m}" aria-pressed="${m === s.gamemode}" ${on}>${m[0].toUpperCase() + m.slice(1)}</button>`)}</div></div>
        <div class="row"><span class="grow selectable">${pretty(s.dimension || "unknown")} at ${s.position.map((n) => Math.floor(n)).join(", ") || "unknown"}</span>${act("teleport", "Teleport")}</div>
      </div></section>
      <section class="card" data-mk="inventory"><h2>Inventory</h2><div class="body">
        <div class="row">${act("give", html`${icon("plus")}Give item`, "go")}${act("clear-inventory", "Clear inventory")}</div>
        <div class="inv">
          <div class="inv-armor">${ARMOR.map(([n, label]) => slot(s.inventory, n, false, label.split(" ")[0]))}</div>
          <div class="inv-main"><div class="slots">${range(9, 27).map((n) => slot(s.inventory, n, false))}</div>
            <div class="slots hotbar">${range(0, 9).map((n) => slot(s.inventory, n, false, "", n === s.selectedSlot))}</div></div>
        </div>
      </div></section>
      <section class="card" data-mk="ender"><h2>Ender chest</h2><div class="body">
        <div class="row">${act("clear-ender", "Empty ender chest")}</div>
        <div class="inv"><div class="inv-main"><div class="slots">${range(0, 27).map((n) => slot(s.ender, n, true))}</div></div></div>
      </div></section>`;
  }

  function draw() {
    const s = server(id);
    q(".pd-sub").textContent = [online() ? "Online" : "Offline", detail?.source === "saved" ? "showing the last save, read only" : detail?.source === "live" ? "live" : "", detail?.uuid].filter(Boolean).join(" · ");
    const button = (act, label, cls = "") => html`<button class="btn sm ${cls}" data-mk="${act}" data-act="${act}">${label}</button>`;
    render(q(".pd-acts"), html`${live() ? html`${button("message", "Message")}${button("kick", "Kick")}${button("kill", "Kill")}` : ""}${s.status !== "starting" && s.status !== "stopping" ? button("more", icon("more"), "icon") : ""}`);
    render(q(".pd-body"), body());
  }

  async function load() {
    if (loading || !alive) return;
    loading = true;
    try {
      detail = await invoke("player_detail", { id, name });
      error = "";
    } catch (e) {
      error = String(e);
    }
    loading = false;
    if (!alive) return;
    draw();
    const s = detail?.stats;
    if (s && (await loadIcons(id, [...s.inventory, ...s.ender].map((i) => i.id))) && alive) draw();
  }

  /** Keeps live data current while the page is on screen. */
  function tick() {
    timer = setTimeout(async () => {
      if (online() && !document.hidden && !document.querySelector(".modal-bg:not(.closing)")) await load();
      if (alive) tick();
    }, 5000);
  }

  async function change(what, success) {
    await attempt(() => invoke("player_change", { id, name, change: what }), success);
    await load();
  }
  const listAction = async (action, extra = "") => {
    await attempt(() => invoke("player_action", { id, action, target: name, extra }));
    setTimeout(() => alive && load(), 600);
  };

  /** A dialog with a list to choose from and some numbers. */
  function choose(title, label, options, fields, ok) {
    return modal({
      title,
      body: html`<label class="field"><span>${label}</span><select class="input" name="what">${options.map((o) => html`<option value="minecraft:${o}">${pretty(o)}</option>`)}</select></label>
        ${fields.map(([key, text, value]) => html`<label class="field"><span>${text}</span><input class="input" type="number" name="${key}" value="${value}" min="1"></label>`)}`,
      buttons: [
        { label: "Cancel", value: null },
        { label: ok, cls: "go", submit: true, value: (n) => Object.fromEntries(new FormData(n.querySelector("form"))) },
      ],
    });
  }

  async function onSlot(t) {
    const ender = !!t.dataset.ender, n = +t.dataset.slot;
    const it = (ender ? detail.stats.ender : detail.stats.inventory).find((i) => i.slot === n);
    const put = async () => {
      const got = await pickItem(id, { title: it ? "Replace item" : "Put an item here", label: "Place", max: 99 });
      if (got) change({ type: "setSlot", ender, slot: n, ...got });
    };
    if (!it) return live() ? put() : undefined;
    const what = await modal({
      title: it.name || itemName(names, it.id),
      body: html`<div class="row"><span class="slot big">${picture(id, it.id)}</span><div class="grow selectable"><b>${itemName(names, it.id)}</b><br><span class="muted">${it.id} · amount ${it.count}${it.damage ? ` · damage ${it.damage}` : ""}</span></div></div>
        ${it.enchants.length ? html`<div class="row">${it.enchants.map(([e, l]) => html`<span class="chip">${pretty(e)} ${l}</span>`)}</div>` : ""}`,
      buttons: live()
        ? [{ label: "Close", value: null }, { label: "Remove", cls: "danger", value: "remove" }, { label: "Replace", value: "replace" }, { label: "Amount", cls: "go", value: "amount" }]
        : [{ label: "Close", value: null }],
    });
    if (what === "remove") change({ type: "clearSlot", ender, slot: n }, "Item removed");
    if (what === "replace") put();
    if (what === "amount") {
      const count = +(await ask("Change amount", "Amount (1 to 99)", String(it.count), "Set"));
      if (count >= 1) change({ type: "setSlot", ender, slot: n, item: it.id, count: Math.min(99, Math.floor(count)) });
    }
  }

  actions(page, {
    slot: onSlot,
    heal: () => change({ type: "heal" }, "Healed"),
    hurt: () => change({ type: "hurt" }),
    feed: () => change({ type: "feed" }, "Fed"),
    starve: () => change({ type: "starve" }, "Hunger effect applied"),
    "clear-effects": () => change({ type: "clearEffects" }, "Effects cleared"),
    xp: async () => {
      const levels = Math.trunc(+(await ask("Experience", "Levels to add (negative removes)", "5", "Apply")));
      if (levels) change({ type: "experience", levels });
    },
    effect: async () => {
      const got = await choose("Add effect", "Effect", EFFECTS, [["seconds", "Seconds", 60], ["level", "Level", 1]], "Add");
      if (got) change({ type: "effect", effect: got.what, seconds: +got.seconds || 60, level: +got.level || 1 }, "Effect added");
    },
    enchant: async () => {
      const got = await choose("Enchant held item", "Enchantment", ENCHANTS, [["level", "Level", 1]], "Enchant");
      if (got) change({ type: "enchant", enchant: got.what, level: +got.level || 1 }, "Enchanted");
    },
    teleport: async () => {
      const target = await ask(`Teleport ${name}`, "Player name, or x y z", "", "Teleport");
      if (target) change({ type: "teleport", target }, "Teleported");
    },
    gamemode: (t) => listAction("gamemode", t.dataset.mode),
    give: async () => {
      const got = await pickItem(id, { title: `Give ${name} an item` });
      if (got) change({ type: "give", ...got }, "Item given");
    },
    "clear-inventory": async () => (await confirm("Clear inventory", `Everything ${name} carries and wears is deleted.`, "Clear", true)) && change({ type: "clearInventory" }),
    "clear-ender": async () => (await confirm("Empty ender chest", `Everything in ${name}'s ender chest is deleted.`, "Empty", true)) && change({ type: "clearEnder" }),
    message: async () => {
      const text = await ask(`Message ${name}`, "Message", "", "Send");
      if (text) listAction("message", text);
    },
    kick: async () => {
      const reason = await ask(`Kick ${name}`, "Reason (optional)", "", "Kick");
      if (reason !== null) listAction("kick", reason);
    },
    kill: async () => (await confirm(`Kill ${name}`, "The player dies and drops their items.", "Kill", true)) && listAction("kill"),
    more: async (t) => {
      let data;
      try { data = await invoke("player_data", { id }); } catch (e) { return toast(String(e), true); }
      const has = (list) => list.some((p) => p.name?.toLowerCase() === name.toLowerCase());
      popup(t, [
        { label: has(data.ops) ? "Remove operator" : "Make operator", run: () => listAction(has(data.ops) ? "deop" : "op") },
        { label: has(data.whitelist) ? "Remove from whitelist" : "Add to whitelist", run: () => listAction(has(data.whitelist) ? "whitelist-remove" : "whitelist-add") },
        ...(live() ? [{ label: "Enchant held item", run: () => page.querySelector(".pd-enchant").click() }] : []),
        has(data.banned) ? { label: "Unban", run: () => listAction("pardon") } : {
          label: "Ban", danger: true, run: async () => {
            const reason = await ask(`Ban ${name}`, "Reason (optional)", "", "Ban");
            if (reason !== null) listAction("ban", reason);
          },
        },
      ]);
    },
  });
  // lets the menu reach the same delegated handler as the buttons
  page.appendChild(el(html`<button class="pd-enchant" data-act="enchant" hidden></button>`));

  catalog(id).then((c) => { names = c.names; if (alive) draw(); }).catch(() => {});
  draw();
  load();
  tick();
  let last = "";
  return {
    state() {
      const now = `${server(id).status}|${online()}`;
      draw();
      if (now !== last) load();
      last = now;
    },
    players() { draw(); },
    destroy() { alive = false; clearTimeout(timer); },
  };
}
