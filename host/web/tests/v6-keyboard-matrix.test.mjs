// @ref LLP 1123 D17, V6 — web keyboard matrix qualification across Chromium, WebKit,
// and Firefox for both layout variants (document-scroll and inner-scroller between bars)
// across `resizes-visual`, `resizes-content` (native layout shrink and visual-viewport-only
// shrink via `fitVisualViewport`), and `overlays-content` (meta and VirtualKeyboard API).
import { test, expect } from 'bun:test';
import { suiteBrowser } from '../../../scripts/agent-launch.mjs';
import { drivable } from '../../../scripts/coverage.mjs';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(fileURLToPath(new URL('../../..', import.meta.url)));
const ENGINES = ['chromium', 'webkit', 'firefox'];
const VIEWPORT = { width: 390, height: 800 };
const KEYS = 300;
const COMPOSER_H = 52;
const TAB_BAR_H = 48;

function v6Contract({ policy, documentScroll }) {
  const widget = policy ? ` interactive-widget="${policy}"` : '';
  if (documentScroll) {
    return [
      'shape Viewport',
      '  keyboardHeight: number',
      '  height: number',
      'component App',
      '  resource viewport = exactViewport() as shape Viewport',
      '  state draft = ""',
      '  action edit(v: string)',
      '    draft = v',
      '  view',
      `    main${widget} width="100%" height="100%" display="flex" flex-direction="column"`,
      `      scroll document=true flex=1 min-height=0 scroll-padding-bottom="calc(var(--exact-keyboard-inset-bottom, 0px) + ${COMPOSER_H + TAB_BAR_H}px)" testId="scroller"`,
      '        column height=560 testId="lead"',
      '          text `${viewport.height}:${viewport.keyboardHeight}` testId="readout"',
      '          column testId="env-probe" padding-bottom="env(keyboard-inset-height, 0px)" padding-top="env(keyboard-inset-top, 0px)"',
      '        input value=draft input=edit height=40 aria-label="Message" testId="field"',
      '        column height=520 testId="trail"',
      `      row position="fixed" left=0 right=0 bottom="var(--exact-keyboard-inset-bottom, 0px)" height=${COMPOSER_H} testId="composer"`,
      '        text "Composer"',
      `      row role="tablist" position="fixed" left=0 right=0 bottom=0 height=${TAB_BAR_H} testId="bar"`,
      '        button role="tab" aria-selected=true',
      '          text "Home"',
      '',
    ].join('\n');
  }
  return [
    'routes nav',
    '  tab home "/"',
    '  tab saved "/saved"',
    '',
    'shape Viewport',
    '  keyboardHeight: number',
    '  height: number',
    'component App',
    '  resource viewport = exactViewport() as shape Viewport',
    '  state draft = ""',
    '  action edit(v: string)',
    '    draft = v',
    '  action pick(name: string)',
    '    nav = select(nav, name)',
    '  view',
    `    main navigationKey=\`\${top(nav).id}\` navigationBack="back"${widget} width="100%" height="100%" display="flex" flex-direction="column"`,
    '      column testId="panels" flex=1 min-height=0 position="relative"',
    '        for t in nav.tabs key=t.name',
    '          column role="tabpanel" id=`panel-${t.name}` position="absolute" inset=0',
    '            for e in t.stack key=e.id',
    '              column navigationKey=`${e.id}` position="absolute" inset=0',
    `                scroll width="100%" height="100%" scroll-padding-bottom="calc(var(--exact-keyboard-inset-bottom, 0px) + ${COMPOSER_H + TAB_BAR_H}px)" testId=\`scroller-\${e.name}\``,
    '                  if e.name == "home"',
    '                    column height=560 testId="lead"',
    '                      text `${viewport.height}:${viewport.keyboardHeight}` testId="readout"',
    '                      column testId="env-probe" padding-bottom="env(keyboard-inset-height, 0px)" padding-top="env(keyboard-inset-top, 0px)"',
    '                    input value=draft input=edit height=40 aria-label="Message" testId="field"',
    '                    column height=520 testId="trail"',
    `      row position="fixed" left=0 right=0 bottom="var(--exact-keyboard-inset-bottom, 0px)" height=${COMPOSER_H} testId="composer"`,
    '        text "Composer"',
    `      row role="tablist" testId="bar" position="sticky" bottom=0 height=${TAB_BAR_H}`,
    '        for t in nav.tabs key=t.name',
    '          button role="tab" aria-controls=`panel-${t.name}` aria-selected=(nav.tab == t.name) press=pick(t.name)',
    '            text t.name',
    '',
  ].join('\n');
}

