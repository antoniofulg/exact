// The JS target's `autofocus` at mount (host/web-js/focus.js; LLP 1035.000 D9, LLP 1102 §3.19):
// the wasm host's focusController rule. A field mounted by a later commit takes the focus from the
// body or from the control just pressed, once; never from another focused field. The DOM is a stand-in.
import { test, expect, afterAll, mock } from 'bun:test';

mock.module('../../web-js/navigation.js', () => import('../navigation.js'));

const CANDIDATES = '[autofocus], [data-autofocus="true"]';
const field = (name, { shown = true, disabled = false, inert = false } = {}) => {
  const attrs = new Map();
  return {
    name, shown, disabled, inert, focused: 0,
    getClientRects() { return this.shown ? [{}] : []; },
    hasAttribute(k) { return k === 'inert' ? this.inert : attrs.has(k); },
    getAttribute(k) { return attrs.get(k) ?? null; },
    setAttribute(k, v) { attrs.set(k, String(v)); },
    removeAttribute(k) { attrs.delete(k); },
    toggleAttribute(k, on) { if (on) attrs.set(k, ''); else attrs.delete(k); },
    matches(sel) { return sel === ':disabled' ? this.disabled : sel === CANDIDATES && (attrs.has('autofocus') || attrs.get('data-autofocus') === 'true'); },
    focus() { this.focused++; globalThis.document.activeElement = this; },
    contains(el) { return el === this; },
  };
};
const body = { name: 'body' };
let mounted = [];
let scans = 0;
const root = { querySelectorAll: () => (scans++, mounted) };
const had = { document: Object.getOwnPropertyDescriptor(globalThis, 'document'), style: Object.getOwnPropertyDescriptor(globalThis, 'getComputedStyle') };
const listeners = {};
globalThis.document = { body, activeElement: body, getElementById: id => (id === 'exact-root' ? root : null), addEventListener: (kind, f) => { (listeners[kind] ??= []).push(f); } };
const fire = (type, target) => { for (const f of listeners[type] ?? []) f({ type, target }); };
globalThis.getComputedStyle = () => ({ visibility: 'visible' });
// Test files share one process: the stand-ins go when this file is done.
afterAll(() => {
  for (const [name, d] of [['document', had.document], ['getComputedStyle', had.style]]) {
    if (d) Object.defineProperty(globalThis, name, d); else delete globalThis[name];
  }
});
globalThis.queueMicrotask ??= (f) => Promise.resolve().then(f);
const { autofocus, bootAutofocus, autofocusProp, press, hold, within, offerAll, mayFocus, waitRows, resumeAutofocus, markOffered } = await import('../../web-js/focus.js');
// A commit that builds fields: tree.js `h` and `P` tell focus.js one may be waiting.
const mount = (...fields) => { mounted = fields; mayFocus(); };

test('a field mounted by the press takes the focus from the pressed button, once', () => {
  const start = field('start');
  mount();
  autofocus(root); // boot: nothing to focus
  start.focus(); // the tap focused its button
  const done = press(start);
  const name = field('name');
  mount(name);
  autofocus(root); // the commit the press ran
  done();
  expect(name.focused).toBe(1);
  expect(document.activeElement).toBe(name);
  autofocus(root); // a later commit: offered once
  expect(name.focused).toBe(1);
});

test('a field a view transition mounts after the press returns still takes the focus', () => {
  const start = field('start2');
  start.focus();
  const done = press(start);
  const held = hold(); // shared.js deferred the tree update to startViewTransition's callback
  done(); // the click handler returned
  const name = field('deferred');
  within(held, () => { mount(name); autofocus(root); }); // the transition's callback runs the update
  expect(document.activeElement).toBe(name);
});

test('a commit after the press has run does not take the focus from the pressed button', () => {
  const start = field('start3');
  start.focus();
  press(start)(); // the press and its own commits are done
  expect(hold()).toBe(null); // an unrelated commit deferring its update holds no press
  const late = field('late-answer'); // say a mutation's answer mounts it later
  mount(late);
  autofocus(root);
  expect(late.focused).toBe(0);
  expect(document.activeElement).toBe(start);
});

