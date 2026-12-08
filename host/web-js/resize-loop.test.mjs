// #2785: a resize action can mount another observed box before paint.
import { afterAll, expect } from 'bun:test';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { extname, resolve } from 'node:path';
import { webCompiler } from './module.mjs';
import { suiteBrowser } from '../../scripts/agent-launch.mjs';
import { engineTests } from '../../scripts/coverage.mjs';

const ROOT = resolve(import.meta.dir, '../..');
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.wasm': 'application/wasm' };
const ENGINES = ['chromium', 'firefox', 'webkit'];
const engineTest = await engineTests(ENGINES);
const RESIZE_GLUE_SRC = readFileSync(resolve(ROOT, 'host/web/resize-glue.js'), 'utf8');
const UNDELIVERED = 'resize: ResizeObserver loop completed with undelivered notifications';

const APP = [
  'component Repro',
  '  state shown = false',
  '  state expanded = false',
  '  state nested = false',
  '  state outerCalls = 0',
  '  state firstOuterHeight = 0',
  '  state outerHeight = 0',
  '  state inner = 0',
  '  state sibling = 0',
  '  state extra = 0',
  '  state nestedExtra = 0',
  '  action outerSized(w: number, h: number)',
  '    outerCalls = outerCalls + 1',
  '    if firstOuterHeight == 0',
  '      firstOuterHeight = h',
  '    outerHeight = h',
  '    shown = true',
  '  action innerSized(w: number, h: number)',
  '    inner = w',
  '  action siblingSized(w: number, h: number)',
  '    sibling = w',
  '  action extraSized(w: number, h: number)',
  '    extra = w',
  '    nested = true',
  '  action nestedExtraSized(w: number, h: number)',
  '    nestedExtra = w',
  '  action expand',
  '    expanded = true',
  '  view',
  '    column',
  '      column resize=outerSized testId="outer" padding=8',
  '        text "Outer"',
  '        button "Expand" testId="expand" press=expand',
  '        if shown',
  '          column resize=innerSized testId="inner"',
  '            text `inner ${inner}` testId="inner-text"',
  '        if expanded',
  '          column resize=extraSized testId="extra"',
  '            text `extra ${extra}` testId="extra-text"',
  '            if nested',
  '              column resize=nestedExtraSized testId="nested-extra"',
  '                text `nested ${nestedExtra}` testId="nested-text"',
  '      if shown',
  '        column resize=siblingSized testId="sibling"',
  '          text `sibling ${sibling}` testId="sibling-text"',
  '',
].join('\n');

const INTERSECT_APP = [
  'component Repro',
  '  state parentW = 100',
  '  state spacer = 300',
  '  state seenW = 0',
  '  state events: string[] = []',
  '  action parentSized(w: number, h: number)',
  '    seenW = w',
  '    if w == 200',
  '      spacer = 300',
  '    if w == 250',
  '      spacer = 0',
  '    if w == 300',
  '      spacer = 0',
  '  action childSeen(e: IntersectionObserverEntry)',
  '    events = events.concat([`${e.isIntersecting}:${e.intersectionRatio}`])',
  '  action revertEnter',
  '    parentW = 200',
  '    spacer = 0',
  '  action keepShifted',
  '    parentW = 250',
  '    spacer = 55',
  '  action revertLeave',
  '    parentW = 300',
  '    spacer = 300',
  '  view',
  '    column',
  '      button "Revert enter" testId="revert-enter" press=revertEnter',
  '      button "Keep shifted" testId="keep-shifted" press=keepShifted',
  '      button "Revert leave" testId="revert-leave" press=revertLeave',
  '      box width=400 height=100 overflow="hidden"',
  '        box width=parentW height=20 resize=parentSized testId="parent"',
  '        box width=10 height=spacer',
  '        box width=50 height=50 intersect=childSeen testId="child"',
  '',
].join('\n');

let builtPromise = null;
let dir = null;
let servers = [];

