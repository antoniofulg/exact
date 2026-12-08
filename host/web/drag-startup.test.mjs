// Pre-glue startup drop-verdict guard unit tests (LLP 1094.002 D1–D4).
import { test, expect } from 'bun:test';
import { installPreGlueDropGuard, receive, stopPreGlueDropGuard } from './drag-in.js';

test('pre-glue drop verdict guard blocks mounted dropAccept="none" field before documents-glue loads and hands off cleanly', () => {
  const registered = new Map();
  const doc = {
    addEventListener(type, fn, opts) {
      registered.set(type, fn);
      opts?.signal?.addEventListener('abort', () => {
        if (registered.get(type) === fn) registered.delete(type);
      });
    },
  };
  const field = {
    localName: 'input',
    isConnected: true,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'none' : null),
    closest: (sel) => (sel.includes('input') ? field : null),
    contains: (el) => el === field,
    exactDrop: { allowed: () => true, capture: () => '1,1' },
    parentNode: null,
  };
  installPreGlueDropGuard(doc);
  expect([...registered.keys()].sort()).toEqual(['dragend', 'dragenter', 'dragleave', 'dragover', 'drop']);

  const makeEv = () => ({
    isTrusted: true,
    target: field,
    defaultPrevented: false,
    stopped: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this.stopped = true; },
    dataTransfer: {
      types: ['text/plain'],
      items: [{ kind: 'string', type: 'text/plain' }],
      effectAllowed: 'copy',
      dropEffect: 'copy',
      getData: () => 'blocked',
    },
  });
  const overEv = makeEv();
  registered.get('dragover')(overEv);
  expect([overEv.defaultPrevented, overEv.dataTransfer.dropEffect]).toEqual([true, 'none']);
  const dropEv = makeEv();
  registered.get('drop')(dropEv);
  expect([dropEv.defaultPrevented, dropEv.stopped, dropEv.dataTransfer.dropEffect]).toEqual([true, true, 'none']);

  // Once documents-glue takes over, the pre-glue listeners are aborted and re-installing is a no-op.
  stopPreGlueDropGuard(doc);
  expect(registered.size).toBe(0);
  installPreGlueDropGuard(doc);
  expect(registered.size).toBe(0);
});

test('pre-glue pending drop holds newer dragenter until settlement and fires dragleave on target retirement', async () => {
  const registered = new Map();
  const doc = {
    addEventListener(type, fn, opts) {
      registered.set(type, fn);
      opts?.signal?.addEventListener('abort', () => {
        if (registered.get(type) === fn) registered.delete(type);
      });
    },
  };
  const log = [];
  const zone = {
    localName: 'div',
    isConnected: true,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'files' : null),
    closest: () => null,
    contains: (el) => el === zone,
    exactDrop: { allowed: () => true, capture: () => '1,1' },
    exactEarlyDrags: {
      allowed: () => true,
      capture: () => '1,1',
      kinds: new Map([
        ['dragenter', () => log.push('enter')],
        ['dragleave', () => log.push('leave')],
      ]),
    },
    parentNode: null,
  };
  installPreGlueDropGuard(doc);
  const makeEv = () => ({
    isTrusted: true,
    target: zone,
    clientX: 10,
    clientY: 10,
    defaultPrevented: false,
    stopped: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this.stopped = true; },
    dataTransfer: {
      types: ['Files'],
      items: [{ kind: 'file', type: 'text/plain' }],
      files: [{ name: 'a.txt', type: 'text/plain' }],
      effectAllowed: 'copy',
      dropEffect: 'copy',
    },
  });

  // First drag enters and claims an async pending drop.
  registered.get('dragenter')(makeEv());
  expect(log).toEqual(['enter']);
  const dropEv = makeEv();
  registered.get('drop')(dropEv);
  dropEv.exactTaken = true;
  const stillWaiting = dropEv.exactWaits();
  expect(stillWaiting()).toBe(true);

  // A second drag entering while the first drop is still pending must be held (no duplicate enter yet).
  registered.get('dragenter')(makeEv());
  expect(log).toEqual(['enter']);

  // Settling the first drop releases the held second enter.
  dropEv.exactLands();
  expect(log).toEqual(['enter', 'enter']);

  // Claim a second pending drop and retire the target before it settles: dragleave must fire via microtask.
  const dropEv2 = makeEv();
  registered.get('drop')(dropEv2);
  dropEv2.exactTaken = true;
  dropEv2.exactWaits();
  zone.exactRetired = true;
  globalThis[Symbol.for('exact.retireEarlyDrag')](zone);
  await Promise.resolve();
  expect(log).toEqual(['enter', 'enter', 'leave']);

  stopPreGlueDropGuard(doc);
});

test('pre-glue target first entered at release retiring itself in dragenter still receives its owed dragleave', async () => {
  const registered = new Map();
  const doc = {
    addEventListener(type, fn, opts) {
      registered.set(type, fn);
      opts?.signal?.addEventListener('abort', () => {
        if (registered.get(type) === fn) registered.delete(type);
      });
    },
  };
  const log = [];
  const parent = {
    localName: 'div',
    isConnected: true,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'text/plain' : null),
    closest: () => null,
    contains: (el) => el === parent || el === child,
    exactDrop: { allowed: () => true, capture: () => '1,1' },
    exactEarlyDrags: {
      allowed: () => true,
      capture: () => '1,1',
      kinds: new Map([
        ['dragenter', () => log.push('parent:enter')],
        ['dragleave', () => log.push('parent:leave')],
      ]),
    },
    parentNode: null,
  };
  let childEnabled = false;
  const child = {
    localName: 'div',
    isConnected: true,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'text/plain' : null),
    closest: () => null,
    contains: (el) => el === child,
    exactDrop: { allowed: () => childEnabled, capture: () => '2,2' },
    exactEarlyDrags: {
      allowed: () => childEnabled,
      capture: () => '2,2',
      kinds: new Map([
        ['dragenter', (e) => {
          log.push(['child:enter', e.clientX, e.clientY]);
          child.exactRetired = true;
          globalThis[Symbol.for('exact.retireEarlyDrag')](child);
        }],
        ['dragleave', (e) => log.push(['child:leave', e?.clientX ?? null, e?.clientY ?? null])],
      ]),
    },
    parentNode: parent,
  };
  installPreGlueDropGuard(doc);
  const makeEv = (target, clientX = 10, clientY = 10) => ({
    isTrusted: true,
    target,
    clientX,
    clientY,
    defaultPrevented: false,
    stopped: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this.stopped = true; },
    dataTransfer: {
      types: ['text/plain'],
      items: [{ kind: 'string', type: 'text/plain' }],
      effectAllowed: 'copy',
      dropEffect: 'copy',
      getData: () => 'hi',
    },
  });
  registered.get('dragenter')(makeEv(child, 10, 10));
  expect(log).toEqual(['parent:enter']);
  childEnabled = true;
  const dropEv = makeEv(child, 42, 77);
  registered.get('drop')(dropEv);
  await Promise.resolve();
  expect(log).toEqual(['parent:enter', ['child:enter', 42, 77], ['child:leave', 42, 77]]);
  dropEv.exactLeave();
  expect(log).toEqual(['parent:enter', ['child:enter', 42, 77], ['child:leave', 42, 77], 'parent:leave']);

  // Also verify zero-prior-hover release retirement still passes a non-null leave record with drop coordinates.
  child.exactRetired = false;
  log.length = 0;
  registered.get('drop')(makeEv(child, 88, 99));
  await Promise.resolve();
  expect(log).toEqual([['child:enter', 88, 99], ['child:leave', 88, 99]]);
  stopPreGlueDropGuard(doc);
});

