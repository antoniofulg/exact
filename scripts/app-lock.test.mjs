// What a lock refresh starts Cargo from (scripts/app-shells.mjs `seedLock`, `lockShells`; LLP 1153.003 D1.4, D5.1).
import { test } from 'bun:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, linkSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { pathToFileURL } from 'node:url';
import { delimiter, resolve } from 'node:path';
import { CRATES_IO, GPU_LOCK, lockShells, outsideExact2, seedLock } from './app-shells.mjs';
import { directoryRegistry } from './test-workspace.mjs';

test.skipIf(process.platform === 'win32')('lock resolution keeps the checkout lease and releases the refresh lock (#3684)', () => {
  const dir = realpathSync(mkdtempSync(resolve(tmpdir(), 'exact-lock-scope-')));
  const write = (file, text, options) => writeFileSync(resolve(dir, file), text, options);
  const moduleUrl = new URL('./app-shells.mjs', import.meta.url).href;
  const lockUrl = new URL('../host/web/build-lock.mjs', import.meta.url).href;
  const quote = value => "'" + value.replaceAll("'", "'\\''") + "'";
  try {
    const derived = 'version = 4\n# the derived lock\n';
    const workspace = resolve(dir, '.exact/shells');
    write('app.contract', '');
    write('Cargo.lock', derived);
    write('cargo', `#!/bin/sh\nexec ${quote(process.execPath)} ${quote(resolve(dir, 'probe.mjs'))} "$@"\n`, { mode: 0o755 });
    write('probe.mjs', `
      import assert from 'node:assert/strict';
      import { readFileSync } from 'node:fs';
      import { lockHeld } from ${JSON.stringify(lockUrl)};
      const [verb, ...flags] = process.argv.slice(2);
      assert.equal(readFileSync('Cargo.lock', 'utf8'), ${JSON.stringify(derived)});
      assert.ok(flags.includes('--locked'));
      if (verb === 'metadata') {
        assert.ok(lockHeld('../shells.use.lock', { exclusive: true }));
        assert.ok(!lockHeld('../shells.refresh.lock', { exclusive: true }));
        process.stdout.write('{}');
      } else {
        assert.equal(verb, 'update');
        assert.ok(flags.includes('--workspace'));
        if (flags.includes('--offline')) {
          console.error('no matching package named example found in the offline mode');
          process.exit(1);
        }
      }
    `);
    const driver = `
      import assert from 'node:assert/strict';
      import { readFileSync, rmSync } from 'node:fs';
      import { settleLock } from ${JSON.stringify(moduleUrl)};
      import { resolveApp } from ${JSON.stringify(new URL('./app.mjs', import.meta.url).href)};
      import { lockHeld } from ${JSON.stringify(lockUrl)};
      const users = [resolveApp(process.cwd()), resolveApp(process.cwd())];
      for (const app of users) assert.equal(app.workspace, ${JSON.stringify(workspace)});
      const active = () => lockHeld('.exact/shells.use.lock', { exclusive: true });
      users[0].releaseRust();
      assert.ok(active());
      users[1].releaseRust();
      assert.ok(!active());
      rmSync('Cargo.lock');
      settleLock(process.cwd(), ${JSON.stringify(workspace)}, undefined, { metadata: false });
      assert.equal(readFileSync(${JSON.stringify(resolve(workspace, 'Cargo.lock'))}, 'utf8'), ${JSON.stringify(derived)});
    `;
    const result = spawnSync(process.execPath, ['-e', driver], {
      cwd: dir, env: { ...process.env, PATH: dir + delimiter + process.env.PATH, CARGO_NET_OFFLINE: 'false' }, encoding: 'utf8',
    });
    assert.equal(result.status, 0, result.stdout + result.stderr);
    assert.match(result.stderr, /check its existing lock .*cargo update --workspace --locked/);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

// The registry holds exact2's version of each package, at exact2's checksum, and a later one, which Cargo takes
// for a package no lock holds: only the seed decides between them.
test("a refresh of an app's lock or its GPU lock takes exact2's version of a package new to it, whatever source it holds that name from", () => {
  const sdk = Bun.TOML.parse(readFileSync(resolve(import.meta.dir, '../Cargo.lock'), 'utf8')).package;
  const byName = Map.groupBy(sdk, pkg => pkg.name);
  const [arrives, copied, featured] = sdk.filter(pkg => pkg.source === CRATES_IO && pkg.checksum
    && byName.get(pkg.name).length === 1 && !pkg.dependencies?.length
    && /^\d+\.\d+\.\d+$/.test(pkg.version) && !pkg.version.startsWith('0.0.'));
  const [gpu] = byName.get('exact-gpu');
  assert.ok(featured && !gpu.source, "exact2's lock has three registry packages of one version and no dependencies, and exact-gpu by path");
  const later = version => version.replace(/\d+$/, patch => Number(patch) + 1);

  const dir = realpathSync(mkdtempSync(resolve(tmpdir(), 'exact-app-lock-')));
  const envKeys = ['CARGO_HOME', 'CARGO_NET_OFFLINE', 'CARGO_RESOLVER_LOCKFILE_PATH'];
  const previous = envKeys.map(key => process.env[key]);
  try {
    const { env, manifest, publish } = directoryRegistry(dir);
    for (const key of envKeys.slice(0, 2)) process.env[key] = env[key];
    delete process.env.CARGO_RESOLVER_LOCKFILE_PATH;
    for (const { name, version, checksum } of [arrives, copied, featured]) publish(name, version, '', checksum);
    publish(arrives.name, later(arrives.version));
    publish(copied.name, later(copied.version));
    publish(featured.name, later(featured.version), '\n[features]\nextra = []\n');
    // exact-gpu from the registry, which exact2 holds by path: its lock does not hold this one, so the app captures a lock.
    publish('exact-gpu', gpu.version);

    for (const file of ['Cargo.lock', GPU_LOCK]) {
      const workspace = resolve(dir, `${file}.workspace`), member = resolve(workspace, 'member');
      const pathCrate = resolve(workspace, 'path-crate'), captured = resolve(dir, file);
      mkdirSync(member, { recursive: true });
      mkdirSync(pathCrate);
      writeFileSync(resolve(workspace, 'Cargo.toml'), '[workspace]\nmembers = ["member"]\nresolver = "2"\n');
      writeFileSync(resolve(member, 'lib.rs'), '');
      writeFileSync(resolve(pathCrate, 'lib.rs'), '');
      writeFileSync(resolve(pathCrate, 'Cargo.toml'), manifest(copied.name, copied.version));
      // The captured lock holds `copied` at exact2's version from a path, and exact-gpu from the registry.
      const held = manifest('exact-lock-fixture-app', '0.1.0')
        + `[dependencies]\nexact-gpu = "${gpu.version}"\nlocal-copy = { package = "${copied.name}", path = "../path-crate" }\n`;
      const depends = (dependencies = '') => writeFileSync(resolve(member, 'Cargo.toml'), held + dependencies);
      depends();
      assert.match(lockShells(dir, workspace, captured), /captured \(\d+ packages\); commit it$/, file);

      const registry = `${arrives.name} = "${arrives.version}"\n${copied.name} = "${copied.version}"\n`;
      depends(registry);
      assert.equal(lockShells(dir, workspace, captured), `${captured}: resolved\n${copied.name} ${copied.version} (path) → ${copied.version}, ${copied.version} (path)\nadded ${arrives.name} ${arrives.version}`);
      const text = readFileSync(captured, 'utf8'), packages = Bun.TOML.parse(text).package;
      assert.deepEqual(Object.fromEntries(packages.filter(pkg => pkg.source === CRATES_IO).map(pkg => [pkg.name, pkg.version])),
        { 'exact-gpu': gpu.version, [arrives.name]: arrives.version, [copied.name]: copied.version }, file);
      assert.deepEqual(packages.filter(pkg => !pkg.source).map(pkg => pkg.name).sort(), ['exact-lock-fixture-app', copied.name].sort(), file);
      assert.equal(lockShells(dir, workspace, captured), `${captured}: current; no changes`);
      assert.equal(readFileSync(captured, 'utf8'), text, file);
      // A checkout's CRLF is not a change.
      const crlf = text.replaceAll('\n', '\r\n');
      writeFileSync(captured, crlf);
      assert.equal(lockShells(dir, workspace, captured), `${captured}: current; no changes`);
      assert.equal(readFileSync(captured, 'utf8'), crlf, file);
      writeFileSync(captured, text);

      // exact2's version holds as a captured one does: Cargo refuses a feature it lacks, the refusal says whose
      // version that is, and requiring the version that has the feature takes it.
      depends(`${registry}${featured.name} = { version = "${featured.version}", features = ["extra"] }\n`);
      assert.throws(() => lockShells(dir, workspace, captured), error => error.message.startsWith(`could not resolve ${captured}: `)
        && error.message.includes(`(locked to ${featured.version})`)
        && error.message.endsWith(`is ${file}'s or, for a package new to it, exact2's. Where that version lacks what a manifest asks of it (a feature, say), require a version that has it.`));
      assert.equal(readFileSync(captured, 'utf8'), text, file);
      assert.equal(readFileSync(resolve(workspace, 'Cargo.lock'), 'utf8'), text, file);
      depends(`${registry}${featured.name} = { version = "${later(featured.version)}", features = ["extra"] }\n`);
      assert.equal(lockShells(dir, workspace, captured), `${captured}: resolved\nadded ${featured.name} ${later(featured.version)}`);

      // A lock Cargo's configuration keeps elsewhere is refused, not read from the workspace as if resolved.
      const resolved = readFileSync(captured, 'utf8');
      process.env.CARGO_RESOLVER_LOCKFILE_PATH = resolve(dir, 'elsewhere', 'Cargo.lock');
      assert.throws(() => lockShells(dir, workspace, captured), /^Error: could not resolve .* keeps the lock elsewhere \(`resolver\.lockfile-path`, CARGO_RESOLVER_LOCKFILE_PATH\)/);
      delete process.env.CARGO_RESOLVER_LOCKFILE_PATH;
      assert.equal(readFileSync(captured, 'utf8'), resolved, file);
      assert.equal(readFileSync(resolve(workspace, 'Cargo.lock'), 'utf8'), resolved, file);
    }
  } finally {
    for (const [index, key] of envKeys.entries()) {
      if (previous[index] === undefined) delete process.env[key];
      else process.env[key] = previous[index];
    }
    rmSync(dir, { recursive: true, force: true });
  }
}, 120_000);

const block = (name, version, source = CRATES_IO, dependencies = []) => [
  '[[package]]', `name = "${name}"`, `version = "${version}"`,
  ...(source ? [`source = "${source}"`] : []),
  ...(dependencies.length ? ['dependencies = [', ...dependencies.map(dep => ` "${dep}",`), ']'] : []),
].join('\n');
const unused = '[[patch.unused]]\nname = "unused"\nversion = "1.0.0"\n';
const lock = (...blocks) => `version = 4\n\n${blocks.join('\n\n')}\n\n${unused}`;
const git = 'git+https://example.test/fixture', revision = `#${'a'.repeat(40)}`;

test('a seeded lock names each dependency\'s package where a name has two versions, two sources, or both', () => {
  const own = lock(
    block('app', '1.0.0', '', ['width', 'font', 'gpu', 'glyph', 'missing']),
    block('width', '1.1.0'),
    block('font', '1.0.0', git + revision),
    block('gpu', '1.0.0'),
    block('glyph', '1.0.0', git + revision),
    block('paint', '1.1.0'),
    block('tool', '1.0.5', `${git}-tool#${'b'.repeat(40)}`),
    block('local', '1.1.0', ''),
    block('local', '1.2.0', ''),
  );
  const from = lock(
    block('sdk', '1.0.0', '', ['width 1.0.0', 'width 2.0.0', 'font', 'gpu', 'glyph', 'paint 1.0.0', `paint 1.0.0 (${CRATES_IO})`,
      `tool 1.0.0 (${git}-tool)`, `tool 1.0.0 (${CRATES_IO})`, 'local', 'pinned']),
    block('width', '1.0.0'),
    block('width', '2.0.0'),
    block('font', '2.0.0'),
    block('gpu', '1.0.0', ''),
    block('glyph', '1.0.0'),
    block('paint', '1.0.0', ''),
    block('paint', '1.0.0'),
    block('tool', '1.0.0', `${git}-tool${revision}`),
    block('tool', '1.0.0'),
    block('local', '1.1.0', ''),
    block('pinned', '1.0.0', `${git}-pinned${revision}`),
  );
  const crlf = text => text.replaceAll('\n', '\r\n');
  const seeded = seedLock(crlf(own), crlf(from));
  assert.doesNotMatch(seeded, /\r/);
  const packages = Bun.TOML.parse(seeded).package, dependencies = name => packages.find(pkg => pkg.name === name).dependencies;
  // A held version stays (width 1.1.0, paint 1.1.0), as does a held revision of a git source (tool 1.0.5), which an
  // entry names without the revision, and an entry keeps the very package it named where the lock holds it (local 1.1.0).
  assert.deepEqual(dependencies('app'), ['width 1.1.0', 'font 1.0.0', `gpu 1.0.0 (${CRATES_IO})`, `glyph 1.0.0 (${git})`, 'missing']);
  assert.deepEqual(dependencies('sdk'),
    ['width 1.1.0', 'width 2.0.0', 'font 2.0.0', 'gpu 1.0.0', `glyph 1.0.0 (${CRATES_IO})`, 'paint 1.0.0', 'paint 1.1.0',
      'tool 1.0.5', 'tool 1.0.0', 'local 1.1.0', 'pinned']);
  assert.deepEqual(packages.filter(pkg => pkg.name === 'tool').map(pkg => pkg.source), [`${git}-tool#${'b'.repeat(40)}`, CRATES_IO]);
  assert.equal(packages.find(pkg => pkg.name === 'pinned').source, `${git}-pinned${revision}`);
  // The packages stay ahead of the lock's other table, so the seeded lock seeds another with all of them.
  assert.ok(seeded.lastIndexOf('[[package]]') < seeded.indexOf('[[patch.unused]]'));
  assert.equal(seeded.split(unused).length, 2);
  assert.equal(Bun.TOML.parse(seedLock(lock(block('game', '1.0.0', '')), seeded)).package.length, packages.length + 1);
});

test('a lock that lacks nothing of the seed is returned as it was', () => {
  const own = lock(block('kept', '1.1.0'));
  assert.equal(seedLock(own, lock(block('kept', '1.0.0'))), own);
});

test('a registry package exact2\'s lock does not hold is outside it though a path package has its name', () => {
  const sdk = lock(block('shared', '1.0.0'));
  const own = lock(block('app', '1.0.0', ''), block('shared', '2.0.0', ''), block('shared', '1.0.1'), block('held', '1.0.0', ''));
  assert.deepEqual(outsideExact2(own, sdk), [`shared 1.0.1 ${CRATES_IO}`]);
});

test('bakeWatchEnv names the lock file bake/src/compat.rs `lockfile` picks; a receipt is stale once CARGO_RESOLVER_LOCKFILE_PATH is spelled otherwise, set empty or unset', async () => {
  const { bakeWatchEnv, pendingBuildInputs } = await import('./app.mjs'), { env } = process, saved = env.CARGO_RESOLVER_LOCKFILE_PATH;
  const root = realpathSync(mkdtempSync(resolve(tmpdir(), 'exact-watch-lock-'))), app = resolve(root, 'sub/app');
  const [own, shells, sub, outer] = ['Cargo.lock', '.exact/shells/Cargo.lock', '../Cargo.lock', '../../Cargo.lock'].map(path => resolve(app, path));
  try {
    mkdirSync(resolve(app, '.exact/shells'), { recursive: true });
    // The fixture's own outermost lock first, so that none above the temporary directory is reached.
    for (const lock of [outer, sub, shells, own]) assert.equal((writeFileSync(lock, 'version = 4\n'), bakeWatchEnv({ dir: app, manifest: {} })).EXACT_APP_LOCK, lock);
    const stale = lockOverride => pendingBuildInputs({ binary: { inputs: [], missing: [], directories: [], watchOutputs: [], lockOverride } });
    // Cargo reads a relative path from the app's workspace, not this process's directory; a receipt from before has none.
    const values = [null, '', 'pin/Cargo.lock', resolve('pin/Cargo.lock')];
    for (const named of values) {
      if (named === null) delete env.CARGO_RESOLVER_LOCKFILE_PATH; else env.CARGO_RESOLVER_LOCKFILE_PATH = named;
      assert.deepEqual([undefined, ...values].map(stale), [null, ...values].map(value => value === named ? [] : ['CARGO_RESOLVER_LOCKFILE_PATH']));
    }
  } finally {
    rmSync(root, { recursive: true, force: true });
    if (saved === undefined) delete env.CARGO_RESOLVER_LOCKFILE_PATH; else env.CARGO_RESOLVER_LOCKFILE_PATH = saved;
  }
});

test('completeBuild on a linked-plan bake reads exact-compat-input directives from <baked>/rust-output.txt', async () => {
  const { completeBuild, pendingBuildInputs } = await import('./app.mjs');
  const root = realpathSync(mkdtempSync(resolve(tmpdir(), 'exact-linked-compat-')));
  const saved = process.env.CARGO_RESOLVER_LOCKFILE_PATH;
  delete process.env.CARGO_RESOLVER_LOCKFILE_PATH;
  try {
    const appDir = resolve(root, 'app'), wsDir = resolve(root, 'ws'), hostDir = resolve(wsDir, 'host');
    const bakerCwd = resolve(root, 'baker-cwd'), targetDir = resolve(root, 'target');
    const bakeOut = resolve(root, 'bake-out'), baked = resolve(bakeOut, 'android-aarch64-linux-android.baked');
    const target = 'aarch64-linux-android';
    const rootBuild = resolve(targetDir, target, 'host-dev/build/host-pkg/0123456789abcdef');
    const rootOutput = resolve(rootBuild, 'out'), rootRun = resolve(rootBuild, 'run');
    const scriptBuild = resolve(targetDir, 'host-dev/build/host-pkg/fedcba9876543210/out');
    for (const d of [appDir, hostDir, resolve(wsDir, 'member'), bakerCwd, rootOutput, rootRun, scriptBuild, baked]) mkdirSync(d, { recursive: true });
    writeFileSync(resolve(appDir, 'app.json'), JSON.stringify({ app: { id: 'com.exact.linked', name: 'Linked' } }));
    writeFileSync(resolve(wsDir, 'Cargo.toml'), '[workspace]\nmembers = ["host", "member"]\n');
    writeFileSync(resolve(wsDir, 'Cargo.lock'), 'version = 4\n');
    const hostManifest = resolve(hostDir, 'Cargo.toml'), hostSrc = resolve(hostDir, 'lib.rs'), scriptSrc = resolve(hostDir, 'build.rs');
    const memberManifest = resolve(wsDir, 'member/Cargo.toml'), linkTargetA = resolve(root, 'a.toml'), linkTargetB = resolve(root, 'b.toml');
    const linkManifest = resolve(wsDir, 'linked.toml'), absentLock = resolve(appDir, 'Cargo.lock');
    const relFromCwd = '../ws/member/Cargo.toml', relFromRoot = '../member/Cargo.toml';
    writeFileSync(hostManifest, '[package]\nname = "host-pkg"\nversion = "0.1.0"\n');
    writeFileSync(hostSrc, ''); writeFileSync(scriptSrc, 'fn main() {}\n');
    writeFileSync(memberManifest, '[package]\nname = "member"\nversion = "0.1.0"\n');
    writeFileSync(linkTargetA, '[package]\nname = "link"\n'); writeFileSync(linkTargetB, '[package]\nname = "link"\n# edited\n');
    if (process.platform !== 'win32') symlinkSync(linkTargetA, linkManifest); else writeFileSync(linkManifest, '[package]\nname = "link"\n');
    const libOut = resolve(targetDir, target, 'host-dev/build/host-pkg/0123456789abcdef/out/libhost_pkg.so');
    const libDep = resolve(targetDir, target, 'host-dev/build/host-pkg/0123456789abcdef/out/host_pkg.d');
    const scriptOut = resolve(scriptBuild, 'build_script_build');
    const scriptDep = resolve(scriptBuild, 'build_script_build.d');
    writeFileSync(libOut, 'so'); writeFileSync(libDep, `${libDep}: ${hostSrc}\n`);
    writeFileSync(scriptOut, 'bin'); writeFileSync(scriptDep, `${scriptDep}: ${scriptSrc}\n`);
    // Cargo's stdout has non-warning directives stripped (as `take_linked` does on Apple).
    writeFileSync(resolve(rootRun, 'stdout'), 'cargo:warning=linked\n');
    writeFileSync(resolve(baked, 'app.plan'), 'plan');
    writeFileSync(resolve(baked, 'artifacts.json'), JSON.stringify({ version: 1, artifacts: [], sources: {} }));
    writeFileSync(resolve(baked, 'compat.json'), JSON.stringify({
      id: 'a'.repeat(32), target, inputs: { app: 'com.exact.linked', platform: 'android', store: { L: '0' }, keys: null },
      delivery: {}, embedded: { trust: 'development' },
    }));
    const rootPkg = { id: 'host-pkg', name: 'host-pkg', version: '0.1.0', source: null, manifest_path: hostManifest,
      targets: [{ kind: ['cdylib'], name: 'host_pkg', src_path: hostSrc }, { kind: ['custom-build'], name: 'build-script-build', src_path: scriptSrc }] };
    const metadata = { workspace_root: wsDir, target_directory: targetDir, build_directory: targetDir, packages: [rootPkg] };
    const graph = { metadata, packages: new Map([[rootPkg.id, rootPkg]]), root: rootPkg, roles: new Map([[rootPkg.id, new Set([target, 'host'])]]), cargoGraphs: new Map([[wsDir, metadata]]) };
    const cargo = { workspace: wsDir, metadata };
    const messages = [
      { reason: 'compiler-artifact', package_id: rootPkg.id, target: { kind: ['custom-build'], name: 'build-script-build', src_path: scriptSrc }, filenames: [scriptOut], executable: scriptOut, features: [], profile: {}, cargo },
      { reason: 'build-script-executed', package_id: rootPkg.id, out_dir: rootOutput, cfgs: [], linked_libs: [], linked_paths: [], env: [], cargo },
      { reason: 'compiler-artifact', package_id: rootPkg.id, target: { kind: ['cdylib'], name: 'host_pkg', src_path: hostSrc }, filenames: [libOut], features: [], profile: {}, cargo },
    ];
    const app = { id: 'com.exact.linked', name: 'linked', dir: appDir, workspace: wsDir, target: targetDir, manifest: { app: { id: 'com.exact.linked', name: 'Linked' } } };
    const env = { ...process.env, EXACT_BAKED: baked, EXACT_BAKE_OUTPUT: bakeOut, EXACT_UPDATE_TRUST: 'development' };

    // Case 1: `rust-baker.json` supplies `cwd` for relative `exact-compat-input` directives.
    writeFileSync(resolve(baked, 'rust-baker.json'), JSON.stringify({ cwd: bakerCwd }));
    writeFileSync(resolve(baked, 'rust-output.txt'), [
      `cargo:metadata=exact-compat-input=${relFromCwd}`,
      `cargo:metadata=exact-compat-input=${absentLock}`,
      `cargo:metadata=exact-compat-input=${linkManifest}`,
    ].join('\n') + '\n');
    const receipt = completeBuild(app, 'android', target, graph, messages, [{ package: rootPkg.id, name: 'host_pkg' }], env);
    assert.ok(receipt.binary.inputs.some(file => file.path === memberManifest), 'member manifest recorded in binary.inputs');
    assert.ok(receipt.binary.missing.includes(absentLock), 'absent higher-priority lock recorded in binary.missing');
    assert.ok(receipt.binary.sourceInputs.files.some(file => file.path === 'member/Cargo.toml'), 'member manifest in signed binary.sourceInputs');
    assert.ok(receipt.binary.sourceInputs.absent.some(entry => entry.root === 'app' && entry.path === 'Cargo.lock'), 'absent lock in signed binary.sourceInputs');
    if (process.platform !== 'win32') assert.ok(receipt.binary.links.some(link => link.path === linkManifest), 'symlink recorded in binary.links');
    assert.deepEqual(pendingBuildInputs(receipt), []);
    writeFileSync(memberManifest, '[package]\nname = "member"\nversion = "0.2.0"\n');
    assert.ok(pendingBuildInputs(receipt).some(entry => entry.includes('member/Cargo.toml')));
    writeFileSync(memberManifest, '[package]\nname = "member"\nversion = "0.1.0"\n');
    assert.deepEqual(pendingBuildInputs(receipt), []);
    writeFileSync(absentLock, 'version = 4\n');
    assert.ok(pendingBuildInputs(receipt).includes(absentLock));
    rmSync(absentLock);
    assert.deepEqual(pendingBuildInputs(receipt), []);
    if (process.platform !== 'win32') {
      rmSync(linkManifest); symlinkSync(linkTargetB, linkManifest);
      assert.ok(pendingBuildInputs(receipt).length > 0);
      rmSync(linkManifest); symlinkSync(linkTargetA, linkManifest);
      assert.deepEqual(pendingBuildInputs(receipt), []);
    }

    // Case 2: without `rust-baker.json`, relative paths resolve against `dirname(graph.root.manifest_path)`.
    rmSync(resolve(baked, 'rust-baker.json'));
    writeFileSync(resolve(baked, 'rust-output.txt'), `cargo:metadata=exact-compat-input=${relFromRoot}\n`);
    const fallback = completeBuild(app, 'android', target, graph, messages, [{ package: rootPkg.id, name: 'host_pkg' }], env);
    assert.ok(fallback.binary.inputs.some(file => file.path === memberManifest), 'fallback base resolves relative path');
  } finally {
    rmSync(root, { recursive: true, force: true });
    if (saved === undefined) delete process.env.CARGO_RESOLVER_LOCKFILE_PATH; else process.env.CARGO_RESOLVER_LOCKFILE_PATH = saved;
  }
});

test('cargoInputPaths strips CRLF line endings and cargoBakeInputs detects ordinary-directory-to-symlink swaps at older mtimes', async () => {
  const { cargoBakeInputs, cargoInputPaths } = await import('./cargo-dep-info.mjs');
  const root = realpathSync(mkdtempSync(resolve(tmpdir(), 'exact-bake-symlink-')));
  try {
    const out = resolve(root, 'target/build/host/hash/out'), runDir = resolve(root, 'target/build/host/hash/run');
    const hostDir = resolve(root, 'host'), memberDir = resolve(root, 'member'), oldCopy = resolve(root, 'old-member');
    for (const d of [out, runDir, hostDir, memberDir, oldCopy]) mkdirSync(d, { recursive: true });
    const memberManifest = resolve(memberDir, 'Cargo.toml'), oldManifest = resolve(oldCopy, 'Cargo.toml');
    writeFileSync(memberManifest, '[package]\nname = "m"\nversion = "0.1.0"\n');
    writeFileSync(oldManifest, '[package]\nname = "m"\nversion = "0.2.0"\n');
    utimesSync(oldManifest, new Date(1_600_000_000_000), new Date(1_600_000_000_000));
    const stdout = `cargo:rerun-if-changed=${memberManifest}\r\ncargo:metadata=exact-compat-input=${memberManifest}\r\n`;
    assert.deepEqual(cargoInputPaths(stdout, hostDir), [memberManifest]);
    if (process.platform === 'win32') return;
    writeFileSync(resolve(runDir, 'stdout'), stdout);
    const pkg = { id: 'host', manifest_path: resolve(hostDir, 'Cargo.toml'), targets: [{ kind: ['custom-build'] }] };
    const env = { CARGO_TARGET_DIR: resolve(root, 'target') };
    const messages = [{ reason: 'build-script-executed', package_id: 'host', out_dir: out }];
    cargoBakeInputs(pkg, 'x86_64-unknown-linux-gnu', 'dev', env)(messages);
    const warm = env.EXACT_BAKE_INPUTS;
    cargoBakeInputs(pkg, 'x86_64-unknown-linux-gnu', 'dev', env);
    assert.equal(env.EXACT_BAKE_INPUTS, warm, 'unchanged directory stays warm');
    rmSync(memberDir, { recursive: true, force: true });
    symlinkSync(oldCopy, memberDir, 'dir');
    cargoBakeInputs(pkg, 'x86_64-unknown-linux-gnu', 'dev', env);
    assert.notEqual(env.EXACT_BAKE_INPUTS, warm, 'replacing ordinary directory with older-mtime symlink changes revision');
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test.skipIf(process.platform === 'win32')('streamCandidates runs exact-bake compat in app.workspace and forwards dataCrate hostFeatures, buildHost and wholeLock', async () => {
  const { streamCandidates } = await import('./publisher.mjs');
  const { cohortReceipt } = await import('./deploy-heads.mjs');
  const root = realpathSync(mkdtempSync(resolve(tmpdir(), 'exact-snap-compat-')));
  try {
    const appDir = resolve(root, 'app'), wsDir = resolve(root, 'app/.exact/shells'), targetDir = resolve(root, 'target'), logFile = resolve(root, 'calls.jsonl');
    const fakeTool = resolve(root, 'fake-bake.mjs');
    mkdirSync(wsDir, { recursive: true });
    mkdirSync(targetDir, { recursive: true });
    writeFileSync(resolve(appDir, 'app.json'), JSON.stringify({ app: { id: 'com.exact.snap', name: 'Snap' } }));
    writeFileSync(fakeTool, `#!/usr/bin/env bun
import { appendFileSync } from 'node:fs';
const args = process.argv.slice(2);
if (args[0] === 'compat') {
  appendFileSync(${JSON.stringify(logFile)}, JSON.stringify({ cwd: process.cwd(), args }) + '\\n');
  const hfIdx = args.indexOf('--host-features');
  const hf = hfIdx >= 0 ? (args[hfIdx + 1] ? args[hfIdx + 1].split(',') : []) : undefined;
  const bhIdx = args.indexOf('--build-host');
  const bh = bhIdx >= 0 ? args[bhIdx + 1] : undefined;
  const whole = args.includes('--whole-lock');
  const fallback = whole || hf?.includes('unsum');
  const hostless = hf?.includes('hostless');
  const dataCrate = { tree: 't', ...(fallback ? { lockfile: 'l' } : { resolve: 'r' }), ...(bh !== undefined && !hostless ? { buildHost: bh } : {}), ...(whole ? { wholeLock: true } : {}), ...(hf !== undefined ? { hostFeatures: hf } : {}) };
  process.stdout.write(JSON.stringify({ id: 'a'.repeat(32), target: args[args.indexOf('--target') + 1], ...(bh !== undefined ? { buildHost: bh } : {}), inputs: { platform: 'linux', rustMode: 'off', dataCrate } }));
} else if (args[0] === 'graph') {
  process.stdout.write(JSON.stringify({ version: 1, artifacts: [{ name: 'app.plan', requires: {} }], sources: {} }));
}
`);
    chmodSync(fakeTool, 0o755);
    const app = { id: 'com.exact.snap', name: 'snap', dir: appDir, workspace: wsDir, target: resolve(root, 'target'),
      manifest: { app: { id: 'com.exact.snap', name: 'Snap' } }, crate: p => `snap-${p}` };
    const mkStream = (id, dc, extraCompat = {}) => ({
      stream: { channel: 'prod', compatibilityId: id }, head: null, platform: 'linux', recovered: false,
      build: { graph: { artifacts: [] } },
      cohort: cohortReceipt({
        version: 1, graph: { version: 1, sources: {} }, binary: { sha256: 'b'.repeat(64) },
        compat: { id, target: 'x86_64-unknown-linux-gnu', ...extraCompat, inputs: {
          platform: 'linux', rustMode: 'off',
          dataCrate: { tree: 't', ...dc },
        } },
      }),
    });
    const found = [
      mkStream('1'.repeat(32), { resolve: 'r', buildHost: 'aarch64-apple-darwin', hostFeatures: ['base', 'default', 'extra'] }),
      mkStream('2'.repeat(32), { resolve: 'r', buildHost: 'x86_64-unknown-linux-gnu', hostFeatures: [] }),
      mkStream('3'.repeat(32), { resolve: 'r', buildHost: 'x86_64-unknown-linux-gnu' }),
      mkStream('4'.repeat(32), { lockfile: 'l', buildHost: 'aarch64-apple-darwin', hostFeatures: ['base', 'default', 'unsum'] }),
      mkStream('5'.repeat(32), { lockfile: 'l', wholeLock: true }),
      mkStream('6'.repeat(32), { resolve: 'r', hostFeatures: ['hostless'] }, {
        buildHost: 'aarch64-apple-darwin',
        targetCfg: { add: ['with_codec'] },
        linksOverrides: ['x86_64-unknown-linux-gnu:sqlite3'],
      }),
    ];
    assert.equal(found[5].cohort.compat.buildHost, 'aarch64-apple-darwin');
    assert.deepEqual(found[5].cohort.compat.targetCfg, { add: ['with_codec'] });
    assert.deepEqual(found[5].cohort.compat.linksOverrides, ['x86_64-unknown-linux-gnu:sqlite3']);
    const snapshot = { bundle: { plan: { bytes: Buffer.from('plan') }, assets: [] } };
    const updates = await streamCandidates(app, null, found, process.env, { snapshot, tools: { graph: fakeTool } });
    assert.equal(updates.length, 6);
    assert.deepEqual(updates.map(u => u.superseded), [[], [], [], [], [], []]);
    const calls = readFileSync(logFile, 'utf8').trim().split('\n').map(line => JSON.parse(line));
    assert.equal(calls.length, 6);
    for (const call of calls) assert.equal(realpathSync(call.cwd), wsDir);
    assert.deepEqual(calls[0].args.slice(calls[0].args.indexOf('--host-features'), calls[0].args.indexOf('--host-features') + 2), ['--host-features', 'base,default,extra']);
    assert.deepEqual(calls[0].args.slice(calls[0].args.indexOf('--build-host'), calls[0].args.indexOf('--build-host') + 2), ['--build-host', 'aarch64-apple-darwin']);
    assert.equal(calls[0].args.includes('--whole-lock'), false);
    assert.equal(calls[0].args.includes('--target-cfg'), false);
    assert.deepEqual(calls[0].args.slice(calls[0].args.indexOf('--links-overrides'), calls[0].args.indexOf('--links-overrides') + 2), ['--links-overrides', '[]']);
    assert.deepEqual(calls[1].args.slice(calls[1].args.indexOf('--host-features'), calls[1].args.indexOf('--host-features') + 2), ['--host-features', '']);
    assert.equal(calls[2].args.includes('--host-features'), false);
    assert.deepEqual(calls[2].args.slice(calls[2].args.indexOf('--build-host'), calls[2].args.indexOf('--build-host') + 2), ['--build-host', 'x86_64-unknown-linux-gnu']);
    assert.deepEqual(calls[3].args.slice(calls[3].args.indexOf('--host-features'), calls[3].args.indexOf('--host-features') + 2), ['--host-features', 'base,default,unsum']);
    assert.deepEqual(calls[3].args.slice(calls[3].args.indexOf('--build-host'), calls[3].args.indexOf('--build-host') + 2), ['--build-host', 'aarch64-apple-darwin']);
    assert.equal(calls[3].args.includes('--whole-lock'), false);
    assert.equal(calls[4].args.includes('--whole-lock'), true);
    assert.equal(calls[4].args.includes('--build-host'), false);
    assert.equal(calls[4].args.includes('--links-overrides'), false);
    assert.deepEqual(calls[5].args.slice(calls[5].args.indexOf('--build-host'), calls[5].args.indexOf('--build-host') + 2), ['--build-host', 'aarch64-apple-darwin']);
    assert.deepEqual(calls[5].args.slice(calls[5].args.indexOf('--target-cfg'), calls[5].args.indexOf('--target-cfg') + 2), ['--target-cfg', '{"add":["with_codec"]}']);
    assert.deepEqual(calls[5].args.slice(calls[5].args.indexOf('--links-overrides'), calls[5].args.indexOf('--links-overrides') + 2), ['--links-overrides', '["x86_64-unknown-linux-gnu:sqlite3"]']);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('lockReadingInputs finds rustc dep-info and non-root build-script lock reads, and cargoBakeInputs keeps wholeLock while they are unchanged', async () => {
  const { cargoBakeInputs, lockReadingInputs } = await import('./cargo-dep-info.mjs');
  const root = realpathSync(mkdtempSync(resolve(tmpdir(), 'exact-unit-lock-')));
  try {
    const ws = resolve(root, 'ws'), lock = resolve(ws, 'Cargo.lock');
    const dataSrc = resolve(ws, 'data/src/lib.rs'), hostOut = resolve(ws, 'target/debug/build/host/0123456789abcdef/out');
    const dataOut = resolve(ws, 'target/debug/build/data/abcdef0123456789/out');
    for (const d of [resolve(ws, 'data/src'), resolve(ws, 'host'), hostOut, resolve(hostOut, '../run'), dataOut, resolve(dataOut, '../run')]) mkdirSync(d, { recursive: true });
    writeFileSync(lock, 'version = 4\n');
    writeFileSync(dataSrc, 'pub const L: &str = include_str!("../../Cargo.lock");\n');
    writeFileSync(resolve(ws, 'data/Cargo.toml'), '[package]\nname = "data"\nversion = "0.1.0"\n');
    writeFileSync(resolve(ws, 'host/Cargo.toml'), '[package]\nname = "host"\nversion = "0.1.0"\n');
    const rlib = resolve(dataOut, 'libdata.rlib'), dep = resolve(dataOut, 'data.d');
    writeFileSync(rlib, '');
    writeFileSync(dep, `${dep}: ${dataSrc}\n`);
    writeFileSync(resolve(hostOut, '../run/stdout'), `cargo:rerun-if-changed=${lock}\ncargo:rerun-if-changed=${dataSrc}\n`);
    writeFileSync(resolve(dataOut, '../run/stdout'), 'cargo:rerun-if-changed=src/lib.rs\n');
    const metadata = {
      workspace_root: ws, target_directory: resolve(ws, 'target'), build_directory: resolve(ws, 'target'),
      packages: [
        { id: 'host', name: 'host', manifest_path: resolve(ws, 'host/Cargo.toml'), targets: [{ kind: ['custom-build'] }] },
        { id: 'data', name: 'data', manifest_path: resolve(ws, 'data/Cargo.toml'), targets: [{ kind: ['lib'] }] },
      ],
    };
    const artifact = { reason: 'compiler-artifact', package_id: 'data', target: { kind: ['lib'], name: 'data', src_path: dataSrc }, filenames: [rlib] };
    const hostScript = { reason: 'build-script-executed', package_id: 'host', out_dir: hostOut };
    const dataScript = { reason: 'build-script-executed', package_id: 'data', out_dir: dataOut };
    const readers = () => lockReadingInputs([artifact, hostScript, dataScript], ws, metadata, [lock], 'host');
    const dataWatches = text => writeFileSync(resolve(dataOut, '../run/stdout'), text);
    // The root's own build script watching Cargo.lock is the bake itself, not a reader.
    assert.equal(readers(), null);
    writeFileSync(dep, `${dep}: ${dataSrc} data/src/../../Cargo.lock\n`);
    assert.ok(readers().includes(dataSrc));
    if (process.platform !== 'win32') {
      const link = resolve(ws, 'data/embedded.txt');
      symlinkSync(lock, link);
      writeFileSync(dep, `${dep}: ${dataSrc} ${link}\n`);
      assert.ok(readers().includes(link));
      rmSync(link);
      // Hard link to `Cargo.lock`: detected via filesystem identity in dep-info,
      // direct build-script watch, and watched directory search, while omitting
      // the hard link itself from `readers` so in-place lock edits stay warm.
      const hard = resolve(ws, 'alias');
      linkSync(lock, hard);
      writeFileSync(dep, `${dep}: ${dataSrc} alias\n`);
      const hardFound = readers();
      assert.ok(hardFound?.includes(dataSrc), `expected source in ${JSON.stringify(hardFound)}`);
      assert.ok(!hardFound?.includes(hard), `hard link to lock must not enter readers: ${JSON.stringify(hardFound)}`);
      writeFileSync(dep, `${dep}: ${dataSrc}\n`);
      dataWatches('cargo:rerun-if-changed=../alias\n');
      assert.ok(readers()?.includes(resolve(ws, 'data/Cargo.toml')), 'direct watch on hard link detected');
      const sub = resolve(ws, 'data/hard-sub');
      mkdirSync(sub, { recursive: true });
      linkSync(lock, resolve(sub, 'copy.txt'));
      dataWatches('cargo:rerun-if-changed=hard-sub\n');
      assert.notEqual(readers(), null, 'hard link inside watched directory detected');
      rmSync(sub, { recursive: true, force: true });
      rmSync(hard);
    }
    writeFileSync(dep, `${dep}: ${dataSrc}\n`);
    dataWatches('cargo:rerun-if-changed=../Cargo.lock\n');
    assert.ok(readers().includes(resolve(ws, 'data/Cargo.toml')));
    // Cargo watches a directory recursively: `..` holds the lock.
    dataWatches('cargo:rerun-if-changed=..\n');
    assert.notEqual(readers(), null);
    // Without a rerun directive Cargo watches the package: only a lock in it is a read.
    dataWatches('');
    assert.equal(readers(), null);
    // `--no-deps` metadata lacks a dependency: a path package's id names its directory, and any other's is a download.
    const unlisted = (package_id, text) => {
      const out = resolve(ws, `target/debug/build/${package_id.length}/out`);
      mkdirSync(resolve(out, '../run'), { recursive: true });
      writeFileSync(resolve(out, '../run/stdout'), text);
      return lockReadingInputs([{ reason: 'build-script-executed', package_id, out_dir: out }], ws, metadata, [lock], 'host');
    };
    assert.equal(unlisted('registry+https://github.com/rust-lang/crates.io-index#cc@1.2.0', ''), null);
    assert.equal(unlisted('registry+https://github.com/rust-lang/crates.io-index#cc@1.2.0', 'cargo:rerun-if-changed=..\n'), null);
    assert.deepEqual(unlisted(`path+${pathToFileURL(resolve(ws, 'data'))}#0.1.0`, 'cargo:rerun-if-changed=..\n'), [resolve(ws, 'data/Cargo.toml')]);
    if (process.platform !== 'win32') {
      // The file system follows `link` before `..`: lexically this names the workspace lock.
      const elsewhere = resolve(root, 'elsewhere/a/b');
      mkdirSync(elsewhere, { recursive: true });
      writeFileSync(resolve(root, 'Cargo.lock'), 'another lock\n');
      const dirLink = resolve(ws, 'data/src/link');
      symlinkSync(elsewhere, dirLink, 'dir');
      dataWatches('cargo:rerun-if-changed=src/lib.rs\n');
      writeFileSync(dep, `${dep}: ${dataSrc} data/src/link/../../../Cargo.lock\n`);
      assert.equal(readers(), null);
      rmSync(dirLink);
      symlinkSync(resolve(ws, 'host'), dirLink, 'dir');
      writeFileSync(dep, `${dep}: ${dataSrc} data/src/link/../Cargo.lock\n`);
      const found = readers();
      assert.ok(found?.includes(dataSrc) && found.includes(dirLink), `expected the source and the link in ${JSON.stringify(found)}`);
      writeFileSync(dep, `${dep}: ${dataSrc}\n`);
      dataWatches('cargo:rerun-if-changed=src/link/..\n');
      assert.notEqual(readers(), null);
      // A link to the lock inside a watched directory.
      symlinkSync(lock, resolve(ws, 'data/Cargo.lock'));
      dataWatches('cargo:rerun-if-changed=.\n');
      assert.notEqual(readers(), null);
      rmSync(resolve(ws, 'data/Cargo.lock'));
      rmSync(dirLink);
    }
    // A watched directory too deep to search counts as a read.
    const deep = resolve(ws, 'data/assets');
    mkdirSync(resolve(deep, ...Array(65).fill('d')), { recursive: true });
    dataWatches('cargo:rerun-if-changed=assets\n');
    assert.notEqual(readers(), null);
    rmSync(resolve(deep, ...Array(60).fill('d')), { recursive: true });
    assert.equal(readers(), null);
    rmSync(deep, { recursive: true });

    // A missing `rerun-if-changed` forces unconditional Cargo reruns (unknown
    // actual reads) and retains whole lock; optional metadata watches do not.
    dataWatches('cargo:rerun-if-changed=force-rerun-missing\n');
    const missingFound = readers();
    assert.ok(missingFound?.includes(resolve(ws, 'data/force-rerun-missing')));
    dataWatches('cargo:metadata=exact-optional-input=absent.forma\ncargo:rerun-if-changed=src/lib.rs\n');
    assert.equal(readers(), null);

    // Vendored/registry package absent from `--no-deps` metadata resolves
    // relative watches through `compiler-artifact.manifest_path`.
    const vendoredDir = resolve(ws, 'vendor/reader'), vendoredOut = resolve(ws, 'target/debug/build/reader/out');
    for (const d of [vendoredDir, vendoredOut, resolve(vendoredOut, '../run')]) mkdirSync(d, { recursive: true });
    writeFileSync(resolve(vendoredDir, 'Cargo.toml'), '[package]\nname = "reader"\nversion = "0.1.0"\n');
    writeFileSync(resolve(vendoredDir, 'build.rs'), 'fn main() {}\n');
    writeFileSync(resolve(vendoredOut, '../run/stdout'), 'cargo:rerun-if-changed=../../Cargo.lock\n');
    const vendoredId = 'registry+https://github.com/rust-lang/crates.io-index#reader@0.1.0';
    const vendoredFound = lockReadingInputs([
      { reason: 'compiler-artifact', package_id: vendoredId, manifest_path: resolve(vendoredDir, 'Cargo.toml'), target: { kind: ['custom-build'], src_path: resolve(vendoredDir, 'build.rs') }, filenames: [] },
      { reason: 'build-script-executed', package_id: vendoredId, out_dir: vendoredOut },
    ], ws, metadata, [lock], 'host');
    assert.ok(vendoredFound?.includes(resolve(vendoredDir, 'Cargo.toml')));
    assert.ok(vendoredFound?.includes(resolve(vendoredDir, 'build.rs')));

    // Path package IDs containing `)` (Cargo v2 format) and legacy parenthesized IDs.
    const parenDir = resolve(ws, 'my (dir)'), parenOut = resolve(ws, 'target/debug/build/paren/out');
    for (const d of [parenDir, parenOut, resolve(parenOut, '../run')]) mkdirSync(d, { recursive: true });
    writeFileSync(resolve(parenDir, 'Cargo.toml'), '[package]\nname = "paren"\nversion = "0.1.0"\n');
    writeFileSync(resolve(parenOut, '../run/stdout'), 'cargo:rerun-if-changed=../Cargo.lock\n');
    const v2ParenId = `path+${pathToFileURL(parenDir).href}#paren@0.1.0`;
    assert.ok(v2ParenId.includes(')'), `expected raw ')' in ${v2ParenId}`);
    assert.deepEqual(
      lockReadingInputs([{ reason: 'build-script-executed', package_id: v2ParenId, out_dir: parenOut }], ws, metadata, [lock], 'host'),
      [resolve(parenDir, 'Cargo.toml')],
    );
    const legacyId = `data 0.1.0 (path+${pathToFileURL(resolve(ws, 'data')).href})`;
    assert.deepEqual(unlisted(legacyId, 'cargo:rerun-if-changed=..\n'), [resolve(ws, 'data/Cargo.toml')]);

    // Directories outside `workspace` are searched too: `exact new` layout
    // (`<app>/.exact/shells` + `<app>/data`) and external path crates / siblings.
    if (process.platform !== 'win32') {
      const extApp = resolve(root, 'new-app');
      const shellsWs = resolve(extApp, '.exact/shells'), shellsLock = resolve(shellsWs, 'Cargo.lock');
      const extData = resolve(extApp, 'data'), extOut = resolve(shellsWs, 'target/debug/build/ext-data/out');
      const sibling = resolve(root, 'outside-sibling');
      for (const d of [shellsWs, extData, extOut, resolve(extOut, '../run'), sibling]) mkdirSync(d, { recursive: true });
      writeFileSync(shellsLock, 'version = 4\n');
      writeFileSync(resolve(extData, 'Cargo.toml'), '[package]\nname = "ext-data"\nversion = "0.1.0"\n');
      symlinkSync(shellsLock, resolve(extData, 'Cargo.lock'));
      const extMeta = { workspace_root: shellsWs, packages: [{ id: 'ext-data', name: 'ext-data', manifest_path: resolve(extData, 'Cargo.toml'), targets: [{ kind: ['custom-build'] }] }] };
      const checkExt = text => {
        writeFileSync(resolve(extOut, '../run/stdout'), text);
        return lockReadingInputs([{ reason: 'build-script-executed', package_id: 'ext-data', out_dir: extOut }], shellsWs, extMeta, [shellsLock], 'host');
      };
      assert.notEqual(checkExt('cargo:rerun-if-changed=.\n'), null, 'exact new data/. symlink detected');
      assert.notEqual(checkExt(''), null, 'exact new default package watch detects symlink');
      rmSync(resolve(extData, 'Cargo.lock'));
      assert.equal(checkExt(''), null);
      symlinkSync(shellsLock, resolve(sibling, 'alias.lock'));
      assert.notEqual(checkExt(`cargo:rerun-if-changed=${sibling}\n`), null, 'external sibling directory searched');
      rmSync(resolve(sibling, 'alias.lock'));
      assert.equal(checkExt(`cargo:rerun-if-changed=${sibling}\n`), null);
      if (process.getuid?.() !== 0) {
        const lockedSub = resolve(sibling, 'unreadable');
        mkdirSync(lockedSub, { recursive: true });
        chmodSync(lockedSub, 0o000);
        try {
          assert.notEqual(checkExt(`cargo:rerun-if-changed=${sibling}\n`), null, 'incomplete directory search counts as a hit');
          // A watch beneath an unreadable directory (`EACCES` on stat) must not
          // throw and must retain whole lock for both rerun and optional watches.
          const unreadableRerun = checkExt(`cargo:rerun-if-changed=${resolve(lockedSub, 'missing')}\n`);
          assert.notEqual(unreadableRerun, null, 'unreadable rerun watch retains whole lock without throwing');
          assert.notEqual(checkExt(`cargo:metadata=exact-optional-input=${resolve(lockedSub, 'missing')}\n`), null, 'unreadable optional watch retains whole lock without throwing');
          const { watchedDigest } = await import('./cargo-dep-info.mjs');
          assert.ok(typeof watchedDigest(unreadableRerun, []) === 'string', 'unreadable reader path digests cleanly');
        } finally {
          chmodSync(lockedSub, 0o755);
        }
      }
    }

    // A whole-lock bake stays whole while its readers and watches are unchanged,
    // and drops `EXACT_BAKE_WHOLE_LOCK` once a reader leaves the build graph
    // even if the reader's files remain untouched on disk.
    const env = { CARGO_TARGET_DIR: resolve(ws, 'target') };
    const bothMsgs = [artifact, hostScript];
    const allPkgs = new Map(metadata.packages.map(p => [p.id, p]));
    const hostOnlyPkgs = new Map([['host', metadata.packages[0]]]);
    cargoBakeInputs(metadata.packages[0], 'x86_64-unknown-linux-gnu', 'dev', env, null, { packages: allPkgs })(bothMsgs, { wholeLock: true, lockReaders: [dataSrc], lockReaderPackages: ['data'] });
    cargoBakeInputs(metadata.packages[0], 'x86_64-unknown-linux-gnu', 'dev', env, null, { packages: allPkgs })(bothMsgs, { wholeLock: true });
    cargoBakeInputs(metadata.packages[0], 'x86_64-unknown-linux-gnu', 'dev', env, null, { packages: allPkgs });
    assert.equal(env.EXACT_BAKE_WHOLE_LOCK, '1', 'a warm build keeps the readers it found');
    cargoBakeInputs(metadata.packages[0], 'x86_64-unknown-linux-gnu', 'dev', env, null, { packages: hostOnlyPkgs });
    assert.equal(env.EXACT_BAKE_WHOLE_LOCK, undefined, 'removing reader package from graph clears wholeLock without touching its file');
    cargoBakeInputs(metadata.packages[0], 'x86_64-unknown-linux-gnu', 'dev', env, null, { packages: allPkgs })(bothMsgs, { wholeLock: true, lockReaders: [dataSrc], lockReaderPackages: ['data'] });
    writeFileSync(dataSrc, 'pub const L: &str = "";\n');
    cargoBakeInputs(metadata.packages[0], 'x86_64-unknown-linux-gnu', 'dev', env, null, { packages: allPkgs });
    assert.equal(env.EXACT_BAKE_WHOLE_LOCK, undefined, 'a source edit clears it');

    // The host's watches need not name the reader (Android's split bake strips them): the recorded reader does.
    writeFileSync(resolve(hostOut, '../run/stdout'), 'cargo:rerun-if-changed=build.rs\n');
    const androidEnv = { CARGO_TARGET_DIR: resolve(ws, 'target') };
    cargoBakeInputs(metadata.packages[0], 'aarch64-linux-android', 'release', androidEnv, null, { packages: allPkgs })(bothMsgs, { wholeLock: true, lockReaders: [dataSrc], lockReaderPackages: ['data'] });
    cargoBakeInputs(metadata.packages[0], 'aarch64-linux-android', 'release', androidEnv, null, { packages: allPkgs });
    assert.equal(androidEnv.EXACT_BAKE_WHOLE_LOCK, '1');
    writeFileSync(dataSrc, 'pub const L: &str = "edited";\n');
    cargoBakeInputs(metadata.packages[0], 'aarch64-linux-android', 'release', androidEnv, null, { packages: allPkgs });
    assert.equal(androidEnv.EXACT_BAKE_WHOLE_LOCK, undefined);

    // A linked-plan bake (Apple) is asked before `bakeLinked` and leaves EXACT_BAKE_INPUTS to it;
    // removing a reader from the graph drops the cached wholeLock even when its files are untouched.
    const appleEnv = { CARGO_TARGET_DIR: resolve(ws, 'target') };
    const linked = (packages = null) => cargoBakeInputs(metadata.packages[0], 'aarch64-apple-ios', 'release', appleEnv, null, { linked: true, packages });
    linked(allPkgs)(bothMsgs, { wholeLock: true, lockReaders: [dataSrc], lockReaderPackages: ['data'] });
    assert.equal(appleEnv.EXACT_BAKE_INPUTS, undefined);
    linked(allPkgs)(bothMsgs, { wholeLock: true });
    assert.equal(appleEnv.EXACT_BAKE_WHOLE_LOCK, '1', 'restored before bakeLinked');
    // Removing the reader from `packages` invalidates before `bakeLinked`.
    linked(hostOnlyPkgs);
    assert.equal(appleEnv.EXACT_BAKE_WHOLE_LOCK, undefined, 'linked bake clears wholeLock when reader leaves packages');
    // Even without `packages`, revalidating against `messages` drops the cached wholeLock when the reader unit is gone.
    linked()(bothMsgs, { wholeLock: true, lockReaders: [dataSrc], lockReaderPackages: ['data'] });
    linked()([hostScript], { wholeLock: true });
    linked();
    assert.equal(appleEnv.EXACT_BAKE_WHOLE_LOCK, undefined, 'linked bake clears cached wholeLock when reader leaves build messages');
    linked()(bothMsgs, { wholeLock: true, lockReaders: [dataSrc], lockReaderPackages: ['data'] });
    writeFileSync(dataSrc, 'pub const L: &str = "removed";\n');
    linked()([hostScript], { wholeLock: false });
    assert.equal(appleEnv.EXACT_BAKE_WHOLE_LOCK, undefined);
    linked();
    assert.equal(appleEnv.EXACT_BAKE_WHOLE_LOCK, undefined, 'a bake without readers is not kept');

    // Cross-target build (`wasm32-unknown-unknown`): a host-only build dependency
    // absent from target-filtered `packages` keeps `EXACT_BAKE_WHOLE_LOCK=1` on
    // warm builds instead of double-compiling, and clears once it leaves `messages`.
    const wasmEnv = { CARGO_TARGET_DIR: resolve(ws, 'target') };
    const hostDepArtifact = { reason: 'compiler-artifact', package_id: 'unix-build-dep', target: { kind: ['lib'], name: 'unix_build_dep', src_path: dataSrc }, filenames: [] };
    cargoBakeInputs(metadata.packages[0], 'wasm32-unknown-unknown', 'release', wasmEnv, null, { packages: hostOnlyPkgs })(
      [hostDepArtifact, hostScript],
      { wholeLock: true, lockReaders: [dataSrc], lockReaderPackages: ['unix-build-dep'] },
    );
    cargoBakeInputs(metadata.packages[0], 'wasm32-unknown-unknown', 'release', wasmEnv, null, { packages: hostOnlyPkgs });
    assert.equal(wasmEnv.EXACT_BAKE_WHOLE_LOCK, '1', 'host-only reader omitted from target-filtered packages stays cached');
    cargoBakeInputs(metadata.packages[0], 'wasm32-unknown-unknown', 'release', wasmEnv, null, { packages: hostOnlyPkgs })([hostScript], { wholeLock: true });
    cargoBakeInputs(metadata.packages[0], 'wasm32-unknown-unknown', 'release', wasmEnv, null, { packages: hostOnlyPkgs });
    assert.equal(wasmEnv.EXACT_BAKE_WHOLE_LOCK, undefined, 'host-only reader cleared once absent from build messages');
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
