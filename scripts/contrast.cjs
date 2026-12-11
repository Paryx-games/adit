// Fails when a theme's text colours are under WCAG AA (4.5:1) against its surfaces.
const { readFileSync } = require("node:fs");

function themes(css) {
  const found = {};
  for (const [, name, body] of css.matchAll(/(?:^|\n)(?::root,\s*)?\[data-theme="(\w+)"\]\s*\{([^}]*)\}/g)) {
    found[name] = { ...(found[name] || {}), ...Object.fromEntries([...body.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6}|oklch\([^)]*\))/gi)].map(([, k, v]) => [k, v])) };
  }
  // every theme starts from the dark one and overrides what differs
  for (const name of Object.keys(found)) if (name !== "dark") found[name] = { ...found.dark, ...found[name] };
  return found;
}

/** A colour as sRGB channels from 0 to 1, from `#rrggbb` or `oklch(L% C H)`. */
function channels(colour) {
  if (colour.startsWith("#")) return [1, 3, 5].map((i) => parseInt(colour.slice(i, i + 2), 16) / 255);
  const m = /^oklch\(\s*([\d.]+)%\s+([\d.]+)\s+([\d.]+)\s*\)$/i.exec(colour);
  if (!m) throw new Error(`Cannot read the colour ${colour}`);
  const [l, c, h] = [m[1] / 100, +m[2], (m[3] * Math.PI) / 180];
  const a = c * Math.cos(h), b = c * Math.sin(h);
  const L = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const M = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const S = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const linear = [
    4.0767416621 * L - 3.3077115913 * M + 0.2309699292 * S,
    -1.2684380046 * L + 2.6097574011 * M - 0.3413193965 * S,
    -0.0041960863 * L - 0.7034186147 * M + 1.707614701 * S,
  ];
  // back through the sRGB curve, rounded to the 8 bits the screen draws
  return linear.map((v) => Math.round(Math.min(Math.max(v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055, 0), 1) * 255) / 255);
}

const luminance = (colour) => {
  const [r, g, b] = channels(colour).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a, b) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

function failures(css) {
  const out = [];
  const all = themes(css);
  if (!Object.keys(all).length) return ["No themes were found"];
  for (const [name, t] of Object.entries(all)) {
    // a colour the reader cannot see is a failure, not a pass
    for (const key of ["s1", "s2", "s3", "s4", "text", "muted", "contrast", "brand", "on-brand"]) if (!t[key]) out.push(`${name}: --${key} is missing or not a colour this check reads`);
    for (const fg of ["text", "muted", "brand-text", "red", "orange", "blue", "purple", "contrast"]) {
      for (const bg of ["s1", "s2", "s3", "s4"]) {
        if (t[fg] && t[bg] && ratio(t[fg], t[bg]) < 4.5) out.push(`${name}: ${fg} on ${bg} is ${ratio(t[fg], t[bg]).toFixed(2)}:1`);
      }
    }
    if (ratio(t["on-brand"], t.brand) < 4.5) out.push(`${name}: on-brand on brand is ${ratio(t["on-brand"], t.brand).toFixed(2)}:1`);
  }
  return out;
}

if (require.main === module) {
  const bad = failures(readFileSync("src/styles.css", "utf8"));
  if (bad.length) {
    console.error(bad.join("\n"));
    process.exit(1);
  }
  console.log("Every theme meets 4.5:1.");
}

module.exports = { themes, ratio, failures, channels };
