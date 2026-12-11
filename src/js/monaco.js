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
        registerLanguages(window.monaco);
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

const paint = document.createElement("canvas").getContext("2d", { willReadFrequently: true });

/** A theme colour as #rrggbb: the themes are written in OKLCH, and Monaco reads only hex. */
const css = (name) => {
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  paint.clearRect(0, 0, 1, 1);
  paint.fillStyle = "#000";
  paint.fillStyle = value;
  paint.fillRect(0, 0, 1, 1);
  const [r, g, b] = paint.getImageData(0, 0, 1, 1).data;
  return `#${[r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
};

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

/* Monaco has YAML, INI, XML, HTML, CSS, Markdown, shell and more. These are the formats it lacks that a
   Minecraft server folder is full of, with colouring only. */
function registerLanguages(monaco) {
  const L = monaco.languages;
  const hash = { comments: { lineComment: "#" }, brackets: [["{", "}"], ["[", "]"], ["(", ")"]], autoClosingPairs: [{ open: "{", close: "}" }, { open: "[", close: "]" }, { open: '"', close: '"' }] };
  const define = (id, tokenizer, config = hash) => {
    L.register({ id });
    L.setMonarchTokensProvider(id, { defaultToken: "", tokenPostfix: `.${id}`, ...tokenizer });
    L.setLanguageConfiguration(id, config);
  };
  const number = [/[+-]?(0x[0-9a-fA-F_]+|\d[\d_]*(\.\d+)?([eE][+-]?\d+)?[bBsSlLfFdD]?)\b/, "number"];
  const string = [/"([^"\\]|\\.)*"/, "string"];
  const TRIPLE = "'" + "'" + "'";

  define("toml", {
    tokenizer: {
      root: [
        [/#.*$/, "comment"],
        [/^\s*\[\[?[^\]]*\]\]?/, "type"],
        [/^\s*(?:[A-Za-z0-9_\-]+|"[^"]*"|'[^']*')(?:\s*\.\s*(?:[A-Za-z0-9_\-]+|"[^"]*"|'[^']*'))*(?=\s*=)/, "variable"],
        [/"""/, { token: "string", next: "@multi" }],
        [new RegExp(TRIPLE), { token: "string", next: "@multiLiteral" }],
        string,
        [/'[^']*'/, "string"],
        [/\b(true|false)\b/, "keyword"],
        [/\d{4}-\d{2}-\d{2}(?:[Tt ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:[Zz]|[+-]\d{2}:\d{2})?)?/, "number"],
        [/[+-]?(?:inf|nan)\b/, "number"],
        number,
        [/[=,[\]{}]/, "delimiter"],
      ],
      multi: [[/"""/, { token: "string", next: "@pop" }], [/./, "string"]],
      multiLiteral: [[new RegExp(TRIPLE), { token: "string", next: "@pop" }], [/./, "string"]],
    },
  });

  define("properties", {
    tokenizer: {
      root: [
        [/^\s*[#!].*$/, "comment"],
        [/^\s*([^=:#!\s][^=:]*?)(\s*[=:]\s*)(.*)$/, ["variable", "delimiter", "string"]],
      ],
    },
  });

  // options.txt, where every line is key:value
  define("mcoptions", {
    tokenizer: {
      root: [
        [/^([^:\r\n]+)(:)(true|false)$/, ["variable", "delimiter", "keyword"]],
        [/^([^:\r\n]+)(:)(-?\d+(?:\.\d+)?)$/, ["variable", "delimiter", "number"]],
        [/^([^:\r\n]+)(:)(.*)$/, ["variable", "delimiter", "string"]],
      ],
    },
  });

  // Forge and NeoForge .cfg, and HOCON style .conf
  define("hocon", {
    tokenizer: {
      root: [
        [/(#|\/\/).*$/, "comment"],
        [/\/\*/, { token: "comment", next: "@block" }],
        [/\b[BISDLC]:(?=\S)/, "type"],
        string,
        [/\b(true|false|null)\b/i, "keyword"],
        number,
        [/[{}[\]=:,<>]/, "delimiter"],
        [/[A-Za-z_][\w.\-]*(?=\s*[={:])/, "variable"],
      ],
      block: [[/\*\//, { token: "comment", next: "@pop" }], [/./, "comment"]],
    },
  });

  define("mcfunction", {
    tokenizer: {
      root: [
        [/^\s*#.*$/, "comment"],
        [/^\s*\/?[a-z_]+/, "keyword"],
        [/@[parsne]\b/, "type"],
        [/\b[a-z0-9_.-]+:[a-z0-9_./-]+/, "type"],
        string,
        [/'([^'\\]|\\.)*'/, "string"],
        [/[~^]-?\d*(?:\.\d+)?/, "number"],
        number,
        [/\b(true|false)\b/, "keyword"],
        [/[[\]{}=,:!]/, "delimiter"],
      ],
    },
  });

  define("skript", {
    tokenizer: {
      root: [
        [/^\s*#.*$/, "comment"],
        [/^\s*(command|on|function|options|variables|aliases|every|at)\b/, "keyword"],
        [/%[^%\n]*%/, "variable"],
        [/\{[^}\n]*\}/, "variable"],
        string,
        number,
        [/\b(if|else|else if|loop|while|stop|return|set|add|remove|delete|send|broadcast|cancel event|execute|wait)\b/, "keyword"],
        [/[:,()]/, "delimiter"],
      ],
    },
  });

  define("mclog", {
    tokenizer: {
      root: [
        [/\b(ERROR|SEVERE|FATAL|Exception|Caused by)\b/, "invalid"],
        [/\b(WARN|WARNING)\b/, "keyword"],
        [/\b(INFO)\b/, "string"],
        [/^\[\d\d:\d\d:\d\d(?: \w+)?\]/, "comment"],
        [/\[[^\]]*\]/, "type"],
        [/\b\d+(?:\.\d+)?\b/, "number"],
      ],
    },
  }, { brackets: [["[", "]"]] });
}

const BY_NAME = {
  dockerfile: "dockerfile", "server.properties": "properties", "eula.txt": "properties", "options.txt": "mcoptions",
  "optionsof.txt": "mcoptions", "optionsshaders.txt": "properties", "latest.log": "mclog", "debug.log": "mclog",
  ".env": "properties", ".editorconfig": "ini", ".gitconfig": "ini",
};
const BY_EXT = {
  json: "json", json5: "json", jsonc: "json", mcmeta: "json", yml: "yaml", yaml: "yaml", toml: "toml",
  properties: "properties", lang: "properties", ini: "ini", cfg: "hocon", conf: "hocon", hocon: "hocon",
  mcfunction: "mcfunction", sk: "skript", log: "mclog", xml: "xml", html: "html", htm: "html", css: "css", scss: "scss", less: "less",
  js: "javascript", mjs: "javascript", cjs: "javascript", ts: "typescript", md: "markdown", sh: "shell", bat: "bat", cmd: "bat",
  ps1: "powershell", java: "java", kt: "kotlin", py: "python", lua: "lua", sql: "sql",
  txt: "plaintext", csv: "plaintext", snbt: "json",
};

/** The language Monaco should use for a file name. */
export function languageOf(name) {
  const base = name.toLowerCase().split("/").pop();
  return BY_NAME[base] || BY_EXT[base.includes(".") ? base.split(".").pop() : ""] || "plaintext";
}
