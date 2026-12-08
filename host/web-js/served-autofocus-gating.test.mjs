// Build-time gating of boot-autofocus and early-focus bookkeeping on rendered plans without autofocus, plus pre-boot
// multi-visit edit snapshot finalization and selection restoration on plain rendered pages (build.mjs, capture.js,
// page-checkpoint.js; LLP 1048.001 D5).
import { expect } from 'bun:test';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { need } from '../../scripts/coverage.mjs';
import { chromium, suiteBrowser } from '../../scripts/agent-launch.mjs';
import { renderedPages } from './rendered-pages.mjs';

const chromeTest = need('chrome', chromium().unavailable);

const evaluate = async (cdp, expression) => {
  const { result, exceptionDetails } = await cdp.send('Runtime.evaluate', {
    expression,
    awaitPromise: true,
    returnByValue: true,
  });
  if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
  return result.value;
};

const booted = `new Promise(ok => {
  const step = () => globalThis.exact?.ready === true ? ok() : setTimeout(step, 5);
  step();
})`;

chromeTest('rendered builds gate autofocus bookkeeping and preserve pre-boot edit snapshots and selections', async () => {
  const browser = await suiteBrowser();
  try {
    const focusOnly = `routes nav
  home "/" render=build
component Root
  state focused = 0
  action onFocus
    focused = focused + 1
  view
    column
      input id="box" focus=onFocus aria-label="Box"
      text \`plain \${focused}\` testId="focused"
`;
    const plain = `routes nav
  home "/" render=build
component Root
  state draft = ""
  state norm = ""
  state choice = "Init"
  state log = ""
  action typed(v: string)
    draft = v
    log = \`\${log}in:\${v};\`
  action save
    log = \`\${log}[\${draft}]save;\`
  action clear
    draft = ""
    log = \`\${log}clr;\`
  action clean(v: string)
    norm = "CLEAN"
    log = \`\${log}cl:\${v};\`
  action commit(v: string)
    log = \`\${log}cm:\${v};\`
  action onPickIn(v: string)
    choice = "Z"
    log = \`\${log}pi:\${v};\`
  action onPickCh(v: string)
    log = \`\${log}pc:\${v};\`
  view
    column
      input id="box" value=draft input=typed aria-label="Box" testId="box"
      button press=save testId="save"
        text "Save"
      button press=clear testId="clear"
        text "Clear"
      input id="norm" value=norm input=clean change=commit aria-label="Norm" testId="norm"
      select id="pick" value=choice input=onPickIn change=onPickCh aria-label="Pick" testId="pick"
        option "Init"
        option "A"
        option "B"
        option "Z"
      text log testId="log"
`;
    for (const [kind, src, wantEarly] of [['focus-only', focusOnly, true], ['plain', plain, false]]) {
      await renderedPages(src, async (_, _html, dist) => {
        const focus = readFileSync(resolve(dist, '.gen/focus.js'), 'utf8');
        expect(focus).toContain('BOOT_AUTOFOCUS = false');
        expect(focus).toContain(`EARLY_FOCUS = ${wantEarly}`);
        const cp = readFileSync(resolve(dist, '.gen/page-checkpoint.js'), 'utf8');
        expect(cp).toContain('BOOT_AUTOFOCUS = false');
        expect(cp).toContain(`EARLY_FOCUS = ${wantEarly}`);
        const entry = JSON.parse(readFileSync(resolve(dist, 'routes.json'), 'utf8')).files['app.js'];
        let hold = null, release;
        const server = Bun.serve({
          hostname: '127.0.0.1',
          port: 0,
          async fetch(req) {
            const path = new URL(req.url).pathname.slice(1);
            const page = resolve(dist, path, 'index.html');
            if (path === entry) await hold;
            return new Response(Bun.file(existsSync(page) ? page : resolve(dist, path)));
          },
        });
        const openHeld = async () => {
          hold = new Promise(done => { release = done; });
          const page = await browser.newPage({ viewport: { width: 1000, height: 800 } });
          const cdp = await page.context().newCDPSession(page);
          await page.goto(server.url.href);
          return { page, cdp };
        };
        try {
          if (kind === 'focus-only') {
            const { cdp } = await openHeld();
            await evaluate(cdp, `document.getElementById('box').focus()`);
            release();
            await evaluate(cdp, booted);
            expect(await evaluate(cdp, `[document.querySelector('[data-testid="focused"]').textContent, document.activeElement.id]`))
              .toEqual(['plain 1', 'box']);
            return;
          }
          // Multi-visit edits before boot restore each edit's own snapshot on plain rendered pages (save, clear, normalize).
          {
            const { page, cdp } = await openHeld();
            await page.getByTestId('box').click();
            await page.keyboard.type('a');
            await page.getByTestId('save').click();
            await page.getByTestId('box').click();
            await page.keyboard.type('b');
            release();
            await evaluate(cdp, booted);
            expect(await evaluate(cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('box').value]`))
              .toEqual(['in:a;[a]save;in:ab;', 'ab']);
          }
          {
            const { page, cdp } = await openHeld();
            await page.getByTestId('box').click();
            await page.keyboard.type('a');
            await page.getByTestId('clear').click();
            await page.getByTestId('box').click();
            await page.keyboard.type('b');
            release();
            await evaluate(cdp, booted);
            expect(await evaluate(cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('box').value]`))
              .toEqual(['in:a;clr;in:ab;', 'ab']);
          }
          {
            const { page, cdp } = await openHeld();
            await page.getByTestId('norm').click();
            await page.keyboard.type('a');
            await page.evaluate(() => {
              const n = document.getElementById('norm');
              n.blur();
              n.focus();
            });
            await page.keyboard.type('b');
            release();
            await evaluate(cdp, booted);
            expect(await evaluate(cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('norm').value]`))
              .toEqual(['cl:a;cm:CLEAN;cl:ab;', 'CLEAN']);
          }
          // Two pre-boot selectOption calls finalize the first `change` snapshot before the second call mutates the
          // select, so an `input` handler normalizing to `Z` delivers `Z` (not `B`) to the first `change` handler.
          {
            const { page, cdp } = await openHeld();
            await page.getByTestId('pick').selectOption('A');
            await page.getByTestId('pick').selectOption('B');
            release();
            await evaluate(cdp, booted);
            expect(await evaluate(cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('pick').value]`))
              .toEqual(['pi:A;pc:Z;pi:B;pc:Z;', 'Z']);
          }
          // Synchronous double-dispatch on a select in one script turn also finalizes each edit at the end of its
          // dispatch, including when a target listener stops `change` propagation.
          for (const stop of [null, 'stopPropagation', 'stopImmediatePropagation']) {
            const { page, cdp } = await openHeld();
            await page.evaluate(stop => {
              const s = document.getElementById('pick');
              if (stop) s.addEventListener('change', e => { if (!globalThis.exact?.ready) e[stop](); });
              for (const v of ['A', 'B']) {
                s.value = v;
                s.dispatchEvent(new Event('input', { bubbles: true }));
                s.dispatchEvent(new Event('change', { bubbles: true }));
              }
            }, stop);
            release();
            await evaluate(cdp, booted);
            expect([stop, await evaluate(cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('pick').value]`)]).toEqual([stop, ['pi:A;pc:Z;pi:B;pc:Z;', 'Z']]);
          }
          // Typing `abc`, blurring, refocusing and selecting all before boot restores `[0, 3]` when the control still
          // holds the captured text, and leaves the normalized text's selection untouched when `input` rewrote it.
          {
            const { page, cdp } = await openHeld();
            await page.getByTestId('box').click();
            await page.keyboard.type('abc');
            await page.evaluate(() => {
              const b = document.getElementById('box');
              b.blur();
              b.focus();
              b.setSelectionRange(0, 3);
            });
            release();
            await evaluate(cdp, booted);
            expect(await evaluate(cdp, `(() => {
              const b = document.getElementById('box');
              return [b.value, b.selectionStart, b.selectionEnd, document.activeElement === b];
            })()`)).toEqual(['abc', 0, 3, true]);
          }
          {
            const { page, cdp } = await openHeld();
            await page.getByTestId('norm').click();
            await page.keyboard.type('abc');
            await page.evaluate(() => {
              const n = document.getElementById('norm');
              n.blur();
              n.focus();
              n.setSelectionRange(0, 3);
            });
            release();
            await evaluate(cdp, booted);
            expect(await evaluate(cdp, `(() => {
              const n = document.getElementById('norm');
              return [document.querySelector('[data-testid="log"]').textContent, n.value, n.selectionStart, n.selectionEnd];
            })()`)).toEqual(['cl:abc;cm:CLEAN;', 'CLEAN', 5, 5]);
          }
        } finally { server.stop(true); }
      });
    }
  } finally { await browser.close(); }
}, 120000);
