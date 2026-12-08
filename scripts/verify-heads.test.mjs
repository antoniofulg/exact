import { expect, test } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { generateKeyPairSync, sign } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { compatibilityId } from './app.mjs';
import { generateCompositeKeyPair } from './deploy-composite.mjs';
import { inspectHead } from './deploy-heads.mjs';
import { canonicalBytes } from './deploy-signing.mjs';
import { sha256 } from './origin.mjs';
import { verifyCohortInputs, verifyHeads } from './verify-heads.mjs';

const fixture = new URL('../update/tests/it/fixtures/publisher/', import.meta.url);
const { privateKey, publicKey } = generateKeyPairSync('ed25519');
const key = publicKey.export({ type: 'spki', format: 'der' }).subarray(-32).toString('base64');
const app = { id: 'com.exact.reader', displayName: 'Reader', manifest: { deploy: { signing: { keys: { test: key } } } } };
const stream = { channel: 'prod', compatibilityId: 'a'.repeat(32) };
const plan = { url: './plan', sha256: sha256(Buffer.from('plan')), bytes: 4, formatVersion: 4, kernelSchema: '0'.repeat(16) };
const head = { exact: 1, app: { id: app.id, name: app.displayName }, plan,
  stream: { app: app.id, ...stream, seq: 7 }, release: 'old' };

function signed(value = head, spell = (text) => text) {
  const body = spell(canonicalBytes(value).toString());
  const signature = { keyId: 'test', ed25519: sign(null, Buffer.from(body), privateKey).toString('base64') };
  return `${body.slice(0, -1)},"signature":${JSON.stringify(signature)}}`;
}

function paddedTo(bytes, extension = '1') {
  const empty = signed().replace('"signature":{', `"signature":{"extension":${extension},"padding":"é",`);
  return empty.replace('"padding":"é"', `"padding":"é${'x'.repeat(bytes - Buffer.byteLength(empty))}"`);
}

function fixtures() {
  const bytes = readFileSync(new URL('exact.json', fixture));
  const historical = readFileSync(new URL('historical-ed25519.json', fixture));
  const original = JSON.parse(bytes);
  const app = { id: original.app.id, displayName: original.app.name, manifest: { deploy: { signing: { keys: {
    'caltrain-2026': readFileSync(new URL('caltrain-2026.pub', fixture), 'utf8').trim(),
  } } } } };
  const entryDigest = sha256(readFileSync(new URL('canonical.bin', fixture)));
  return { app, stream: original.stream, entryDigest, bytes, historical };
}

const equal = (name, text, outcome = 'authenticated', extra) => ({ name, text, equal: outcome, ...extra });
/** The historical fixture with the first of each repeated member removed. */
const readOnce = bytes => bytes.toString().replace('"seq":1.5,', '').replace('"keyId":"first",', '').replace('"ed25519":"ignored",', '');
const disagreement = (name, text, native, script, reason, extra) => ({ name, text, native, script, reason, ...extra });

function scriptAnswer(bytes, app, stream) {
  const answer = inspectHead({ bytes }, app, stream);
  if (!answer.usable) {
    const id = answer.problem.startsWith('the head is for ')
      ? JSON.parse(new TextDecoder().decode(bytes)).app.id : app.id;
    const foreign = id !== app.id && answer.problem === `the head is for ${id}; this binary is ${app.id}`;
    return { outcome: foreign ? 'foreignApp' : 'refused', problem: answer.problem };
  }
  const { app: identity, plan, stream: card, assets, sunset, release, signature, cohort, cohortReceipt } = answer.head;
  return {
    outcome: answer.authenticated ? 'authenticated' : 'unsigned',
    entryDigest: sha256(canonicalBytes(answer.head)),
    head: {
      app: identity, plan, stream: { app: null, ...card },
      assets: assets ?? null, sunset: sunset ? { store: null, ...sunset } : null,
      release: release ?? null, signature: signature ? { keyId: signature.keyId } : null,
    },
    inlineCohort: cohort ?? null,
    cohortCard: cohortReceipt ?? null,
  };
}

