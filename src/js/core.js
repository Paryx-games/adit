// Shared state, backend access and small UI building blocks.

import { morph, openDialog, closeDialog, dismiss, enter, pulse, trigger, flashIcon } from "./motion.js";
import { GLYPHS } from "./glyphs.js";

const tauri = window.__TAURI__;
// these need the desktop, everything else is answered by the background service
const LOCAL = new Set(["reveal", "quit", "close_window", "update_install", "preview_update_failed", "service_outdated", "restart_service"]);
// the dev log is on in debug builds of the service, or by running localStorage.setItem("adit.dev", "1")
const devOn = () => state.system?.dev || localStorage.getItem("adit.dev") === "1";
const QUIET = new Set(["snapshot", "feed", "system_info", "playit_status", "suggest_port", "player_detail", "item_icons", "item_catalog"]);
const call = (cmd, args) =>
  LOCAL.has(cmd) ? tauri.core.invoke(cmd, args) : tauri.core.invoke("call", { method: cmd, args: args ?? {} });
export async function invoke(cmd, args) {
  if (!devOn() || QUIET.has(cmd)) return call(cmd, args);
  const t0 = performance.now();
  console.debug(`[adit] -> ${cmd}`, args);
  try {
    const out = await call(cmd, args);
    console.debug(`[adit] <- ${cmd} ok in ${Math.round(performance.now() - t0)} ms`, out);
    return out;
  } catch (e) {
    console.error(`[adit] <- ${cmd} FAILED in ${Math.round(performance.now() - t0)} ms`, e);
    throw e;
  }
}
/** Anything nobody caught is still said on screen, once, so that a failure is never only in the console. */
const said = new Map();
export function unexpected(what) {
  const text = String(what?.message ?? what ?? "").trim();
  if (!text || /ResizeObserver loop|Script error/.test(text)) return;
  const now = Date.now();
  if (now - (said.get(text) ?? 0) < 30000) return;
  said.set(text, now);
  toast(`Something went wrong: ${text}`, true);
}
window.addEventListener("error", (e) => {
  if (devOn()) console.error("[adit] uncaught", e.message, e.filename, e.lineno);
  unexpected(e.error ?? e.message);
});
window.addEventListener("unhandledrejection", (e) => {
  if (devOn()) console.error("[adit] unhandled rejection", e.reason);
  unexpected(e.reason);
});
/** Downloads, updates, Discord and playit all need the internet, so losing it is worth saying. */
export const offlineNotice = () => toast("No internet connection. Downloads, updates and tunnels will not work until it returns.", true);
window.addEventListener("offline", offlineNotice);
window.addEventListener("online", () => toast("Back online"));
export const listen = (name, fn) => tauri.event.listen(name, (e) => fn(e.payload));
export const dialog = tauri.dialog;
export const openUrl = (url) => tauri.opener.openUrl(url).catch((e) => toast(String(e), true));
export const appWindow = () => tauri.window.getCurrentWindow();

export const EULA_URL = "https://aka.ms/MinecraftEULA";

/** What a server's add-on page is called: by what it takes, or "Content" for the rest. */
export const contentName = (s) => ({ paper: "Plugins", purpur: "Plugins", fabric: "Mods", quilt: "Mods", forge: "Mods", neoforge: "Mods" })[s?.kind] || "Content";

export const SERVER_TABS = [
  ["overview", "Overview", "grid"],
  ["console", "Console", "term"],
  ["players", "Players", "users"],
  ["content", "Content", "box"],
  ["worlds", "Worlds", "globe"],
  ["files", "Files", "folder"],
  ["scripts", "Scripts", "code"],
  ["backups", "Backups", "archive"],
  ["access", "Public access", "wifi"],
  ["options", "Options", "sliders"],
];

export const state = { servers: [], settings: {}, system: {}, update: null };
export const server = (id) => state.servers.find((s) => s.id === id);

/* ---------- escaped templates ---------- */

class Safe {
  constructor(s) { this.s = s; }
  toString() { return this.s; }
}
const ENT = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
export const esc = (v) => String(v).replace(/[&<>"']/g, (c) => ENT[c]);
const part = (v) => {
  if (v instanceof Safe) return v.s;
  if (Array.isArray(v)) return v.map(part).join("");
  if (v === null || v === undefined || v === false) return "";
  return esc(v);
};
/** Every interpolated value is escaped unless it came from `html` itself. */
export function html(strings, ...values) {
  return new Safe(strings.reduce((out, s, i) => out + part(values[i - 1]) + s));
}
export const icon = (name, cls = "") => html`<svg class="i ${cls}"><use href="#${name}"/></svg>`;
/** A server software's mark in its own colour. Your own scripts and unknown software have none. */
export const logo = (kind, command) => command ? icon("file-cog", "mark")
  : kind === "custom" ? icon("file-cog", "mark") : html`<span class="mark" data-sw="${kind}" aria-hidden="true"></span>`;
const SCRIPT = ["Script server", "Starts with your own command or script, such as run.bat. Adit only runs it."];
const CUSTOM = ["Custom server", "Imported with software Adit does not manage. Adit starts its jar and leaves the setup to you."];
/** A server's software mark and name, grey until the thing holding it is pointed at. */
export const software = (s, text) => {
  // these two names do not say what they are, so pointing at one explains it
  const about = s.command ? SCRIPT : s.kind === "custom" ? CUSTOM : null;
  return html`<span class="sw" style="--tint: var(--sw-${s.kind}, var(--contrast))" ${about ? html`data-tip="${about[0]}" data-sub="${about[1]}"` : ""}>${logo(s.kind, s.command)}${text}</span>`;
};
// the markup is Lucide's, shipped with the app, so it is safe to leave unescaped
export const glyph = (name) => html`<svg class="i" data-g="${name}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${new Safe(GLYPHS[name][1])}</svg>`;

export function el(markup) {
  const t = document.createElement("template");
  t.innerHTML = String(markup).trim();
  return t.content.firstElementChild;
}
export function render(node, markup) {
  morph(node, markup);
  paint(node);
}

/** Delegated clicks on elements carrying data-act. */
export function actions(node, map) {
  node.addEventListener("click", (e) => {
    const t = e.target.closest("[data-act]");
    if (!t || !node.contains(t) || t.disabled) return;
    const fn = map[t.dataset.act];
    if (fn) {
      e.preventDefault();
      fn(t, e);
    }
  });
}

/* ---------- formatting ---------- */

export function bytes(n) {
  if (n < 1024) return `${n} B`;
  const u = ["KB", "MB", "GB", "TB"];
  let i = -1;
  do { n /= 1024; i++; } while (n >= 1024 && i < u.length - 1);
  return `${n.toFixed(n < 10 ? 1 : 0)} ${u[i]}`;
}
export const gb = (mb) => +(mb / 1024).toFixed(1);
export function when(ms) {
  const d = new Date(ms);
  const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(ms).setHours(0, 0, 0, 0)) / 864e5);
  const time = d.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
  if (days === 0) return `Today, ${time}`;
  if (days === 1) return `Yesterday, ${time}`;
  return `${d.toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" })}, ${time}`;
}
export function duration(since) {
  const m = Math.floor((Date.now() - since) / 60000);
  if (m < 60) return `${m}m`;
  if (m < 1440) return `${Math.floor(m / 60)}h ${m % 60}m`;
  return `${Math.floor(m / 1440)}d ${Math.floor((m % 1440) / 60)}h`;
}
/** Like `duration`, counting every second. */
export function uptime(since) {
  const s = Math.max(0, Math.floor((Date.now() - since) / 1000));
  const units = [[Math.floor(s / 86400), "d"], [Math.floor(s / 3600) % 24, "h"], [Math.floor(s / 60) % 60, "m"], [s % 60, "s"]];
  const first = units.findIndex(([n]) => n > 0);
  return units.slice(first < 0 ? 3 : first).map(([n, unit], i) => `${i ? String(n).padStart(2, "0") : n}${unit}`).join(" ");
}
export const STATUS = { stopped: "Offline", starting: "Starting", running: "Online", stopping: "Stopping", sleeping: "Sleeping", paused: "Paused" };

