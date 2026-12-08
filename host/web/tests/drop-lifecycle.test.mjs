import { afterAll, beforeAll, expect } from 'bun:test';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { suiteBrowser } from '../../../scripts/agent-launch.mjs';
import { engineTests, need } from '../../../scripts/coverage.mjs';
import { webCompiler } from '../../web-js/module.mjs';

const root = resolve(import.meta.dir, '../../..');
const wasmDist = process.env.EXACT_WEB_DIST;
const engines = await engineTests();
const seed = 0x2790e;

const zone = id => ['dragenter', 'dragover', 'dragleave', 'drop'].map(kind => `${kind}=heard("${id}", "${kind}")`).join(' ');
function nested(depth, indent) {
  const id = `z${depth}`, line = ' '.repeat(indent);
  return `${line}column testId="${id}" padding=12 ${zone(id)}
${depth === 1 ? `${line}  column testId="inner-only" height=24 drop=heard("inner-only", "drop")
${line}  button "Refuse" testId="refusing" disabled=disabled ${zone('refusing')}\n` : ''}${line}  input type="text" aria-label="Field ${depth}" testId="field${depth}" width=100 height=25
${line}  input type="text" aria-label="Disabled zone ${depth}" testId="disabled${depth}" disabled=true width=100 height=25 ${zone(`disabled${depth}`)}
${depth < 4 ? `${nested(depth + 1, indent + 2)}\n${line}  column testId="s${depth + 1}" height=24 ${zone(`s${depth + 1}`)}` : ''}`;
}

const app = `keyframes leave
  to opacity=0

component App
  state log = ""
  state over = false
  state disabled = false
  state observers = true
  state observerLabel = "old"
  state leftLabel = ""
  state mutation = ""
  state retirementOnly = false
  action isolateRetirement
    retirementOnly = true
  action retiring
    log = log + "enter"
    observers = false
  action retired
    log = log + " leave"
  action heard(node: string, kind: string, e: DragEvent)
    if node == "z1" && kind != "dragover"
      over = kind == "dragenter"
    log = \`\${log}\${node}|\${kind}|\${e.offsetX}|\${e.offsetY}|\${e.clientX}|\${e.clientY}|\${e.shiftKey}|\${e.ctrlKey}|\${e.altKey}|\${e.metaKey}|\${e.dropEffect}|\${e.files.map(f => f.path).join(",")}|\${e.text}|\${e.url};\`
    if node == "refusing" && kind == "dragenter"
      disabled = true
    if kind == "dragleave"
      if node == "disabler" && mutation == ""
        disabled = true
      if node == "inner-observer" && mutation == ""
        observers = false
    if node == "inner-observer"
      if kind == "dragover"
        observerLabel = "new"
      if mutation == "unmount:" + kind
        observers = false
      if mutation == "disable:" + kind
        disabled = true
      if mutation == "enable:" + kind
        disabled = false
  action observerLeft(label: string, e: DragEvent)
    leftLabel = label
    heard("outer-observer", "dragleave", e)
    if mutation == "retire-taker"
      observers = false
  action configure(value: string)
    mutation = value
    disabled = value.startsWith("enable:")
  action reset
    log = ""
    over = false
    disabled = false
    observers = true
    observerLabel = "old"
    leftLabel = ""
  view
    column width=420
      text (over ? "over" : "idle") testId="highlight"
      text log testId="log" position="absolute" visibility="hidden"
      text leftLabel testId="left-label" position="absolute" visibility="hidden"
      button "Isolate retirement" testId="isolate-retirement" press=isolateRetirement
      if retirementOnly
        if observers
          column testId="self-retiring" height=24 -exact-exit-animation="leave 10s linear both" dragenter=retiring dragleave=retired
      else
        button "Reset" testId="reset" press=reset
        input type="text" aria-label="Mutation" testId="mutation" input=configure
        column testId="standalone" height=44 ${zone('standalone')}
        column testId="outside" height=44
${nested(1, 8)}
        column testId="disabler" dragenter=heard("disabler", "dragenter") dragleave=heard("disabler", "dragleave")
          button "Taker" testId="mutable" disabled=disabled ${zone('mutable')}
        column testId="persistent" drop=heard("persistent", "drop")
          if observers
            column testId="observer-shell" -exact-exit-animation="leave 10s linear both"
              for label in [observerLabel] key="outer-observer"
                column testId="outer-observer" dragenter=heard("outer-observer", "dragenter") dragleave=observerLeft(label)
                  column testId="inner-observer" height=24 ${zone('inner-observer')}
`;