async function runAcrossEngines(contract, drive, { engines = ENGINES, init } = {}) {
  const dir = mkdtempSync(resolve(tmpdir(), 'exact-v6-keyboard-'));
  let server;
  try {
    writeFileSync(resolve(dir, 'app.json'), JSON.stringify({
      name: 'V6 Keyboard Matrix',
      app: { id: 'com.example.v6keyboard', name: 'V6 Keyboard Matrix' },
      host: { web: {} },
    }));
    writeFileSync(resolve(dir, 'app.contract'), contract);
    const dist = resolve(dir, 'dist');
    const build = spawnSync(process.execPath, ['host/web-js/build.mjs', 'v6-keyboard', '--out', dist, '--render', 'js'], {
      cwd: ROOT, encoding: 'utf8', env: { ...process.env, EXACT_APP_DIR: dir },
    });
    expect(build.status, build.stderr + build.stdout).toBe(0);
    server = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch(req) {
        const path = new URL(req.url).pathname;
        if (['/navigation.js', '/grant-admission.js'].includes(path)) {
          return new Response(Bun.file(resolve(dist, '.gen', path.slice(1))));
        }
        return new Response(Bun.file(resolve(dist, path === '/' ? 'index.html' : path.slice(1))));
      },
    });
    const failures = [];
    for (const engine of await drivable(engines)) {
      let browser;
      try {
        browser = await suiteBrowser(engine);
        const page = await browser.newPage({ viewport: VIEWPORT });
        if (init) await page.addInitScript(init);
        await page.goto(`http://127.0.0.1:${server.port}/?agent`);
        await page.waitForFunction(() => typeof globalThis.exact?.agentSettled === 'function');
        const viewportRes = () => page.evaluate(async () => (await exact.agentSettled({ op: 'state' })).resources.viewport);
        const until = async (holds, what) => {
          let v;
          for (let i = 0; i < 160; i++) {
            v = await viewportRes();
            if (holds(v)) return v;
            await Bun.sleep(25);
          }
          throw new Error(`${what}: viewport resource stayed ${JSON.stringify(v)}`);
        };
        await drive({ engine, page, viewportRes, until });
      } catch (error) {
        failures.push(`${engine}: ${error.stack}`);
      } finally {
        await browser?.close();
      }
    }
    if (failures.length) throw new Error(failures.join('\n'));
  } finally {
    server?.stop(true);
    rmSync(dir, { recursive: true, force: true });
  }
}

const snapshotPage = (page, documentScroll) => page.evaluate((docScroll) => {
  const root = document.getElementById('exact-root');
  const composer = document.querySelector('[data-testid="composer"]');
  const bar = document.querySelector('[data-testid="bar"]');
  const field = document.querySelector('[data-testid="field"]');
  const scroller = docScroll
    ? document.scrollingElement
    : document.querySelector('[data-testid="scroller-home"]');
  const envProbe = document.querySelector('[data-testid="env-probe"]');
  const kbCss = getComputedStyle(document.documentElement).getPropertyValue('--exact-keyboard-inset-bottom').trim();
  return {
    meta: document.querySelector('meta[name="viewport"]')?.content ?? '',
    scrollDocument: document.documentElement.hasAttribute('data-scrolldocument'),
    layoutHeight: document.documentElement.clientHeight,
    visualHeight: visualViewport.height,
    visualOffsetTop: visualViewport.offsetTop,
    rootInlineHeight: root.style.height,
    rootBottom: root.getBoundingClientRect().bottom,
    aboveKeys: root.hasAttribute('data-exact-above-keys'),
    kbCss,
    composerBottom: parseFloat(getComputedStyle(composer).bottom) || 0,
    composerTop: composer.getBoundingClientRect().top,
    composerRectBottom: composer.getBoundingClientRect().bottom,
    barBoxes: bar.getClientRects().length,
    barTop: bar.getBoundingClientRect().top,
    barBottom: bar.getBoundingClientRect().bottom,
    fieldTop: field.getBoundingClientRect().top,
    fieldBottom: field.getBoundingClientRect().bottom,
    scrollPaddingBottom: parseFloat(getComputedStyle(docScroll ? document.documentElement : scroller).scrollPaddingBottom) || 0,
    maxScroll: scroller.scrollHeight - scroller.clientHeight,
    scrollHeight: scroller.scrollHeight,
    envPaddingBottom: parseFloat(getComputedStyle(envProbe).paddingBottom) || 0,
    envPaddingTop: parseFloat(getComputedStyle(envProbe).paddingTop) || 0,
  };
}, documentScroll);

