//! The cross-language proof `exact deploy` rests on: a head that
//! `scripts/deploy.mjs` produced — Caltrain's ios stream at `seq` 1, signed in
//! Node with `crypto.sign(null, canonicalBytes, key)` over the direct
//! recursively key-sorted serialization — is read and verified here, byte for
//! byte, by the client's own reader, and the whole published stream is staged
//! by the store.
//!
//! @ref LLP 1026 D11 (the signature over the canonical bytes) / LLP 1030 D3a
//! (the head binds the stream) / LLP 1030.000 D3 item 5, §4 stage 4 (the
//! publisher)
//!
//! `fixtures/publisher/` is the stream directory as the publisher wrote it
//! (`bun scripts/deploy.mjs caltrain --yes --origin <dir>` with a throwaway
//! key, whose public half is `caltrain-2026.pub` in the manifest's base64
//! form): `exact.json`, `assets.json` (the asset index it names),
//! `app.plan`, `assets/<name>`; plus `canonical.bin`, the bytes Node signed,
//! written by the same `canonicalBytes`. The head and index were last
//! written by the publisher's own `streamHead` and `streamIndex` over the
//! same plan and assets, signed with a fresh throwaway key. The private key
//! was discarded; the manifest's real key is Charlie's, and the release
//! record was left out (it is the publisher's, not the client's). The head's
//! cards point at the origin-wide immutable blob tree, as a live publisher's
//! stream does; the index's cards resolve against the index's own blob URL.

use crate::support::{finished, open_store};
use exact_update::{canonical_bytes, Baked, Check, Embedded, Envelope, TrustRoot};
use std::path::{Path, PathBuf};

const HEAD: &[u8] = include_bytes!("fixtures/publisher/exact.json");
const INDEX: &[u8] = include_bytes!("fixtures/publisher/assets.json");
const CANONICAL: &str = include_str!("fixtures/publisher/canonical.bin");
const PUBLIC_KEY: &str = include_str!("fixtures/publisher/caltrain-2026.pub");
const KEY_ID: &str = "caltrain-2026";
const APP: &str = "com.exact.caltrain";

/// The manifest's base64 of the 32 raw key bytes, decoded.
fn key() -> [u8; 32] {
    fn sextet(b: u8) -> u8 {
        match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("not base64: {b}"),
        }
    }
    let text = PUBLIC_KEY.trim().as_bytes();
    let mut out = Vec::new();
    for chunk in text.chunks(4) {
        let padding = chunk.iter().filter(|b| **b == b'=').count();
        let mut acc: u32 = 0;
        for b in chunk {
            acc = (acc << 6) | u32::from(if *b == b'=' { 0 } else { sextet(*b) });
        }
        out.extend_from_slice(&acc.to_be_bytes()[1..4 - padding]);
    }
    out.as_slice().try_into().expect("32 raw Ed25519 bytes")
}

fn keys() -> TrustRoot {
    TrustRoot::ed25519([(KEY_ID.into(), key())])
}

fn text() -> &'static str {
    std::str::from_utf8(HEAD).unwrap()
}

