// LLP 1017.003 §Refused (2026-12-05, expo/exact#2786): `foldAccents(text)` on the web JS target.
// The shared table matches across `budget.js` (Bun) and a compiled bundle rendered in Chromium.
import { test, expect } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { runtimeHarness } from '../web/tests/js-runtime-harness.mjs';
import { webCompilerFrom } from './module.mjs';
import { serveBuildTree } from '../web/serve.mjs';
import { chromium, suiteBrowser } from '../../scripts/agent-launch.mjs';
import { need } from '../../scripts/coverage.mjs';

const { dir: runtimeDir } = runtimeHarness();

const chromeTest = need('chrome', chromium().unavailable);
const browserBuildTest = need(
  'fixture',
  webCompilerFrom() ? null : 'build the compiler first: cargo build -p exact-web-js',
  { test: chromeTest },
);

const MAX_STRING = 67108864;

// Every code point is from Unicode 13 or earlier (Unicode 1.1 / 2.0).
const TABLE = [
  ['precomposed', '\u00e9', 'e'],
  ['decomposed', 'e\u0301', 'e'],
  ['cale', 'CAL\u00c9', 'CALE'],
  ['viet', 'Vi\u1ec7t', 'Viet'],
  ['greek', '\u03ac', '\u03b1'],
  ['cyrillic', '\u0451', '\u0435'],
  ['eszett', '\u00df', '\u00df'],
  ['oslash', '\u00f8', '\u00f8'],
  ['lstroke', '\u0142', '\u0142'],
  ['ae', '\u00e6', '\u00e6'],
  ['dotlessi', '\u0131', '\u0131'],
  ['ligature', '\ufb01', '\ufb01'],
  ['hangul', '\ud55c', '\ud55c'],
  ['hangulMark', '\ud55c\u0301', '\ud55c'],
  ['arabic', '\u0645\u064e\u0631\u0652\u062d\u064e\u0628\u064b\u0627', '\u0645\u0631\u062d\u0628\u0627'],
  // Reclassified from Mn to Mc in Unicode 14.0 (U+1734) and 16.0 (U+1171E); both are preserved.
  ['hanunooPamudpod', 'a\u1734', 'a\u1734'],
  ['ahomMedialRa', 'a\u{1171e}', 'a\u{1171e}'],
  ['empty', '', ''],
  ['ascii', 'Calendar 2026 plain ASCII stays shared', 'Calendar 2026 plain ASCII stays shared'],
];