test('pre-glue release captures offsets before layout shift and includes newly-eligible non-dropAccept ancestors', async () => {
  const registered = new Map();
  const doc = {
    addEventListener(type, fn, opts) {
      registered.set(type, fn);
      opts?.signal?.addEventListener('abort', () => {
        if (registered.get(type) === fn) registered.delete(type);
      });
    },
  };
  let shiftX = 0;
  const log = [];
  const cap = (e) => `${e.clientX - shiftX},${e.clientY}`;
  const outer = {
    localName: 'div',
    isConnected: true,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'text/plain' : null),
    hasAttribute: (k) => k === 'data-dropaccept',
    closest: () => null,
    contains: (el) => el === outer || el === observer || el === child,
    exactDrop: { allowed: () => true, capture: cap },
    exactEarlyDrags: {
      allowed: () => true,
      capture: cap,
      kinds: new Map([
        ['dragenter', (e) => log.push(`outer:enter:${e.exactLine}`)],
        ['dragleave', (e) => log.push(`outer:leave:${e.exactLine}`)],
      ]),
    },
    parentNode: null,
  };
  let enabled = false;
  const observer = {
    localName: 'div',
    isConnected: true,
    getAttribute: () => null,
    hasAttribute: () => false,
    closest: () => null,
    contains: (el) => el === observer || el === child,
    exactEarlyDrags: {
      allowed: () => enabled,
      capture: cap,
      kinds: new Map([
        ['dragenter', (e) => log.push(`observer:enter:${e.exactLine}`)],
        ['dragleave', (e) => log.push(`observer:leave:${e.exactLine}`)],
      ]),
    },
    parentNode: outer,
  };
  const child = {
    localName: 'div',
    isConnected: true,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'text/plain' : null),
    hasAttribute: (k) => k === 'data-dropaccept',
    closest: () => null,
    contains: (el) => el === child,
    exactDrop: { allowed: () => enabled, capture: cap },
    exactEarlyDrags: {
      allowed: () => enabled,
      capture: cap,
      kinds: new Map([
        ['dragenter', (e) => {
          log.push(`child:enter:${e.exactLine}`);
          shiftX = 40;
          child.exactRetired = true;
          globalThis[Symbol.for('exact.retireEarlyDrag')](child);
        }],
        ['dragleave', (e) => log.push(`child:leave:${e.exactLine}`)],
      ]),
    },
    parentNode: observer,
  };
  installPreGlueDropGuard(doc);
  const makeEv = (x, y) => ({
    isTrusted: true,
    target: child,
    clientX: x,
    clientY: y,
    defaultPrevented: false,
    stopped: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this.stopped = true; },
    dataTransfer: {
      types: ['text/plain'],
      items: [{ kind: 'string', type: 'text/plain' }],
      effectAllowed: 'copy',
      dropEffect: 'copy',
      getData: () => 'review',
    },
  });
  registered.get('dragenter')(makeEv(56, 24));
  enabled = true;
  const dropEv = makeEv(60, 30);
  registered.get('drop')(dropEv);
  await Promise.resolve();
  dropEv.exactLeave();
  expect(log).toEqual([
    'outer:enter:56,24',
    'child:enter:60,30',
    'observer:enter:60,30',
    'child:leave:60,30',
    'observer:leave:60,30',
    'outer:leave:60,30',
  ]);
  expect(dropEv.exactDropAt.line).toBe('60,30');
  stopPreGlueDropGuard(doc);
});

test('pre-glue native-field cancel defers ancestor dragleave until after drop dispatch so native text insertion succeeds', async () => {
  const registered = new Map();
  const doc = {
    addEventListener(type, fn, opts) {
      registered.set(type, fn);
      opts?.signal?.addEventListener('abort', () => {
        if (registered.get(type) === fn) registered.delete(type);
      });
    },
  };
  const log = [];
  let fieldDisabled = false;
  const anc = {
    localName: 'div',
    isConnected: true,
    getAttribute: () => null,
    hasAttribute: () => false,
    closest: () => null,
    contains: (el) => el === anc || el === field,
    exactEarlyDrags: {
      allowed: () => true,
      capture: () => '5,5',
      kinds: new Map([
        ['dragenter', () => log.push('anc:enter')],
        ['dragleave', () => { fieldDisabled = true; log.push('anc:leave'); }],
      ]),
    },
    parentNode: null,
  };
  const field = {
    localName: 'input',
    isConnected: true,
    getAttribute: () => null,
    hasAttribute: () => false,
    closest: (sel) => (sel.includes('input') ? field : null),
    contains: (el) => el === field,
    parentNode: anc,
  };
  installPreGlueDropGuard(doc);
  const ev = {
    isTrusted: true,
    target: field,
    clientX: 10,
    clientY: 10,
    defaultPrevented: false,
    stopped: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this.stopped = true; },
    dataTransfer: {
      types: ['text/plain'],
      items: [{ kind: 'string', type: 'text/plain' }],
      effectAllowed: 'copy',
      dropEffect: 'copy',
      getData: () => 'native-text',
    },
  };
  registered.get('drop')(ev);
  // Synchronously during drop dispatch, native field must still be enabled (leave deferred to setTimeout).
  expect(log).toEqual(['anc:enter']);
  expect(fieldDisabled).toBe(false);
  expect(ev.defaultPrevented).toBe(false);
  await new Promise((r) => setTimeout(r, 0));
  expect(log).toEqual(['anc:enter', 'anc:leave']);
  expect(fieldDisabled).toBe(true);

  // Also verify an ancestor that provisionally accepted a mixed text/custom drag during hover and loses ownership
  // via `dropReject` at release defers its crossing `dragleave` until after native text insertion completes.
  fieldDisabled = false;
  log.length = 0;
  const provAnc = {
    localName: 'div',
    isConnected: true,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/landmark' : k === 'data-dropreject' ? '1002\n' : null),
    hasAttribute: (k) => k === 'data-dropaccept' || k === 'data-dropreject',
    closest: () => null,
    contains: (el) => el === provAnc || el === provField,
    exactDrop: { allowed: () => true, capture: () => '5,5' },
    exactEarlyDrags: {
      allowed: () => true,
      capture: () => '5,5',
      kinds: new Map([
        ['dragenter', () => log.push('prov:enter')],
        ['dragleave', () => { fieldDisabled = true; log.push('prov:leave'); }],
      ]),
    },
    parentNode: null,
  };
  const provField = {
    localName: 'input',
    isConnected: true,
    getAttribute: () => null,
    hasAttribute: () => false,
    closest: (sel) => (sel.includes('input') ? provField : null),
    contains: (el) => el === provField,
    parentNode: provAnc,
  };
  const mixedEv = () => ({
    isTrusted: true,
    target: provField,
    clientX: 10,
    clientY: 10,
    defaultPrevented: false,
    stopped: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this.stopped = true; },
    dataTransfer: {
      types: ['text/plain', 'x-exact/landmark'],
      items: [{ kind: 'string', type: 'text/plain' }, { kind: 'string', type: 'x-exact/landmark' }],
      effectAllowed: 'copy',
      dropEffect: 'copy',
      getData: (t) => (t === 'x-exact/landmark' ? '1002' : 'native-text'),
    },
  });
  registered.get('dragenter')(mixedEv());
  expect(log).toEqual(['prov:enter']);
  const dropMixed = mixedEv();
  registered.get('drop')(dropMixed);
  expect(log).toEqual(['prov:enter']);
  expect(fieldDisabled).toBe(false);
  expect(dropMixed.defaultPrevented).toBe(false);
  await new Promise((r) => setTimeout(r, 0));
  expect(log).toEqual(['prov:enter', 'prov:leave']);
  expect(fieldDisabled).toBe(true);
  stopPreGlueDropGuard(doc);
});

