// The next seq of a long-lived stream (LLP 1030.000 D3 item 5): above every release record it has authenticated,
// checking only the records this machine has not authenticated before.
import { afterAll, expect, test } from 'bun:test';
import { generateKeyPairSync, sign } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { compatibilityId } from './app.mjs';
import { admitHead, authenticatedReleaseFloor, binaryInputFile, cohortFiles, cohortReceipt, keepRecord, latestRecord, nextSeq, sameCohortPayload } from './deploy-heads.mjs';
import { resolveKeysDir, verifyMarksWritable } from './deploy-marks.mjs';
import { binarySourceInputs } from './cargo-dep-info.mjs';
import { canonicalBytes, classify } from './deploy.mjs';
import { generateCompositeKeyPair } from './deploy-composite.mjs';
import { canonicalJson, envelopeBytes, loadSigner, stringifyExactJson } from './deploy-signing.mjs';
import { publishStream, readBinaryInputFile, streamHead, streams } from './publisher.mjs';
import { streamBundle } from './texture-families.mjs';
import { blobPath, DirectoryOrigin, HttpsOrigin, sha256, streamPath } from './origin.mjs';

const cache = mkdtempSync(join(tmpdir(), 'exact-release-seqs-'));
const xdg = process.env.XDG_CACHE_HOME;
const signingKeys = process.env.EXACT_SIGNING_KEY_DIR;
process.env.XDG_CACHE_HOME = cache;
process.env.EXACT_SIGNING_KEY_DIR = join(cache, 'keys');
afterAll(() => {
  if (xdg === undefined) delete process.env.XDG_CACHE_HOME; else process.env.XDG_CACHE_HOME = xdg;
  if (signingKeys === undefined) delete process.env.EXACT_SIGNING_KEY_DIR; else process.env.EXACT_SIGNING_KEY_DIR = signingKeys;
  rmSync(cache, { recursive: true, force: true });
});

const stream = { channel: 'prod', compatibilityId: 'c'.repeat(32) };
const { privateKey, publicKey } = generateKeyPairSync('ed25519');
const app = { id: 'com.exact.longlived', displayName: 'Long Lived',
  manifest: { deploy: { signing: { key: 'test', keys: { test: publicKey.export({ type: 'spki', format: 'der' }).subarray(-32).toString('base64') } } } } };
const plan = Buffer.from('plan');
const bundle = { plan: { bytes: plan, sha256: sha256(plan), formatVersion: 4, kernelSchema: '0'.repeat(16) }, assets: [] };
const record = (seq, fields = {}) => {
  const envelope = streamHead({ app, bundle, stream, seq, release: `r${seq}` });
  Object.assign(envelope, fields);
  envelope.signature = { keyId: 'test', ed25519: sign(null, canonicalBytes(envelope), privateKey).toString('base64') };
  return Buffer.from(JSON.stringify({ release: `r${seq}`, envelope }));
};

/** An origin of `kind` holding `records` by name, counting its reads. Each is a distinct origin to the record cache. */
let origins = 0;
function origin(kind, records) {
  const name = `https://origin.test/${kind}/${++origins}`;
  const o = { kind, gets: 0, describe: () => name,
    list: async () => Object.keys(records),
    get: async (path) => { o.gets++; return records[path.split('/').at(-1)] ?? null; } };
  return o;
}

test('an AppDrop stream reads each release record once, and still allocates above a rolled-back or unusable head', async () => {
  const records = Object.fromEntries(Array.from({ length: 100 }, (_, i) => [`r${i + 1}.json`, record(i + 1)]));
  const appdrop = origin('appdrop', records), head = (seq) => ({ usable: true, seq });
  expect(await nextSeq(appdrop, app, stream, head(100), 'the head')).toBe(101);
  expect(appdrop.gets).toBe(100);
  appdrop.gets = 0;
  expect(await nextSeq(appdrop, app, stream, head(100), 'the head')).toBe(101);
  expect(appdrop.gets).toBe(0);
  // Another publisher's release is read; the head rolled back to an earlier one, unusable or missing allocates above it.
  records['r101.json'] = record(101);
  expect(await nextSeq(appdrop, app, stream, head(5), 'the head')).toBe(102);
  expect(await nextSeq(appdrop, app, stream, { usable: false, problem: 'corrupt' }, 'the head')).toBe(102);
  expect(await nextSeq(appdrop, app, stream, null, 'the head')).toBe(102);
  expect(appdrop.gets).toBe(1);
  // One this machine published is kept as it is written; a record kept that the origin no longer lists counts no more.
  records['r102.json'] = record(102);
  keepRecord(appdrop, app, stream, 'r102.json', records['r102.json'], 102);
  delete records['r101.json'];
  appdrop.gets = 0;
  expect(await nextSeq(appdrop, app, stream, head(100), 'the head')).toBe(103);
  delete records['r102.json'];
  expect(await nextSeq(appdrop, app, stream, head(100), 'the head')).toBe(101);
  expect(appdrop.gets).toBe(0);
  // The latest record is the one with the largest seq, read alone.
  expect((await latestRecord(appdrop, app, stream)).envelope.stream.seq).toBe(100);
  expect(appdrop.gets).toBe(1);
});