const initVisualKeys = () => {
  if (navigator.virtualKeyboard) Object.defineProperty(navigator, 'virtualKeyboard', { configurable: true, value: undefined });
  const read = Object.getOwnPropertyDescriptor(VisualViewport.prototype, 'height').get;
  Object.defineProperty(VisualViewport.prototype, 'height', {
    configurable: true,
    get() { return read.call(this) - (window.__v6Keys ?? 0); },
  });
  window.__setKeys = async (h) => {
    window.__v6Keys = h;
    visualViewport.dispatchEvent(new Event('resize'));
    await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
  };
};

test('V6 matrix: resizes-visual keeps layout viewport, shrinks visual viewport, and leaves fitVisualViewport off across engines and scroll variants', async () => {
  for (const documentScroll of [false, true]) {
    await runAcrossEngines(v6Contract({ policy: 'resizes-visual', documentScroll }), async ({ engine, page, until }) => {
      await page.evaluate(() => document.querySelector('[data-testid="field"]').focus({ preventScroll: true }));
      await page.evaluate(h => window.__setKeys(h), KEYS);
      const vp = await until(v => v.keyboardHeight === KEYS, 'resizes-visual keyboardHeight');
      const snap = await snapshotPage(page, documentScroll);
      expect(snap.meta).toContain('interactive-widget=resizes-visual');
      expect(snap.scrollDocument).toBe(documentScroll);
      expect(vp.height).toBe(VIEWPORT.height);
      expect(vp.keyboardHeight).toBe(KEYS);
      expect(snap.layoutHeight).toBe(VIEWPORT.height);
      expect(snap.visualHeight).toBe(VIEWPORT.height - KEYS);
      expect(snap.aboveKeys).toBe(false);
      expect(snap.rootInlineHeight).toBe('');
      expect(snap.composerBottom).toBe(0);
      expect(snap.barBoxes).toBe(1);
      // Composer and tab bar remain at the layout foot (behind the keys) under resizes-visual
      expect(snap.composerRectBottom).toBe(VIEWPORT.height);
      expect(snap.barBottom).toBe(VIEWPORT.height);
      // Scroller has trailing range to bring the field clear of keys + composer + tab bar
      expect(snap.maxScroll).toBeGreaterThanOrEqual(KEYS + COMPOSER_H + TAB_BAR_H - 120);
      expect(snap.scrollPaddingBottom).toBe(COMPOSER_H + TAB_BAR_H);
      expect(snap.envPaddingBottom).toBe(0);
      expect(snap.envPaddingTop).toBe(0);
      // Chromium defines env(keyboard-inset-height) as 0px; WebKit and Firefox leave it unavailable
      if (engine === 'chromium') expect(snap.kbCss).toBe('0px');
      else expect(snap.kbCss).toBe('');
    }, { init: initVisualKeys });
  }
}, 180000);

