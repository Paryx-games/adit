// Shared form controls. The browser's own dropdowns, number boxes and time boxes look different on
// every system, so each is drawn by Adit instead. The native element stays in the page, hidden, and
// is still the source of truth: its name, value, validity and change events work exactly as before,
// so a page never has to know a custom control stands in front of it.

import { html, el, icon, glyph } from "./core.js";
import { dismiss, still, crossIcon } from "./motion.js";

const PROPS = Symbol("ui");
const nativeValue = {
  select: Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value"),
  input: Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value"),
};
const say = (node, type) => node.dispatchEvent(new Event(type, { bubbles: true }));
const pad = (n) => String(n).padStart(2, "0");
// writing the same text again would count as a change to the page and wake the watcher for nothing
const setText = (node, text) => { if (node.textContent !== text) node.textContent = text; };

/** Copies what decides a control's size and place in a row, so the custom one fits where the native one was. */
function look(native, ctl) {
  ctl.classList.add(...[...native.classList].filter((c) => c !== "ui-native"));
  if (native.getAttribute("style")) ctl.setAttribute("style", native.getAttribute("style"));
  if (native.getAttribute("aria-label")) ctl.setAttribute("aria-label", native.getAttribute("aria-label"));
  else if (native.labels?.[0]) ctl.setAttribute("aria-label", native.labels[0].querySelector("span")?.textContent.trim() || "");
}

/** Hides a native control without taking it out of forms, validation or the tab order's reach. */
function park(native) {
  native.setAttribute("data-ui", "");
  native.tabIndex = -1;
  native.setAttribute("aria-hidden", "true");
}

/** Makes a script setting `.value` on the native element show up in the custom one. */
function watchValue(native, refresh) {
  const d = native instanceof HTMLSelectElement ? nativeValue.select : nativeValue.input;
  Object.defineProperty(native, "value", {
    configurable: true,
    get() { return d.get.call(this); },
    set(v) { d.set.call(this, v); refresh(); },
  });
}

/* ---------- the list a dropdown or a time picker opens ---------- */

let open = null;

function closeOpen(animate = true) {
  if (!open) return;
  const { layer, cleanup, ctl } = open;
  open = null;
  cleanup();
  ctl?.setAttribute("aria-expanded", "false");
  if (animate && !still()) dismiss(layer, [{ opacity: 1, translate: "0 0", scale: 1 }, { opacity: 0, translate: "0 -4px", scale: 0.97 }]);
  else layer.remove();
}

/** Opens `layer` under `ctl`, flipping above it when there is no room, and closes it on any outside action. */
function openLayer(ctl, layer, { onKey } = {}) {
  closeOpen(false);
  document.body.appendChild(layer);
  const place = () => {
    const r = ctl.getBoundingClientRect();
    layer.style.minWidth = `${r.width}px`;
    const h = layer.offsetHeight;
    const above = r.bottom + 6 + h > innerHeight && r.top > h + 12;
    const left = Math.max(8, Math.min(innerWidth - layer.offsetWidth - 8, r.left));
    layer.style.left = `${left}px`;
    layer.style.top = `${above ? Math.max(8, r.top - h - 6) : r.bottom + 6}px`;
    layer.style.transformOrigin = `${r.left + r.width / 2 - left}px ${above ? "100%" : "0%"}`;
    layer.classList.toggle("above", above);
  };
  place();
  const outside = (e) => { if (!layer.contains(e.target) && !ctl.contains(e.target)) closeOpen(); };
  const key = (e) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeOpen(); ctl.focus(); return; }
    onKey?.(e);
  };
  const away = () => closeOpen(false);
  document.addEventListener("pointerdown", outside, true);
  document.addEventListener("keydown", key, true);
  window.addEventListener("resize", away);
  window.addEventListener("hashchange", away);
  // a page scrolling underneath would leave the list floating, but scrolling inside the list is fine
  const scroll = (e) => { if (!layer.contains(e.target)) closeOpen(false); };
  document.addEventListener("scroll", scroll, true);
  open = {
    layer, ctl,
    cleanup() {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("keydown", key, true);
      window.removeEventListener("resize", away);
      window.removeEventListener("hashchange", away);
      document.removeEventListener("scroll", scroll, true);
    },
  };
  ctl.setAttribute("aria-expanded", "true");
}

/* ---------- dropdown ---------- */

/** The picture an option asks for: a Lucide glyph, or one of the app's own symbols. */
const art = (o) => (o?.dataset.glyph ? glyph(o.dataset.glyph) : o?.dataset.icon ? icon(o.dataset.icon) : "");

