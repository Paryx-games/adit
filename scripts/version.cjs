// Keeps one version number: the [workspace.package] version in Cargo.toml.
// `node scripts/version.cjs check [vX.Y.Z]` fails when anything disagrees with it.
const fs = require("node:fs");

const VERSION = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.(0|[1-9]\d*))?$/;

function workspaceVersion(manifest) {
  const section = manifest.match(/^\[workspace\.package\][^\n]*\r?\n([^]*?)(?=^\[|(?![^]))/m);
  const found = section && section[1].match(/^version[ \t]*=[ \t]*"([^"\r\n]+)"/m);
  if (!found) throw new Error("Cargo.toml has no [workspace.package] version.");
  if (!VERSION.test(found[1])) {
    throw new Error(`"${found[1]}" is not MAJOR.MINOR.PATCH, optionally followed by -alpha.N, -beta.N or -rc.N.`);
  }
  const parts = found[1].split(/[.-]/).filter((p) => /^\d+$/.test(p));
  if (parts.some((p) => Number(p) > 65535)) throw new Error("Version numbers must be 65535 or less for Windows.");
  return found[1];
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

if (require.main === module) {
  const [command, tag] = process.argv.slice(2);
  if (command !== "check") {
    console.error("Usage: node scripts/version.cjs check [vX.Y.Z]");
    process.exit(2);
  }
  try {
    console.log(`Version ${check(".", tag)} is consistent.`);
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}

module.exports = { workspaceVersion, lockVersion, check };