/** The state to show: asleep and paused are kinds of stopped and running that read differently. */
export const statusOf = (s) => (s.sleeping ? "sleeping" : s.paused ? "paused" : s.status);

/** What the status chip says on hover, for the two states people may not expect. */
export const STATUS_TIPS = {
  sleeping: "Stopped to save memory. It starts when someone joins.",
  paused: "Minecraft paused it because nobody is online. It carries on the moment someone joins.",
};

export const store = {
  get: (k) => { try { return localStorage.getItem(k); } catch { return null; } },
  set: (k, v) => { try { localStorage.setItem(k, v); } catch {} },
};

/* ---------- feedback ---------- */

/** Says something to screen readers without showing it. */
export function announce(text) {
  const box = document.getElementById("announce");
  if (!box) return;
  // clearing first makes repeating the same words speak again
  box.textContent = "";
  setTimeout(() => { box.textContent = text; }, 50);
}

export function toast(message, isError = false, action = null) {
  const box = document.getElementById("toasts");
  const t = el(html`<div class="toast ${isError ? "err" : ""}" role="${isError ? "alert" : "status"}">${icon(isError ? "alert" : "check")}<span class="msg">${message}</span>${action ? html`<button class="act">${action.label}</button>` : ""}<button class="x" aria-label="Dismiss notification">${icon("x")}</button></div>`);
  const close = () => {
    if (!t.isConnected || t.inert) return;
    dismiss(t, [{ opacity: 1, translate: "0px 0px" }, { opacity: 0, translate: "24px 0px" }]);
    setTimeout(restack, 220);
  };
  t.querySelector(".x").onclick = close;
  const act = t.querySelector(".act");
  if (act) act.onclick = () => { close(); action.run(); };
  // a click anywhere else copies the message, which is how an error gets pasted into a report
  t.dataset.tip = "Click to copy";
  t.onclick = async (e) => {
    if (e.target.closest(".x, .act")) return;
    try {
      await navigator.clipboard.writeText(t.querySelector(".msg").textContent);
      flashIcon(t, "check");
    } catch {
      // no clipboard access, nothing else to do
    }
  };
  box.appendChild(t);
  enter(t, { x: 24, y: 0 });
  const open = [...box.children].filter((c) => !c.inert);
  if (open.length > 5) open[0].remove();
  restack();
  // reading a message should not race its timer
  const later = (ms) => setTimeout(() => (box.matches(":hover, :focus-within") ? later(1500) : close()), ms);
  later(isError ? 8000 : action ? 12000 : 4000);
}

/** The newest toast sits in front and older ones peek out behind it until the pointer is over them. */
function restack() {
  const box = document.getElementById("toasts");
  const live = [...box.children].filter((c) => !c.inert);
  live.forEach((c, i) => {
    const depth = live.length - 1 - i;
    c.dataset.depth = depth;
    c.style.setProperty("--d", depth);
  });
  if (!live.length) box.classList.remove("open");
}

/** Runs a backend action, showing failures as a toast. Resolves to true on success. */
export async function attempt(fn, success) {
  const from = trigger().el;
  try {
    await fn();
    if (success) { toast(success); pulse(from); }
    return true;
  } catch (e) {
    toast(String(e?.message ?? e), true);
    return false;
  }
}

/**
 * Changes the page first, then asks the service, then checks what really happened.
 * `apply` shows the result at once, `request` does it for real (its text reply is used as the
 * explanation when the check fails), `verify` says whether the service agrees, and `undo`
 * puts the page back when the request failed or the service disagrees.
 */
export async function optimistic({ apply, undo, request, verify, success, failure = "That did not work" }) {
  apply?.();
  let problem = "", reply;
  try {
    reply = await request();
  } catch (e) {
    problem = String(e?.message ?? e);
  }
  if (!problem && verify && !(await verify())) problem = typeof reply === "string" && reply ? reply : failure;
  if (problem) {
    undo?.();
    toast(problem, true);
    return false;
  }
  if (success) toast(success);
  return true;
}

export async function copy(text) {
  const from = trigger().el;
  if (await attempt(() => navigator.clipboard.writeText(text), "Copied to clipboard")) flashIcon(from, "check");
}