/** Replaces a <select>. Arrow keys, Home, End, Enter, Escape and typing the first letters all work. */
export function dropdown(select) {
  if (select[PROPS]) return select[PROPS].refresh();
  const ctl = el(html`<button type="button" class="input ui-ctl ui-select" data-persist role="combobox" aria-haspopup="listbox" aria-expanded="false"><span class="ui-art" hidden></span><span class="ui-label"></span>${icon("chev-d", "ui-caret")}</button>`);
  ctl._for = select;
  look(select, ctl);
  park(select);
  select.after(ctl);

  const options = () => [...select.querySelectorAll("option")];
  const refresh = () => {
    const chosen = select.selectedOptions?.[0];
    setText(ctl.querySelector(".ui-label"), chosen?.textContent.trim() || "");
    const slot = ctl.querySelector(".ui-art");
    const key = chosen?.dataset.glyph || chosen?.dataset.icon || "";
    if ((slot.dataset.k || "") !== key) {
      const swapped = !!slot.dataset.k;
      slot.dataset.k = key;
      slot.hidden = !key;
      slot.innerHTML = String(art(chosen));
      if (swapped) crossIcon(slot.firstElementChild);
    }
    ctl.classList.toggle("empty", !chosen);
    ctl.disabled = select.disabled;
    ctl.hidden = select.hidden;
  };
  select[PROPS] = { refresh, ctl };
  watchValue(select, refresh);
  new MutationObserver(refresh).observe(select, { childList: true, subtree: true, attributes: true, attributeFilter: ["disabled", "selected", "hidden", "label"] });
  select.addEventListener("change", refresh);

  /** Picking with the pointer leaves the list open, so several can be tried. Enter closes it. */
  const choose = (opt, stay = false) => {
    if (!opt || opt.disabled) return;
    const changed = select.value !== opt.value;
    nativeValue.select.set.call(select, opt.value);
    refresh();
    if (stay && open?.ctl === ctl) open.layer?.querySelectorAll(".ui-option").forEach((r) => r.setAttribute("aria-selected", options()[+r.dataset.i]?.selected === true));
    else { closeOpen(); ctl.focus(); }
    if (changed) { say(select, "input"); say(select, "change"); }
  };

  function show() {
    if (ctl.disabled) return;
    const list = options();
    if (!list.length) return;
    const layer = el(html`<div class="ui-layer ui-list" role="listbox" tabindex="-1"></div>`);
    let active = Math.max(0, list.findIndex((o) => o.selected));
    const rows = [];
    const group = new Map();
    list.forEach((o, i) => {
      const g = o.parentElement instanceof HTMLOptGroupElement ? o.parentElement : null;
      if (g && !group.has(g)) {
        group.set(g, true);
        layer.appendChild(el(html`<div class="ui-group" role="presentation">${g.label}</div>`));
      }
      const row = el(html`<div class="ui-option" role="option" aria-selected="${o.selected}" aria-disabled="${o.disabled}" data-i="${i}"><span class="ui-check">${icon("check")}</span>${art(o)}<span>${o.textContent.trim()}</span></div>`);
      rows.push(row);
      layer.appendChild(row);
    });
    const mark = (n, scroll = true) => {
      active = Math.max(0, Math.min(rows.length - 1, n));
      rows.forEach((r, i) => r.classList.toggle("active", i === active));
      ctl.setAttribute("aria-activedescendant", "");
      if (scroll) rows[active].scrollIntoView({ block: "nearest" });
    };
    let typed = "", clear = 0;
    const next = (step) => {
      let n = active;
      do n += step; while (list[n] && list[n].disabled);
      if (list[n]) mark(n);
    };
    openLayer(ctl, layer, {
      onKey(e) {
        if (e.key === "ArrowDown") { e.preventDefault(); next(1); }
        else if (e.key === "ArrowUp") { e.preventDefault(); next(-1); }
        else if (e.key === "Home") { e.preventDefault(); mark(0); }
        else if (e.key === "End") { e.preventDefault(); mark(rows.length - 1); }
        else if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.stopPropagation(); choose(list[active]); }
        else if (e.key === "Tab") closeOpen();
        else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey) {
          typed += e.key.toLowerCase();
          clearTimeout(clear);
          clear = setTimeout(() => (typed = ""), 700);
          const hit = list.findIndex((o) => !o.disabled && o.textContent.trim().toLowerCase().startsWith(typed));
          if (hit >= 0) mark(hit);
        }
      },
    });
    layer.onpointermove = (e) => { const r = e.target.closest(".ui-option"); if (r) mark(+r.dataset.i, false); };
    layer.onclick = (e) => { const r = e.target.closest(".ui-option"); if (r) choose(list[+r.dataset.i], true); };
    mark(active);
    layer.style.maxHeight = `${Math.min(300, innerHeight - 24)}px`;
    if (!still()) layer.animate([{ opacity: 0, translate: "0 -4px", scale: 0.97 }, { opacity: 1, translate: "0 0", scale: 1 }], { duration: 140, easing: "cubic-bezier(.22, 1, .36, 1)" });
  }

  ctl.addEventListener("click", () => (open?.ctl === ctl ? closeOpen() : show()));
  ctl.addEventListener("keydown", (e) => {
    if (open?.ctl === ctl) return;
    if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) { e.preventDefault(); show(); }
  });
  // a label click should land on the visible control
  select.labels?.forEach((l) => l.addEventListener("click", (e) => { if (!ctl.contains(e.target)) { e.preventDefault(); ctl.focus(); } }));
  refresh();
}

