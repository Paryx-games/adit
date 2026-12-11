import { store } from "./core.js";

export const THEMES = [
  { id: "sync", label: "Sync with system", sw: ["oklch(20.9% 0.009 264.4)", "oklch(95.7% 0.006 255.5)", "oklch(77.6% 0.2068 150.3)"] },
  { id: "light", label: "Light", sw: ["oklch(95.7% 0.006 255.5)", "oklch(100% 0 0)", "oklch(68.1% 0.138 160.3)"] },
  { id: "dark", label: "Dark", sw: ["oklch(20.9% 0.009 264.4)", "oklch(28% 0.012 264.4)", "oklch(77.6% 0.2068 150.3)"] },
  { id: "oled", label: "OLED", sw: ["oklch(0% 0 0)", "oklch(17.4% 0.006 285.7)", "oklch(77.6% 0.2068 150.3)"] },
  { id: "retro", label: "Retro", sw: ["oklch(18.1% 0.032 291.4)", "oklch(26.1% 0.066 287.3)", "oklch(84.7% 0.161 83.4)"] },
];

const mq = matchMedia("(prefers-color-scheme: light)");
let pref = store.get("q-theme") || "dark";
const listeners = [];

export const themePref = () => pref;
export const onTheme = (fn) => listeners.push(fn);
export function applyTheme() {
  document.documentElement.dataset.theme = pref === "sync" ? (mq.matches ? "light" : "dark") : pref;
  listeners.forEach((fn) => fn(pref));
}
export function setTheme(id) {
  pref = id;
  store.set("q-theme", id);
  applyTheme();
}
mq.addEventListener("change", applyTheme);