/**
 * Shows a dialog. `buttons` is a list of {label, cls, value}. Resolves with the
 * chosen value (or what `value(dialog)` returns), null when dismissed.
 */
export function modal({ title, body = "", buttons, setup, locked = false }) {
  return new Promise((resolve) => {
    const prior = document.activeElement;
    const node = el(html`<div class="modal-bg"><form class="modal" role="dialog" aria-modal="true" aria-label="${title}">
      <h3>${title}</h3><div class="mbody">${body}</div>
      <div class="foot">${buttons.map((b, i) => html`<button class="btn ${b.cls || ""}" type="${b.submit ? "submit" : "button"}" data-i="${i}">${b.label}</button>`)}</div>
    </form></div>`);
    let from = null;
    const done = (v) => {
      if (node.classList.contains("closing")) return;
      closeDialog(node, node.firstElementChild, from);
      document.removeEventListener("keydown", key, true);
      prior?.focus?.();
      resolve(v);
    };
    const choose = (i) => {
      const b = buttons[i];
      const v = typeof b.value === "function" ? b.value(node) : b.value;
      if (v !== undefined) done(v);
    };
    const key = (e) => {
      if (node !== [...document.querySelectorAll(".modal-bg:not(.closing)")].at(-1)) return;
      if (e.key === "Escape" && !locked) {
        e.stopPropagation();
        done(null);
      } else if (e.key === "Tab") {
        // keyboard focus stays inside the dialog while it is open
        const stops = [...node.querySelectorAll('a[href], button, input, select, textarea, [tabindex]:not([tabindex="-1"])')]
          .filter((n) => !n.disabled && !n.hidden && n.offsetParent !== null);
        if (!stops.length) return e.preventDefault();
        const first = stops[0], last = stops.at(-1);
        if (e.shiftKey && (document.activeElement === first || !node.contains(document.activeElement))) { e.preventDefault(); last.focus(); }
        else if (!e.shiftKey && (document.activeElement === last || !node.contains(document.activeElement))) { e.preventDefault(); first.focus(); }
      }
    };
    node.querySelector(".foot").onclick = (e) => {
      const b = e.target.closest("button");
      if (b && b.type !== "submit") choose(+b.dataset.i);
    };
    node.querySelector("form").onsubmit = (e) => {
      e.preventDefault();
      const i = buttons.findIndex((b) => b.submit);
      if (i >= 0) choose(i);
    };
    node.addEventListener("pointerdown", (e) => { if (e.target === node && !locked) done(null); });
    document.addEventListener("keydown", key, true);
    document.body.appendChild(node);
    paint(node);
    from = openDialog(node, node.firstElementChild);
    setup?.(node, done);
    (node.querySelector("input:not([type=checkbox]), textarea, select") || node.querySelector(".foot button:last-child"))?.focus();
  });
}

export async function confirm(title, text, label = "Confirm", danger = false) {
  return !!(await modal({
    title,
    body: html`<p>${text}</p>`,
    buttons: [{ label: "Cancel", value: false }, { label, cls: danger ? "danger" : "go", value: true, submit: true }],
  }));
}

export function ask(title, label, value = "", ok = "OK") {
  return modal({
    title,
    body: html`<label class="field"><span>${label}</span><input class="input" value="${value}" spellcheck="false"></label>`,
    buttons: [
      { label: "Cancel", value: null },
      { label: ok, cls: "go", submit: true, value: (n) => n.querySelector("input").value.trim() },
    ],
  });
}

/**
 * A popup list under `anchor`. Items are {label, run, danger}, or {sep: true} for a divider.
 * `start` opens it rightwards from the anchor, as a context menu does.
 */
export function popup(anchor, items, { start = false, cls = "" } = {}) {
  document.querySelectorAll(".pop").forEach((m) => dismiss(m));
  // an item with `checked` is a tick box that keeps the menu open, so several can be changed
  const tick = (on) => icon(on ? "check" : "square", "pop-tick");
  const menu = el(html`<div class="menu pop open ${cls}" role="menu">${items.map((it, i) => it.sep ? html`<hr>` : it.checked != null
    ? html`<button role="menuitemcheckbox" aria-checked="${!!it.checked}" data-i="${i}">${tick(it.checked)}${it.label}</button>`
    : html`<button role="menuitem" data-i="${i}" style="${it.danger ? "color:var(--red)" : ""}">${it.label}</button>`)}</div>`);
  document.body.appendChild(menu);
  const r = anchor.getBoundingClientRect();
  const above = r.bottom + 4 + menu.offsetHeight > innerHeight;
  const left = Math.max(8, Math.min(innerWidth - menu.offsetWidth - 8, start ? r.left : r.right - menu.offsetWidth));
  menu.style.top = (above ? Math.max(8, r.top - menu.offsetHeight - 4) : r.bottom + 4) + "px";
  menu.style.left = left + "px";
  // grows out of the button that opened it
  menu.style.transformOrigin = `${r.left + r.width / 2 - left}px ${above ? "100%" : "0%"}`;
  const close = (e) => {
    if (e && e.type === "pointerdown" && menu.contains(e.target)) return;
    if (e && e.type === "keydown" && e.key !== "Escape") return;
    dismiss(menu, [{ opacity: 1, scale: 1 }, { opacity: 0, scale: 0.95 }]);
    document.removeEventListener("pointerdown", close, true);
    document.removeEventListener("keydown", close, true);
    window.removeEventListener("hashchange", close);
  };
  menu.onclick = (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    const it = items[+b.dataset.i];
    if (it.checked != null) {
      it.checked = !it.checked;
      b.setAttribute("aria-checked", String(it.checked));
      b.querySelector(".pop-tick").replaceWith(el(String(tick(it.checked))));
      it.run(it.checked);
      return;
    }
    close();
    it.run();
  };
  setTimeout(() => {
    document.addEventListener("pointerdown", close, true);
    document.addEventListener("keydown", close, true);
    window.addEventListener("hashchange", close);
  });
}

/* ---------- generated art ---------- */