/* ---------- number ---------- */

const decimals = (n) => (String(n).split(".")[1] || "").length;

/** Replaces <input type=number> with a box that has - and + buttons, held to repeat. */
export function stepper(input) {
  if (input[PROPS]) return input[PROPS].refresh();
  const ctl = el(html`<div class="input ui-ctl ui-num" data-persist><button type="button" class="ui-step" tabindex="-1" aria-label="Less" data-dir="-1">${icon("min")}</button><input type="text" inputmode="decimal" autocomplete="off" spellcheck="false"><button type="button" class="ui-step" tabindex="-1" aria-label="More" data-dir="1">${icon("plus")}</button></div>`);
  ctl._for = input;
  look(input, ctl);
  park(input);
  input.after(ctl);
  const field = ctl.querySelector("input");
  const [less, more] = ctl.querySelectorAll("button");
  const bound = (name, fallback) => (input.getAttribute(name) === null || input.getAttribute(name) === "" ? fallback : +input.getAttribute(name));
  const clamp = (n) => Math.min(bound("max", Infinity), Math.max(bound("min", -Infinity), n));
  const refresh = () => {
    if (document.activeElement !== field) field.value = input.value;
    if (field.placeholder !== (input.placeholder || "")) field.placeholder = input.placeholder || "";
    if (field.getAttribute("aria-label") !== ctl.getAttribute("aria-label")) field.setAttribute("aria-label", ctl.getAttribute("aria-label") || "");
    field.disabled = less.disabled = more.disabled = input.disabled;
    const n = parseFloat(input.value);
    less.disabled ||= Number.isFinite(n) && n <= bound("min", -Infinity);
    more.disabled ||= Number.isFinite(n) && n >= bound("max", Infinity);
  };
  input[PROPS] = { refresh, ctl };
  watchValue(input, refresh);
  new MutationObserver(refresh).observe(input, { attributes: true, attributeFilter: ["value", "min", "max", "disabled", "placeholder"] });

  const put = (n, tell = true) => {
    const step = bound("step", 1) || 1;
    const text = Number.isFinite(n) ? String(+n.toFixed(Math.max(decimals(step), decimals(n)))) : "";
    nativeValue.input.set.call(input, text);
    field.value = text;
    refresh();
    if (tell) { say(input, "input"); say(input, "change"); }
  };
  const by = (dir) => {
    const step = bound("step", 1) || 1;
    const now = parseFloat(field.value);
    const base = Number.isFinite(now) ? now : bound("min", 0);
    put(clamp(Number.isFinite(now) ? base + dir * step : base));
  };

  // typing is passed on as it goes, and tidied (limited to min and max) when the box is left
  field.addEventListener("input", (e) => {
    e.stopPropagation();
    const n = parseFloat(field.value.replace(",", "."));
    nativeValue.input.set.call(input, Number.isFinite(n) ? String(n) : "");
    refresh();
    say(input, "input");
  });
  field.addEventListener("change", (e) => e.stopPropagation());
  let atFocus = input.value;
  field.addEventListener("focus", () => { atFocus = input.value; });
  field.addEventListener("blur", () => {
    const n = parseFloat(field.value.replace(",", "."));
    put(Number.isFinite(n) ? clamp(n) : NaN, false);
    if (input.value !== atFocus) say(input, "change");
  });
  field.addEventListener("keydown", (e) => {
    if (e.key === "ArrowUp") { e.preventDefault(); by(1); }
    else if (e.key === "ArrowDown") { e.preventDefault(); by(-1); }
    else if (e.key === "Enter") field.blur();
  });
  field.addEventListener("wheel", (e) => { if (document.activeElement === field) { e.preventDefault(); by(e.deltaY < 0 ? 1 : -1); } }, { passive: false });

  let hold = 0, repeat = 0;
  const stop = () => { clearTimeout(hold); clearInterval(repeat); };
  ctl.addEventListener("pointerdown", (e) => {
    const b = e.target.closest(".ui-step");
    if (!b || b.disabled) return;
    e.preventDefault();
    const dir = +b.dataset.dir;
    by(dir);
    hold = setTimeout(() => { repeat = setInterval(() => by(dir), 70); }, 420);
  });
  ["pointerup", "pointerleave", "pointercancel"].forEach((t) => ctl.addEventListener(t, stop));
  input.labels?.forEach((l) => l.addEventListener("click", (e) => { if (!ctl.contains(e.target)) { e.preventDefault(); field.focus(); } }));
  refresh();
}

