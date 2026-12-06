// Fails when a theme's text colours are under WCAG AA (4.5:1) against its surfaces.
const { readFileSync } = require("node:fs");

function themes(css) {
  const found = {};
  for (const [, name, body] of css.matchAll(/(?:^|\n)(?::root,\s*)?\[data-theme="(\w+)"\]\s*\{([^}]*)\}/g)) {
    found[name] = { ...(found[name] || {}), ...Object.fromEntries([...body.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6})/gi)].map(([, k, v]) => [k, v])) };
  }
  // every theme starts from the dark one and overrides what differs
  for (const name of Object.keys(found)) if (name !== "dark") found[name] = { ...found.dark, ...found[name] };
  return found;
}

const luminance = (hex) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a, b) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

function failures(css) {
  const out = [];
  for (const [name, t] of Object.entries(themes(css))) {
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

module.exports = { themes, ratio, failures };