test('installPreGlueDropGuard re-evaluates held dragenter, keeps Cancel dropEffect, and shares release e.types', async () => {
  const registered = new Map();
  let curHit = null;
  const doc = {
    addEventListener(type, fn) { registered.set(type, fn); },
    elementFromPoint: () => curHit,
  };
  installPreGlueDropGuard(doc);
  try {
    // 1. Plain-text dragenter over editable field beneath unfiltered ancestor preserves browser dropEffect="copy".
    const hoverLog = [];
    const anc = {
      localName: 'div',
      isConnected: true,
      getAttribute: () => null,
      hasAttribute: () => false,
      closest: () => null,
      contains: (el) => el === anc || el === field,
      exactEarlyDrags: {
        allowed: () => true,
        capture: () => '1,1',
        kinds: new Map([['dragenter', () => hoverLog.push('anc:enter')]]),
      },
      parentNode: null,
    };
    const field = {
      localName: 'input',
      isConnected: true,
      getAttribute: () => null,
      hasAttribute: () => false,
      closest: (sel) => (sel.includes('input') ? field : null),
      contains: (el) => el === field,
      parentNode: anc,
    };
    const cancelEv = {
      isTrusted: true,
      target: field,
      clientX: 4,
      clientY: 4,
      defaultPrevented: false,
      preventDefault() { this.defaultPrevented = true; },
      dataTransfer: {
        types: ['text/plain'],
        items: [{ kind: 'string', type: 'text/plain' }],
        effectAllowed: 'copy',
        dropEffect: 'copy',
      },
    };
    registered.get('dragenter')(cancelEv);
    expect(hoverLog).toEqual(['anc:enter']);
    expect(cancelEv.defaultPrevented).toBe(false);
    expect(cancelEv.dataTransfer.dropEffect).toBe('copy');
    registered.get('dragend')({});

    // 2. Hidden-MIME hover resolving to sample.pdf at release gives both departing child and unfiltered parent identical e.types.
    const leaveTypes = [];
    const parent = {
      localName: 'div',
      isConnected: true,
      getAttribute: () => null,
      hasAttribute: () => false,
      closest: () => null,
      contains: (el) => el === parent || el === child,
      exactEarlyDrags: {
        allowed: () => true,
        capture: () => '2,2',
        kinds: new Map([
          ['dragenter', () => {}],
          ['dragleave', (e) => leaveTypes.push(['parent', e.exactTypes])],
        ]),
      },
      parentNode: null,
    };
    const child = {
      localName: 'div',
      isConnected: true,
      getAttribute: (k) => (k === 'data-dropaccept' ? 'image/*' : null),
      hasAttribute: (k) => k === 'data-dropaccept',
      closest: () => null,
      contains: (el) => el === child,
      exactDrop: { allowed: () => true, capture: () => '2,2' },
      exactEarlyDrags: {
        allowed: () => true,
        capture: () => '2,2',
        kinds: new Map([
          ['dragenter', () => {}],
          ['dragleave', (e) => leaveTypes.push(['child', e.exactTypes])],
        ]),
      },
      parentNode: parent,
    };
    registered.get('dragenter')({
      isTrusted: true,
      target: child,
      clientX: 8,
      clientY: 8,
      preventDefault() {},
      dataTransfer: {
        types: ['Files'],
        items: [{ kind: 'file', type: '' }],
        files: [],
        effectAllowed: 'copy',
        dropEffect: 'none',
      },
    });
    registered.get('drop')({
      isTrusted: true,
      target: child,
      clientX: 8,
      clientY: 8,
      preventDefault() {},
      stopPropagation() {},
      dataTransfer: {
        types: ['Files'],
        items: [{ kind: 'file', type: 'application/pdf' }],
        files: [{ name: 'sample.pdf', type: 'application/pdf' }],
        effectAllowed: 'copy',
        dropEffect: 'copy',
      },
    });
    expect(leaveTypes).toEqual([
      ['child', ['application/pdf', 'files']],
      ['parent', ['application/pdf', 'files']],
    ]);

    // 3. Held dragenter on a second drag is dropped if the first pending drop flips dropAccept="none" before settling.
    let acceptAttr = 'text/plain,files';
    const heldEvents = [];
    const target = {
      localName: 'div',
      isConnected: true,
      getAttribute: (k) => (k === 'data-dropaccept' ? acceptAttr : null),
      hasAttribute: (k) => k === 'data-dropaccept',
      closest: () => null,
      contains: (el) => el === target,
      exactDrop: { allowed: () => true, capture: () => '3,3' },
      exactEarlyDrags: {
        allowed: () => true,
        capture: () => '3,3',
        kinds: new Map([
          ['dragenter', () => heldEvents.push('enter')],
          ['dragleave', () => heldEvents.push('leave')],
        ]),
      },
      parentNode: null,
    };
    curHit = target;
    let resolveGlue;
    const drop1 = {
      isTrusted: true,
      target,
      clientX: 5,
      clientY: 5,
      preventDefault() {},
      stopPropagation() {},
      dataTransfer: {
        types: ['Files', 'text/plain'],
        items: [{ kind: 'file', type: 'text/plain' }, { kind: 'string', type: 'text/plain' }],
        files: [{ name: 'a.txt', type: 'text/plain' }],
        effectAllowed: 'copy',
        dropEffect: 'copy',
        getData: (t) => (t === 'text/plain' ? 'first' : ''),
      },
    };
    registered.get('dragenter')(drop1);
    expect(heldEvents).toEqual(['enter']);
    registered.get('drop')(drop1);
    drop1.exactTaken = true;
    const pending1 = receive(
      drop1,
      () => new Promise((r) => { resolveGlue = r; }),
      (_files, text) => {
        heldEvents.push(`drop:${text}`);
        acceptAttr = 'none';
        return true;
      },
      () => {},
      target,
    );
    // Second drag enters while first drop's file read is pending (held).
    registered.get('dragenter')({
      isTrusted: true,
      target,
      clientX: 5,
      clientY: 5,
      preventDefault() {},
      dataTransfer: {
        types: ['text/plain'],
        items: [{ kind: 'string', type: 'text/plain' }],
        effectAllowed: 'copy',
        dropEffect: 'none',
      },
    });
    expect(heldEvents).toEqual(['enter']);
    // Glue fails to load; surviving text delivers and flips dropAccept="none"; held dragenter must NOT fire.
    resolveGlue(null);
    await pending1;
    expect(heldEvents).toEqual(['enter', 'drop:first']);
  } finally {
    stopPreGlueDropGuard(doc);
  }
});