test('V6 matrix: resizes-content with native layout shrink keeps composer and tab bar above keys with no fitVisualViewport mark', async () => {
  for (const documentScroll of [false, true]) {
    await runAcrossEngines(v6Contract({ policy: 'resizes-content', documentScroll }), async ({ page, until }) => {
      await page.evaluate(() => document.querySelector('[data-testid="field"]').focus({ preventScroll: true }));
      await page.setViewportSize({ width: VIEWPORT.width, height: VIEWPORT.height - KEYS });
      const vp = await until(v => v.height === VIEWPORT.height - KEYS, 'native resizes-content height');
      const snap = await snapshotPage(page, documentScroll);
      expect(snap.meta).toContain('interactive-widget=resizes-content');
      expect(snap.scrollDocument).toBe(documentScroll);
      expect(vp.height).toBe(VIEWPORT.height - KEYS);
      expect(vp.keyboardHeight).toBe(0);
      expect(snap.layoutHeight).toBe(VIEWPORT.height - KEYS);
      expect(snap.visualHeight).toBe(VIEWPORT.height - KEYS);
      // Native layout resize leaves nothing below the root so Safari's above-keys mark stays off
      expect(snap.aboveKeys).toBe(false);
      expect(snap.barBoxes).toBe(1);
      expect(snap.composerRectBottom).toBeLessThanOrEqual(VIEWPORT.height - KEYS);
      expect(snap.barBottom).toBeLessThanOrEqual(VIEWPORT.height - KEYS);
      // Scroll the focused field with scroll-padding-bottom and verify it lands above composer and tab bar
      const revealed = await page.evaluate((docScroll) => {
        const field = document.querySelector('[data-testid="field"]');
        const composer = document.querySelector('[data-testid="composer"]');
        const bar = document.querySelector('[data-testid="bar"]');
        field.scrollIntoView({ block: 'nearest', behavior: 'instant' });
        const f = field.getBoundingClientRect();
        return {
          fieldTop: f.top,
          fieldBottom: f.bottom,
          composerTop: composer.getBoundingClientRect().top,
          barTop: bar.getBoundingClientRect().top,
          scrollerScrollTop: (docScroll ? document.scrollingElement : document.querySelector('[data-testid="scroller-home"]')).scrollTop,
        };
      }, documentScroll);
      expect(revealed.scrollerScrollTop).toBeGreaterThan(0);
      expect(revealed.fieldTop).toBeGreaterThanOrEqual(0);
      expect(revealed.fieldBottom).toBeLessThanOrEqual(Math.min(revealed.composerTop, revealed.barTop) + 1);
    }, { init: initVisualKeys });
  }
}, 180000);

test('V6 matrix: resizes-content with visual-viewport-only shrink engages fitVisualViewport only on inner-scroller variant and leaves document-scroll unfitted', async () => {
  for (const documentScroll of [false, true]) {
    await runAcrossEngines(v6Contract({ policy: 'resizes-content', documentScroll }), async ({ page, until }) => {
      await page.evaluate(() => document.querySelector('[data-testid="field"]').focus({ preventScroll: true }));
      await page.evaluate(h => window.__setKeys(h), KEYS);
      const vp = await until(v => v.keyboardHeight === KEYS, 'visual-only resizes-content keyboardHeight');
      const snap = await snapshotPage(page, documentScroll);
      expect(vp.height).toBe(VIEWPORT.height);
      expect(vp.keyboardHeight).toBe(KEYS);
      expect(snap.layoutHeight).toBe(VIEWPORT.height);
      expect(snap.visualHeight).toBe(VIEWPORT.height - KEYS);
      if (documentScroll) {
        // LLP 1123 D17: fitVisualViewport never fits a document-scrolling page
        expect(snap.aboveKeys).toBe(false);
        expect(snap.rootInlineHeight).toBe('');
        expect(snap.barBoxes).toBe(1);
      } else {
        // Inner-scroller variant: Safari < 27.3 workaround shrinks root, hides bottom tab bar, reveals focused field
        expect(snap.aboveKeys).toBe(true);
        expect(snap.rootBottom).toBe(VIEWPORT.height - KEYS);
        expect(snap.barBoxes).toBe(0);
        expect(snap.fieldTop).toBeGreaterThanOrEqual(0);
        expect(snap.fieldBottom).toBeLessThanOrEqual(snap.rootBottom);
      }
    }, { init: initVisualKeys });
  }
}, 180000);

