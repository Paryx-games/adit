// The screen shown while the window connects to the background service.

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
    setTimeout(() => { screen.hidden = true; }, 200);
  },
  show() {
    const screen = $("boot");
    screen.classList.remove("leaving");
    screen.hidden = false;
  },
};
