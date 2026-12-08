// The JS target's runtime in a `web-js` directory, as built, for the suites that drive it in Bun: the modules they
// run, beside stand-ins for the rest (stand-ins.mjs). A suite writes its own stubs into `dir` before it imports
// anything from there: the loader reads the directory once.
import { afterAll } from 'bun:test';
import { cpSync, mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { stageRuntime } from './stand-ins.mjs';

export const webJs = name => resolve(fileURLToPath(new URL(`../../web-js/${name}`, import.meta.url)));

const REAL = ['commands.js', 'rt.js', 'each.js', 'format.js', 'clock.js', 'resources.js', 'tree.js', 'events.js', 'pieces.js', 'mount.js', 'document.js', 'strings.js', 'request-send.js', 'presence-bindings.js', 'rows.js', 'uploads.js', 'held.js', 'font-family.js', 'observers.js', 'grid.js', 'overlay.js', 'roster.js', 'router.js', 'route-pattern.js', 'schedule.js', 'budget.js', 'shape.js', 'modules.js', 'package-session.js', 'permissions.js', 'samples.js', 'spans.js', 'update.js', 'arrival.js', 'devices.js', 'wakes.js', 'reach.js', 'members.js', 'resource-inspection.js', 'sheets.js', 'declared-values.js', 'rt-link.js', 'ts-link.js'];
// The stand-ins export what these modules and ts-data.js import; the values the tests read are stated.
const STATED = {
  'admission.js': { createSecretFacade: '() => ({ read: false })', hasGrant: '() => true', appGrantSet: '() => null', coversPath: '() => true',
    setAppGrantSet: 'g => g', overlaying: '{ on: false }', inOverlay: 'api => new Error(api)' },
  'admission-data.js': { tsGrantSet: '{}' },
  // The build points ts-data.js's `__FETCH_MODULE__` here, from which it imports `fetch`.
  'ts-fetch.js': { fetch: '() => {}', answering: '{ call: null, untraced: new Set(), ordinary: (start) => start() }', files: '{ appId: null }', activeCall: '() => answering.call',
    SOCKET_AND_FETCH: "'a mutation cannot both send on a socket and fetch'" },
  'names.js': { sourceTypes: '{}' },
};
/**
 * The runtime in a directory of the calling test file's own, removed after its tests. Bun shares this module across
 * the files of one run, and runs each file's tests before it loads the next, so a directory made once here would be
 * gone before a second file used it.
 */
export function runtimeHarness() {
  const root = mkdtempSync(resolve(tmpdir(), 'exact-js-baked-')), dir = resolve(root, 'web-js');
  afterAll(() => rmSync(root, { recursive: true, force: true }));
  mkdirSync(dir);
  // The suite writes its own ts-data.js (js-runtime.test.mjs).
  stageRuntime(dir, [...REAL, 'shared.js'], STATED, ['ts-data.js']);
  // A view transition that holds every tree update (shared.js's commit returns before its callback).
  renameSync(resolve(dir, 'shared.js'), resolve(dir, 'shared-runtime.js'));
  writeFileSync(resolve(dir, 'shared.js'), "export * from './shared-runtime.js';\nexport { commit } from './shared-commit.js';\n");
  const stageCommit = (at, commit) => writeFileSync(resolve(at, 'shared-commit.js'), `export const commit = ${commit};\n`);
  stageCommit(dir, '(tail) => { globalThis.heldTail = tail; return true; }');
  writeFileSync(resolve(dir, 'presence-glue.js'), 'globalThis.exact.presence = () => ({ before() {}, after() {}, exit() {} });');
  /** A copy of the runtime for one test (`tag`), so what that test sets reaches no other. */
  const freshRuntime = (tag, sharedCommit) => {
    const own = resolve(root, `web-js-${tag}`);
    cpSync(dir, own, { recursive: true });
    if (sharedCommit) stageCommit(own, sharedCommit);
    return import(resolve(own, 'rt.js'));
  };
  return { root, dir, freshRuntime };
}
