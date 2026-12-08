// "Export client mods": shows what players need, then saves it to send to them.
import { html, icon, server, invoke, attempt, modal, dialog, toast } from "./core.js";

const many = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;

export const exportDialog = (plan) => modal({
  title: "Export client mods",
  body: html`<p>${many(plan.mods.length, "mod")} for ${plan.loader} ${plan.mcVersion}</p>
    <ul class="rows cp-list">${plan.mods.map((m) => html`<li><span class="bi lg">${m.icon ? html`<img src="${m.icon}" alt="">` : icon("box")}</span>
      <div class="grow"><b>${m.title}${m.extra ? html`<span class="tag">Dependency</span>` : ""}</b><small>${m.version || "Version unknown"}</small></div></li>`)}</ul>
    ${plan.serverOnly.length ? html`<p class="muted cp-note">Left out, only the server uses them: ${plan.serverOnly.join(", ")}.</p>` : ""}
    ${plan.unavailable.length ? html`<p class="cp-note"><b>Not included, no build found:</b> ${plan.unavailable.join(", ")}.</p>` : ""}`,
  buttons: [
    { label: "Cancel", value: null },
    { label: ".zip", value: "zip" },
    { label: ".mrpack", cls: "go", value: "mrpack" },
  ],
});

/** `button` stays disabled until it is over, so a second click cannot start another. */
export async function exportMods(id, button) {
  button.disabled = true;
  try {
    toast("Reading your mods...");
    let plan;
    if (!(await attempt(async () => { plan = await invoke("client_pack_plan", { id }); }))) return;
    if (!plan.mods.length) return toast("There are no mods for players to install", true);
    const format = await exportDialog(plan);
    if (!format) return;
    const name = server(id).name.replace(/[<>:"/\\|?*]/g, "").trim() || "server";
    const path = await dialog.save({ title: "Save client mods", defaultPath: `${name} mods.${format}`, filters: [{ name: format, extensions: [format] }] });
    if (!path) return;
    toast("Exporting...");
    await attempt(async () => {
      const count = await invoke("client_pack_export", { id, format, path });
      toast(`Saved ${many(count, "mod")}`);
    });
  } finally {
    button.disabled = false;
  }
}
