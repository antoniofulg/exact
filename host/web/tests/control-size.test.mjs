// LLP 1069.011.001 D8, LLP 1104 D3, LLP 1139 D2/D6: `-exact-control-size` on native `select` and
// single-line `input` controls on the web (JS and wasm targets), including coarse-pointer 16 px
// auto-zoom and touch-target floors, multi-select sizing, and zero regression when unsaid.
import { afterAll, beforeAll, expect } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, suiteBrowser } from '../../../scripts/agent-launch.mjs';
import { need } from '../../../scripts/coverage.mjs';
import { webCompiler } from '../../web-js/module.mjs';
import { withLook } from '../look.mjs';
import { serveBuildTree, serveStatic } from '../serve.mjs';

const ROOT = realpathSync(fileURLToPath(new URL('../../..', import.meta.url)));
const WEB = resolve(ROOT, 'host/web');
const { unavailable } = chromium();
const check = need('chrome', unavailable);
const rawWasmDist = resolve(process.env.EXACT_WEB_DIST ?? resolve(WEB, 'dist'));
const wasmDist = existsSync(rawWasmDist) ? realpathSync(rawWasmDist) : rawWasmDist;
const wasmReady = existsSync(join(wasmDist, 'app.wasm')) && existsSync(join(wasmDist, 'exact.json'));
const wasmCheck = need(
  'fixture',
  unavailable ?? (wasmReady ? null : 'build a wasm web dist and name it with EXACT_WEB_DIST'),
);