function rng(seed) {
  let h = 0;
  for (const ch of seed) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return () => (h = (h * 1664525 + 1013904223) >>> 0) / 4294967296;
}
const shades = (r, g, b) => [[r, g, b], [r - 14, g - 14, b - 10], [r + 14, g + 16, b + 10]];
const PALETTES = {
  grass: { top: shades(98, 168, 62), body: shades(134, 96, 67), depth: 4 },
  sand: { top: shades(226, 212, 160), body: shades(218, 204, 152), depth: 0 },
  nether: { top: shades(120, 44, 44), body: shades(110, 40, 42), depth: 0 },
  stone: { top: shades(128, 128, 130), body: shades(118, 118, 121), depth: 0 },
  snow: { top: shades(236, 242, 246), body: shades(134, 96, 67), depth: 4 },
  end: { top: shades(220, 223, 160), body: shades(212, 216, 152), depth: 0 },
  ocean: { top: shades(60, 110, 210), body: shades(42, 84, 176), depth: 5 },
  wood: { top: shades(176, 140, 86), body: shades(112, 86, 52), depth: 3 },
  cherry: { top: shades(232, 160, 188), body: shades(134, 96, 67), depth: 4 },
  mushroom: { top: shades(122, 108, 122), body: shades(134, 96, 67), depth: 4 },
  lava: { top: shades(226, 110, 28), body: shades(206, 82, 18), depth: 0 },
  deepslate: { top: shades(78, 78, 84), body: shades(68, 68, 74), depth: 0 },
  gold: { top: shades(236, 196, 66), body: shades(224, 180, 52), depth: 0 },
  emerald: { top: shades(52, 188, 108), body: shades(40, 168, 92), depth: 0 },
  diamond: { top: shades(98, 208, 206), body: shades(80, 190, 190), depth: 0 },
};
export const ICONS = [...Object.keys(PALETTES), ...Object.keys(GLYPHS).map((n) => `i-${n}`)];

/* ---------- pictures chosen for a server: a file, or the server's own icon ---------- */

const custom = new Map();

function drawPicture(c, bitmap) {
  c.width = c.height = 64;
  const x = c.getContext("2d");
  const side = Math.min(bitmap.width, bitmap.height);
  x.clearRect(0, 0, 64, 64);
  x.drawImage(bitmap, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, 64, 64);
}

async function decodePicture(url) {
  const frames = [];
  if (url.startsWith("data:image/gif") && "ImageDecoder" in window) {
    try {
      const decoder = new ImageDecoder({ data: await (await fetch(url)).arrayBuffer(), type: "image/gif" });
      await decoder.tracks.ready;
      for (let i = 0; i < decoder.tracks.selectedTrack.frameCount; i++) {
        const { image } = await decoder.decode({ frameIndex: i });
        frames.push({ bitmap: await createImageBitmap(image), delay: Math.max(40, (image.duration || 100000) / 1000) });
        image.close();
      }
      if (frames.length) return frames;
    } catch {
      // falls back to the first frame below
    }
  }
  const img = new Image();
  img.src = url;
  await img.decode();
  return [{ bitmap: await createImageBitmap(img), delay: 0 }];
}

function canvasesOf(key) {
  const [sid, icon] = key.split(":");
  return [...document.querySelectorAll("canvas[data-sid]")].filter((c) => c.dataset.sid === sid && c.dataset.icon === icon && c.isConnected);
}

function animate(key, entry) {
  if (entry.frames.length < 2 || entry.timer) return;
  const step = () => {
    const live = canvasesOf(key);
    if (!live.length) { entry.timer = 0; return; }
    entry.at = (entry.at + 1) % entry.frames.length;
    live.forEach((c) => drawPicture(c, entry.frames[entry.at].bitmap));
    entry.timer = setTimeout(step, entry.frames[entry.at].delay);
  };
  entry.timer = setTimeout(step, entry.frames[entry.at].delay);
}

function paintCustom(c) {
  const key = `${c.dataset.sid}:${c.dataset.icon}`;
  let entry = custom.get(key);
  if (!entry) {
    entry = { frames: null, at: 0, timer: 0 };
    custom.set(key, entry);
    invoke("server_icon", { id: c.dataset.sid })
      .then((url) => (url ? decodePicture(url) : null))
      .then((frames) => {
        entry.frames = frames || [];
        canvasesOf(key).forEach((x) => (entry.frames.length ? drawPicture(x, entry.frames[0].bitmap) : paintBuiltin(x, "grass")));
        animate(key, entry);
      })
      .catch(() => { entry.frames = []; canvasesOf(key).forEach((x) => paintBuiltin(x, "grass")); });
  }
  if (!entry.frames?.length) return paintBuiltin(c, "grass");
  drawPicture(c, entry.frames[entry.at].bitmap);
  animate(key, entry);
}

/** Forgets what was loaded for a server, after its picture changed. */
export function refreshIcon(sid) {
  for (const [key, entry] of custom) if (key.startsWith(`${sid}:`)) { clearTimeout(entry.timer); custom.delete(key); }
  paint();
}

/** Asks for a picture and returns it as a data URL of a PNG, or of the GIF itself. Null when cancelled. */
export function pickPicture() {
  return new Promise((resolve) => {
    const input = Object.assign(document.createElement("input"), { type: "file", accept: "image/*,.ico,.tga,.tif,.tiff,.qoi,.pnm,.ppm,.dds,.hdr" });
    const url = (blob) => new Promise((done, fail) => { const r = new FileReader(); r.onload = () => done(r.result); r.onerror = fail; r.readAsDataURL(blob); });
    input.onchange = async () => {
      const file = input.files[0];
      if (!file) return resolve(null);
      if (file.size > 4 * 1024 * 1024) { toast("Pick a picture under 4 MB", true); return resolve(null); }
      try {
        if (file.type === "image/gif") return resolve({ data: await url(file), name: file.name });
        // anything the window can draw is squared up here, the rest is converted by the service
        const bitmap = await createImageBitmap(file);
        const scaled = document.createElement("canvas");
        scaled.width = scaled.height = 128;
        const side = Math.min(bitmap.width, bitmap.height);
        scaled.getContext("2d").drawImage(bitmap, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, 128, 128);
        resolve({ data: scaled.toDataURL("image/png"), name: file.name });
      } catch {
        try {
          resolve({ data: "data:image/png;base64," + (await invoke("icon_convert", { data: await url(file) })), name: file.name });
        } catch (e) {
          toast(String(e?.message ?? e), true);
          resolve(null);
        }
      }
    };
    input.oncancel = () => resolve(null);
    input.click();
  });
}