let dir, jsServer, wasmServer;
beforeAll(async () => {
  if (webCompiler().cmd === 'cargo') throw new Error('build the compiler first: cargo build -p exact-web-js');
  mkdirSync(resolve(root, 'target'), { recursive: true });
  dir = mkdtempSync(resolve(root, 'target/drop-lifecycle-'));
  const name = 'Drop lifecycle';
  const id = wasmDist ? JSON.parse(readFileSync(resolve(wasmDist, 'exact.json'), 'utf8')).app.id : 'test.drop-lifecycle';
  writeFileSync(resolve(dir, 'app.json'), JSON.stringify({ name, app: { id, name }, host: { web: {} } }));
  writeFileSync(resolve(dir, 'app.contract'), app);
  const jsDist = resolve(dir, 'dist');
  const build = Bun.spawn([process.execPath, 'host/web-js/build.mjs', 'drop-lifecycle', '--out', jsDist, '--render', 'none'], {
    cwd: root, env: { ...process.env, EXACT_APP_DIR: dir }, stdout: 'pipe', stderr: 'pipe',
  });
  const [status, stdout, stderr] = await Promise.all([build.exited, new Response(build.stdout).text(), new Response(build.stderr).text()]);
  expect(status, stdout + stderr).toBe(0);
  const serve = dist => Bun.serve({ hostname: '127.0.0.1', port: 0, async fetch(req) {
    const path = new URL(req.url).pathname;
    const file = Bun.file(path === '/__plan' ? resolve(jsDist, 'app.plan') : resolve(dist, path === '/' ? 'index.html' : path.slice(1)));
    return await file.exists() ? new Response(file) : new Response('not found', { status: 404 });
  } });
  jsServer = serve(jsDist);
  if (wasmDist) wasmServer = serve(wasmDist);
}, 120000);
afterAll(() => { jsServer?.stop(true); wasmServer?.stop(true); if (dir) rmSync(dir, { recursive: true, force: true }); });

async function withPage(engine, runtime, run) {
  const browser = await suiteBrowser(engine);
  try {
    const page = await browser.newPage({ viewport: { width: 800, height: 900 } });
    if (runtime === 'wasm') {
      await page.goto(new URL('?agent', wasmServer.url).href);
      await page.waitForFunction(() => globalThis.exact?.reload && document.getElementById('exact-root')?.dataset.bootMs != null, null, { timeout: 10000 });
      await page.evaluate(async () => {
        await exact.ready;
        await exact.reload(new Uint8Array(await (await fetch('/__plan')).arrayBuffer()), true);
      });
    } else await page.goto(jsServer.url.href);
    await page.waitForFunction(() => document.querySelector('[data-testid="z4"]')?.exactDrags?.kinds.size === 3, null, { timeout: 10000 });
    return await run(page);
  } finally { await browser.close(); }
}