const CONTRACT_APP = `style Compact
  -exact-control-size = "small"

style Plain
  opacity = 1

style Bare
  appearance = "none"

component App
  state picked = "a"
  state query = "hi"
  state dense = true
  state zero = "0"
  state blank = ""
  state bad = "bogus"
  state neg = "-4px"
  state rev = "revert"
  state kw = "x-small"
  state missingVar = "var(--missing)"
  state calcVar = "calc(10px + var(--missing))"
  state envVal = "env(safe-area-inset-top)"
  state calcNan = "calc(0px / 0)"
  state calcMixedNan = "calc(1rem + 0px / 0)"
  state calcOppInf = "calc(1px / 0 - 1rem / 0)"
  state calcRemNan = "min(24px, calc((max(1rem, 16px) - 16px) / 0))"
  state minNegZero = "min(24px, 1px / -0)"
  state calcNeg = "calc(-10px)"
  state calcSum = "calc(10px + 2px)"
  state pct = "200%"
  state ptVal = "12pt"
  state unitless = "14"
  state textStyle = "-exact-subheadline"
  action pick(v: string)
    picked = v
  action edit(v: string)
    query = v
  action flip
    dense = not dense
  view
    column gap="8px" padding="12px"
      button press=flip testId="flip"
        text "Flip"
      SelectRow(id="sel-small", title="Small", value=picked, size="small", change=pick)
        option "One" value="a"
      SelectRow(id="sel-mini", title="Mini", value=picked, size="mini", change=pick)
        option "One" value="a"
      SelectRow(id="sel-medium", title="Medium", value=picked, size="medium", change=pick)
        option "One" value="a"
      SelectRow(id="sel-large", title="Large", value=picked, size="large", change=pick)
        option "One" value="a"
      SelectRow(id="sel-bound", title="Bound", value=picked, size=(dense ? "small" : "large"), change=pick)
        option "One" value="a"
      select testId="sel-unsaid" value=picked change=pick aria-label="Unsaid select"
        option "One" value="a"
      select testId="sel-unsaid-12" font-size="12px" value=picked change=pick aria-label="Unsaid select 12"
        option "One" value="a"
      select testId="sel-unsaid-pad" padding="10px" value=picked change=pick aria-label="Unsaid pad"
        option "One" value="a"
      select testId="sel-med-pad" -exact-control-size="medium" padding="10px" value=picked change=pick aria-label="Medium pad"
        option "One" value="a"
      select testId="sel-small-pad12" -exact-control-size="small" padding-top="12px" padding-bottom="12px" value=picked change=pick aria-label="Small pad12"
        option "One" value="a"
      select testId="sel-large-pad12" -exact-control-size="large" padding-top="12px" padding-bottom="12px" value=picked change=pick aria-label="Large pad12"
        option "One" value="a"
      select testId="sel-small-bdr4" -exact-control-size="small" border-width="4px" value=picked change=pick aria-label="Small bdr4"
        option "One" value="a"
      select testId="sel-unsaid-maxh" max-height="30px" value=picked change=pick aria-label="Unsaid maxh"
        option "One" value="a"
      select testId="sel-small-maxh" -exact-control-size="small" max-height="30px" value=picked change=pick aria-label="Small maxh"
        option "One" value="a"
      select testId="sel-unsaid-media-h" value=picked change=pick aria-label="Unsaid media h"
        @media (max-width: 1000px)
          height = "30px"
        option "One" value="a"
      select testId="sel-small-media-h" -exact-control-size="small" value=picked change=pick aria-label="Small media h"
        @media (max-width: 1000px)
          height = "30px"
        option "One" value="a"
      select testId="sel-small-h30" -exact-control-size="small" height="30px" value=picked change=pick aria-label="Small h30"
        option "One" value="a"
      select testId="sel-small-12" -exact-control-size="small" font-size="12px" value=picked change=pick aria-label="Small select 12"
        option "One" value="a"
      select testId="sel-media-unset" -exact-control-size="large" value=picked change=pick aria-label="Media unset"
        @media (min-width: 600px)
          -exact-control-size = "unset"
        option "One" value="a"
      select testId="sel-dyn-unset" -exact-control-size=(dense ? "small" : "unset") value=picked change=pick aria-label="Dyn unset"
        option "One" value="a"
      column font-size="24px"
        select testId="sel-unsaid-24" value=picked change=pick aria-label="Unsaid 24"
          option "One" value="a"
        select testId="sel-media-unset-24" -exact-control-size="large" value=picked change=pick aria-label="Media unset 24"
          @media (min-width: 600px)
            -exact-control-size = "unset"
          option "One" value="a"
        select testId="sel-dyn-unset-24" -exact-control-size=(dense ? "small" : "unset") value=picked change=pick aria-label="Dyn unset 24"
          option "One" value="a"
        select multiple=true testId="msel-media-unset-24" -exact-control-size="large" value=picked change=pick aria-label="Multi media unset 24"
          @media (min-width: 600px)
            -exact-control-size = "unset"
          option "One" value="a"
          option "Two" value="b"
        button appearance="auto" testId="btn-unsaid-24"
          text "Unsaid"
        button appearance="auto" testId="btn-media-unset-24" -exact-control-size="small"
          @media (min-width: 600px)
            -exact-control-size = "unset"
          text "Cleared"
      column font-size="12px"
        select testId="sel-coarse-unset-12" -exact-control-size="small" value=picked change=pick aria-label="Coarse unset 12"
          @media (max-width: 500px)
            -exact-control-size = "unset"
          option "One" value="a"
        select testId="sel-unsaid-parent-12" value=picked change=pick aria-label="Unsaid parent 12"
          option "One" value="a"
      select testId="sel-cond-bare" class=(dense ? Compact : Bare) value=picked change=pick aria-label="Cond bare"
        option "One" value="a"
      select multiple=true testId="msel-large" -exact-control-size="large" value=picked change=pick aria-label="Multi large"
        option "One" value="a"
        option "Two" value="b"
      select multiple=true testId="msel-small" -exact-control-size="small" value=picked change=pick aria-label="Multi small"
        option "One" value="a"
        option "Two" value="b"
      select multiple=true testId="msel-unsaid" value=picked change=pick aria-label="Multi unsaid"
        option "One" value="a"
        option "Two" value="b"
      InputRow(id="inp-small", title="Field", value=query, size="small", input=edit)
      InputRow(id="inp-mini", title="Mini field", value=query, size="mini", input=edit)
      InputRow(id="inp-large", title="Large field", value=query, size="large", input=edit)
      input testId="inp-unsaid" value=query input=edit aria-label="Unsaid input"
      input testId="inp-unsized-media-bg" value=query input=edit aria-label="Unsized media bg"
        @media (min-width: 2000px)
          background-color = "#fff"
      input testId="inp-cond" class=(dense ? Compact : Plain) value=query input=edit aria-label="Cond input"
      input testId="inp-authored" -exact-control-size="small" font-size="20px" value=query input=edit aria-label="Authored"
      input testId="inp-small-12" -exact-control-size="small" font-size="12px" value=query input=edit aria-label="Small 12"
      input testId="inp-unsaid-12" font-size="12px" value=query input=edit aria-label="Unsaid 12"
      input testId="inp-dyn-font" -exact-control-size="small" font-size=(dense ? "12px" : "20px") value=query input=edit aria-label="Dynamic font"
      input testId="inp-cond-12" class=(dense ? Compact : Plain) font-size="12px" value=query input=edit aria-label="Cond 12"
      input type="search" testId="search-small" -exact-control-size="small" value=query input=edit aria-label="Search"
      input type="date" testId="date-small" -exact-control-size="small" value="2026-10-11" aria-label="Date"
      input type="date" testId="date-unsaid" value="2026-10-11" aria-label="Date unsaid"
      input type="checkbox" testId="cb-small" -exact-control-size="small" checked=false aria-label="Check small"
      input type="checkbox" testId="cb-mini" -exact-control-size="mini" checked=false aria-label="Check mini"
      input type="checkbox" testId="cb-large" -exact-control-size="large" checked=false aria-label="Check large"
      input type="checkbox" testId="cb-unsaid" checked=false aria-label="Check unsaid"
      input type="checkbox" testId="cb-unsaid-12" font-size="12px" checked=false aria-label="Check unsaid 12"
      input type="radio" name="g" testId="rad-small" -exact-control-size="small" checked=false aria-label="Radio small"
      input type="radio" name="g" testId="rad-unsaid" checked=false aria-label="Radio unsaid"
      column align-items="flex-start" gap="8px"
        input type="color" testId="col-small" -exact-control-size="small" value="#000000" aria-label="Color small"
        input type="color" testId="col-medium" -exact-control-size="medium" value="#000000" aria-label="Color medium"
        input type="color" testId="col-large" -exact-control-size="large" value="#000000" aria-label="Color large"
        input type="color" testId="col-authored" -exact-control-size="small" width="24px" height="24px" value="#000000" aria-label="Color authored"
        input type="color" testId="col-unsaid" value="#000000" aria-label="Color unsaid"
      input type="checkbox" switch testId="sw-small" -exact-control-size="small" checked=false aria-label="Switch small"
      input type="checkbox" switch testId="sw-large" -exact-control-size="large" checked=false aria-label="Switch large"
      input type="checkbox" switch testId="sw-unsaid" checked=false aria-label="Switch unsaid"
      input type="checkbox" switch testId="sw-unsaid-12" font-size="12px" checked=false aria-label="Switch unsaid 12"
      input type="checkbox" switch testId="sw-small-16" -exact-control-size="small" width="16px" height="16px" checked=false aria-label="Switch small 16"
      column width="180px"
        input type="checkbox" switch testId="sw-unsaid-col" checked=false aria-label="Switch unsaid col"
        input type="checkbox" switch testId="sw-small-col" -exact-control-size="small" checked=false aria-label="Switch small col"
      input type="range" testId="rg-small" -exact-control-size="small" value=50 min=0 max=100 aria-label="Range small"
      input type="range" testId="rg-large" -exact-control-size="large" value=50 min=0 max=100 aria-label="Range large"
      input type="range" testId="rg-unsaid" value=50 min=0 max=100 aria-label="Range unsaid"
      input type="range" testId="rg-unsaid-12" font-size="12px" value=50 min=0 max=100 aria-label="Range unsaid 12"
      column font-size="12px"
        input testId="inp-small-inherit" -exact-control-size="small" font-size="inherit" value=query input=edit aria-label="Small inherit input"
        select testId="sel-small-inherit" -exact-control-size="small" font-size="inherit" value=picked change=pick aria-label="Small inherit select"
          option "One" value="a"
        input testId="inp-small-unset" -exact-control-size="small" font-size="unset" value=query input=edit aria-label="Small unset input"
        select testId="sel-small-unset" -exact-control-size="small" font-size="unset" value=picked change=pick aria-label="Small unset select"
          option "One" value="a"
        input testId="inp-dyn-inherit" -exact-control-size="small" font-size=(dense ? "inherit" : "20px") value=query input=edit aria-label="Dyn inherit input"
        input testId="inp-dyn-unset" -exact-control-size="small" font-size=(dense ? "unset" : "20px") value=query input=edit aria-label="Dyn unset input"
        input testId="inp-dyn-zero" -exact-control-size="small" font-size=zero value=query input=edit aria-label="Dyn zero input"
        select testId="sel-dyn-zero" -exact-control-size="small" font-size=zero value=picked change=pick aria-label="Dyn zero select"
          option "One" value="a"
        input testId="inp-dyn-blank" -exact-control-size="small" font-size=blank value=query input=edit aria-label="Dyn blank input"
        input testId="inp-dyn-bad" -exact-control-size="small" font-size=bad value=query input=edit aria-label="Dyn bad input"
        input testId="inp-dyn-neg" -exact-control-size="small" font-size=neg value=query input=edit aria-label="Dyn neg input"
        select testId="sel-dyn-revert" -exact-control-size="small" font-size=rev value=picked change=pick aria-label="Dyn revert select"
          option "One" value="a"
        input testId="inp-dyn-kw" -exact-control-size="small" font-size=kw value=query input=edit aria-label="Dyn kw input"
        input testId="inp-dyn-var" -exact-control-size="small" font-size=missingVar value=query input=edit aria-label="Dyn var input"
        input testId="inp-dyn-calc-var" -exact-control-size="small" font-size=calcVar value=query input=edit aria-label="Dyn calc var input"
        input testId="inp-dyn-env" -exact-control-size="small" font-size=envVal value=query input=edit aria-label="Dyn env input"
        input testId="inp-dyn-calc-nan" -exact-control-size="small" font-size=calcNan value=query input=edit aria-label="Dyn calc nan input"
        input testId="inp-dyn-calc-mixed-nan" -exact-control-size="small" font-size=calcMixedNan value=query input=edit aria-label="Dyn calc mixed nan input"
        input testId="inp-lit-opp-inf" -exact-control-size="small" font-size="calc(1px / 0 - 1rem / 0)" value=query input=edit aria-label="Lit opp inf input"
        input testId="inp-dyn-opp-inf" -exact-control-size="small" font-size=calcOppInf value=query input=edit aria-label="Dyn opp inf input"
        input testId="inp-lit-rem-nan" -exact-control-size="small" font-size="min(24px, calc((max(1rem, 16px) - 16px) / 0))" value=query input=edit aria-label="Lit rem nan input"
        input testId="inp-dyn-rem-nan" -exact-control-size="small" font-size=calcRemNan value=query input=edit aria-label="Dyn rem nan input"
        input testId="inp-dyn-math-toggle" -exact-control-size="small" font-size=(dense ? calcRemNan : "20px") value=query input=edit aria-label="Dyn math toggle"
        input testId="inp-dyn-min-neg-zero" -exact-control-size="small" font-size=minNegZero value=query input=edit aria-label="Dyn min neg zero input"
        input testId="inp-dyn-calc-neg" -exact-control-size="small" font-size=calcNeg value=query input=edit aria-label="Dyn calc neg input"
        input testId="inp-dyn-calc-sum" -exact-control-size="small" font-size=calcSum value=query input=edit aria-label="Dyn calc sum input"
        input testId="inp-dyn-pct" -exact-control-size="small" font-size=pct value=query input=edit aria-label="Dyn pct input"
        input testId="inp-dyn-pt" -exact-control-size="small" font-size=ptVal value=query input=edit aria-label="Dyn pt input"
        input testId="inp-dyn-unitless" -exact-control-size="small" font-size=unitless value=query input=edit aria-label="Dyn unitless input"
        input testId="inp-dyn-text-style" -exact-control-size="small" font-size=textStyle value=query input=edit aria-label="Dyn text style input"
      column font-size="20px"
        input testId="inp-large-inherit" -exact-control-size="small" font-size="inherit" value=query input=edit aria-label="Large inherit input"
      column font-size="14px"
        select testId="sel-inherited" value=picked change=pick aria-label="Inherited select"
          option "One" value="a"
        input testId="inp-inherited" value=query input=edit aria-label="Inherited input"
      list appearance="auto" listStyle="inset-grouped"
        section
          select testId="grp-sel-small" -exact-control-size="small" value=picked change=pick aria-label="Grouped small select"
            option "One" value="a"
          input testId="grp-inp-large" -exact-control-size="large" value=query input=edit aria-label="Grouped large input"
          select testId="grp-sel-authored-20" -exact-control-size="small" font-size="20px" value=picked change=pick aria-label="Grouped authored 20"
            option "One" value="a"
          select testId="grp-sel-authored-12" -exact-control-size="small" font-size="12px" value=picked change=pick aria-label="Grouped authored 12"
            option "One" value="a"
          select testId="grp-sel-unsaid" value=picked change=pick aria-label="Grouped unsaid select"
            option "One" value="a"
          select testId="grp-sel-dyn" -exact-control-size=(dense ? "small" : none) value=picked change=pick aria-label="Grouped dyn select"
            option "One" value="a"

component SelectRow
  props
    id: string
    title: string
    value: string
    size: enum<"mini", "small", "medium", "large">
    change: action
  slot
  parts
    control: control
  view
    row align-items="center" justify-content="space-between" gap="12px"
      text title font-size="0.875rem" font-weight=500 testId=\`\${id}-label\`
      select part="control" testId=id value=value change=change aria-label=title -exact-control-size=size
        children

component InputRow
  props
    id: string
    title: string
    value: string
    size: enum<"mini", "small", "medium", "large">
    input: action
  parts
    control: control
  view
    row align-items="center" gap="12px"
      text title font-size="0.875rem"
      input part="control" testId=id value=value input=input aria-label=title -exact-control-size=size
`;