test('dragenter Copy->Cancel leaves defaultPrevented false, and field-yielding invalid custom data logs D1 refusal', async () => {
  const { beginLift, endLift } = await import('./page-drag.js');
  const registered = new Map();
  const doc = { addEventListener(type, fn) { registered.set(type, fn); } };
  const logs = [];
  installPreGlueDropGuard(doc, (_el, line) => logs.push(line));
  try {
    // 1. Local text+custom dragenter over an editable field whose enclosing ancestor flips dropAccept="none"
    // inside dragenter must leave defaultPrevented false and preserve dropEffect="copy".
    let acceptRule = 'x-exact/item';
    const anc = {
      localName: 'div',
      isConnected: true,
      getAttribute: (k) => (k === 'data-dropaccept' ? acceptRule : null),
      hasAttribute: (k) => k === 'data-dropaccept',
      closest: () => null,
      contains: (el) => el === anc || el === input,
      exactDrop: { allowed: () => true, capture: () => '1,1' },
      exactEarlyDrags: {
        allowed: () => true,
        capture: () => '1,1',
        kinds: new Map([['dragenter', () => { acceptRule = 'none'; }]]),
      },
      parentNode: null,
    };
    const input = {
      localName: 'input',
      isConnected: true,
      getAttribute: () => null,
      hasAttribute: () => false,
      closest: (sel) => (sel.includes('input') ? input : null),
      contains: (el) => el === input,
      parentNode: anc,
    };
    const src = { isConnected: true };
    beginLift({ confirmed: true, node: src, source: src, hasText: true, hasUrl: false, filesMeta: [], customType: 'x-exact/item', customData: 'ok' });
    const enterEv = {
      isTrusted: true,
      target: input,
      clientX: 4,
      clientY: 4,
      defaultPrevented: false,
      preventDefault() { this.defaultPrevented = true; },
      dataTransfer: {
        types: ['text/plain', 'x-exact/item'],
        items: [{ kind: 'string', type: 'text/plain' }, { kind: 'string', type: 'x-exact/item' }],
        effectAllowed: 'copy',
        dropEffect: 'copy',
        getData: (t) => (t === 'x-exact/item' ? 'ok' : 'plain'),
      },
    };
    registered.get('dragenter')(enterEv);
    expect(acceptRule).toBe('none');
    expect(enterEv.defaultPrevented).toBe(false);
    expect(enterEv.dataTransfer.dropEffect).toBe('copy');
    endLift();
    registered.get('dragend')({});

    // 2. Mixed text + oversized (>64 KiB) or lone-surrogate custom data over an editable field yields to
    // native text insertion (defaultPrevented === false) while still journaling D1's refusal diagnostics.
    acceptRule = 'x-exact/item';
    const bigDrop = {
      isTrusted: true,
      target: input,
      clientX: 4,
      clientY: 4,
      defaultPrevented: false,
      preventDefault() { this.defaultPrevented = true; },
      stopPropagation() {},
      dataTransfer: {
        types: ['text/plain', 'x-exact/item'],
        items: [{ kind: 'string', type: 'text/plain' }, { kind: 'string', type: 'x-exact/item' }],
        effectAllowed: 'copy',
        dropEffect: 'copy',
        getData: (t) => (t === 'x-exact/item' ? 'x'.repeat(65537) : 'native'),
      },
    };
    registered.get('drop')(bigDrop);
    expect(bigDrop.defaultPrevented).toBe(false);
    const badUnicodeDrop = {
      isTrusted: true,
      target: input,
      clientX: 4,
      clientY: 4,
      defaultPrevented: false,
      preventDefault() { this.defaultPrevented = true; },
      stopPropagation() {},
      dataTransfer: {
        types: ['text/plain', 'x-exact/item'],
        items: [{ kind: 'string', type: 'text/plain' }, { kind: 'string', type: 'x-exact/item' }],
        effectAllowed: 'copy',
        dropEffect: 'copy',
        getData: (t) => (t === 'x-exact/item' ? '\uD800' : 'native'),
      },
    };
    registered.get('drop')(badUnicodeDrop);
    expect(badUnicodeDrop.defaultPrevented).toBe(false);
    expect(logs).toEqual([
      'drop: custom drag data exceeds 65536 UTF-8 bytes',
      'drop: custom drag data is not valid Unicode',
    ]);

    // 3. Outer ancestor accepting a DIFFERENT valid custom type (x-exact/b) does not suppress
    // the inner ancestor's D1 refusal diagnostic for invalid x-exact/a.
    logs.length = 0;
    const outerB = {
      localName: 'div',
      isConnected: true,
      getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/b' : null),
      hasAttribute: (k) => k === 'data-dropaccept',
      closest: () => null,
      contains: (el) => el === outerB || el === innerA || el === nestedInput,
      exactDrop: { allowed: () => true, capture: () => '1,1' },
      parentNode: null,
    };
    const innerA = {
      localName: 'div',
      isConnected: true,
      getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/a' : null),
      hasAttribute: (k) => k === 'data-dropaccept',
      closest: () => null,
      contains: (el) => el === innerA || el === nestedInput,
      exactDrop: { allowed: () => true, capture: () => '1,1' },
      parentNode: outerB,
    };
    const nestedInput = {
      localName: 'input',
      isConnected: true,
      getAttribute: () => null,
      hasAttribute: () => false,
      closest: (sel) => (sel.includes('input') ? nestedInput : null),
      contains: (el) => el === nestedInput,
      parentNode: innerA,
    };
    const nestedDrop = {
      isTrusted: true,
      target: nestedInput,
      clientX: 4,
      clientY: 4,
      defaultPrevented: false,
      preventDefault() { this.defaultPrevented = true; },
      stopPropagation() {},
      dataTransfer: {
        types: ['text/plain', 'x-exact/a', 'x-exact/b'],
        items: [
          { kind: 'string', type: 'text/plain' },
          { kind: 'string', type: 'x-exact/a' },
          { kind: 'string', type: 'x-exact/b' },
        ],
        effectAllowed: 'copy',
        dropEffect: 'copy',
        getData: (t) => (t === 'x-exact/a' ? '\uD800' : t === 'x-exact/b' ? 'valid' : 'plain'),
      },
    };
    registered.get('drop')(nestedDrop);
    expect(nestedDrop.exactDropAt.el).toBe(outerB);
    expect(logs).toEqual(['drop: custom drag data is not valid Unicode']);

    // 4. Leave-only crossing whose dragleave flips the newly-hovered target to dropAccept="none" writes dropEffect="none".
    let target2Rule = 'text/plain';
    const target1 = {
      localName: 'div',
      isConnected: true,
      getAttribute: () => null,
      hasAttribute: () => false,
      closest: () => null,
      contains: (el) => el === target1,
      exactEarlyDrags: {
        allowed: () => true,
        capture: () => '1,1',
        kinds: new Map([
          ['dragenter', () => {}],
          ['dragleave', () => { target2Rule = 'none'; }],
        ]),
      },
      parentNode: null,
    };
    const target2 = {
      localName: 'div',
      isConnected: true,
      getAttribute: (k) => (k === 'data-dropaccept' ? target2Rule : null),
      hasAttribute: (k) => k === 'data-dropaccept',
      closest: () => null,
      contains: (el) => el === target2,
      exactDrop: { allowed: () => true, capture: () => '1,1' },
      parentNode: null,
    };
    registered.get('dragenter')({
      isTrusted: true,
      target: target1,
      clientX: 1,
      clientY: 1,
      preventDefault() {},
      dataTransfer: { types: ['text/plain'], items: [{ kind: 'string', type: 'text/plain' }], effectAllowed: 'copy', dropEffect: 'none' },
    });
    const leaveCrossingEv = {
      isTrusted: true,
      target: target2,
      clientX: 2,
      clientY: 2,
      defaultPrevented: false,
      preventDefault() { this.defaultPrevented = true; },
      dataTransfer: { types: ['text/plain'], items: [{ kind: 'string', type: 'text/plain' }], effectAllowed: 'copy', dropEffect: 'copy' },
    };
    registered.get('dragenter')(leaveCrossingEv);
    expect(target2Rule).toBe('none');
    expect(leaveCrossingEv.defaultPrevented).toBe(true);
    expect(leaveCrossingEv.dataTransfer.dropEffect).toBe('none');
    registered.get('dragend')({});

    // 5. Moving off an enabled filtered sibling A onto sibling B at release fires A's dragleave BEFORE B's drop.
    const sibOrder = [];
    const sibA = {
      localName: 'div',
      isConnected: true,
      getAttribute: (k) => (k === 'data-dropaccept' ? 'text/plain' : null),
      hasAttribute: (k) => k === 'data-dropaccept',
      closest: () => null,
      contains: (el) => el === sibA,
      exactDrop: { allowed: () => true, capture: () => '1,1' },
      exactEarlyDrags: {
        allowed: () => true,
        capture: () => '1,1',
        kinds: new Map([
          ['dragenter', () => sibOrder.push('A:enter')],
          ['dragleave', () => sibOrder.push('A:leave')],
        ]),
      },
      parentNode: null,
    };
    const sibB = {
      localName: 'div',
      isConnected: true,
      getAttribute: (k) => (k === 'data-dropaccept' ? 'text/plain' : null),
      hasAttribute: (k) => k === 'data-dropaccept',
      closest: () => null,
      contains: (el) => el === sibB,
      exactDrop: { allowed: () => true, capture: () => '2,2' },
      exactEarlyDrags: {
        allowed: () => true,
        capture: () => '2,2',
        kinds: new Map([['dragenter', () => sibOrder.push('B:enter')]]),
      },
      parentNode: null,
    };
    const sibDt = { types: ['text/plain'], items: [{ kind: 'string', type: 'text/plain' }], effectAllowed: 'copy', dropEffect: 'copy', getData: () => 'hi' };
    registered.get('dragenter')({ isTrusted: true, target: sibA, clientX: 1, clientY: 1, preventDefault() {}, dataTransfer: sibDt });
    const sibDrop = { isTrusted: true, target: sibB, clientX: 2, clientY: 2, preventDefault() {}, stopPropagation() {}, dataTransfer: sibDt };
    registered.get('drop')(sibDrop);
    sibOrder.push('B:drop');
    sibDrop.exactTaken = true;
    sibDrop.exactRelease?.();
    sibDrop.exactLands?.();
    expect(sibOrder).toEqual(['A:enter', 'B:enter', 'A:leave', 'B:drop']);
  } finally {
    endLift();
    stopPreGlueDropGuard(doc);
  }
});