function trials(seed) {
  function next() {
    seed ^= seed << 13;
    seed ^= seed >>> 17;
    seed ^= seed << 5;
    return seed >>> 0;
  }
  const cases = [];
  for (const depth of [1, 2, 3, 4]) for (const end of ['inner', 'middle', 'outer', 'disabled', 'field', 'outside']) {
    for (const payload of ['text', 'file', 'delayed', 'failed', 'pending']) {
      const inner = `z${depth}`, middle = `z${Math.ceil(depth / 2)}`;
      const target = { inner, middle, outer: 'z1', disabled: `disabled${depth}`, field: `field${depth}`, outside: 'outside' }[end];
      const taker = end === 'outside' || (end === 'field' && payload === 'text') ? null : ['disabled', 'field'].includes(end) ? inner : target;
      const moves = [inner, depth > 1 ? `s${2 + next() % (depth - 1)}` : 'outside', inner];
      for (let i = next() % 4; i > 0; i--) moves.push(`z${1 + next() % depth}`);
      cases.push({ depth, end, payload, moves, target, taker });
    }
  }
  return cases;
}

function mutationTrials(seed) {
  const cases = [];
  for (const mutation of ['disable', 'unmount', 'enable']) {
    for (const event of ['dragenter', 'dragover', 'dragleave', 'drop']) {
      for (const payload of ['text', 'file']) {
        seed = Math.imul(seed, 1664525) + 1013904223 >>> 0;
        const moves = ['outer-observer', 'inner-observer'];
        if (event === 'dragleave' || event === 'drop') {
          for (let i = seed % 3; i > 0; i--) moves.unshift('outer-observer', 'mutable');
        }
        const target = event === 'drop' ? 'inner-observer' : ['mutable', 'persistent', 'outside'][seed % 3];
        cases.push({ mutation, event, payload, moves, target, cancel: event === 'dragleave' && target === 'outside' });
      }
    }
  }
  return cases;
}

