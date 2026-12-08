// The screen shown while the window connects to the background service.

import { play, OUT, T } from "./motion.js";

const $ = (id) => document.getElementById(id);
const ICON = { wait: "", ok: "check", bad: "alert" };

function node(id, state, text) {
  const n = $(id);
  if (!n) return;
  n.dataset.state = state;
  n.querySelector(".boot-state").innerHTML = state === "wait" ? '<i class="spinner" aria-hidden="true"></i>' : `<svg class="i" aria-hidden="true"><use href="#${ICON[state]}" /></svg>`;
  n.querySelector("small").textContent = text;
  $("boot").dataset.link = $("bootSvc").dataset.state;
}

/** Brings in what the startup screen was keeping off the top bar and sidebars, one after another. */
function arrive() {
  const groups = [
    [".rail > :not(#railServers), #railServers > *", "-8px 0"],
    [".side > .shead, #sideNav > *, #sideTog", "-8px 0"],
    [".bar > .nv > *, .crumb, .bar .right > .search, .bar .right > .iconbtn", "0 -8px"],
  ];
  for (const [selector, from] of groups) {
    const shown = [...document.querySelectorAll(selector)].filter((el) => el.getClientRects().length);
    // only the start is given, so each lands on its own opacity (a disabled arrow stays faded)
    shown.forEach((el, i) => play(el, [{ opacity: 0, translate: from, offset: 0 }], { duration: T.move, delay: Math.min(i, 12) * T.stagger, easing: OUT, fill: "backwards" }));
  }
}

export const bootScreen = {
  gui: (state, text) => node("bootGui", state, text),
  service: (state, text) => node("bootSvc", state, text),
  /** Shows what went wrong, with a way to try again. */
  fail(message, retry) {
    node("bootSvc", "bad", message);
    const button = $("bootRetry");
    button.hidden = false;
    button.onclick = () => {
      button.hidden = true;
      retry();
    };
  },
  hide() {
    const screen = $("boot");
    if (screen.hidden) return;
    screen.classList.add("leaving");
    setTimeout(() => {
      screen.hidden = true;
      arrive();
    }, 200);
  },
  show() {
    const screen = $("boot");
    screen.classList.remove("leaving");
    screen.hidden = false;
  },
};
