import { html, icon, el, render, actions, server, invoke, attempt, confirm, ask, modal, popup, bytes, when, copy, banners, bannerActions } from "../core.js";
import { typeOptions, generation } from "../worldgen.js";

export function worldsPage(root, id) {
  let worlds = null, error = "", alive = true;
  const page = el(html`<div style="display:contents">
    <div class="wd-banners" style="display:contents"></div>
    <div class="head"><div class="grow"><h1 class="title">Worlds</h1><p class="wd-sub"></p></div><button class="btn go wd-new" data-act="create">${icon("plus")}New world</button></div>
    <section class="card"><ul class="rows wd-list"></ul></section>
  </div>`);
  root.appendChild(page);
  const q = (s) => page.querySelector(s);
  const stopped = () => server(id).status === "stopped" && !server(id).task;

  const row = (w) => html`<li data-mk="${w.name}"><span class="bi lg">${icon("globe")}</span>
    <div class="grow"><b>${w.name}${w.active ? html`<span class="tag">Active</span>` : ""}${w.hardcore ? html`<span class="tag">Hardcore</span>` : ""}</b>
      <small>${w.generated ? [w.version, bytes(w.size), w.modified ? `saved ${when(w.modified)}` : ""].filter(Boolean).join(" · ") : w.active && server(id).status !== "stopped" ? "In use. Details appear after the first save." : "Generated on the next start"}</small>
      ${w.seed ? html`<small>Seed <a class="link selectable" data-act="seed" data-seed="${w.seed}">${w.seed}</a></small>` : ""}</div>
    ${w.active ? "" : html`<button class="btn sm" data-act="use" data-name="${w.name}" ${stopped() ? "" : "disabled"}>Use this world</button>`}
    ${w.generated ? html`<button class="btn sm icon" data-act="more" data-name="${w.name}" aria-label="More actions for ${w.name}">${icon("more")}</button>` : ""}</li>`;

  function draw() {
    const s = server(id);
    render(q(".wd-banners"), html`${banners(s)}`);
    q(".wd-sub").textContent = stopped() ? "Create, switch and reset worlds." : "Stop the server to change worlds.";
    q(".wd-new").disabled = !stopped();
    render(q(".wd-list"), worlds ? html`${worlds.map(row)}` : html`<li class="nothing">${error || "Loading..."}</li>`);
  }

  async function load() {
    try {
      worlds = await invoke("worlds_list", { id });
      error = "";
    } catch (e) {
      worlds = null;
      error = String(e);
    }
    if (alive) draw();
  }

  async function run(command, args, success) {
    await attempt(() => invoke(command, { id, ...args }), success);
    await load();
  }

  async function create() {
    const version = server(id).mcVersion;
    const taken = new Set(worlds?.map((w) => w.name));
    let suggestion = "new-world";
    for (let n = 2; taken.has(suggestion); n++) suggestion = `new-world-${n}`;
    const world = await modal({
      title: "New world",
      body: html`<div class="form">
        <label class="field wide"><span>Name</span><input class="input" name="name" maxlength="40" value="${suggestion}" spellcheck="false" required></label>
        <label class="field"><span>World type</span><select class="input" name="type">${typeOptions(version, "normal")}</select></label>
        <label class="field"><span>Seed</span><input class="input" name="seed" placeholder="Random" spellcheck="false"></label>
        <label class="field"><span>Gamemode</span><select class="input" name="gamemode"><option>survival</option><option>creative</option><option>adventure</option><option>spectator</option></select></label>
        <label class="field"><span>Difficulty</span><select class="input" name="difficulty"><option>peaceful</option><option>easy</option><option selected>normal</option><option>hard</option></select></label>
        <label class="check"><input type="checkbox" name="structures" checked><span><b>Structures</b><small>Villages, temples and more.</small></span></label>
        <label class="check"><input type="checkbox" name="hardcore"><span><b>Hardcore</b><small>Death means spectating.</small></span></label>
      </div>`,
      buttons: [
        { label: "Cancel", value: null },
        {
          label: "Create world", cls: "go", submit: true,
          value: (n) => {
            const f = n.querySelector("form").elements;
            if (!f.namedItem("name").value.trim()) return undefined;
            return { name: f.namedItem("name").value.trim(), seed: f.seed.value.trim(), ...generation(f.type.value, version), structures: f.structures.checked, hardcore: f.hardcore.checked, gamemode: f.gamemode.value, difficulty: f.difficulty.value };
          },
        },
      ],
    });
    if (world) run("world_create", { world }, "World ready. Start the server to generate it.");
  }

  async function reset(name, part, title, text) {
    if (await confirm(title, `${text} The old files go to the Recycle Bin.`, "Reset", true)) run("world_reset", { name, part }, "Reset. It generates again on the next start.");
  }

  actions(page, {
    ...bannerActions,
    create,
    seed: (t) => copy(t.dataset.seed),
    use: (t) => run("world_activate", { name: t.dataset.name }, `Now using ${t.dataset.name}`),
    more: (t) => {
      const name = t.dataset.name, w = worlds.find((x) => x.name === name);
      const items = [{ label: "Open folder", run: () => attempt(() => invoke("reveal", { id, what: "server", path: name })) }];
      if (stopped()) {
        items.push(
          {
            label: "Duplicate", run: async () => {
              const copyName = await ask(`Duplicate ${name}`, "Name of the copy", `${name}-copy`, "Duplicate");
              if (copyName) run("world_duplicate", { name, copy: copyName }, "World copied");
            },
          },
          { label: "Reset the Nether", run: () => reset(name, "nether", "Reset the Nether", `The Nether of ${name} will be thrown away.`) },
          { label: "Reset the End", run: () => reset(name, "end", "Reset the End", `The End of ${name} will be thrown away.`) },
          { label: "Regenerate", danger: true, run: () => reset(name, "all", `Regenerate ${name}`, w.active ? "Everything built here will be gone and a fresh world is generated with the current seed settings." : "Everything built here will be gone.") },
        );
        if (!w.active) items.push({
          label: "Delete", danger: true, run: async () => {
            if (await confirm(`Delete ${name}`, "The world goes to the Recycle Bin.", "Delete", true)) run("world_delete", { name }, "World deleted");
          },
        });
      }
      popup(t, items);
    },
  });

  draw();
  load();
  let last = "";
  return {
    state() {
      const now = `${server(id).status}|${!!server(id).task}`;
      draw();
      if (now !== last) load();
      last = now;
    },
    task: draw,
    destroy() { alive = false; },
  };
}
