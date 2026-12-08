// Driver plumbing for `fail source` / `pass source`: launch specs, CLI fault requests,
// and arranged vs unarranged resource and mutation failure accounting (#2294 Phase 1).
import { expect, test } from 'bun:test';
import { faultSpecOf } from '../host/web/faults.js';
import { failureMark, faultSpec, unarranged } from './agent-launch-facts.mjs';
import { faultRequest } from './agent-prefer.mjs';

test('faultRequest parses fail source and pass source CLI forms', () => {
  expect(faultRequest('fail', ['source', 'loadItems'])).toEqual({
    op: 'prefer',
    faults: { failSource: 'loadItems' },
  });
  expect(faultRequest('fail', ['source', 'loadItems', 'disk full'])).toEqual({
    op: 'prefer',
    faults: { failSource: 'loadItems', message: 'disk full' },
  });
  expect(faultRequest('fail', ['source', 'loadItems', 'times', '2'])).toEqual({
    op: 'prefer',
    faults: { failSource: 'loadItems', times: 2 },
  });
  expect(faultRequest('fail', ['source', 'loadItems', 'disk full', 'times', '3'])).toEqual({
    op: 'prefer',
    faults: { failSource: 'loadItems', message: 'disk full', times: 3 },
  });
  expect(faultRequest('pass', ['source', 'loadItems'])).toEqual({
    op: 'prefer',
    faults: { passSource: 'loadItems' },
  });
  expect(() => faultRequest('fail', ['source'])).toThrow(/fail source/);
  expect(() => faultRequest('fail', ['source', 'loadItems', 'times', '0'])).toThrow(/positive integer/);
  expect(() => faultRequest('pass', ['source'])).toThrow(/pass source/);
});

test('faultSpec validates and round-trips source fault payloads', () => {
  const line = faultSpecOf([{
    family: 'source',
    prefix: 'loadItems',
    message: 'disk full',
    times: 2,
    left: 1,
    hits: 1,
    failureHits: 1,
    armed: true,
  }]);
  expect(faultSpec(line)).toBe(line);
  const minimal = faultSpecOf([{
    family: 'source',
    prefix: 'saveItem',
    times: null,
    left: null,
    hits: 0,
    failureHits: 0,
    armed: true,
  }]);
  expect(faultSpec(minimal)).toBe(minimal);
  expect(() => faultSpec('loadItems\t-\t-\t0\t1\t{"source":true,"message":123}')).toThrow(/message must be a string/);
});

test('unarranged treats arranged resource and mutation source faults as arranged without masking unrelated failures', async () => {
  const markOf = state => failureMark({ state: async () => state, op: async () => ({ next: 0 }) });
  const before = await markOf({ faults: [], failed: {}, mutationFailures: {} });

  const afterArranged = await markOf({
    faults: [
      { family: 'source', prefix: 'loadItems', message: 'boom', hits: 1, failureHits: 1, armed: true },
      { family: 'source', prefix: 'saveItem', message: 'read only', hits: 1, failureHits: 1, armed: true },
    ],
    failed: { items: 'boom' },
    mutationFailures: { save: { code: 'error', message: 'read only' } },
  });
  expect(unarranged(before, afterArranged)).toEqual([]);

  // An unrelated mutation failure with a different message or code is NOT masked by an armed source fault.
  const afterUnrelated = await markOf({
    faults: [{ family: 'source', prefix: 'saveItem', message: 'read only', hits: 1, failureHits: 1, armed: true }],
    failed: {},
    mutationFailures: {
      save: { code: 'error', message: 'read only' },
      other: { code: 'storage', message: 'quota exceeded' },
    },
  });
  expect(unarranged(before, afterUnrelated)).toEqual(['send other failed (storage: quota exceeded)']);

  // A source fault that did NOT fire (`failureHits === 0`) does NOT excuse a failure.
  const afterUnfired = await markOf({
    faults: [{ family: 'source', prefix: 'saveItem', message: 'read only', hits: 0, failureHits: 0, armed: true }],
    failed: {},
    mutationFailures: { save: { code: 'error', message: 'read only' } },
  });
  expect(unarranged(before, afterUnfired)).toEqual(['send save failed (error: read only)']);
  const ops = [], hold = { prefix: 'feed', hits: 1, failureHits: 0 };
  const spent = { family: '•••', prefix: 'feed', hits: 1, failureHits: 1 };
  const faults = [{ prefix: 'feed', hits: 1, failureHits: 1 }, { ...hold, family: 'holdSource' }, spent, { ...hold, family: '•••' }];
  const mark = await failureMark({ state: async () => ({ faults, failed: { items: 'net' }, mutationFailures: {} }), op: async (r) => (ops.push(r.op), { next: 0 }) });
  const released = await markOf({ faults: [spent], failures: { items: { count: 1 } }, failed: {}, mutationFailures: {} });
  expect([unarranged(before, mark), ops, unarranged(mark, released)]).toEqual([[], ['logs'], ['resource items was refused once']]);
  const proto = await markOf({ faults: [{ prefix: 'toString', hits: 1, failureHits: 1 }], failures: { items: { count: 1 } }, failed: { items: 'net' }, mutationFailures: {} });
  expect(unarranged(before, proto)).toEqual([]);
  const namedToString = await markOf({ faults: [], failures: { toString: { count: 1 } }, failed: { toString: 'boom' }, mutationFailures: {} });
  expect(unarranged(before, namedToString)).toEqual(['resource toString was refused once (boom)']);
  // A holdSource entry without `failureHits` still counts 0 failures, so it never masks an unrelated refusal.
  const holdOnly = await markOf({ faults: [{ family: 'holdSource', prefix: 'feed', hits: 2, armed: true }], failures: { other: { count: 1 } }, failed: { other: 'net' }, mutationFailures: {} });
  expect(unarranged(before, holdOnly)).toEqual(['resource other was refused once (net)']);
});

