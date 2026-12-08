import { requireReleasePins } from '../game/inputs.mjs';
// `exact push` — the dogfood publisher: an edit to an app's Contract, TypeScript or Rust
// reaches its installed release binaries in seconds, as a signed update.
//
//   bun scripts/push.mjs <app> [--origin <dir|url>] [--channel <name>] [--keys <dir>] [--seq-above <n>] [--stream <compat id>] [--check] [--watch]
//
// `exact deploy` (deploy.mjs) is the publisher of record: it snapshots the
// source closure and classifies everything per platform. Push publishes the
// working tree's edit now, to every stream on the channel that can take it
// whole, or to none (LLP 1030.007 D1). Both call the publisher
// (publisher.mjs): each stream's signed head names its cohort's receipt by digest,
// a stream with no head yet starts from the receipt of the production build
// that made the installed binary (`build.mjs` with EXACT_UPDATE_TRUST=
// production writes it beside the bake), and push bakes only what an update
// carries, through the dev loop's resident Rust baker where it can. What a
// cohort cannot take (a new source shape, a grant, an executor) is refused
// with the classifier's reasons; that change needs a new binary.
//
// It publishes the working tree (the release record says `dirty`) and never
// the web root. `--watch` keeps the baker and the compiled modules resident
// and publishes after each save.
import { spawnSync } from 'node:child_process';
import { existsSync, realpathSync, watch } from 'node:fs';
import { resolve, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Refusal, refuse, loadSigner } from './deploy-signing.mjs';
import { originFloor } from './deploy-heads.mjs';
import { needsMarkAdvance, readMark, resolveKeysDir, verifyMarksWritable } from './deploy-marks.mjs';
import { binaryCommand, defaultRelease, headChanges, publishStream, publishTools, streamCandidates, streamHeadValidator, streams, sunsetFor, validateCohort } from './publisher.mjs';
import { classifyArtifacts, readBuilds, resolveApp } from './app.mjs';
import { RustBaker } from './rust.mjs';
import { appdropOrigin, channelOf, channelOrigin, checkAppdropSigning, openOrigin, validateChannel } from './origin.mjs';

const ROOT = resolve(fileURLToPath(new URL('..', import.meta.url)));
const USAGE = 'usage: bun scripts/push.mjs <app> [--origin <dir|url>] [--channel <name>] [--variant <name>] [--keys <dir>] [--seq-above <n>] [--stream <compat id>] [--check] [--watch]';

function parseArgs(argv) {
  const opts = { _: [] };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--watch') opts.watch = true;
    else if (a === '--check') opts.check = true;
    else if (a === '--help' || a === '-h') opts.help = true;
    else if (['--origin', '--channel', '--variant', '--keys', '--seq-above', '--stream'].includes(a)) {
      const value = argv[++i];
      if (!value || value.startsWith('-')) refuse(`${a} needs a value\n${USAGE}`);
      if (a === '--seq-above') {
        const n = Number(value);
        if (!/^\d+$/.test(value) || !Number.isSafeInteger(n) || n >= Number.MAX_SAFE_INTEGER) refuse('--seq-above needs a nonnegative safe integer with room for the next sequence');
        opts.seqAbove = n;
      } else opts[a.slice(2)] = value;
    } else if (a.startsWith('-')) refuse(`unknown flag ${a}\n${USAGE}`);
    else opts._.push(a);
  }
  if (opts._.length > 1) refuse(`unexpected argument ${opts._[1]}\n${USAGE}`);
  // As EXACT_VARIANT, which the flag replaces; resolveApp scopes it to the app (LLP 1030.008 D3).
  if (opts.variant) { process.env.EXACT_VARIANT = opts.variant; delete process.env.EXACT_VARIANT_APP; }
  return opts;
}

const seconds = (since) => `${((performance.now() - since) / 1000).toFixed(2)} s`;

function gitHead() {
  const r = spawnSync('git', ['rev-parse', 'HEAD'], { cwd: ROOT, encoding: 'utf8' });
  return r.status === 0 ? r.stdout.trim() : '0'.repeat(40);
}

/** Whether a save to `file` (relative to the app) changes what a push reads: a source by its type, or any file under
 * `assets/` or `deck/`, which `carriedAssets` carries whatever its type; never what a build or a tool writes. */
function pushReads(file) {
  if (/(^|\/)(target|node_modules|\.git|\.exact)(\/|$)/.test(file) || /(^|\/)\.DS_Store$/.test(file)) return false;
  return /^(assets|deck)\//.test(file) || /\.(contract|forma|rs|toml|json|png|jpe?g|webp|gif|svg|ttf|otf|mjs|ts|css|html)$/.test(file);
}