/// A store directory that removes itself.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let dir =
            std::env::temp_dir().join(format!("exact-publisher-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_canonical_bytes_agree_with_node_byte_for_byte() {
    assert_eq!(
        canonical_bytes(text()).unwrap(),
        CANONICAL.trim_end().as_bytes()
    );
    // And they are what the rule says: no whitespace, sorted keys, the
    // signature gone.
    let canonical = CANONICAL.trim_end();
    assert!(canonical.starts_with("{\"app\":{\"id\":\"com.exact.caltrain\""));
    assert!(!canonical.contains("signature"));
    assert!(!canonical.contains(": "));
}

#[test]
fn a_head_the_node_publisher_signed_verifies_with_the_manifests_key() {
    let head = Envelope::parse(HEAD).unwrap();
    assert_eq!(head.app_id, APP);
    assert_eq!(head.app_name.as_deref(), Some("Caltrain"));
    assert_eq!(head.stream.app.as_deref(), Some(APP));
    assert_eq!(head.stream.channel, "prod");
    assert_eq!(head.stream.seq, 1);
    assert_eq!(head.stream.compatibility_id.len(), 32);
    assert_eq!(head.plan.url, format!("../../blobs/{}", head.plan.sha256));
    assert_eq!(head.format_version, Some(4));
    assert_eq!(head.kernel_schema.as_deref().map(str::len), Some(16));
    let index = head.index.clone().expect("the head names an asset index");
    assert_eq!(index.card.url, format!("../../blobs/{}", index.card.sha256));
    assert_eq!(index.count, 6);
    let mut head = head;
    head.read_index(INDEX).unwrap();
    assert_eq!(head.assets().unwrap().len(), 6);
    let png = head
        .assets()
        .unwrap()
        .iter()
        .find(|a| a.name == "assets/caltrain.png")
        .expect("the icon is an asset");
    assert_eq!(png.url, format!("./{}", png.sha256));
    assert_eq!(png.bytes, 699);
    assert!(head.release.as_deref().unwrap().starts_with("r-"));
    assert_eq!(head.sunset, None);
    assert_eq!(head.signature.as_ref().unwrap().key_id, KEY_ID);

    head.verify(&keys()).unwrap();
    // A missing trust root never authenticates a signed publisher head.
    assert!(head.verify(&TrustRoot::empty()).is_err());
    // The same key under another id is an unknown signer.
    let err = head
        .verify(&TrustRoot::ed25519([("other".into(), key())]))
        .unwrap_err();
    assert!(err.contains("does not carry"), "{err}");
    // Another key under the right id does not verify.
    let mut other = key();
    other[0] ^= 0x01;
    assert!(head
        .verify(&TrustRoot::ed25519([(KEY_ID.into(), other)]))
        .is_err());
}

#[test]
fn historical_ed25519_spelling_keeps_the_same_signed_bytes() {
    let bytes = include_bytes!("fixtures/publisher/historical-ed25519.json");
    let text = std::str::from_utf8(bytes).unwrap();
    // A repeated member has no one reading (LLP 1026 D11), so the fixture as written is refused.
    let err = Envelope::parse(bytes).unwrap_err();
    assert!(err.contains("the member name \"seq\" repeats"), "{err}");
    // Its other historical traits still verify: unused base64 bits and a signature extension.
    let read_once = text
        .replacen("\"seq\":1.5,", "", 1)
        .replacen("\"keyId\":\"first\",", "", 1)
        .replacen("\"ed25519\":\"ignored\",", "", 1);
    let head = Envelope::parse(read_once.as_bytes()).unwrap();
    assert_eq!(head.stream.seq, 1);
    assert_eq!(head.digest, Envelope::parse(HEAD).unwrap().digest);
    head.verify(&keys()).unwrap();
}

#[test]
fn one_byte_changed_anywhere_is_refused() {
    // The seq: same length, still parses, no longer signed.
    let bumped = text().replacen("\"seq\":1", "\"seq\":2", 1);
    assert_ne!(bumped, text());
    let head = Envelope::parse(bumped.as_bytes()).unwrap();
    assert_eq!(head.stream.seq, 2);
    let err = head.verify(&keys()).unwrap_err();
    assert!(err.contains("does not verify"), "{err}");

    // A digest: one hex digit of the plan's.
    let plan = Envelope::parse(HEAD).unwrap().plan.sha256;
    let mut swapped = plan.clone().into_bytes();
    swapped[0] = if swapped[0] == b'0' { b'1' } else { b'0' };
    let forged = text().replacen(&plan, std::str::from_utf8(&swapped).unwrap(), 1);
    let err = Envelope::parse(forged.as_bytes())
        .unwrap()
        .verify(&keys())
        .unwrap_err();
    assert!(err.contains("does not verify"), "{err}");

    // The channel: a head replayed onto another stream (LLP 1030 D3a).
    let replayed = text().replacen("\"channel\":\"prod\"", "\"channel\":\"beta\"", 1);
    let err = Envelope::parse(replayed.as_bytes())
        .unwrap()
        .verify(&keys())
        .unwrap_err();
    assert!(err.contains("does not verify"), "{err}");

    // A byte of the signature itself.
    let at = text().find("\"ed25519\":\"").unwrap() + "\"ed25519\":\"".len();
    let mut raw = HEAD.to_vec();
    raw[at] = if raw[at] == b'A' { b'B' } else { b'A' };
    let err = Envelope::parse(&raw).unwrap().verify(&keys()).unwrap_err();
    assert!(err.contains("does not verify"), "{err}");
}

#[test]
#[cfg_attr(
    windows,
    ignore = "Windows durable store is not qualified (LLP 1026 D11a)"
)]
fn the_published_stream_is_staged_whole_by_a_client() {
    let temp = Temp::new("stream");
    let mut head = Envelope::parse(HEAD).unwrap();
    head.read_index(INDEX).unwrap();
    let mut store = open_store(
        &temp.0,
        Embedded {
            app_id: APP.into(),
            compatibility_id: head.stream.compatibility_id.clone(),
            seq: 0,
            channel: head.stream.channel.clone(),
            verification_keys: keys(),
            trust: exact_update::Trust::Production,
            embedded_plan_sha256: None,
            embedded_assets: None,
            entry_digest: None,
        },
    )
    .unwrap();
    // The store asks for `<origin>/.exact/<channel>/<compatibilityId>/exact.json`
    // (`head_url`) and resolves each card's url against it — the layout the
    // publisher writes (LLP 1030.000 D7: a channel is a prefix). Payload cards
    // resolve out to `.exact/blobs/<sha256>` and this closure maps those
    // content-addressed URLs back to the fixture bytes.
    let origin = "https://caltrain.exact.invalid";
    let head_url =
        exact_update::head_url(origin, &head.stream.channel, &head.stream.compatibility_id);
    let prefix = format!(
        "{origin}/.exact/{}/{}/",
        head.stream.channel, head.stream.compatibility_id
    );
    let blob_prefix = format!("{origin}/.exact/blobs/");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/fixtures/publisher");
    let asked = std::cell::RefCell::new(Vec::new());
    let mut fetch = |url: &str| -> Result<Vec<u8>, String> {
        asked.borrow_mut().push(url.to_string());
        if url == head_url {
            return Ok(HEAD.to_vec());
        }
        let digest = url
            .strip_prefix(&blob_prefix)
            .ok_or_else(|| format!("{url} is not under the blob tree"))?;
        let path = if digest == head.plan.sha256 {
            fixture.join("app.plan")
        } else if digest == head.index.as_ref().unwrap().card.sha256 {
            fixture.join("assets.json")
        } else {
            let card = head
                .assets()?
                .iter()
                .find(|card| card.sha256 == digest)
                .ok_or_else(|| format!("{url} names no card"))?;
            fixture.join("assets").join(&card.name)
        };
        std::fs::read(path).map_err(|e| format!("{url}: {e}"))
    };
    let Ok(Check::Staged { entry, seq, sunset }) =
        store.check(&head_url, &mut fetch, &mut |_| None)
    else {
        panic!("the published stream should have staged");
    };
    assert_eq!(seq, 1);
    assert_eq!(sunset, None);
    assert_eq!(
        entry, head.digest,
        "the entry is named by the head's digest"
    );
    // The head, the index, the plan, and every asset were fetched by the
    // head's and the index's urls.
    let urls = asked.borrow().clone();
    assert_eq!(urls.len(), 9, "{urls:?}");
    assert_eq!(urls[0], format!("{prefix}exact.json"));
    assert!(urls.contains(&format!("{blob_prefix}{}", head.plan.sha256)));
    assert_eq!(
        urls[1],
        format!("{blob_prefix}{}", head.index.as_ref().unwrap().card.sha256)
    );
    assert!(urls.contains(&format!(
        "{blob_prefix}{}",
        head.assets()
            .unwrap()
            .iter()
            .find(|card| card.name == "assets/caltrain.png")
            .unwrap()
            .sha256
    )));
    assert!(urls.iter().any(|url| url
        == &format!(
            "{blob_prefix}{}",
            head.assets()
                .unwrap()
                .iter()
                .find(|card| card.name == "shaders/aurora.wgsl")
                .unwrap()
                .sha256
        )));
    let dir = temp.0.join("entries").join(&entry);
    assert_eq!(std::fs::read(dir.join("exact.json")).unwrap(), HEAD);
    assert_eq!(
        std::fs::read(dir.join("app.plan")).unwrap(),
        std::fs::read(fixture.join("app.plan")).unwrap()
    );
    assert_eq!(std::fs::read(dir.join("assets.json")).unwrap(), INDEX);
    assert!(dir.join("assets/assets/caltrain.png").is_file());
    assert!(dir.join("assets/deck/index.html").is_file());
    assert_eq!(store.staged().map(|s| s.seq), Some(1));

    // The next launch selects it; the same head is then Current.
    drop(store);
    let mut next = open_store(
        &temp.0,
        Embedded {
            app_id: APP.into(),
            compatibility_id: head.stream.compatibility_id.clone(),
            seq: 0,
            channel: head.stream.channel.clone(),
            verification_keys: keys(),
            trust: exact_update::Trust::Production,
            embedded_plan_sha256: None,
            embedded_assets: None,
            entry_digest: None,
        },
    )
    .unwrap();
    assert_eq!(next.select().seq, 1);
    assert!(matches!(
        next.check(&head_url, &mut fetch, &mut |_| None),
        Ok(Check::Current { sunset: None })
    ));
}