test('V6 matrix: overlays-content via meta and via VirtualKeyboard overlaysContent keeps viewports full, clears fitVisualViewport, and lifts composer by keyboard inset', async () => {
  // Meta overlays-content across all 3 engines
  await runAcrossEngines(v6Contract({ policy: 'overlays-content', documentScroll: false }), async ({ page, viewportRes }) => {
    const snap = await snapshotPage(page, false);
    const vp = await viewportRes();
    expect(snap.meta).toContain('interactive-widget=overlays-content');
    expect(vp.height).toBe(VIEWPORT.height);
    expect(vp.keyboardHeight).toBe(0);
    expect(snap.aboveKeys).toBe(false);
    expect(snap.rootInlineHeight).toBe('');
    expect(snap.barBoxes).toBe(1);
  });

  // Chromium VirtualKeyboard overlaysContent = true overriding resizes-content meta (V6 Row 8)
  await runAcrossEngines(v6Contract({ policy: 'resizes-content', documentScroll: false }), async ({ page, until }) => {
    // At boot under resizes-content (before overlaysContent is enabled), root has an inline fitted height
    expect(await page.evaluate(() => document.getElementById('exact-root').style.height)).toBe(`${VIEWPORT.height}px`);
    await page.evaluate((keys) => {
      window.__vkOverlays = true;
      window.__vkHeight = keys;
      // Stand in for Chromium's env(keyboard-inset-height) while overlaysContent is true on desktop Playwright
      document.documentElement.style.setProperty('--exact-keyboard-inset-bottom', `${keys}px`);
      navigator.virtualKeyboard.dispatchEvent(new Event('geometrychange'));
    }, KEYS);
    const vp = await until(v => v.keyboardHeight === KEYS, 'VirtualKeyboard overlaysContent keyboardHeight');
    const snap = await snapshotPage(page, false);
    expect(vp.height).toBe(VIEWPORT.height);
    expect(vp.keyboardHeight).toBe(KEYS);
    expect(snap.layoutHeight).toBe(VIEWPORT.height);
    expect(snap.visualHeight).toBe(VIEWPORT.height);
    // geometrychange cleared fitVisualViewport's inline height and kept data-exact-above-keys off
    expect(snap.rootInlineHeight).toBe('');
    expect(snap.aboveKeys).toBe(false);
    expect(snap.composerBottom).toBe(KEYS);
    expect(snap.composerRectBottom).toBe(VIEWPORT.height - KEYS);
    expect(snap.barBoxes).toBe(1);
    expect(snap.barBottom).toBe(VIEWPORT.height);
    expect(snap.scrollPaddingBottom).toBe(KEYS + COMPOSER_H + TAB_BAR_H);
  }, {
    engines: ['chromium'],
    init: () => {
      if (navigator.virtualKeyboard) {
        Object.defineProperty(navigator.virtualKeyboard, 'overlaysContent', {
          configurable: true,
          get() { return !!window.__vkOverlays; },
          set(v) { window.__vkOverlays = !!v; },
        });
        Object.defineProperty(navigator.virtualKeyboard, 'boundingRect', {
          configurable: true,
          get() {
            const h = window.__vkHeight ?? 0;
            return new DOMRect(0, innerHeight - h, innerWidth, h);
          },
        });
      }
    },
  });
}, 180000);

