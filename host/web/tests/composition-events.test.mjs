// LLP 1005: `compositionstart` and `compositionend` on plain `input` and `textarea` (web JS and wasm targets).
import { expect, beforeAll, afterAll } from 'bun:test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { cdpBrowser, chromium, suiteBrowser } from '../../../scripts/agent-launch.mjs';
import { engineTests, need } from '../../../scripts/coverage.mjs';
import { readyPage } from './page.mjs';
import { runtimeSource, standIns } from './stand-ins.mjs';

const WEB = resolve(import.meta.dirname, '..');
const check = need('chrome', chromium().unavailable), engineTest = await engineTests();
const REAL = [
  'rt.js', 'clock.js', 'resources.js', 'tree.js', 'events.js', 'pieces.js', 'mount.js', 'strings.js', 'held.js', 'font-family.js',
  'grid.js', 'overlay.js', 'roster.js', 'router.js', 'route-pattern.js', 'schedule.js', 'budget.js', 'shape.js', 'elements.js', 'page-checkpoint.js',
];
const STUBS = standIns(REAL);
const navStub = STUBS.get('navigation.js').replace('export function compositionSession() {}', 'export { compositionSession } from "./web/navigation/controls.js";');
const moduleSource = name => (name === 'navigation.js' ? navStub : REAL.includes(name) ? runtimeSource(name) : STUBS.get(name) ?? null);