/* ---------- time ---------- */

/** Replaces <input type=time> with a button that opens an hour column and a minute column. */
export function timePicker(input) {
  if (input[PROPS]) return input[PROPS].refresh();
  const ctl = el(html`<button type="button" class="input ui-ctl ui-select ui-time" data-persist aria-haspopup="dialog" aria-expanded="false">${icon("clock", "ui-lead")}<span class="ui-label"></span>${icon("chev-d", "ui-caret")}</button>`);
  ctl._for = input;
  look(input, ctl);
  park(input);
  input.after(ctl);
  const split = () => {
    const [h, m] = (input.value || "").split(":").map(Number);
    return [Number.isFinite(h) ? h : null, Number.isFinite(m) ? m : null];
  };
  const refresh = () => {
    const [h, m] = split();
    setText(ctl.querySelector(".ui-label"), h === null ? "Choose a time" : `${pad(h)}:${pad(m ?? 0)}`);
    ctl.classList.toggle("empty", h === null);
    ctl.disabled = input.disabled;
  };
  input[PROPS] = { refresh, ctl };
  watchValue(input, refresh);
  new MutationObserver(refresh).observe(input, { attributes: true, attributeFilter: ["value", "disabled"] });

  const set = (h, m) => {
    nativeValue.input.set.call(input, `${pad(h)}:${pad(m)}`);
    refresh();
    say(input, "input");
    say(input, "change");
  };
  function show() {
    if (ctl.disabled) return;
    let [h, m] = split();
    h ??= 4;
    m ??= 0;
    const column = (name, count, step, value) => {
      const col = el(html`<div class="ui-col" role="listbox" aria-label="${name}">${Array.from({ length: Math.ceil(count / step) }, (_, i) => i * step).map((n) => html`<button type="button" role="option" data-n="${n}" aria-selected="${n === value}">${pad(n)}</button>`)}</div>`);
      return col;
    };
    // minutes go in fives, and an odd minute already saved still gets its own row
    const steps = [...new Set([...Array.from({ length: 12 }, (_, i) => i * 5), m])].sort((a, b) => a - b);
    const hours = column("Hour", 24, 1, h);
    const mins = el(html`<div class="ui-col" role="listbox" aria-label="Minute">${steps.map((n) => html`<button type="button" role="option" data-n="${n}" aria-selected="${n === m}">${pad(n)}</button>`)}</div>`);
    const layer = el(html`<div class="ui-layer ui-timebox" role="dialog" aria-label="Choose a time"><div class="ui-cols"></div><div class="ui-now"><button type="button" class="btn sm" data-done>Done</button></div></div>`);
    layer.querySelector(".ui-cols").append(hours, mins);
    const mark = () => {
      hours.querySelectorAll("button").forEach((b) => b.setAttribute("aria-selected", +b.dataset.n === h));
      mins.querySelectorAll("button").forEach((b) => b.setAttribute("aria-selected", +b.dataset.n === m));
    };
    const pick = (e, which) => {
      const b = e.target.closest("button[data-n]");
      if (!b) return;
      if (which === "h") h = +b.dataset.n; else m = +b.dataset.n;
      mark();
      set(h, m);
    };
    hours.onclick = (e) => pick(e, "h");
    mins.onclick = (e) => pick(e, "m");
    layer.querySelector("[data-done]").onclick = () => { closeOpen(); ctl.focus(); };
    openLayer(ctl, layer, {
      onKey(e) {
        const step = { ArrowUp: -1, ArrowDown: 1 }[e.key];
        if (step) {
          e.preventDefault();
          if (layer.contains(document.activeElement) && mins.contains(document.activeElement)) {
            const at = steps.indexOf(m);
            m = steps[(at + step + steps.length) % steps.length];
          } else h = (h + step + 24) % 24;
          mark();
          set(h, m);
          layer.querySelectorAll('[aria-selected="true"]').forEach((b) => b.scrollIntoView({ block: "nearest" }));
        } else if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
          e.preventDefault();
          (e.key === "ArrowRight" ? mins : hours).querySelector('[aria-selected="true"]')?.focus();
        } else if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); closeOpen(); ctl.focus(); }
      },
    });
    layer.querySelectorAll('[aria-selected="true"]').forEach((b) => b.scrollIntoView({ block: "center" }));
    if (!still()) layer.animate([{ opacity: 0, translate: "0 -4px", scale: 0.97 }, { opacity: 1, translate: "0 0", scale: 1 }], { duration: 140, easing: "cubic-bezier(.22, 1, .36, 1)" });
  }
  ctl.addEventListener("click", () => (open?.ctl === ctl ? closeOpen() : show()));
  ctl.addEventListener("keydown", (e) => {
    if (open?.ctl === ctl) return;
    if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) { e.preventDefault(); show(); }
  });
  input.labels?.forEach((l) => l.addEventListener("click", (e) => { if (!ctl.contains(e.target)) { e.preventDefault(); ctl.focus(); } }));
  refresh();
}

