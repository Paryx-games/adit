// The few animations the app keeps (dialogs, menus, toasts, list changes), and the small DOM patcher
// that lets old and new states overlap. Decorative motion was removed on purpose.

export const T = { in: 200, out: 160, move: 220, stagger: 30 };
export const OUT = "cubic-bezier(.22, 1, .36, 1)";
export const INOUT = "cubic-bezier(.65, 0, .35, 1)";
export const EXIT = "cubic-bezier(.4, 0, 1, 1)";

const reduced = matchMedia("(prefers-reduced-motion: reduce)");
export const still = () => reduced.matches;


export function play(el, frames, options) {
  if (still() || !el?.isConnected) return null;
  return el.animate(frames, options);
}

/** Runs `done` when the animation ends, or after its duration if frames are not being drawn. */
function after(animation, ms, done) {
  if (!animation) return done();
  let ran = false;
  const once = () => { if (!ran) { ran = true; done(); } };
  animation.onfinish = once;
  setTimeout(once, ms + 80);
}

export function enter(el, { delay = 0, x = 0, y = 8, duration = T.in, from = 0 } = {}) {
  return play(el, [{ opacity: from, translate: `${x}px ${y}px` }, { opacity: 1, translate: "0px 0px" }], { duration, delay, easing: OUT, fill: "backwards" });
}

const stagger = (index, base = 0) => base + Math.min(index, 12) * T.stagger;

/* ---------- the trigger: what the person last pressed ---------- */

let pressed = { el: null, rect: null, at: 0 };
function remember(target) {
  const el = target?.closest?.("button, a, label, input, [data-act]");
  if (el) pressed = { el, rect: el.getBoundingClientRect(), at: performance.now() };
}
document.addEventListener("pointerdown", (e) => remember(e.target), true);
document.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") remember(document.activeElement); }, true);

export function trigger(within = 1500) {
  return performance.now() - pressed.at < within ? pressed : { el: null, rect: null };
}

/** A short swell that confirms something worked. */
export function pulse(el) {
  play(el, [{ scale: 1 }, { scale: 1.02 }, { scale: 1 }], { duration: 280, easing: INOUT });
}

/**
 * Shows `text` in `node`, rolling each digit that changed up out of the way of the new one.
 * The cells sit in a persisted child, so redrawing the page around them does not reset them.
 */
export function roll(node, text) {
  let box = node.querySelector(":scope > .roll");
  if (!box) {
    box = node.appendChild(document.createElement("span"));
    box.className = "roll";
    box.setAttribute("data-persist", "");
    box.setAttribute("role", "timer");
  }
  const was = box.getAttribute("aria-label") ?? "";
  if (was === text) return;
  box.setAttribute("aria-label", text);
  const cell = (ch) => {
    const span = document.createElement("span");
    span.textContent = ch;
    return span;
  };
  const cells = [...text].map((ch, i) => {
    const column = cell("");
    column.setAttribute("aria-hidden", "true");
    const now = column.appendChild(cell(ch));
    // matched from the right, so the seconds stay the seconds when the text grows
    const before = was[was.length - text.length + i];
    return { column, now, before, changed: was !== "" && before !== ch && /\d/.test(ch) };
  });
  box.replaceChildren(...cells.map((c) => c.column));
  for (const { column, now, before, changed } of cells) {
    if (!changed || still()) continue;
    play(now, [{ translate: "0 100%" }, { translate: "0 0" }], { duration: T.in, easing: OUT });
    if (before === undefined) continue;
    const old = column.appendChild(cell(before));
    const gone = play(old, [{ translate: "0 0" }, { translate: "0 -100%" }], { duration: T.out, easing: OUT, fill: "forwards" });
    if (gone) gone.onfinish = () => old.remove();
    else old.remove();
  }
}

/* ---------- dialogs and popovers: from the trigger and back to it ---------- */

/** Points the box's growth at the middle of what opened it, or at its own middle without one. */
function towards(box, from) {
  if (!from || !box?.isConnected) return;
  const r = box.getBoundingClientRect();
  if (!r.width || !r.height) return;
  const clamp = (v, max) => Math.min(Math.max(v, 0), max);
  const x = clamp(from.left + from.width / 2 - r.left, r.width);
  const y = clamp(from.top + from.height / 2 - r.top, r.height);
  box.style.transformOrigin = `${x}px ${y}px`;
}