const PAGE = `<!doctype html><meta charset="utf-8"><div id="exact-root"></div>
<script type="module">
  import { P, on, onValue, onComposition, onFocus, onKey, sig, W, C, useCommands, commit, effect } from './rt.js';
  const root = document.getElementById('exact-root'), shown = sig(true);
  useCommands({ focus: () => id => window.fields[id]?.e.focus() });
  const push = (tid, msg) => window.log.push((window.f.tag ? tid + ':' : '') + msg);
  const onC = (e, k, fn, b) => on(e, k, (...a) => commit(() => fn(...a)), b);
  const bind = (tid, { tag = 'input', rewrite = v => v, compose = true } = {}) => {
    const e = root.appendChild(document.createElement(tag)), val = sig(''), disabled = sig(false), readonly = sig(false);
    P(e, 'disabled', () => disabled() ? 'true' : null);
    P(e, 'readonly', () => readonly() ? 'true' : null);
    P(e, 'value', () => val());
    onC(e, 'input', (v, ev) => {
      push(tid, 'input:' + v + ':' + ev[8]);
      if (window.f.roOnFirst && v === 'n') { window.f.roOnFirst = false; W(readonly, true); }
      W(val, rewrite(v));
      if (window.f.focusOnCommit && v === '日') C('focus', [window.f.focusOnCommit]);
      if (tid === 'removed' && v === '日') W(shown, false);
    }, onValue);
    onC(e, 'change', v => push(tid, 'change:' + v), onValue);
    onC(e, 'key', k => window.f.keys && push(tid, 'key:' + k), onKey);
    if (compose) {
      onC(e, 'compositionstart', v => {
        push(tid, 'start:' + v);
        if (window.f.lockOnStart) W(disabled, true);
        if (window.f.roOnStart) { window.f.roOnStart = false; W(readonly, true); }
        if (window.f.focusOnStart?.[tid]) C('focus', [window.f.focusOnStart[tid]]);
      }, onComposition);
      onC(e, 'compositionend', v => {
        push(tid, 'end:' + v);
        if (window.f.blurOnEnd) { window.f.blurOnEnd = false; C('focus', ['inPlain']); }
        if (window.f.disableOnEnd) { window.f.disableOnEnd = false; W(disabled, true); }
        if (window.f.rwOnEnd) { window.f.rwOnEnd = false; W(readonly, false); }
        if (window.f.removeOnEnd) e.remove();
      }, onComposition);
    }
    onC(e, 'blur', () => window.f.blur && push(tid, 'blur'), onFocus);
    return { e, val, disabled, readonly };
  };
  const lower = v => v.toLowerCase();
  window.log = []; window.f = {};
  window.fields = {
    in: bind('in'), inPlain: bind('inPlain', { compose: false }), ta: bind('ta', { tag: 'textarea' }),
    low: bind('low', { rewrite: lower }), lowPlain: bind('lowPlain', { rewrite: lower, compose: false }),
  };
  effect(() => { if (shown()) window.fields.removed = bind('removed'); else window.fields.removed.e.remove(); });
  window.set = (t, props) => commit(() => { for (const [k, v] of Object.entries(props)) W(window.fields[t][k], v); });
  window.ready = true;
</script>`;
const ADOPT = `<!doctype html><meta charset="utf-8"><div id="exact-root"><input></div>
<script type="application/vnd.exact.checkpoint">{"location":"/adopt","answers":[],"open":[],"readers":[],"instances":[]}</script>
<script>window.ready = true;</script>`;
const WASM_GLUE = `
  import { focusController } from './web/navigation/focus.js';
  export const root = document.getElementById('exact-root');
  export const views = new Map(), retiredViews = new WeakSet(), composing = new WeakSet(), heldValues = new WeakMap(), compositionFlush = new WeakMap(), markupPending = new WeakSet();
  export const authoredDisabled = new WeakMap(), messageFrames = new Set(), messageViews = new Set(), iframeLoading = new WeakMap(), inflight = new Set(), lists = new Map(), imageProbes = new Map(), scrollDocs = new Set(), pendingScrolls = new Map();
  export const encoder = new TextEncoder(), motion = { commit() {}, attachSwipe() {}, attachHeightDrag() {}, attachTransformDrag() {} };
  export const host = { inputReady: true, incarnation: 1, sending: 0, inputField: null, wasm: { exact_dispatch() { return 0; } } };
  export const focus = focusController({ ready: () => host.inputReady, elements: () => views.values(), inert: () => false, removed: el => retiredViews.has(el) });
  export const focusAutofocus = focus.autofocus, now = () => performance.now(), writeIn = s => s, readOut = s => s, log = () => {}, track = () => {};
  export const keyChord = e => e.key, traversed = () => ({}), moduleReady = Promise.resolve(), agentMode = false, pageFacts = {}, pageNative = null, afterNativePaint = () => Promise.resolve(), loadAfterPaint = async () => () => {}, loadDecorations = () => {}, followScroll = () => {}, DATA_LIMIT = 0, holdWake = () => {}, holdOrientation = () => {}, IMAGE_ERROR = '', CORS_ERROR = '', notifyKeyboardGeometry = () => {}, frameNav = async () => ({ watch() {} }), documentsGlue = async () => ({}), picker = async () => ({}), localAssetURL = u => u;
  for (const [type, on] of [['compositionstart', true], ['compositionend', false]]) addEventListener(type, e => { e.target.exactComposing = on; }, true);
`;
// A batch is its ops, then the blur of a focused control it disabled and its focus moves, as commit.js applies them.
const WASM_COMMIT = `
  import { host, views, retiredViews } from './glue.js';
  import { blurDisabledFocus } from '/wasm/wasm/views.js';
  export function applyBatch(ops) {
    for (const fn of ops) fn();
    if (host.disabledFocus?.size) blurDisabledFocus();
    for (const fn of ops.focus ?? []) fn();
    return { timers: 0, batch: {} };
  }
  export const sendBatch = ops => applyBatch(Array.isArray(ops) ? ops : []), send = ops => sendBatch(ops).timers;
  export function retireView(id) {
    const el = views.get(id);
    if (!el) return;
    retiredViews.add(el);
    el.exactComposeClear?.();
    views.delete(id);
    el.remove();
  }
`;
const WASM_PAGE = `<!doctype html><meta charset="utf-8"><div id="exact-root"></div><p id="shown"></p>
<script type="module">
  import { host, root, views, composing, heldValues } from '/wasm/glue.js';
  import { applyBatch, retireView } from '/wasm/commit.js';
  import { attach } from '/wasm/wasm/input.js';
  import { applyProps } from '/wasm/wasm/views.js';
  const push = (tid, msg) => window.log.push((window.f.tag ? tid + ':' : '') + msg);
  let nextId = 1;
  const byId = new Map();
  host.wasm.exact_dispatch = (id, kind, payload) => {
    const meta = byId.get(id);
    if (!meta) return [];
    const { tid, e, rewrite } = meta, ops = [], focusAfter = [];
    if (kind === 54) {
      const p = payload.split(','), dataLen = Number(p[3]);
      let i = 0; for (let n = 0; n < 4; n++) i = payload.indexOf(',', i) + 1;
      const bytes = new TextEncoder().encode(payload.slice(i));
      const rest = new TextDecoder().decode(bytes.slice(Math.max(0, dataLen)));
      let j = 0; for (let n = 0; n < 3; n++) j = rest.indexOf(',', j) + 1;
      const v = rest.slice(j);
      push(tid, 'input:' + v + ':' + (p[2] === '1'));
      if (window.f.roOnFirst && v === 'n') { window.f.roOnFirst = false; ops.push(() => { e.readOnly = true; }); }
      if (window.f.lockOnInput) { window.f.lockOnInput = false; ops.push(() => applyProps(e, { disabled: 'true' }, [])); }
      ops.push(() => applyProps(e, { value: rewrite(v) }, []));
      if (window.f.focusOnCommit && v === '日') focusAfter.push(() => window.fields[window.f.focusOnCommit]?.e.focus());
      if (tid === 'removed' && v === '日') ops.push(() => retireView(id));
    } else if (kind === 41) {
      let j = 0; for (let n = 0; n < 3; n++) j = payload.indexOf(',', j) + 1;
      push(tid, 'change:' + payload.slice(j));
    } else if (kind === 6) {
      if (window.f.keys) push(tid, 'key:' + payload);
    } else if (kind === 74) {
      push(tid, 'start:' + payload);
      if (window.f.lockOnStart) ops.push(() => applyProps(e, { disabled: 'true' }, []));
      if (window.f.roOnStart) { window.f.roOnStart = false; ops.push(() => { e.readOnly = true; }); }
      if (window.f.focusOnStart?.[tid]) focusAfter.push(() => window.fields[window.f.focusOnStart[tid]].e.focus());
    } else if (kind === 75) {
      push(tid, 'end:' + payload);
      if (window.f.blurOnEnd) { window.f.blurOnEnd = false; focusAfter.push(() => window.fields.inPlain.e.focus()); }
      if (window.f.disableOnEnd) { window.f.disableOnEnd = false; ops.push(() => applyProps(e, { disabled: 'true' }, [])); }
      if (window.f.rwOnEnd) { window.f.rwOnEnd = false; ops.push(() => { e.readOnly = false; }); }
      if (window.f.removeOnEnd) ops.push(() => retireView(id));
    } else if (kind === 5) {
      if (window.f.blur) push(tid, 'blur');
    }
    // The batch's last op shows the log as this dispatch left it: a batch applied among its ops would be overwritten.
    const shown = window.log.join(' ');
    return Object.assign([...ops, () => { document.getElementById('shown').textContent = shown; }], { focus: focusAfter });
  };
  const bind = (tid, { tag = 'input', rewrite = v => v, compose = true } = {}) => {
    const id = nextId++, e = root.appendChild(document.createElement(tag));
    views.set(id, e);
    byId.set(id, { tid, e, rewrite });
    attach(e, id, ['input', 'change', 'key', 'blur', ...(compose ? ['compositionstart', 'compositionend'] : [])]);
    return { id, e, rewrite };
  };
  const lower = v => v.toLowerCase();
  window.log = []; window.f = {};
  window.fields = {
    in: bind('in'), inPlain: bind('inPlain', { compose: false }), ta: bind('ta', { tag: 'textarea' }),
    low: bind('low', { rewrite: lower }), lowPlain: bind('lowPlain', { rewrite: lower, compose: false }),
    removed: bind('removed'),
  };
  window.set = (t, props) => applyBatch([() => {
    const { e } = window.fields[t], set = {}, clear = [];
    if ('disabled' in props) props.disabled ? (set.disabled = 'true') : clear.push('disabled');
    if ('val' in props) set.value = props.val;
    applyProps(e, set, clear);
    if ('readonly' in props) e.readOnly = props.readonly;
  }]);
  window.adoptWasm = () => {
    const e = document.querySelector('input'), id = nextId++;
    views.set(id, e);
    byId.set(id, { tid: 'adopted', e, rewrite: v => v });
    window.fields.adopted = { id, e };
    attach(e, id, ['input', 'compositionstart', 'compositionend']);
    return { composing: composing.has(e) };
  };
  window.ready = true;
</script>`;

