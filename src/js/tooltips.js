// Custom tooltips driven by data-tip, data-sub, data-pos and data-when. A server's also has data-kind.

import { html, el as build, logo } from "./core.js";

const tt = document.createElement("div");
tt.className = "ttip";
tt.setAttribute("role", "tooltip");
let current = null, timer, lastHide = 0;

function hide() {
  clearTimeout(timer);
  if (tt.classList.contains("show")) lastHide = Date.now();
  tt.classList.remove("show");
  current = null;
}
// short grace period so sweeping across neighbours does not restart the full delay
function schedule(el, instant) {
  clearTimeout(timer);
  timer = setTimeout(() => show(el), instant ? 0 : Date.now() - lastHide < 250 ? 0 : 300);
}
function show(el) {
  const b = document.body.classList, when = el.dataset.when;
  // sidebar labels only need a tooltip while their sidebar is collapsed
  if (!el.isConnected || !el.dataset.tip || (when === "rail" && b.contains("rail-open")) || (when === "side" && !b.contains("side-collapsed"))) return hide();
  tt.textContent = el.dataset.tip;
  if (el.dataset.sub) {
    const s = document.createElement("small");
    s.textContent = el.dataset.sub;
    tt.appendChild(s);
  }
  const { kind, kindlabel, command } = el.dataset;
  if (kind) tt.appendChild(build(html`<small class="tt-kind" style="color: var(--sw-${kind}, #f2f4f7)">${logo(kind, command !== undefined)}${kindlabel}</small>`));
  tt.classList.add("show");
  const r = el.getBoundingClientRect(), tw = tt.offsetWidth, th = tt.offsetHeight;
  // beside a sidebar item, so the card never covers the neighbouring ones
  if (el.dataset.pos === "right" && r.right + 8 + tw <= innerWidth - 8) {
    tt.classList.remove("below");
    tt.style.left = r.right + 8 + "px";
    tt.style.top = Math.min(innerHeight - th - 8, Math.max(8, r.top + r.height / 2 - th / 2)) + "px";
    return;
  }
  const below = r.top - th - 8 < 8;
  const x = Math.min(innerWidth - tw - 8, Math.max(8, r.left + r.width / 2 - tw / 2));
  tt.classList.toggle("below", below);
  tt.style.left = x + "px";
  tt.style.top = (below ? r.bottom + 8 : r.top - th - 8) + "px";
}

export function tooltips() {
  document.body.appendChild(tt);
  document.addEventListener("pointerover", (e) => {
    const el = e.target.closest?.("[data-tip]");
    if (el === current) return;
    hide();
    if (el) { current = el; schedule(el); }
  });
  // only keyboard focus shows a tip, clicking a button should not leave one behind
  document.addEventListener("focusin", (e) => {
    const el = e.target.closest?.("[data-tip]");
    if (el && e.target.matches(":focus-visible")) { current = el; schedule(el, true); }
  });
  document.addEventListener("focusout", hide);
  document.addEventListener("pointerdown", hide);
  document.addEventListener("scroll", (e) => { if (!e.target.classList?.contains("term")) hide(); }, true);
  window.addEventListener("hashchange", hide);
}