test('AppDrop reads a record that did not authenticate again, and elsewhere an Ed25519 record is read on every scan', async () => {
  const records = { 'r1.json': record(1), 'bad.json': Buffer.from('{"envelope":{}}') };
  for (const [kind, gets] of [['appdrop', 3], ['directory', 4], ['https', 4]]) {
    const each = origin(kind, records);
    for (let i = 0; i < 2; i++) expect(await nextSeq(each, app, stream, null, 'the head')).toBe(2);
    expect(each.gets, kind).toBe(gets);
  }
});

test('AppDrop release sequences are cached only for the app and keys that authenticated them', async () => {
  const appdrop = origin('appdrop', { 'initial.json': record(7) });
  appdrop.describe = () => 'https://appdrop.test/shared';
  const variant = { ...app, id: `${app.id}.beta`, displayName: 'Beta' };
  const differentKeys = { ...app, manifest: { deploy: { signing: { keys: { test: Buffer.alloc(32).toString('base64') } } } } };
  expect((await authenticatedReleaseFloor(appdrop, app, stream)).floor).toBe(7);
  for (const selected of [variant, differentKeys]) {
    expect((await authenticatedReleaseFloor(appdrop, selected, stream)).floor).toBeNull();
  }
  expect((await authenticatedReleaseFloor(appdrop, app, stream)).floor).toBe(7);
  expect(appdrop.gets).toBe(3);
});

test('a signed head with a missing receipt still raises the rollback floor', async () => {
  const records = { 'r5.json': record(5) };
  const directory = origin('directory', records);
  const json = JSON.parse(record(10, { cohortReceipt: { url: './receipt', sha256: '0'.repeat(64), bytes: 1 } })).envelope;
  const admission = await admitHead(directory, { bytes: Buffer.from(JSON.stringify(json)), json }, app, stream);
  expect(admission.usable).toBe(false);
  expect(await nextSeq(directory, app, stream, admission, 'the head')).toBe(11);
});