let server;
beforeAll(() => {
  server = Bun.serve({ hostname: '127.0.0.1', port: 0, fetch(req) {
    const p = new URL(req.url).pathname;
    if (p === '/' || p === '/adopt' || p === '/wasm') {
      const html = p === '/' ? PAGE : p === '/wasm' ? WASM_PAGE : ADOPT;
      return new Response(html, { headers: { 'Content-Type': 'text/html' } });
    }
    if (p === '/wasm/glue.js') return new Response(WASM_GLUE, { headers: { 'Content-Type': 'text/javascript' } });
    if (p === '/wasm/commit.js') return new Response(WASM_COMMIT, { headers: { 'Content-Type': 'text/javascript' } });
    if (p === '/wasm/wasm/commit.js') return new Response(WASM_COMMIT.replace("'./glue.js'", "'../glue.js'"), { headers: { 'Content-Type': 'text/javascript' } });
    if (p.startsWith('/wasm/web/') || p.startsWith('/web/') || p.startsWith('/wasm/')) {
      const rel = p.replace(/^\/wasm\/web\//, '').replace(/^\/web\//, '').replace(/^\/wasm\//, '');
      const full = resolve(WEB, rel);
      if (!full.startsWith(WEB + '/')) return new Response(null, { status: 404 });
      try {
        let src = readFileSync(full, 'utf8');
        if (rel === 'wasm/views.js') src = 'const HAS_PACKAGE_VIEWS = false, PACKAGE_VIEW_OWNERS = {};\n' + src;
        return new Response(src, { headers: { 'Content-Type': 'text/javascript' } });
      } catch { return new Response(null, { status: 404 }); }
    }
    const body = p === '/favicon.ico' ? null : moduleSource(p.slice(1));
    return body == null ? new Response(null, { status: p === '/favicon.ico' ? 204 : 404 })
      : new Response(body, { headers: { 'Content-Type': 'text/javascript' } });
  } });
});
afterAll(() => server?.stop(true));

async function inChrome(drive) {
  const suite = await cdpBrowser({ args: ['--window-size=600,400'] }), { cdp } = suite;
  try {
    const { sessionId } = await suite.page(), call = (m, p) => cdp.send(m, p, sessionId);
    const evaluate = async expression => {
      const r = await call('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
      return r.result.value;
    };
    const open = async (path = '') => {
      await readyPage(cdp, sessionId, server.url.href + path);
      await call('Emulation.setFocusEmulationEnabled', { enabled: true });
    };
    await open();
    await drive(evaluate, call, open);
  } finally { await suite.close(); }
}

const settle = ev => ev('new Promise(ok => requestAnimationFrame(() => setTimeout(() => ok([...window.log]), 0)))');
const mark = (call, text) => call('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length });
const insert = (call, text) => call('Input.insertText', { text });
const key = async (call, key, keyCode) => {
  for (const type of ['keyDown', 'keyUp']) await call('Input.dispatchKeyEvent', { type, key, code: key, windowsVirtualKeyCode: keyCode });
};
const focus = (ev, tid, props = {}, flags = {}) => ev(`(() => {
  window.f = {}; window.set(${JSON.stringify(tid)}, ${JSON.stringify(props)});
  const e = window.fields[${JSON.stringify(tid)}].e;
  e.focus(); e.setSelectionRange(e.value.length, e.value.length);
  window.f = ${JSON.stringify(flags)}; window.log = [];
})()`);
const stripComp = log => log.filter(x => !x.startsWith('start:') && !x.startsWith('end:'));

check('CDP commit, cancel, focus moves, abandoned sessions, removal and adoption match the rule', () => inChrome(async (ev, call, open) => {
  for (const tid of ['in', 'ta']) {
    await focus(ev, tid); await mark(call, 'n'); await mark(call, 'に'); await insert(call, '日');
    expect(await settle(ev)).toEqual(['start:', 'input:n:true', 'input:に:true', 'input:日:true', 'end:日']);
    await focus(ev, tid, { val: 'seed' }); await mark(call, 'に'); await mark(call, '');
    const cancelled = await settle(ev);
    expect([cancelled[0], cancelled.at(-1), cancelled.filter(x => x.startsWith('end:')).length]).toEqual(['start:seed', 'end:seed', 1]);
    expect(await ev(`window.fields[${JSON.stringify(tid)}].e.value`)).toBe('seed');
  }
  await focus(ev, 'low', { val: '' }, { blur: true }); await mark(call, 'K'); await ev('window.fields.inPlain.e.focus()');
  expect(await settle(ev)).toEqual(['start:', 'input:K:true', 'end:K', 'change:K', 'blur']);
  expect(await ev('window.fields.low.e.value')).toBe('k');
  await focus(ev, 'low', { val: '' }, { blur: true, blurOnEnd: true }); await mark(call, 'K'); await insert(call, 'K');
  expect(await settle(ev)).toEqual(['start:', 'input:K:true', 'input:K:true', 'end:K', 'change:K', 'blur']);
  expect(await ev('window.fields.low.e.value')).toBe('k');
  await focus(ev, 'in', { val: 'seed' }, { lockOnStart: true }); await mark(call, 'に');
  expect(await settle(ev)).toEqual(['start:seed', 'end:seed']);
  await focus(ev, 'in', { disabled: false }); await mark(call, 'に'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['start:seed', 'input:seedに:true', 'input:seed日:true', 'end:seed日']);
  // Focus move in compositionstart hands composing edits and end to the receiving field.
  await focus(ev, 'ta', { val: '' }); await focus(ev, 'in', { val: '' }, { blur: true, tag: true, focusOnStart: { in: 'ta' } });
  await mark(call, 'に'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['in:start:', 'in:end:', 'in:blur', 'ta:input:に:true', 'ta:input:日:true', 'ta:end:日']);
  expect(await ev('window.fields.in.e.exactComposing')).toBe(false);
  // The field that start left hears a composition the next start hands it.
  await focus(ev, 'ta', {}, { blur: true, tag: true, focusOnStart: { ta: 'in' } }); await mark(call, 'か'); await insert(call, '蚊');
  expect(await settle(ev)).toEqual(['ta:start:日', 'ta:end:日', 'ta:change:日', 'ta:blur', 'in:input:か:true', 'in:input:蚊:true', 'in:end:蚊']);
  // Focus move from committing input closes compositionend before change and consumes the late DOM end.
  await focus(ev, 'in', { val: '' }, { blur: true, focusOnCommit: 'inPlain' }); await mark(call, 'に'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['start:', 'input:に:true', 'input:日:true', 'end:日', 'change:日', 'blur']);
  // Setting readonly in compositionstart ends the composition as it begins, before a later key, edit or start.
  await focus(ev, 'in', { val: '' }, { roOnStart: true, keys: true }); await mark(call, 'に'); await key(call, 'ArrowRight', 39);
  expect(await settle(ev)).toEqual(['start:', 'end:', 'key:ArrowRight']);
  await ev('window.set("in", { readonly: false })'); await insert(call, '');
  await focus(ev, 'in', { val: '' }, { blur: true, roOnStart: true }); await mark(call, 'に');
  await ev('window.set("in", { readonly: false })'); await insert(call, '!'); await ev('window.fields.in.e.blur()');
  expect(await settle(ev)).toEqual(['start:', 'end:', 'input:!:false', 'change:!', 'blur']);
  await focus(ev, 'in', {}, { roOnStart: true }); await mark(call, 'に');
  await ev('window.set("in", { readonly: false })'); await mark(call, 'か'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['start:!', 'end:!', 'start:!', 'input:!か:true', 'input:!日:true', 'end:!日']);
  // One the app ended, and whose end gave the editing back while the browser composes on, ends once.
  await focus(ev, 'in', { val: '' }, { roOnStart: true, rwOnEnd: true }); await mark(call, 'に'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['start:', 'end:', 'input:に:true', 'input:日:true']);
  // A start that takes the field's editing ends its hold on the app's value, whether or not its end gives it back.
  for (const rwOnEnd of [false, true]) {
    await focus(ev, 'in', { val: 'seed', readonly: false }, { roOnStart: true, rwOnEnd }); await mark(call, 'に');
    await ev('window.set("in", { val: "reset" })');
    expect((await settle(ev)).slice(0, 2)).toEqual(['start:seed', 'end:seed']);
    expect(await ev('window.fields.in.e.value')).toBe('reset');
    await ev('window.set("in", { readonly: false })'); await insert(call, ''); await ev('window.fields.in.e.blur()');
  }
  // Back-to-back commit + start when compositionend blurs or disables must not leave open stuck true.
  for (const [tid, mode, extra] of [['in', { blurOnEnd: true }, ['inPlain:input:か:true']], ['ta', { disableOnEnd: true }, []]]) {
    await focus(ev, tid, { val: '', disabled: false }, { blur: true, tag: true, ...mode });
    await mark(call, 'に'); await Promise.all([insert(call, '日'), mark(call, 'か')]);
    expect(await settle(ev)).toEqual([`${tid}:start:`, `${tid}:input:に:true`, `${tid}:input:日:true`, `${tid}:end:日`, `${tid}:change:日`, `${tid}:blur`, ...extra]);
    expect(await ev(`window.fields.${tid}.e.$compose.open`)).toBe(false);
    await focus(ev, tid, { disabled: false }, { blur: true, tag: true });
    await insert(call, 'abc'); await ev(`window.fields.${tid}.e.blur()`);
    expect(await settle(ev)).toEqual([`${tid}:input:日abc:false`, `${tid}:change:日abc`, `${tid}:blur`]);
  }
  await focus(ev, 'removed', {}, { blur: true }); await mark(call, 'に'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['start:', 'input:に:true', 'input:日:true', 'change:日']);
  await open('adopt'); await ev('document.querySelector("input").focus()'); await mark(call, 'に');
  expect(await ev(`(async () => {
    const rt = await import('./rt.js'); await import('./page-checkpoint.js');
    const before = document.querySelector('input'); window.log = []; let out;
    rt.mount(root => {
      const adopting = rt.adopting(), e = rt.h(root, 'input', 0, {}, 0); out = { same: e === before, adopting };
      rt.on(e, 'input', (v, ev) => rt.commit(() => window.log.push('input:' + v + ':' + ev[8])), rt.onValue);
      for (const [k, p] of [['compositionstart', 'start:'], ['compositionend', 'end:']])
        rt.on(e, k, v => rt.commit(() => window.log.push(p + v)), rt.onComposition);
    }); return out;
  })()`)).toEqual({ same: true, adopting: true });
  await insert(call, '日'); expect(await settle(ev)).toEqual(['input:日:true', 'end:日']);
  await ev(`(() => {
    window.log = []; const e = document.querySelector('input');
    const c = (k, d) => e.dispatchEvent(new CompositionEvent(k, { bubbles: true, data: d }));
    c('compositionend', 'stray'); c('compositionstart'); e.blur(); c('compositionend', 'late');
  })()`);
  expect(await settle(ev)).toEqual(['start:日', 'end:日']);
}));

check('web wasm: CDP commit, cancel, held rewrite, focus moves, abandoned sessions, removal and adoption match web JS', () => inChrome(async (ev, call, open) => {
  await open('wasm');
  for (const tid of ['in', 'ta']) {
    await focus(ev, tid); await mark(call, 'n'); await mark(call, 'に'); await insert(call, '日');
    expect(await settle(ev)).toEqual(['start:', 'input:n:true', 'input:に:true', 'input:日:true', 'end:日']);
    await focus(ev, tid, { val: 'seed' }); await mark(call, 'に'); await mark(call, '');
    const cancelled = await settle(ev);
    expect([cancelled[0], cancelled.at(-1), cancelled.filter(x => x.startsWith('end:')).length]).toEqual(['start:seed', 'end:seed', 1]);
    expect(await ev(`window.fields[${JSON.stringify(tid)}].e.value`)).toBe('seed');
  }
  await focus(ev, 'low', { val: '' }, { blur: true }); await mark(call, 'K'); await ev('window.fields.inPlain.e.focus()');
  expect(await settle(ev)).toEqual(['start:', 'input:K:true', 'end:K', 'change:K', 'blur']);
  expect(await ev('window.fields.low.e.value')).toBe('k');
  await focus(ev, 'low', { val: '' }, { blur: true, blurOnEnd: true }); await mark(call, 'K'); await insert(call, 'K');
  expect(await settle(ev)).toEqual(['start:', 'input:K:true', 'input:K:true', 'end:K', 'change:K', 'blur']);
  expect(await ev('window.fields.low.e.value')).toBe('k');
  const shown = () => ev(`document.getElementById('shown').textContent === window.log.join(' ')`);
  await focus(ev, 'in', { val: 'seed' }, { lockOnStart: true }); await mark(call, 'に');
  expect(await settle(ev)).toEqual(['start:seed', 'end:seed']);
  expect(await shown()).toBe(true);
  // A field its input disables loses the focus once that batch has applied.
  await focus(ev, 'low', { val: '', disabled: false }, { blur: true, lockOnInput: true }); await mark(call, 'に');
  expect(await settle(ev)).toEqual(['start:', 'input:に:true', 'end:に', 'change:に', 'blur']);
  expect(await shown()).toBe(true);
  await focus(ev, 'in', { disabled: false }); await mark(call, 'に'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['start:seed', 'input:seedに:true', 'input:seed日:true', 'end:seed日']);
  await focus(ev, 'ta', { val: '' }); await focus(ev, 'in', { val: '' }, { blur: true, tag: true, focusOnStart: { in: 'ta' } });
  await mark(call, 'に'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['in:start:', 'in:end:', 'in:blur', 'ta:input:に:true', 'ta:input:日:true', 'ta:end:日']);
  await focus(ev, 'ta', {}, { blur: true, tag: true, focusOnStart: { ta: 'in' } }); await mark(call, 'か'); await insert(call, '蚊');
  expect(await settle(ev)).toEqual(['ta:start:日', 'ta:end:日', 'ta:change:日', 'ta:blur', 'in:input:か:true', 'in:input:蚊:true', 'in:end:蚊']);
  await focus(ev, 'in', { val: '' }, { blur: true, focusOnCommit: 'inPlain' }); await mark(call, 'に'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['start:', 'input:に:true', 'input:日:true', 'end:日', 'change:日', 'blur']);
  await focus(ev, 'in', { val: '' }, { roOnStart: true, keys: true }); await mark(call, 'に'); await key(call, 'ArrowRight', 39);
  expect(await settle(ev)).toEqual(['start:', 'end:', 'key:ArrowRight']);
  await ev('window.set("in", { readonly: false })'); await insert(call, '');
  await focus(ev, 'in', { val: '' }, { blur: true, roOnStart: true }); await mark(call, 'に');
  await ev('window.set("in", { readonly: false })'); await insert(call, '!'); await ev('window.fields.in.e.blur()');
  expect(await settle(ev)).toEqual(['start:', 'end:', 'input:!:false', 'change:!', 'blur']);
  await focus(ev, 'in', {}, { roOnStart: true }); await mark(call, 'に');
  await ev('window.set("in", { readonly: false })'); await mark(call, 'か'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['start:!', 'end:!', 'start:!', 'input:!か:true', 'input:!日:true', 'end:!日']);
  await focus(ev, 'in', { val: '' }, { roOnStart: true, rwOnEnd: true }); await mark(call, 'に'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['start:', 'end:', 'input:に:true', 'input:日:true']);
  // A start that takes the field's editing ends its hold on the app's value, whether or not its end gives it back.
  for (const rwOnEnd of [false, true]) {
    await focus(ev, 'in', { val: 'seed', readonly: false }, { roOnStart: true, rwOnEnd }); await mark(call, 'に');
    await ev('window.set("in", { val: "reset" })');
    expect((await settle(ev)).slice(0, 2)).toEqual(['start:seed', 'end:seed']);
    expect(await ev('window.fields.in.e.value')).toBe('reset');
    await ev('window.set("in", { readonly: false })'); await insert(call, ''); await ev('window.fields.in.e.blur()');
  }
  // Back-to-back commit + start when compositionend blurs or disables must not leave open stuck true.
  for (const [tid, mode, extra] of [['in', { blurOnEnd: true }, ['inPlain:input:か:true']], ['ta', { disableOnEnd: true }, []]]) {
    await focus(ev, tid, { val: '', disabled: false }, { blur: true, tag: true, ...mode });
    await mark(call, 'に'); await Promise.all([insert(call, '日'), mark(call, 'か')]);
    expect(await settle(ev)).toEqual([`${tid}:start:`, `${tid}:input:に:true`, `${tid}:input:日:true`, `${tid}:end:日`, `${tid}:change:日`, `${tid}:blur`, ...extra]);
    expect(await ev(`window.fields.${tid}.e.$compose.open`)).toBe(false);
    await focus(ev, tid, { disabled: false }, { blur: true, tag: true });
    await insert(call, 'abc'); await ev(`window.fields.${tid}.e.blur()`);
    expect(await settle(ev)).toEqual([`${tid}:input:日abc:false`, `${tid}:change:日abc`, `${tid}:blur`]);
  }
  await focus(ev, 'removed', {}, { blur: true }); await mark(call, 'に'); await insert(call, '日');
  expect(await settle(ev)).toEqual(['start:', 'input:に:true', 'input:日:true']);
  // One-sidedness: fields without composition handlers receive no composition events and keep held rewrites.
  await focus(ev, 'lowPlain', { val: '' }); await mark(call, 'K'); await insert(call, 'K');
  expect(await settle(ev)).toEqual(['input:K:true', 'input:K:true']);
  expect(await ev('window.fields.lowPlain.e.value')).toBe('k');
  // Mid-composition adoption on the wasm target still holds values and delivers compositionend.
  await ev(`(() => { const e = document.getElementById('exact-root').appendChild(document.createElement('input')); e.id = 'pre'; e.focus(); })()`);
  await mark(call, 'に');
  expect(await ev(`(() => {
    window.log = []; window.f = {};
    const e = document.getElementById('pre');
    const id = 999;
    return import('/wasm/glue.js').then(async ({ views, composing }) => {
      const { attach } = await import('/wasm/wasm/input.js');
      views.set(id, e);
      const prev = (await import('/wasm/glue.js')).host.wasm.exact_dispatch;
      (await import('/wasm/glue.js')).host.wasm.exact_dispatch = (vid, kind, payload) => {
        if (vid !== id) return prev(vid, kind, payload);
        if (kind === 54) window.log.push('input:' + e.value + ':' + (payload.split(',')[2] === '1'));
        if (kind === 74) window.log.push('start:' + payload);
        if (kind === 75) window.log.push('end:' + payload);
        return [];
      };
      attach(e, id, ['input', 'compositionstart', 'compositionend']);
      return { composing: composing.has(e) };
    });
  })()`)).toEqual({ composing: true });
  await insert(call, '日'); expect(await settle(ev)).toEqual(['input:日:true', 'end:日']);
  // A served document's field that composes before the runtime adopts it: the session's events replay in order.
  await ev(`(() => {
    const e = document.getElementById('exact-root').appendChild(document.createElement('input'));
    Object.assign(e.dataset, { view: '900', exactOn: 'input compositionstart compositionend' });
    e.exactHandlers = ['input', 'compositionstart', 'compositionend']; e.focus();
    return import('/web/document-glue.js').then(() => {
      window.served = [];
      window.page = globalThis.exact.documentBoot({ root: e.parentElement, views: new Map([[900, e]]), log: () => {}, dispatch: (...a) => window.served.push(a.slice(0, 3)) });
    });
  })()`);
  await mark(call, 'に');
  await ev(`window.page.hold({ ops: [{ op: 'adopt', adopted: true }] }), window.page.release(() => {}), window.page.holding`);
  await insert(call, '日'); await settle(ev);
  expect(await ev('window.served')).toEqual([[900, 74, ''], [900, 23, '日'], [900, 75, '日']]);
}));

check('web wasm: a batch that disables the focused field and writes its value: its change carries the text typed', () => inChrome(async (ev, call, open) => {
  await open('wasm');
  // The value written is the one the field had when it took the focus, after which the browser fires no `change`.
  for (const val of ['reset', '']) {
    await focus(ev, 'in', { val: '', disabled: false }, { blur: true }); await insert(call, 'draft');
    await ev(`window.set('in', { disabled: true, val: ${JSON.stringify(val)} })`);
    expect(await settle(ev)).toEqual(['input:draft:false', 'change:draft', 'blur']);
    expect(await ev('window.fields.in.e.value')).toBe(val);
  }
  // So does one a composition a start handed it ends as it blurs, whose end's batch is applied during that blur.
  await focus(ev, 'low', { val: '', disabled: false }); await focus(ev, 'in', { val: '', disabled: false }, { blur: true, tag: true, focusOnStart: { in: 'low' }, lockOnInput: true });
  await mark(call, 'K');
  expect(await settle(ev)).toEqual(['in:start:', 'in:end:', 'in:blur', 'low:input:K:true', 'low:end:K', 'low:change:K', 'low:blur']);
  expect(await ev('window.fields.low.e.value')).toBe('k');
}));

check('a served document replays the compositions its field ends before adoption in order, each with its value', () => inChrome(async (ev, call) => {
  // The boot batch writes the field the value it was served, as wasm/views.js `writeValue` does.
  const boot = (kinds = ['input', 'change', 'blur', 'key', 'compositionstart', 'compositionend']) => ev(`(() => {
    const root = document.body.appendChild(document.createElement('div')), box = root.appendChild(document.createElement('div'));
    const e = box.appendChild(document.createElement('input')), kinds = ${JSON.stringify(kinds)};
    Object.assign(e.dataset, { view: '900', exactOn: kinds.join(' ') });
    Object.assign(box.dataset, { view: '901', exactOn: 'keycapture' });
    e.exactHandlers = kinds; box.exactHandlers = ['keycapture'];
    window.field = e; window.box = box; window.other = root.appendChild(document.createElement('input')); e.focus();
    return import('/web/document-glue.js').then(() => {
      window.served = [];
      window.page = globalThis.exact.documentBoot({ root, views: new Map([[900, e], [901, box]]), log: () => {}, dispatch: (...a) => window.served.push(a.slice(0, 3)) });
      window.adopt = () => { window.page.hold({ ops: [{ op: 'adopt', adopted: true }] }); window.page.release(() => { e.value = ''; }); };
    });
  })()`);
  const replayed = async () => { await settle(ev); return ev('window.served'); };
  // The focus leaves a composing field: its end comes before its change and blur.
  await boot(); await mark(call, 'に'); await ev('window.other.focus()'); await ev('window.adopt()');
  expect(await replayed()).toEqual([[900, 74, ''], [900, 23, 'に'], [900, 75, 'に'], [900, 1, 'に'], [900, 5, '']]);
  // Adoption asked for as the composition ends waits for the end.
  await boot(); await mark(call, 'に');
  await ev(`document.activeElement.addEventListener('compositionend', () => queueMicrotask(window.adopt), { once: true })`);
  await insert(call, '日');
  expect(await replayed()).toEqual([[900, 74, ''], [900, 23, '日'], [900, 75, '日']]);
  // A commit and the next start in one turn.
  await boot(); await mark(call, 'に'); await Promise.all([insert(call, '日'), mark(call, 'か')]); await insert(call, '蚊');
  await ev('window.adopt()');
  expect(await replayed()).toEqual([[900, 74, ''], [900, 23, '日'], [900, 75, '日'], [900, 74, '日'], [900, 23, '日蚊'], [900, 75, '日蚊']]);
  // Firefox and WebKit send the committing input after compositionend, in its task; WebKit deletes the composed text first.
  await boot();
  await ev(`(() => {
    const e = document.activeElement;
    // Chromium's InputEvent takes no Input Events Level 2 type, which WebKit sends.
    const input = inputType => e.dispatchEvent(Object.defineProperty(new InputEvent('input', { bubbles: true }), 'inputType', { value: inputType }));
    e.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true })); e.value = 'に'; input('insertCompositionText');
    e.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }));
    e.value = ''; input('deleteCompositionText'); e.value = '日'; input('insertFromComposition');
    window.adopt();
  })()`);
  expect(await replayed()).toEqual([[900, 74, ''], [900, 23, '日'], [900, 75, '日']]);
  // Adoption through the field's live session, where `act(e, kind)` is what the app does as it hears each event.
  // `window.command` runs a focus command as commit.js does; `window.writeValue` writes a value as a batch does.
  const replayWith = act => ev(`(async () => {
    const { compositionSession } = await import('/web/navigation/controls.js');
    const { runFocusCommands } = await import('/web/navigation/focus.js'), glue = await import('/wasm/glue.js');
    glue.host.page = window.page;
    window.writeValue = (await import('/wasm/wasm/views.js')).writeValue;
    window.command = (name, args) => runFocusCommands([{ name, args }], { root: document, ready: true, inertAncestor: () => false, log() {}, aim: window.page.aim });
    const e = window.field, kinds = { compositionstart: 74, compositionend: 75 };
    e.$compose = compositionSession(e, { has: () => true, live: () => true, release() {}, deliver: (k, v) => { window.served.push([900, kinds[k], v]); (${act})(e, kinds[k]); } });
    e.addEventListener('blur', () => window.served.push([900, 5, '']));
    window.page.connect({ views: new Map([[900, e], [901, window.box]]), log: () => {}, dispatch: (id, kind, value) => {
      window.served.push([id, kind, value]);
      (${act})(e, kind);
    } });
    window.adopt();
  })()`);
  const composition = async () => (await replayed()).filter(([, kind]) => [74, 23, 75].includes(kind));
  // A replayed start whose handler disables the field ends the composition there, with the value the app heard, and
  // before its blur, whether the runtime blurs it in that dispatch or the browser does later; its recorded commit and
  // end replay no more.
  for (const blurs of [true, false]) {
    await boot(); await mark(call, 'に'); await insert(call, '日');
    await replayWith(`(e, kind) => { if (kind === 74) { e.disabled = true; if (${blurs}) e.blur(); } }`);
    expect(await replayed()).toEqual([[900, 74, ''], [900, 75, ''], [900, 5, '']]);
  }
  // So does one whose handler makes the field read-only, or takes the focus from a field the person left before
  // adoption, which then hears no blur. The field shows the text the app heard, and its later edits, its change
  // included, replay no more.
  await boot(); await mark(call, 'に'); await insert(call, '日');
  await replayWith(`(e, kind) => { if (kind === 74) e.readOnly = true; }`);
  expect(await replayed()).toEqual([[900, 74, ''], [900, 75, '']]);
  expect(await ev('window.field.value')).toBe('');
  // A refused composition that changed nothing, a cancellation, leaves the field's later ones to replay: here its end
  // gives the editing back. A start refused in a field already read-only keeps the value an earlier handler wrote.
  await boot(); await mark(call, 'に'); await mark(call, ''); await mark(call, 'に'); await insert(call, '日');
  await replayWith(`(e, kind) => { if (kind === 74 && !e.once) e.once = e.readOnly = true; if (kind === 75) e.readOnly = false; }`);
  expect(await composition()).toEqual([[900, 74, ''], [900, 75, ''], [900, 74, ''], [900, 23, '日'], [900, 75, '日']]);
  expect(await ev('window.field.value')).toBe('日');
  await boot(); await key(call, 'Shift', 16); await mark(call, 'に'); await insert(call, '日');
  await replayWith(`(e, kind) => { if (kind === 6) { window.writeValue(e, 'locked'); e.readOnly = true; } }`);
  expect(await composition()).toEqual([]);
  expect(await ev('window.field.value')).toBe('locked');
  await boot(); await mark(call, 'に'); await insert(call, '日'); await ev('window.field.blur()');
  await replayWith(`(e, kind) => { if (kind === 74) window.other.focus(); }`);
  expect(await replayed()).toEqual([[900, 74, ''], [900, 75, ''], [900, 5, '']]);
  expect(await ev('window.field.value')).toBe('');
  // So does a `blur()` command where the person left the field before adoption, and a focus command for the field they
  // went to, though neither moves the focus now.
  for (const [left, act] of [['document.activeElement.blur()', `command('blur', [])`], ['window.other.focus()', `command('focus', ['other'])`]]) {
    await boot(); await ev(`window.other.id = 'other'`); await mark(call, 'に'); await insert(call, '日'); await ev(left);
    await replayWith(`(e, kind) => { if (kind === 74) window.${act}; }`);
    expect(await replayed()).toEqual([[900, 74, ''], [900, 75, ''], [900, 5, '']]);
    expect(await ev('window.field.value')).toBe('');
  }
  // A start handler that writes the field a value, here the text typed, and makes it read-only keeps that value.
  await boot(); await mark(call, 'に'); await insert(call, '日');
  await replayWith(`(e, kind) => { if (kind === 74) { window.writeValue(e, '日'); e.readOnly = true; } }`);
  expect(await replayed()).toEqual([[900, 74, ''], [900, 75, '']]);
  expect(await ev('window.field.value')).toBe('日');
  // A composing key whose handler takes the focus ends it with the text the app heard, not the key's chord.
  await boot(); await mark(call, 'に'); await key(call, 'Process', 229); await insert(call, '日');
  await replayWith(`(e, kind) => { if (kind === 6) window.other.focus(); }`);
  expect(await composition()).toEqual([[900, 74, ''], [900, 23, 'に'], [900, 75, 'に']]);
  // So does an ancestor's `keycapture` handler that disables the field the person left before adoption.
  await boot(); await mark(call, 'に'); await key(call, 'Process', 229); await insert(call, '日'); await ev('window.other.focus()');
  await replayWith(`(e, kind) => { if (kind === 44) e.disabled = true; }`);
  expect(await composition()).toEqual([[900, 74, ''], [900, 23, 'に'], [900, 75, 'に']]);
  expect(await ev('window.field.value')).toBe('に');
  // A focus command that takes the focus from the field ends it, though the next gives the focus back.
  for (const act of [`command('focus', ['other']); window.command('focus', ['ed'])`, `command('blur', []); window.command('focus', ['ed'])`]) {
    await boot(); await ev(`for (const el of document.querySelectorAll('#ed, #other')) el.removeAttribute('id'); window.other.id = 'other'; window.field.id = 'ed'`);
    await mark(call, 'に'); await insert(call, '日'); await ev('window.other.focus()');
    await replayWith(`(e, kind) => { if (kind === 74) window.${act}; }`);
    expect(await replayed()).toEqual([[900, 74, ''], [900, 75, ''], [900, 5, '']]);
    expect(await ev('window.field.value')).toBe('');
  }
  // One that focuses an element that takes no focus moves nothing.
  await boot(); await ev(`Object.assign(window.box.appendChild(document.createElement('span')), { id: 'label', textContent: 'Label' })`);
  await mark(call, 'に'); await insert(call, '日');
  await replayWith(`(e, kind) => { if (kind === 74) window.command('focus', ['label']); }`);
  expect(await composition()).toEqual([[900, 74, ''], [900, 23, '日'], [900, 75, '日']]);
  // A field that hears its compositions and no `input` shows the text they left, and a key handler that takes the
  // focus ends one with the text composed so far.
  await boot(['compositionstart', 'compositionend']); await mark(call, 'に'); await insert(call, '日'); await ev('window.adopt()');
  expect(await replayed()).toEqual([[900, 74, ''], [900, 75, '日']]);
  expect(await ev('window.field.value')).toBe('日');
  await boot(['key', 'compositionstart', 'compositionend']); await mark(call, 'に'); await key(call, 'Process', 229); await insert(call, '日');
  await replayWith(`(e, kind) => { if (kind === 6) window.other.focus(); }`);
  expect(await composition()).toEqual([[900, 74, ''], [900, 75, 'に']]);
  expect(await ev('window.field.value')).toBe('に');
}));

check('one-sidedness: non-IME disable+reset, immediate post-commit insert, readonly preedit and held replacement', () => inChrome(async (ev, call) => {
  const pair = async (tids, run) => {
    const out = [];
    for (const tid of tids) { await focus(ev, tid, { val: '', disabled: false, readonly: false }); out.push(await run(tid)); }
    expect(stripComp(out[0])).toEqual(out[1]); return out[0];
  };
  expect(await pair(['in', 'inPlain'], async tid => {
    await insert(call, 'draft'); await ev(`window.set(${JSON.stringify(tid)}, { disabled: true, val: 'reset' })`); return settle(ev);
  })).toEqual(['input:draft:false', 'change:draft']);
  for (const next of ['日', '!']) expect(await pair(['in', 'inPlain'], async () => {
    await mark(call, 'n'); await mark(call, 'に'); await Promise.all([insert(call, '日'), insert(call, next)]); return settle(ev);
  })).toEqual(['start:', 'input:n:true', 'input:に:true', 'input:日:true', 'end:日', `input:日${next}:false`]);
  expect(await pair(['in', 'inPlain'], async tid => {
    await ev('window.f.roOnFirst = true'); await mark(call, 'n');
    if (tid === 'in') expect(await settle(ev)).toEqual(['start:', 'input:n:true']);
    await ev(`window.set(${JSON.stringify(tid)}, { readonly: false })`); await insert(call, '日'); return settle(ev);
  })).toEqual(['start:', 'input:n:true', 'input:日:true', 'end:日']);
  const rep = await ev(`(async () => { const out = [];
    for (const tid of ['low', 'lowPlain']) {
      const e = window.fields[tid].e; e.focus(); window.set(tid, { val: '' }); window.log = [];
      e.dispatchEvent(new CompositionEvent('compositionstart')); e.value = 'K'; e.dispatchEvent(new InputEvent('input', { data: 'K', isComposing: true }));
      e.dispatchEvent(new CompositionEvent('compositionend', { data: 'K' })); e.value = 'replacement';
      e.dispatchEvent(new InputEvent('input', { inputType: 'insertReplacementText', data: 'replacement' }));
      await new Promise(r => setTimeout(r, 0)); out.push({ log: [...window.log], value: e.value });
    } return out; })()`);
  expect(rep[0]).toEqual({ log: ['start:', 'input:K:true', 'end:K', 'input:replacement:false'], value: 'replacement' });
  expect(stripComp(rep[0].log)).toEqual(rep[1].log); expect(rep[0].value).toBe(rep[1].value);
}));

for (const engine of ['chromium', 'firefox', 'webkit']) for (const path of ['', 'wasm']) engineTest[engine](`${engine}${path ? ' (wasm)' : ''}: post-end committing input, stray end, key fence and removal on next start`, async () => {
  const browser = await suiteBrowser(engine);
  try {
    const page = await browser.newPage();
    await page.goto(server.url.href + path); await page.waitForFunction(() => window.ready === true);
    const out = await page.evaluate(async () => {
      const e = window.fields.in.e, tick = () => new Promise(r => setTimeout(r, 0));
      const comp = (k, d) => e.dispatchEvent(new CompositionEvent(k, { bubbles: true, data: d }));
      const inp = (t, init) => e.dispatchEvent(new InputEvent(t, { bubbles: true, ...init }));
      const finish = () => { comp('compositionstart'); e.value = '日'; inp('input', { isComposing: true }); comp('compositionend', '日'); };
      e.focus();
      const postEnd = async (steps, { seed = '', change = true } = {}) => {
        window.set('in', { val: seed }); window.log = [];
        comp('compositionstart'); e.value = seed + 'に'; inp('input', { data: 'に', isComposing: true, inputType: 'insertCompositionText' });
        comp('compositionend', steps.at(-1)[1]); await Promise.resolve();
        for (const [inputType, val] of steps) for (const k of ['beforeinput', 'input']) {
          if (k === 'input') e.value = val;
          const ev = new InputEvent(k, { bubbles: true, data: val }); Object.defineProperty(ev, 'inputType', { value: inputType }); e.dispatchEvent(ev);
        }
        if (change) e.dispatchEvent(new Event('change', { bubbles: true }));
        await tick(); return [...window.log];
      };
      const step = async fn => { window.log = []; fn(); await tick(); return [...window.log]; };
      return {
        firefox: await postEnd([['insertCompositionText', '日']]), webkit: await postEnd([['insertFromComposition', '日']]),
        webkitDelCancel: await postEnd([['deleteCompositionText', 'seed']], { seed: 'seed', change: false }),
        webkitDelCommit: await postEnd([['deleteCompositionText', ''], ['insertFromComposition', '日']]),
        sameTaskInsert: await step(() => {
          comp('compositionend', 'stray'); finish();
          inp('beforeinput', { inputType: 'insertText', data: '日' });
          e.value = '日日'; inp('input', { inputType: 'insertText', data: '日' });
        }),
        keyFence: await step(() => {
          window.f.keys = true; finish();
          e.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, key: 'Enter' })); window.f.keys = false;
        }),
        removedNextStart: await step(() => {
          window.f.removeOnEnd = true;
          for (const k of ['compositionstart', 'compositionend', 'compositionstart']) comp(k);
        }),
      };
    });
    expect(out).toEqual({
      firefox: ['start:', 'input:に:true', 'input:日:false', 'end:日', 'change:日'],
      webkit: ['start:', 'input:に:true', 'input:日:false', 'end:日', 'change:日'],
      webkitDelCancel: ['start:seed', 'input:seedに:true', 'input:seed:false', 'end:seed'],
      webkitDelCommit: ['start:', 'input:に:true', 'input::false', 'input:日:false', 'end:日', 'change:日'],
      sameTaskInsert: ['start:日', 'input:日:true', 'end:日', 'input:日日:false'],
      keyFence: ['start:日日', 'input:日:true', 'end:日', 'key:Enter'],
      removedNextStart: ['start:日', 'end:日'],
    });
  } finally { await browser.close(); }
}, 30000);