// Run one browser turn past the document's deferred no-taker settlement, or join the actual file delivery.
async function exercise({ mode, cases }) {
  const find = id => document.querySelector(`[data-testid="${id}"]`);
  const read = () => find('log').textContent.split(';').filter(Boolean).map(line => line.split('|'));
  const highlight = () => find('highlight').textContent;
  const turn = () => new Promise(resolve => setTimeout(resolve, 0));
  function drag(payload, { shiftKey = false, readFile = () => Promise.resolve(null) } = {}) {
    const dataTransfer = new DataTransfer();
    Object.defineProperty(dataTransfer, 'effectAllowed', { value: 'all' });
    if (payload === 'text') dataTransfer.setData('text/plain', 'drag text');
    else {
      const file = new File(['drag content'], 'drag.txt', { type: 'text/plain' });
      dataTransfer.items.add(file);
      // Chromium gives a new item wrapper on each lookup. Keep the real transfer and control its File and handle promise.
      const getAsFileSystemHandle = () => payload === 'failed' ? Promise.reject(new Error('test file read failed')) : readFile();
      const getAsFile = () => payload === 'failed' ? null : file;
      Object.defineProperty(dataTransfer, 'items', { value: [{ kind: 'file', getAsFile, getAsFileSystemHandle }] });
      if (payload === 'failed') Object.defineProperty(dataTransfer, 'files', { value: [] });
    }
    let last;
    const point = id => {
      const { left, top } = find(id).getBoundingClientRect();
      return { clientX: Math.ceil(left) + 4, clientY: Math.ceil(top) + 4 };
    };
    const send = (kind, id, at = id) => {
      const event = new DragEvent(kind, { ...point(at), shiftKey, altKey: true, dataTransfer, bubbles: true, cancelable: true });
      find(id).dispatchEvent(event);
      return event;
    };
    return {
      point,
      move(id) {
        if (id !== last) {
          send('dragenter', id);
          if (last) send('dragleave', last, id);
        }
        last = id;
        send('dragover', id);
        exact.documents.hoverNow();
      },
      drop(id, sent) {
        const event = send('drop', id);
        sent?.(event);
        if (payload === 'text' || !event.exactTaken) return turn();
        return new Promise(resolve => {
          const lands = event.exactLands;
          event.exactLands = () => { lands(); resolve(); };
        });
      },
      leave() { send('dragleave', last, 'outside'); },
    };
  }

  if (mode === 'example') {
    const held = drag('file');
    held.move('inner-only');
    const before = highlight();
    await held.drop('inner-only');
    return [before, highlight(), read().filter(row => row[1] === 'drop').map(row => row[0])];
  }
  if (mode === 'baseline') {
    const one = drag('text');
    one.move('standalone');
    await one.drop('standalone');
    const outside = drag('text');
    outside.move('standalone');
    await outside.drop('outside');
    return { records: read(), zone: one.point('standalone'), outside: outside.point('outside') };
  }
  if (mode === 'pending') {
    const gate = Promise.withResolvers();
    const first = drag('file', { readFile: () => gate.promise });
    first.move('standalone');
    const done = first.drop('standalone');
    const next = drag('text', { shiftKey: true });
    next.move('standalone');
    await next.drop('standalone');
    const whilePending = read().filter(row => row[1] === 'drop').map(row => row[6]);
    gate.resolve(null);
    await done;
    return [whilePending, read().filter(row => row[1] === 'drop').map(row => row[6])];
  }
  const ends = () => read().filter(row => row[1] === 'drop' || row[1] === 'dragleave').map(row => row.slice(0, 2).join(' '));
  if (mode === 'disable-taker') {
    const text = drag('text');
    text.move('mutable');
    let textPrevented;
    await text.drop('mutable', event => { textPrevented = event.defaultPrevented; });
    const textEnds = ends();
    find('reset').click();

    const gate = Promise.withResolvers(), reads = [];
    const file = drag('file', { readFile: () => { reads.push(find('mutable').disabled); return gate.promise; } });
    file.move('mutable');
    let filePrevented;
    const done = file.drop('mutable', event => { filePrevented = event.defaultPrevented; });
    const fileAtRelease = ends();
    gate.resolve(null);
    await done;
    return { textPrevented, textEnds, filePrevented, reads, fileAtRelease, fileEnds: ends() };
  }
  if (mode === 'unmount-observers') {
    const outer = find('outer-observer'), shell = find('observer-shell');
    const text = drag('text');
    text.move('inner-observer');
    await text.drop('persistent');
    const ended = read().length;
    const exit = drag('text', { shiftKey: true });
    exit.move('inner-observer');
    exit.leave();
    return { ends: ends(), afterExit: read().slice(ended), animatingOut: outer.isConnected && outer.closest('[data-exiting]') === shell,
      label: find('left-label').textContent };
  }
  if (mode === 'retire-taker') {
    const setting = find('mutation');
    setting.value = 'retire-taker';
    setting.dispatchEvent(new Event('input', { bubbles: true }));
    const shell = find('observer-shell'), inner = find('inner-observer');
    const gate = Promise.withResolvers();
    const file = drag('file', { readFile: () => gate.promise });
    file.move('inner-observer');
    const line = inner.exactDrags.capture(file.point('inner-observer'));
    const view = Number(inner.dataset.view);
    if (exact.wasm && !(view > 0)) throw new Error('missing wasm view id for the taker');
    let settled = false;
    const done = file.drop('inner-observer');
    done.then(() => { settled = true; });
    await turn();
    const whileExiting = { connected: inner.isConnected, ends: ends() };
    const animations = shell.getAnimations();
    for (const animation of animations) animation.finish();
    await Promise.all(animations.map(animation => animation.finished));
    await turn();
    const beforeRead = { connected: inner.isConnected, settled, ends: ends() };
    // Dispatch through wasm directly to check that the removed view has no retained action scope.
    if (exact.wasm) {
      const len = exact.wasm.exact_dispatch(view, 56, exact.writeIn(`${line}\n[]`), exact.now());
      if (len) exact.send(len);
    }
    const afterProbe = ends();
    gate.resolve(null);
    await done;
    return { whileExiting, beforeRead, afterProbe, afterRead: ends() };
  }
  if (mode === 'retire-hover') {
    const zone = find('self-retiring');
    const { left, top } = zone.getBoundingClientRect();
    const point = { clientX: Math.ceil(left) + 4, clientY: Math.ceil(top) + 4 };
    const line = zone.exactDrags.capture(point), view = Number(zone.dataset.view);
    if (exact.wasm && !(view > 0)) throw new Error('missing wasm view id for the zone');
    const dataTransfer = new DataTransfer();
    dataTransfer.setData('text/plain', 'drag text');
    const send = kind => zone.dispatchEvent(new DragEvent(kind, { ...point, dataTransfer, bubbles: true }));
    send('dragenter');
    await turn();
    const duringExit = { connected: zone.isConnected, exiting: zone.hasAttribute('data-exiting'), log: find('log').textContent };
    const animations = zone.getAnimations();
    for (const animation of animations) animation.finish();
    await Promise.all(animations.map(animation => animation.finished));
    const removed = !zone.isConnected;
    send('dragleave');
    if (exact.wasm) {
      const len = exact.wasm.exact_dispatch(view, 56, exact.writeIn(`${line}\n[]`), exact.now());
      if (len) exact.send(len);
    }
    return { duringExit, removed, afterRemoval: find('log').textContent };
  }
  if (mode === 'refused-release' || mode === 'next-drop') {
    const first = drag('text');
    first.move('z1');
    let prevented;
    const done = first.drop('refusing', event => { prevented = event.defaultPrevented; });
    const next = drag('text', { shiftKey: true });
    next.move('z1');
    const outer = () => read().filter(row => row[0] === 'z1' && row[1] !== 'dragover').map(row => [row[1], row[6]]);
    if (mode === 'next-drop') {
      await next.drop('z1');
      await done;
      return outer();
    }
    const before = outer();
    await done;
    const whileOver = highlight();
    next.leave();
    return { prevented, before, whileOver, after: outer(), settled: ends() };
  }
  if (mode === 'mutations') {
    const results = [];
    for (const { mutation, event, payload, moves, target, cancel } of cases) {
      find('reset').click();
      // Recreated observers install their drag bindings when the warm glue's promise resolves.
      if (!find('inner-observer').exactDrags) await turn();
      const setting = find('mutation');
      setting.value = `${mutation}:${event}`;
      setting.dispatchEvent(new Event('input', { bubbles: true }));
      const held = drag(payload);
      for (const id of moves) held.move(id);
      if (cancel) held.leave();
      else await held.drop(target);
      const shell = find('observer-shell');
      const mutated = mutation === 'unmount' ? shell.hasAttribute('data-exiting') : find('mutable').disabled === (mutation === 'disable');
      results.push({ mutated, records: read() });
      if (shell.hasAttribute('data-exiting')) {
        const animations = shell.getAnimations();
        for (const animation of animations) animation.finish();
        await Promise.all(animations.map(animation => animation.finished));
        await turn();
      }
    }
    return results;
  }

  const results = [];
  for (const { payload, moves, target } of cases) {
    find('reset').click();
    const gate = Promise.withResolvers();
    const first = drag(payload, { readFile: payload === 'delayed' || payload === 'pending' ? () => gate.promise : undefined });
    for (const id of moves) first.move(id);
    const done = first.drop(target);
    const atRelease = read().length;
    let next;
    if (payload === 'pending') {
      next = drag('text', { shiftKey: true });
      next.move(target);
    }
    const whilePending = read().length;
    gate.resolve(null);
    await done;
    if (next) next.leave();
    results.push({ atRelease, whilePending, records: read() });
  }
  return results;
}

