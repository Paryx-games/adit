// Every animation in the app, and the small DOM patcher that lets old and new states overlap.
//
// Entrances ease out, moves ease in and out, exits are 20% shorter than entrances, nothing
// overshoots, and nothing tweens while the pointer is holding it.

export const T = { in: 200, out: 160, move: 220, stagger: 30 };
export const OUT = "cubic-bezier(.22, 1, .36, 1)";
export const INOUT = "cubic-bezier(.65, 0, .35, 1)";
export const EXIT = "cubic-bezier(.4, 0, 1, 1)";

const reduced = matchMedia("(prefers-reduced-motion: reduce)");
export const still = () => reduced.matches;

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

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

export function enter(el, { delay = 0, x = 0, y = 8, duration = T.in } = {}) {
  return play(el, [{ opacity: 0, translate: `${x}px ${y}px` }, { opacity: 1, translate: "0px 0px" }], { duration, delay, easing: OUT, fill: "backwards" });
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

const centre = (r) => [r.left + r.width / 2, r.top + r.height / 2];

/** Confirms success with a ring that spreads once from the element. */
export function pulse(el) {
  play(el, [{ boxShadow: "0 0 0 0 var(--brand)" }, { boxShadow: "0 0 0 10px transparent" }], { duration: 520, easing: OUT });
}

/* ---------- dialogs and popovers: from the trigger and back to it ---------- */

function towards(box, from) {
  if (!from) return { x: 0, y: 8, origin: "50% 50%" };
  const b = box.getBoundingClientRect(), [fx, fy] = centre(from), [bx, by] = centre(b);
  return { x: clamp((fx - bx) * 0.3, -140, 140), y: clamp((fy - by) * 0.3, -140, 140), origin: `${fx - b.left}px ${fy - b.top}px` };
}

// the midpoint is pushed sideways so the box travels on an arc rather than a straight line
const arc = (x, y) => ({ translate: `${x * 0.62}px ${y * 0.36}px` });

export function openDialog(backdrop, box) {
  const from = trigger().rect;
  const v = towards(box, from);
  box.style.transformOrigin = v.origin;
  play(backdrop, [{ backgroundColor: "rgba(0,0,0,0)" }, { backgroundColor: "rgba(0,0,0,.55)" }], { duration: T.in, easing: OUT });
  play(box, [{ opacity: 0, scale: 0.95, translate: `${v.x}px ${v.y}px` }, { opacity: 1, ...arc(v.x, v.y), offset: 0.4 }, { opacity: 1, scale: 1, translate: "0px 0px" }], { duration: T.in, easing: OUT });
  return from;
}

export function closeDialog(backdrop, box, from) {
  backdrop.classList.add("closing");
  backdrop.inert = true;
  const v = towards(box, from);
  box.style.transformOrigin = v.origin;
  play(backdrop, [{ opacity: 1 }, { opacity: 0 }], { duration: T.out, easing: EXIT, fill: "forwards" });
  const a = play(box, [{ scale: 1, translate: "0px 0px" }, { ...arc(v.x, v.y), offset: 0.6 }, { scale: 0.95, translate: `${v.x}px ${v.y}px` }], { duration: T.out, easing: EXIT, fill: "forwards" });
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

/** Crossfades an icon from `oldHref` to whatever it shows now, with a blur between. */
export function crossIcon(svg, oldHref) {
  const host = svg.parentElement;
  if (still() || !host?.isConnected) return;
  const ghost = svg.cloneNode(true);
  ghost.querySelector("use").setAttribute("href", oldHref);
  ghost.setAttribute("data-persist", "");
  if (getComputedStyle(host).position === "static") host.style.position = "relative";
  const s = svg.getBoundingClientRect(), h = host.getBoundingClientRect();
  Object.assign(ghost.style, { position: "absolute", margin: "0", pointerEvents: "none", left: `${s.left - h.left - host.clientLeft}px`, top: `${s.top - h.top - host.clientTop}px`, width: `${s.width}px`, height: `${s.height}px` });
  host.appendChild(ghost);
  dismiss(ghost, [{ opacity: 1, filter: "blur(0px)", scale: 1 }, { opacity: 0, filter: "blur(5px)", scale: 0.7 }]);
  play(svg, [{ opacity: 0, filter: "blur(5px)", scale: 0.7 }, { opacity: 1, filter: "blur(0px)", scale: 1 }], { duration: T.in, easing: OUT });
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
  for (const { name } of [...have.attributes]) if (!want.hasAttribute(name)) have.removeAttribute(name);
  for (const { name, value } of [...want.attributes]) if (have.getAttribute(name) !== value) have.setAttribute(name, value);
  if (oldHref !== null && oldHref !== have.getAttribute("href")) crossIcon(have.closest("svg"), oldHref);

  const idle = document.activeElement !== have;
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

/** Sections arrive one after another, then the details inside them settle. */
export function enterPage(root) {
  const sections = blocks(root);
  sections.forEach((el, i) => enter(el, { delay: stagger(i), duration: T.in + 40 }));
  sections.slice(0, 4).forEach((section, i) => {
    section.querySelectorAll(".chip, .actions > .btn, .stat strong, .pick, .iconpick button").forEach((d, j) => enter(d, { delay: stagger(j, stagger(i) + 90), y: 5 }));
  });
}

export const enterBlocks = (el) => blocks(el).forEach((b, i) => enter(b, { delay: stagger(i) }));

/** Swaps the page: the old one fades out on top while the new one arrives. */
export function swapPage(old, fresh, mount) {
  const main = old.closest("main");
  const area = main.getBoundingClientRect(), box = old.getBoundingClientRect();
  const visible = !still() && old.children.length > 0;
  old.replaceWith(fresh);
  mount();
  main.scrollTop = 0;
  if (visible) {
    const stage = document.createElement("div");
    stage.className = "ghost";
    stage.inert = true;
    stage.setAttribute("aria-hidden", "true");
    Object.assign(stage.style, { left: `${area.left}px`, top: `${area.top}px`, width: `${area.width}px`, height: `${area.height}px` });
    old.removeAttribute("id");
    Object.assign(old.style, { position: "absolute", margin: "0", left: `${box.left - area.left}px`, top: `${box.top - area.top}px`, width: `${box.width}px` });
    for (const el of old.querySelectorAll("[data-act], [data-mk]")) { el.removeAttribute("data-act"); el.removeAttribute("data-mk"); }
    stage.appendChild(old);
    document.body.appendChild(stage);
    dismiss(stage, [{ opacity: 1, filter: "blur(0px)" }, { opacity: 0, filter: "blur(3px)" }]);
  }
  enterPage(fresh);
}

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

/* ---------- gliding selection: one highlight that moves between items ---------- */

const GLIDERS = [[".rail", ".item.on"], ["#sideNav", ".item.on"], [".seg", 'button[aria-pressed="true"]']];
const spots = new WeakMap();

function place(host, selector, animate) {
  const active = host.querySelector(selector);
  let glider = host.querySelector(":scope > .glider");
  if (!active || !active.offsetWidth) {
    glider?.remove();
    spots.delete(host);
    host.classList.remove("has-glider");
    return;
  }
  const h = host.getBoundingClientRect(), a = active.getBoundingClientRect();
  // an item that is still entering is offset, so measure without its translation
  const shift = getComputedStyle(active).translate.split(" ").map((v) => parseFloat(v) || 0);
  const to = { x: a.left - h.left - host.clientLeft - (shift[0] || 0), y: a.top - h.top - host.clientTop - (shift[1] || 0), w: active.offsetWidth, h: active.offsetHeight };
  const created = !glider;
  if (created) {
    glider = document.createElement("i");
    glider.className = "glider";
    glider.setAttribute("data-persist", "");
    glider.setAttribute("aria-hidden", "true");
    host.prepend(glider);
    host.classList.add("has-glider");
  }
  const from = spots.get(host);
  if (!created && from && ["x", "y", "w", "h"].every((k) => Math.abs(from[k] - to[k]) < 0.5)) return;
  spots.set(host, to);
  Object.assign(glider.style, { left: `${to.x}px`, top: `${to.y}px`, width: `${to.w}px`, height: `${to.h}px` });
  glider.style.borderRadius = getComputedStyle(active).borderRadius;
  if (created || !from) { play(glider, [{ opacity: 0, scale: 0.95 }, { opacity: 1, scale: 1 }], { duration: T.in, easing: OUT }); return; }
  if (!animate) return;
  // stretched by 12% along the way it is travelling
  const across = Math.abs(to.x - from.x) > Math.abs(to.y - from.y);
  const mid = { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2, w: (from.w + to.w) / 2, h: (from.h + to.h) / 2 };
  if (across) { mid.x -= mid.w * 0.06; mid.w *= 1.12; } else { mid.y -= mid.h * 0.06; mid.h *= 1.12; }
  const frame = (r) => ({ left: `${r.x}px`, top: `${r.y}px`, width: `${r.w}px`, height: `${r.h}px` });
  play(glider, [frame(from), frame(mid), frame(to)], { duration: T.move, easing: INOUT });
}

function gliders() {
  let queued = false, animate = true;
  const run = () => {
    const moving = animate;
    queued = false;
    animate = true;
    for (const [host, selector] of GLIDERS) document.querySelectorAll(host).forEach((el) => { if (!el.closest(".ghost")) place(el, selector, moving); });
  };
  const schedule = (moving = true) => {
    animate &&= moving;
    if (!queued) { queued = true; requestAnimationFrame(run); }
  };
  new MutationObserver((list) => { if (list.some((m) => !m.target.classList?.contains("glider"))) schedule(); })
    .observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "aria-pressed"] });
  addEventListener("resize", () => schedule(false));
  document.addEventListener("scroll", (e) => { if (e.target.id === "railServers") schedule(false); }, true);
  // sidebars change width over time, so settle once they stop
  document.addEventListener("transitionend", (e) => { if (e.propertyName === "grid-template-columns") schedule(false); });
  schedule();
}

