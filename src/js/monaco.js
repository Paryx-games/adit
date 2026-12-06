import { onTheme } from "./theme.js";

/* Monaco is loaded the first time a file is opened. It is kept in src/vendor/monaco and runs from the app
   itself, so editing works offline. JSON, CSS and HTML files get Monaco's own language services (checks,
   completion and formatting); the other languages get syntax colouring. */

let loading = null;
const base = () => new URL("../vendor/monaco/vs", import.meta.url).href;

export function loadMonaco() {
  loading ||= new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = `${base()}/loader.js`;
    script.onerror = () => reject(new Error("The code editor could not be loaded"));
    script.onload = () => {
      window.MonacoEnvironment = {
        getWorkerUrl: () => {
          const code = `self.MonacoEnvironment = { baseUrl: "${base()}/../" }; importScripts("${base()}/base/worker/workerMain.js");`;
          return URL.createObjectURL(new Blob([code], { type: "text/javascript" }));
        },
      };
      window.require.config({ paths: { vs: base() } });
      window.require(["vs/editor/editor.main"], () => {
        defineTheme(window.monaco);
        onTheme(() => defineTheme(window.monaco));
        resolve(window.monaco);
      }, reject);
    };
    document.head.appendChild(script);
  });
  loading.catch(() => { loading = null; });
  return loading;
}

const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

/** The editor takes its colours from the current theme. */
export function defineTheme(monaco) {
  const light = document.documentElement.dataset.theme === "light";
  monaco.editor.defineTheme("adit", {
    base: light ? "vs" : "vs-dark",
    inherit: true,
    rules: [],
    colors: {
      "editor.background": css("--s1"),
      "editorGutter.background": css("--s1"),
      "editor.lineHighlightBackground": css("--s3"),
      "editorLineNumber.foreground": css("--muted"),
      "editorWidget.background": css("--s3"),
      "editorSuggestWidget.background": css("--s3"),
      "input.background": css("--s2"),
      "focusBorder": css("--brand"),
    },
  });
  monaco.editor.setTheme("adit");
}

const BY_NAME = { dockerfile: "dockerfile", makefile: "plaintext", "server.properties": "ini" };
const BY_EXT = {
  json: "json", json5: "json", mcmeta: "json", yml: "yaml", yaml: "yaml", properties: "ini", cfg: "ini", conf: "ini", ini: "ini",
  toml: "ini", xml: "xml", html: "html", htm: "html", css: "css", js: "javascript", mjs: "javascript", ts: "typescript",
  md: "markdown", sh: "shell", bat: "bat", cmd: "bat", ps1: "powershell", java: "java", py: "python", lua: "lua",
  txt: "plaintext", log: "plaintext", mcfunction: "plaintext", sk: "plaintext", csv: "plaintext", sql: "sql",
};

/** The language Monaco should use for a file name. */
export function languageOf(name) {
  const lower = name.toLowerCase();
  const base = lower.split("/").pop();
  return BY_NAME[base] || BY_EXT[base.includes(".") ? base.split(".").pop() : ""] || "plaintext";
}