test('wasm earlyDeliverDrop and receive leave claimed false and close visit when dispatch throws', async () => {
  const { readFileSync } = await import('node:fs');
  const vm = await import('node:vm');
  const src = readFileSync(new URL('./wasm/early-drag.js', import.meta.url), 'utf8')
    .replace(/\bexport\s+(?=(?:async\s+)?(?:function|const|let|var|class)\b)/g, '');
  const body = src.slice(src.indexOf('const PRE_INPUT_GUARD'), src.indexOf('const earlyStateOf ='));
  const ctx = vm.createContext({
    encoder: new TextEncoder(),
    File,
    Promise,
    Set,
    Map,
    Symbol,
    URL,
    JSON,
    String,
    Boolean,
    Array,
    Error,
    Object,
  });
  ctx.globalThis = ctx;
  const earlyDeliverDrop = vm.runInContext(`${body}\nearlyDeliverDrop;`, ctx);
  const outcomeKey = Symbol.for('exact.lastDropOutcome');
  const prevOutcome = globalThis[outcomeKey];
  try {
    // 1. Synchronous WASM earlyDeliverDrop throw leaves claimed=false and closes visit via exactLeave.
    const syncOutcome = { hoverVerdict: 'copy', dropped: true, claimed: false, tracked: true, pending: null };
    ctx[outcomeKey] = syncOutcome;
    let syncLeft = 0, syncLanded = 0;
    const syncEv = {
      preventDefault() {},
      stopPropagation() {},
      dataTransfer: { types: ['text/plain'], items: [{ kind: 'string', type: 'text/plain' }], files: [], getData: () => 'hello', dropEffect: 'copy' },
      exactLeave: () => { syncLeft++; },
      exactLands: () => { syncLanded++; },
      exactRelease: () => {},
    };
    expect(() => earlyDeliverDrop(null, syncEv, { el: null, line: '1,1', rule: { kind: 'omitted', tokens: [] }, reject: [], lift: null }, {
      fire: () => { throw new Error('sync dispatch failed'); },
      live: () => true,
      track: () => {},
      glue: () => null,
      say: () => {},
    })).toThrow('sync dispatch failed');
    expect(syncOutcome.claimed).toBe(false);
    expect(syncEv.exactDelivered).toBe(false);
    expect(syncLeft).toBe(1);
    expect(syncLanded).toBe(0);
    expect(syncOutcome.refused).toBeUndefined();

    // A custom value too long to arrive is the page's refusal, marked on the release's record (LLP 1094.002 D6)
    const longOutcome = { hoverVerdict: 'copy', dropped: true, claimed: false, tracked: true, pending: null };
    ctx[outcomeKey] = longOutcome;
    const said = [];
    let longLeft = 0;
    earlyDeliverDrop(null, {
      preventDefault() {},
      stopPropagation() {},
      dataTransfer: { types: ['x-exact/landmark'], items: [{ kind: 'string', type: 'x-exact/landmark' }], files: [], getData: () => 'x'.repeat(65_537), dropEffect: 'copy' },
      exactLeave: () => { longLeft++; },
      exactRelease: () => {},
    }, { el: null, line: '1,1', rule: { kind: 'tokens', tokens: ['x-exact/landmark'] }, reject: [], lift: null }, {
      fire: () => { throw new Error('nothing arrives to fire'); },
      live: () => true,
      track: () => {},
      glue: () => null,
      say: (line) => said.push(line),
    });
    expect(said).toEqual(['drop: custom drag data exceeds 65536 UTF-8 bytes', 'drop: refused: nothing it carried arrived']);
    expect([longOutcome.claimed, longOutcome.refused, longLeft]).toEqual([false, true, 1]);

    // 2. Async file WASM earlyDeliverDrop throw leaves claimed=false, clears pending, and closes visit via exactLeave.
    const asyncOutcome = { hoverVerdict: 'copy', dropped: true, claimed: false, tracked: true, pending: null };
    ctx[outcomeKey] = asyncOutcome;
    let asyncLeft = 0, asyncLanded = 0;
    const asyncEv = {
      preventDefault() {},
      stopPropagation() {},
      dataTransfer: {
        types: ['Files'],
        items: [{ kind: 'file', type: 'text/plain' }],
        files: [new File(['hi'], 'a.txt', { type: 'text/plain' })],
        getData: () => '',
        dropEffect: 'copy',
      },
      exactLeave: () => { asyncLeft++; },
      exactLands: () => { asyncLanded++; },
      exactRelease: () => {},
      exactWaits: () => () => true,
    };
    let tracked = null;
    earlyDeliverDrop(null, asyncEv, { el: null, line: '1,1', rule: { kind: 'omitted', tokens: [] }, reject: [], lift: null }, {
      fire: () => { throw new Error('async dispatch failed'); },
      live: () => true,
      track: (p) => { tracked = p; },
      glue: async () => ({ dropped: async () => ['doc:/1/a.txt'] }),
      say: () => {},
    });
    expect(asyncOutcome.pending).toBe(tracked);
    await expect(tracked).rejects.toThrow('async dispatch failed');
    expect(asyncOutcome.claimed).toBe(false);
    expect(asyncOutcome.pending).toBeNull();
    expect(asyncEv.exactDelivered).toBe(false);
    expect(asyncLeft).toBe(1);
    expect(asyncLanded).toBe(0);
    expect(asyncOutcome.refused).toBeUndefined();

    // 3. receive() async delivery throw also leaves claimed=false, clears pending, and invokes exactLeave.
    const rxOutcome = { hoverVerdict: 'copy', dropped: true, claimed: false, tracked: true, pending: null };
    globalThis[outcomeKey] = rxOutcome;
    let rxLeft = 0;
    const rxEv = {
      dataTransfer: {
        types: ['Files'],
        items: [{ kind: 'file', type: 'text/plain' }],
        files: [new File(['hi'], 'b.txt', { type: 'text/plain' })],
        getData: () => '',
        dropEffect: 'copy',
      },
      exactLeave: () => { rxLeft++; },
      exactLands: () => {},
      exactRelease: () => {},
      exactWaits: () => () => true,
    };
    const rxPending = receive(rxEv, async () => ({ dropped: async () => ['doc:/2/b.txt'] }), () => { throw new Error('deliver failed'); }, () => {});
    await expect(rxPending).rejects.toThrow('deliver failed');
    expect(rxOutcome.claimed).toBe(false);
    expect(rxOutcome.pending).toBeNull();
    expect(rxEv.exactDelivered).toBe(false);
    expect(rxLeft).toBe(1);

    // 4. A throwing child dragleave handler during failed-drop cleanup still delivers parent's owed dragleave and
    // preserves the original drop error unmasked (LLP 1094.002 D3).
    const reg = new Map();
    const leaveLog = [];
    const parentEl = {
      localName: 'div',
      isConnected: true,
      parentNode: null,
      getAttribute: () => null,
      hasAttribute: () => false,
      closest: () => null,
      contains: (el) => el === parentEl || el === childEl,
      exactEarlyDrags: {
        allowed: () => true,
        capture: () => '0,0',
        kinds: new Map([
          ['dragenter', () => leaveLog.push('parent:enter')],
          ['dragleave', () => leaveLog.push('parent:leave')],
        ]),
      },
    };
    const childEl = {
      localName: 'div',
      isConnected: true,
      parentNode: parentEl,
      getAttribute: () => null,
      hasAttribute: () => false,
      closest: () => null,
      contains: (el) => el === childEl,
      exactDrop: { allowed: () => true, capture: () => '1,1' },
      exactEarlyDrags: {
        allowed: () => true,
        capture: () => '1,1',
        kinds: new Map([
          ['dragenter', () => leaveLog.push('child:enter')],
          ['dragleave', () => { leaveLog.push('child:leave'); throw new Error('leave handler blew up'); }],
        ]),
      },
    };
    const mockDoc = {
      addEventListener: (k, f, o) => {
        reg.set(k, f);
        o?.signal?.addEventListener('abort', () => reg.delete(k));
      },
      elementFromPoint: () => childEl,
    };
    installPreGlueDropGuard(mockDoc);
    try {
      const dt = { types: ['text/plain'], items: [{ kind: 'string', type: 'text/plain' }], files: [], effectAllowed: 'copy', dropEffect: 'copy', getData: () => 'payload' };
      reg.get('dragenter')({ isTrusted: true, target: childEl, clientX: 1, clientY: 1, preventDefault() {}, dataTransfer: dt });
      const dropEv = { isTrusted: true, target: childEl, clientX: 1, clientY: 1, preventDefault() {}, stopPropagation() {}, dataTransfer: dt };
      reg.get('drop')(dropEv);
      dropEv.exactTaken = true;
      expect(() => receive(dropEv, null, () => { throw new Error('original drop error'); }, () => {}, childEl)).toThrow('original drop error');
      expect(leaveLog).toEqual(['child:enter', 'parent:enter', 'child:leave', 'parent:leave']);
      expect(globalThis[outcomeKey]?.claimed).toBe(false);
    } finally {
      stopPreGlueDropGuard(mockDoc);
    }

    // 5. A throwing ancestor dragleave inside exactRelease() does not prevent async WASM earlyDeliverDrop from
    // registering pending work, finishing its file read, firing drop, and settling the taker visit.
    const relOutcome = { hoverVerdict: 'copy', dropped: true, claimed: false, tracked: true, pending: null };
    ctx[outcomeKey] = relOutcome;
    let relLanded = 0, relFired = 0;
    const relEv = {
      preventDefault() {},
      stopPropagation() {},
      dataTransfer: {
        types: ['Files'],
        items: [{ kind: 'file', type: 'text/plain' }],
        files: [new File(['ok'], 'c.txt', { type: 'text/plain' })],
        getData: () => '',
        dropEffect: 'copy',
      },
      exactLeave: () => {},
      exactLands: () => { relLanded++; },
      exactRelease: () => { throw new Error('ancestor leave threw'); },
      exactWaits: () => () => true,
    };
    let relTracked = null;
    expect(() => earlyDeliverDrop(null, relEv, { el: null, line: '1,1', rule: { kind: 'omitted', tokens: [] }, reject: [], lift: null }, {
      fire: () => { relFired++; },
      live: () => true,
      track: (p) => { relTracked = p; },
      glue: async () => ({ dropped: async () => ['doc:/3/c.txt'] }),
      say: () => {},
    })).toThrow('ancestor leave threw');
    expect(relTracked).not.toBeNull();
    expect(relOutcome.pending).toBe(relTracked);
    await relTracked;
    expect(relFired).toBe(1);
    expect(relLanded).toBe(1);
    expect(relOutcome.claimed).toBe(true);
    expect(relOutcome.pending).toBeNull();
  } finally {
    globalThis[outcomeKey] = prevOutcome;
  }
});

