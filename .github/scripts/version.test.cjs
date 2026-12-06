const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { workspaceVersion, check } = require('../../scripts/version.cjs');
const { failures } = require('../../scripts/contrast.cjs');

test('version must be a plain release or alpha, beta or rc with Windows-sized numbers', () => {
  const manifest = v => `[workspace]\nmembers = []\n\n[workspace.package]\nversion = "${v}"\nedition = "2021"\n`;
  assert.equal(workspaceVersion(manifest('1.2.3')), '1.2.3');
  assert.equal(workspaceVersion(manifest('0.1.0-rc.2')), '0.1.0-rc.2');
  for (const bad of ['1.2', '01.2.3', '1.2.3-preview.1', '1.2.3+build', '70000.0.0', 'v1.2.3']) {
    assert.throws(() => workspaceVersion(manifest(bad)), undefined, bad);
  }
  assert.throws(() => workspaceVersion('[package]\nversion = "1.0.0"\n'));
});

test('check compares the manifest, members, tauri config, lockfile and tag', t => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'adit-version-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const write = (file, text) => {
    fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
    fs.writeFileSync(path.join(root, file), text);
  };
  const lock = v => `[[package]]\nname = "adit"\nversion = "${v}"\n\n[[package]]\nname = "adit_core"\nversion = "${v}"\n`;
  write('Cargo.toml', '[workspace.package]\nversion = "1.0.0"\n');
  write('adit_core/Cargo.toml', '[package]\nversion.workspace = true\n');
  write('src-tauri/Cargo.toml', '[package]\nversion.workspace = true\n');
  write('src-tauri/tauri.conf.json', '{"productName":"Adit"}');
  write('Cargo.lock', lock('1.0.0'));
  assert.equal(check(root, 'v1.0.0'), '1.0.0');
  assert.throws(() => check(root, 'v1.0.1'), /does not match/);
  write('Cargo.lock', lock('0.9.0'));
  assert.throws(() => check(root), /Cargo\.lock/);
  write('Cargo.lock', lock('1.0.0'));
  write('src-tauri/tauri.conf.json', '{"version":"1.0.0"}');
  assert.throws(() => check(root), /tauri\.conf\.json/);
  write('src-tauri/tauri.conf.json', '{}');
  write('adit_core/Cargo.toml', '[package]\nversion = "1.0.0"\n');
  assert.throws(() => check(root), /version\.workspace/);
});

test('the shipped version is consistent and every theme keeps readable text', () => {
  check('.');
  assert.deepEqual(failures(fs.readFileSync('src/styles.css', 'utf8')), []);
  const low = ':root,\n[data-theme="dark"] {\n  --s1: #ffffff;\n  --s2: #ffffff;\n  --s3: #ffffff;\n  --s4: #ffffff;\n  --text: #eeeeee;\n  --brand: #ffffff;\n  --on-brand: #ffffff;\n}\n';
  assert.ok(failures(low).length);
});