test('fitVisualViewport reveals focused editors inside shadow trees, same-origin iframes, and tall contenteditable carets across engines', async () => {
  const dir = mkdtempSync(resolve(tmpdir(), 'exact-fit-reveal-'));
  let server;
  try {
    server = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch(req) {
        const path = new URL(req.url).pathname;
        if (path === '/agent-parameters.js') {
          return new Response(Bun.file(resolve(ROOT, 'host/web/agent-parameters.js')), { headers: { 'content-type': 'text/javascript' } });
        }
        if (path === '/environment.js' || /^\/[\w-]+\.js$/.test(path)) {
          return new Response(Bun.file(resolve(ROOT, 'host/web/navigation' + path)), { headers: { 'content-type': 'text/javascript' } });
        }
        if (path === '/frame.html') {
          return new Response('<!doctype html><html><body style="margin:0"><input id="inner-field" style="width:100%;height:32px"></body></html>', { headers: { 'content-type': 'text/html' } });
        }
        return new Response(`<!doctype html>
          <html><body style="margin:0;height:100vh;overflow:hidden">
            <div id="exact-root" style="height:100%;display:flex;flex-direction:column;overflow:hidden">
              <div id="scroller" style="flex:1;min-height:0;overflow-y:auto">
                <div style="height:560px"></div>
                <div id="shadow-host"></div>
                <div style="height:120px"></div>
                <iframe id="frame-host" src="/frame.html" style="width:100%;height:44px;border:0"></iframe>
                <div style="height:120px"></div>
                <div id="tall-editor" contenteditable="true" style="height:700px;padding:8px;box-sizing:border-box;display:flex;flex-direction:column;justify-content:space-between">
                  <div id="top-line">Top line</div>
                  <div id="bottom-line">Bottom caret line</div>
                </div>
                <div style="height:200px"></div>
              </div>
            </div>
            <script type="module">
              import { fitVisualViewport } from '/environment.js';
              const shadow = document.getElementById('shadow-host').attachShadow({ mode: 'open' });
              shadow.innerHTML = '<input id="shadow-field" style="height:36px;width:200px">';
              window.__fit = (keys) => new Promise(resolve => {
                window.__keys = keys;
                fitVisualViewport(document.getElementById('exact-root'), true);
                requestAnimationFrame(() => requestAnimationFrame(resolve));
              });
              window.__ready = true;
            </script>
          </body></html>`, { headers: { 'content-type': 'text/html' } });
      },
    });
    const failures = [];
    for (const engine of await drivable(ENGINES)) {
      let browser;
      try {
        browser = await suiteBrowser(engine);
        const page = await browser.newPage({ viewport: VIEWPORT });
        await page.addInitScript(() => {
          if (navigator.virtualKeyboard) Object.defineProperty(navigator, 'virtualKeyboard', { configurable: true, value: undefined });
          const read = Object.getOwnPropertyDescriptor(VisualViewport.prototype, 'height').get;
          Object.defineProperty(VisualViewport.prototype, 'height', {
            configurable: true,
            get() { return read.call(this) - (window.__keys ?? 0); },
          });
        });
        await page.goto(server.url.href);
        await page.waitForFunction(() => window.__ready === true && document.getElementById('frame-host').contentDocument?.getElementById('inner-field') != null);

        // 1. Focused input inside an open shadow root
        const shadowRes = await page.evaluate(async (keys) => {
          const scroller = document.getElementById('scroller');
          const root = document.getElementById('exact-root');
          scroller.scrollTop = 0;
          await window.__fit(0);
          const input = document.getElementById('shadow-host').shadowRoot.getElementById('shadow-field');
          input.focus({ preventScroll: true });
          await window.__fit(keys);
          const box = input.getBoundingClientRect(), rb = root.getBoundingClientRect();
          return { top: box.top, bottom: box.bottom, rootTop: rb.top, rootBottom: rb.bottom };
        }, KEYS);
        expect(shadowRes.top).toBeGreaterThanOrEqual(shadowRes.rootTop);
        expect(shadowRes.bottom).toBeLessThanOrEqual(shadowRes.rootBottom);

        // 2. Focused input inside a same-origin iframe
        const frameRes = await page.evaluate(async (keys) => {
          const scroller = document.getElementById('scroller');
          const root = document.getElementById('exact-root');
          scroller.scrollTop = 0;
          await window.__fit(0);
          const frame = document.getElementById('frame-host');
          frame.contentDocument.getElementById('inner-field').focus({ preventScroll: true });
          await window.__fit(keys);
          const box = frame.getBoundingClientRect(), rb = root.getBoundingClientRect();
          return { top: box.top, bottom: box.bottom, rootTop: rb.top, rootBottom: rb.bottom };
        }, KEYS);
        expect(frameRes.top).toBeGreaterThanOrEqual(frameRes.rootTop);
        expect(frameRes.bottom).toBeLessThanOrEqual(frameRes.rootBottom);

        // 3. Caret near the bottom of a contenteditable region taller than the fitted root
        const caretRes = await page.evaluate(async (keys) => {
          const scroller = document.getElementById('scroller');
          const root = document.getElementById('exact-root');
          const editor = document.getElementById('tall-editor');
          const bottomLine = document.getElementById('bottom-line');
          await window.__fit(0);
          // Scroll so the tall editor is partially visible near its top while its bottom caret lies below the fitted root
          scroller.scrollTop = editor.offsetTop;
          editor.focus({ preventScroll: true });
          const range = document.createRange();
          range.setStart(bottomLine.firstChild, bottomLine.firstChild.length);
          range.collapse(true);
          const sel = document.getSelection();
          sel.removeAllRanges();
          sel.addRange(range);
          await window.__fit(keys);
          const lineBox = bottomLine.getBoundingClientRect(), rb = root.getBoundingClientRect();
          return { lineTop: lineBox.top, lineBottom: lineBox.bottom, rootTop: rb.top, rootBottom: rb.bottom };
        }, KEYS);
        expect(caretRes.lineTop).toBeGreaterThanOrEqual(caretRes.rootTop);
        expect(caretRes.lineBottom).toBeLessThanOrEqual(caretRes.rootBottom);
      } catch (error) {
        failures.push(`${engine}: ${error.stack}`);
      } finally {
        await browser?.close();
      }
    }
    if (failures.length) throw new Error(failures.join('\n'));
  } finally {
    server?.stop(true);
    rmSync(dir, { recursive: true, force: true });
  }
}, 180000);