const BASIC = ["grass", "sand", "nether", "stone", "snow", "end", "ocean", "wood"];
let pickers = 0;

const iconChoice = (name, selected, cls = "") => {
  const label = name.replace(/^i-|-2$/g, "").replaceAll("-", " ");
  return html`<button type="button" class="${cls}" data-act="icon" data-icon-name="${name}" aria-pressed="${name === selected}" aria-label="${label}" data-tip="${label}"><canvas data-icon="${name}"></canvas></button>`;
};

/**
 * A few icons to choose from, with the rest in a popup. Picking `file` or `server` is handled by the page.
 */
export function iconPicker(selected, { sid = "", server = true, fileName = "" } = {}) {
  const extra = (name, label, glyph) => html`<button type="button" data-act="icon" data-icon-name="${name}" aria-pressed="${selected === name}" aria-label="${label}" data-tip="${label}">${sid && selected === name ? html`<canvas data-icon="${name}" data-sid="${sid}"></canvas>` : html`<span class="blank">${icon(glyph)}</span>`}</button>`;
  const id = `all-icons-${++pickers}`;
  const more = ICONS.includes(selected) && !BASIC.includes(selected);
  return html`<div class="iconpick">${BASIC.map((i) => iconChoice(i, selected))}${iconChoice(more ? selected : "cherry", selected, more ? "ip-current" : "ip-current ip-none")}
    <i class="sep" aria-hidden="true"></i>${extra("file", fileName ? `Local file: ${fileName}` : "Local file", "upload")}${server ? extra("server", "Minecraft server icon (server-icon.png)", "image") : ""}
    <button type="button" class="btn ip-all" popovertarget="${id}" style="anchor-name: --${id}">All icons</button>
    <div class="allicons" id="${id}" popover role="dialog" aria-label="All icons" style="position-anchor: --${id}">${ICONS.map((i) => iconChoice(i, selected))}</div></div>`;
}

// an icon picked in the popup also takes the spare place in the row, so the choice stays in sight
document.addEventListener("click", (e) => {
  const picked = e.target.closest(".allicons [data-icon-name]");
  if (!picked) return;
  const name = picked.dataset.iconName;
  const spare = picked.closest(".iconpick").querySelector(".ip-current");
  const basic = BASIC.includes(name);
  spare.classList.toggle("ip-none", basic);
  if (basic) return;
  spare.dataset.iconName = name;
  spare.setAttribute("aria-pressed", "true");
  spare.setAttribute("aria-label", picked.getAttribute("aria-label"));
  spare.dataset.tip = picked.dataset.tip;
  spare.firstElementChild.dataset.icon = name;
  paint(spare);
});

const pictures = new Map();

/** A Lucide glyph in white on a flat tile. */
function paintGlyph(c, name) {
  const [hue, body] = GLYPHS[name];
  let img = pictures.get(name);
  if (!img) {
    img = new Image();
    img.src = "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`);
    pictures.set(name, img);
  }
  const draw = () => {
    // the canvas may have been given another picture while this one loaded
    if (c.dataset.icon !== `i-${name}`) return;
    c.width = c.height = 128;
    const x = c.getContext("2d");
    x.fillStyle = `oklch(0.52 0.11 ${hue})`;
    x.fillRect(0, 0, 128, 128);
    x.drawImage(img, 24, 24, 80, 80);
  };
  if (img.complete) draw();
  else img.addEventListener("load", draw, { once: true });
}

function paintBuiltin(c, name) {
  if (name.startsWith("i-") && Object.hasOwn(GLYPHS, name.slice(2))) return paintGlyph(c, name.slice(2));
  const p = PALETTES[name] || PALETTES.grass;
  const r = rng(name);
  c.width = c.height = 16;
  const x = c.getContext("2d");
  for (let j = 0; j < 16; j++)
    for (let i = 0; i < 16; i++) {
      const set = j < p.depth + (i % 3 === 0 ? 1 : 0) ? p.top : p.body;
      x.fillStyle = `rgb(${set[Math.floor(r() * set.length)]})`;
      x.fillRect(i, j, 1, 1);
    }
}

export function paint(root = document) {
  root.querySelectorAll("canvas[data-icon]").forEach((c) => {
    if ((c.dataset.icon === "file" || c.dataset.icon === "server") && c.dataset.sid) return paintCustom(c);
    return paintBuiltin(c, c.dataset.icon);
  });
  root.querySelectorAll("canvas[data-head]").forEach(paintHead);
}

const skins = new Map();

/** The face and hat layer of a skin, 8 pixels square. */
function drawFace(c, img) {
  const x = c.getContext("2d");
  x.clearRect(0, 0, 8, 8);
  x.drawImage(img, 8, 8, 8, 8, 0, 0, 8, 8);
  x.drawImage(img, 40, 8, 8, 8, 0, 0, 8, 8);
}

// a long player list would otherwise ask Mojang for every skin at once, and be turned away
const skinQueue = [];
let skinsLoading = 0, skinsPausedUntil = 0;

function loadSkin(name) {
  skins.set(name, null);
  skinQueue.push(name);
  pumpSkins();
}

function pumpSkins() {
  while (skinsLoading < 4 && skinQueue.length && Date.now() >= skinsPausedUntil) {
    const name = skinQueue.shift();
    skinsLoading++;
    invoke("player_skin", { name }).then((url) => {
      if (!url) return;
      const img = new Image();
      img.onload = () => {
        skins.set(name, img);
        document.querySelectorAll("canvas[data-head]").forEach((c) => c.dataset.head === name && drawFace(c, img));
      };
      img.src = url;
    }).catch((e) => {
      if (/429|too many/i.test(String(e)) && Date.now() >= skinsPausedUntil) {
        skinsPausedUntil = Date.now() + 60000;
        setTimeout(pumpSkins, 60000);
      }
      setTimeout(() => skins.delete(name), 60000);
    }).finally(() => { skinsLoading--; pumpSkins(); });
  }
}