let tmpDir, jsDist, jsPlan;

beforeAll(() => {
  if (unavailable) return;
  if (webCompiler().cmd === 'cargo') throw new Error('build the compiler first: cargo build -p exact-web-js');
  const targetDir = join(ROOT, 'target');
  mkdirSync(targetDir, { recursive: true });
  tmpDir = realpathSync(mkdtempSync(join(targetDir, 'exact-control-size-')));
  const appDir = join(tmpDir, 'app');
  jsDist = join(tmpDir, 'dist');
  mkdirSync(appDir, { recursive: true });
  // A wasm session accepts only plans built for its baked app identity.
  const appId = wasmReady
    ? JSON.parse(readFileSync(join(wasmDist, 'exact.json'), 'utf8')).app.id
    : 'com.exact.control-size-test';
  writeFileSync(join(appDir, 'app.json'), JSON.stringify({
    name: 'Control Size',
    app: { id: appId, name: 'Control Size' },
    host: { web: {} },
  }));
  writeFileSync(join(appDir, 'app.contract'), CONTRACT_APP);
  const env = { ...process.env, EXACT_APP_DIR: appDir };
  delete env.EXACT_WEB_DIST;
  const build = spawnSync(
    process.execPath,
    ['host/web-js/build.mjs', 'control-size', '--out', jsDist, '--render', 'none'],
    { cwd: ROOT, env, encoding: 'utf8' },
  );
  if (build.status !== 0) throw new Error(`${build.stdout}\n${build.stderr}`);
  jsPlan = join(jsDist, 'app.plan');
}, 120_000);

afterAll(() => {
  if (tmpDir) rmSync(tmpDir, { recursive: true, force: true });
});

