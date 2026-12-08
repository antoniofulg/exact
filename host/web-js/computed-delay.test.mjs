import { test, expect } from 'bun:test';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { suiteBrowser } from '../../scripts/agent-launch.mjs';
import { hostFixtureFile } from '../web/tests/glue-fixture.mjs';
import { webCompiler } from './module.mjs';

const root = resolve(import.meta.dir, '../..');

const SSE_AND_CHILD = `shape LiveEvents
  reconnectDelayMs: number
  reconnectAttempt: number

component App
  state liveEvents = LiveEvents(reconnectDelayMs=0, reconnectAttempt=0)
  state mode = "valid"
  state trap = true
  state retries = 0
  state log = ""
  state showChild = false
  state childDelay = 0
  state childHits = 0
  action arm(delay: number, attempt: number)
    mode = "valid"
    trap = false
    liveEvents = LiveEvents(reconnectDelayMs=delay, reconnectAttempt=attempt)
  action setDelay(delay: number)
    liveEvents = LiveEvents(liveEvents, reconnectDelayMs=delay)
  action setTrap
    trap = true
  action disarm
    liveEvents = LiveEvents(liveEvents, reconnectDelayMs=0)
  action bad(m: string, d: number, attempt: number)
    mode = m
    liveEvents = LiveEvents(reconnectDelayMs=d, reconnectAttempt=attempt)
  action reconnectLiveEvents
    retries = retries + 1
    log = \`\${log} R\${retries + 1}@\${performanceNow()}\`
    let next = liveEvents.reconnectDelayMs == 250 ? 500 : liveEvents.reconnectDelayMs == 500 ? 1000 : 0
    liveEvents = LiveEvents(reconnectDelayMs=next, reconnectAttempt=liveEvents.reconnectAttempt + 1)
  action openChild(d: number)
    childDelay = d
    showChild = true
  action childHit
    childHits = childHits + 1
  task sseRetry when liveEvents.reconnectDelayMs > 0 key=liveEvents.reconnectAttempt
    after(mode == "nan" ? 0 / 0 : mode == "inf" ? 1 / 0 : range(trap ? -1 : 1).length * liveEvents.reconnectDelayMs, reconnectLiveEvents)
  view
    column testId="root"
      text log testId="log"
      text \`\${retries}:\${childHits}:\${showChild}:\${liveEvents.reconnectDelayMs}:\${liveEvents.reconnectAttempt}\` testId="summary"
      button "arm-250" press=arm(250, 1) testId="arm-250"
      button "delay-9000" press=setDelay(9000) testId="delay-9000"
      button "trap" press=setTrap testId="trap"
      button "rekey-trap" press=bad("valid", 300, 99) testId="rekey-trap"
      button "disarm" press=disarm testId="disarm"
      button "reopen-400" press=arm(400, 10) testId="reopen-400"
      button "bad-frac" press=bad("valid", 0.5, 20) testId="bad-frac"
      button "bad-nan" press=bad("nan", 100, 21) testId="bad-nan"
      button "bad-inf" press=bad("inf", 100, 22) testId="bad-inf"
      button "bad-huge" press=bad("valid", 4294967296, 23) testId="bad-huge"
      button "child-bad" press=openChild(0) testId="child-bad"
      button "child-ok" press=openChild(150) testId="child-ok"
      if showChild
        ChildRetry(delay=childDelay, onHit=childHit)

component ChildRetry
  props
    delay: number
    onHit: action
  action fire
    onHit()
  task childRetry when true
    after(delay, fire)
  view
    text "child" testId="child"
`;

function serveRuntime() {
  return Bun.serve({ hostname: '127.0.0.1', port: 0, fetch(request) {
    const path = new URL(request.url).pathname;
    if (path === '/favicon.ico') return new Response(null, { status: 204 });
    if (path.endsWith('/names.js')) return new Response('export const sourceTypes={};', { headers: { 'content-type': 'text/javascript' } });
    if (path === '/') return new Response('<div id="exact-root"></div>', { headers: { 'content-type': 'text/html' } });
    const local = new URL('../..' + path, import.meta.url), file = existsSync(local) ? local : new URL('../web/' + path.split('/').pop(), import.meta.url);
    return new Response(hostFixtureFile(file), { headers: { 'content-type': 'text/javascript' } });
  } });
}