export async function pusher(opts) {
  const check = Boolean(opts.check || process.env.EXACT_PUSH_CHECK === '1');
  const stableJson = (v) => v && typeof v === 'object'
    ? (Array.isArray(v) ? `[${v.map((x) => stableJson(x) ?? 'null').join(',')}]` : `{${Object.keys(v).filter((k) => v[k] !== undefined).sort().map((k) => `${JSON.stringify(k)}:${stableJson(v[k])}`).join(',')}}`)
    : JSON.stringify(v);
  const loadTarget = (prev) => {
    const app = resolveApp(prev ? prev.appDir : opts._[0]);
    const appDir = realpathSync(app.dir);
    if (prev && appDir !== prev.appDir) refuse(`${prev.appDir} moved to ${appDir}`);
    if (prev && app.id !== prev.app.id) refuse(`app identity changed from ${prev.app.id} to ${app.id}; restart push --watch`);
    requireReleasePins(app);
    const channel = prev ? prev.channel : validateChannel(opts.channel ?? channelOf(app.manifest));
    const keyDerived = prev ? prev.keyDerived : !opts.origin && (app.manifest.deploy?.channels?.[channel] ?? app.manifest.app?.origin ?? null) === 'appdrop';
    const signing = app.manifest.deploy?.signing;
    const signingChanged = !prev || stableJson(signing ?? null) !== stableJson(prev.app.manifest.deploy?.signing ?? null);
    const keyId = typeof signing?.key === 'string' ? signing.key : null;
    const keyPublic = keyId && signing.keys && typeof signing.keys === 'object' && !Array.isArray(signing.keys) && Object.hasOwn(signing.keys, keyId) ? signing.keys[keyId] : null;
    const signerChanged = !prev || (signingChanged && (keyId !== prev.signingKey.id || keyPublic !== prev.signingKey.public));
    const spec = prev ? (keyDerived && signerChanged ? appdropOrigin(app.manifest) : prev.spec) : (opts.origin ?? channelOrigin(app.manifest, channel));
    if (!spec) refuse(`no origin for the channel ${channel}: pass --origin <dir>, or name deploy.channels.${channel} ("appdrop" needs no server)`);
    if (!prev && check && opts.watch) refuse('--check cannot be combined with --watch');
    const rawOrigin = prev && spec === prev.spec ? prev.origin : openOrigin(spec);
    if (rawOrigin.kind === 'appdrop' && signingChanged && (prev ? !(keyDerived && signerChanged) : Boolean(opts.origin))) checkAppdropSigning(app.manifest);
    if (!check && !rawOrigin.writable) refuse(`${rawOrigin.describe()} is read-only: pass --origin <the directory it serves>`);
    const keys = prev ? prev.keys : resolveKeysDir(opts.keys, null, process.env);
    const signer = signerChanged ? loadSigner(app, prev ? resolveKeysDir(keys, prev.signer, process.env) : keys) : prev.signer;
    const signingKey = signerChanged ? { id: signer.keyId, public: signer.publicKey ?? signing?.keys?.[signer.keyId] } : prev.signingKey;
    const origin = !prev && opts.watch && !rawOrigin.getURL && rawOrigin.url == null
      ? Object.create(rawOrigin, { url: { value: (opts.origin ? channelOrigin(app.manifest, channel) : spec) ?? '', enumerable: true } })
      : rawOrigin;
    if (signingChanged || origin !== prev?.origin) origin.useSigner?.(signer, app.manifest);
    return { app, appDir, channel, keyDerived, spec, origin, keys, signer, signingKey };
  };
  let target = loadTarget(null);
  // Release bytes: what `deploy` builds, signed as it signs a macOS module.
  const env = { ...process.env, EXACT_UPDATE_TRUST: 'production', EXACT_GAME_PROOF_PROFILE: 'release' };
  const tools = publishTools(target.app, env, existsSync(resolve(target.appDir, 'app.ts')));
  const baker = new RustBaker(target.app, env);

  async function push(refresh = false) {
    if (refresh) target = loadTarget(target);
    else requireReleasePins(target.app);
    const { app, channel, origin, keys, signer, signingKey } = target;
    const started = performance.now();
    const all = await streams(origin, app, channel, { builds: readBuilds(app, env), bakeTool: tools.graph });
    // --stream (or EXACT_PUSH_STREAM) keeps one stream by compatibility id or prefix so other binaries on a shared channel stay untouched.
    const only = opts.stream ?? (process.env.EXACT_PUSH_STREAM || undefined);
    const found = only ? all.filter((s) => s.stream.compatibilityId.startsWith(only)) : all;
    if (only && found.length !== 1) {
      const available = all.length ? all.map((s) => s.stream.compatibilityId.slice(0, 8)).join(', ') : 'none';
      refuse(`--stream ${only} matches ${found.length} of the channel's streams (${available})`);
    }
    if (only) console.log(`  only ${found[0].platform} ${found[0].stream.compatibilityId.slice(0, 8)}: ${all.length - 1} other stream(s) left as they are`);
    for (const s of found) if (!s.superseded?.length) {
      const verified = validateCohort(app, s.stream, s.cohort?.compat?.inputs, null, { builds: s.build, env });
      if (verified && s.cohort?.compat && verified !== s.cohort.compat.inputs) {
        s.cohort = { ...s.cohort, compat: { ...s.cohort.compat, inputs: verified } };
      }
    }
    const updates = [
      ...found.filter((s) => s.superseded?.length).map(({ stream, platform, superseded }) => ({ row: { kind: 'stream', platform, ...stream }, superseded })),
      ...await streamCandidates(app, origin, found.filter((s) => !s.superseded?.length), env, { baker, tools }),
    ];
    const bakedIn = seconds(started);
    const release = defaultRelease(gitHead()).replace(/^r-/, 'p-');
    const snapshot = { id: gitHead(), commit: gitHead(), dirty: true };
    const name = (row) => `${row.platform} ${row.compatibilityId.slice(0, 8)}`;
    const listed = (items) => items.length > 6 ? `${items.slice(0, 6).join(', ')} and ${items.length - 6} more` : items.join(', ');
    // A stream whose compatibility inputs this source no longer computes has a binary that predates it: this edit
    // cannot reach it, and it stays as it is (LLP 1030.007 D3).
    const frozen = updates.filter((update) => update.superseded?.length);
    const current = updates.filter((update) => !update.superseded?.length);
    const why = (update) => `its binary predates these sources (${listed(update.superseded)}); ${binaryCommand(app, update.row.platform)} starts a new stream`;
    if (!check && !current.length) refuse(`no stream on the channel ${channel} can take this as an update: ${frozen.map((update) => `${name(update.row)}: ${why(update)}`).join('; ')}`);
    if (!check) for (const update of frozen) console.log(`  ${name(update.row)} — frozen: ${why(update)}`);
    const byId = new Map(found.map((entry) => [entry.stream.compatibilityId, entry]));
    const above = opts.seqAbove ?? 0;
    const markKeys = resolveKeysDir(keys, signer, process.env);
    const buildPreflight = async (selected) => {
      const preflight = [];
      for (const update of selected) {
        const entry = byId.get(update.row.compatibilityId);
        const head = entry?.head ?? null;
        const headBytes = entry?.headBytes ?? (head ? (await origin.head(update.row))?.bytes : null);
        const headAssetsOk = !head?.assets || Array.isArray(head.assets);
        const cohortInputs = update.compat?.inputs;
        const unchanged = Boolean(head && headAssetsOk && !headChanges(
          { usable: true, head, cohort: entry.cohort }, update.bundle, sunsetFor(app, update.row),
          { hasHead: true, requireCohort: Boolean(update.build), displayName: app.displayName,
            verify: headBytes ? { bytes: headBytes, app, stream: update.row, inputs: cohortInputs } : null },
        ).length);
        const headSeq = head?.stream?.seq ?? null;
        const needsSeq = !unchanged || needsMarkAdvance(headSeq, above, readMark(markKeys, app, update.row));
        // The floor `publishStream` allocates above, under its refusals, checked before any stream advances. A read-only
        // origin, which only --check reads, is never written: a check against it allocates nothing, and a push to the
        // directory it serves establishes the floor.
        const at = `the head of ${name(update.row)} at ${origin.describe()}`;
        const originSeq = needsSeq && origin.writable ? await originFloor(origin, app, update.row, head ? { seq: headSeq } : null, at, { roots: cohortInputs?.keys }) : headSeq ?? 0;
        const validate = streamHeadValidator({
          app, bundle: update.bundle, stream: update.row, release, signer,
          cohortCard: head?.cohortReceipt ?? null,
          cohort: !head?.cohortReceipt && update.build ? (update.row.receipt ?? entry?.cohort ?? null) : null,
          cohortBytes: entry?.inlineCohortBytes ?? null,
        });
        preflight.push({ ...update.row, headSeq, originSeq, unchanged, validate });
      }
      return preflight;
    };
    const checkOnly = async (fit, unfit) => {
      if (fit.length) await verifyMarksWritable(markKeys, app, await buildPreflight(fit), { above, signer, write: false });
      for (const update of frozen) console.log(`  ${name(update.row)} — check: cannot take this update (${why(update)})`);
      for (const update of fit) console.log(`  ${name(update.row)} — check: can take this update`);
      for (const { update, problems } of unfit) console.log(`  ${name(update.row)} — check: cannot take this update (${listed(problems)})`);
      console.log(`check only: nothing published (${fit.length} of ${updates.length} stream(s) can take it)`);
      return updates.length > 0 && fit.length === updates.length ? 0 : 1;
    };
    // Every current stream is checked before any is published.
    // One whose binary provably cannot run the update is left as a superseded stream is (LLP 1156.006.000 D25,
    // amending LLP 1030.007 D3): the proof is a `requires` miss against the cohort's own receipt, or module grants
    // that differ from it. Any other failure (evidence missing, unauthenticated or mismatched) refuses the push,
    // naming every such stream (D19), and so does a push that no stream can take.
    const judged = current.map((update) => {
      const checked = classifyArtifacts(update.build, update.row.receipt, signingKey);
      const problems = update.reason ? [update.reason] : checked.bundle ? [] : checked.missing;
      const proven = update.reason ? update.needsBinary === true : problems.every((problem) => (checked.needsBinary ?? []).includes(problem));
      return { update, problems, proven };
    });
    const unfit = judged.filter((j) => j.problems.length), fit = judged.filter((j) => !j.problems.length).map((j) => j.update);
    for (const update of fit) validateCohort(app, update.row, update.compat?.inputs, signer, { checkInputs: false });
    // --check (or EXACT_PUSH_CHECK=1) classifies every kept stream without publishing and exits 0 only if all can take it.
    if (check) return checkOnly(fit, unfit);
    if (unfit.some((j) => !j.proven) || unfit.length && !fit.length) {
      const said = unfit.map((j) => `${name(j.update.row)} cannot take this as an update — ${j.problems.join('; ')}. It needs ${binaryCommand(app, j.update.row.platform)}`);
      refuse(said.length === 1 ? said[0] : `${said.length} streams on the channel ${channel} cannot take this as an update, and nothing is published until each can:\n  ${said.join('\n  ')}`);
    }
    for (const { update, problems } of unfit) console.log(`  ${name(update.row)} — left as it is: its binary cannot run this update (${listed(problems)}); ${binaryCommand(app, update.row.platform)} starts a new stream`);
    for (const update of fit) {
      const native = update.build.pendingInputs ?? [];
      if (native.length) console.log(`  ${name(update.row)} — note: native sources differ from its binary's, and only a new binary carries them: ${listed(native)}`);
      if (update.note) console.log(`  note: ${update.note}`);
    }
    const results = [];
    await verifyMarksWritable(markKeys, app, await buildPreflight(fit), { above, signer });
    for (const update of fit) results.push(await publishStream({
      origin, ...update, app, signer, release, snapshot,
      recoveryBuild: byId.get(update.row.compatibilityId)?.build,
      opts: { seqAbove: opts.seqAbove, keys: markKeys, env },
      log: () => {}, onNotice: (note) => console.log(`  ${note}`),
    }));
    for (const r of results) {
      const what = r.action === 'current' ? 'already current' : `seq ${r.seq}: ${r.changes.map((c) => c.name).join(', ')}`;
      console.log(`  ${r.platform} ${r.compatibilityId.slice(0, 8)} — ${what}`);
    }
    console.log(`pushed ${release} in ${seconds(started)} (baked in ${bakedIn})`);
  }

  try {
    const code = await push();
    if (!opts.watch) return code ?? 0;
    console.log(`watching ${target.appDir} — save to push`);
    let timer = null, running = null, again = false;
    const kick = () => {
      if (running) { again = true; return; }
      running = push(true).catch((e) => console.error(`push refused: ${e.message}`)).finally(() => {
        running = null;
        if (again) { again = false; kick(); }
      });
    };
    watch(target.appDir, { recursive: true }, (_, file) => {
      if (!file || !pushReads(file)) return;
      clearTimeout(timer);
      timer = setTimeout(() => { console.log(`edit: ${relative(target.appDir, resolve(target.appDir, file))}`); kick(); }, 60);
    });
    await new Promise(() => {});
  } finally { baker.close(); }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const run = async () => {
    const opts = parseArgs(process.argv.slice(2));
    if (opts.help || !opts._.length) { console.log(USAGE); return opts.help ? 0 : 2; }
    return pusher(opts);
  };
  run().then((code) => { process.exitCode = code; }, (e) => {
    console.error(e instanceof Refusal ? `exact push: ${e.message}` : e);
    process.exitCode = 1;
  });
}