test('a key pressed while a press is held supersedes it', () => {
  const start = field('start4');
  start.focus();
  const done = press(start);
  const held = hold();
  done();
  fire('keydown', start); // the person tabs or types before the transition's update runs
  const name = field('after-key');
  within(held, () => { mount(name); autofocus(root); });
  expect(name.focused).toBe(0);
  expect(document.activeElement).toBe(start);
});

test('a held update runs with its own press: another control pressed meanwhile is not robbed', () => {
  const a = field('press-a'), b = field('press-b');
  a.focus();
  const doneA = press(a);
  const heldA = hold();
  doneA();
  fire('pointerdown', b); // the person presses another control
  b.focus();
  press(b)(); // its press ran and mounted nothing
  const late = field('a-tail');
  within(heldA, () => { mount(late); autofocus(root); }); // A's transition update runs now
  expect(late.focused).toBe(0);
  expect(document.activeElement).toBe(b);
});

test('pressing the same control again keeps the held press', () => {
  const start = field('start5');
  start.focus();
  const done = press(start);
  const held = hold();
  done();
  fire('pointerdown', start);
  const kept = field('kept');
  within(held, () => { mount(kept); autofocus(root); });
  expect(document.activeElement).toBe(kept);
});

test('a key supersedes every live press, not only the newest', () => {
  const start = field('start7');
  start.focus();
  const first = press(start);
  const held = hold(); // the first press's update waits on a view transition
  first();
  press(start)(); // the same control pressed again
  fire('keydown', start);
  const name = field('after-two-presses');
  within(held, () => { mount(name); autofocus(root); });
  expect(name.focused).toBe(0);
  expect(document.activeElement).toBe(start);
});

test('a held update that throws still lets its press go', () => {
  const start = field('start6');
  start.focus();
  const done = press(start);
  const held = hold();
  done();
  expect(() => within(held, () => { throw new Error('tail'); })).toThrow('tail');
  const after = field('after-throw');
  mount(after);
  autofocus(root); // no press is running: nothing may take the focus
  expect(after.focused).toBe(0);
});

test('a mounted field never takes the focus from another field', () => {
  const typing = field('typing');
  typing.focus();
  const late = field('late');
  mount(late);
  autofocus(root);
  expect(late.focused).toBe(0);
  expect(document.activeElement).toBe(typing);
});

test('a hidden, disabled or inert field waits, and takes the focus once it is shown', () => {
  document.activeElement = body;
  const hidden = field('hidden', { shown: false }), off = field('off', { disabled: true }), inert = field('inert', { inert: true }), shown = field('shown');
  mount(hidden, off, inert, shown);
  autofocus(root);
  expect(shown.focused).toBe(1);
  expect(hidden.focused + off.focused + inert.focused).toBe(0);
  document.activeElement = body;
  hidden.shown = true;
  autofocus(root);
  expect(hidden.focused).toBe(1);
  document.activeElement = body;
  inert.inert = false;
  autofocus(root);
  expect(inert.focused).toBe(1);
  expect(off.focused).toBe(0);
});

test('a carried restart offers every rebuilt field: none takes the focus later', () => {
  document.activeElement = body;
  const a = field('a', { shown: false }), b = field('b');
  mount(a, b);
  offerAll(root);
  a.shown = true;
  autofocus(root);
  expect(a.focused + b.focused).toBe(0);
});

test('a commit that builds no field does not look, until a field waits again', () => {
  document.activeElement = body;
  const shown = field('looked');
  mount(shown);
  autofocus(root);
  expect(shown.focused).toBe(1);
  const was = scans;
  autofocus(root); // looks once more: every field is offered
  autofocus(root);
  expect(scans - was).toBe(1);
  document.activeElement = body;
  const hidden = field('waits', { shown: false });
  mount(shown, hidden);
  autofocus(root);
  hidden.shown = true;
  autofocus(root); // the hidden field kept the commits looking
  expect(hidden.focused).toBe(1);
});

