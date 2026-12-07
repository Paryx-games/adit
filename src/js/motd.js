import { html, icon, el, paint } from "./core.js";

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

/* Minecraft draws a dark copy of every letter one pixel down and to the right of it. */
const shadowOf = (hex) => {
  const n = parseInt(hex.slice(1), 16);
  return `rgb(${(n >> 16) / 4 | 0}, ${((n >> 8) & 255) / 4 | 0}, ${(n & 255) / 4 | 0})`;
};
const GREY = "#808080";
const SCRAMBLE = "!\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";

/** Turns a message into a fragment of styled spans, the way the server list draws it. */
export function motdPreview(text, base = GREY) {
  const out = document.createDocumentFragment();
  let colour = base, fmt = new Set();
  let run = "";
  const flush = () => {
    if (!run) return;
    const span = document.createElement("span");
    span.textContent = run;
    const shadow = shadowOf(colour);
    span.style.color = colour;
    const shadows = [`var(--u) var(--u) 0 ${shadow}`];
    if (fmt.has("l")) {
      // bold draws every letter twice, one pixel apart, and is one pixel wider
      span.style.letterSpacing = "var(--u)";
      shadows.unshift(`var(--u) 0 0 ${colour}`, `calc(var(--u) * 2) var(--u) 0 ${shadow}`);
    }
    span.style.textShadow = shadows.join(", ");
    if (fmt.has("o")) span.style.fontStyle = "italic";
    const lines = [fmt.has("n") && "underline", fmt.has("m") && "line-through"].filter(Boolean);
    if (lines.length) span.style.textDecoration = lines.join(" ");
    if (fmt.has("k")) { span.className = "obf"; span.dataset.t = run; }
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
      else if (code === "r") { colour = base; fmt = new Set(); }
      else if ("lmnok".includes(code)) fmt.add(code);
      continue;
    }
    run += c;
  }
  flush();
  scramble();
  return out;
}

/* Obfuscated letters change into other letters about twenty times a second, as they do in the game. */
let scrambler = 0;
function scramble() {
  if (scrambler) return;
  scrambler = setInterval(() => {
    const live = document.querySelectorAll(".obf");
    if (!live.length) { clearInterval(scrambler); scrambler = 0; return; }
    for (const span of live) {
      let out = "";
      for (const ch of span.dataset.t) out += ch === " " ? " " : SCRAMBLE[Math.floor(Math.random() * SCRAMBLE.length)];
      span.textContent = out;
    }
  }, 50);
}

/* The dark dirt the multiplayer screen is drawn on, made the same way as the game's: sixteen pixel noise tile. */
let dirt = "";
function dirtTile() {
  if (dirt) return dirt;
  const c = document.createElement("canvas");
  c.width = c.height = 16;
  const x = c.getContext("2d");
  const shades = [[134, 96, 67], [121, 85, 58], [150, 108, 74], [110, 77, 52], [96, 67, 46], [141, 101, 70]];
  let seed = 7;
  const next = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296);
  for (let j = 0; j < 16; j++) for (let i = 0; i < 16; i++) {
    const [r, g, b] = shades[Math.floor(next() * shades.length)];
    // the menu tints the texture to a quarter of its brightness
    x.fillStyle = `rgb(${r * 0.25 | 0}, ${g * 0.25 | 0}, ${b * 0.25 | 0})`;
    x.fillRect(i, j, 1, 1);
  }
  return (dirt = c.toDataURL());
}

const PING = `<svg class="mc-ping" viewBox="0 0 10 8" aria-hidden="true" shape-rendering="crispEdges"><g fill="#00aa00"><rect x="0" y="6" width="2" height="2"/><rect x="2" y="5" width="2" height="3"/><rect x="4" y="3" width="2" height="5"/><rect x="6" y="2" width="2" height="6"/><rect x="8" y="0" width="2" height="8"/></g></svg>`;

/** One server in the multiplayer list, on the menu's dirt, as the game draws it. */
export function serverListPreview({ name = "Minecraft Server", iconName = "grass", sid = "", max = 20 } = {}) {
  const root = el(html`<div class="mc-list" role="img" aria-label="How the server looks in Minecraft's server list" style="background-image:url(${dirtTile()})">
    <div class="mc-entry">
      <canvas class="mc-icon" data-icon="${iconName}" ${sid ? html`data-sid="${sid}"` : ""}></canvas>
      <div class="mc-name"></div>
      <div class="mc-motd"></div>
      <div class="mc-side"><span class="mc-count">0/${max}</span><span class="mc-ping-box"></span></div>
    </div></div>`);
  root.querySelector(".mc-name").textContent = name;
  root.querySelector(".mc-ping-box").innerHTML = PING;
  paint(root);
  return root;
}

/**
 * Builds the editor. `data-prop` and `name` go on the textarea so a page can read it like any field.
 * `onInput(value)` runs on every change.
 */
export function motdEditor({ value = "", prop = "", label = "Message of the day", onInput = () => {}, name, iconName, sid, max } = {}) {
  const root = el(html`<div class="motd">
    <div class="motd-bar" role="toolbar" aria-label="Text formatting">
      ${COLOURS.map(([code, hex, name]) => html`<button type="button" class="sw" data-code="${code}" data-tip="${name}" aria-label="${name}" style="background:${hex}"></button>`)}
      <i class="sep" aria-hidden="true"></i>
      ${FORMATS.map(([code, name, glyph]) => html`<button type="button" class="fmt f-${code}" data-code="${code}" data-tip="${name}" aria-label="${name}">${glyph}</button>`)}
      <button type="button" class="fmt" data-code="r" data-tip="Clear formatting" aria-label="Clear formatting">${icon("x")}</button>
      <button type="button" class="fmt" data-code="nl" data-tip="New line" aria-label="New line">${icon("redo")}</button>
    </div>
    <textarea class="input mono" rows="2" spellcheck="false" aria-label="${label}" ${prop ? html`data-prop="${prop}"` : ""}></textarea>
    <div class="motd-view"></div>
  </div>`);
  root.querySelector(".motd-view").replaceWith(serverListPreview({ name, iconName, sid, max }));
  const area = root.querySelector("textarea");
  const view = root.querySelector(".mc-motd");
  area.value = value;
  const draw = () => {
    view.replaceChildren(motdPreview(area.value.trim() ? area.value : "A Minecraft Server"));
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
