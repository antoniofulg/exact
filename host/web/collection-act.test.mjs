// LLP 1123 D6: web collection report writers encode `CollectionFill::act` in flag bit 10 (1024)
// for reader-driven scrolls while keeping it outside sent-state deduplication.
import { test, expect } from 'bun:test';
import { collectionBytes, collectionController } from './collection-glue.js';

const flagsOf = bytes => new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(92, true);

test('collectionBytes encodes CollectionFill::act in flag bit 10', () => {
  const feedback = {
    view: 1,
    revision: '1',
    scroll_sequence: '1',
    offset: 80,
    port_cross: 320,
    port_main: 180,
    cross: 320,
    padding: [0, 0],
    focus_view: null,
    interaction_view: null,
    measurements: [{ view: 2, epoch: '1', size: 40 }],
  };
  expect(flagsOf(collectionBytes(feedback)) & 1024).toBe(0);
  expect(flagsOf(collectionBytes(feedback, { act: false })) & 1024).toBe(0);
  expect(flagsOf(collectionBytes(feedback, { act: true })) & 1024).toBe(1024);
  expect(flagsOf(collectionBytes(feedback, { ancestorMoving: true, scrolling: true, act: true }))).toBe(1 | 32 | 1024);
});

test('collectionController marks act bit 10 only on reader scroll moves and not on initial layout or jumps', () => {
  const listeners = new Map();
  const makeTarget = () => ({
    addEventListener(type, fn) { (listeners.get(type) ?? listeners.set(type, []).get(type)).push(fn); },
    removeEventListener(type, fn) { const list = listeners.get(type); if (list) { const i = list.indexOf(fn); if (i >= 0) list.splice(i, 1); } },
    dispatch(type) { for (const fn of [...(listeners.get(type) ?? [])]) fn({ target: this, type }); },
  });
  const docTarget = makeTarget();
  const port = Object.assign(makeTarget(), {
    isConnected: true,
    scrollTop: 0,
    scrollLeft: 0,
    scrollHeight: 1000,
    scrollWidth: 300,
    clientHeight: 200,
    clientWidth: 300,
    clientTop: 0,
    clientLeft: 0,
    style: { overflowY: 'scroll', overflowAnchor: '' },
    contains(child) { return child === port || child === rowEl; },
    getClientRects: () => [{ top: 0, bottom: 200, left: 0, right: 300, width: 300, height: 200 }],
    getBoundingClientRect: () => ({ top: 0, bottom: 200, left: 0, right: 300, width: 300, height: 200 }),
    scrollTo({ top }) { if (top != null) this.scrollTop = top; },
  });
  const rowEl = {
    isConnected: true,
    parentElement: port,
    style: {},
    contains: () => false,
    getClientRects: () => [{ top: 0, bottom: 40, left: 0, right: 300, width: 300, height: 40 }],
    getBoundingClientRect: () => ({ top: -port.scrollTop, bottom: 40 - port.scrollTop, left: 0, right: 300, width: 300, height: 40 }),
  };
  const doc = Object.assign(docTarget, {
    scrollingElement: {},
    body: {},
    documentElement: { clientHeight: 200, clientWidth: 300 },
    defaultView: { addEventListener() {}, removeEventListener() {}, scrollTo() {} },
  });
  const root = Object.assign(makeTarget(), { ownerDocument: doc });
  const prior = {
    getComputedStyle: globalThis.getComputedStyle,
    ResizeObserver: globalThis.ResizeObserver,
    MutationObserver: globalThis.MutationObserver,
  };
  const frames = [];
  const sent = [];
  let now = 0;
  try {
    globalThis.getComputedStyle = el => el === port
      ? { overflowY: 'scroll', overflowX: 'visible', paddingTop: '0px', paddingBottom: '0px', paddingLeft: '0px', paddingRight: '0px', display: 'block' }
      : { display: 'block' };
    globalThis.ResizeObserver = class { observe() {} unobserve() {} disconnect() {} };
    globalThis.MutationObserver = class { observe() {} disconnect() {} takeRecords() { return []; } };
    const views = new Map([[1, port], [2, rowEl]]);
    const ctrl = collectionController({
      root,
      views,
      markActs: true,
      requestFrame: fn => { frames.push(fn); return frames.length; },
      cancelFrame: () => {},
      now: () => (now += 16),
      setTimer: () => 1,
      clearTimer: () => {},
      report(bytes, facts, fill) {
        sent.push({ flags: flagsOf(bytes), offset: facts.offset, act: fill.act });
        return true;
      },
    });
    const flush = () => { for (const fn of frames.splice(0)) fn(); };
    const snap = {
      view: 1,
      axis: 'y',
      revision: '1',
      scrollSequence: '0',
      count: 25,
      totalExtent: 1000,
      rows: [{ view: 2, root: 2, index: 0, start: 0, size: 40, epoch: '1', measured: true }],
      pending: false,
      correction: null,
    };
    // Initial commit/report is not a person act
    ctrl.commit([snap]);
    flush();
    expect(sent.length).toBe(1);
    expect(sent[0].act).toBe(false);
    expect(sent[0].flags & 1024).toBe(0);

    // Reader scrolls the port -> bit 10 is set on the resulting report
    port.scrollTop = 160;
    port.dispatch('scroll');
    flush();
    expect(sent.length).toBe(2);
    expect(sent[1].offset).toBe(160);
    expect(sent[1].act).toBe(true);
    expect(sent[1].flags & 1024).toBe(1024);

    // Unchanged follow-up produces no redundant report (`act` stays outside sent-state deduplication)
    flush();
    expect(sent.length).toBe(2);

    // Programmatic jump leaves bit 10 clear
    ctrl.jump(1, 320);
    flush();
    expect(sent.length).toBe(3);
    expect(sent[2].offset).toBe(320);
    expect(sent[2].act).toBe(false);
    expect(sent[2].flags & 1024).toBe(0);
  } finally {
    Object.assign(globalThis, prior);
  }
});
