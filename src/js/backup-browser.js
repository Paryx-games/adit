// Looking inside a backup and choosing files or folders to put back.

import { html, icon, render, modal, bytes, when } from "./core.js";

/**
 * Opens a backup to pick from. `load(path)` lists what is in a folder of it, `stopped` says whether
 * restoring is possible now. Resolves to the chosen paths, or null.
 */
export function browseBackup(backup, { load, stopped }) {
  const chosen = new Set();
  let path = "", items = [], failed = "", asked = 0;
  // a ticked folder brings everything in it, so what is inside shows as ticked too
  const covered = (p) => [...chosen].some((c) => p !== c && p.startsWith(`${c}/`));

  return modal({
    title: `Restore from "${backup.name}"`,
    body: html`<div class="bb">
      <p class="muted bb-when">${when(backup.created)} · ${bytes(backup.size)}</p>
      <nav class="bb-path" aria-label="Folder in the backup"></nav>
      <ul class="rows bb-list" aria-live="polite"></ul>
      <p class="bb-note">${stopped
        ? "What you tick replaces the same files in the server. Anything there now that is not in the backup is kept. A safety copy of what is replaced is made first."
        : html`<span class="bb-warn">${icon("alert")}Stop the server to restore files.</span>`}</p>
    </div>`,
    buttons: [
      { label: "Cancel", value: null },
      { label: "Restore", cls: "go", value: () => (chosen.size && stopped ? [...chosen] : undefined) },
    ],
    setup(node) {
      node.querySelector(".modal").classList.add("wide");
      const list = node.querySelector(".bb-list"), crumbs = node.querySelector(".bb-path");
      const go = node.querySelector('.foot [data-i="1"]');

      function draw() {
        const parts = path ? path.split("/") : [];
        render(crumbs, html`<button type="button" data-to="">${icon("archive")}${backup.name}</button>${parts.map((p, i) => html`${icon("chev-r")}<button type="button" data-to="${parts.slice(0, i + 1).join("/")}">${p}</button>`)}`);
        render(list, failed
          ? html`<li class="muted">${failed}</li>`
          : !items
            ? html`<li class="muted">Loading...</li>`
            : items.length
              ? html`${items.map((e) => {
                const inside = covered(e.path);
                const on = inside || chosen.has(e.path);
                const detail = e.about || (e.dir ? `${e.files} file${e.files === 1 ? "" : "s"} · ${bytes(e.size)}` : bytes(e.size));
                return html`<li data-mk="${e.path}">
                  <label class="check"><input type="checkbox" data-pick="${e.path}" ${on ? "checked" : ""} ${inside ? "disabled" : ""} aria-label="Restore ${e.name}"><span></span></label>
                  <span class="bi">${icon(e.dir ? "folder" : "file")}</span>
                  <div class="grow">${e.dir ? html`<button type="button" class="bb-open" data-to="${e.path}"><b>${e.name}</b></button>` : html`<b>${e.name}</b>`}<small>${detail}</small></div>
                  ${e.dir ? html`<button type="button" class="iconbtn" data-to="${e.path}" aria-label="Open ${e.name}" data-tip="Open">${icon("chev-r")}</button>` : ""}
                </li>`;
              })}`
              : html`<li class="muted">This folder is empty.</li>`);
        go.disabled = !chosen.size || !stopped;
        go.textContent = chosen.size ? `Restore ${chosen.size} selected` : "Restore";
      }

      async function open(to) {
        const mine = ++asked;
        path = to;
        items = null;
        failed = "";
        draw();
        try {
          const got = await load(to);
          if (mine !== asked) return;
          items = got;
        } catch (e) {
          if (mine !== asked) return;
          failed = String(e);
        }
        draw();
        list.scrollTop = 0;
      }

      node.addEventListener("click", (e) => {
        const to = e.target.closest("[data-to]");
        if (to && node.contains(to)) { e.preventDefault(); open(to.dataset.to); }
      });
      list.addEventListener("change", (e) => {
        const p = e.target.dataset.pick;
        if (!p) return;
        if (e.target.checked) {
          chosen.add(p);
          // a folder now covers whatever was ticked inside it
          for (const c of [...chosen]) if (c.startsWith(`${p}/`)) chosen.delete(c);
        } else chosen.delete(p);
        draw();
      });
      open("");
    },
  });
}

/** Made-up contents for the developer page. */
export const SAMPLE_BACKUP = {
  backup: { name: "Automatic backup", created: Date.now() - 7_200_000, size: 81_234_567 },
  folders: {
    "": [
      { name: "world", path: "world", dir: true, size: 80_000_000, files: 412 },
      { name: "plugins", path: "plugins", dir: true, size: 1_200_000, files: 9 },
      { name: "server.properties", path: "server.properties", dir: false, size: 1432, files: 0 },
    ],
    world: [
      { name: "playerdata", path: "world/playerdata", dir: true, size: 24_000, files: 2 },
      { name: "region", path: "world/region", dir: true, size: 79_000_000, files: 400 },
      { name: "level.dat", path: "world/level.dat", dir: false, size: 2100, files: 0 },
    ],
    "world/playerdata": [
      { name: "8667ba71-b85a-4004-af54-457a9734eed7.dat", path: "world/playerdata/8667ba71-b85a-4004-af54-457a9734eed7.dat", dir: false, size: 12_000, files: 0, about: "Steve's inventory and position" },
      { name: "ec561538-f3fd-461d-aff5-086b22154bce.dat", path: "world/playerdata/ec561538-f3fd-461d-aff5-086b22154bce.dat", dir: false, size: 12_000, files: 0, about: "Alex's inventory and position" },
    ],
    "world/region": [
      { name: "r.0.0.mca", path: "world/region/r.0.0.mca", dir: false, size: 9_400_000, files: 0, about: "Blocks x 0 to 511, z 0 to 511" },
      { name: "r.-1.0.mca", path: "world/region/r.-1.0.mca", dir: false, size: 8_100_000, files: 0, about: "Blocks x -512 to -1, z 0 to 511" },
    ],
  },
};
