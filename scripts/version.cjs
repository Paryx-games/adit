// Keeps one version number: the [workspace.package] version in Cargo.toml.
// `check [vX.Y.Z]` fails when anything disagrees with it; `set X.Y.Z` and `bump` change it.
const fs = require("node:fs");
const { execFileSync } = require("node:child_process");
const { createInterface } = require("node:readline");

const VERSION = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.(0|[1-9]\d*))?$/;

function workspaceVersion(manifest) {
  const section = manifest.match(/^\[workspace\.package\][^\n]*\r?\n([^]*?)(?=^\[|(?![^]))/m);
  const found = section && section[1].match(/^version[ \t]*=[ \t]*"([^"\r\n]+)"/m);
  if (!found) throw new Error("Cargo.toml has no [workspace.package] version.");
  return validVersion(found[1]);
}

function validVersion(version) {
  if (!VERSION.test(version)) {
    throw new Error(`"${version}" is not MAJOR.MINOR.PATCH, optionally followed by -alpha.N, -beta.N or -rc.N.`);
  }
  const parts = version.split(/[.-]/).filter((p) => /^\d+$/.test(p));
  if (parts.some((p) => Number(p) > 65535)) throw new Error("Version numbers must be 65535 or less for Windows.");
  return version;
}

function lockVersion(lock, name) {
  const entries = lock.split(/^\[\[package\]\]\r?\n/m).map((e) => e.split(/\r?\n/)).filter(([l]) => l === `name = "${name}"`);
  return entries.length === 1 ? entries[0][1]?.match(/^version = "(.+)"$/)?.[1] : undefined;
}

function check(root = ".", tag) {
  const read = (p) => fs.readFileSync(`${root}/${p}`, "utf8");
  const version = workspaceVersion(read("Cargo.toml"));
  if (tag !== undefined && tag !== `v${version}`) {
    throw new Error(`Tag ${tag} does not match the application version ${version}.`);
  }
  for (const member of ["adit_core/Cargo.toml", "src-tauri/Cargo.toml"]) {
    if (!/^version\.workspace[ \t]*=[ \t]*true[ \t]*$/m.test(read(member))) {
      throw new Error(`${member} must use version.workspace = true.`);
    }
  }
  if (Object.hasOwn(JSON.parse(read("src-tauri/tauri.conf.json")), "version")) {
    throw new Error("tauri.conf.json must not set a version; it inherits Cargo's.");
  }
  const lock = read("Cargo.lock");
  for (const name of ["adit", "adit_core"]) {
    const locked = lockVersion(lock, name);
    if (locked !== version) throw new Error(`Cargo.lock has ${name} ${locked}, expected ${version}. Run cargo update --workspace.`);
  }
  return version;
}

function updateLock(root) {
  execFileSync("cargo", ["update", "--workspace", "--offline"], { cwd: root, stdio: "inherit" });
}

// Changes Cargo.toml and Cargo.lock together, or neither.
function setVersion(root, version, update = updateLock) {
  validVersion(version);
  const paths = ["Cargo.toml", "Cargo.lock"].map((p) => `${root}/${p}`);
  const originals = paths.map((p) => fs.readFileSync(p));
  const manifest = originals[0].toString("utf8");
  const previous = workspaceVersion(manifest);
  const declaration = /^(\[workspace\.package\][^\n]*\n(?:(?!\[)[^\n]*\n)*?version[ \t]*=[ \t]*")[^"\r\n]+/m;
  try {
    fs.writeFileSync(paths[0], manifest.replace(declaration, (_, before) => before + version));
    update(root);
    check(root, `v${version}`);
  } catch (e) {
    paths.forEach((p, i) => fs.writeFileSync(p, originals[i]));
    throw new Error(`${e.message}\nCargo.toml and Cargo.lock were put back.`);
  }
  return previous;
}

function apply(root, version) {
  const previous = setVersion(root, version);
  console.log(`Version ${previous} -> ${version}. Nothing was committed, tagged or pushed.`);
  const changelog = fs.readFileSync(`${root}/CHANGELOG.md`, "utf8");
  if (!changelog.split(/\r?\n/).some((line) => line.trimEnd() === `## v${version}`)) {
    console.log(`CHANGELOG.md has no "## v${version}" section yet. A release needs one.`);
  }
}

async function bump(root) {
  const terminal = createInterface({ input: process.stdin });
  const lines = terminal[Symbol.asyncIterator]();
  const ask = async (question) => {
    process.stdout.write(question);
    return ((await lines.next()).value ?? "").trim();
  };
  try {
    const current = workspaceVersion(fs.readFileSync(`${root}/Cargo.toml`, "utf8"));
    console.log(`Current version: ${current}`);
    const version = validVersion(await ask("New version: "));
    if ((await ask(`Change ${current} to ${version}? [y/N]: `)).toLowerCase() !== "y") {
      console.log("Cancelled. No files changed.");
      return;
    }
    apply(root, version);
  } finally {
    terminal.close();
  }
}

async function main([command, value]) {
  if (command === "check") console.log(`Version ${check(".", value)} is consistent.`);
  else if (command === "set" && value) apply(".", value);
  else if (command === "bump") await bump(".");
  else {
    console.error("Usage: node scripts/version.cjs check [vX.Y.Z] | set X.Y.Z | bump");
    process.exitCode = 2;
  }
}

if (require.main === module) {
  main(process.argv.slice(2)).catch((e) => {
    console.error(e.message);
    process.exitCode = 1;
  });
}

module.exports = { workspaceVersion, lockVersion, check, setVersion };