function violations({ payload, taker }, { atRelease, whilePending, records }) {
  const errors = [], open = new Set(), drops = [];
  for (const [index, [node, kind, , , , , shift, , , , effect, files, text, url]] of records.entries()) {
    const visit = `${shift}:${node}`;
    if (kind === 'dragenter') {
      if (open.has(visit)) errors.push(`repeated enter at ${visit}`);
      open.add(visit);
    } else if (!open.has(visit)) errors.push(`${kind} outside a visit at ${visit}`);
    else if (kind !== 'dragover') open.delete(visit);
    if (kind === 'drop') {
      drops.push(node);
      if (shift !== 'false' || effect !== 'copy' || url || (payload === 'text'
        ? files || text !== 'drag text'
        : !/^doc:\/\d+\/drag\.txt$/.test(files) || text)) errors.push(`bad drop payload at ${visit}`);
    } else if (files || text || url) errors.push(`payload on ${kind} at ${visit}`);
    if (taker && kind === 'dragleave' && shift === 'false' && node !== taker && index >= atRelease) {
      errors.push(`${node} still entered after release on ${taker}`);
    }
  }
  if (open.size) errors.push(`unclosed visits ${[...open]}`);
  const expected = taker && payload !== 'failed' ? [taker] : [];
  if (String(drops) !== String(expected)) errors.push(`drops [${drops}], expected [${expected}]`);
  if (payload === 'pending' && taker) {
    const entered = records.slice(atRelease, whilePending).filter(row => row[1] === 'dragenter').map(row => row[0]);
    const ancestors = Array.from({ length: Number(taker.slice(1)) - 1 }, (_, i) => `z${i + 1}`).reverse();
    if (String(entered) !== String(ancestors)) errors.push(`new enters during file read [${entered}], expected [${ancestors}]`);
  }
  return errors;
}