test('C1 SSE backoff retry and child computed after delays run and roll back on the web JS target', async () => {
  if (webCompiler().cmd === 'cargo') throw new Error('build the compiler first: cargo build -p exact-web-js');
  mkdirSync(resolve(root, 'target'), { recursive: true });
  const dir = mkdtempSync(resolve(root, 'target/computed-delay-test-'));
  let browser, page, server;
  try {
    writeFileSync(resolve(dir, 'app.json'), JSON.stringify({ name: 'Retry', app: { id: 'test.retry', name: 'Retry' } }));
    writeFileSync(resolve(dir, 'app.contract'), SSE_AND_CHILD);
    const dist = resolve(dir, 'dist');
    const build = Bun.spawn([process.execPath, 'host/web-js/build.mjs', 'retry', '--out', dist, '--render', 'none'], {
      cwd: root, env: { ...process.env, EXACT_APP_DIR: dir }, stdout: 'pipe', stderr: 'pipe',
    });
    const [status, stdout, stderr] = await Promise.all([build.exited, new Response(build.stdout).text(), new Response(build.stderr).text()]);
    expect({ status, error: status ? stdout + stderr : '' }).toEqual({ status: 0, error: '' });
    server = Bun.serve({ hostname: '127.0.0.1', port: 0, fetch(req) {
      const p = new URL(req.url).pathname;
      if (p.startsWith('/shared/')) return new Response(Bun.file(resolve(root, 'host/web', p.slice('/shared/'.length))));
      const file = resolve(dist, p.slice(1));
      return new Response(Bun.file(existsSync(file) && p.includes('.') ? file : resolve(dist, 'shell.html')));
    } });
    browser = await suiteBrowser();
    page = await browser.newPage();
    await page.goto(server.url.href + '?agent');
    await page.waitForFunction(() => typeof globalThis.exact?.agentSettled === 'function');

    const result = await page.evaluate(async () => {
      const state = () => globalThis.exact.agentSettled({ op: 'state' });
      const logs = () => globalThis.exact.agentSettled({ op: 'logs' });
      const step = by => globalThis.exact.agentSettled({ op: 'clock', to: globalThis.exact.clock.now + by });
      const tap = id => document.querySelector(`[data-testid="${id}"]`).click();
      const text = id => document.querySelector(`[data-testid="${id}"]`)?.textContent ?? null;

      // Idle at boot with trap=true does not evaluate the delay.
      const bootTasks = (await state()).tasks;

      // Arm at t=0 with 250 ms; changing delay while armed with unchanged key keeps due=250.
      tap('arm-250');
      const armed = (await state()).tasks;
      tap('delay-9000');
      const afterDelayEdit = (await state()).tasks;

      // Enabling trap while armed with unchanged key stands; rekeying while trapped rolls back.
      tap('trap');
      const afterTrap = (await state()).tasks;
      tap('rekey-trap');
      const afterTrappedRekey = { liveEvents: (await state()).slots.liveEvents, tasks: (await state()).tasks };

      // Closing the gate while trapped stands; arming resets to 250 -> 500 -> 1000 backoff chain.
      tap('disarm');
      const disarmed = (await state()).tasks;
      tap('arm-250');
      await step(250);
      const r1 = { log: text('log'), tasks: (await state()).tasks };
      await step(500);
      const r2 = { log: text('log'), tasks: (await state()).tasks };
      await step(1000);
      const r3 = { log: text('log'), tasks: (await state()).tasks };

      // Reopen gate with 400 ms (due at 2150), then verify invalid delays refuse and roll back.
      tap('reopen-400');
      const reopened = (await state()).tasks;
      const badChecks = [];
      for (const id of ['bad-frac', 'bad-nan', 'bad-inf', 'bad-huge']) {
        tap(id);
        const s = await state();
        badChecks.push({ id, liveEvents: s.slots.liveEvents, tasks: s.tasks });
      }
      const intervalRefusals = (await logs()).lines.filter(l => l.includes('TaskInterval { task: "sseRetry" }')).length;

      // Child computed delay: invalid initial mount (0 ms) rolls back showChild; valid 150 ms fires.
      tap('child-bad');
      const afterBadChild = { showChild: (await state()).slots.showChild, child: text('child') };
      tap('child-ok');
      const afterOkChild = { showChild: (await state()).slots.showChild, child: text('child') };
      await step(150);
      const afterChildFire = (await state()).slots.childHits;
      await step(250);
      const finalRetries = (await state()).slots.retries;

      return {
        bootTasks, armed, afterDelayEdit, afterTrap, afterTrappedRekey, disarmed,
        r1, r2, r3, reopened, badChecks, intervalRefusals, afterBadChild, afterOkChild,
        afterChildFire, finalRetries,
      };
    });

    expect(result.bootTasks).toEqual({ sseRetry: null });
    expect(result.armed).toEqual({ sseRetry: 250 });
    expect(result.afterDelayEdit).toEqual({ sseRetry: 250 });
    expect(result.afterTrap).toEqual({ sseRetry: 250 });
    expect(result.afterTrappedRekey).toEqual({
      liveEvents: { reconnectDelayMs: 9000, reconnectAttempt: 1 },
      tasks: { sseRetry: 250 },
    });
    expect(result.disarmed).toEqual({ sseRetry: null });
    expect(result.r1).toEqual({ log: ' R1@250', tasks: { sseRetry: 750 } });
    expect(result.r2).toEqual({ log: ' R1@250 R2@750', tasks: { sseRetry: 1750 } });
    expect(result.r3).toEqual({ log: ' R1@250 R2@750 R3@1750', tasks: { sseRetry: null } });
    expect(result.reopened).toEqual({ sseRetry: 2150 });
    for (const check of result.badChecks) {
      expect(check.liveEvents).toEqual({ reconnectDelayMs: 400, reconnectAttempt: 10 });
      expect(check.tasks).toEqual({ sseRetry: 2150 });
    }
    expect(result.intervalRefusals).toBe(4);
    expect(result.afterBadChild).toEqual({ showChild: false, child: null });
    expect(result.afterOkChild).toEqual({ showChild: true, child: 'child' });
    expect(result.afterChildFire).toBe(1);
    expect(result.finalRetries).toBe(4);
  } finally {
    await page?.close();
    await browser?.close();
    server?.stop(true);
    rmSync(dir, { recursive: true, force: true });
  }
}, 120_000);