function nativeAnswer(answer) {
  if (answer.problem) return { outcome: answer.foreignApp ? 'foreignApp' : 'refused', problem: answer.problem };
  return { outcome: answer.authenticated ? 'authenticated' : 'unsigned',
    entryDigest: answer.entryDigest, head: answer.head, inlineCohort: answer.inlineCohort?.value ?? null,
    cohortCard: answer.cohortCard?.value ?? null };
}

test('native head inspection against the origin/main script reader', () => {
  const fixture = fixtures();
  const foreign = { id: 'com.exact.neighbor', name: 'Neighbor' };
  const foreignWithExtension = `{"exact":2,"app":${JSON.stringify(foreign)},"extension":1e400}`;
  const contexts = {
    production: [app, stream, 'production'],
    development: [{ ...app, manifest: {} }, stream, 'development'],
    keyedDevelopment: [app, stream, 'development'],
    fixture: [fixture.app, fixture.stream, 'production'],
    renamed: [{ ...fixture.app, displayName: 'Renamed' }, fixture.stream, 'production'],
    unkeyed: [{ ...fixture.app, manifest: {} }, fixture.stream, 'production'],
    wrongChannel: [fixture.app, { ...fixture.stream, channel: 'canary' }, 'production'],
    wrongCohort: [fixture.app, { ...fixture.stream, compatibilityId: 'b'.repeat(32) }, 'production'],
  };
  const details = signed({ ...head, assets: { ...planCard('./assets'), count: 1 },
    sunset: { message: 'Move to the new stream', store: 'https://example.com/store' } });
  const inlineRaw = '{ "signature": "example", "wide": 9007199254740993 }';
  const inlineCanonical = '{"wide":9007199254740993}';
  const inlineSigned = signed({ ...head, cohort: { signature: 'example', wide: 'wide' } },
    text => text.replace('"wide":"wide"', '"wide":9007199254740993'))
    .replace('{"signature":"example","wide":9007199254740993}', inlineRaw);
  const cohortCard = { ...planCard('./cohort'), chunked: true, extra: 'kept' };
  const cardCanonical = canonicalBytes(cohortCard).toString();
  const cardRaw = JSON.stringify(cohortCard, null, 1);
  const withCard = signed({ ...head, cohortReceipt: cohortCard }).replace(cardCanonical, cardRaw);
  const widerOnReencode = paddedTo(65_536, '1e3');
  const smallerOnReencode = paddedTo(65_537, '"\\/"');
  const reencodedSize = text => Buffer.byteLength(JSON.stringify(JSON.parse(text)));
  expect(reencodedSize(widerOnReencode)).toBe(65_537);
  expect(reencodedSize(smallerOnReencode)).toBe(65_536);

  const rows = [
    equal('current Ed25519 fixture', fixture.bytes, 'authenticated', { context: 'fixture', digest: fixture.entryDigest }),
    equal('historical Ed25519 fixture', fixture.historical, 'refused',
      { context: 'fixture', nativeProblem: 'the member name "seq" repeats' }),
    disagreement('historical Ed25519 fixture without its repeated members', readOnce(fixture.historical), 'authenticated', 'refused',
      'Native is right because it verifies the fixture’s canonical bytes and accepts its historical signature encoding.',
      { context: 'fixture', digest: fixture.entryDigest }),
    disagreement('a signed head after a display name change', fixture.bytes, 'authenticated', 'refused',
      'Native is right because the app ID binds identity and the display name is presentation metadata.',
      { context: 'renamed', digest: fixture.entryDigest, scriptProblem: 'the head calls ' }),
    disagreement('a signed head with no production trust roots', fixture.bytes, 'refused', 'unsigned',
      'Native is right because production requires verification keys.',
      { context: 'unkeyed', nativeProblem: 'production updater requires at least one verification key' }),
    equal('a signed head for the wrong channel', fixture.bytes, 'refused',
      { context: 'wrongChannel', problem: 'the head is for channel prod; this binary is canary' }),
    equal('a signed head for the wrong cohort', fixture.bytes, 'refused',
      { context: 'wrongCohort', problem: `the head is for cohort ${fixture.stream.compatibilityId}; this binary is ${'b'.repeat(32)}` }),
    equal('plan, asset, stream, release and sunset metadata', details),
    equal('a carried cohort card', withCard, 'authenticated',
      { receipt: ['cohortCard', { raw: cardRaw, canonical: cardCanonical, value: cohortCard }] }),
    disagreement('a wide inline cohort', inlineSigned, 'authenticated', 'refused',
      'Native is right because its canonical bytes preserve the signed integer exactly.',
      { receipt: ['inlineCohort', { raw: inlineRaw, canonical: inlineCanonical, value: { signature: 'example', wide: 9007199254740993n } }] }),
    equal('a repeated signed member', signed().replace('"release":', '"release":"ignored","release":'), 'refused',
      { nativeProblem: 'the member name "release" repeats', scriptProblem: 'the member name "release" repeats' }),
    equal('a changed signed member', signed().replace('"release":"old"', '"release":"bad"'), 'refused'),
    equal('a foreign exact 1 head', signed({ ...head, app: foreign }), 'foreignApp'),
    disagreement('a foreign exact 2 head', JSON.stringify({ exact: 2, app: foreign }), 'foreignApp', 'refused',
      'Native is right because discovery skips a different app before interpreting its envelope version.',
      { scriptProblem: 'the envelope is exact 2' }),
    disagreement('a foreign exact 2 head with an out-of-range extension', foreignWithExtension, 'foreignApp', 'refused',
      'Native is right because discovery needs only the app ID from a foreign version.'),
    disagreement('a foreign exact 2 head with a lone surrogate in an extension name',
      `{"exact":2,"app":${JSON.stringify(foreign)},"\\ud800":1}`, 'foreignApp', 'refused',
      'Native is right because discovery does not need to decode unrelated member names.'),
    disagreement('a foreign exact 1 head with escaped app and ID names and an unrelated surrogate',
      signed({ ...head, app: foreign }).replace('"app":{', '"\\u0061pp":{"\\udc00":1,')
        .replace('"id":', '"\\u0069d":'), 'foreignApp', 'refused',
      'Native is right because a readable app ID is enough to skip a different app.',
      { nativeProblem: `the head is for ${foreign.id}; this binary is ${app.id}`, scriptProblem: 'an escaped lone surrogate' }),
    equal('a same-app head with a lone surrogate in an extension name',
      signed().replace('"signature":{', '"\\ud800":1,"signature":{'), 'refused',
      { nativeProblem: 'the envelope is not JSON:' }),
    equal('a Serde-wrapped foreign head with an out-of-range extension',
      JSON.stringify({ '$serde_json::private::RawValue': foreignWithExtension }), 'refused'),
    equal('an array containing a foreign head as a string',
      JSON.stringify([JSON.stringify({ exact: 2, app: foreign })]), 'refused'),
    equal('an array containing a foreign app as a string',
      JSON.stringify({ ...head, app: [JSON.stringify(foreign)] }), 'refused'),
    equal('a same-app head with an out-of-range extension', foreignWithExtension.replace(foreign.id, app.id), 'refused',
      { nativeProblem: 'number out of range' }),
    equal('a foreign ID superseded by the current ID',
      signed().replace(`"id":"${app.id}"`, `"id":"${foreign.id}","id":"${app.id}"`), 'refused',
      { nativeProblem: 'the member name "id" repeats', scriptProblem: 'the member name "id" repeats' }),
    equal('a foreign head with malformed JSON', foreignWithExtension.slice(0, -1), 'refused', { malformedJson: true }),
    equal('a foreign head with invalid UTF-8',
      Buffer.concat([Buffer.from(foreignWithExtension.replace('1e400}', '"')), Buffer.from([0xff]), Buffer.from('"}')]),
      'refused', { nativeProblem: 'the envelope is not UTF-8' }),
    equal('an exact 2 head for this app', JSON.stringify({ exact: 2, app: head.app }), 'refused'),
    equal('a conflicting stream app', signed({ ...head, stream: { ...head.stream, app: foreign.id } }), 'refused'),
    equal('a truncated body', signed().slice(0, -1), 'refused', { malformedJson: true }),
    equal('unsigned production head', JSON.stringify(head), 'refused'),
    equal('unsigned development head without keys', JSON.stringify(head), 'unsigned', { context: 'development' }),
    disagreement('unsigned development head with keys', JSON.stringify(head), 'unsigned', 'refused',
      'Native is right because the explicit development policy allows unsigned heads even when keys are present.',
      { context: 'keyedDevelopment', scriptProblem: 'the head is unsigned' }),
    equal('signed development head with keys', signed(), 'authenticated', { context: 'keyedDevelopment' }),
    equal('bad signature under development trust', signed().replace('"release":"old"', '"release":"bad"'),
      'refused', { context: 'keyedDevelopment', problem: "the head's signature by test does not verify" }),
    equal('Serde-wrapped head', JSON.stringify({ '$serde_json::private::RawValue': withCard }), 'refused',
      { nativeProblem: 'the envelope declares no `exact` major' }),
    ...['1', '1.5', '1e-23', '9007199254740993', '"text"'].flatMap(token => {
      const signatureExtension = signed().replace('"signature":{', `"signature":{"extension":${token},`);
      const signedExtension = signed({ ...head, extension: 'value' }, text => text.replace('"value"', token));
      return [
        ['1', '"text"'].includes(token)
          ? equal(`signature extension ${token}`, signatureExtension)
          : disagreement(`signature extension ${token}`, signatureExtension, 'authenticated', 'refused',
            'Native is right because the top-level signature object is excluded from canonical bytes.'),
        token === '9007199254740993'
          ? disagreement(`signed extension ${token}`, signedExtension, 'authenticated', 'refused',
            'Native is right because the canonical integer fits in u64 and its spelling is signed.')
          : equal(`signed extension ${token}`, signedExtension, ['1.5', '1e-23'].includes(token) ? 'refused' : 'authenticated'),
      ];
    }),
    disagreement('a sequence above 2^53', signed({ ...head, stream: { ...head.stream, seq: 'wide' } },
      text => text.replace('"wide"', '9007199254740993')), 'authenticated', 'refused',
      'Native is right because the authenticated sequence must remain exact.',
      { seq: 9007199254740993n }),
    ...[65_535, 65_536, 65_537].flatMap(size => ['', '\n'].map(newline => equal(
      `${size} bytes ${newline ? 'plus' : 'without'} a transport newline`, paddedTo(size) + newline,
      size + newline.length <= 65_536 ? 'authenticated' : 'refused'))),
    disagreement('65,536 wire bytes, 65,537 after re-encoding', widerOnReencode, 'authenticated', 'refused',
      'Native is right because only the original transport bytes count and the exponent is outside the signed body.'),
    equal('65,536 wire bytes plus a newline, 65,537 before re-encoding', widerOnReencode + '\n', 'refused'),
    disagreement('65,536 wire bytes with a 1e-23 signature extension', paddedTo(65_536, '1e-23'),
      'authenticated', 'refused', 'Native is right because the bounded wire bytes are authenticated with the extension excluded.'),
    equal('65,536 wire bytes with a 1e-23 signature extension plus a newline', paddedTo(65_536, '1e-23') + '\n', 'refused'),
    equal('65,537 wire bytes, 65,536 after re-encoding', smallerOnReencode, 'refused'),
    equal('65,537 wire bytes plus a newline, 65,536 after re-encoding', smallerOnReencode + '\n', 'refused'),
    equal('a valid frame following an oversized frame', signed()),
  ].map(row => ({ ...row, bytes: Buffer.from(row.text) }));

  for (const [context, selectedRows] of Map.groupBy(rows, row => row.context ?? 'production')) {
    const [selectedApp, selectedStream, trust] = contexts[context];
    const answers = verifyHeads(selectedRows.map(row => row.bytes), selectedApp, selectedStream, trust);
    for (const [index, row] of selectedRows.entries()) {
      const answer = answers[index];
      const native = nativeAnswer(answer);
      const script = scriptAnswer(row.bytes, selectedApp, selectedStream);
      expect(native.outcome, row.name).toBe(row.equal ?? row.native);
      expect(script.outcome, row.name).toBe(row.equal ?? row.script);
      if (row.equal && !answer.problem) expect(native, row.name).toEqual(script);
      if (row.reason) expect(native.outcome, row.reason).not.toBe(script.outcome);
      if (row.digest) expect(answer.entryDigest, row.name).toBe(row.digest);
      if (row.seq) expect(answer.head.stream.seq, row.name).toBe(row.seq);
      if (row.receipt) expect(answer[row.receipt[0]], row.name).toEqual(row.receipt[1]);
      if (row.problem) {
        expect(native.problem, row.name).toBe(row.problem);
        expect(script.problem, row.name).toBe(row.problem);
      }
      if (row.nativeProblem) expect(native.problem, row.name).toContain(row.nativeProblem);
      if (row.scriptProblem) expect(script.problem, row.name).toContain(row.scriptProblem);
      if (row.malformedJson) expect(answer.malformedJson, row.name).toBe(true);
      if (row.bytes.length > 65_536) {
        const problem = `the envelope is ${row.bytes.length} bytes; the most is 65536`;
        expect(native.problem, row.name).toBe(problem);
        expect(script.problem, row.name).toBe(problem);
      }
    }
  }
  expect(() => verifyHeads([fixture.bytes], fixture.app, fixture.stream)).toThrow('missing field `trust`');
}, 600_000);