test('native runTests reload carries an armed holdSource entry and its hit count', async () => {
  const { spawnSync } = await import('node:child_process');
  const { mkdtempSync, rmSync, writeFileSync } = await import('node:fs');
  const { tmpdir } = await import('node:os');
  const { resolve } = await import('node:path');
  const { fileURLToPath } = await import('node:url');
  const dir = mkdtempSync(resolve(tmpdir(), 'exact-native-reload-hold-'));
  const script = resolve(dir, 'check.mjs');
  writeFileSync(resolve(dir, 'app.contract'), 'component App\n  view\n    text "hi"\n');
  writeFileSync(resolve(dir, 'app.test.contract'), 'test "reload keeps holdSource"\n  reload\n');
  writeFileSync(
    script,
    `
    import assert from 'node:assert/strict';
    import { mock } from 'bun:test';
    import * as agent from ${JSON.stringify(fileURLToPath(new URL('./agent.mjs', import.meta.url)))};
    import { launchFacts } from ${JSON.stringify(fileURLToPath(new URL('./agent-launch-facts.mjs', import.meta.url)))};
    const opened = [];
    const held = { prefix: 'feedWindow', family: 'holdSource', times: null, left: null, hits: 3, armed: true, failureHits: 0 };
    mock.module(${JSON.stringify(fileURLToPath(new URL('./agent.mjs', import.meta.url)))}, () => ({
      ...agent,
      open: async (opts) => {
        const validated = launchFacts({ failFetch: opts.failFetch }, opts.host);
        opened.push({ host: opts.host, failFetch: validated.failFetch });
        return {
          host: opts.host,
          session: 'main',
          now: 0,
          op: async () => ({ clock: 0, lines: [] }),
          clock: async () => ({ clock: 0, settled: true }),
          state: async () => ({ mutationRequests: 0, slots: {}, pending: [], failed: {}, faults: [held] }),
          logs: async () => ({ lines: [] }),
          close: async () => {},
        };
      },
    }));
    const { runTests } = await import(${JSON.stringify(fileURLToPath(new URL('./agent-test.mjs', import.meta.url)))});
    const r = await runTests({ host: 'linux', app: ${JSON.stringify(dir)}, file: ${JSON.stringify(resolve(dir, 'app.test.contract'))} });
    assert.equal(r.failed, 0, JSON.stringify(r));
    assert.deepEqual(opened, [
      { host: 'linux', failFetch: undefined },
      { host: 'linux', failFetch: 'feedWindow\\t-\\t-\\t3\\t1\\t{"holdSource":true}\\t0' },
    ]);
    console.log('ok');
  `,
  );
  try {
    const r = spawnSync(process.execPath, [script], { encoding: 'utf8', timeout: 30000 });
    expect(r.status, r.stdout + r.stderr).toBe(0);
    expect(r.stdout).toContain('ok');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