#[test]
fn a_level_zero_deploy_never_reads_or_offers_a_bundle_stream() {
    let script = r#"
import assert from 'node:assert/strict';
import { classify, nativePlatforms, renderTable } from './scripts/deploy.mjs';
const manifest = { deploy: { store: { linux: '0' }, binaries: { linux: 'manual' }, streams: [] } };
assert.deepEqual(nativePlatforms(manifest), ['linux']);
let reads = 0;
const origin = { kind: 'directory', describe: () => 'unused', list: async () => { reads++; throw Error('L=0 discovered streams'); }, head: async () => { reads++; throw Error('L=0 read a stream'); } };
for (const streams of [undefined, [], [{ channel: 'prod', compatibilityId: 'retired' }]]) {
manifest.deploy.streams = streams;
const result = await classify({
 app: { id: 'example', manifest }, opts: { only: 'bundle' }, origin, channel: 'prod',
 snapshot: { id: 'fixture', commit: 'fixture', dirty: false }, release: 'fixture',
 web: '.', bundle: {}, platforms: ['linux'], wantOrigin: false,
 compat: { linux: { id: '00000000000000000000000000000000', inputs: { store: { L: '0' }, executors: [] } } }
});
assert.equal(reads, 0);
assert.equal(result.rows.length, 1);
assert.equal(result.rows[0].kind, 'binary');
assert.equal(result.rows[0].action, 'binary');
assert.match(renderTable(result), /links no update store/);
assert.doesNotMatch(renderTable(result), /linux\s+stream/);
}
// In a mixed run discovery still serves A, but a record for today's L=0
// platform must not resurrect an extra bundle-carrier row.
const mixed = await classify({
 app: { id: 'example', manifest: { deploy: {} } }, opts: { only: 'bundle', platform: [] }, channel: 'prod',
 origin: { kind: 'directory', describe: () => 'fixture', head: async () => null,
   list: async (path) => path === '.exact/prod' ? ['retired'] : path.includes('/retired/') ? ['1.json'] : [],
   get: async () => Buffer.from(JSON.stringify({ platform: 'linux', at: '1' })) },
 snapshot: { id: 'fixture', commit: 'fixture', dirty: false }, release: 'fixture',
 web: '.', bundle: { plan: {}, assets: [] }, platforms: ['linux', 'macos'], wantOrigin: false,
 compat: { linux: { id: 'zero', inputs: { store: { L: '0' } } }, macos: { id: 'updating', inputs: { store: { L: 'A' } } } }
});
assert.deepEqual(mixed.rows.map(({kind, platform}) => [kind, platform]).sort(), [['binary', 'linux'], ['stream', 'macos']]);
console.log('level-zero deploy: binary only, zero stream discovery or head reads; mixed runs retain only A streams');
"#;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut command =
        std::process::Command::new(std::env::var_os("BUN").unwrap_or_else(|| "bun".into()));
    command
        .args(["--input-type=module", "-e", script])
        .current_dir(root);
    let result = finished(&mut command);
    assert!(
        result.status.success(),
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
#[cfg_attr(
    windows,
    ignore = "Windows durable store is not qualified (LLP 1026 D11a)"
)]
fn a_composite_head_published_by_deploy_is_staged_by_the_store() {
    let script = r#"
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { bakeTarget } from './scripts/app.mjs';
import { contractCompiler } from './scripts/deploy.mjs';
import { loadSigner } from './scripts/deploy-signing.mjs';
import { publishStream } from './scripts/publisher.mjs';
import { sha256, streamPath } from './scripts/origin.mjs';

const ROOT = process.cwd();
const root = mkdtempSync(join(tmpdir(), 'exact-comp-store-'));
// The publisher keeps the release record it writes (`keptRecords`); here, in the test's own directory.
process.env.XDG_CACHE_HOME = join(root, 'cache');
const keys = join(root, 'keys');
const appDir = join(root, 'app');
const outDir = join(root, 'out');
const bakeOut = join(root, 'bake');
mkdirSync(keys, { recursive: true });
mkdirSync(join(appDir, 'assets'), { recursive: true });
mkdirSync(outDir, { recursive: true });
try {
  const targetDir = resolve(ROOT, process.env.CARGO_TARGET_DIR ?? 'target');
  const built = spawnSync('cargo', ['build', '--quiet', '--locked', '--offline', '-p', 'exact-bake', '--bin', 'exact-bake', '--target-dir', targetDir, '--target', 'host-tuple', '--message-format=json-render-diagnostics'], { cwd: ROOT, encoding: 'utf8', maxBuffer: 64 << 20 });
  if (built.status !== 0) throw new Error(built.stderr || built.stdout);
  const bakeTool = built.stdout.split('\n').filter(Boolean).map(l => JSON.parse(l)).find(m => m.reason === 'compiler-artifact' && m.target.name === 'exact-bake' && m.target.kind.includes('bin'))?.executable;
  if (!bakeTool) throw new Error('missing exact-bake executable');
  const compiler = contractCompiler(ROOT);

  const kg = spawnSync(process.execPath, ['scripts/deploy.mjs', 'keygen', 'comp-store', '--keys', keys, '--json'], { encoding: 'utf8' });
  if (kg.status !== 0) throw new Error(kg.stderr || kg.stdout);
  const { publicKey } = JSON.parse(kg.stdout);

  const manifest = {
    name: 'CompStore',
    app: { id: 'com.exact.compstore', name: 'CompStore' },
    host: { linux: {} },
    rust: false,
    deploy: {
      store: { linux: 'A' },
      channels: { prod: 'https://compstore.exact.invalid' },
      signing: { key: 'comp-store', keys: { 'comp-store': publicKey } },
    },
  };
  writeFileSync(join(appDir, 'app.json'), `${JSON.stringify(manifest, null, 2)}\n`);
  writeFileSync(join(appDir, 'app.contract'), 'component App\n  view\n    text "hi"\n');
  const asset = Buffer.from('composite store asset bytes');
  writeFileSync(join(appDir, 'assets', 'logo.txt'), asset);

  // Real production genesis bake: compiles app.contract and runs bake/src/receipt.rs::emit.
  const compiled = spawnSync(compiler, ['build', join(appDir, 'app.contract'), '-o', join(outDir, 'app.plan')], { cwd: ROOT, encoding: 'utf8' });
  if (compiled.status !== 0) throw new Error(compiled.stderr || compiled.stdout);
  const target = bakeTarget('linux');
  const bakeEnv = { ...process.env, OUT_DIR: outDir, EXACT_BAKE_OUTPUT: bakeOut, EXACT_UPDATE_TRUST: 'production', EXACT_UPDATE_GENESIS: '1' };
  delete bakeEnv.EXACT_UPDATE_RECEIPT;
  delete bakeEnv.EXACT_BAKE_ANALYSIS;
  const gen = spawnSync(bakeTool, ['compat', appDir, '--platform', 'linux', '--target', target, '--json'], { cwd: ROOT, encoding: 'utf8', env: bakeEnv });
  if (gen.status !== 0) throw new Error(gen.stderr || gen.stdout);

  const compatJson = readFileSync(join(bakeOut, `linux-${target}.json`), 'utf8');
  const compat = JSON.parse(compatJson);
  const genesisPlan = readFileSync(join(bakeOut, `linux-${target}.plan`));
  const graph = JSON.parse(readFileSync(join(bakeOut, `linux-${target}.artifacts.json`), 'utf8'));
  // Publish an updated plan and asset at seq 1 so Store::check fetches and verifies new blobs over the wire.
  writeFileSync(join(appDir, 'app.contract'), 'component App\n  view\n    text "v1"\n');
  const updatedPlanPath = join(root, 'updated.plan');
  const recompiled = spawnSync(compiler, ['build', join(appDir, 'app.contract'), '-o', updatedPlanPath], { cwd: ROOT, encoding: 'utf8' });
  if (recompiled.status !== 0) throw new Error(recompiled.stderr || recompiled.stdout);
  const updatedPlan = readFileSync(updatedPlanPath);
  const updatedAsset = Buffer.from('composite store asset bytes v1');
  const app = { id: manifest.app.id, displayName: manifest.app.name, dir: appDir, manifest };
  const signer = loadSigner(app, keys);
  const stream = { channel: 'prod', compatibilityId: compat.id };
  const bundle = {
    plan: { bytes: updatedPlan, sha256: sha256(updatedPlan), formatVersion: compat.inputs.formatVersion, kernelSchema: compat.inputs.kernelSchema },
    assets: [{ name: 'assets/logo.txt', bytes: updatedAsset, sha256: sha256(updatedAsset) }],
  };
  const updatedGraph = { ...graph, artifacts: graph.artifacts.map((a) => a.name === 'app.plan' ? { ...a, sha256: bundle.plan.sha256, bytes: updatedPlan.length } : a.name === 'assets/logo.txt' ? { ...a, sha256: bundle.assets[0].sha256, bytes: updatedAsset.length } : a) };
  const build = { version: 1, trust: 'production', compat, graph: updatedGraph, binary: { sha256: '0'.repeat(64) } };
  const files = new Map();
  const origin = {
    kind: 'memory', writable: true, describe: () => 'memory://store',
    get: async (p) => files.get(p) ?? null,
    list: async () => [],
    head: async (s) => { const b = files.get(`${streamPath(s)}/exact.json`); return b ? { bytes: b, sha256: sha256(b), json: JSON.parse(b.toString('utf8')) } : null; },
    withLock: async (_s, fn) => fn(),
    put: async (p, b) => { files.set(p, Buffer.from(b)); return 'written'; },
    putHead: async (s, b) => { files.set(`${streamPath(s)}/exact.json`, Buffer.from(b)); },
  };
  await publishStream({
    origin, row: { kind: 'stream', platform: 'linux', ...stream, action: 'bundle', changes: [] },
    bundle, compat, app, signer, release: 'r-comp-store', snapshot: { commit: '0'.repeat(40), dirty: false },
    opts: { keys }, log: () => {}, build,
  });
  const encoded = Object.fromEntries([...files].map(([k, v]) => [k, v.toString('base64')]));
  console.log(JSON.stringify({ compatJson, plan: genesisPlan.toString('base64'), updatedPlan: updatedPlan.toString('base64'), stream, files: encoded }));
} finally { rmSync(root, { recursive: true, force: true }); }
"#;
    let root_dir = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut command =
        std::process::Command::new(std::env::var_os("BUN").unwrap_or_else(|| "bun".into()));
    command
        .args(["--input-type=module", "-e", script])
        .current_dir(root_dir);
    let result = finished(&mut command);
    assert!(
        result.status.success(),
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let published: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let compat_json = published["compatJson"].as_str().unwrap();
    let channel = published["stream"]["channel"].as_str().unwrap();
    let compat_id = published["stream"]["compatibilityId"].as_str().unwrap();
    let files = published["files"].as_object().unwrap();

    let decode_b64 = |text: &str| -> Vec<u8> {
        let mut out = Vec::new();
        let sextet = |b: u8| match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("not base64: {b}"),
        };
        for chunk in text.as_bytes().chunks(4) {
            let pad = chunk.iter().filter(|b| **b == b'=').count();
            let mut acc: u32 = 0;
            for b in chunk {
                acc = (acc << 6) | u32::from(if *b == b'=' { 0 } else { sextet(*b) });
            }
            out.extend_from_slice(&acc.to_be_bytes()[1..4 - pad]);
        }
        out
    };

    // Load the real production genesis compat.json and app.plan through exact-update's production loader.
    let plan_bytes = decode_b64(published["plan"].as_str().unwrap());
    let baked = Baked::from_compat(compat_json, &plan_bytes).unwrap();
    assert_eq!(baked.embedded.trust, exact_update::Trust::Production);
    assert_eq!(
        baked.embedded.verification_keys.algorithm(),
        Some(exact_update::Algorithm::MlDsa65Ed25519Sha512)
    );
    let trust_root = &baked.embedded.verification_keys;

    let head_path = format!(".exact/{channel}/{compat_id}/exact.json");
    let head_bytes = decode_b64(files[&head_path].as_str().unwrap());
    let head = Envelope::parse_for(&head_bytes, trust_root).unwrap();
    head.verify(trust_root).unwrap();

    // The release record embeds the canonical envelope verbatim so EXACT_UPDATE_RECEIPT accepts it.
    let record_path = format!(".exact/{channel}/{compat_id}/releases/r-comp-store.json");
    let record_bytes = decode_b64(files[&record_path].as_str().unwrap());
    let members = exact_update::document::members(&record_bytes).unwrap();
    let carried = Envelope::parse_carried(
        members.get("envelope").unwrap().get().as_bytes(),
        trust_root,
    )
    .unwrap();
    carried.verify(trust_root).unwrap();

    let temp = Temp::new("composite-stream");
    let mut store = open_store(&temp.0, baked.embedded.clone()).unwrap();
    let origin = "https://compstore.exact.invalid";
    let head_url = exact_update::head_url(origin, channel, compat_id);
    let asked = std::cell::RefCell::new(Vec::new());
    let mut fetch = |url: &str| -> Result<Vec<u8>, String> {
        asked.borrow_mut().push(url.to_string());
        let rel = url
            .strip_prefix(&format!("{origin}/"))
            .ok_or_else(|| format!("{url} outside origin"))?;
        files
            .get(rel)
            .and_then(|v| v.as_str())
            .map(&decode_b64)
            .ok_or_else(|| format!("{url} not found"))
    };
    let Ok(Check::Staged { entry, seq, sunset }) =
        store.check(&head_url, &mut fetch, &mut |_| None)
    else {
        panic!("composite published stream should have staged");
    };
    assert_eq!(seq, 1);
    assert_eq!(sunset, None);
    assert_eq!(entry, head.digest);
    // Head, asset index, cohort receipt, updated plan, and updated asset were all fetched and verified.
    let urls = asked.borrow().clone();
    assert_eq!(urls.len(), 5, "{urls:?}");
    assert_eq!(urls[0], head_url);
    assert!(urls.contains(&format!("{origin}/.exact/blobs/{}", head.plan.sha256)));
    let updated_plan = decode_b64(published["updatedPlan"].as_str().unwrap());
    assert_eq!(
        std::fs::read(temp.0.join("entries").join(&entry).join("app.plan")).unwrap(),
        updated_plan
    );
    drop(store);

    let mut next = open_store(&temp.0, baked.embedded).unwrap();
    assert_eq!(next.select().seq, 1);
    assert!(matches!(
        next.check(&head_url, &mut fetch, &mut |_| None),
        Ok(Check::Current { sunset: None })
    ));
}
