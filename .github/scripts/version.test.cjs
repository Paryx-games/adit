const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { workspaceVersion, check, setVersion } = require('../../scripts/version.cjs');
const { failures, channels } = require('../../scripts/contrast.cjs');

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

test('setting the version changes the manifest and lockfile together, or neither', t => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'adit-bump-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const write = (file, text) => {
    fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
    fs.writeFileSync(path.join(root, file), text);
  };
  const read = file => fs.readFileSync(path.join(root, file), 'utf8');
  const lock = v => `[[package]]\nname = "adit"\nversion = "${v}"\n\n[[package]]\nname = "adit_core"\nversion = "${v}"\n`;
  const manifest = v => `[workspace.package]\r\nedition = "2021"\r\nversion = "${v}" # the one version\r\n\r\n[dependencies]\r\nversion = "9.9.9"\r\n`;
  write('Cargo.toml', manifest('1.0.0'));
  write('Cargo.lock', lock('1.0.0'));
  write('adit_core/Cargo.toml', '[package]\nversion.workspace = true\n');
  write('src-tauri/Cargo.toml', '[package]\nversion.workspace = true\n');
  write('src-tauri/tauri.conf.json', '{}');
  const untouched = () => {
    assert.equal(read('Cargo.toml'), manifest('1.0.0'));
    assert.equal(read('Cargo.lock'), lock('1.0.0'));
  };

  assert.throws(() => setVersion(root, 'v1.1.0', () => assert.fail('ran cargo')), /MAJOR/);
  untouched();
  assert.throws(() => setVersion(root, '1.1.0', () => { throw new Error('cargo broke'); }), /cargo broke/);
  untouched();
  assert.throws(() => setVersion(root, '1.1.0', () => write('Cargo.lock', lock('1.0.5'))), /put back/);
  untouched();

  assert.equal(setVersion(root, '1.1.0-rc.1', () => write('Cargo.lock', lock('1.1.0-rc.1'))), '1.0.0');
  assert.equal(read('Cargo.toml'), manifest('1.1.0-rc.1'));
});

test('the shipped version is consistent and every theme keeps readable text', () => {
  check('.');
  assert.deepEqual(failures(fs.readFileSync('src/styles.css', 'utf8')), []);
  const low = ':root,\n[data-theme="dark"] {\n  --s1: #ffffff;\n  --s2: #ffffff;\n  --s3: #ffffff;\n  --s4: #ffffff;\n  --text: #eeeeee;\n  --brand: #ffffff;\n  --on-brand: #ffffff;\n}\n';
  assert.ok(failures(low).length);
});

test('contrast reads OKLCH colours and refuses ones it cannot read', () => {
  assert.deepEqual(channels('oklch(100% 0 0)'), [1, 1, 1]);
  assert.deepEqual(channels('oklch(0% 0 0)'), [0, 0, 0]);
  assert.deepEqual(channels('oklch(77.6% 0.207 150.3)').map(v => Math.round(v * 255)), [0x1b, 0xd9, 0x6a]);
  const theme = (text) => `:root,\n[data-theme="dark"] {\n  --s1: oklch(20% 0 0);\n  --s2: oklch(20% 0 0);\n  --s3: oklch(20% 0 0);\n  --s4: oklch(20% 0 0);\n  --text: ${text};\n  --muted: oklch(90% 0 0);\n  --contrast: oklch(100% 0 0);\n  --brand: oklch(80% 0.2 150);\n  --on-brand: oklch(15% 0 0);\n}\n`;
  assert.deepEqual(failures(theme('oklch(90% 0 0)')), []);
  assert.ok(failures(theme('oklch(30% 0 0)')).some(f => f.includes('text on s1')));
  // a colour written another way must not pass by being skipped
  assert.ok(failures(theme('hsl(0 0% 90%)')).some(f => f.includes('--text is missing')));
});
