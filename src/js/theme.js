import { store } from "./core.js";

export const THEMES = [
  { id: "sync", label: "Sync with system", sw: ["#16181c", "#eef1f5", "#1bd96a"] },
  { id: "light", label: "Light", sw: ["#eef1f5", "#ffffff", "#30b27b"] },
  { id: "dark", label: "Dark", sw: ["#16181c", "#26292f", "#1bd96a"] },
  { id: "oled", label: "OLED", sw: ["#000000", "#101013", "#1bd96a"] },
  { id: "retro", label: "Retro", sw: ["#120f1f", "#231e42", "#ffc233"] },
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