async function runTarget(target, fn) {
  const server = createServer((req, res) => {
    if (req.url === '/__plan') {
      res.writeHead(200, { 'content-type': 'application/octet-stream', 'cache-control': 'no-store' });
      res.end(readFileSync(jsPlan));
      return;
    }
    if (target === 'js') serveBuildTree(jsDist, req, res);
    else serveStatic(wasmDist, req, res);
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const browser = await suiteBrowser('chromium');
  const openPage = async (mode = 'fine') => {
    const targetBrowser = mode === 'hybrid'
      ? await suiteBrowser('chromium', {
        args: ['--blink-settings=primaryPointerType=4,availablePointerTypes=6,primaryHoverType=2,availableHoverTypes=3'],
      })
      : browser;
    const context = await targetBrowser.newContext(
      mode === 'coarse'
        ? { viewport: { width: 390, height: 800 }, hasTouch: true, isMobile: true }
        : { viewport: { width: 900, height: 800 } },
    );
    const page = await context.newPage();
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    if (target === 'wasm') {
      await page.waitForFunction(
        () => globalThis.exact?.reload && document.getElementById('exact-root')?.dataset.bootMs != null,
        null,
        { timeout: 15_000 },
      );
      await page.evaluate(async () => {
        await globalThis.exact.ready;
        await globalThis.exact.reload(new Uint8Array(await fetch('/__plan').then((r) => r.arrayBuffer())), true);
      });
    }
    await page.waitForSelector('[data-testid="sel-small"]');
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    return { context, page };
  };
  try {
    await fn(openPage);
  } finally {
    server.closeAllConnections?.();
    server.close();
  }
}

const readMetrics = (page, ids) => page.evaluate((names) => Object.fromEntries(names.map((id) => {
  const el = document.querySelector(`[data-testid="${id}"]`);
  const cs = getComputedStyle(el);
  const before = getComputedStyle(el, '::before');
  const r = el.getBoundingClientRect();
  return [id, {
    fontSize: parseFloat(cs.fontSize),
    height: Math.round(r.height * 100) / 100,
    width: Math.round(r.width * 100) / 100,
    clientHeight: el.clientHeight,
    scrollHeight: el.scrollHeight,
    beforeWidth: parseFloat(before.width),
    beforeHeight: parseFloat(before.height),
    beforeMarginTop: parseFloat(before.marginTop),
    beforeMarginLeft: parseFloat(before.marginLeft),
    display: cs.display,
    appearance: cs.appearance,
    authoredProp: el.style.getPropertyValue('--exact-control-authored-font-size'),
    native: el.hasAttribute('data-native'),
    borderTopWidth: parseFloat(cs.borderTopWidth),
    paddingLeft: parseFloat(cs.paddingLeft),
    paddingTop: parseFloat(cs.paddingTop),
  }];
})), ids);

const focusedFontSize = (page, id) => page.evaluate((name) => {
  const el = document.querySelector(`[data-testid="${name}"]`);
  el.focus();
  return parseFloat(getComputedStyle(el).fontSize);
}, id);

const uaMultiSelectFontSize = (page) => page.evaluate(() => {
  const s = document.createElement('select');
  s.multiple = true;
  document.body.append(s);
  const size = parseFloat(getComputedStyle(s).fontSize);
  s.remove();
  return size;
});

for (const target of ['js', 'wasm']) {
  (target === 'js' ? check : wasmCheck)(`${target}: -exact-control-size sizes native select and single-line inputs on fine pointer and holds coarse-pointer floors`, () => runTarget(target, async (openPage) => {
    // Fine pointer: small/mini = 0.875rem (14px), medium = 1rem (16px), large = 1.125rem (18px), unsaid = 16px.
    const fine = await openPage('fine');
    try {
      const uaMulti = await uaMultiSelectFontSize(fine.page);
      const m = await readMetrics(fine.page, [
        'sel-small-label', 'sel-small', 'sel-mini', 'sel-medium', 'sel-large', 'sel-bound', 'sel-unsaid', 'sel-small-12',
        'sel-media-unset', 'sel-dyn-unset', 'sel-cond-bare',
        'sel-unsaid-24', 'sel-media-unset-24', 'sel-dyn-unset-24', 'msel-media-unset-24', 'btn-unsaid-24', 'btn-media-unset-24',
        'msel-large', 'msel-small', 'msel-unsaid',
        'inp-small', 'inp-mini', 'inp-large', 'inp-unsaid', 'inp-unsized-media-bg', 'inp-cond', 'inp-authored',
        'inp-small-12', 'inp-unsaid-12', 'inp-dyn-font', 'inp-cond-12',
        'inp-small-inherit', 'sel-small-inherit', 'inp-small-unset', 'sel-small-unset',
        'inp-dyn-inherit', 'inp-dyn-unset', 'inp-large-inherit',
        'inp-dyn-zero', 'sel-dyn-zero', 'inp-dyn-blank', 'inp-dyn-bad', 'inp-dyn-neg', 'sel-dyn-revert', 'inp-dyn-kw',
        'inp-dyn-var', 'inp-dyn-calc-var', 'inp-dyn-env',
        'inp-dyn-calc-nan', 'inp-dyn-calc-mixed-nan', 'inp-lit-opp-inf', 'inp-dyn-opp-inf', 'inp-lit-rem-nan', 'inp-dyn-rem-nan', 'inp-dyn-math-toggle', 'inp-dyn-min-neg-zero', 'inp-dyn-calc-neg', 'inp-dyn-calc-sum',
        'inp-dyn-pct', 'inp-dyn-pt', 'inp-dyn-unitless', 'inp-dyn-text-style',
        'grp-sel-small', 'grp-inp-large', 'grp-sel-authored-20', 'grp-sel-authored-12', 'grp-sel-unsaid', 'grp-sel-dyn',
        'search-small', 'date-small', 'date-unsaid',
        'cb-small', 'cb-large', 'cb-unsaid', 'rad-small', 'rad-unsaid',
        'col-small', 'col-medium', 'col-large', 'col-authored', 'col-unsaid',
        'sw-small', 'sw-unsaid', 'rg-small', 'rg-unsaid',
      ]);
      expect(m['sel-small'].fontSize).toBe(14);
      expect(m['sel-small'].fontSize).toBe(m['sel-small-label'].fontSize);
      expect(m['sel-mini'].fontSize).toBe(14);
      expect(m['sel-medium'].fontSize).toBe(16);
      expect(m['sel-large'].fontSize).toBe(18);
      expect(m['sel-unsaid'].fontSize).toBe(16);
      expect(m['sel-unsaid'].height).toBe(36);
      expect(m['sel-small'].height).toBeLessThan(m['sel-unsaid'].height);
      expect(m['sel-large'].height).toBeGreaterThan(m['sel-unsaid'].height);
      expect(m['sel-small-12'].fontSize).toBe(12);
      // Responsive `@media (min-width: 600px)` `-exact-control-size="unset"` resets to `initial`
      // so controls inherit from their parent (24px under a 24px parent, 16px under a 16px parent)
      // and multi-selects return to the UA font on both targets.
      expect(m['sel-media-unset'].fontSize).toBe(16);
      expect(m['sel-unsaid-24'].fontSize).toBe(24);
      expect(m['sel-media-unset-24'].fontSize).toBe(24);
      expect(m['sel-dyn-unset-24'].fontSize).toBe(14);
      expect(m['msel-media-unset-24'].fontSize).toBeCloseTo(uaMulti, 2);
      expect(m['btn-unsaid-24'].fontSize).toBe(24);
      expect(m['btn-media-unset-24'].fontSize).toBe(24);
      expect(m['sel-dyn-unset'].fontSize).toBe(14);
      expect(m['sel-cond-bare'].fontSize).toBe(14);

      // Multi-select follows `-exact-control-size` when said and keeps UA font when unsaid.
      expect(m['msel-large'].fontSize).toBe(18);
      expect(m['msel-small'].fontSize).toBe(14);
      expect(m['msel-unsaid'].fontSize).toBeCloseTo(uaMulti, 2);

      expect(m['inp-small'].fontSize).toBe(14);
      expect(m['inp-mini'].fontSize).toBe(14);
      expect(m['inp-large'].fontSize).toBe(18);
      expect(m['inp-unsaid'].fontSize).toBe(16);
      expect(m['inp-unsaid'].height).toBe(36);
      expect(m['inp-unsized-media-bg'].native).toBe(true);
      expect(m['inp-unsized-media-bg'].borderTopWidth).toBe(m['inp-unsaid'].borderTopWidth);
      expect(m['inp-unsized-media-bg'].paddingLeft).toBe(m['inp-unsaid'].paddingLeft);
      expect(m['inp-small'].height).toBeLessThan(m['inp-unsaid'].height);
      expect(m['inp-large'].height).toBeGreaterThan(m['inp-unsaid'].height);
      // Authored font-size (including `inherit`/`unset`) wins over -exact-control-size on fine pointers.
      expect(m['inp-authored'].fontSize).toBe(20);
      expect(m['inp-small-12'].fontSize).toBe(12);
      expect(m['inp-unsaid-12'].fontSize).toBe(12);
      expect(m['inp-dyn-font'].fontSize).toBe(12);
      expect(m['inp-cond-12'].fontSize).toBe(12);
      for (const id of ['inp-small-inherit', 'sel-small-inherit', 'inp-small-unset', 'sel-small-unset', 'inp-dyn-inherit', 'inp-dyn-unset', 'inp-dyn-blank', 'inp-dyn-bad', 'inp-dyn-neg', 'sel-dyn-revert', 'inp-dyn-kw', 'inp-dyn-var', 'inp-dyn-calc-var', 'inp-dyn-env', 'inp-dyn-calc-sum', 'inp-dyn-pct', 'inp-dyn-pt', 'inp-dyn-unitless']) {
        expect(m[id].fontSize, id).toBe(12);
      }
      for (const id of ['inp-dyn-zero', 'sel-dyn-zero', 'inp-dyn-calc-nan', 'inp-dyn-calc-mixed-nan', 'inp-lit-opp-inf', 'inp-dyn-opp-inf', 'inp-lit-rem-nan', 'inp-dyn-rem-nan', 'inp-dyn-math-toggle', 'inp-dyn-calc-neg']) {
        expect(m[id].fontSize, id).toBe(0);
      }
      expect(m['inp-dyn-min-neg-zero'].fontSize).toBe(24);
      expect(m['inp-dyn-text-style'].fontSize).toBe(14);
      expect(m['inp-large-inherit'].fontSize).toBe(20);
      // Direct grouped list rows yield their implied body font to active `-exact-control-size`
      // while explicitly authored `font-size` wins and unsaid rows stay at 16px.
      expect(m['grp-sel-small'].fontSize).toBe(14);
      expect(m['grp-inp-large'].fontSize).toBe(18);
      expect(m['grp-sel-authored-20'].fontSize).toBe(20);
      expect(m['grp-sel-authored-12'].fontSize).toBe(12);
      expect(m['grp-sel-unsaid'].fontSize).toBe(16);
      expect(m['grp-sel-dyn'].fontSize).toBe(14);
      expect(m['search-small'].fontSize).toBe(14);
      expect(m['date-small'].fontSize).toBe(14);
      expect(m['date-small'].height).toBeLessThan(m['date-unsaid'].height);
      expect(m['cb-small'].fontSize).toBe(14);
      expect(m['cb-small'].height).toBe(17.5);
      expect(m['cb-unsaid'].height).toBe(20);
      expect(m['cb-large'].height).toBe(22.5);
      expect(m['rad-small'].height).toBe(17.5);
      expect(m['rad-unsaid'].height).toBe(20);
      // Color well sizes its bounding box when `-exact-control-size` is active and stays unchanged when unsaid.
      expect(m['col-small'].fontSize).toBe(14);
      expect([m['col-small'].width, m['col-small'].height]).toEqual([31.5, 31.5]);
      expect([m['col-medium'].width, m['col-medium'].height]).toEqual([36, 36]);
      expect([m['col-large'].width, m['col-large'].height]).toEqual([40.5, 40.5]);
      expect([m['col-authored'].width, m['col-authored'].height]).toEqual([24, 24]);
      expect(m['col-small'].width).toBeLessThan(m['col-medium'].width);
      expect(m['col-medium'].width).toBeLessThan(m['col-large'].width);
      expect(m['col-unsaid'].width).toBeLessThan(m['col-small'].width);
      expect(m['sw-small'].height).toBeLessThan(m['sw-unsaid'].height);
      expect(m['rg-small'].height).toBeLessThan(m['rg-unsaid'].height);

      // Dynamic bound prop, bound font-size, and one-sided conditional class toggle cleanly.
      expect(m['sel-bound'].fontSize).toBe(14);
      expect(m['inp-cond'].fontSize).toBe(14);
      await fine.page.click('[data-testid="flip"]');
      await fine.page.waitForFunction(() => parseFloat(getComputedStyle(document.querySelector('[data-testid="sel-bound"]')).fontSize) === 18);
      const flipped = await readMetrics(fine.page, ['sel-bound', 'sel-dyn-unset', 'sel-dyn-unset-24', 'sel-cond-bare', 'inp-cond', 'inp-dyn-font', 'inp-dyn-inherit', 'inp-dyn-unset', 'inp-cond-12', 'inp-dyn-math-toggle', 'grp-sel-dyn']);
      expect(flipped['sel-bound'].fontSize).toBe(18);
      expect(flipped['sel-dyn-unset'].fontSize).toBe(16);
      expect(flipped['sel-dyn-unset-24'].fontSize).toBe(24);
      expect(flipped['sel-cond-bare'].fontSize).toBe(16);
      expect(flipped['inp-cond'].fontSize).toBe(16);
      expect(flipped['inp-dyn-font'].fontSize).toBe(20);
      expect(flipped['inp-dyn-inherit'].fontSize).toBe(20);
      expect(flipped['inp-dyn-unset'].fontSize).toBe(20);
      expect(flipped['inp-cond-12'].fontSize).toBe(12);
      expect(flipped['inp-dyn-math-toggle'].fontSize).toBe(20);
      expect(flipped['inp-dyn-math-toggle'].authoredProp).toBe('');
      expect(flipped['grp-sel-dyn'].fontSize).toBe(16);

      // Scales with root font-size in rem (and rem-dependent NaN math resolves to 24px at 20px root).
      await fine.page.evaluate(() => { document.documentElement.style.fontSize = '20px'; });
      const at20 = await readMetrics(fine.page, ['inp-lit-rem-nan', 'inp-dyn-rem-nan']);
      expect([at20['inp-lit-rem-nan'].fontSize, at20['inp-dyn-rem-nan'].fontSize]).toEqual([24, 24]);
      await fine.page.evaluate(() => { document.documentElement.style.fontSize = '24px'; });
      const scaled = await readMetrics(fine.page, ['sel-small', 'sel-medium', 'sel-large', 'inp-small']);
      expect([scaled['sel-small'].fontSize, scaled['sel-medium'].fontSize, scaled['sel-large'].fontSize, scaled['inp-small'].fontSize]).toEqual([21, 24, 27, 21]);
    } finally {
      await fine.context.close();
    }

    // Hybrid touchscreen laptop (`(pointer: fine)` + `(any-pointer: coarse)`): primary fine mouse
    // keeps small select/input at 14px (no 16px focus font floor) while preserving secondary touch targets.
    const hybrid = await openPage('hybrid');
    try {
      const pointer = await hybrid.page.evaluate(() => [
        matchMedia('(pointer: fine)').matches,
        matchMedia('(pointer: coarse)').matches,
        matchMedia('(any-pointer: coarse)').matches,
      ]);
      expect(pointer).toEqual([true, false, true]);
      const h = await readMetrics(hybrid.page, [
        'sel-small-label', 'sel-small', 'sel-mini', 'sel-large', 'sel-unsaid', 'sel-unsaid-12',
        'sel-unsaid-pad', 'sel-med-pad', 'sel-small-pad12', 'sel-large-pad12', 'sel-small-bdr4',
        'sel-unsaid-maxh', 'sel-small-maxh', 'sel-unsaid-media-h', 'sel-small-media-h',
        'inp-small', 'inp-mini', 'inp-large', 'inp-small-12', 'inp-unsaid', 'inp-unsaid-12',
        'date-small', 'date-unsaid', 'cb-small', 'cb-mini', 'cb-large', 'cb-unsaid', 'cb-unsaid-12',
        'rad-small', 'rad-unsaid', 'col-small',
        'sw-small', 'sw-large', 'sw-unsaid', 'sw-unsaid-12', 'sw-small-16', 'sw-unsaid-col', 'sw-small-col',
        'rg-small', 'rg-large', 'rg-unsaid', 'rg-unsaid-12',
      ]);
      expect(h['sel-small'].fontSize).toBe(14);
      expect(h['sel-small'].fontSize).toBe(h['sel-small-label'].fontSize);
      expect(h['sel-mini'].fontSize).toBe(14);
      expect(h['inp-small'].fontSize).toBe(14);
      expect(h['inp-mini'].fontSize).toBe(14);
      expect(h['inp-small-12'].fontSize).toBe(12);
      // Sized controls keep their 14px (or 12px authored) font while still holding coarse touch-target dimensions.
      for (const id of ['sel-small', 'sel-mini', 'sel-unsaid', 'inp-small', 'inp-mini', 'inp-small-12', 'inp-unsaid', 'date-small', 'date-unsaid']) {
        expect(h[id].height, id).toBe(44);
      }
      // Sized select keeps intrinsic height so authored padding and border expand the box cleanly.
      expect(h['sel-med-pad'].height).toBe(64);
      expect(h['sel-med-pad'].height).toBe(h['sel-unsaid-pad'].height);
      expect(h['sel-small-pad12'].height).toBe(68);
      expect(h['sel-large-pad12'].height).toBe(73.25);
      expect(h['sel-small-bdr4'].height).toBe(50);
      for (const id of ['sel-unsaid-pad', 'sel-med-pad', 'sel-small-pad12', 'sel-large-pad12', 'sel-small-bdr4']) {
        expect(h[id].scrollHeight, id).toBe(h[id].clientHeight);
      }
      for (const id of ['sel-unsaid-maxh', 'sel-small-maxh', 'sel-unsaid-media-h', 'sel-small-media-h']) {
        expect(h[id].height, id).toBe(30);
      }
      expect(h['sel-large'].fontSize).toBe(18);
      expect(h['sel-large'].height).toBeGreaterThan(44);
      expect(h['inp-large'].fontSize).toBe(18);
      expect(h['inp-large'].height).toBeGreaterThan(44);
      for (const id of ['cb-small', 'cb-mini', 'cb-unsaid', 'rad-small', 'rad-unsaid']) {
        expect([h[id].width, h[id].height], id).toEqual([24, 24]);
      }
      expect(h['cb-large'].height).toBe(27);
      expect([h['col-small'].width, h['col-small'].height]).toEqual([44, 44]);
      // Sized range and non-modal switch hold their 20px interactive box while their drawn controls scale with 14px.
      expect(h['rg-small'].fontSize).toBe(14);
      expect(h['rg-small'].height).toBe(20);
      expect(h['rg-unsaid'].height).toBe(20);
      expect(h['rg-large'].height).toBe(22.5);
      expect(h['sw-small'].fontSize).toBe(14);
      expect([h['sw-small'].width, h['sw-small'].height]).toEqual([31.5, 20]);
      expect([h['sw-small'].beforeWidth, h['sw-small'].beforeHeight]).toEqual([31.5, 17.5]);
      expect([h['sw-small'].beforeMarginTop, h['sw-small'].beforeMarginLeft]).toEqual([1.25, 0]);
      expect(h['sw-unsaid'].height).toBe(20);
      expect([h['sw-unsaid'].beforeWidth, h['sw-unsaid'].beforeHeight]).toEqual([36, 20]);
      expect([h['sw-unsaid'].beforeMarginTop, h['sw-unsaid'].beforeMarginLeft]).toEqual([0, 0]);
      expect(h['sw-large'].height).toBe(22.5);
      // Authored width/height win on sized switches; unsized switches in a stretched column stay left-aligned.
      expect([h['sw-small-16'].width, h['sw-small-16'].height]).toEqual([16, 16]);
      expect(h['sw-unsaid-col'].display).not.toContain('flex');
      expect([h['sw-unsaid-col'].width, h['sw-unsaid-col'].beforeWidth, h['sw-unsaid-col'].beforeMarginLeft]).toEqual([180, 36, 0]);
      expect([h['sw-small-col'].width, h['sw-small-col'].height, h['sw-small-col'].beforeMarginTop]).toEqual([31.5, 20, 1.25]);
      // Unsized forms keep their existing em defaults when `-exact-control-size` is absent.
      expect(h['inp-unsaid-12'].height).toBe(33.5);
      expect(h['sel-unsaid-12'].height).toBe(33.5);
      expect([h['cb-unsaid-12'].width, h['cb-unsaid-12'].height]).toEqual([18, 18]);
      expect(h['rg-unsaid-12'].height).toBe(15);
      expect(h['sw-unsaid-12'].height).toBe(15);
    } finally {
      await hybrid.context.close();
    }

    // Coarse pointer: sized controls (including focused controls with smaller authored font-size
    // and sized multi-selects) keep >= 16px, preserving larger authored values and unsized behavior.
    const coarse = await openPage('coarse');
    try {
      const pointer = await coarse.page.evaluate(() => [matchMedia('(pointer: coarse)').matches, matchMedia('(any-pointer: coarse)').matches]);
      expect(pointer).toEqual([true, true]);
      const uaMulti = await uaMultiSelectFontSize(coarse.page);
      const c = await readMetrics(coarse.page, [
        'sel-small', 'sel-mini', 'sel-large', 'sel-unsaid', 'sel-unsaid-12',
        'sel-unsaid-pad', 'sel-med-pad', 'sel-small-pad12', 'sel-large-pad12', 'sel-small-bdr4',
        'sel-unsaid-maxh', 'sel-small-maxh', 'sel-unsaid-media-h', 'sel-small-media-h', 'sel-small-h30', 'sel-small-12', 'sel-media-unset', 'sel-dyn-unset', 'sel-cond-bare',
        'sel-unsaid-24', 'sel-media-unset-24', 'sel-dyn-unset-24', 'sel-coarse-unset-12', 'sel-unsaid-parent-12',
        'msel-large', 'msel-small', 'msel-unsaid',
        'inp-small', 'inp-mini', 'inp-large', 'inp-unsaid', 'inp-unsized-media-bg', 'inp-authored',
        'inp-small-12', 'inp-unsaid-12', 'inp-dyn-font', 'inp-cond-12',
        'inp-small-inherit', 'sel-small-inherit', 'inp-small-unset', 'sel-small-unset',
        'inp-dyn-inherit', 'inp-dyn-unset', 'inp-large-inherit',
        'inp-dyn-zero', 'sel-dyn-zero', 'inp-dyn-blank', 'inp-dyn-bad', 'inp-dyn-neg', 'sel-dyn-revert', 'inp-dyn-kw',
        'inp-dyn-var', 'inp-dyn-calc-var', 'inp-dyn-env',
        'inp-dyn-calc-nan', 'inp-dyn-calc-mixed-nan', 'inp-lit-opp-inf', 'inp-dyn-opp-inf', 'inp-lit-rem-nan', 'inp-dyn-rem-nan', 'inp-dyn-math-toggle', 'inp-dyn-min-neg-zero', 'inp-dyn-calc-neg', 'inp-dyn-calc-sum',
        'inp-dyn-pct', 'inp-dyn-pt', 'inp-dyn-unitless', 'inp-dyn-text-style',
        'grp-sel-small', 'grp-inp-large', 'grp-sel-authored-20', 'grp-sel-authored-12', 'grp-sel-unsaid', 'grp-sel-dyn',
        'search-small', 'date-small',
        'cb-small', 'cb-mini', 'cb-large', 'cb-unsaid', 'cb-unsaid-12', 'rad-small', 'rad-unsaid',
        'col-small', 'col-medium', 'col-large', 'col-authored', 'col-unsaid',
        'sw-small', 'sw-large', 'sw-unsaid', 'sw-unsaid-12', 'sw-small-16', 'sw-unsaid-col', 'sw-small-col',
        'rg-small', 'rg-large', 'rg-unsaid', 'rg-unsaid-12',
        'sel-inherited', 'inp-inherited',
      ]);
      for (const id of ['sel-small', 'sel-mini', 'inp-small', 'inp-mini', 'search-small', 'date-small']) {
        expect(c[id].fontSize, id).toBeGreaterThanOrEqual(16);
        expect(c[id].height, id).toBeGreaterThanOrEqual(44);
      }
      expect(c['sel-med-pad'].height).toBe(64);
      expect(c['sel-med-pad'].height).toBe(c['sel-unsaid-pad'].height);
      expect(c['sel-small-pad12'].height).toBe(68);
      expect(c['sel-large-pad12'].height).toBe(73.25);
      expect(c['sel-small-bdr4'].height).toBe(50);
      for (const id of ['sel-unsaid-pad', 'sel-med-pad', 'sel-small-pad12', 'sel-large-pad12', 'sel-small-bdr4']) {
        expect(c[id].scrollHeight, id).toBe(c[id].clientHeight);
      }
      for (const id of ['sel-unsaid-maxh', 'sel-small-maxh', 'sel-unsaid-media-h', 'sel-small-media-h']) {
        expect(c[id].height, id).toBe(30);
      }
      expect(c['sel-large'].fontSize).toBe(18);
      expect(c['sel-media-unset'].fontSize).toBe(18);
      expect(c['sel-media-unset-24'].fontSize).toBe(18);
      expect(c['sel-dyn-unset-24'].fontSize).toBe(16);
      expect(c['sel-coarse-unset-12'].fontSize).toBe(12);
      expect(c['sel-coarse-unset-12'].fontSize).toBe(c['sel-unsaid-parent-12'].fontSize);
      expect(c['sel-dyn-unset'].fontSize).toBe(16);
      expect(c['sel-cond-bare'].fontSize).toBe(16);
      expect(c['inp-large'].fontSize).toBe(18);
      // Sized controls clamp smaller authored font-size (including `inherit`/`unset`) to 16px
      // including while focused, preserve larger authored/inherited font-size, and leave unsized unchanged.
      expect(c['inp-small-12'].fontSize).toBe(16);
      expect(await focusedFontSize(coarse.page, 'inp-small-12')).toBe(16);
      expect(c['sel-small-12'].fontSize).toBe(16);
      expect(await focusedFontSize(coarse.page, 'sel-small-12')).toBe(16);
      // An unsized `input` whose `@media (min-width: 2000px)` sets `background-color` keeps its
      // native field chrome (`data-native`, border, padding) at 390px on both targets.
      expect(c['inp-unsized-media-bg'].native).toBe(true);
      expect(c['inp-unsized-media-bg'].borderTopWidth).toBe(c['inp-unsaid'].borderTopWidth);
      expect(c['inp-unsized-media-bg'].paddingTop).toBe(c['inp-unsaid'].paddingTop);
      expect(c['inp-unsized-media-bg'].paddingLeft).toBe(c['inp-unsaid'].paddingLeft);
      expect(c['inp-unsized-media-bg'].borderTopWidth).toBeGreaterThan(0);
      expect(c['inp-unsized-media-bg'].paddingLeft).toBeGreaterThan(0);

      for (const id of [
        'inp-small-inherit', 'sel-small-inherit', 'inp-small-unset', 'sel-small-unset',
        'inp-dyn-inherit', 'inp-dyn-unset', 'inp-dyn-zero', 'sel-dyn-zero',
        'inp-dyn-blank', 'inp-dyn-bad', 'inp-dyn-neg', 'sel-dyn-revert', 'inp-dyn-kw',
        'inp-dyn-var', 'inp-dyn-calc-var', 'inp-dyn-env',
        'inp-dyn-calc-nan', 'inp-dyn-calc-mixed-nan', 'inp-lit-opp-inf', 'inp-dyn-opp-inf', 'inp-lit-rem-nan', 'inp-dyn-rem-nan', 'inp-dyn-math-toggle', 'inp-dyn-calc-neg', 'inp-dyn-calc-sum',
        'inp-dyn-pct', 'inp-dyn-pt', 'inp-dyn-unitless', 'inp-dyn-text-style',
      ]) {
        expect(c[id].fontSize, id).toBe(16);
        expect(await focusedFontSize(coarse.page, id), `${id} focused`).toBe(16);
      }
      expect(c['inp-dyn-min-neg-zero'].fontSize).toBe(24);
      expect(await focusedFontSize(coarse.page, 'inp-dyn-min-neg-zero')).toBe(24);
      expect(c['grp-sel-small'].fontSize).toBe(16);
      expect(c['grp-inp-large'].fontSize).toBe(18);
      expect(c['grp-sel-authored-20'].fontSize).toBe(20);
      expect(c['grp-sel-authored-12'].fontSize).toBe(16);
      expect(await focusedFontSize(coarse.page, 'grp-sel-authored-12')).toBe(16);
      expect(c['grp-sel-unsaid'].fontSize).toBe(16);
      expect(c['grp-sel-dyn'].fontSize).toBe(16);
      if (target === 'js') {
        const journal = await coarse.page.evaluate(() => [...(globalThis.exact?.journal ?? [])]);
        for (const badVal of ['"bogus"', '"-4px"', '"revert"', '"x-small"', '"var(--missing)"', '"calc(10px + var(--missing))"', '"env(safe-area-inset-top)"', '"200%"', '"12pt"', '"14"']) {
          expect(
            journal.some((line) => line.includes('invalid font-size value') && line.includes(badVal)),
            `${target} journal missing ${badVal}: ${journal.join(' | ')}`,
          ).toBe(true);
        }
        for (const okVal of ['"0"', '""', '"unset"', '"inherit"', '"calc(0px / 0)"', '"calc(1rem + 0px / 0)"', '"calc(1px / 0 - 1rem / 0)"', '"min(24px, calc((max(1rem, 16px) - 16px) / 0))"', '"min(24px, 1px / -0)"', '"calc(-10px)"', '"calc(10px + 2px)"', '"-exact-subheadline"']) {
          expect(
            journal.some((line) => line.includes('invalid font-size value') && line.includes(okVal)),
            `${target} journal unexpectedly flagged ${okVal}: ${journal.join(' | ')}`,
          ).toBe(false);
        }
      }
      expect(c['inp-large-inherit'].fontSize).toBe(20);
      expect(await focusedFontSize(coarse.page, 'inp-large-inherit')).toBe(20);
      expect(c['inp-authored'].fontSize).toBe(20);
      expect(await focusedFontSize(coarse.page, 'inp-authored')).toBe(20);
      expect(c['inp-unsaid-12'].fontSize).toBe(12);
      expect(c['inp-unsaid-12'].height).toBe(33.5);
      expect(c['sel-unsaid-12'].height).toBe(33.5);
      expect([c['cb-unsaid-12'].width, c['cb-unsaid-12'].height]).toEqual([18, 18]);
      expect(c['rg-unsaid-12'].height).toBe(15);
      expect(c['sw-unsaid-12'].height).toBe(15);
      expect(c['inp-dyn-font'].fontSize).toBe(16);
      expect(c['inp-cond-12'].fontSize).toBe(16);

      // Multi-select applies size & coarse floor when sized (including while focused), keeping UA font unsized.
      expect(c['msel-large'].fontSize).toBe(18);
      expect(await focusedFontSize(coarse.page, 'msel-large')).toBe(18);
      expect(c['msel-small'].fontSize).toBe(16);
      expect(await focusedFontSize(coarse.page, 'msel-small')).toBe(16);
      expect(c['msel-unsaid'].fontSize).toBeCloseTo(uaMulti, 2);

      // Flipping toggles dynamic font-size (16px floor -> 20px authored) and conditional size (16px -> 12px unsized).
      await coarse.page.click('[data-testid="flip"]');
      await coarse.page.waitForFunction(() => parseFloat(getComputedStyle(document.querySelector('[data-testid="inp-dyn-font"]')).fontSize) === 20);
      const cFlipped = await readMetrics(coarse.page, ['inp-dyn-font', 'inp-dyn-inherit', 'inp-dyn-unset', 'inp-cond-12', 'inp-dyn-math-toggle', 'sel-dyn-unset', 'sel-dyn-unset-24', 'sel-cond-bare']);
      expect(cFlipped['inp-dyn-font'].fontSize).toBe(20);
      expect(cFlipped['inp-dyn-inherit'].fontSize).toBe(20);
      expect(cFlipped['inp-dyn-unset'].fontSize).toBe(20);
      expect(cFlipped['inp-cond-12'].fontSize).toBe(12);
      expect(cFlipped['inp-dyn-math-toggle'].fontSize).toBe(20);
      expect(cFlipped['inp-dyn-math-toggle'].authoredProp).toBe('');
      expect(cFlipped['sel-dyn-unset'].fontSize).toBe(16);
      expect(cFlipped['sel-dyn-unset-24'].fontSize).toBe(24);
      expect(cFlipped['sel-cond-bare'].fontSize).toBe(16);

      // Coarse-pointer checkboxes and radios stay at 24px touch target floor (never shrunk to 21px).
      expect(c['cb-small'].fontSize).toBeGreaterThanOrEqual(16);
      expect(c['cb-small'].height).toBe(24);
      expect(c['cb-mini'].height).toBe(24);
      expect(c['cb-unsaid'].height).toBe(24);
      expect(c['rad-small'].height).toBe(24);
      expect(c['rad-unsaid'].height).toBe(24);
      // Sized color wells meet the 44px coarse-pointer touch minimum; unsaid color well stays unchanged.
      for (const id of ['col-small', 'col-medium', 'col-large']) {
        expect(c[id].fontSize, id).toBeGreaterThanOrEqual(16);
        expect(c[id].width, `${id} width`).toBeGreaterThanOrEqual(44);
        expect(c[id].height, `${id} height`).toBeGreaterThanOrEqual(44);
      }
      expect([c['col-authored'].width, c['col-authored'].height]).toEqual([24, 24]);
      expect(c['col-unsaid'].width).toBeLessThan(44);
      expect(c['sw-small'].height).toBe(c['sw-unsaid'].height);
      expect(c['rg-small'].height).toBe(c['rg-unsaid'].height);
      expect([c['sw-small-16'].width, c['sw-small-16'].height]).toEqual([16, 16]);
      expect(c['sw-unsaid-col'].display).not.toContain('flex');
      expect([c['sw-unsaid-col'].width, c['sw-unsaid-col'].beforeWidth, c['sw-unsaid-col'].beforeMarginLeft]).toEqual([180, 36, 0]);
      // Forced colors preserves native high-contrast drawing (`appearance: auto`) while keeping
      // coarse-pointer hit minimums on sized selects, checkboxes, radios, ranges, and switches,
      // and honoring authored height overrides.
      await coarse.page.emulateMedia({ forcedColors: 'active' });
      expect(await coarse.page.evaluate(() => matchMedia('(forced-colors: active)').matches)).toBe(true);
      const fc = await readMetrics(coarse.page, [
        'sel-small', 'sel-mini', 'sel-large', 'sel-unsaid', 'sel-small-h30', 'sel-small-media-h', 'sel-small-maxh',
        'cb-small', 'cb-mini', 'cb-large', 'cb-unsaid', 'rad-small',
        'rg-small', 'rg-large', 'rg-unsaid',
        'sw-small', 'sw-large', 'sw-unsaid', 'sw-small-16',
      ]);
      for (const id of ['sel-small', 'sel-mini']) {
        expect(fc[id].appearance, `${id} forced appearance`).toBe('auto');
        expect(fc[id].height, `${id} forced height`).toBe(44);
      }
      expect([fc['sel-large'].appearance, fc['sel-large'].height]).toEqual(['auto', 49.25]);
      expect(fc['sel-unsaid'].appearance).toBe('auto');
      expect(fc['sel-unsaid'].height).toBeLessThan(44);
      for (const id of ['sel-small-h30', 'sel-small-media-h', 'sel-small-maxh']) {
        expect([fc[id].appearance, fc[id].height], `${id} forced height override`).toEqual(['auto', 30]);
      }
      for (const id of ['cb-small', 'cb-mini', 'rad-small']) {
        expect(fc[id].appearance, `${id} forced appearance`).toBe('auto');
        expect([fc[id].width, fc[id].height], `${id} forced size`).toEqual([24, 24]);
      }
      expect([fc['cb-large'].appearance, fc['cb-large'].width, fc['cb-large'].height]).toEqual(['auto', 27, 27]);
      expect([fc['rg-small'].appearance, fc['rg-small'].height]).toEqual(['auto', 20]);
      expect([fc['rg-large'].appearance, fc['rg-large'].height]).toEqual(['auto', 22.5]);
      expect([fc['sw-small'].appearance, fc['sw-small'].width, fc['sw-small'].height]).toEqual(['auto', 20, 20]);
      expect([fc['sw-large'].appearance, fc['sw-large'].width, fc['sw-large'].height]).toEqual(['auto', 22.5, 22.5]);
      expect([fc['sw-small-16'].appearance, fc['sw-small-16'].width, fc['sw-small-16'].height]).toEqual(['auto', 16, 16]);
      expect([fc['cb-unsaid'].appearance, fc['cb-unsaid'].height]).toEqual(['auto', 13]);
      expect([fc['rg-unsaid'].appearance, fc['rg-unsaid'].height]).toEqual(['auto', 4]);
      expect([fc['sw-unsaid'].appearance, fc['sw-unsaid'].height]).toEqual(['auto', 13]);
      await coarse.page.emulateMedia({ forcedColors: 'none' });
      // Unsaid controls keep inherited font-size identically to origin/main.
      expect(c['sel-inherited'].fontSize).toBe(14);
      expect(c['inp-inherited'].fontSize).toBe(14);
      // At 20px root, rem-dependent NaN math preserves 24px; at 24px root, small scales to 21px.
      await coarse.page.evaluate(() => { document.documentElement.style.fontSize = '20px'; });
      const at20 = await readMetrics(coarse.page, ['inp-lit-rem-nan', 'inp-dyn-rem-nan']);
      expect([at20['inp-lit-rem-nan'].fontSize, at20['inp-dyn-rem-nan'].fontSize]).toEqual([24, 24]);
      await coarse.page.evaluate(() => { document.documentElement.style.fontSize = '24px'; });
      const big = await readMetrics(coarse.page, ['sel-small', 'inp-small']);
      expect([big['sel-small'].fontSize, big['inp-small'].fontSize]).toEqual([21, 21]);
    } finally {
      await coarse.context.close();
    }
  }), 120_000);
}

check('ancestor --exact-control-font-size does not leak into unsaid select or input', async () => {
  const sheet = withLook(readFileSync(resolve(WEB, 'index.html'), 'utf8')).match(/<style>([\s\S]*?)<\/style>/)[1];
  const browser = await suiteBrowser('chromium');
  const context = await browser.newContext({ viewport: { width: 600, height: 400 } });
  try {
    const page = await context.newPage();
    await page.setContent(`<style>${sheet}</style><div id="exact-root">
      <div style="--exact-control-font-size:0.875rem;--exact-touch-floor:0px">
        <select id="s"><option>One</option></select>
        <input data-native id="i" value="hi">
        <input type="checkbox" data-exact-control id="c">
        <input type="color" id="col" style="--exact-control-font-size:0.875rem">
      </div>
    </div>`);
    const got = await page.evaluate(() => ['s', 'i', 'c', 'col'].map((id) => parseFloat(getComputedStyle(document.getElementById(id)).fontSize)));
    expect(got).toEqual([16, 16, 16, 14]);
  } finally {
    await context.close();
  }
}, 60_000);

check('modal switch respects authored width/height under coarse and forced-colors', async () => {
  const sheet = withLook(readFileSync(resolve(WEB, 'index.html'), 'utf8')).match(/<style>([\s\S]*?)<\/style>/)[1];
  const browser = await suiteBrowser('chromium');
  const context = await browser.newContext({ viewport: { width: 390, height: 600 }, hasTouch: true, isMobile: true });
  try {
    const page = await context.newPage();
    await page.setContent(`<style>${sheet}
      #exact-root#exact-root .w16 { width: 16px; height: 16px; }
    </style><div id="exact-root">
      <div navigationPresentation="modal">
        <input type="checkbox" role="switch" data-exact-switch id="msw-small" style="--exact-control-font-size:0.875rem">
        <input type="checkbox" role="switch" data-exact-switch id="msw-small-16" class="w16" style="--exact-control-font-size:0.875rem">
      </div>
    </div>`);
    const read = () => page.evaluate(() => ['msw-small', 'msw-small-16'].map((id) => {
      const el = document.getElementById(id);
      const r = el.getBoundingClientRect();
      return [getComputedStyle(el).appearance, Math.round(r.width * 100) / 100, Math.round(r.height * 100) / 100];
    }));
    expect(await read()).toEqual([['none', 24, 24], ['none', 16, 16]]);
    await page.emulateMedia({ forcedColors: 'active' });
    expect(await read()).toEqual([['auto', 24, 24], ['auto', 16, 16]]);
  } finally {
    await context.close();
  }
}, 60_000);