test('a throwing release-time dragenter still settles waiting state across startup and loaded trackers', async () => {
  // 1. Web startup guard (drag-in.js)
  {
    const handlers = new Map(), log = [];
    const doc = { addEventListener: (name, fn) => handlers.set(name, fn) };
    installPreGlueDropGuard(doc);
    try {
      let accept = 'none', throwOnce = true;
      const zone = {
        isConnected: true,
        parentNode: null,
        closest: () => null,
        contains(el) { return el === this; },
        hasAttribute: (k) => k === 'data-dropaccept',
        getAttribute: (k) => (k === 'data-dropaccept' ? accept : null),
        exactDrop: { allowed: () => true },
        exactEarlyDrags: {
          allowed: () => true,
          kinds: new Map([['dragenter', () => { log.push('enter'); if (throwOnce) { throwOnce = false; throw new Error('enter failed'); } }]]),
        },
      };
      const dt = { types: ['text/plain'], items: [{ kind: 'string', type: 'text/plain' }], effectAllowed: 'copy', getData: (k) => (k === 'text/plain' ? 'sample' : '') };
      const send = (type) => {
        const e = { type, target: zone, dataTransfer: dt, clientX: 1, clientY: 1, preventDefault() {}, stopPropagation() {} };
        try { handlers.get(type)(e); } catch (err) { log.push(err.message); }
        if (type === 'drop' && e.exactDropAt?.el === zone) {
          e.exactTaken = true;
          receive(e, null, () => { log.push('drop'); return true; }, () => {}, zone);
        }
      };
      send('dragenter');
      accept = 'text/plain';
      send('drop');
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(doc[Symbol.for('exact.earlyDragState')].waiting.has(zone)).toBe(false);
      send('dragenter');
      expect(log).toEqual(['enter', 'enter failed', 'drop', 'enter']);
    } finally {
      stopPreGlueDropGuard(doc);
    }
  }

  // 2. WASM startup guard (wasm/early-drag.js)
  {
    const { readFileSync } = await import('node:fs');
    const vm = await import('node:vm');
    const src = readFileSync(new URL('./wasm/early-drag.js', import.meta.url), 'utf8')
      .replace(/^\s*import\s+[^;]+;\s*$/gm, '')
      .replace(/\bexport\s+(?=(?:async\s+)?(?:function|const|let|var|class)\b)/g, '');
    const handlers = new Map(), log = [];
    const doc = { addEventListener: (name, fn) => handlers.set(name, fn) };
    const ctx = vm.createContext({
      document: doc,
      AbortController,
      Map,
      Set,
      WeakMap,
      WeakSet,
      WeakRef,
      Symbol,
      Promise,
      setTimeout,
      clearTimeout,
      JSON,
      Object,
      Array,
      String,
      Number,
      Boolean,
      Error,
      performance,
      console,
      getComputedStyle: () => ({ borderLeftWidth: '0', borderTopWidth: '0' }),
    });
    vm.runInContext(`${src}\nthis.__install = guardEarlyRefusal;\nthis.__deliver = earlyDeliverDrop;`, ctx);
    ctx.__install(doc);
    let accept = 'none', throwOnce = true;
    const zone = {
      isConnected: true,
      parentNode: null,
      closest: () => null,
      contains(el) { return el === this; },
      getBoundingClientRect: () => ({ left: 0, top: 0 }),
      hasAttribute: (k) => k === 'data-dropaccept',
      getAttribute: (k) => (k === 'data-dropaccept' ? accept : null),
      exactDrop: { allowed: () => true },
      exactEarlyDrags: {
        allowed: () => true,
        kinds: new Map([['dragenter', () => { log.push('enter'); if (throwOnce) { throwOnce = false; throw new Error('wasm enter failed'); } }]]),
      },
    };
    const dt = { types: ['text/plain'], items: [{ kind: 'string', type: 'text/plain' }], effectAllowed: 'copy', getData: (k) => (k === 'text/plain' ? 'sample' : '') };
    const send = (type) => {
      const e = { type, target: zone, dataTransfer: dt, clientX: 1, clientY: 1, preventDefault() {}, stopPropagation() {} };
      try { handlers.get(type)(e); } catch (err) { log.push(err.message); }
      if (type === 'drop' && e.exactEarlyDrop?.el === zone) {
        ctx.__deliver(zone, e, e.exactEarlyDrop, {
          fire: () => { log.push('drop'); },
          live: () => true,
          track: () => {},
          glue: async () => null,
          say: () => {},
        });
      }
    };
    send('dragenter');
    accept = 'text/plain';
    send('drop');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(doc[Symbol.for('exact.earlyDragState')].waiting.has(zone)).toBe(false);
    send('dragenter');
    expect(log).toEqual(['enter', 'wasm enter failed', 'drop', 'enter']);
  }

  // 3. Loaded tracker (documents-glue.js)
  {
    const handlers = new Map(), log = [];
    const prevDoc = globalThis.document, prevExact = globalThis.exact;
    const prevRaf = globalThis.requestAnimationFrame, prevCancelRaf = globalThis.cancelAnimationFrame;
    let accept = 'none', throwOnce = true;
    const zone = {
      isConnected: true,
      parentNode: null,
      closest: () => null,
      contains(el) { return el === this; },
      hasAttribute: (k) => k === 'data-dropaccept',
      getAttribute: (k) => (k === 'data-dropaccept' ? accept : null),
      exactDrop: { allowed: () => true },
    };
    globalThis.requestAnimationFrame = () => 1;
    globalThis.cancelAnimationFrame = () => {};
    globalThis.document = {
      addEventListener: (name, fn) => handlers.set(name, fn),
      elementFromPoint: () => zone,
    };
    globalThis.exact = {};
    try {
      await import(`./documents-glue.js?throw-enter=${Date.now()}${Math.random()}`);
      globalThis.exact.documents.hearDrags(zone, 'dragenter', () => true, () => {
        log.push('enter');
        if (throwOnce) { throwOnce = false; throw new Error('glue enter failed'); }
      });
      const dt = { types: ['text/plain'], items: [{ kind: 'string', type: 'text/plain' }], effectAllowed: 'copy', getData: (k) => (k === 'text/plain' ? 'sample' : '') };
      const send = (type) => {
        const e = { type, target: zone, dataTransfer: dt, clientX: 1, clientY: 1, preventDefault() {}, stopPropagation() {} };
        try { handlers.get(type)(e); } catch (err) { log.push(err.message); }
        if (type === 'drop' && e.exactDropAt?.el === zone) {
          e.exactTaken = true;
          receive(e, null, () => { log.push('drop'); return true; }, () => {}, zone);
        }
      };
      send('dragenter');
      accept = 'text/plain';
      send('drop');
      await new Promise((resolve) => setTimeout(resolve, 0));
      send('dragenter');
      expect(log).toEqual(['enter', 'glue enter failed', 'drop', 'enter']);
    } finally {
      globalThis.document = prevDoc;
      globalThis.exact = prevExact;
      globalThis.requestAnimationFrame = prevRaf;
      globalThis.cancelAnimationFrame = prevCancelRaf;
    }
  }
});