test('the boot of a rendered page leaves the focus on the body where the reader left it', () => {
  // The browser focused the served field from its `autofocus`, and the reader then left it for the body
  // (page-checkpoint.js `early`): the boot's offer does not make the autofocus again.
  document.activeElement = body;
  const served = field('served');
  mount(served);
  bootAutofocus(true, null, root);
  expect([served.focused, document.activeElement]).toEqual([0, body]);
  autofocus(root); // offered once
  expect(served.focused).toBe(0);
});

test('autofocus defers candidates behind waiting rows and keeps a boot stay across slices', () => {
  try {
    let waiting = true;
    const before = field('before'), after = field('after');
    waitRows(el => !el ? waiting : el !== before && waiting);
    // An earlier field offered with `stay` does not let `resumeAutofocus` focus a later field.
    document.activeElement = body;
    mount(before, after);
    bootAutofocus(true, null, root);
    expect([before.focused, after.focused, document.activeElement]).toEqual([0, 0, body]);
    waiting = false;
    resumeAutofocus(root);
    expect([before.focused, after.focused, document.activeElement]).toEqual([0, 0, body]);
    // A candidate behind waiting rows waits until slices adopt, and a boot `stay` still suppresses it once ready.
    waiting = true;
    const late = field('late'), tail = field('tail');
    document.activeElement = body;
    mount(tail);
    bootAutofocus(true, null, root);
    expect([tail.focused, document.activeElement]).toEqual([0, body]);
    mount(late, tail);
    waiting = false;
    resumeAutofocus(root);
    expect([late.focused, tail.focused, document.activeElement]).toEqual([0, 0, body]);
    // Without `stay`, the newly adopted earlier candidate wins over the tail candidate once rows finish.
    waiting = true;
    const second = field('second'), third = field('third');
    document.activeElement = body;
    mount(third);
    bootAutofocus(false, null, root);
    expect([third.focused, document.activeElement]).toEqual([0, body]);
    mount(second, third);
    waiting = false;
    resumeAutofocus(root);
    expect([second.focused, third.focused, document.activeElement]).toEqual([1, 0, second]);
  } finally {
    waitRows(null);
  }
});

test('boot stay suppresses all initial candidates without blocking post-boot mounts while slices wait', () => {
  try {
    let waiting = false, booting = true;
    const waitingSet = new Set();
    waitRows(
      (el, inside) => !el ? waiting : inside ? waitingSet.has(el) : (waitingSet.size > 0 && waiting),
      () => booting,
    );
    // Two initial candidates under `stay`: a later commit (e.g. replayed `input`) does not focus the second.
    const first = field('first'), second = field('second');
    autofocusProp(first, true);
    autofocusProp(second, true);
    booting = false;
    document.activeElement = body;
    mount(first, second);
    bootAutofocus(true, null, root);
    autofocus(root);
    expect([first.focused, second.focused, document.activeElement]).toEqual([0, 0, body]);

    // While rows still wait under `stay`, a post-boot mount before or after the waiting list takes focus without
    // clearing boot suppression for the waiting boot candidates.
    for (const after of [false, true]) {
      booting = true;
      const bootHidden = field('boot-hidden', { shown: false }), bootRow = field('boot-row');
      autofocusProp(bootHidden, true);
      booting = false;
      waiting = true;
      waitingSet.clear();
      waitingSet.add(bootRow);
      document.activeElement = body;
      mount(bootHidden, bootRow);
      bootAutofocus(true, null, root);
      // A post-boot commit mounts `search` (before or after the waiting list) with no pointer press (`by === null`).
      const search = field('search');
      autofocusProp(search, true);
      mount(...(after ? [bootHidden, bootRow, search] : [bootHidden, search, bootRow]));
      autofocus(root);
      expect([after, search.focused, bootRow.focused, document.activeElement]).toEqual([after, 1, 0, search]);
      // Even after `search` blurs before slices finish, adopting `bootRow` still suppresses `bootRow`.
      document.activeElement = body;
      booting = true;
      autofocusProp(bootRow, true);
      booting = false;
      waitingSet.delete(bootRow);
      waiting = false;
      resumeAutofocus(root);
      expect([after, bootRow.focused, document.activeElement]).toEqual([after, 0, body]);
      // A boot field that was hidden at boot is not permanently suppressed once shown later.
      bootHidden.shown = true;
      autofocus(root);
      expect([after, bootHidden.focused, document.activeElement]).toEqual([after, 1, bootHidden]);
    }
  } finally {
    waitRows(null);
  }
});