/* ---------- held things: switches, sliders, rubber bands ---------- */

function switches() {
  document.addEventListener("change", (e) => {
    const input = e.target;
    if (!input.matches?.(".switch input") || still()) return;
    const [a, b] = input.checked ? [0, 18] : [18, 0];
    input.nextElementSibling.animate([{ transform: `translateX(${a}px) scaleX(1)` }, { transform: `translateX(${(a + b) / 2}px) scaleX(1.12)` }, { transform: `translateX(${b}px) scaleX(1)` }], { duration: T.move, easing: INOUT, pseudoElement: "::after" });
  });
}

/** Resistance that grows the further past the edge something is pulled. */
export const band = (past, limit) => Math.sign(past) * limit * (1 - 1 / ((Math.abs(past) * 0.55) / limit + 1));

function sliders() {
  document.addEventListener("pointerdown", (e) => {
    const input = e.target.closest?.('input[type="range"]');
    if (!input || input.disabled) return;
    document.body.classList.add("held");
    let stretch = 0;
    const move = (ev) => {
      const r = input.getBoundingClientRect();
      const width = r.width / (1 + Math.abs(stretch) / r.width);
      const left = stretch < 0 ? r.right - width : r.left;
      const past = ev.clientX < left ? ev.clientX - left : Math.max(0, ev.clientX - left - width);
      stretch = still() ? 0 : band(past, 18);
      input.style.transformOrigin = stretch < 0 ? "100% 50%" : "0% 50%";
      input.style.scale = stretch ? `${1 + Math.abs(stretch) / width} 1` : "";
    };
    const up = () => {
      document.body.classList.remove("held");
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", up);
      removeEventListener("pointercancel", up);
      if (!stretch) return;
      const from = input.style.scale;
      input.style.scale = "";
      play(input, [{ scale: from }, { scale: "1 1" }], { duration: T.in, easing: OUT });
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
    addEventListener("pointercancel", up);
  });
}

/** Scrolling past either end of the page pulls it a little, then lets it settle back. */
function overscroll() {
  const main = document.getElementById("main");
  let pull = 0, timer;
  const release = () => {
    if (!pull) return;
    const from = main.style.translate;
    pull = 0;
    main.style.translate = "";
    play(main, [{ translate: from }, { translate: "0px 0px" }], { duration: 260, easing: OUT });
  };
  main.addEventListener("wheel", (e) => {
    if (still() || e.ctrlKey) return;
    // a scrolling box inside the page keeps its own wheel
    for (let el = e.target; el && el !== main; el = el.parentElement) if (el.scrollHeight > el.clientHeight && /auto|scroll/.test(getComputedStyle(el).overflowY)) return;
    const top = main.scrollTop <= 0, bottom = main.scrollTop + main.clientHeight >= main.scrollHeight - 1;
    if (!((top && e.deltaY < 0) || (bottom && e.deltaY > 0) || pull)) return;
    pull = clamp(pull - e.deltaY, -600, 600);
    if ((pull > 0 && !top) || (pull < 0 && !bottom)) pull = 0;
    main.style.translate = pull ? `0px ${band(pull, 56)}px` : "";
    clearTimeout(timer);
    timer = setTimeout(release, 110);
  }, { passive: true });
}

export function motion() {
  gliders();
  switches();
  sliders();
  overscroll();
}
