// Composite MLDSA65-Ed25519-SHA512 keygen, RFC 10073 vector, PEM loading,
// and AppDrop URL matching unit tests (LLP 1026 D11; #3024).
import { expect, test } from 'bun:test';
import { spawn, spawnSync } from 'node:child_process';
import { createPrivateKey } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { COMPOSITE_ALGORITHM, COMPOSITE_KEY_PREFIX, COMPOSITE_PUBLIC_KEY_BYTES, COMPOSITE_SIGNATURE_BYTES, ML_DSA_65_PUBLIC_KEY_BYTES, ML_DSA_65_SIGNATURE_BYTES, UPDATE_HEAD_CONTEXT, buildCompositeMPrime } from './deploy-composite.mjs';
import { inspectHead } from './deploy-heads.mjs';
import { Refusal, canonicalBytes, canonicalJson, loadSigner } from './deploy-signing.mjs';
import { AppDropOrigin, isAppdropSpec, sha256 } from './origin.mjs';
import { streamHead } from './publisher.mjs';
import { verifyHeads } from './verify-heads.mjs';

const ROOT = resolve(fileURLToPath(new URL('..', import.meta.url)));
const DEPLOY = resolve(ROOT, 'scripts/deploy.mjs');
const RFC_VECTOR = JSON.parse(readFileSync(resolve(ROOT, 'update/tests/it/fixtures/trust/rfc10073-mldsa65-ed25519-sha512.json'), 'utf8'));
const COMPOSITE_LABEL = Buffer.from('COMPSIG-MLDSA65-Ed25519-SHA512');

function runKeygen(args) {
  return spawnSync(process.execPath, [DEPLOY, 'keygen', ...args], { cwd: ROOT, encoding: 'utf8' });
}

function expectRefusal(fn, pattern) {
  let caught;
  try { fn(); } catch (error) { caught = error; }
  expect(caught).toBeInstanceOf(Refusal);
  if (pattern) expect(caught.message).toMatch(pattern);
  return caught;
}

function bundleOf(text) {
  const bytes = Buffer.from(text);
  return { plan: { bytes, sha256: sha256(bytes), formatVersion: 4, kernelSchema: '0'.repeat(16) }, assets: [] };
}

async function verifyComposite(publicKeyBytes, message, signatureBytes, context = UPDATE_HEAD_CONTEXT) {
  const pk = Buffer.from(publicKeyBytes), sig = Buffer.from(signatureBytes), ctx = Buffer.from(context);
  if (pk.length !== COMPOSITE_PUBLIC_KEY_BYTES || sig.length !== COMPOSITE_SIGNATURE_BYTES || ctx.length > 255) return false;
  const mPrime = buildCompositeMPrime(message, ctx);
  try {
    const edKey = await crypto.subtle.importKey('raw', pk.subarray(ML_DSA_65_PUBLIC_KEY_BYTES), 'Ed25519', false, ['verify']);
    if (!await crypto.subtle.verify('Ed25519', edKey, sig.subarray(ML_DSA_65_SIGNATURE_BYTES), mPrime)) return false;
    const pqKey = await crypto.subtle.importKey('raw-public', pk.subarray(0, ML_DSA_65_PUBLIC_KEY_BYTES), 'ML-DSA-65', false, ['verify']);
    return await crypto.subtle.verify({ name: 'ML-DSA-65', context: COMPOSITE_LABEL }, pqKey, sig.subarray(0, ML_DSA_65_SIGNATURE_BYTES), mPrime);
  } catch { return false; }
}