export function openDialog(backdrop, box) {
  const from = trigger().rect;
  towards(box, from);
  play(backdrop, [{ opacity: 0 }, { opacity: 1 }], { duration: T.in, easing: OUT });
  play(box, [{ opacity: 0, scale: 0.95 }, { opacity: 1, scale: 1 }], { duration: T.in, easing: OUT });
  return from;
}

export function closeDialog(backdrop, box, from) {
  backdrop.classList.add("closing");
  backdrop.inert = true;
  towards(box, from);
  play(box, [{ opacity: 1, scale: 1 }, { opacity: 0, scale: 0.95 }], { duration: T.out, easing: EXIT, fill: "forwards" });
  const a = play(backdrop, [{ opacity: 1 }, { opacity: 0 }], { duration: T.out, easing: EXIT, fill: "forwards" });
  after(a, T.out, () => backdrop.remove());
}

/** Plays an exit for something about to be removed, leaving it inert meanwhile. */
export function dismiss(el, frames = [{ opacity: 1, scale: 1 }, { opacity: 0, scale: 0.95 }]) {
  el.inert = true;
  el.setAttribute("data-leaving", "");
  const a = play(el, frames, { duration: T.out, easing: EXIT, fill: "forwards" });
  after(a, T.out, () => el.remove());
}

/* ---------- icons ---------- */

/** An icon that changes into another one crossfades with a little blur and scale. */
export function crossIcon(svg) {
  if (!svg) return;
  play(svg, [{ opacity: 0, scale: 0.6, filter: "blur(3px)" }, { opacity: 1, scale: 1, filter: "blur(0px)" }], { duration: T.in, easing: OUT });
}

/** Shows another icon on a button for a moment, to confirm what it just did. */
export function flashIcon(button, name, ms = 1300) {
  const svg = button?.querySelector("svg.i");
  const use = svg?.querySelector("use");
  if (!use || button.dataset.flashing) return;
  const original = use.getAttribute("href");
  const swap = (to) => {
    const was = use.getAttribute("href");
    use.setAttribute("href", to);
    crossIcon(svg, was);
  };
  button.dataset.flashing = "1";
  swap(`#${name}`);
  setTimeout(() => { delete button.dataset.flashing; if (use.isConnected) swap(original); }, ms);
}

/* ---------- patching: keep nodes that stay, so changes can animate ---------- */

const keyOf = (n) => (n.nodeType === 1 ? n.getAttribute("data-mk") : null);
const held = (n) => n.nodeType === 1 && (n.hasAttribute("data-persist") || n.hasAttribute("data-leaving"));

/**
 * Makes `node`'s children match `markup`. Elements marked data-mk keep their identity:
 * new ones enter with a stagger, removed ones exit, moved ones glide to their place.
 */
export function morph(node, markup) {
  const template = document.createElement("template");
  template.innerHTML = String(markup);
  const log = { added: [], before: new Map() };
  for (const el of node.querySelectorAll("[data-mk]")) if (el.offsetParent) log.before.set(el, { rect: el.getBoundingClientRect(), left: el.offsetLeft, top: el.offsetTop, width: el.offsetWidth, height: el.offsetHeight });
  patch(node, template.content, log);
  for (const [el, was] of log.before) {
    if (!el.isConnected || el.hasAttribute("data-leaving")) continue;
    const now = el.getBoundingClientRect(), dx = was.rect.left - now.left, dy = was.rect.top - now.top;
    if (Math.abs(dx) > 1 || Math.abs(dy) > 1) play(el, [{ translate: `${dx}px ${dy}px` }, { translate: "0px 0px" }], { duration: T.move, easing: INOUT });
  }
  log.added.forEach((el, i) => {
    if (el.classList.contains("banner")) play(el, [{ clipPath: "inset(0 0 100% 0 round 16px)", opacity: 0 }, { clipPath: "inset(0 0 0% 0 round 16px)", opacity: 1 }], { duration: T.in, easing: OUT });
    else enter(el, { delay: stagger(i) });
  });
}