function mutationViolations({ mutated, records }) {
  const errors = [], open = new Set();
  let drops = 0;
  if (!mutated) errors.push('the handler did not mutate its target');
  for (const [node, kind, , , , , , , , , , files] of records) {
    if (kind === 'drop') drops++;
    if (kind !== 'drop' && files) errors.push(`files on ${node} ${kind}`);
    if (node === 'persistent') continue; // It declares only drop.
    if (kind === 'dragenter') {
      if (open.has(node)) errors.push(`repeated enter at ${node}`);
      open.add(node);
    } else if (!open.has(node)) errors.push(`${kind} outside a visit at ${node}`);
    else if (kind !== 'dragover') open.delete(node);
  }
  if (open.size) errors.push(`unclosed visits ${[...open]}`);
  if (drops > 1) errors.push(`${drops} drops`);
  return errors;
}

for (const [engine, checkEngine] of Object.entries(engines).filter(([engine]) => engine !== 'chrome')) for (const runtime of ['js', 'wasm']) {
  const check = runtime === 'wasm' && !wasmDist ? need('fixture', 'name a wasm web build with EXACT_WEB_DIST') : checkEngine;
  check(`${engine} ${runtime}: the outer highlight clears on an inner-only drop`, async () => {
    expect(await withPage(engine, runtime, page => page.evaluate(exercise, { mode: 'example' }))).toEqual(['over', 'idle', ['inner-only']]);
  }, 30000);

  check(`${engine} ${runtime}: the taker claims the drop before an ancestor's leave disables it`, async () => {
    expect(await withPage(engine, runtime, page => page.evaluate(exercise, { mode: 'disable-taker' }))).toEqual({
      textPrevented: true, textEnds: ['mutable drop', 'disabler dragleave'],
      filePrevented: true, reads: [false], fileAtRelease: ['disabler dragleave'],
      fileEnds: ['disabler dragleave', 'mutable drop'],
    });
  }, 30000);

  check(`${engine} ${runtime}: an exiting subtree hears its owed leaves and no new enters`, async () => {
    expect(await withPage(engine, runtime, page => page.evaluate(exercise, { mode: 'unmount-observers' }))).toEqual({
      ends: ['inner-observer dragleave', 'outer-observer dragleave', 'persistent drop'], afterExit: [], animatingOut: true, label: 'new',
    });
  }, 30000);

  check(`${engine} ${runtime}: a retiring taker ends its visit before its file arrives`, async () => {
    const ends = ['outer-observer dragleave', 'inner-observer dragleave'];
    expect(await withPage(engine, runtime, page => page.evaluate(exercise, { mode: 'retire-taker' }))).toEqual({
      whileExiting: { connected: true, ends }, beforeRead: { connected: false, settled: false, ends }, afterProbe: ends, afterRead: ends,
    });
  }, 30000);

  check(`${engine} ${runtime}: a zone retiring in dragenter hears its leave before removal`, async () => {
    expect(await withPage(engine, runtime, async page => {
      await page.evaluate(() => document.querySelector('[data-testid="isolate-retirement"]').click());
      await page.waitForFunction(() => (exact.wasm || exact.presenceLive)
        && document.querySelector('[data-testid="self-retiring"]')?.exactDrags?.kinds.size === 2, null, { timeout: 10000 });
      return page.evaluate(exercise, { mode: 'retire-hover' });
    })).toEqual({
      duringExit: { connected: true, exiting: true, log: 'enter leave' }, removed: true, afterRemoval: 'enter leave',
    });
  }, 30000);

  check(`${engine} ${runtime}: a refused drop leaves the old visit before the next enters`, async () => {
    expect(await withPage(engine, runtime, page => page.evaluate(exercise, { mode: 'refused-release' }))).toEqual({
      prevented: false, before: [['dragenter', 'false']], whileOver: 'over',
      after: [['dragenter', 'false'], ['dragleave', 'false'], ['dragenter', 'true'], ['dragleave', 'true']],
      settled: ['refusing dragleave', 'z1 dragleave', 'z1 dragleave'],
    });
  }, 30000);

  check(`${engine} ${runtime}: a newer drop delivers its enter before the refused release settles`, async () => {
    expect(await withPage(engine, runtime, page => page.evaluate(exercise, { mode: 'next-drop' }))).toEqual([
      ['dragenter', 'false'], ['dragenter', 'true'], ['drop', 'true'], ['dragleave', 'false'],
    ]);
  }, 30000);

  check(`${engine} ${runtime}: standalone and outside releases keep their records and settlement`, async () => {
    const baseline = await withPage(engine, runtime, page => page.evaluate(exercise, { mode: 'baseline' }));
    const { zone, outside } = baseline;
    const record = (kind, point, effect = 'none', text = '') => [
      'standalone', kind, String(point.clientX - zone.clientX + 4), String(point.clientY - zone.clientY + 4),
      String(point.clientX), String(point.clientY), 'false', 'false', 'true', 'false', effect, '', text, '',
    ];
    expect(baseline.records).toEqual([
      record('dragenter', zone), record('dragover', zone, 'copy'), record('drop', zone, 'copy', 'drag text'),
      record('dragenter', zone), record('dragover', zone, 'copy'), record('dragleave', outside),
    ]);
    expect(await withPage(engine, runtime, page => page.evaluate(exercise, { mode: 'pending' }))).toEqual([['true'], ['true', 'false']]);
  }, 30000);

  const cases = trials(seed);
  check(`${engine} ${runtime}: ${cases.length} generated drags pair each enter with one end (seed ${seed})`, async () => {
    const results = await withPage(engine, runtime, page => page.evaluate(exercise, { mode: 'generated', cases }));
    const errors = cases.flatMap((trial, i) => violations(trial, results[i]).map(error => `${i} ${JSON.stringify(trial)}: ${error}`));
    expect(errors.slice(0, 12), `${errors.length} violations`).toEqual([]);
  }, 30000);

  const mutations = mutationTrials(seed);
  check(`${engine} ${runtime}: ${mutations.length} generated drags pair visits across handler mutations (seed ${seed})`, async () => {
    const results = await withPage(engine, runtime, page => page.evaluate(exercise, { mode: 'mutations', cases: mutations }));
    const errors = mutations.flatMap((trial, i) => mutationViolations(results[i]).map(error => `${i} ${JSON.stringify(trial)}: ${error}`));
    expect(errors.slice(0, 12), `${errors.length} violations`).toEqual([]);
  }, 30000);
}