test('RFC 10073 vector verifies through verifyComposite, and a signed head fails when one byte of either part changes', async () => {
  const m = Buffer.from(RFC_VECTOR.m, 'base64');
  const ctx = Buffer.from(RFC_VECTOR.ctx, 'base64');
  const pk = Buffer.from(RFC_VECTOR.pk, 'base64');
  const s = Buffer.from(RFC_VECTOR.s, 'base64');
  const sWithCtx = Buffer.from(RFC_VECTOR.sWithContext, 'base64');
  expect(pk.length).toBe(COMPOSITE_PUBLIC_KEY_BYTES);
  expect(s.length).toBe(COMPOSITE_SIGNATURE_BYTES);
  expect(sWithCtx.length).toBe(COMPOSITE_SIGNATURE_BYTES);

  expect(await verifyComposite(pk, m, s, Buffer.alloc(0))).toBe(true);
  expect(await verifyComposite(pk, m, sWithCtx, ctx)).toBe(true);
  expect(await verifyComposite(pk, m, s, ctx)).toBe(false);
  expect(await verifyComposite(pk, m, sWithCtx, Buffer.alloc(0))).toBe(false);

  const root = mkdtempSync(join(tmpdir(), 'exact-comp-vec-'));
  try {
    const kg = runKeygen(['vec', '--keys', root, '--json']);
    expect(kg.status, kg.stderr).toBe(0);
    const { publicKey } = JSON.parse(kg.stdout);
    const app = { id: 'com.exact.vec', displayName: 'Vec', dir: root, manifest: { deploy: { signing: { key: 'vec', keys: { vec: publicKey } } } } };
    const signer = loadSigner(app, root);
    const stream = { channel: 'prod', compatibilityId: 'a'.repeat(32) };
    const head = streamHead({ app, bundle: bundleOf('vector plan'), stream, seq: 1, release: 'r-vec' });
    head.signature = await signer.sign(head);

    const rawPk = Buffer.from(publicKey.slice(COMPOSITE_KEY_PREFIX.length), 'base64');
    const rawSig = Buffer.from(head.signature[COMPOSITE_ALGORITHM], 'base64');
    const canonical = canonicalBytes(head);
    expect(rawSig.length).toBe(COMPOSITE_SIGNATURE_BYTES);
    expect(await verifyComposite(rawPk, canonical, rawSig)).toBe(true);

    // Flip one byte in the ML-DSA-65 part -> both publisher verifier and exact-bake refuse.
    const badPq = Buffer.from(rawSig);
    badPq[0] ^= 0x01;
    expect(await verifyComposite(rawPk, canonical, badPq)).toBe(false);
    const badPqBytes = Buffer.from(`${canonicalJson({ ...head, signature: { keyId: 'vec', [COMPOSITE_ALGORITHM]: badPq.toString('base64') } })}\n`);
    expect(verifyHeads([badPqBytes], app, stream, 'production')[0].problem).toContain('does not verify');

    // Flip one byte in the Ed25519 part -> both publisher verifier and exact-bake refuse.
    const badEd = Buffer.from(rawSig);
    badEd[ML_DSA_65_SIGNATURE_BYTES] ^= 0x01;
    expect(await verifyComposite(rawPk, canonical, badEd)).toBe(false);
    const badEdBytes = Buffer.from(`${canonicalJson({ ...head, signature: { keyId: 'vec', [COMPOSITE_ALGORITHM]: badEd.toString('base64') } })}\n`);
    expect(verifyHeads([badEdBytes], app, stream, 'production')[0].problem).toContain('does not verify');

    // Unmodified canonical bytes verify cleanly through exact-bake verify-head.
    const goodBytes = Buffer.from(`${canonicalJson(head)}\n`);
    expect(verifyHeads([goodBytes], app, stream, 'production')[0]).toMatchObject({ authenticated: true });
  } finally { rmSync(root, { recursive: true, force: true }); }
}, 600_000);

