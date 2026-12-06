// "Upload folder": shows what a folder holds and copies the chosen things into a server.

import { html, icon, invoke, modal, openUrl, bytes, toast } from "./core.js";

const GROUPS = [["mod", "Mods"], ["plugin", "Plugins"], ["jar", "Other jars"], ["datapack", "Datapacks"], ["world", "Worlds"], ["config", "Settings"], ["resourcepack", "Resource packs"]];
const BADGE = { warn: "Check", installed: "Already there", no: "Can't use" };

const detail = (f) => [f.version, f.path && f.path !== f.name ? f.path : "", f.files > 1 ? `${f.files} files` : "", bytes(f.size)].filter(Boolean).join(" · ");

const row = (f, i) => html`<li class="fd-row ${f.status}">
  <label><input type="checkbox" data-i="${i}" ${f.pick ? "checked" : ""} ${f.status === "ready" || f.status === "warn" ? "" : "disabled"}>
    <span class="grow"><b>${f.name}${BADGE[f.status] ? html`<span class="tag">${BADGE[f.status]}</span>` : ""}</b>
      <small>${detail(f)}</small>${f.note ? html`<small class="fd-note">${f.note}</small>` : ""}</span></label>
  ${f.url ? html`<button type="button" class="btn sm" data-url="${f.url}">${icon("external")}Modrinth</button>` : ""}
</li>`;

/** Scans `path` and imports what gets ticked. Resolves true when something changed. */
export async function importFolder(id, path) {
  let closeWait;
  const waiting = modal({ title: "Looking through the folder", body: html`<p>Reading mods, plugins, datapacks and worlds...</p>`, buttons: [{ label: "Cancel", value: "cancel" }], setup: (_, done) => (closeWait = done) });
  let cancelled = false;
  waiting.then((v) => (cancelled = v !== "done"));
  let scan;
  try {
    scan = await invoke("folder_scan", { id, path });
  } catch (e) {
    closeWait("done");
    toast(String(e), true);
    return false;
  }
  if (cancelled) return false;
  closeWait("done");

  const items = scan.items;
  if (!items.length) {
    await modal({ title: "Nothing found", body: html`<p>There are no mods, plugins, datapacks, worlds or settings in that folder.</p>`, buttons: [{ label: "Close", value: null }] });
    return false;
  }
  const usable = items.some((f) => f.status === "ready" || f.status === "warn");
  const config = items.some((f) => f.kind === "config" && f.status === "ready");
  const choice = await modal({
    title: "Import from folder",
    body: html`<p class="fd-path selectable">${path}</p>
      ${scan.truncated ? html`<p class="muted">This folder is very large, so only part of it was read. Pick a smaller folder to see the rest.</p>` : ""}
      <div class="fd-list">${GROUPS.map(([kind, title]) => {
        const group = items.map((f, i) => [f, i]).filter(([f]) => f.kind === kind);
        return group.length ? html`<h4>${title} <small>${group.length}</small></h4><ul>${group.map(([f, i]) => row(f, i))}</ul>` : "";
      })}</div>
      ${config ? html`<label class="check"><input type="checkbox" name="replace"><span><b>Replace settings files that already exist</b><small>Old copies go to the Recycle Bin.</small></span></label>` : ""}`,
    buttons: [
      { label: usable ? "Cancel" : "Close", value: null },
      ...(usable ? [{
        label: "Import", cls: "go fd-go", submit: true,
        value: (n) => {
          const picks = [...n.querySelectorAll("input[data-i]:checked")].map((b) => items[+b.dataset.i].path);
          return picks.length ? { picks, replaceConfig: !!n.querySelector('[name="replace"]')?.checked } : undefined;
        },
      }] : []),
    ],
    setup: (node) => {
      node.querySelector(".modal").classList.add("wide");
      const go = node.querySelector(".fd-go");
      const count = () => {
        if (!go) return;
        const n = node.querySelectorAll("input[data-i]:checked").length;
        go.textContent = n ? `Import ${n}` : "Import";
        go.disabled = !n;
      };
      node.addEventListener("change", count);
      node.addEventListener("click", (e) => {
        const link = e.target.closest("[data-url]");
        if (link) openUrl(link.dataset.url);
      });
      count();
    },
  });
  if (!choice) return false;
  try {
    const r = await invoke("folder_import", { id, path, ...choice });
    toast([`Imported ${r.added} item${r.added === 1 ? "" : "s"}`, r.skipped ? `kept ${r.skipped} existing file${r.skipped === 1 ? "" : "s"}` : "", r.worlds.length ? `new world ${r.worlds.join(", ")}` : ""].filter(Boolean).join(", "));
  } catch (e) {
    toast(String(e), true);
  }
  return true;
}
