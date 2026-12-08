import { expect, test } from 'bun:test';
import * as fs from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { bakedEntryAssets, nativeManifestMetadata } from './app.mjs';
import { admitHead, binaryInputFile, originFloor, readCohortReceiptBlob, recoverCohort } from './deploy-heads.mjs';
import { verifyRetiredHead } from './verify-heads.mjs';
import { needsMarkAdvance, readMark, resolveKeysDir, verifyMarksWritable } from './deploy-marks.mjs';
import { canonicalJson, parseJson, stringifyExactJson } from './deploy-signing.mjs';
import { directoryInputNames, watchOutput } from './cargo-dep-info.mjs';
import { filesystem, filesystemRead, filesystemTree } from './filesystem.mjs';
import { appleAssetCatalogInventory, launchImageInventory, nativeResourceInventory } from '../host/apple/assets.mjs';
import { notificationServiceInputChanges, notificationServiceSourceRoot } from './notification-service.mjs';
import { appdropOrigin, blobPath, channelOf, channelOrigin, checkAppdropSigning, sha256, streamPath, validateChannel } from './origin.mjs';
import { addedSwiftPackageInputs, swiftPackageInputChanged } from './package-libraries.mjs';
import { publishedModule, streamHeadValidator } from './publisher.mjs';
import { retainBinarySources } from './source-compat.mjs';
import { streamBundle, unbundledTextures } from './texture-families.mjs';

function harness({
  streamIds = ['1111aaaa'.padEnd(64, '1'), '2222bbbb'.padEnd(64, '2')],
  classify = () => ({ bundle: true }),
  computed,
  env = {},
  writable = true,
  origin = {},
} = {}) {
  const root = fs.mkdtempSync(resolve(tmpdir(), 'exact-push-flags-'));
  const app = {
    id: 'fixture',
    name: 'fixture',
    displayName: 'Fixture',
    dir: root,
    target: root,
    manifest: { app: { origin: root }, deploy: { signing: { keys: { test: 'public' } } } },
  };
  const makeBuild = (id, index) => {
    const compat = {
      id,
      target: `target-${index}`,
      inputs: {
        app: 'fixture',
        platform: index === 0 ? 'ios' : 'macos',
        store: { L: 'A' },
        rustMode: 'native',
        grantCeiling: '',
        keys: { test: 'public' },
        typescriptRuntime: 4,
      },
    };
    const graph = {
      version: 1,
      sources: {},
      artifacts: [{ name: 'app.plan', requires: { sources: {} }, sha256: sha256(Buffer.from('plan')), bytes: 4, kind: 'bundle' }],
    };
    return { trust: 'production', compat, graph };
  };
  const builds = streamIds.map(makeBuild);
  const logs = [], published = [];
  const bindings = {
    ...Object.fromEntries(['closeSync', 'existsSync', 'mkdirSync', 'openSync', 'readFileSync', 'readlinkSync', 'realpathSync', 'writeFileSync', 'mkdtempSync', 'rmSync'].map((name) => [name, fs[name]])),
    watch: fs.watch,
    filesystem,
    filesystemRead,
    filesystemTree,
    unbundledTextures,
    streamBundle,
    nativeManifestMetadata,
    directoryInputNames,
    watchOutput,
    addedSwiftPackageInputs,
    swiftPackageInputChanged,
    notificationServiceInputChanges,
    notificationServiceSourceRoot,
    appleAssetCatalogInventory,
    launchImageInventory,
    nativeResourceInventory,
    channelOf,
    validateChannel,
    resolve,
    relative,
    homedir,
    ROOT: fileURLToPath(new URL('..', import.meta.url)),
    process: { env: { EXACT_SIGNING_KEY_DIR: resolve(root, 'keys'), ...env } },
    console: { log: (...args) => logs.push(args.join(' ')) },
    Refusal: Error,
    refuse(message) { throw new Error(message); },
    needsMarkAdvance,
    readMark,
    resolveKeysDir,
    verifyMarksWritable,
    loadSigner: () => ({ keyId: 'test' }),
    resolveApp: () => app,
    readBuilds: () => builds,
    bakedEntryAssets,
    bakeOutput: () => resolve(root, 'bake'),
    binaryInputFile,
    retainBinarySources,
    buildBake: (_app, platform, target, opts) => {
      fs.writeFileSync(resolve(opts.output, `${platform}-${target}.plan`), 'plan');
      return { compat: { target, inputs: { platform } }, graph: { artifacts: [] } };
    },
    cohortReceipt: (b) => ({ version: 1, compat: b.compat, binary: 'binary', sources: {} }),
    classifyArtifacts: classify,
    openOrigin: (spec) => ({ writable, list: async () => [], describe: () => spec, ...origin }),
    appdropOrigin,
    channelOrigin,
    checkAppdropSigning,
    sha256,
    blobPath,
    streamPath,
    originFloor,
    recoverCohort,
    canonicalJson, parseJson, stringifyExactJson,
    defaultRelease: () => 'r-fixture',
    admitHead,
    readCohortReceiptBlob,
    verifyRetiredHead,
    publishedModule,
    streamHeadValidator,
    validateCohort() {},
    publishedSignature: () => null,
    requireReleasePins() {},
    async publishStream({ row }) {
      published.push(row.compatibilityId);
      return { action: 'published', seq: 1, changes: [{ name: 'app.plan' }], platform: row.platform, compatibilityId: row.compatibilityId };
    },
    RustBaker: class { close() {} },
    async buildRust(_app, opts) { return { plan: Buffer.from('plan'), target: opts.nativeTarget, entries: new Map() }; },
    rustPackage: () => false,
    rustBundle: (_app, bundle, build) => ({ bundle, build }),
    spawnSync(tool, args, opts) {
      if (tool === 'git') return { status: 0, stdout: 'b'.repeat(40) };
      if (args[0] === 'compat') {
        const target = args[args.indexOf('--target') + 1];
        const base = builds.find((b) => b.compat.target === target)?.compat ?? builds[0].compat;
        return { status: 0, stdout: JSON.stringify(computed ? computed(base) : base) };
      }
      if (args[0] === 'graph') {
        fs.writeFileSync(opts.stdio[1], JSON.stringify(builds[0].graph));
        return { status: 0 };
      }
      return { status: 0, stdout: JSON.stringify(builds[0].graph) };
    },
  };
  const source = fs.readFileSync(new URL('./push.mjs', import.meta.url), 'utf8');
  const publisher = fs.readFileSync(new URL('./publisher.mjs', import.meta.url), 'utf8');
  const functions = (
    publisher.slice(publisher.indexOf('/** The streams of `channel`'), publisher.indexOf('// ---------------------------------------------------------------- publishing'))
    + source.slice(source.indexOf('const USAGE ='), source.indexOf('\nif (process.argv[1]'))
  )
    .replaceAll('export async function ', 'async function ')
    .replaceAll('export function ', 'function ')
    .replaceAll('export const ', 'const ');
  const loaded = new Function(...Object.keys(bindings), `${functions}\nreturn { parseArgs, pusher };`)(...Object.values(bindings));
  return { root, logs, published, ...loaded };
}

