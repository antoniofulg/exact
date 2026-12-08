import { test } from 'bun:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { pendingBuildInputs, readManifest, nativeManifestMetadata, webAppManifest } from './app.mjs';
import { infoPlist, macInfoPlist } from '../host/apple/build.mjs';
import { embedInfoPlist } from '../host/apple/embed.mjs';
import { notificationServiceDirectoryExists } from './notification-service.mjs';

const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const identity = files => {
  const hash = createHash('sha256'), size = Buffer.alloc(8);
  for (const [name, bytes] of files) { const value = Buffer.from(bytes); size.writeBigUInt64LE(BigInt(value.length)); hash.update(name).update(Buffer.from([0])).update(size).update(value); }
  return { tree: hash.digest('hex'), files: files.map(([path, bytes]) => ({ path, sha256: digest(bytes) })) };
};

test('notification service freshness ignores excluded names and names a changed member', () => {
  const dir = mkdtempSync(resolve(tmpdir(), 'exact-notification-freshness-'));
  const service = resolve(dir, 'modules/apple/notification-service'), helpers = resolve(service, 'Helpers');
  try {
    mkdirSync(helpers, { recursive: true });
    const files = [['Helpers.swift', 'func helper() {}\n'], ['Helpers/Decode.swift', 'func decode() {}\n'], ['NotificationService.swift', 'class NotificationService {}\n']];
    for (const [name, bytes] of files) writeFileSync(resolve(service, name), bytes);
    writeFileSync(resolve(service, '.DS_Store'), 'Finder metadata');
    mkdirSync(resolve(service, '.hidden')); writeFileSync(resolve(service, '.hidden/Ignored.swift'), 'ignored\n');
    const recorded = identity(files), build = { binary: { inputs: [], missing: [], links: [], watchOutputs: [], directories: [],
      inventories: [{ kind: 'notification-service', name: 'app/modules/apple/notification-service', path: service, identity: recorded }] } };
    assert.deepEqual(pendingBuildInputs(build), []);
    writeFileSync(resolve(service, '.DS_Store'), 'changed Finder metadata');
    writeFileSync(resolve(service, '.hidden/Ignored.swift'), 'changed ignored source\n');
    writeFileSync(resolve(service, '.new'), 'new ignored file'); mkdirSync(resolve(service, 'target')); writeFileSync(resolve(service, 'target/Generated.swift'), 'ignored\n');
    assert.deepEqual(pendingBuildInputs(build), []);
    writeFileSync(resolve(service, 'Helpers/Decode.swift'), 'func changed() {}\n');
    assert.deepEqual(pendingBuildInputs(build), ['app/modules/apple/notification-service/Helpers/Decode.swift']);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test.skipIf(process.platform === 'win32' || process.getuid?.() === 0)('notification service discovery reports an unreadable ancestor', () => {
  const dir = mkdtempSync(resolve(tmpdir(), 'exact-notification-permission-'));
  const modules = resolve(dir, 'modules'), service = resolve(modules, 'apple/notification-service');
  try {
    mkdirSync(service, { recursive: true });
    writeFileSync(resolve(service, 'NotificationService.swift'), 'class NotificationService {}\n');
    chmodSync(modules, 0o000);
    assert.throws(() => notificationServiceDirectoryExists(dir), error => error?.code === 'EACCES');
  } finally {
    chmodSync(modules, 0o700);
    rmSync(dir, { recursive: true, force: true });
  }
});

test('quiet_push_when_shown validates, bakes Apple plists, moves native metadata and stays out of web manifests (LLP 1133.004 §9 P5)', () => {
  const dir = mkdtempSync(resolve(tmpdir(), 'exact-quiet-push-manifest-'));
  const read = (extra = {}) => {
    writeFileSync(resolve(dir, 'app.json'), JSON.stringify({ name: 'Chat', app: { id: 'com.example.chat', name: 'Chat' }, ...extra }));
    return readManifest(dir, 'chat');
  };
  try {
    const absent = read();
    const disabled = read({ quiet_push_when_shown: false });
    const enabled = read({ quiet_push_when_shown: true });
    assert.equal(enabled.quiet_push_when_shown, true);
    assert.equal(disabled.quiet_push_when_shown, false);
    for (const bad of ['true', 1, null, {}]) {
      assert.throws(() => read({ quiet_push_when_shown: bad }), /quiet_push_when_shown: expected boolean/);
    }
    // Exact-only: never copied to the W3C web manifest.
    assert.equal('quiet_push_when_shown' in webAppManifest(enabled, 'Chat'), false);
    // Binary metadata moves on iOS, macOS and Android only; false matches absence.
    for (const platform of ['ios', 'macos', 'android']) {
      assert.equal(nativeManifestMetadata(enabled, platform).quiet_push_when_shown, true, platform);
      assert.deepEqual(nativeManifestMetadata(disabled, platform), nativeManifestMetadata(absent, platform), platform);
      assert.notDeepEqual(nativeManifestMetadata(enabled, platform), nativeManifestMetadata(absent, platform), platform);
    }
    for (const [platform, target] of [['ios', 'aarch64-apple-tvos'], ['ios', 'arm64_32-apple-watchos'], ['web', ''], ['linux', ''], ['windows', '']]) {
      assert.equal(nativeManifestMetadata(enabled, platform, target).quiet_push_when_shown, undefined, `${platform}/${target}`);
      assert.deepEqual(nativeManifestMetadata(enabled, platform, target), nativeManifestMetadata(absent, platform, target), `${platform}/${target}`);
    }
    // Apple Info.plists write ExactQuietPushWhenShown only on iOS and macOS when true (never tvOS).
    const app = (manifest) => ({ id: 'com.example.chat', displayName: 'Chat', name: 'chat', manifest });
    for (const plist of [infoPlist(app(enabled), false), macInfoPlist(app(enabled))]) {
      assert.match(plist, /<key>ExactQuietPushWhenShown<\/key>\s*<true\/>/);
    }
    for (const plist of [infoPlist(app(enabled), false, { tv: true }), infoPlist(app(enabled), false, { clip: true }), infoPlist(app(disabled), false), infoPlist(app(absent), false), macInfoPlist(app(disabled)), macInfoPlist(app(absent))]) {
      assert.doesNotMatch(plist, /ExactQuietPushWhenShown/);
    }
    // An `--embed` bundle's keys for its host app carry it on iOS and macOS alike.
    const embedded = (manifest, ios) => embedInfoPlist({ app: app(manifest), reach: null, usageKeys: () => ({}), ios });
    for (const ios of [true, false]) {
      assert.equal(embedded(enabled, ios).ExactQuietPushWhenShown, true, `ios: ${ios}`);
      assert.equal('ExactQuietPushWhenShown' in embedded(disabled, ios), false, `ios: ${ios}`);
    }
    // Authoring ExactQuietPushWhenShown in vendor infoPlist is refused as Exact-owned.
    for (const platform of ['ios', 'macos']) {
      assert.throws(() => read({ host: { [platform]: { infoPlist: { ExactQuietPushWhenShown: true } } } }), /ExactQuietPushWhenShown: refused/);
    }
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