test('budget.js x_foldAccents matches the table, lone surrogates, and MAX_STRING bound', async () => {
  const budget = await import(resolve(runtimeDir, 'budget.js'));
  const { x_foldAccents, x_toLowerCase } = budget;

  // Step 1's case.
  const folded = x_foldAccents(x_toLowerCase('CAL\u00c9', 1), 2);
  expect(folded).toBe('cale');
  expect('calendar'.includes(folded)).toBe(true);

  for (const [label, input, want] of TABLE) {
    expect(x_foldAccents(input, 4), label).toBe(want);
  }

  // ASCII returns the exact same string value.
  const ascii = 'Calendar 2026 plain ASCII stays shared';
  expect(x_foldAccents(ascii, 4)).toBe(ascii);

  // Lone surrogates become U+FFFD before mark removal so stripping a mark between a lone
  // high and lone low surrogate never synthesizes an astral pair.
  expect(x_foldAccents('\ud800', 4)).toBe('\ufffd');
  expect(x_foldAccents('\udc00', 4)).toBe('\ufffd');
  expect(x_foldAccents('\ud800\u00e9', 4)).toBe('\ufffde');
  expect(x_foldAccents('\ud55c\ud800\u0301', 4)).toBe('\ud55c\ufffd');
  expect(x_foldAccents('\ud800\u0301\udc00', 4)).toBe('\ufffd\ufffd');
  expect(x_foldAccents(`\ud800${'\u0315'.repeat(40)}\udc00`, 4)).toBe('\ufffd\ufffd');
  expect(x_foldAccents(budget.x_slice('😀', 0, 1, 0, 4), 4)).toBe('\ufffd');

  // Canonical reordering across Mn starters (reordering barriers) vs Mn non-starters,
  // both on the fast path and on long mark runs (32+ marks).
  expect(x_foldAccents('\u302e\u034f\u1b44', 5)).toBe('\u302e\u1b44');
  expect(x_foldAccents('\u302e\u0301\u1b44', 5)).toBe('\u1b44\u302e');
  expect(x_foldAccents(`${'\u302e'.repeat(40)}\u034f${'\u1b44'.repeat(40)}`, 5)).toBe(
    `${'\u302e'.repeat(40)}${'\u1b44'.repeat(40)}`,
  );
  expect(x_foldAccents(`${'\u302e'.repeat(40)}${'\u0301'.repeat(40)}${'\u1b44'.repeat(40)}`, 5)).toBe(
    `${'\u1b44'.repeat(40)}${'\u302e'.repeat(40)}`,
  );
  expect(x_foldAccents(`\u{1d160}${'\u1b44'.repeat(40)}`, 5)).toBe(
    `\u{1d158}${'\u1b44'.repeat(40)}\u{1d165}\u{1d16e}`,
  );
  // Reclassified Mn -> Mc marks stay preserved on both fast and long-mark paths (with ccc reordering for U+1734).
  expect(x_foldAccents(`a${'\u{1171e}'.repeat(40)}`, 5)).toBe(`a${'\u{1171e}'.repeat(40)}`);
  expect(x_foldAccents('\u302e\u{1171e}\u1b44', 5)).toBe('\u302e\u{1171e}\u1b44');
  expect(x_foldAccents('\u302e\u1734', 5)).toBe('\u1734\u302e');
  expect(x_foldAccents(`${'\u302e'.repeat(40)}${'\u1734'.repeat(40)}`, 5)).toBe(
    `${'\u1734'.repeat(40)}${'\u302e'.repeat(40)}`,
  );

  // Long non-starter runs avoid ICU's O(n^2) canonical-reordering blowup (both Mn and Mc):
  // verify deterministically that `foldLong` only passes individual scalars and 2-scalar probes to `normalize`.
  const normLong = String.prototype.normalize;
  let maxLongNormLen = 0;
  String.prototype.normalize = function (form) {
    if (this.length > maxLongNormLen) maxLongNormLen = this.length;
    return normLong.call(this, form);
  };
  try {
    expect(x_foldAccents('\u0315'.repeat(16384) + '\u0300'.repeat(16384), 6)).toBe('');
    expect(x_foldAccents('\u302e'.repeat(16384) + '\u1b44'.repeat(16384), 7)).toBe(
      '\u1b44'.repeat(16384) + '\u302e'.repeat(16384),
    );
    expect(maxLongNormLen).toBeGreaterThan(0);
    expect(maxLongNormLen).toBeLessThanOrEqual(4);
  } finally {
    String.prototype.normalize = normLong;
  }

  // The long-mark path, which 32 removed marks ahead of a run force, orders mixed runs as the engine's NFD does.
  const pool = [
    'a', '\u00e9', '\u1f82', '\u0344', '\u0f73', '\u{1d160}', '\u09cb', '\u0300', '\u0315', '\u0316', '\u0334',
    '\u0345', '\u034f', '\u0941', '\u302e', '\u1b44', '\u{1d165}', '\u{1d16e}', '\u{16ff0}', '\u1734', '\u1100',
    '\u1161', '\u11a8', '\u3099',
  ];
  let seed = 1;
  const next = n => (seed = seed * 48271 % 2147483647) % n;
  for (let i = 0; i < 5000; i++) {
    const run = '\u0301'.repeat(32) + Array.from({ length: next(12) }, () => pool[next(pool.length)]).join('');
    expect(x_foldAccents(run, 8), JSON.stringify(run)).toBe(run.normalize('NFD').replace(/(?!\u1734)\p{Mn}/gu, ''));
  }

  // Surrogate-separated mark at the 65,536-unit chunk boundary: preflight and whole-string fold
  // agree on U+FFFD U+FFFD (6 UTF-8 bytes) whether inside one chunk or split across chunks.
  const sameChunkOver = 'a'.repeat(65533) + '\ud800\u0301\udc00' + 'a'.repeat(MAX_STRING - 65538);
  const splitChunkOver = 'a'.repeat(65534) + '\ud800\u0301' + '\udc00' + 'a'.repeat(MAX_STRING - 65539);
  expect(() => x_foldAccents(sameChunkOver, 98)).toThrow('Trap(StringTooLong { pc: 98 })');
  expect(() => x_foldAccents(splitChunkOver, 99)).toThrow('Trap(StringTooLong { pc: 99 })');
  const sameChunkExact = 'a'.repeat(65533) + '\ud800\u0301\udc00' + 'a'.repeat(MAX_STRING - 65539);
  const exactRes = x_foldAccents(sameChunkExact, 100);
  expect(budget.utf8(exactRes)).toBe(MAX_STRING);
  expect(exactRes.slice(65533, 65535)).toBe('\ufffd\ufffd');

  // Exact MAX_STRING bytes (67,108,864) and one byte past (67,108,865):
  // both ASCII and expanding U+09CB (3 UTF-8 bytes -> U+09C7 U+09BE, 6 bytes).
  const maxAscii = 'a'.repeat(MAX_STRING);
  expect(x_foldAccents(maxAscii, 11)).toBe(maxAscii);
  expect(() => x_foldAccents('a'.repeat(MAX_STRING + 1), 11)).toThrow('Trap(StringTooLong { pc: 11 })');

  const expanding = '\u09cb'.repeat(Math.floor(MAX_STRING / 6));
  const atMax = x_foldAccents(`${expanding}aaaa`, 12);
  expect(budget.utf8(atMax)).toBe(MAX_STRING);

  // Preflight rejects an oversized fold in chunks before normalizing the whole string,
  // both on the long-mark path (U+09CB) and on the fast path (U+1D15E, non-mark).
  const norm = String.prototype.normalize;
  String.prototype.normalize = function (form) {
    if (this.length > 65537) throw new Error('normalize built past its bound');
    return norm.call(this, form);
  };
  try {
    expect(() => x_foldAccents(`${expanding}aaaaa`, 13)).toThrow('Trap(StringTooLong { pc: 13 })');
    const expandingNonMark = '\u{1d15e}'.repeat(Math.floor(MAX_STRING / 8));
    expect(() => x_foldAccents(`${expandingNonMark}a`, 14)).toThrow('Trap(StringTooLong { pc: 14 })');
  } finally {
    String.prototype.normalize = norm;
  }
});