function patch(old, next, log) {
  const mine = [...old.childNodes].filter((n) => !held(n));
  const keyed = new Map(mine.filter(keyOf).map((n) => [keyOf(n), n]));
  const used = new Set();
  let previous = null;
  for (const want of [...next.childNodes]) {
    const key = keyOf(want);
    let have = key ? keyed.get(key) : mine.find((n) => !used.has(n) && !keyOf(n) && n.nodeName === want.nodeName);
    if (have && (used.has(have) || have.nodeName !== want.nodeName)) have = undefined;
    const fresh = !have;
    if (fresh) have = want;
    else { used.add(have); sync(have, want, log); }
    let slot = previous ? previous.nextSibling : old.firstChild;
    while (slot && slot !== have && held(slot)) slot = slot.nextSibling;
    if (slot !== have) old.insertBefore(have, slot);
    if (fresh && have.nodeType === 1) {
      if (keyOf(have)) log.added.push(have);
      log.added.push(...have.querySelectorAll("[data-mk]"));
    }
    used.add(have);
    previous = have;
  }
  for (const gone of mine) {
    if (used.has(gone)) continue;
    if (keyOf(gone)) leave(gone, log.before.get(gone), log.added.length > 0);
    else gone.remove();
  }
}

function sync(have, want, log) {
  if (have.nodeType !== 1) {
    if (have.data !== want.data) have.data = want.data;
    return;
  }
  const swapped = have.hasAttribute("data-swap") && have.textContent !== want.textContent;
  if (swapped) overlap(have);
  const oldHref = have.localName === "use" ? have.getAttribute("href") : null;
  // a native control that a custom one stands in for (src/js/ui.js) keeps what hides it
  const stood = have.hasAttribute("data-ui") ? ["data-ui", "tabindex", "aria-hidden"] : [];
  for (const { name } of [...have.attributes]) if (!want.hasAttribute(name) && !stood.includes(name)) have.removeAttribute(name);
  for (const { name, value } of [...want.attributes]) if (have.getAttribute(name) !== value) have.setAttribute(name, value);
  if (oldHref !== null && oldHref !== have.getAttribute("href")) crossIcon(have.closest("svg"), oldHref);

  const idle = document.activeElement !== have && !(have.hasAttribute("data-ui") && have.nextElementSibling?.contains(document.activeElement));
  if (have.localName === "textarea") {
    if (idle) have.value = want.textContent;
    return;
  }
  if (have.localName === "input" && idle && have.type !== "file") {
    if (have.type === "checkbox" || have.type === "radio") have.checked = want.hasAttribute("checked");
    else have.value = want.getAttribute("value") ?? "";
  }
  const chosen = have.localName === "select" ? want.querySelector("option[selected]")?.value : undefined;
  patch(have, want, log);
  if (have.localName === "select" && idle) chosen === undefined ? (have.selectedIndex = 0) : (have.value = chosen);
  if (swapped) {
    play(have, [{ opacity: 0, filter: "blur(4px)" }, { opacity: 1, filter: "blur(0px)" }], { duration: T.in, easing: OUT });
    if (have.dataset.s === "running") pulse(have);
  }
}

/** Leaves a fading copy of the old state on top while the new one arrives underneath. */
function overlap(el) {
  if (still() || !el.offsetParent) return;
  const copy = el.cloneNode(true);
  copy.removeAttribute("data-swap");
  copy.removeAttribute("data-mk");
  copy.setAttribute("data-persist", "");
  Object.assign(copy.style, { position: "absolute", margin: "0", pointerEvents: "none", left: `${el.offsetLeft}px`, top: `${el.offsetTop}px`, width: `${el.offsetWidth}px` });
  el.after(copy);
  dismiss(copy, [{ opacity: 1, filter: "blur(0px)" }, { opacity: 0, filter: "blur(4px)" }]);
}

function leave(el, was, replaced) {
  // table rows cannot leave the flow, so they go at once when new rows are taking their place
  if (still() || !was || !el.isConnected || (el.localName === "tr" && replaced)) return el.remove();
  // nothing may act on, or find, a row that is on its way out
  for (const n of [el, ...el.querySelectorAll("[data-act], [data-mk]")]) { n.removeAttribute("data-act"); n.removeAttribute("data-mk"); }
  if (el.localName === "tr") return closeRow(el);
  // out of the flow, so the rows that stay can move up while this one is still fading
  Object.assign(el.style, { position: "absolute", margin: "0", left: `${was.left}px`, top: `${was.top}px`, width: `${was.width}px`, height: `${was.height}px` });
  dismiss(el, [{ opacity: 1, scale: 1 }, { opacity: 0, scale: 0.96 }]);
}