test('parseArgs accepts --stream and --check and rejects missing --stream values', () => {
  const { root, parseArgs } = harness();
  try {
    expect(parseArgs(['demo', '--stream', '3f2a', '--check'])).toEqual({ _: ['demo'], stream: '3f2a', check: true });
    expect(() => parseArgs(['demo', '--stream'])).toThrow('--stream needs a value');
    expect(() => parseArgs(['demo', '--stream', '--check'])).toThrow('--stream needs a value');
  } finally { fs.rmSync(root, { recursive: true, force: true }); }
});

test('--stream and EXACT_PUSH_STREAM pin one stream and refuse zero or ambiguous matches', async () => {
  const first = '3f2a0001'.padEnd(64, 'a');
  const second = '3f2a0002'.padEnd(64, 'b');
  {
    const { root, logs, published, pusher } = harness({ streamIds: [first, second] });
    try {
      expect(await pusher({ _: ['fixture'], stream: '3f2a0001' })).toBe(0);
      expect(published).toEqual([first]);
      expect(logs.some((line) => line.includes('only ios 3f2a0001: 1 other stream(s) left as they are'))).toBe(true);
    } finally { fs.rmSync(root, { recursive: true, force: true }); }
  }
  {
    const { root, published, pusher } = harness({ streamIds: [first, second], env: { EXACT_PUSH_STREAM: '3f2a0002' } });
    try {
      expect(await pusher({ _: ['fixture'] })).toBe(0);
      expect(published).toEqual([second]);
    } finally { fs.rmSync(root, { recursive: true, force: true }); }
  }
  {
    const { root, pusher } = harness({ streamIds: [first, second] });
    try {
      await expect(pusher({ _: ['fixture'], stream: '3f2a' })).rejects.toThrow('--stream 3f2a matches 2 of the channel\'s streams (3f2a0001, 3f2a0002)');
      await expect(pusher({ _: ['fixture'], stream: 'dead' })).rejects.toThrow('--stream dead matches 0 of the channel\'s streams (3f2a0001, 3f2a0002)');
    } finally { fs.rmSync(root, { recursive: true, force: true }); }
  }
});