test('boot with active focus on a non-body element suppresses deferred boot candidates and respects markOffered', () => {
  try {
    let waiting = true, booting = true;
    const waitingSet = new Set();
    waitRows(
      (el, inside) => !el ? waiting : inside ? waitingSet.has(el) : waiting,
      () => booting,
    );
    // Focus already rests on `other` at boot while `late` waits in a pending row; blurring `other` before slices
    // finish does not let `resumeAutofocus` focus `late`.
    const other = field('other'), late = field('late');
    booting = false;
    waitingSet.add(late);
    document.activeElement = other;
    mount(late);
    bootAutofocus(false, null, root);
    document.activeElement = body;
    booting = true;
    autofocusProp(late, true);
    booting = false;
    waitingSet.delete(late);
    waiting = false;
    resumeAutofocus(root);
    expect([late.focused, document.activeElement]).toEqual([0, body]);

    // An arrived `[autofocus]` field marked offered (e.g. `arrive()` or `keep()`) cannot re-focus if its handler blurs.
    const arrived = field('arrived');
    arrived.toggleAttribute('autofocus', true);
    markOffered(arrived);
    document.activeElement = body;
    mount(arrived);
    autofocus(root);
    expect([arrived.focused, document.activeElement]).toEqual([0, body]);
  } finally {
    waitRows(null);
  }
});

test('the focus reaching a field marks an autofocus field offered and ends a waiting boot offer', () => {
  try {
    let waiting = true;
    const plain = field('plain'), late = field('late'), tail = field('tail');
    waitRows(el => !el ? waiting : el !== plain && waiting);
    // A field that is no candidate yet keeps its offer: a press that makes its `autofocus` true focuses it.
    markOffered(plain);
    const button = field('button');
    document.activeElement = button;
    const done = press(button);
    autofocusProp(plain, true);
    mount(plain);
    autofocus(root);
    done();
    expect([plain.focused, document.activeElement]).toEqual([1, plain]);
    // The boot's offer waits behind rows; the reader's focus reaches `late` (page-checkpoint.js `reach`), whose handler
    // then leaves the focus for the body: once the rows adopt, the offer focuses neither `late` again nor `tail`.
    document.activeElement = body;
    mount(late, tail);
    bootAutofocus(false, null, root);
    expect([late.focused, tail.focused]).toEqual([0, 0]);
    late.toggleAttribute('autofocus', true);
    markOffered(late);
    waiting = false;
    resumeAutofocus(root);
    expect([late.focused, tail.focused, document.activeElement]).toEqual([0, 0, body]);
  } finally {
    waitRows(null);
  }
});

test('the boot offer delivers the arrival the page module heard only where it lands on that field', () => {
  try {
    let waiting = true;
    const row = field('row'), heard = field('heard');
    waitRows(el => !el ? waiting : el === heard && waiting);
    const took = [];
    const take = el => (took.push(el.name), el === heard && (document.activeElement = el, true));
    // The offer waits behind rows; once they adopt, the earlier row's field wins and takes the runtime's own focus.
    document.activeElement = body;
    mount(heard);
    bootAutofocus(false, take, root);
    expect([took, heard.focused]).toEqual([[], 0]);
    mount(row, heard);
    waiting = false;
    resumeAutofocus(root);
    expect([took, row.focused, heard.focused, document.activeElement]).toEqual([['row'], 1, 0, row]);
    // Where the offer lands on the heard field, `take` delivers it instead of a second focus of the runtime's own.
    const again = field('again');
    document.activeElement = body;
    mount(again, heard);
    bootAutofocus(false, el => (took.push(el.name), el === again && (document.activeElement = el, true)), root);
    expect([took, again.focused, document.activeElement]).toEqual([['row', 'again'], 0, again]);
  } finally {
    waitRows(null);
  }
});