// LLP 1094.002 D6: a release the page refuses is marked on its record only once its leaves went out, so a driver
// never counts a refusal whose leave failed
test('a refused release is marked refused only after its leave went out', () => {
  const key = Symbol.for('exact.lastDropOutcome'), prev = globalThis[key];
  try {
    for (const leaveThrows of [false, true]) {
      const handlers = new Map(), log = [];
      const doc = { addEventListener: (name, fn) => handlers.set(name, fn) };
      installPreGlueDropGuard(doc);
      try {
        let accept = 'text/plain';
        const zone = {
          isConnected: true,
          parentNode: null,
          closest: () => null,
          contains(el) { return el === this; },
          hasAttribute: (k) => k === 'data-dropaccept',
          getAttribute: (k) => (k === 'data-dropaccept' ? accept : null),
          exactDrop: { allowed: () => true },
          exactEarlyDrags: {
            allowed: () => true,
            kinds: new Map([
              ['dragenter', () => log.push('enter')],
              ['dragleave', () => { log.push('leave'); if (leaveThrows) throw new Error('leave failed'); }],
            ]),
          },
        };
        const dt = { types: ['text/plain'], items: [{ kind: 'string', type: 'text/plain' }], effectAllowed: 'copy', getData: (k) => (k === 'text/plain' ? 'sample' : '') };
        const send = (type) => {
          const e = { type, target: zone, dataTransfer: dt, clientX: 1, clientY: 1, preventDefault() {}, stopPropagation() {} };
          try { handlers.get(type)(e); } catch (err) { log.push(err.message); }
        };
        send('dragenter');
        accept = 'none';
        send('drop');
        expect(log).toEqual(leaveThrows ? ['enter', 'leave', 'leave failed'] : ['enter', 'leave']);
        expect(globalThis[key]).toMatchObject({ hoverVerdict: 'forbidden', dropped: true, claimed: false });
        expect(globalThis[key].refused).toBe(leaveThrows ? undefined : true);
      } finally {
        stopPreGlueDropGuard(doc);
      }
    }
  } finally {
    globalThis[key] = prev;
  }
});