function serveDist(dist) {
  const srv = Bun.serve({
    port: 0,
    hostname: '127.0.0.1',
    async fetch(req) {
      let path = new URL(req.url).pathname;
      if (path.endsWith('/')) path += 'index.html';
      const file = Bun.file(resolve(dist, '.' + path));
      if (!(await file.exists())) return new Response('', { status: 404 });
      return new Response(file, { headers: { 'content-type': TYPES[extname(path)] ?? 'application/octet-stream', 'cache-control': 'no-store' } });
    },
  });
  servers.push(srv);
  return srv.url.href;
}

async function buildApp(name, source) {
  const appDir = resolve(dir, name);
  const outDir = resolve(appDir, 'dist');
  mkdirSync(appDir, { recursive: true });
  writeFileSync(resolve(appDir, 'app.json'), JSON.stringify({ name, app: { id: `test.${name}`, name }, host: { web: {} } }));
  writeFileSync(resolve(appDir, 'app.contract'), source);
  const build = Bun.spawn([process.execPath, 'host/web-js/build.mjs', name, '--out', outDir], {
    cwd: ROOT, env: { ...process.env, EXACT_APP_DIR: appDir }, stdout: 'pipe', stderr: 'pipe',
  });
  const [status, stdout, stderr] = await Promise.all([build.exited, new Response(build.stdout).text(), new Response(build.stderr).text()]);
  expect({ name, status, error: status ? stdout + stderr : '' }).toEqual({ name, status: 0, error: '' });
  return outDir;
}

function ensureFixture() {
  return builtPromise ??= (async () => {
    if (webCompiler().cmd === 'cargo') throw new Error('build the compiler first: cargo build -p exact-web-js');
    mkdirSync(resolve(ROOT, 'target'), { recursive: true });
    dir = mkdtempSync(resolve(ROOT, 'target/resize-loop-test-'));
    const [loopDist, intersectDist] = await Promise.all([
      buildApp('resizeloop', APP),
      buildApp('resizeintersect', INTERSECT_APP),
    ]);
    return { loopUrl: serveDist(loopDist), intersectUrl: serveDist(intersectDist) };
  })();
}

afterAll(() => {
  for (const srv of servers) srv.stop(true);
  servers = [];
  if (dir) rmSync(dir, { recursive: true, force: true });
});