test('markOffered classifies already-adopted unfocusable candidates into postBoot before a press enables them', () => {
  try {
    let waiting = true, booting = true;
    waitRows((el, inside) => !el ? waiting : inside ? false : waiting, () => booting);
    const go = field('go'), tail = field('tail', { disabled: true });
    autofocusProp(tail, true);
    booting = false;
    document.activeElement = body;
    mount(tail);
    bootAutofocus(false, null, root);
    go.focus();
    markOffered(go);
    const done = press(go);
    tail.disabled = false;
    autofocus(root);
    done();
    expect([tail.focused, document.activeElement]).toEqual([1, tail]);
  } finally {
    waitRows(null);
  }
});

test('a background adoption slice under boot suppression does not steal focus from body to a post-boot candidate', () => {
  try {
    let waiting = true, booting = true;
    waitRows((el, inside) => !el ? waiting : inside ? false : waiting, () => booting);
    const first = field('first');
    autofocusProp(first, true);
    booting = false;
    document.activeElement = body;
    mount(first);
    bootAutofocus(true, null, root);
    const a = field('a'), b = field('b');
    autofocusProp(a, true);
    autofocusProp(b, true);
    mount(first, a, b);
    autofocus(root);
    expect([a.focused, b.focused, document.activeElement]).toEqual([1, 0, a]);
    document.activeElement = body;
    resumeAutofocus(root);
    expect([b.focused, document.activeElement]).toEqual([0, body]);
  } finally {
    waitRows(null);
  }
});

test('autofocus delivers a waiting boot offer via take when a commit unblocks it, and suppresses only on post-boot preemption', () => {
  try {
    let waiting = true, booting = true;
    const waitingSet = new Set();
    waitRows((el, inside) => !el ? waiting : inside ? waitingSet.has(el) : waiting, () => booting);
    // A commit shrinking/removing the waiting list unblocks boot candidate `third`: `autofocus()` delivers `take(third)`.
    const third = field('third');
    autofocusProp(third, true);
    booting = false;
    document.activeElement = body;
    mount(third);
    const took = [];
    bootAutofocus(false, el => (took.push(el.name), el === third && (document.activeElement = el, true)), root);
    expect([took, third.focused, document.activeElement]).toEqual([[], 0, body]);
    waiting = false;
    autofocus(root);
    expect([took, third.focused, document.activeElement]).toEqual([['third'], 0, third]);

    // When `active` is neither `body` nor `by`, unblocking a boot candidate still clears `bootMode` and `take`.
    waiting = true;
    booting = true;
    const fourth = field('fourth'), fifth = field('fifth'), other = field('other');
    autofocusProp(fourth, true);
    autofocusProp(fifth, true);
    booting = false;
    document.activeElement = body;
    mount(fourth, fifth);
    bootAutofocus(false, el => (took.push(el.name), true), root);
    document.activeElement = other;
    waiting = false;
    autofocus(root);
    document.activeElement = body;
    resumeAutofocus(root);
    expect([took, fourth.focused, fifth.focused, document.activeElement]).toEqual([['third'], 0, 0, body]);

    // A post-boot candidate preempting a waiting boot offer calls `endBootOffer` instead of `take`.
    waiting = true;
    booting = true;
    const bootField = field('boot-field');
    autofocusProp(bootField, true);
    booting = false;
    waitingSet.add(bootField);
    document.activeElement = body;
    mount(bootField);
    bootAutofocus(false, el => (took.push(el.name), true), root);
    const post = field('post');
    autofocusProp(post, true);
    mount(bootField, post);
    autofocus(root);
    expect([took, post.focused, document.activeElement]).toEqual([['third'], 1, post]);
    document.activeElement = body;
    waitingSet.delete(bootField);
    waiting = false;
    resumeAutofocus(root);
    expect([bootField.focused, document.activeElement]).toEqual([0, body]);
  } finally {
    waitRows(null);
  }
});