/** Fades a table row, then glides the rows below it into the gap. */
function closeRow(row) {
  row.inert = true;
  row.setAttribute("data-leaving", "");
  const a = play(row, [{ opacity: 1 }, { opacity: 0 }], { duration: T.out, easing: EXIT, fill: "forwards" });
  after(a, T.out, () => {
    if (!row.isConnected) return;
    const height = row.offsetHeight, below = [];
    for (let n = row.nextElementSibling; n; n = n.nextElementSibling) below.push(n);
    row.remove();
    for (const n of below) play(n, [{ translate: `0px ${height}px` }, { translate: "0px 0px" }], { duration: T.move, easing: INOUT });
  });
}

/* ---------- pages ---------- */

/** The boxes that make up a page: wrappers with display: contents are looked through. */
function blocks(el) {
  return [...el.children].flatMap((c) => {
    const d = getComputedStyle(c).display;
    return d === "none" ? [] : d === "contents" ? blocks(c) : [c];
  });
}

/**
 * Children of a freshly shown block settle in one after another, 30ms apart. They start part-way
 * visible, so a page is never blank while it waits for frames, such as in a window that is not in front.
 */
export function enterBlocks(root, selector = ".card, .row, li, .setting") {
  if (still() || !root) return;
  [...root.querySelectorAll(selector)].slice(0, 14).forEach((el, i) => enter(el, { delay: stagger(i), y: 6, from: 0.4 }));
}

export const enterPage = enterBlocks;

/* ---------- icons that answer a press ---------- */

const hrefOf = (svg) => svg.querySelector("use")?.getAttribute("href");

/** A refresh icon turns once when its button is pressed. */
function spinRefresh() {
  document.addEventListener("click", (e) => {
    const button = e.target.closest?.("button");
    const svg = button && !button.disabled && !button.hasAttribute("data-code") ? button.querySelector("svg.i") : null;
    if (svg && hrefOf(svg) === "#redo") play(svg, [{ rotate: "0deg" }, { rotate: "360deg" }], { duration: 520, easing: INOUT });
  }, true);
}

/** A tick that appears draws itself in from the left. Ticks in menus and lists do it in CSS. */
function drawTicks() {
  const draw = (svg) => {
    if (svg.closest(".ck, .ui-check") || hrefOf(svg) !== "#check") return;
    play(svg, [{ clipPath: "inset(0 100% 0 0)", scale: 0.7 }, { clipPath: "inset(0 0 0 0)", scale: 1 }], { duration: 260, easing: OUT, delay: 60, fill: "backwards" });
  };
  new MutationObserver((list) => {
    for (const m of list) for (const n of m.addedNodes) {
      if (n.nodeType !== 1) continue;
      if (n.matches("svg.i")) draw(n);
      else n.querySelectorAll?.("svg.i").forEach(draw);
    }
  }).observe(document.body, { childList: true, subtree: true });
}

/** Swaps the page with no transition. */
export function swapPage(old, fresh, mount) {
  const main = old.closest("main");
  old.replaceWith(fresh);
  mount();
  main.scrollTop = 0;
}

const centre = (r) => [r.left + r.width / 2, r.top + r.height / 2];

/** Changes the theme behind a circle that opens from whatever was pressed. */
export function reveal(change) {
  const from = trigger().rect;
  if (still() || !from || !document.startViewTransition) return change();
  const [x, y] = centre(from);
  const radius = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  document.startViewTransition(change).ready.then(() => {
    document.documentElement.animate({ clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${radius}px at ${x}px ${y}px)`] }, { duration: 420, easing: INOUT, pseudoElement: "::view-transition-new(root)" });
  }).catch(() => {});
}

/* ---------- held things ---------- */

/** Resistance that grows the further past the edge something is pulled. */
function sliders() {
  // nothing tweens while a slider is held, so it follows the pointer exactly
  document.addEventListener("pointerdown", (e) => {
    const input = e.target.closest?.('input[type="range"]');
    if (!input || input.disabled) return;
    document.body.classList.add("held");
    const up = () => {
      document.body.classList.remove("held");
      removeEventListener("pointerup", up);
      removeEventListener("pointercancel", up);
    };
    addEventListener("pointerup", up);
    addEventListener("pointercancel", up);
  });
}

export function motion() {
  sliders();
  spinRefresh();
  drawTicks();
}