test('keygen defaults to composite, supports --algorithm ed25519, and loadSigner refuses malformed or mismatched keys by name', async () => {
  const root = mkdtempSync(join(tmpdir(), 'exact-comp-keygen-'));
  try {
    // 1. Default keygen makes a composite key (two PKCS#8 blocks: 54-byte seed ML-DSA-65 then Ed25519).
    const kg = runKeygen(['comp-default', '--keys', root, '--json']);
    expect(kg.status, kg.stderr).toBe(0);
    const { publicKey, path } = JSON.parse(kg.stdout);
    expect(publicKey.startsWith(COMPOSITE_KEY_PREFIX)).toBe(true);
    expect(Buffer.from(publicKey.slice(COMPOSITE_KEY_PREFIX.length), 'base64').length).toBe(COMPOSITE_PUBLIC_KEY_BYTES);
    if (process.platform !== 'win32') expect(statSync(path).mode & 0o777).toBe(0o600);
    const pem = readFileSync(path, 'utf8');
    const blocks = [...pem.matchAll(/-----BEGIN PRIVATE KEY-----[\s\S]*?-----END PRIVATE KEY-----/g)].map(m => m[0]);
    expect(blocks.length).toBe(2);
    const pqPriv = createPrivateKey(blocks[0]);
    const edPriv = createPrivateKey(blocks[1]);
    expect(pqPriv.asymmetricKeyType).toBe('ml-dsa-65');
    expect(pqPriv.export({ type: 'pkcs8', format: 'der' }).length).toBe(54);
    expect(edPriv.asymmetricKeyType).toBe('ed25519');

    // Explicit --algorithm MLDSA65-Ed25519-SHA512 also works, and refuses overwrite.
    expect(runKeygen(['comp-explicit', '--algorithm', COMPOSITE_ALGORITHM, '--keys', root, '--json']).status).toBe(0);
    expect(runKeygen(['comp-default', '--keys', root]).status).toBe(1);

    // --algorithm ed25519 writes a single Ed25519 PKCS#8 block and bare 32-byte public key.
    const kgEd = runKeygen(['ed-key', '--algorithm', 'ed25519', '--keys', root, '--json']);
    expect(kgEd.status, kgEd.stderr).toBe(0);
    const edJson = JSON.parse(kgEd.stdout);
    expect(edJson.publicKey.includes(':')).toBe(false);
    expect(Buffer.from(edJson.publicKey, 'base64').length).toBe(32);
    const edPemBlocks = [...readFileSync(edJson.path, 'utf8').matchAll(/-----BEGIN PRIVATE KEY-----[\s\S]*?-----END PRIVATE KEY-----/g)];
    expect(edPemBlocks.length).toBe(1);
    expect(createPrivateKey(edPemBlocks[0][0]).asymmetricKeyType).toBe('ed25519');

    // Unknown --algorithm and --algorithm on non-keygen are refused by name.
    const badAlg = runKeygen(['bad', '--algorithm', 'ml-dsa-87', '--keys', root]);
    expect(badAlg.status).toBe(1);
    expect(badAlg.stderr).toContain('ml-dsa-87');
    const nonKeygen = spawnSync(process.execPath, [DEPLOY, 'caltrain', '--algorithm', 'ed25519'], { cwd: ROOT, encoding: 'utf8' });
    expect(nonKeygen.status).toBe(1);
    expect(nonKeygen.stderr).toContain('--algorithm');

    // Composite signer loads cleanly and has no signBytes; AppDrop refuses it.
    const compApp = { id: 'com.exact.k', displayName: 'K', dir: root, manifest: { deploy: { signing: { key: 'comp-default', keys: { 'comp-default': publicKey } } } } };
    const compSigner = loadSigner(compApp, root);
    expect(compSigner.algorithm).toBe(COMPOSITE_ALGORITHM);
    expect(compSigner.publicKey).toBe(publicKey);
    expect('signBytes' in compSigner).toBe(false);
    expect(compSigner.signBytes).toBeUndefined();
    expect(() => new AppDropOrigin('https://appdrop.app/u/832cad2da443ed7c9e8948f16e5b137d').useSigner(compSigner)).toThrow(/Ed25519/);

    // Single ML-DSA-65 block refused by name.
    writeFileSync(join(root, 'one-block.pem'), `${blocks[0]}\n`, { mode: 0o600 });
    expectRefusal(
      () => loadSigner({ ...compApp, manifest: { deploy: { signing: { key: 'one-block', keys: { 'one-block': publicKey } } } } }, root),
      /1 PEM block|two PKCS#8 blocks/i,
    );

    // Single Ed25519 block against composite manifest refused by name.
    expectRefusal(
      () => loadSigner({ ...compApp, manifest: { deploy: { signing: { key: 'ed-key', keys: { 'ed-key': publicKey } } } } }, root),
      /MLDSA65-Ed25519-SHA512.*Ed25519|Ed25519.*MLDSA65-Ed25519-SHA512/i,
    );

    // Reversed two blocks (Ed25519 before ML-DSA-65) refused by name.
    writeFileSync(join(root, 'reversed.pem'), `${blocks[1]}\n${blocks[0]}\n`, { mode: 0o600 });
    expectRefusal(
      () => loadSigner({ ...compApp, manifest: { deploy: { signing: { key: 'reversed', keys: { reversed: publicKey } } } } }, root),
      /reversed/i,
    );

    // Composite manifest entry whose Ed25519 part differs refused by name.
    const rawPub = Buffer.from(publicKey.slice(COMPOSITE_KEY_PREFIX.length), 'base64');
    const badEdPart = Buffer.from(rawPub);
    badEdPart[1952] ^= 0x01;
    expectRefusal(
      () => loadSigner({ ...compApp, manifest: { deploy: { signing: { key: 'comp-default', keys: { 'comp-default': `${COMPOSITE_KEY_PREFIX}${badEdPart.toString('base64')}` } } } } }, root),
      /Ed25519 part/i,
    );

    // Composite manifest entry whose ML-DSA-65 part differs refused by name.
    const badPqPart = Buffer.from(rawPub);
    badPqPart[0] ^= 0x01;
    expectRefusal(
      () => loadSigner({ ...compApp, manifest: { deploy: { signing: { key: 'comp-default', keys: { 'comp-default': `${COMPOSITE_KEY_PREFIX}${badPqPart.toString('base64')}` } } } } }, root),
      /ML-DSA-65 part/i,
    );
  } finally { rmSync(root, { recursive: true, force: true }); }
}, 600_000);