function paintHead(c) {
  const name = c.dataset.head;
  c.width = c.height = 8;
  if (/^[A-Za-z0-9_]{1,16}$/.test(name) && !skins.has(name)) loadSkin(name);
  if (skins.get(name)) return drawFace(c, skins.get(name));
  placeholder(c);
}

/** Shown until the skin arrives, and for names without an account. */
function placeholder(c) {
  const x = c.getContext("2d");
  x.fillStyle = "#b58d6e";
  x.fillRect(0, 0, 8, 8);
  x.fillStyle = "#3d2c1d";
  x.fillRect(0, 0, 8, 2);
  x.fillRect(0, 2, 1, 1);
  x.fillRect(7, 2, 1, 1);
  x.fillStyle = "#fff";
  x.fillRect(1, 4, 2, 1);
  x.fillRect(5, 4, 2, 1);
  x.fillStyle = "#4a3a8c";
  x.fillRect(2, 4, 1, 1);
  x.fillRect(5, 4, 1, 1);
  x.fillStyle = "#6a4030";
  x.fillRect(3, 5, 2, 1);
  x.fillRect(2, 6, 4, 1);
}

/* ---------- live feeds (console and metrics history) ---------- */

const feeds = new Map();
const CONSOLE_LIMIT = 3000;
const HISTORY_LIMIT = 600;

export async function feed(id) {
  let f = feeds.get(id);
  if (!f) {
    f = { console: [], history: [], ready: null };
    feeds.set(id, f);
    f.ready = invoke("feed", { id }).then((got) => {
      // events may have arrived while the request was in flight
      const last = got.console.at(-1)?.seq ?? 0;
      f.console = got.console.concat(f.console.filter((l) => l.seq > last));
      const t = got.history.at(-1)?.t ?? 0;
      f.history = got.history.concat(f.history.filter((s) => s.t > t));
    }).catch((e) => { feeds.delete(id); throw e; });
  }
  await f.ready;
  return f;
}
export const peek = (id) => feeds.get(id);
export function pushLine(id, line) {
  const f = feeds.get(id);
  if (!f) return;
  f.console.push(line);
  if (f.console.length > CONSOLE_LIMIT) f.console.splice(0, f.console.length - CONSOLE_LIMIT);
}
export function pushSample(id, sample) {
  const f = feeds.get(id);
  if (!f) return;
  f.history.push(sample);
  if (f.history.length > HISTORY_LIMIT) f.history.shift();
}
export const dropFeed = (id) => feeds.delete(id);
/** A stopped server has no history any more. */
export function resetHistory() {
  for (const s of state.servers) if (s.status === "stopped") { const f = feeds.get(s.id); if (f) f.history = []; }
}

/* ---------- server actions shared between pages ---------- */

export async function acceptEula(s) {
  const ok = await modal({
    title: "Minecraft EULA",
    body: html`<p>Mojang requires you to agree to the <a class="link" data-url="${EULA_URL}">Minecraft End User Licence Agreement</a> before <b>${s.name}</b> can run.</p>`,
    setup: (n) => actionsForLinks(n),
    buttons: [{ label: "Cancel", value: false }, { label: "I agree", cls: "go", value: true }],
  });
  return ok ? attempt(() => invoke("accept_eula", { id: s.id })) : false;
}

/** The small part of Markdown that release notes use. Anything else shows as plain text. */
export function markdown(text) {
  const inline = (s) => s.split(/(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\(https:\/\/[^)\s]+\))/).map((p, i) => {
    if (!(i % 2)) return p;
    if (p[0] === "`") return html`<code>${p.slice(1, -1)}</code>`;
    if (p[0] === "*") return html`<b>${p.slice(2, -2)}</b>`;
    const [, label, url] = p.match(/^\[(.+)\]\((.+)\)$/);
    return html`<a class="link" href="${url}" data-url="${url}">${label}</a>`;
  });
  const blocks = [];
  let open = null;
  for (const line of text.split(/\r?\n/)) {
    const t = line.trim();
    const head = t.match(/^#{1,6}\s+(.*)/), item = t.match(/^[-*]\s+(.*)/);
    if (!t) open = null;
    else if (head) { blocks.push({ tag: "h4", text: head[1] }); open = null; }
    else if (item) blocks.push((open = { tag: "li", text: item[1] }));
    // a wrapped line carries on the paragraph or list item above it
    else if (open) open.text += ` ${t}`;
    else blocks.push((open = { tag: "p", text: t }));
  }
  const out = [];
  for (let i = 0; i < blocks.length; i++) {
    const { tag, text: body } = blocks[i];
    if (tag === "h4") out.push(html`<h4>${inline(body)}</h4>`);
    else if (tag === "p") out.push(html`<p>${inline(body)}</p>`);
    else {
      const items = [html`<li>${inline(body)}</li>`];
      while (blocks[i + 1]?.tag === "li") items.push(html`<li>${inline(blocks[++i].text)}</li>`);
      out.push(html`<ul>${items}</ul>`);
    }
  }
  return out;
}

export const releaseNotes = (u) => html`<div class="notes selectable" tabindex="0">${markdown(u.notes || "No notes were published for this release.")}</div>`;

export const installUpdate = (version) => {
  toast(`Downloading Adit ${version}...`);
  return attempt(() => invoke("update_install", { version }));
};

let offering = false;
/** Shows a newer version and what changed in it, in the middle of the window. */
export async function offerUpdate(u = state.update, onAccept = installUpdate) {
  if (!u?.newer || offering) return;
  offering = true;
  const install = await modal({
    title: `Adit ${u.latest} is available`,
    body: html`${releaseNotes(u)}<small class="muted">Installing stops your servers cleanly first, which disconnects players.</small>`,
    setup: (n) => {
      n.querySelector(".modal").classList.add("wide");
      actionsForLinks(n);
      // this opens by itself, so a stray Enter must not install anything
      queueMicrotask(() => n.querySelector(".foot button").focus());
    },
    buttons: [{ label: "Later", value: false }, { label: "Install and restart", cls: "go", value: true }],
  });
  offering = false;
  if (install) await onAccept(u.latest);
}

export function actionsForLinks(node) {
  node.addEventListener("click", (e) => {
    const a = e.target.closest("[data-url]");
    if (a) {
      e.preventDefault();
      openUrl(a.dataset.url);
    }
  });
}