browserBuildTest('compiled foldAccents runs in Chromium across the table and MAX_STRING bound', async () => {
  const root = resolve(import.meta.dir, '../..'), dir = mkdtempSync(resolve(tmpdir(), 'exact-fold-accents-'));
  const dist = resolve(dir, 'dist');
  let browser, server;
  try {
    writeFileSync(resolve(dir, 'app.json'), JSON.stringify({ name: 'FoldAccents', app: { id: 'test.fold', name: 'FoldAccents' }, host: { web: {} } }));
    // Build U+09CB repeated 11,184,810 times (0xAAAAAA, 33,554,430 UTF-8 bytes) by doubling,
    // so `foldAccents(base + "aaaa")` is exactly MAX_STRING (67,108,864 UTF-8 bytes,
    // 22,369,624 UTF-16 units) and `+ "aaaaa"` is one byte past and traps StringTooLong.
    const doublings = [
      '  derive p0 = "\u09cb"',
      ...Array.from({ length: 23 }, (_, i) => `  derive p${i + 1} = p${i} + p${i}`),
      '  derive base = p23 + p21 + p19 + p17 + p15 + p13 + p11 + p9 + p7 + p5 + p3 + p1',
      '  derive m0 = "\u0315"',
      ...Array.from({ length: 14 }, (_, i) => `  derive m${i + 1} = m${i} + m${i}`),
      '  derive n0 = "\u0300"',
      ...Array.from({ length: 14 }, (_, i) => `  derive n${i + 1} = n${i} + n${i}`),
    ];
    writeFileSync(resolve(dir, 'app.contract'), [
      'component App',
      '  state over = false',
      '  state runMarks = false',
      ...doublings,
      '  derive cale = foldAccents("CAL\u00c9".toLowerCase())',
      '  derive hit = "calendar".includes(cale)',
      '  derive lone = foldAccents("😀".slice(0, 1))',
      '  derive barrier = foldAccents("\u302e\u034f\u1b44")',
      '  derive reordered = foldAccents("\u302e\u0301\u1b44")',
      '  derive atMax = foldAccents(base + "aaaa").length',
      ...TABLE.map(([id, input]) => `  derive v_${id} = foldAccents(${JSON.stringify(input)})`),
      '  action trigger',
      '    over = true',
      '  action triggerMarks',
      '    runMarks = true',
      '  view',
      '    column',
      '      button "Trigger" press=trigger testId="trigger"',
      '      button "Marks" press=triggerMarks testId="triggerMarks"',
      '      text `${cale}:${hit}` testId="step1"',
      '      text lone testId="lone"',
      '      text barrier testId="barrier"',
      '      text reordered testId="reordered"',
      '      text `${atMax}` testId="atMax"',
      '      text (runMarks ? `${foldAccents(m14 + n14).length}:ok` : "idle") testId="marks"',
      '      text (over ? foldAccents(base + "aaaaa") : "ready") testId="pastMax"',
      ...TABLE.map(([id]) => `      text v_${id} testId="v_${id}"`),
      '',
    ].join('\n'));
    const built = spawnSync(process.execPath, ['host/web-js/build.mjs', 'fold', '--out', dist, '--render', 'none'], {
      cwd: root, env: { ...process.env, EXACT_APP_DIR: dir }, encoding: 'utf8',
    });
    expect(built.status, built.stdout + built.stderr).toBe(0);
    const emitted = readFileSync(resolve(dist, '.gen/app.js'), 'utf8');
    expect(emitted).toContain('x_foldAccents');

    server = createServer((request, response) => serveBuildTree(dist, request, response));
    await new Promise((ok, fail) => server.once('error', fail).listen(0, '127.0.0.1', ok));
    const url = `http://127.0.0.1:${server.address().port}/`;
    browser = await suiteBrowser();
    const page = await browser.newPage(), errors = [];
    page.on('pageerror', e => errors.push(e.message));
    await page.addInitScript(() => {
      const norm = String.prototype.normalize;
      window.__foldMaxNormLen = 0;
      String.prototype.normalize = function (form) {
        if (this.length > window.__foldMaxNormLen) window.__foldMaxNormLen = this.length;
        return norm.call(this, form);
      };
    });
    await page.goto(url);
    await page.waitForSelector('[data-testid="step1"]');

    const text = id => page.locator(`[data-testid="${id}"]`).textContent();
    expect(await text('step1')).toBe('cale:true');
    expect(await text('lone')).toBe('\ufffd');
    expect(await text('barrier')).toBe('\u302e\u1b44');
    expect(await text('reordered')).toBe('\u1b44\u302e');
    expect(await text('atMax')).toBe('22369624');
    expect(await text('marks')).toBe('idle');
    expect(await text('pastMax')).toBe('ready');
    for (const [id, , want] of TABLE) {
      expect(await text(`v_${id}`), id).toBe(want);
    }
    // Long combining-mark run (`\u0315` x 16384 + `\u0300` x 16384) takes `foldLong` in Chromium
    // rather than passing the 32,768-unit run directly to `String.prototype.normalize`.
    await page.evaluate(() => { window.__foldMaxNormLen = 0; });
    await page.locator('[data-testid="triggerMarks"]').click();
    await page.waitForFunction(() => document.querySelector('[data-testid="marks"]')?.textContent === '0:ok');
    const maxNormLen = await page.evaluate(() => window.__foldMaxNormLen);
    expect(maxNormLen).toBeGreaterThan(0);
    expect(maxNormLen).toBeLessThanOrEqual(4);
    // Triggering the binding one byte past MAX_STRING traps StringTooLong inside `tg` and unsets the row.
    await page.locator('[data-testid="trigger"]').click();
    await page.waitForFunction(() => document.querySelector('[data-testid="pastMax"]')?.textContent === '');
    expect(await text('pastMax')).toBe('');
    expect(errors).toEqual([]);
  } finally {
    if (browser) await browser.close();
    if (server?.listening) {
      server.closeAllConnections();
      await new Promise(ok => server.close(ok));
    }
    rmSync(dir, { recursive: true, force: true });
  }
}, 60_000);