for (const engine of ENGINES) {
  engineTest[engine](`resize actions settle nested mounts without a browser error (${engine})`, async () => {
    const { loopUrl, intersectUrl } = await ensureFixture();
    const browser = await suiteBrowser(engine);
    try {
      const agentPage = await browser.newPage({ viewport: { width: 640, height: 480 } });
      const agentPageErrors = [];
      agentPage.on('pageerror', err => agentPageErrors.push(String(err)));
      await agentPage.addInitScript(() => {
        globalThis.resizeErrors = [];
        addEventListener('error', event => globalThis.resizeErrors.push(event.message), true);
      });
      await agentPage.goto(`${loopUrl}?agent=1`);
      await agentPage.waitForFunction(() => typeof globalThis.exact?.agentSettled === 'function');

      const bootSettled = await agentPage.evaluate(() => globalThis.exact.agentSettled({ op: 'clock', settle: true }));
      const bootState = await agentPage.evaluate(() => globalThis.exact.agentSettled({ op: 'state' }));
      expect(bootSettled).toMatchObject({ settled: true });
      expect(bootState.slots.shown).toBe(true);
      expect(bootState.slots.inner).toBeGreaterThan(100);
      expect(bootState.slots.sibling).toBeGreaterThan(100);
      expect(bootState.slots.outerCalls).toBeGreaterThanOrEqual(2);
      expect(bootState.slots.outerHeight).toBeGreaterThan(bootState.slots.firstOuterHeight);
      await agentPage.click('[data-testid="expand"]');
      const afterExpand = await agentPage.evaluate(() => globalThis.exact.agentSettled({ op: 'clock', settle: true }));
      const expandedState = await agentPage.evaluate(() => globalThis.exact.agentSettled({ op: 'state' }));
      expect(afterExpand).toMatchObject({ settled: true });
      expect(expandedState.slots.extra).toBeGreaterThan(100);
      expect(expandedState.slots.nestedExtra).toBeGreaterThan(100);
      expect(expandedState.slots.outerHeight).toBeGreaterThan(bootState.slots.outerHeight);

      const { lines } = await agentPage.evaluate(() => globalThis.exact.agentSettled({ op: 'logs' }));
      const loopLines = lines.filter(line => line.endsWith(UNDELIVERED));
      expect(loopLines.length).toBeGreaterThan(0);

      const afterDrag = await agentPage.evaluate(async () => {
        const outer = document.querySelector('[data-testid="outer"]');
        for (let frame = 0; frame < 8; frame++) {
          await new Promise(resolve => requestAnimationFrame(resolve));
          outer.style.width = `${620.25 - frame * 10}px`;
        }
        await globalThis.exact.agentSettled({ op: 'clock', settle: true });
        return {
          calls: (await globalThis.exact.agentSettled({ op: 'state' })).slots.outerCalls,
          lines: (await globalThis.exact.agentSettled({ op: 'logs' })).lines,
        };
      });
      expect(afterDrag.calls).toBeGreaterThan(expandedState.slots.outerCalls + 1);
      expect(afterDrag.lines.filter(line => line.endsWith(UNDELIVERED))).toEqual(loopLines);
      expect(agentPageErrors).toEqual([]);
      expect(await agentPage.evaluate(() => globalThis.resizeErrors)).toEqual([]);
      await agentPage.close();

      const page = await browser.newPage({ viewport: { width: 640, height: 480 } });
      const pageErrors = [];
      page.on('pageerror', err => pageErrors.push(String(err)));
      await page.goto(loopUrl);
      await page.waitForFunction(() => {
        const inner = document.querySelector('[data-testid="inner-text"]')?.textContent ?? '';
        const sibling = document.querySelector('[data-testid="sibling-text"]')?.textContent ?? '';
        return /^inner [1-9]/.test(inner) && /^sibling [1-9]/.test(sibling);
      });
      await page.click('[data-testid="expand"]');
      await page.waitForFunction(() => {
        const extra = document.querySelector('[data-testid="extra-text"]')?.textContent ?? '';
        const nested = document.querySelector('[data-testid="nested-text"]')?.textContent ?? '';
        return /^extra [1-9]/.test(extra) && /^nested [1-9]/.test(nested);
      });
      expect(pageErrors).toEqual([]);
      await page.close();

      // The browser samples intersections after resize actions change layout.
      const coordPage = await browser.newPage({ viewport: { width: 640, height: 480 } });
      const coordPageErrors = [];
      coordPage.on('pageerror', err => coordPageErrors.push(String(err)));
      await coordPage.goto(`${intersectUrl}?agent=1`);
      await coordPage.waitForFunction(() => typeof globalThis.exact?.agentSettled === 'function');

      const coordBoot = await coordPage.evaluate(() => globalThis.exact.agentSettled({ op: 'clock', settle: true }));
      const coordBootState = await coordPage.evaluate(() => globalThis.exact.agentSettled({ op: 'state' }));
      expect(coordBoot).toMatchObject({ settled: true });
      expect(coordBootState.slots.seenW).toBe(100);
      expect(coordBootState.slots.events).toEqual(['false:0']);

      await coordPage.click('[data-testid="revert-enter"]');
      const afterRevertEnter = await coordPage.evaluate(() => globalThis.exact.agentSettled({ op: 'clock', settle: true }));
      const revertEnterState = await coordPage.evaluate(() => globalThis.exact.agentSettled({ op: 'state' }));
      expect(afterRevertEnter).toMatchObject({ settled: true });
      expect(revertEnterState.slots.seenW).toBe(200);
      expect(revertEnterState.slots.events).toEqual(['false:0']);

      await coordPage.click('[data-testid="keep-shifted"]');
      const afterKeepShifted = await coordPage.evaluate(() => globalThis.exact.agentSettled({ op: 'clock', settle: true }));
      const keepShiftedState = await coordPage.evaluate(() => globalThis.exact.agentSettled({ op: 'state' }));
      expect(afterKeepShifted).toMatchObject({ settled: true });
      expect(keepShiftedState.slots.seenW).toBe(250);
      expect(keepShiftedState.slots.events).toEqual(['false:0', 'true:1']);

      await coordPage.click('[data-testid="revert-leave"]');
      const afterRevertLeave = await coordPage.evaluate(() => globalThis.exact.agentSettled({ op: 'clock', settle: true }));
      const revertLeaveState = await coordPage.evaluate(() => globalThis.exact.agentSettled({ op: 'state' }));
      expect(afterRevertLeave).toMatchObject({ settled: true });
      expect(revertLeaveState.slots.seenW).toBe(300);
      expect(revertLeaveState.slots.events).toEqual(['false:0', 'true:1']);

      expect(coordPageErrors).toEqual([]);
      await coordPage.close();
    } finally {
      await browser.close();
    }
  }, 120_000);

  engineTest[engine](`a resize action writes layout before the next observer reads it (${engine})`, async () => {
    const browser = await suiteBrowser(engine);
    try {
      // Another observer reads what the action wrote in the same rendering step.
      // The change it makes to the original target reaches Exact on the recheck.
      const multiPage = await browser.newPage({ viewport: { width: 640, height: 480 } });
      await multiPage.setContent('<div id="parent" style="width:100px"><div id="child" style="width:100%;height:20px"><div id="dependent"></div></div></div>');
      const multi = await multiPage.evaluate(async source => {
        const url = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }));
        const { observeResize } = await import(url);
        URL.revokeObjectURL(url);
        const parent = document.getElementById('parent');
        const child = document.getElementById('child');
        const dependent = document.getElementById('dependent');
        const glueWidths = [];
        const rawWidths = [];
        let dependentWidth, resolveRecheck;
        const rechecked = new Promise(resolve => { resolveRecheck = resolve; });
        const stop = observeResize(child, r => {
          glueWidths.push(r.width);
          dependent.style.width = `${r.width / 2}px`;
          if (r.width === 200) resolveRecheck();
        }, console.log);
        const rawChild = new ResizeObserver(entries => {
          for (const entry of entries) rawWidths.push(entry.contentRect.width);
        });
        rawChild.observe(child);
        const rawParent = new ResizeObserver(() => {
          rawParent.disconnect();
          dependentWidth = dependent.getBoundingClientRect().width;
          parent.style.width = '200px';
        });
        rawParent.observe(parent);
        await rechecked;
        stop();
        rawChild.disconnect();
        return { dependentWidth, glueWidths, rawWidths };
      }, RESIZE_GLUE_SRC);
      expect(multi.dependentWidth).toBe(50);
      expect(multi.rawWidths).toEqual([100, 200]);
      expect(multi.glueWidths).toEqual([100, 200]);
    } finally {
      await browser.close();
    }
  }, 30_000);

  engineTest[engine](`an unrelated observer's loop error still reaches the page (${engine})`, async () => {
    const { loopUrl } = await ensureFixture();
    const browser = await suiteBrowser(engine);
    try {
      const page = await browser.newPage();
      await page.goto(loopUrl);
      await page.waitForFunction(() => /^sibling [1-9]/.test(document.querySelector('[data-testid="sibling-text"]')?.textContent));
      const result = await page.evaluate(async source => {
        const url = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }));
        const { observeResize } = await import(url);
        URL.revokeObjectURL(url);
        const exactBox = document.createElement('div'), rawBox = document.createElement('div');
        exactBox.style.width = rawBox.style.width = '100px';
        document.body.append(exactBox, rawBox);
        const heard = [], journal = [], widths = [];
        addEventListener('error', event => heard.push(event.message), true);
        const stop = observeResize(exactBox, r => widths.push(r.width), line => journal.push(line));
        const raw = new ResizeObserver(([entry]) => {
          if (entry.contentRect.width === 100) rawBox.style.width = '200px';
        });
        raw.observe(rawBox);
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        raw.disconnect();
        stop();
        return { heard, journal, widths };
      }, RESIZE_GLUE_SRC);
      expect(result).toEqual({
        heard: ['ResizeObserver loop completed with undelivered notifications.'],
        journal: [],
        widths: [100],
      });
    } finally {
      await browser.close();
    }
  }, 30_000);
}