// Key creation is one exclusive filesystem operation: two runs racing for an id cannot both report a public half while
// the second silently replaces the private half behind the first one's result.
test('concurrent keygen has one truthful winner', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'exact-keygen-'));
  try {
    const run = () => new Promise((done) => {
      const child = spawn(process.execPath, [DEPLOY, 'keygen', 'race', '--keys', dir, '--json']);
      let stdout = '', stderr = '';
      child.stdout.on('data', (bytes) => { stdout += bytes; });
      child.stderr.on('data', (bytes) => { stderr += bytes; });
      child.on('close', (code) => done({ code, stdout, stderr }));
    });
    const attempts = await Promise.all([run(), run()]);
    const winners = attempts.filter((attempt) => attempt.code === 0);
    const losers = attempts.filter((attempt) => attempt.code !== 0);
    expect(winners.length, JSON.stringify(attempts)).toBe(1);
    expect(losers[0].stderr).toContain('a signing key is never overwritten');
    const { publicKey } = JSON.parse(winners[0].stdout);
    expect(publicKey.startsWith(COMPOSITE_KEY_PREFIX)).toBe(true);
    expect(loadSigner({ dir, manifest: { deploy: { signing: { key: 'race', keys: { race: publicKey } } } } }, dir).publicKey).toBe(publicKey);
  } finally { rmSync(dir, { recursive: true, force: true }); }
}, 600_000);