export async function power(id, what) {
  const s = server(id);
  if (!s) return;
  if (what === "start") {
    if (!s.command && !s.eula && !(await acceptEula(s))) return;
    const free = s.command ? 0 : await invoke("free_memory").catch(() => 0);
    if (free && free < s.memoryMb && !(await confirm("Not much memory free", `${s.name} is set to use ${gb(s.memoryMb)} GB, but only ${gb(free)} GB is free. Close some programs, or start it anyway.`, "Start anyway"))) return;
    return attempt(() => invoke("start_server", { id }));
  }
  if (what === "kill") {
    if (!(await confirm("Force kill server", "Unsaved world changes will be lost.", "Kill", true))) return;
    return attempt(() => invoke("kill_server", { id }));
  }
  if (state.settings.confirmStop || s.players.length) {
    const who = s.players.length ? `${s.players.length} player${s.players.length > 1 ? "s are" : " is"} online and will be disconnected.` : server(id).command ? "Its stop command runs first." : "The world will be saved first.";
    if (!(await confirm(what === "stop" ? "Stop server" : "Restart server", who, what === "stop" ? "Stop" : "Restart"))) return;
  }
  return attempt(() => invoke(what === "stop" ? "stop_server" : "restart_server", { id }));
}

/** The address to hand to someone else: your domain, then the tunnel, then this computer's. */
export function shareAddress(s) {
  const domain = s.public?.domain && s.public.detected && !s.public.stale ? s.public.domain : "";
  return domain || s.publicAddress || `${state.system.lanIp || "localhost"}:${s.port}`;
}

export async function duplicateServer(id) {
  const name = await ask("Duplicate server", "Name for the copy", `${server(id).name.slice(0, 33)} (copy)`, "Duplicate");
  if (!name) return;
  await attempt(async () => {
    const copy = await invoke("duplicate_server", { id, name });
    location.hash = `#/server/${copy}/overview`;
  }, "Server duplicated");
}

/** Asks for the server's name, then removes it. `before` runs once it is certain. */
/** Removing a custom server deletes nothing, so it is only a yes or no. */
export const removeCustomDialog = (s) => confirm("Remove from Adit", `Take ${s.name} out of Adit? Your files and backups are not deleted.`, "Remove", true);

export const restartDialog = () => modal({
  title: "Restart to finish updating?",
  body: html`<p>An older Adit is still running in the background. Restarting it stops your running servers.</p>`,
  buttons: [{ label: "Restart", cls: "danger", value: true }, { label: "Later", value: false }],
});

/** The strip along the top while an older service is still running servers. */
export const outdatedStrip = () => html`${icon("alert")}<span>An older Adit is still running your servers. It updates once they stop.</span><button class="btn sm">Restart now</button><button class="btn sm icon" data-close aria-label="Dismiss" data-tip="Dismiss">${icon("x")}</button>`;

export const softwareUpdateBanner = (label, stopped) => html`<div class="banner" data-mk="banner-software"><div class="grow"><b>${label} has an update</b>${stopped ? "Your server is backed up first." : "Stop the server to install it."}</div>
  ${stopped ? html`<button class="btn sm go" data-act="updateSoftware">Update</button>` : ""}
  <button class="btn sm" data-act="skipSoftware">Skip</button></div>`;

/** A mod others ask for that is not there, or is turned off. `blocked` while it cannot be changed. */
export const missingBanner = (m, blocked) => html`<div class="banner" data-mk="missing-${m.projectId}"><div class="grow"><b>${m.title} is ${m.disabledFile ? "turned off" : "missing"}</b>${m.unsure ? `Adit can't tell if your server needs it for ${m.neededBy.join(", ")}.` : `${m.neededBy.join(", ")} may not load without it.`}</div>
  <button class="btn sm go" data-act="need" data-project="${m.projectId}" data-title="${m.title}" data-file="${m.disabledFile || ""}" ${blocked ? "disabled" : ""}>${m.disabledFile ? "Turn on" : "Install"}</button>
  ${m.unsure ? html`<button class="btn sm" data-act="notNeeded" data-project="${m.projectId}" data-tip="It may only be needed on players' computers">Dismiss</button>` : ""}</div>`;

/** Picks the playit program to run with a custom server. Choosing one means wanting it run. */
export async function pickPlayit(id) {
  const path = await dialog.open({ title: "Choose the playit program", filters: [{ name: "Programs", extensions: ["exe"] }] });
  if (path) await attempt(() => invoke("update_server", { id, patch: { playitPath: path, runPlayit: true } }), "Saved");
}

export async function removeServer(id, before) {
  const s = server(id);
  // nothing of a custom server's is ever deleted, so there is nothing to choose or to type
  const choice = s.unmanaged
    ? (await removeCustomDialog(s)) && { deleteFiles: false }
    : await modal({
    title: `Remove ${s.name}`,
    body: html`<p>Type the server name to confirm.</p><input class="input" name="n" autocomplete="off" aria-label="Server name">
      <label class="check" style="margin-top:12px"><input type="checkbox" name="files" ${s.imported && !s.origin ? "" : "checked"}><span><b>Also delete files and backups</b><small>${s.origin ? "Adit's copy goes to the Recycle Bin. The original folder stays." : "They are moved to the Recycle Bin."}</small></span></label>`,
    buttons: [{ label: "Cancel", value: null }, { label: "Remove", cls: "danger", submit: true, value: (n) => {
      if (n.querySelector("[name=n]").value.trim() !== s.name) { toast("The name does not match", true); return undefined; }
      return { deleteFiles: n.querySelector("[name=files]").checked };
    } }],
  });
  if (!choice) return;
  before?.();
  if (await attempt(() => invoke("delete_server", { id, deleteFiles: choice.deleteFiles }), "Server removed") && location.hash.startsWith(`#/server/${id}`)) location.hash = "#/";
}