test('the head verifier refuses a Cargo target in another worktree before building', () => {
  const cwd = fileURLToPath(new URL('../', import.meta.url));
  const git = spawnSync('git', ['rev-parse', '--absolute-git-dir'], { cwd, encoding: 'utf8' });
  expect(git.status, git.stderr).toBe(0);
  const checkout = mkdtempSync(join(tmpdir(), 'exact-verify-heads-'));
  try {
    const target = join(checkout, 'target');
    mkdirSync(target);
    writeFileSync(join(checkout, '.git'), `gitdir: ${git.stdout.trim()}\n`);
    const result = spawnSync(process.execPath, ['-e', `
      import { verifyHeads } from './scripts/verify-heads.mjs';
      verifyHeads([Buffer.from('{}')], { id: 'reader', manifest: {} },
        { channel: 'prod', compatibilityId: 'a'.repeat(32) }, 'development');
    `], { cwd, encoding: 'utf8', env: { ...process.env, CARGO_TARGET_DIR: target, PATH: target }, timeout: 10_000 });
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('another checkout of this repository');
  } finally {
    rmSync(checkout, { recursive: true, force: true });
  }
});

function planCard(url) {
  const { sha256, bytes } = plan;
  return { url, sha256, bytes };
}

// A request names the trust roots once: with cohort inputs, their `keys`. A table more than half the 64 MiB request
// bound still fits.
test('a cohort check sends a key table of over 32 MiB once', async () => {
  const pair = await generateCompositeKeyPair();
  const keys = Object.fromEntries(Array.from({ length: 13_000 }, (_, i) => [`k${i}`, pair.publicKey]));
  const inputs = { app: app.id, platform: 'linux', store: { L: 'A' }, trust: 'production', keys };
  expect(Buffer.byteLength(JSON.stringify(inputs))).toBeGreaterThan(32 << 20);
  expect(() => verifyCohortInputs(app, { channel: 'prod', compatibilityId: compatibilityId(inputs) }, inputs, 'the stream')).not.toThrow();
}, 120_000);
