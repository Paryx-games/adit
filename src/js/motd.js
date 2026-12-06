import { html, icon, el } from "./core.js";

/* A small editor for Minecraft's message of the day: a toolbar that inserts formatting codes, and a preview
   that looks like the server list. Messages are stored with section sign codes, as Minecraft reads them. */

const S = "§";
export const COLOURS = [
  ["0", "#000000", "Black"], ["1", "#0000aa", "Dark blue"], ["2", "#00aa00", "Dark green"], ["3", "#00aaaa", "Dark aqua"],
  ["4", "#aa0000", "Dark red"], ["5", "#aa00aa", "Purple"], ["6", "#ffaa00", "Gold"], ["7", "#aaaaaa", "Grey"],
  ["8", "#555555", "Dark grey"], ["9", "#5555ff", "Blue"], ["a", "#55ff55", "Green"], ["b", "#55ffff", "Aqua"],
  ["c", "#ff5555", "Red"], ["d", "#ff55ff", "Pink"], ["e", "#ffff55", "Yellow"], ["f", "#ffffff", "White"],
];
const FORMATS = [["l", "Bold", "B"], ["o", "Italic", "I"], ["n", "Underline", "U"], ["m", "Strikethrough", "S"], ["k", "Obfuscated", "?"]];
const COLOUR = Object.fromEntries(COLOURS.map(([c, hex]) => [c, hex]));

/** Turns a message into a fragment of styled spans, the way the server list draws it. */
export function motdPreview(text) {
  const out = document.createDocumentFragment();
  let colour = "", fmt = new Set();
  let run = "";
  const flush = () => {
    if (!run) return;
    const span = document.createElement("span");
    span.textContent = run;
    if (colour) span.style.color = colour;
    if (fmt.has("l")) span.style.fontWeight = "700";
    if (fmt.has("o")) span.style.fontStyle = "italic";
    const lines = [fmt.has("n") && "underline", fmt.has("m") && "line-through"].filter(Boolean);
    if (lines.length) span.style.textDecoration = lines.join(" ");
    if (fmt.has("k")) span.className = "obf";
    out.appendChild(span);
    run = "";
  };
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === "\n") { flush(); out.appendChild(document.createElement("br")); continue; }
    if (c === S && i + 1 < text.length) {
      const code = text[++i].toLowerCase();
      flush();
      if (COLOUR[code]) { colour = COLOUR[code]; fmt = new Set(); }
      else if (code === "r") { colour = ""; fmt = new Set(); }
      else if ("lmnok".includes(code)) fmt.add(code);
      continue;
    }
    run += c;
  }
  flush();
  return out;
}

/**
 * Builds the editor. `data-prop` and `name` go on the textarea so a page can read it like any field.
 * `onInput(value)` runs on every change.
 */
export function motdEditor({ value = "", prop = "", label = "Message of the day", onInput = () => {} } = {}) {
  const root = el(html`<div class="motd">
    <div class="motd-bar" role="toolbar" aria-label="Text formatting">
      ${COLOURS.map(([code, hex, name]) => html`<button type="button" class="sw" data-code="${code}" data-tip="${name}" aria-label="${name}" style="background:${hex}"></button>`)}
      <i class="sep" aria-hidden="true"></i>
      ${FORMATS.map(([code, name, glyph]) => html`<button type="button" class="fmt f-${code}" data-code="${code}" data-tip="${name}" aria-label="${name}">${glyph}</button>`)}
      <button type="button" class="fmt" data-code="r" data-tip="Clear formatting" aria-label="Clear formatting">${icon("x")}</button>
      <button type="button" class="fmt" data-code="nl" data-tip="New line" aria-label="New line">${icon("redo")}</button>
    </div>
    <textarea class="input mono" rows="2" spellcheck="false" aria-label="${label}" ${prop ? `data-prop="${prop}"` : ""}></textarea>
    <div class="motd-view" aria-label="Preview"></div>
  </div>`);
  const area = root.querySelector("textarea");
  const view = root.querySelector(".motd-view");
  area.value = value;
  const draw = () => {
    view.replaceChildren(motdPreview(area.value));
    if (!area.value.trim()) view.append(Object.assign(document.createElement("span"), { className: "muted", textContent: "A Minecraft Server" }));
  };
  draw();
  area.addEventListener("input", () => { draw(); onInput(area.value); });
  root.addEventListener("click", (e) => {
    const b = e.target.closest("[data-code]");
    if (!b) return;
    const { selectionStart: a, selectionEnd: z } = area;
    const code = b.dataset.code;
    let next, caret;
    if (code === "nl") {
      // the server list shows two lines
      if (area.value.includes("\n")) return;
      next = area.value.slice(0, a) + "\n" + area.value.slice(z);
      caret = a + 1;
    } else if (a !== z && code !== "r") {
      next = `${area.value.slice(0, a)}${S}${code}${area.value.slice(a, z)}${S}r${area.value.slice(z)}`;
      caret = z + 4;
    } else {
      next = `${area.value.slice(0, a)}${S}${code}${area.value.slice(z)}`;
      caret = a + 2;
    }
    area.value = next;
    area.focus();
    area.setSelectionRange(caret, caret);
    area.dispatchEvent(new Event("input", { bubbles: true }));
  });
  root.set = (v) => { area.value = v; draw(); };
  return root;
}