/** `small` is for lists of servers, where the same symbol on every row would only repeat itself. */
export function powerButtons(s, small = false) {
  const sm = small ? "sm" : "";
  const ic = (name) => (small ? "" : icon(name));
  const busy = !!s.task || !s.installed;
  if (s.status === "stopped")
    return s.sleeping
      ? html`<button class="btn go ${sm}" data-mk="start-${s.id}" data-act="start" data-id="${s.id}" ${busy ? "disabled" : ""} data-tip="Starts it now instead of when someone joins">${ic("play")}Wake</button>`
      : html`<button class="btn go ${sm}" data-mk="start-${s.id}" data-act="start" data-id="${s.id}" ${busy ? "disabled" : ""} data-tip="Start server">${ic("play")}Start</button>`;
  if (s.status === "running")
    return html`<button class="btn ${sm}" data-mk="restart-${s.id}" data-act="restart" data-id="${s.id}" data-tip="Stops it, then starts it again">${ic("redo")}Restart</button>
      <button class="btn stop ${sm}" data-mk="stop-${s.id}" data-act="stop" data-id="${s.id}" data-tip="${s.command ? "Shuts the server down" : "Saves the world and shuts down"}">${ic("stop")}Stop</button>`;
  return html`${s.status === "starting" ? html`<button class="btn stop ${sm}" data-mk="stop-${s.id}" data-act="stop" data-id="${s.id}">${ic("stop")}Stop</button>` : ""}
    <button class="btn ${sm}" data-mk="kill-${s.id}" data-act="kill" data-id="${s.id}" data-tip="Ends the process without saving">Force kill</button>`;
}
export const powerActions = {
  start: (t) => power(t.dataset.id, "start"),
  stop: (t) => power(t.dataset.id, "stop"),
  restart: (t) => power(t.dataset.id, "restart"),
  kill: (t) => power(t.dataset.id, "kill"),
};

/** Text where anything in backticks is a command that a click copies. */
export const coded = (text) => text.split("`").map((p, i) => (i % 2 ? html`<button type="button" class="copyable">${p}</button>` : p));
document.addEventListener("click", (e) => {
  const code = e.target.closest("button.copyable");
  if (code) copy(code.textContent);
});

/** Progress, errors and install problems for one server. */
export function banners(s) {
  const out = [];
  if (s.task) {
    const p = s.task.progress;
    out.push(html`<div class="banner progress" data-mk="banner-task"><div class="grow"><b>${s.task.label}${p != null ? ` ${Math.round(p * 100)}%` : ""}</b>
      <div class="track ${p == null ? "indet" : ""}" role="progressbar" aria-label="${s.task.label}" aria-valuemin="0" aria-valuemax="100" ${p != null ? html`aria-valuenow="${Math.round(p * 100)}"` : ""}><i style="--p:${p != null ? p : 0.35}"></i></div></div></div>`);
  }
  if (s.problem) {
    const label = fixLabel(s.problem.fix);
    out.push(html`<div class="banner error" data-mk="banner-problem" role="alert"><div class="grow selectable"><b>${s.problem.title}</b>${coded(s.problem.detail)}</div>
      ${label ? html`<button class="btn sm go" data-act="fix" data-id="${s.id}">${label}</button>` : ""}
      <button class="btn sm" data-act="dismiss" data-id="${s.id}">Dismiss</button></div>`);
  } else if (s.error)
    out.push(html`<div class="banner error" data-mk="banner-error" role="alert"><div class="grow selectable">${s.error}</div>
      ${s.installed ? html`<button class="btn sm" data-act="dismiss" data-id="${s.id}">Dismiss</button>` : ""}</div>`);
  if (s.sleeping)
    out.push(sleepBanner(s.id));
  if (!s.installed && !s.task)
    out.push(html`<div class="banner" data-mk="banner-install"><div class="grow"><b>Not installed yet</b>The download did not finish.</div>
      <button class="btn sm go" data-act="retry" data-id="${s.id}">Try again</button></div>`);
  return out;
}
/** Shown while a server sleeps. Shared with the developer page. */
export function sleepBanner(id) {
  return html`<div class="banner" data-mk="banner-sleep"><div class="grow"><b>Sleeping</b>Nobody was online, so Adit stopped it to save memory. It starts when someone joins, which takes about a minute.</div>
    <button class="btn sm" data-act="start" data-id="${id}">${icon("play")}Wake now</button>
    <button class="btn sm" data-act="sleepOff" data-id="${id}" data-tip="Stops listening for players. The server stays stopped.">Stay stopped</button></div>`;
}

/** What the button for a problem's fix says, or nothing when it has none. */
export function fixLabel(fix) {
  switch (fix?.kind) {
    case "memory": return `Use ${gb(fix.mb)} GB and start`;
    case "java": return `Use Java ${fix.major} and start`;
    case "port": return `Use port ${fix.port} and start`;
    case "install": return "Install and start";
    case "disable": return "Turn the mod off and start";
    case "eula": return "Accept the EULA and start";
    case "backups": return "Show backups";
    case "script": return `Open ${fix.file}`;
    default: return "";
  }
}

/** A file the Files page should open when it is next shown, or at once if it is showing. */
export const wanted = { file: null };

export async function applyFix(id) {
  const s = server(id);
  if (!s?.problem?.fix) return;
  if (s.problem.fix.kind === "script") {
    wanted.file = { id, path: s.problem.fix.file };
    if (location.hash === `#/server/${id}/files`) window.dispatchEvent(new CustomEvent("adit:file"));
    else location.hash = `#/server/${id}/files`;
    return;
  }
  if (s.problem.fix.kind === "backups") {
    location.hash = `#/server/${id}/backups`;
    return;
  }
  const running = s.status !== "stopped";
  await attempt(async () => {
    await invoke("apply_fix", { id });
    if (running) toast("Installed. Restart the server to load it.");
    // the button said so, and the new state may not have arrived yet to say it is accepted
    else if (s.problem.fix.kind === "eula") await invoke("start_server", { id });
    else await power(id, "start");
  });
}

export const bannerActions = {
  fix: (t) => applyFix(t.dataset.id),
  dismiss: (t) => attempt(() => invoke("dismiss_error", { id: t.dataset.id })),
  retry: (t) => attempt(() => invoke("retry_install", { id: t.dataset.id })),
  start: (t) => power(t.dataset.id, "start"),
  sleepOff: (t) => attempt(() => invoke("stop_server", { id: t.dataset.id }), "It stays stopped until you start it"),
};
