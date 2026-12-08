// The rows, card headings and section list of a server's Options, shared with the developer page.
import { html, icon, glyph } from "./core.js";
import { GLYPHS } from "./glyphs.js";

/** One of the app's own symbols, or one of the server picture glyphs. */
export const mark = (name) => (Object.hasOwn(GLYPHS, name) ? glyph(name) : icon(name));

export const cardHead = (name, title, extra = "") => html`<h2><span class="h-t">${mark(name)}${title}</span>${extra}</h2>`;

export const fieldLabel = (name, text) => html`<span class="f-t">${mark(name)}${text}</span>`;

export const settingRow = (name, label, help, control, key = "") => html`<div class="setting opt" ${key ? html`data-mk="${key}"` : ""}>
  ${mark(name)}<div class="grow"><b>${label}</b>${help ? html`<small>${help}</small>` : ""}</div>${control}</div>`;

/** `attr` is the data attribute the page reads the change from, such as data-key="autoStart". */
export const switchRow = (name, label, help, attr, on) =>
  settingRow(name, label, help, html`<label class="switch"><input type="checkbox" ${attr} aria-label="${label}" ${on ? "checked" : ""}><i></i></label>`);

export const sectionNav = (sections, current) => html`${sections.map(([key, label, name]) =>
  html`<button type="button" class="set-link ${key === current ? "on" : ""}" data-act="section" data-section="${key}" ${key === current ? html`aria-current="page"` : ""}>${mark(name)}<span class="lbl">${label}</span></button>`)}`;