test('JS scheduler validates computed delays, rolls back g.ms, feeds wait=idle caps and outstanding, and drives live timers', async () => {
  const server = serveRuntime(), browser = await suiteBrowser(), page = await browser.newPage();
  try {
    await page.goto(server.url.href + '?agent');
    const result = await page.evaluate(async () => {
      const rt = await import('/host/web-js/rt.js');
      const { cap } = await import('/host/web-js/timer-observations.js');
      const { outstanding } = await import('/host/web-js/marks.js');
      rt.clock.now = 100;
      const on = rt.sig(false), key = rt.sig(0), delay = rt.sig(250), fired = rt.sig(0);
      let evals = 0;
      const tick = rt.act(() => rt.W(fired, fired() + 1));
      rt.gated(0, tick, 1, 0, () => on(), () => key(), 'idleRetry', 4, 0, 0, false, 0, null, () => { evals++; return delay(); });
      const timer = () => rt.clock.timers.find(t => t.name === 'idleRetry');

      const atBoot = [evals, timer() ?? null];
      rt.act(() => { rt.W(on, true); rt.W(key, 1); })();
      const armed250 = [evals, timer().ms, timer().due, cap(timer()), outstanding()];

      rt.act(() => rt.W(delay, 0))();
      const unchangedKey = [evals, timer().ms, timer().due];

      const badRefused = [];
      for (const bad of [0, -0, -1, 0.5, NaN, Infinity, 4294967296]) {
        rt.act(() => { rt.W(delay, bad); rt.W(key, 2); })();
        badRefused.push([rt.journal.at(-1).includes('TaskInterval { task: "idleRetry" }'), key(), timer().ms, timer().due]);
      }

      rt.act(() => { rt.W(delay, 5000); rt.W(key, 2); })();
      const armed5000 = [timer().ms, timer().due, cap(timer()), outstanding().filter(s => s.startsWith('oneShots:'))];

      rt.advance(5100, false);
      const afterFire = [fired(), timer() ?? null];
      return { atBoot, armed250, unchangedKey, badRefused, armed5000, afterFire };
    });
    expect(result.atBoot).toEqual([0, null]);
    expect(result.armed250).toEqual([1, 250, 350, 1350, ['oneShots:250']]);
    expect(result.unchangedKey).toEqual([1, 250, 350]);
    for (const row of result.badRefused) {
      expect(row).toEqual([true, 1, 250, 350]);
    }
    expect(result.armed5000).toEqual([5000, 5100, 10100, []]);
    expect(result.afterFire).toEqual([1, null]);

    // Live wall-clock drive(): computed-delay retry fires via setTimeout without agent mode.
    await page.goto(server.url.href);
    await page.evaluate(async () => {
      const rt = await import('/host/web-js/rt.js');
      const delay = rt.sig(5), attempt = rt.sig(1);
      globalThis.liveHits = [];
      rt.mount(() => {});
      rt.gated(0, rt.act(() => {
        globalThis.liveHits.push(attempt());
        if (attempt() < 2) { rt.W(delay, 5); rt.W(attempt, attempt() + 1); }
        else rt.W(delay, 0);
      }), 1, 0, () => delay() > 0, () => attempt(), 'liveRetry', 0, 0, 0, false, 0, null, () => delay());
    });
    await page.waitForFunction(() => globalThis.liveHits.length === 2);
    expect(await page.evaluate(() => globalThis.liveHits)).toEqual([1, 2]);
  } finally {
    await page.close();
    await browser.close();
    server.stop(true);
  }
}, 60_000);