test('--check and EXACT_PUSH_CHECK classify without publishing, handle frozen/unfit/read-only origins, and reject --watch', async () => {
  const fitId = 'aaaa1111'.padEnd(64, '1');
  const unfitId = 'bbbb2222'.padEnd(64, '2');
  const classifyOne = (_build, receipt) => receipt.compat.id === fitId
    ? { bundle: true }
    : { bundle: false, missing: ['new grant'], needsBinary: ['new grant'] };

  // Mixed fit + unfit returns 1 and publishes nothing, even on a read-only origin.
  {
    const { root, logs, published, pusher } = harness({ streamIds: [fitId, unfitId], classify: classifyOne, writable: false });
    try {
      expect(await pusher({ _: ['fixture'], check: true })).toBe(1);
      expect(published).toEqual([]);
      expect(logs).toContain('  ios aaaa1111 — check: can take this update');
      expect(logs).toContain('  macos bbbb2222 — check: cannot take this update (new grant)');
      expect(logs).toContain('check only: nothing published (1 of 2 stream(s) can take it)');
    } finally { fs.rmSync(root, { recursive: true, force: true }); }
  }

  // Pinning the fit stream with --stream + EXACT_PUSH_CHECK=1 returns 0 and publishes nothing.
  {
    const { root, logs, published, pusher } = harness({
      streamIds: [fitId, unfitId],
      classify: classifyOne,
      env: { EXACT_PUSH_CHECK: '1' },
      writable: false,
    });
    try {
      expect(await pusher({ _: ['fixture'], stream: 'aaaa' })).toBe(0);
      expect(published).toEqual([]);
      expect(logs).toContain('check only: nothing published (1 of 1 stream(s) can take it)');
    } finally { fs.rmSync(root, { recursive: true, force: true }); }
  }

  // A frozen stream under --check reports why and returns 1 instead of throwing.
  {
    const { root, logs, published, pusher } = harness({
      streamIds: [fitId],
      computed: (compat) => ({ ...compat, inputs: { ...compat.inputs, extraInput: 'v2' } }),
    });
    try {
      expect(await pusher({ _: ['fixture'], check: true })).toBe(1);
      expect(published).toEqual([]);
      expect(logs.some((line) => line.includes('ios aaaa1111 — check: cannot take this update (its binary predates these sources'))).toBe(true);
      expect(logs).toContain('check only: nothing published (0 of 1 stream(s) can take it)');
    } finally { fs.rmSync(root, { recursive: true, force: true }); }
  }

  // --check cannot be combined with --watch (flag or env).
  {
    const { root, pusher } = harness({ streamIds: [fitId] });
    try {
      await expect(pusher({ _: ['fixture'], check: true, watch: true })).rejects.toThrow('--check cannot be combined with --watch');
    } finally { fs.rmSync(root, { recursive: true, force: true }); }
  }
  {
    const { root, pusher } = harness({ streamIds: [fitId], env: { EXACT_PUSH_CHECK: '1' } });
    try {
      await expect(pusher({ _: ['fixture'], watch: true })).rejects.toThrow('--check cannot be combined with --watch');
    } finally { fs.rmSync(root, { recursive: true, force: true }); }
  }
});

test('--check against an https origin, which cannot list its history, classifies every stream and allocates nothing', async () => {
  const { root, logs, published, pusher } = harness({ writable: false, origin: { kind: 'https', list: async () => null } });
  try {
    expect(await pusher({ _: ['fixture'], check: true })).toBe(0);
    expect(published).toEqual([]);
    expect(logs).toContain('  ios 1111aaaa — check: can take this update');
    expect(logs).toContain('  macos 2222bbbb — check: can take this update');
    expect(logs).toContain('check only: nothing published (2 of 2 stream(s) can take it)');
  } finally { fs.rmSync(root, { recursive: true, force: true }); }
});