/* ---------- applying them ---------- */

const MAKE = { select: dropdown, number: stepper, time: timePicker };
const kindOf = (n) => (n instanceof HTMLSelectElement ? "select" : n instanceof HTMLInputElement && (n.type === "number" || n.type === "time") ? n.type : "");

/** The filled part of a slider's track, which CSS cannot work out on its own. */
function fill(range) {
  const min = +range.min || 0, max = range.max === "" ? 100 : +range.max;
  const at = max > min ? ((+range.value - min) / (max - min)) * 100 : 0;
  const text = `${Math.max(0, Math.min(100, at))}%`;
  if (range.style.getPropertyValue("--fill") !== text) range.style.setProperty("--fill", text);
}

/** Gives every plain control under `root` its custom look. Safe to call again. */
export function enhance(root = document) {
  root.querySelectorAll?.("input[type='range']").forEach(fill);
  root.querySelectorAll?.("select, input[type='number'], input[type='time']").forEach((n) => {
    if (n.closest(".ui-ctl") || n.dataset.native !== undefined) return;
    const kind = kindOf(n);
    if (!kind) return;
    if (n[PROPS]) {
      if (n[PROPS].ctl.isConnected) return;
      // a morphed page can leave a control whose partner was removed
      n[PROPS].ctl.remove();
      delete n[PROPS];
    }
    MAKE[kind](n);
  });
  if (root === document || root.nodeType === 1) {
    // a replaced native control leaves its custom one behind
    document.querySelectorAll(".ui-ctl").forEach((c) => { if (c._for && !c._for.isConnected) c.remove(); });
  }
}

/**
 * A search box: the icon, the field and a button that clears it once something is typed. `cls` goes
 * on the field itself, so a page finds it as before; `attrs` is an `html` fragment for the field.
 */
export function searchField({ cls = "", placeholder = "Search", label = placeholder, sm = false, grow = false, style = "", attrs = "", value = "" } = {}) {
  return html`<label class="sbox ${sm ? "sm" : ""} ${grow ? "grow" : ""}" ${style ? html`style="${style}"` : ""}>${icon("search")}<input class="${cls}" type="search" placeholder="${placeholder}" aria-label="${label}" spellcheck="false" autocomplete="off" value="${value}" ${attrs}><button type="button" class="sbox-x" tabindex="-1" aria-label="Clear search" data-tip="Clear">${icon("x")}</button></label>`;
}

function clearSearch(e) {
  const button = e.target.closest?.(".sbox-x");
  if (!button) return;
  const field = button.parentElement.querySelector("input");
  if (!field) return;
  field.value = "";
  say(field, "input");
  field.focus();
}

/** Keeps the whole app enhanced, whatever creates the controls and whenever. */
export function watchControls() {
  let queued = false;
  new MutationObserver((records) => {
    const outside = (r) => !r.target.closest?.(".ui-ctl, .ui-layer") && (r.addedNodes.length || r.removedNodes.length);
    if (queued || !records.some(outside)) return;
    queued = true;
    queueMicrotask(() => { queued = false; enhance(); });
  }).observe(document.body, { childList: true, subtree: true });
  document.addEventListener("input", (e) => { if (e.target.matches?.("input[type='range']")) fill(e.target); });
  document.addEventListener("click", clearSearch);
  enhance();
}