// LLP 1094.002 D6: a drop whose files never arrive is the page's refusal, unless a leave of that release threw on the
// way, which marks the release faulted, and a driver counts no faulted release as a refusal
test('a file drop that brings nothing is refused, and faulted when a leave of its release threw', async () => {
  const key = Symbol.for('exact.lastDropOutcome'), prev = globalThis[key];
  try {
    for (const leaveThrows of [false, true]) {
      const handlers = new Map(), log = [];
      const doc = { addEventListener: (name, fn) => handlers.set(name, fn) };
      installPreGlueDropGuard(doc);
      try {
        const outer = {
          localName: 'div', isConnected: true, parentNode: null, closest: () => null,
          contains(el) { return el === outer || el === zone; },
          getAttribute: () => null, hasAttribute: () => false,
          exactEarlyDrags: { allowed: () => true, capture: () => '1,1', kinds: new Map([
            ['dragenter', () => log.push('outer enter')],
            ['dragleave', () => { log.push('outer leave'); if (leaveThrows) throw new Error('outer leave failed'); }],
          ]) },
        };
        const zone = {
          localName: 'div', isConnected: true, parentNode: outer, closest: () => null,
          contains(el) { return el === zone; },
          getAttribute: (k) => (k === 'data-dropaccept' ? 'files' : null), hasAttribute: (k) => k === 'data-dropaccept',
          exactDrop: { allowed: () => true, capture: () => '1,1' },
          exactEarlyDrags: { allowed: () => true, capture: () => '1,1', kinds: new Map([
            ['dragenter', () => log.push('zone enter')],
            ['dragleave', () => log.push('zone leave')],
          ]) },
        };
        const ev = () => ({
          isTrusted: true, target: zone, clientX: 1, clientY: 1, preventDefault() {}, stopPropagation() {},
          dataTransfer: { types: ['Files'], items: [{ kind: 'file', type: 'text/plain' }], files: [{ name: 'a.txt', type: 'text/plain' }], effectAllowed: 'copy', dropEffect: 'copy' },
        });
        handlers.get('dragenter')(ev());
        const drop = ev();
        handlers.get('drop')(drop);
        drop.exactTaken = true;
        const said = [];
        let pending = null;
        try {
          receive(drop, async () => ({ dropped: async () => [] }), () => true, (line) => said.push(line), zone, (p) => { pending = p; });
        } catch (err) { log.push(err.message); }
        await pending;
        expect(log).toEqual(['zone enter', 'outer enter', 'outer leave', ...(leaveThrows ? ['outer leave failed'] : []), 'zone leave']);
        expect(said.at(-1)).toBe('drop: refused: nothing it carried arrived');
        expect([globalThis[key].refused, globalThis[key].faulted]).toEqual(leaveThrows ? [true, true] : [true, undefined]);
      } finally {
        stopPreGlueDropGuard(doc);
      }
    }
  } finally {
    globalThis[key] = prev;
  }
});

test('WASM early-drag guard handles file endings provisionally at hover and filters by delivered name at drop', async () => {
  const { readFileSync } = await import('node:fs');
  const vm = await import('node:vm');
  const src = readFileSync(new URL('./wasm/early-drag.js', import.meta.url), 'utf8')
    .replace(/^\s*import\s+[^;]+;\s*$/gm, '')
    .replace(/\bexport\s+(?=(?:async\s+)?(?:function|const|let|var|class)\b)/g, '');
  const handlers = new Map(), log = [];
  const doc = { addEventListener: (name, fn) => handlers.set(name, fn) };
  const ctx = vm.createContext({
    document: doc, AbortController, Map, Set, WeakMap, WeakSet, WeakRef, Symbol, Promise,
    setTimeout, clearTimeout, JSON, Object, Array, String, Number, Boolean, Error, File,
    encoder: new TextEncoder(), performance, console, log: () => {},
    getComputedStyle: () => ({ borderLeftWidth: '0', paddingLeft: '0', borderTopWidth: '0', paddingTop: '0' }),
  });
  vm.runInContext(`${src}\nthis.__install = guardEarlyRefusal;\nthis.__deliver = earlyDeliverDrop;`, ctx);
  ctx.__install(doc);
  const zone = {
    localName: 'div', isConnected: true, parentNode: null, closest: () => null, contains(el) { return el === this; },
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 100, height: 40 }), offsetWidth: 100, offsetHeight: 40,
    hasAttribute: (k) => k === 'data-dropaccept', getAttribute: (k) => (k === 'data-dropaccept' ? 'text/csv,.csv' : null),
    exactDrop: { allowed: () => true },
    exactEarlyDrags: { allowed: () => true, capture: () => '1,1', kinds: new Map([['dragenter', () => log.push('enter')], ['dragleave', () => log.push('leave')]]) },
  };
  const makeEv = (type, dt) => ({
    type, isTrusted: true, target: zone, clientX: 10, clientY: 10, defaultPrevented: false, stopped: false,
    preventDefault() { this.defaultPrevented = true; }, stopPropagation() { this.stopped = true; },
    dataTransfer: { effectAllowed: 'copy', dropEffect: 'none', getData: () => '', ...dt },
  });
  const csvFile = new File([], 'rows.csv', { type: 'application/vnd.ms-excel' });
  const txtFile = new File([], 'notes.txt', { type: 'text/plain' });

  // Hover is copy for both ms-excel (.csv) and text/plain (.txt); drop delivers rows.csv and refuses notes.txt with dragleave.
  const hoverCsv = makeEv('dragover', { types: ['Files'], items: [{ kind: 'file', type: 'application/vnd.ms-excel' }], files: [] });
  handlers.get('dragenter')(makeEv('dragenter', hoverCsv.dataTransfer));
  handlers.get('dragover')(hoverCsv);
  expect([hoverCsv.defaultPrevented, hoverCsv.dataTransfer.dropEffect]).toEqual([true, 'copy']);

  const dropCsv = makeEv('drop', { types: ['Files'], items: [{ kind: 'file', type: 'application/vnd.ms-excel', getAsFile: () => csvFile }], files: [csvFile] });
  handlers.get('drop')(dropCsv);
  expect(dropCsv.exactEarlyDrop?.el).toBe(zone);
  const fired = [];
  let pending;
  ctx.__deliver(zone, dropCsv, dropCsv.exactEarlyDrop, {
    fire: (kind, payload) => fired.push([kind, payload]),
    live: () => true,
    track: (p) => { pending = p; },
    glue: async () => ({ dropped: async (_h, files) => files.map((f) => `doc:/1/${f.name}`) }),
    say: () => {},
  });
  await pending;
  expect(JSON.parse(fired[0][1].split('\n')[1])).toEqual([['doc:/1/rows.csv'], '', '', ['application/vnd.ms-excel', 'files'], []]);

  log.length = 0;
  const hoverTxt = makeEv('dragover', { types: ['Files'], items: [{ kind: 'file', type: 'text/plain' }], files: [] });
  handlers.get('dragenter')(makeEv('dragenter', hoverTxt.dataTransfer));
  handlers.get('dragover')(hoverTxt);
  expect([hoverTxt.defaultPrevented, hoverTxt.dataTransfer.dropEffect]).toEqual([true, 'copy']);
  const dropTxt = makeEv('drop', { types: ['Files'], items: [{ kind: 'file', type: 'text/plain', getAsFile: () => txtFile }], files: [txtFile] });
  handlers.get('drop')(dropTxt);
  expect([dropTxt.defaultPrevented, dropTxt.stopped, dropTxt.dataTransfer.dropEffect, dropTxt.exactEarlyDrop]).toEqual([true, true, 'none', undefined]);
  expect(log).toEqual(['enter', 'leave']);

  // Folder named data.csv is refused by `.csv`, and driver probe ignores File.name.
  const dirDrop = makeEv('drop', { types: ['Files'], items: [{ kind: 'file', type: '', webkitGetAsEntry: () => ({ isDirectory: true, name: 'data.csv' }) }], files: [new File([], 'data.csv')] });
  handlers.get('drop')(dirDrop);
  expect([dirDrop.defaultPrevented, dirDrop.dataTransfer.dropEffect, dirDrop.exactEarlyDrop]).toEqual([true, 'none', undefined]);
  const probeEv = makeEv('dragover', { types: ['Files'], items: [{ kind: 'file', type: '' }], files: [txtFile] });
  probeEv.exactProbe = true;
  probeEv.exactProbeFiles = [{ name: 'notes.txt', isDirectory: false, mime: '', unknown: true }];
  handlers.get('dragover')(probeEv);
  expect(probeEv.exactProbeVerdict).toBe('copy');
});