test('deploy repairs a missing asset index with the signed cohort receipt bytes', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'exact-receipt-bytes-'));
  try {
    const key = app.manifest.deploy.signing.keys.test;
    const signer = { keyId: 'test', sign: head => ({ keyId: 'test', ed25519: sign(null, canonicalBytes(head), privateKey).toString('base64') }) };
    const inputs = { app: app.id, platform: 'ios', store: { L: 'A' }, trust: 'production', keys: { test: key } };
    const stream = { channel: 'prod', compatibilityId: compatibilityId(inputs) };
    const asset = Buffer.from('asset');
    const update = { ...bundle, assets: [{ name: 'assets/fixture.txt', sha256: sha256(asset), bytes: asset }] };
    const build = { version: 1, compat: { id: stream.compatibilityId, target: 'fixture', inputs },
      graph: { version: 1, sources: {}, artifacts: [] }, binary: { sha256: '0'.repeat(64) } };
    const cohort = cohortReceipt(build);
    const receiptBytes = Buffer.from(JSON.stringify(cohort, null, 2));
    const digest = sha256(receiptBytes);
    const escaped = `%${digest.charCodeAt(0).toString(16)}${digest.slice(1)}`;
    const card = { url: `../../blobs/${escaped}`, sha256: digest, bytes: receiptBytes.length };
    const origin = new DirectoryOrigin(dir);
    const head = { ...streamHead({ app, bundle: update, stream, seq: 7, release: 'initial' }), cohortReceipt: card };
    head.signature = signer.sign(head);
    await origin.put(blobPath(digest), receiptBytes, { immutable: true });
    await origin.put(`${streamPath(stream)}/releases/initial.json`, Buffer.from(JSON.stringify({ envelope: head })), { immutable: true });
    await origin.putHead(stream, envelopeBytes(head), { previousDigest: null });
    const admission = await admitHead(origin, await origin.head(stream), app, stream);
    expect(admission).toMatchObject({ usable: false, authenticated: true });
    expect(await latestRecord(origin, app, stream, admission)).toMatchObject({ cohort });
    const table = await classify({ app, origin, opts: { keys: join(dir, 'keys') }, channel: stream.channel, snapshot: {}, release: 'repair',
      bundle: update, compat: { ios: build.compat }, builds: { ios: build }, platforms: ['ios'], wantOrigin: false });
    expect(table.rows[0]).toMatchObject({ action: 'bundle', seq: 8 });
    expect(await publishStream({ origin, app, signer, row: table.rows[0], release: 'repair',
      bundle: update, build, compat: build.compat, snapshot: {}, opts: { keys: join(dir, 'keys') }, log() {} })).toMatchObject({ action: 'published', seq: 8 });
    const repaired = await origin.head(stream);
    expect(repaired.json.cohortReceipt).toEqual(card);
    expect(await origin.get(blobPath(digest))).toEqual(receiptBytes);
    expect(await admitHead(origin, repaired, app, stream)).toMatchObject({ usable: true, cohort });
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test.each(['.0', 'e0', 'BOM'])('a signed cohort manifest refuses invalid encodings (%s)', async variant => {
  const receipt = canonicalBytes({
    version: 1, compat: { id: stream.compatibilityId, inputs: { keys: app.manifest.deploy.signing.keys } }, sources: {}, binary: '0'.repeat(64),
  });
  const chunk = { url: './chunk', sha256: sha256(receipt), bytes: receipt.length };
  const jsonManifest = JSON.stringify({ chunks: [chunk] });
  const manifest = Buffer.from(variant === 'BOM' ? '\uFEFF' + jsonManifest : jsonManifest.replace(
    `"bytes":${receipt.length}`, `"bytes":${receipt.length}${variant}`,
  ));
  const directory = origin('directory', { manifest, chunk: receipt });
  const { envelope: json } = JSON.parse(record(10, {
    cohortReceipt: { url: './manifest', sha256: sha256(manifest), bytes: manifest.length, chunked: true },
  }));
  const admission = await admitHead(directory, { bytes: Buffer.from(JSON.stringify(json)), json }, app, stream);
  expect(admission).toMatchObject({ authenticated: true, usable: false, seq: 10 });
  expect(admission.problem).toContain(variant === 'BOM' ? 'the cohort receipt manifest is not JSON'
    : `the cohort receipt manifest carries the non-canonical integer ${receipt.length}${variant}`);
  expect(directory.gets).toBe(1);
});

test('cohort cards resolve on the head origin and preserve their query', async () => {
  const receipt = Buffer.from(JSON.stringify({
    version: 1, compat: { id: stream.compatibilityId, inputs: { keys: app.manifest.deploy.signing.keys } }, sources: {}, binary: '0'.repeat(64),
  }));
  const suffix = `/${streamPath(stream)}/exact.json`;
  let cardUrl;
  const requests = [];
  const server = Bun.serve({ port: 0, fetch(request) {
    const { pathname, search } = new URL(request.url);
    if (pathname === `/updates${suffix}`) {
      const { envelope } = JSON.parse(record(10, {
        cohortReceipt: { url: cardUrl, sha256: sha256(receipt), bytes: receipt.length },
      }));
      return Response.json(envelope);
    }
    requests.push(pathname + search);
    return pathname === '/receipts/current' && search === '?v=1'
      ? new Response(receipt) : new Response(null, { status: 404 });
  } });
  try {
    const base = `http://127.0.0.1:${server.port}`;
    const remote = new HttpsOrigin(`${base}/updates`);
    for (const url of [`${base}/receipts/current?v=1#ignored`, '../../../../receipts/current?v=1',
      `http://127.1:${server.port}/receipts/current?v=1`]) {
      cardUrl = url;
      expect(await admitHead(remote, await remote.head(stream), app, stream))
        .toMatchObject({ usable: true, cohort: JSON.parse(receipt) });
    }
    cardUrl = 'https://another.example/receipts/current?v=1';
    expect(await admitHead(remote, await remote.head(stream), app, stream))
      .toMatchObject({ usable: false, problem: expect.stringContaining('stream origin') });
    expect(requests).toEqual(Array(3).fill('/receipts/current?v=1'));
  } finally { server.stop(true); }
});

test('a signed cohort card can spell the same IPv6 address differently from the head URL', async () => {
  const cohort = { version: 1, compat: { id: stream.compatibilityId, inputs: { keys: app.manifest.deploy.signing.keys } }, sources: {}, binary: '0'.repeat(64) };
  const receipt = canonicalBytes(cohort);
  const remote = { ...origin('https', {}), url: 'https://[::1]',
    getURL: async url => url === 'https://[::1]/receipt' ? receipt : null };
  const { envelope } = JSON.parse(record(7, {
    cohortReceipt: { url: 'https://[0:0:0:0:0:0:0:1]:443/receipt', bytes: receipt.length, sha256: sha256(receipt) },
  }));
  const bytes = Buffer.from(JSON.stringify(envelope));
  expect(await admitHead(remote, { bytes, json: envelope }, app, stream)).toMatchObject({ usable: true, cohort });
});

test('binarySourceInputs produces identical binary-inputs and cohort digests regardless of Cargo build-script arrival order', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'exact-binary-source-order-'));
  try {
    const roots = [{ name: 'exact', path: dir }];
    const kernelDir = join(dir, 'kernel/build');
    const jsDir = join(dir, 'vendor/ibex/crates/ibex2/include');
    const fileA = { path: join(dir, 'kernel/src/lib.rs'), sha256: 'a'.repeat(64) };
    const fileB = { path: join(dir, 'js/src/lib.rs'), sha256: 'b'.repeat(64) };
    const dirKernel = [kernelDir, { path: kernelDir, names: ['tables.rs'] }];
    const dirJs = [jsDir, { path: jsDir, names: ['ibex.h'] }];
    const absentKernel = [join(dir, 'kernel/optional'), join(dir, 'kernel/optional')];
    const absentJs = [join(dir, 'js/optional'), join(dir, 'js/optional')];
    const linkKernel = [join(dir, 'kernel/link'), { path: join(dir, 'kernel/link'), target: 'a' }];
    const linkJs = [join(dir, 'js/link'), { path: join(dir, 'js/link'), target: 'b' }];
    const invA = { path: join(dir, 'modules/a'), kind: 'swift-package', identity: { directory: 'a' } };
    const invB = { path: join(dir, 'modules/b'), kind: 'notification-service', identity: { tree: '1'.repeat(64) } };
    const metadata = { delivery: { channel: 'prod' }, store: { L: 'A' }, keys: {} };

    const makeBuild = reverse => {
      const pair = (first, second) => reverse ? [second, first] : [first, second];
      const sourceInputs = binarySourceInputs({
        files: pair(fileA, fileB),
        directories: new Map(pair(dirKernel, dirJs)),
        absent: new Map(pair(absentKernel, absentJs)),
        links: new Map(pair(linkKernel, linkJs)),
        inventories: pair(invA, invB),
        metadata,
      }, roots, []);
      return {
        version: 1,
        compat: { id: stream.compatibilityId, target: 'aarch64-apple-ios', inputs: { platform: 'ios' } },
        graph: { version: 1, sources: {}, artifacts: [] },
        binary: { sha256: 'c'.repeat(64), sourceInputs },
      };
    };

    const first = makeBuild(false);
    const second = makeBuild(true);
    const firstFile = binaryInputFile(first);
    const secondFile = binaryInputFile(second);
    expect(secondFile.bytes).toEqual(firstFile.bytes);
    expect(secondFile.sha256).toBe(firstFile.sha256);

    const firstCohort = cohortReceipt(first);
    const secondCohort = cohortReceipt(second);
    expect(secondCohort).toEqual(firstCohort);
    expect(sameCohortPayload(cohortFiles(firstCohort)[0].card, cohortFiles(secondCohort)[0].card)).toBe(true);

    // Local build with reversed arrival order still restores a missing origin binary-inputs blob.
    const emptyOrigin = origin('directory', {});
    const restored = await readBinaryInputFile(emptyOrigin, firstCohort, second);
    expect(restored.bytes).toEqual(firstFile.bytes);
    expect(restored.restore.sha256).toBe(firstFile.sha256);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test.each(['without release record', 'with release record'])('a healthy older iOS cohort does not suppress the bake that recovers the current cohort receipt (%s)', async mode => {
  const root = mkdtempSync(join(tmpdir(), 'exact-multi-cohort-recover-'));
  try {
    const sourceRoot = resolve(root, 'exact-source-capture-fixture/source');
    const exactRoot = resolve(sourceRoot, 'exact');
    const key = app.manifest.deploy.signing.keys.test;
    const signer = { keyId: 'test', sign: head => ({ keyId: 'test', ed25519: sign(null, canonicalBytes(head), privateKey).toString('base64') }) };
    const deployApp = {
      id: app.id, name: 'multi', displayName: app.displayName, dir: exactRoot, workspace: exactRoot, target: root,
      manifest: { host: { ios: {} }, deploy: { signing: { key: 'test', keys: { test: key } } } },
    };
    const makeBuild = (tag, binarySha) => {
      const inputs = { app: app.id, platform: 'ios', store: { L: 'A' }, executors: [], trust: 'production', keys: { test: key }, tag };
      const id = compatibilityId(inputs);
      return {
        version: 1, trust: 'production',
        compat: { id, target: 'aarch64-apple-ios', inputs },
        graph: { version: 1, sources: {}, artifacts: [{ name: 'app.plan', requires: {}, sha256: bundle.plan.sha256, bytes: bundle.plan.bytes.length }] },
        binary: { sha256: binarySha, sourceInputs: { version: 1, files: [] } },
      };
    };
    const olderBuild = makeBuild('older', '1'.repeat(64));
    const currentBuild = makeBuild('current', '2'.repeat(64));
    const olderStream = { channel: 'prod', compatibilityId: olderBuild.compat.id };
    const currentStream = { channel: 'prod', compatibilityId: currentBuild.compat.id };
    const [olderReceipt] = cohortFiles(cohortReceipt(olderBuild));
    const olderEvidence = binaryInputFile(olderBuild);
    const [currentReceipt] = cohortFiles(cohortReceipt(currentBuild));
    const currentEvidence = binaryInputFile(currentBuild);
    const originDir = new DirectoryOrigin(resolve(root, 'origin'));

    // Older iOS cohort is healthy on origin (head + cohort receipt + binary inputs).
    const olderHead = { ...streamHead({ app: deployApp, bundle, stream: olderStream, seq: 3, release: 'older' }), cohortReceipt: olderReceipt.card };
    olderHead.signature = signer.sign(olderHead);
    await originDir.put(blobPath(olderReceipt.sha256), olderReceipt.bytes, { immutable: true });
    await originDir.put(blobPath(olderEvidence.sha256), olderEvidence.bytes, { immutable: true });
    await originDir.putHead(olderStream, envelopeBytes(olderHead), { previousDigest: null });

    // Current iOS cohort has a signed head whose receipt and binary input blobs are missing.
    const currentHead = { ...streamHead({ app: deployApp, bundle, stream: currentStream, seq: 7, release: 'broken' }), cohortReceipt: currentReceipt.card };
    currentHead.signature = signer.sign(currentHead);
    await originDir.putHead(currentStream, envelopeBytes(currentHead), { previousDigest: null });
    if (mode === 'with release record') {
      await originDir.put(`${streamPath(currentStream)}/releases/broken.json`,
        Buffer.from(JSON.stringify({ platform: 'ios', envelope: currentHead })), { immutable: true });
    }

    const calls = [], output = [];
    const bindings = {
      ROOT: exactRoot, stringifyExactJson, canonicalPath: x => x, basename: path => path.split('/').at(-1), dirname,
      inside: (parent, child) => child.startsWith(parent + '/'),
      process: { env: {}, stderr: { write() {} } }, console: { log: text => output.push(text) },
      resolveApp: () => deployApp, requireReleasePins() {}, channelOf: () => 'prod', validateChannel: x => x,
      channelOrigin: () => root, openOrigin: () => originDir, nativePlatforms: () => ['ios'],
      loadSigner: () => signer, namesNative: () => true,
      bake: () => root, bakeJs: () => root, readBundle: () => bundle,
      readBuilds: () => [{ ...currentBuild, compat: { ...currentBuild.compat, inputs: { ...currentBuild.compat.inputs, platform: 'web' } } }],
      buildFor: () => { calls.push('native bake'); return currentBuild; },
      holdBundles() {}, rustPackage: () => false, resolve, sealedSourceEnv: (_, env) => env, writeAppleBatchReader() {},
      streams,
      streamCandidates: async (_, __, found) => found.map(entry => ({
        row: { kind: 'stream', platform: entry.platform, ...entry.stream, action: 'bundle', receipt: entry.cohort },
        build: entry.stream.compatibilityId === olderBuild.compat.id ? olderBuild : currentBuild,
        bundle,
      })),
      classify, streamBundle, publishStream, resolveKeysDir, verifyMarksWritable,
      refuse: message => { throw Error(message); },
    };
    const deploySource = readFileSync(fileURLToPath(new URL('./deploy.mjs', import.meta.url)), 'utf8');
    const fn = deploySource.slice(deploySource.indexOf('async function deployCaptured('), deploySource.indexOf('/** An explicitly supplied'));
    const deployCaptured = new Function(...Object.keys(bindings), fn + ';return deployCaptured;')(...Object.values(bindings));
    const opts = { _: ['multi'], platform: ['ios'], keys: root, json: true };
    const capsule = {
      version: 1, run: resolve(root, 'run'), sourceRoot, exactRoot, release: 'recover', app: deployApp,
      snapshot: { id: 'snapshot', sources: [{ repo: resolve(root, 'live'), roles: ['exact'], commit: 'a'.repeat(40) }] }, receipts: [],
    };

    // Dry run must trigger the iOS bake and plan repair of the current cohort without writing blobs.
    expect(await deployCaptured({ ...opts, yes: false }, capsule)).toBe(0);
    expect(calls).toEqual(['native bake']);
    const dry = JSON.parse(output.at(-1));
    expect(dry.rows.find(r => r.compatibilityId === olderBuild.compat.id)).toMatchObject({ action: 'current', seq: 3 });
    expect(dry.rows.find(r => r.compatibilityId === currentBuild.compat.id)).toMatchObject({ action: 'bundle', seq: 8 });
    expect(await originDir.get(blobPath(currentReceipt.sha256))).toBeNull();

    // Publish recovers both missing blobs and publishes seq 8 for the current cohort.
    calls.length = 0;
    expect(await deployCaptured({ ...opts, yes: true }, capsule)).toBe(0);
    expect(calls).toEqual(['native bake']);
    const outcome = JSON.parse(output.at(-1));
    expect(outcome.failed).toEqual([]);
    expect(outcome.published.find(r => r.compatibilityId === currentBuild.compat.id)).toMatchObject({ action: 'published', seq: 8 });
    expect(await originDir.get(blobPath(currentReceipt.sha256))).toEqual(currentReceipt.bytes);
    expect(await originDir.get(blobPath(currentEvidence.sha256))).toEqual(currentEvidence.bytes);
    expect(await admitHead(originDir, await originDir.head(currentStream), deployApp, currentStream))
      .toMatchObject({ usable: true, cohort: cohortReceipt(currentBuild) });

    // Once both cohorts are healthy, an unrelated forged stream must not force a native bake.
    const forgedStream = { channel: 'prod', compatibilityId: 'f'.repeat(32) };
    const forged = { ...olderHead, stream: { ...olderHead.stream, compatibilityId: forgedStream.compatibilityId } };
    await originDir.putHead(forgedStream, envelopeBytes(forged), { previousDigest: null });
    calls.length = 0;
    expect(await deployCaptured({ ...opts, yes: false }, capsule)).toBe(0);
    expect(calls).toEqual([]);
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test.each(['blob card', 'inline cohort'])('a cohort receipt surviving only in a later signed release record repairs the head (%s)', async kind => {
  const dir = mkdtempSync(join(tmpdir(), 'exact-later-record-receipt-'));
  try {
    const key = app.manifest.deploy.signing.keys.test;
    const signer = { keyId: 'test', sign: head => ({ keyId: 'test', ed25519: sign(null, canonicalBytes(head), privateKey).toString('base64') }) };
    const inputs = { app: app.id, platform: 'ios', store: { L: 'A' }, executors: [], trust: 'production', keys: { test: key } };
    const targetStream = { channel: 'prod', compatibilityId: compatibilityId(inputs) };
    const build = {
      version: 1, trust: 'production',
      compat: { id: targetStream.compatibilityId, target: 'aarch64-apple-ios', inputs },
      graph: { version: 1, sources: {}, artifacts: [{ name: 'app.plan', requires: {}, sha256: bundle.plan.sha256, bytes: bundle.plan.bytes.length }] },
      binary: { sha256: '3'.repeat(64) },
    };
    const cohort = cohortReceipt(build);
    const [receiptBlob] = cohortFiles(cohort);
    const originDir = new DirectoryOrigin(dir);

    // Current head at seq 7 is signed and matches the bundle, but carries no cohort receipt.
    const headWithoutReceipt = streamHead({ app, bundle, stream: targetStream, seq: 7, release: 'r7' });
    headWithoutReceipt.signature = signer.sign(headWithoutReceipt);
    await originDir.putHead(targetStream, envelopeBytes(headWithoutReceipt), { previousDigest: null });

    // A later signed release record at seq 8 holds the only surviving cohort receipt.
    const laterEnvelope = streamHead({ app, bundle, stream: targetStream, seq: 8, release: 'r8' });
    if (kind === 'blob card') {
      await originDir.put(blobPath(receiptBlob.sha256), receiptBlob.bytes, { immutable: true });
      laterEnvelope.cohortReceipt = receiptBlob.card;
    } else {
      laterEnvelope.cohort = cohort;
    }
    laterEnvelope.signature = signer.sign(laterEnvelope);
    await originDir.put(`${streamPath(targetStream)}/releases/r8.json`,
      Buffer.from(JSON.stringify({ platform: 'ios', envelope: laterEnvelope })), { immutable: true });

    // Push still refuses because the live head lacks a cohort receipt; deploy discovers it from r8.
    await expect(streams(originDir, app, targetStream.channel, { deploying: false }))
      .rejects.toThrow('the head carries no cohort receipt');
    const discovered = await streams(originDir, app, targetStream.channel, { deploying: true, platforms: ['ios'] });
    expect(discovered).toHaveLength(1);
    expect(discovered[0]).toMatchObject({ platform: 'ios', cohort, recovered: true });

    // Classify must request a head repair at seq 9 (above r8), not class it current.
    const keys = join(dir, 'keys');
    const table = await classify({
      app, origin: originDir, opts: { keys }, channel: targetStream.channel, snapshot: {}, release: 'repair',
      bundle, compat: { ios: build.compat }, builds: { ios: build }, platforms: ['ios'], wantOrigin: false,
      knownStreams: discovered,
    });
    expect(table.rows[0]).toMatchObject({
      action: 'bundle', seq: 9,
      changes: [{ name: 'exact.json', change: 'repair', note: 'the head carries no cohort receipt' }],
    });

    // Locked publish must also repair the head instead of returning current.
    const published = await publishStream({
      origin: originDir, app, signer, row: table.rows[0], release: 'repair',
      bundle, build, compat: build.compat, snapshot: {}, opts: { keys }, log() {},
    });
    expect(published).toMatchObject({
      action: 'published', seq: 9,
      changes: [{ name: 'exact.json', change: 'repair', note: 'the head carries no cohort receipt' }],
    });
    const repaired = await originDir.head(targetStream);
    expect(repaired.json.stream.seq).toBe(9);
    expect(repaired.json.cohortReceipt).toEqual(receiptBlob.card);
    expect(await admitHead(originDir, repaired, app, targetStream)).toMatchObject({ usable: true, cohort });

    // Once repaired, push accepts the stream and both classify and publish report current.
    expect(await streams(originDir, app, targetStream.channel, { deploying: false })).toHaveLength(1);
    const afterTable = await classify({
      app, origin: originDir, opts: { keys }, channel: targetStream.channel, snapshot: {}, release: 'again',
      bundle, compat: { ios: build.compat }, builds: { ios: build }, platforms: ['ios'], wantOrigin: false,
    });
    expect(afterTable.rows[0]).toMatchObject({ action: 'current', seq: 9 });
    const again = await publishStream({
      origin: originDir, app, signer, row: afterTable.rows[0], release: 'again',
      bundle, build, compat: build.compat, snapshot: {}, opts: { keys }, log() {},
    });
    expect(again).toMatchObject({ action: 'current', seq: 9 });
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('a signed cohort card compares IDN origins in ASCII form and rejects malformed URLs', async () => {
  const cohort = { version: 1, compat: { id: stream.compatibilityId, inputs: { keys: app.manifest.deploy.signing.keys } }, sources: {}, binary: '0'.repeat(64) };
  const receipt = canonicalBytes(cohort);
  const check = async (originUrl, cardUrl) => {
    const requested = [];
    const remote = {
      ...origin('https', {}), url: originUrl,
      getURL: async url => { requested.push(url); return url.startsWith('https://xn--caf-dma.example/') ? receipt : null; },
    };
    const { envelope } = JSON.parse(record(7, {
      cohortReceipt: { url: cardUrl, bytes: receipt.length, sha256: sha256(receipt) },
    }));
    const bytes = Buffer.from(JSON.stringify(envelope));
    return { admission: await admitHead(remote, { bytes, json: envelope }, app, stream), requested };
  };

  for (const [originUrl, cardUrl, expectedUrl] of [
    ['https://café.example', 'https://xn--caf-dma.example/receipt', 'https://xn--caf-dma.example/receipt'],
    ['https://xn--caf-dma.example', 'https://café.example/receipt', 'https://xn--caf-dma.example/receipt'],
    ['https://café.example', 'https://CAFÉ.example:443/receipt', 'https://xn--caf-dma.example/receipt'],
    ['https://café.example', 'https://caf%c3%a9.example/receipt', 'https://xn--caf-dma.example/receipt'],
    ['https://café.example', './receipt?v=1:2', `https://xn--caf-dma.example/${streamPath(stream)}/receipt?v=1:2`],
  ]) {
    const { admission, requested } = await check(originUrl, cardUrl);
    expect(admission, `${originUrl} -> ${cardUrl}`).toMatchObject({ usable: true, cohort });
    expect(requested).toEqual([expectedUrl]);
  }

  for (const [originUrl, cardUrl] of [
    ['https://café.example', 'https://cafe.example/receipt'],
    ['https://café.example', 'https://xn--caf-dma.example:444/receipt'],
    ['https://café.example', 'http://xn--caf-dma.example/receipt'],
    ['https://café.example', 'https://xn--caf-dma.example./receipt'],
    ['https://café.example', 'https://xn--bad-.example/receipt'],
    ['https://café.example', 'https://xn--caf-dma.example:/receipt'],
    ['https://café.example', 'https://xn--caf-dma.example/\treceipt'],
    ['https://café.example', 'https://user@xn--caf-dma.example/receipt'],
  ]) {
    const { admission, requested } = await check(originUrl, cardUrl);
    expect(admission.usable, `${originUrl} -> ${cardUrl}`).toBe(false);
    expect(requested).toEqual([]);
  }
});

test('authenticatedReleaseFloor scans large release histories without retaining parsed record bodies while latestRecord still recovers', async () => {
  const pad = 'x'.repeat(1024 * 1024);
  const cohort = { version: 1, compat: { id: stream.compatibilityId, inputs: { app: app.id, platform: 'ios', store: { L: 'A' }, trust: 'production', keys: app.manifest.deploy.signing.keys } }, sources: {}, binary: '0'.repeat(64) };
  const makeLargeRecord = (seq) => {
    const base = JSON.parse(record(seq, seq === 32 ? { cohort } : {}));
    return Buffer.from(JSON.stringify({ ...base, pad }));
  };
  const names = Array.from({ length: 32 }, (_, i) => `r${i + 1}.json`);
  let peakHeap = 0;
  const largeOrigin = {
    kind: 'directory', describe: () => 'large-history',
    list: async () => names,
    get: async (path) => {
      Bun.gc(true);
      peakHeap = Math.max(peakHeap, process.memoryUsage().heapUsed);
      const match = /\/releases\/r(\d+)\.json$/.exec(path);
      return match ? makeLargeRecord(Number(match[1])) : null;
    },
  };
  Bun.gc(true);
  const beforeHeap = process.memoryUsage().heapUsed;
  const scanned = await authenticatedReleaseFloor(largeOrigin, app, stream);
  Bun.gc(true);
  const afterHeap = process.memoryUsage().heapUsed;
  expect(scanned).toEqual({ known: true, empty: false, floor: 32 });
  // 32 x 1 MiB records would retain > 32 MiB if stored in a Map; streaming keeps growth bounded.
  expect(peakHeap - beforeHeap).toBeLessThan(16 * 1024 * 1024);
  expect(afterHeap - beforeHeap).toBeLessThan(8 * 1024 * 1024);

  // Recovery still reads and recovers the cohort from the highest signed record.
  const recovered = await latestRecord(origin('directory', { 'r32.json': record(32, { cohort }) }), app, stream);
  expect(recovered).toMatchObject({ cohort, envelope: { stream: { seq: 32 } } });
});

/** An app whose one key is a fresh composite key, its PEM in `root`, and a signer for its heads. */
async function compositeApp(root) {
  const pair = await generateCompositeKeyPair();
  writeFileSync(join(root, 'pq1.pem'), pair.pem, { mode: 0o600 });
  const compApp = { id: 'com.exact.comp', displayName: 'Comp', dir: root, manifest: { deploy: { signing: { key: 'pq1', keys: { pq1: pair.publicKey } } } } };
  const compStream = { channel: 'prod', compatibilityId: 'c'.repeat(32) };
  const signer = loadSigner(compApp, root);
  const signed = async (seq, fields = {}) => {
    const head = { ...streamHead({ app: compApp, bundle, stream: compStream, seq, release: `r${seq}` }), ...fields };
    head.signature = await signer.sign(head);
    return head;
  };
  return { compApp, compStream, signed };
}

test('a release record raises the floor when its envelope, written compactly, fits 64 KiB and its signature verifies', async () => {
  const floor = async (bytes, ...scope) => (await authenticatedReleaseFloor(origin('directory', { 'r1.json': Buffer.from(bytes) }), ...scope)).floor;
  const overBound = { sunset: { message: 'x'.repeat(70_000) } };
  const edCompact = JSON.parse(record(1)).envelope;
  const edIndented = `{"release":"r1","envelope":${JSON.stringify(edCompact).replace('{', `{${' '.repeat(70_000)}`)}}`;
  expect(edIndented.length).toBeGreaterThan(65_536);
  expect(await floor(edIndented, app, stream)).toBe(1);
  expect(await floor(record(1, overBound), app, stream)).toBeNull();

  // A composite record names its envelope's canonical bytes, and an indented copy signs the same head.
  const root = mkdtempSync(join(tmpdir(), 'exact-heads-comp-ws-'));
  try {
    const { compApp, compStream, signed } = await compositeApp(root);
    const head = await signed(1);
    const canonical = canonicalJson(head);
    for (const indented of [
      `{\n  "release": "r1",${' '.repeat(70_000)}\n  "envelope": ${canonical}\n}\n`,
      `${JSON.stringify({ release: 'r1', envelope: head }, null, 2)}\n`,
      `{"release":"r1","envelope":${canonical.replace('{', `{${' '.repeat(70_000)}`)}}`,
    ]) expect(await floor(indented, compApp, compStream)).toBe(1);
    const altered = { ...head, stream: { ...head.stream, seq: 9 } };
    expect(await floor(JSON.stringify({ release: 'r1', envelope: altered }, null, 2), compApp, compStream)).toBeNull();
    expect(await floor(JSON.stringify({ release: 'r1', envelope: await signed(1, overBound) }), compApp, compStream)).toBeNull();
  } finally { rmSync(root, { recursive: true, force: true }); }
}, 120_000);

/** `authenticatedReleaseFloor` over successive scans of one directory origin's release records, each `{ app, roots,
 * records }`, in a process whose `verifyHeads` counts what it is given: each scan's floor, and the envelopes in each
 * `exact-bake verify-head` run. */
function countedScans(scanStream, scans) {
  const here = dirname(fileURLToPath(import.meta.url));
  const verifyUrl = pathToFileURL(resolve(here, 'verify-heads.mjs')).href;
  const headsUrl = pathToFileURL(resolve(here, 'deploy-heads.mjs')).href;
  const file = join(cache, `states-${++origins}.json`);
  const encoded = scans.map(({ records, ...scan }) => ({ ...scan, records: Object.fromEntries(Object.entries(records).map(([name, bytes]) => [name, bytes.toString('base64')])) }));
  writeFileSync(file, JSON.stringify(encoded));
  const script = `
    import { mock } from 'bun:test';
    import { readFileSync } from 'node:fs';
    const verify = await import(${JSON.stringify(verifyUrl)});
    const { verifyHeads } = verify, runs = [];
    mock.module(${JSON.stringify(verifyUrl)}, () => ({ ...verify, verifyHeads(bodies, ...rest) {
      runs.push(bodies.length);
      return verifyHeads(bodies, ...rest);
    } }));
    const { authenticatedReleaseFloor } = await import(${JSON.stringify(headsUrl)});
    let records = {};
    const read = (path) => records[path.split('/').at(-1)];
    const origin = { kind: 'directory', describe: () => 'counted', list: async () => Object.keys(records),
      get: async (path) => (read(path) ? Buffer.from(read(path), 'base64') : null) };
    const out = [];
    for (const scan of JSON.parse(readFileSync(${JSON.stringify(file)}, 'utf8'))) {
      ({ records } = scan);
      runs.length = 0;
      const { floor } = await authenticatedReleaseFloor(origin, scan.app, ${JSON.stringify(scanStream)}, scan.roots);
      out.push({ floor: String(floor), runs: [...runs] });
    }
    console.log(JSON.stringify(out));`;
  const run = Bun.spawnSync([process.execPath, '--eval', script], { env: process.env, stdout: 'pipe', stderr: 'pipe' });
  expect(run.exitCode, run.stderr.toString()).toBe(0);
  return JSON.parse(run.stdout.toString());
}

test('a composite release record is checked once on this machine while its bytes stay the same, in batches the verifier takes', async () => {
  const root = mkdtempSync(join(tmpdir(), 'exact-heads-comp-batch-'));
  try {
    const { compApp, compStream, signed } = await compositeApp(root);
    const recordOf = async (release, seq) => Buffer.from(stringifyExactJson({ release, envelope: await signed(seq) }));
    const records = {};
    for (let seq = 1; seq <= 70; seq++) records[`r${seq}.json`] = await recordOf(`r${seq}`, seq);
    const forged = await signed(70);
    forged.stream = { ...forged.stream, seq: 99 };
    records['forged.json'] = Buffer.from(JSON.stringify({ release: 'forged', envelope: forged }));
    // Another directory at the origin's address, whose r70.json authenticates seq 99.
    const replaced = { ...records, 'r70.json': await recordOf('r70', 99) };
    const wide = { 'wide.json': await recordOf('wide', 2n ** 53n + 1n) };
    expect(countedScans(compStream, [records, records, replaced, wide, wide].map((each) => ({ app: compApp, records: each })))).toEqual([
      { floor: '70', runs: [64, 7] },
      // A later scan, as each save under `push --watch` makes, checks only the record that did not authenticate.
      { floor: '70', runs: [1] },
      { floor: '99', runs: [2] },
      { floor: '9007199254740993', runs: [1] },
      { floor: '9007199254740993', runs: [] },
    ]);
  } finally { rmSync(root, { recursive: true, force: true }); }
}, 300_000);

test('a release record counts, and is kept, under the key table the stream\'s binary embeds, whatever the manifest names now', async () => {
  const root = mkdtempSync(join(tmpdir(), 'exact-heads-comp-roots-'));
  try {
    const { compApp, compStream, signed } = await compositeApp(root);
    const second = await generateCompositeKeyPair();
    writeFileSync(join(root, 'pq2.pem'), second.pem, { mode: 0o600 });
    const roots = { ...compApp.manifest.deploy.signing.keys, pq2: second.publicKey };
    const bothApp = { ...compApp, manifest: { deploy: { signing: { key: 'pq2', keys: roots } } } };
    const head9 = streamHead({ app: compApp, bundle, stream: compStream, seq: 9, release: 'r9' });
    head9.signature = await loadSigner(bothApp, root).sign(head9);
    const records = {
      'r3.json': Buffer.from(stringifyExactJson({ release: 'r3', envelope: await signed(3) })),
      'r9.json': Buffer.from(stringifyExactJson({ release: 'r9', envelope: head9 })),
    };
    expect(countedScans(compStream, [
      { app: bothApp, roots, records },
      // The manifest dropped pq2, which the binary still carries: its record still counts, kept under the same table.
      { app: compApp, roots, records },
      // Under another table, such as the manifest's, each record is checked again and pq2's does not count.
      { app: compApp, records },
    ])).toEqual([{ floor: '9', runs: [2] }, { floor: '9', runs: [] }, { floor: '3', runs: [2] }]);
  } finally { rmSync(root, { recursive: true, force: true }); }
}, 300_000);