test('Ed25519 PEM preserves OpenSSL Bag Attributes preamble while composite PEM stays strict, and isAppdropSpec matches explicit URLs', async () => {
  const root = mkdtempSync(join(tmpdir(), 'exact-comp-bag-'));
  try {
    const kgEd = runKeygen(['ed-bag', '--algorithm', 'ed25519', '--keys', root, '--json']);
    const kgPq = runKeygen(['pq-bag', '--keys', root, '--json']);
    expect(kgEd.status).toBe(0);
    expect(kgPq.status).toBe(0);
    const edJson = JSON.parse(kgEd.stdout);
    const pqJson = JSON.parse(kgPq.stdout);

    const bagPreamble = 'Bag Attributes\n    friendlyName: release-key\n    localKeyID: 01 02 03\nKey Attributes: <No Attributes>\n';
    const rawEdPem = readFileSync(edJson.path, 'utf8');
    writeFileSync(edJson.path, `${bagPreamble}${rawEdPem}`, { mode: 0o600 });
    const edApp = { id: 'com.exact.bag', displayName: 'Bag', dir: root, manifest: { deploy: { signing: { key: 'ed-bag', keys: { 'ed-bag': edJson.publicKey } } } } };
    const edSigner = loadSigner(edApp, root);
    const stream = { channel: 'prod', compatibilityId: 'a'.repeat(32) };
    const head = streamHead({ app: edApp, bundle: bundleOf('bag plan'), stream, seq: 1, release: 'r-bag' });
    head.signature = await edSigner.sign(head);
    expect(inspectHead({ bytes: Buffer.from(`${JSON.stringify(head)}\n`), json: head }, edApp, stream)).toMatchObject({ usable: true, authenticated: true, seq: 1 });

    // Single Ed25519 PEM with OpenSSL trailing boundary whitespace (bare CR at EOF, tabs, VT/FF) still loads,
    // while CR-only line endings, garbage after END, and stray unclosed boundaries remain refused.
    for (const [name, content] of [
      ['ed-cr', `${rawEdPem.trimEnd()}\r`],
      ['ed-crr', `${rawEdPem.trimEnd()}\r\r`],
      ['ed-ws', rawEdPem.replace('BEGIN PRIVATE KEY-----', 'BEGIN PRIVATE KEY-----\t\r').trimEnd() + ' \t\r\v\f'],
    ]) {
      writeFileSync(join(root, `${name}.pem`), Buffer.from(content, 'latin1'), { mode: 0o600 });
      const s = loadSigner({ ...edApp, manifest: { deploy: { signing: { key: name, keys: { [name]: edJson.publicKey } } } } }, root);
      expect(s.algorithm).toBe('ed25519');
      expect(s.publicKey).toBe(edJson.publicKey);
    }
    for (const [name, content] of [
      ['ed-garbage', rawEdPem.replace('END PRIVATE KEY-----', 'END PRIVATE KEY-----garbage')],
      ['ed-cr-only', rawEdPem.replaceAll('\n', '\r')],
      ['stray', `${rawEdPem}\n-----BEGIN PRIVATE KEY-----\ntruncated\n`],
    ]) {
      writeFileSync(join(root, `${name}.pem`), Buffer.from(content, 'latin1'), { mode: 0o600 });
      expectRefusal(
        () => loadSigner({ ...edApp, manifest: { deploy: { signing: { key: name, keys: { [name]: edJson.publicKey } } } } }, root),
        /PEM boundary/i,
      );
    }

    // Annotations and non-space/tab outside lines on a two-block composite PEM remain refused.
    const cleanPqPem = readFileSync(pqJson.path, 'utf8');
    writeFileSync(pqJson.path, `${bagPreamble}${cleanPqPem}`, { mode: 0o600 });
    expectRefusal(
      () => loadSigner({ ...edApp, manifest: { deploy: { signing: { key: 'pq-bag', keys: { 'pq-bag': pqJson.publicKey } } } } }, root),
      /unexpected content outside PEM blocks/i,
    );
    writeFileSync(join(root, 'pq-cr-outside.pem'), `${cleanPqPem}\r`, { mode: 0o600 });
    expectRefusal(
      () => loadSigner({ ...edApp, manifest: { deploy: { signing: { key: 'pq-cr-outside', keys: { 'pq-cr-outside': pqJson.publicKey } } } } }, root),
      /unexpected content outside PEM blocks/i,
    );

    // isAppdropSpec matches both shorthand and explicit AppDrop URLs (used by smoke.mjs deploy).
    expect(isAppdropSpec('appdrop')).toBe(true);
    expect(isAppdropSpec(`https://appdrop.app/u/${'a'.repeat(32)}`)).toBe(true);
    expect(isAppdropSpec(`http://127.0.0.1:8787/u/${'0'.repeat(32)}/`)).toBe(true);
    expect(isAppdropSpec('https://updates.example.invalid')).toBe(false);
    expect(isAppdropSpec('https://appdrop.app/u/short')).toBe(false);
    expect(isAppdropSpec(null)).toBe(false);
  } finally { rmSync(root, { recursive: true, force: true }); }
}, 60_000);
