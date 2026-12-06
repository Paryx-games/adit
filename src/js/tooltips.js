// Custom tooltips driven by data-tip, data-sub, data-pos and data-when.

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
  timer = setTimeout(() => show(el), instant ? 0 : Date.now() - lastHide < 250 ? 70 : 450);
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
  tt.classList.add("show");
  const r = el.getBoundingClientRect(), tw = tt.offsetWidth, th = tt.offsetHeight;
  const below = r.top - th - 10 < 8;
  const x = Math.min(innerWidth - tw - 8, Math.max(8, r.left + r.width / 2 - tw / 2));
  tt.classList.toggle("below", below);
  tt.style.setProperty("--ax", Math.min(tw - 14, Math.max(14, r.left + r.width / 2 - x)) + "px");
  tt.style.left = x + "px";
  tt.style.top = (below ? r.bottom + 10 : r.top - th - 10) + "px";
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
