// The running event a handler runs for on the JS target (events.js `KeyEvent`, `withEvent`): only the commit of the
// action that handler runs reaches its `preventDefault()` and `stopPropagation()` (#2778, #2782, LLP 1021 §4/§5.1).
// Work due by an event's arrival, which runs before that action, and a commit made while its tree update runs (a
// handler the update fires without a binder of its own, as the markdown editor's `select` for a new value) run under no
// event and cancel nothing, and a dev reload holds a `contextmenu` commit no longer than the event's arrival. Over the
// runtime's own modules (js-runtime-harness.mjs) and the dev page's boundary in Bun.
import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { runtimeHarness } from './js-runtime-harness.mjs';

const { freshRuntime, root } = runtimeHarness();

// A copy of the runtime under the agent's clock with a `contextmenu` handler, `menu`, on a stand-in element; `click`
// sends it an event, read after every listener has run.
async function runtime(tag, menu) {
  const rt = await freshRuntime(tag);
  const { preventDefault, stopPropagation } = await import(resolve(root, `web-js-${tag}`, 'commands.js'));
  rt.useCommands({ preventDefault, stopPropagation });
  rt.clock.agent = true;
  const listeners = [];
  const el = { isConnected: true, addEventListener: (type, f) => listeners.push([type, f]) };
  rt.on(el, 'contextmenu', rt.act(menu), rt.onContextmenu);
  const click = () => {
    const ev = { type: 'contextmenu', defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {} };
    for (const [type, f] of listeners) if (type === 'contextmenu') f(ev);
    return [ev.defaultPrevented, ev.$stopped ?? false];
  };
  return { ...rt, el, click };
}

test('a contextmenu action\'s own preventDefault() and stopPropagation() reach its event', async () => {
  const { C, click } = await runtime('own', () => { C('preventDefault', []); C('stopPropagation', []); });
  expect(click()).toEqual([true, true]);
});

test('a timer due as the event arrives runs first and reaches nothing of it', async () => {
  const heard = [];
  const rt = await runtime('timer', () => heard.push('menu'));
  rt.every(0, rt.act(() => { heard.push('timer'); rt.C('preventDefault', []); rt.C('stopPropagation', []); }), true, 'due');
  expect([rt.click(), heard]).toEqual([[false, false], ['timer', 'menu']]);
});

test('a commit made while the action\'s tree update runs reaches nothing of its event', async () => {
  const heard = [];
  const rt = await runtime('nested', () => heard.push('menu'));
  const nested = rt.act(() => { heard.push('nested'); rt.C('preventDefault', []); rt.C('stopPropagation', []); });
  rt.Before.push(() => { if (heard.at(-1) === 'menu') nested(); });
  expect([rt.click(), heard]).toEqual([[false, false], ['menu', 'nested']]);
});

test('due timers and commit-tail commits also leave a keydown event untouched', async () => {
  const fireKey = async (tag, setup) => {
    const rt = await freshRuntime(tag);
    const { preventDefault, stopPropagation } = await import(resolve(root, `web-js-${tag}`, 'commands.js'));
    rt.useCommands({ preventDefault, stopPropagation });
    rt.clock.agent = true;
    const listeners = [], heard = [];
    const el = { isConnected: true, addEventListener: (type, f) => listeners.push([type, f]) };
    rt.on(el, 'key', rt.act(() => heard.push('key')), rt.onKey);
    setup(rt, heard);
    const ev = { type: 'keydown', key: 'x', code: 'KeyX', defaultPrevented: false, preventDefault() { this.defaultPrevented = true; } };
    for (const [type, f] of listeners) if (type === 'keydown') f(ev);
    return { prevented: ev.defaultPrevented, heard };
  };

  // Work due when any event arrives runs under no event and cancels nothing (LLP 1021 §4).
  const fromTimer = await fireKey('key-timer', (rt, heard) => {
    rt.every(0, rt.act(() => { heard.push('timer'); rt.C('preventDefault', []); }), true, 'due');
  });
  expect(fromTimer).toEqual({ prevented: false, heard: ['timer', 'key'] });

  // A commit made during a tree update runs under no event and cancels nothing.
  const fromTail = await fireKey('key-tail', (rt, heard) => {
    const nested = rt.act(() => { heard.push('nested'); rt.C('preventDefault', []); });
    rt.Before.push(() => { if (heard.at(-1) === 'key') nested(); });
  });
  expect(fromTail).toEqual({ prevented: false, heard: ['key', 'nested'] });
});

test('a contextmenu on a node removed or disposed before its action runs dispatches nothing', async () => {
  const heard = [];
  const rt = await runtime('removed', () => { heard.push('menu'); rt.C('preventDefault', []); });
  rt.every(0, rt.act(() => { heard.push('timer'); rt.el.isConnected = false; }), true, 'detach');
  expect([rt.click(), heard]).toEqual([[false, false], ['timer']]);

  // An exiting animation keeps `isConnected === true` after its owner scope ends (`own.gone`).
  const heardGhost = [];
  const rt2 = await freshRuntime('disposed');
  const { preventDefault } = await import(resolve(root, 'web-js-disposed', 'commands.js'));
  rt2.useCommands({ preventDefault });
  rt2.clock.agent = true;
  const listeners = [];
  const el = { isConnected: true, addEventListener: (type, f) => listeners.push([type, f]) };
  const s = rt2.scope(() => {
    rt2.on(el, 'contextmenu', rt2.act(() => { heardGhost.push('menu'); rt2.C('preventDefault', []); }), rt2.onContextmenu);
  });
  rt2.every(0, rt2.act(() => { heardGhost.push('dispose'); rt2.end(s); }), true, 'exit');
  const ev = { type: 'contextmenu', defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {} };
  for (const [type, f] of listeners) if (type === 'contextmenu') f(ev);
  expect([ev.defaultPrevented, heardGhost]).toEqual([false, ['dispose']]);
});

test('a contextmenu action whose synchronous tree update fails discards preventDefault() and stopPropagation()', async () => {
  const rt = await freshRuntime('render-fail');
  const { preventDefault, stopPropagation } = await import(resolve(root, 'web-js-render-fail', 'commands.js'));
  rt.useCommands({ preventDefault, stopPropagation });
  rt.clock.agent = true;
  const n = rt.sig(1);
  rt.effect(() => { if (n() < 0) throw new Error('range(-1)'); });
  const listeners = [];
  const el = { isConnected: true, addEventListener: (type, f) => listeners.push([type, f]) };
  rt.on(el, 'contextmenu', rt.act(() => {
    rt.C('preventDefault', []);
    rt.C('stopPropagation', []);
    rt.W(n, -1);
  }), rt.onContextmenu);
  const ev = { type: 'contextmenu', defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {} };
  for (const [type, f] of listeners) if (type === 'contextmenu') f(ev);
  expect([ev.defaultPrevented, ev.$stopped ?? false, rt.Poisoned]).toEqual([false, false, true]);

  // Also when Sh.commit runs the tail synchronously (e.g., crossFade's catch/abort) and still returns true after poisoning.
  globalThis.requestAnimationFrame = f => setTimeout(f, 0);
  globalThis.document = { getElementById: () => ({}) };
  try {
    const rt2 = await freshRuntime('vt-abort-fail', '(tail) => { tail(); return true; }');
    const cmds = await import(resolve(root, 'web-js-vt-abort-fail', 'commands.js'));
    rt2.useCommands({ preventDefault: cmds.preventDefault, stopPropagation: cmds.stopPropagation });
    rt2.clock.agent = true;
    rt2.useShared(); rt2.pr({}); await rt2.pieces();
    const m = rt2.sig(1);
    rt2.effect(() => { if (m() < 0) throw new Error('range(-1)'); });
    const l2 = [];
    const el2 = { isConnected: true, addEventListener: (type, f) => l2.push([type, f]) };
    rt2.on(el2, 'contextmenu', rt2.act(() => {
      rt2.C('preventDefault', []);
      rt2.C('stopPropagation', []);
      rt2.W(m, -1);
    }), rt2.onContextmenu);
    const ev2 = { type: 'contextmenu', defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {} };
    for (const [type, f] of l2) if (type === 'contextmenu') f(ev2);
    expect([ev2.defaultPrevented, ev2.$stopped ?? false, rt2.Poisoned]).toEqual([false, false, true]);
  } finally {
    delete globalThis.document;
    delete globalThis.requestAnimationFrame;
  }
});

test('a contextmenu action whose own render succeeds keeps preventDefault() and stopPropagation() when a post-render focus handler fails', async () => {
  const rt = await freshRuntime('focus-fail');
  const { preventDefault, stopPropagation } = await import(resolve(root, 'web-js-focus-fail', 'commands.js'));
  rt.useCommands({ preventDefault, stopPropagation });
  rt.clock.agent = true;
  const n = rt.sig(1);
  rt.effect(() => { if (n() < 0) throw new Error('range(-1)'); });
  let focused = 0;
  const failFocus = rt.act(() => { focused++; rt.W(n, -1); });
  rt.Hosts.focus = () => failFocus();
  const listeners = [];
  const el = { isConnected: true, addEventListener: (type, f) => listeners.push([type, f]) };
  rt.on(el, 'contextmenu', rt.act(() => {
    rt.C('preventDefault', []);
    rt.C('stopPropagation', []);
    rt.C('focus', ['boomField']);
  }), rt.onContextmenu);
  const ev = { type: 'contextmenu', defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {} };
  for (const [type, f] of listeners) if (type === 'contextmenu') f(ev);
  expect([ev.defaultPrevented, ev.$stopped ?? false, focused, rt.Poisoned]).toEqual([true, true, 1, true]);

  // Same under Sh.commit synchronous fallback (tail runs synchronously, own render succeeds, focus command poisons).
  globalThis.requestAnimationFrame = f => setTimeout(f, 0);
  globalThis.document = { getElementById: () => ({}) };
  try {
    const rt2 = await freshRuntime('vt-focus-fail', '(tail) => { tail(); return true; }');
    const cmds = await import(resolve(root, 'web-js-vt-focus-fail', 'commands.js'));
    rt2.useCommands({ preventDefault: cmds.preventDefault, stopPropagation: cmds.stopPropagation });
    rt2.clock.agent = true;
    rt2.useShared(); rt2.pr({}); await rt2.pieces();
    const m = rt2.sig(1);
    rt2.effect(() => { if (m() < 0) throw new Error('range(-1)'); });
    const failFocus2 = rt2.act(() => rt2.W(m, -1));
    rt2.Hosts.focus = () => failFocus2();
    const l2 = [];
    const el2 = { isConnected: true, addEventListener: (type, f) => l2.push([type, f]) };
    rt2.on(el2, 'contextmenu', rt2.act(() => {
      rt2.C('preventDefault', []);
      rt2.C('stopPropagation', []);
      rt2.C('focus', ['boomField']);
    }), rt2.onContextmenu);
    const ev2 = { type: 'contextmenu', defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {} };
    for (const [type, f] of l2) if (type === 'contextmenu') f(ev2);
    expect([ev2.defaultPrevented, ev2.$stopped ?? false, rt2.Poisoned]).toEqual([true, true, true]);
  } finally {
    delete globalThis.document;
    delete globalThis.requestAnimationFrame;
  }

  // A listening contextmenu stays unprevented even if its failing focus handler calls preventDefault() and stopPropagation().
  const rt3 = await freshRuntime('listen-focus-fail');
  const cmds3 = await import(resolve(root, 'web-js-listen-focus-fail', 'commands.js'));
  rt3.useCommands({ preventDefault: cmds3.preventDefault, stopPropagation: cmds3.stopPropagation });
  rt3.clock.agent = true;
  const k = rt3.sig(1);
  rt3.effect(() => { if (k() < 0) throw new Error('range(-1)'); });
  const failFocus3 = rt3.act(() => { rt3.C('preventDefault', []); rt3.C('stopPropagation', []); rt3.W(k, -1); });
  rt3.Hosts.focus = () => failFocus3();
  const l3 = [];
  const el3 = { isConnected: true, addEventListener: (type, f) => l3.push([type, f]) };
  rt3.on(el3, 'contextmenu', rt3.act(() => {
    rt3.C('focus', ['boomField']);
  }), rt3.onContextmenu);
  const ev3 = { type: 'contextmenu', defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {} };
  for (const [type, f] of l3) if (type === 'contextmenu') f(ev3);
  expect([ev3.defaultPrevented, ev3.$stopped ?? false, rt3.Poisoned]).toEqual([false, false, true]);
});

test('a contextmenu action whose view transition defers its tree update still prevents its event synchronously', async () => {
  globalThis.requestAnimationFrame = f => setTimeout(f, 0);
  globalThis.document = { getElementById: () => ({}) };
  delete globalThis.heldTail;
  try {
    const rt = await freshRuntime('vt-defer');
    const { preventDefault, stopPropagation } = await import(resolve(root, 'web-js-vt-defer', 'commands.js'));
    rt.useCommands({ preventDefault, stopPropagation });
    rt.clock.agent = true;
    rt.useShared(); rt.pr({}); await rt.pieces();
    const listeners = [];
    const el = { isConnected: true, addEventListener: (type, f) => listeners.push([type, f]) };
    rt.on(el, 'contextmenu', rt.act(() => {
      rt.C('preventDefault', []);
      rt.C('stopPropagation', []);
    }), rt.onContextmenu);
    const ev = { type: 'contextmenu', defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {} };
    for (const [type, f] of listeners) if (type === 'contextmenu') f(ev);
    expect(typeof globalThis.heldTail).toBe('function');
    expect([ev.defaultPrevented, ev.$stopped ?? false]).toEqual([true, true]);
  } finally {
    delete globalThis.heldTail;
    delete globalThis.document;
    delete globalThis.requestAnimationFrame;
  }
});

// A dev reload's checkpoint holds the page's commits until the person's next input (dev.mjs `replacementBoundary`),
// which a right-click is: its handler's action commits while the listener runs, so its preventDefault() still counts.
test('a contextmenu releases a dev reload\'s held commits before its handler runs', () => {
  const source = readFileSync(new URL('../../web-js/dev.mjs', import.meta.url), 'utf8');
  const capturing = {};
  const boundary = new Function('addEventListener', 'MessageChannel', `return ${source.slice(source.indexOf('function replacementBoundary('))}`)(
    (type, f, capture) => { if (capture === true) capturing[type] = f; },
    function () { return { port1: {}, port2: { postMessage() {} } }; },
  )(() => () => null);
  const ran = [];
  boundary.freeze();
  expect(boundary.defer(() => ran.push('commit'))).toBe(true);
  capturing.contextmenu({ type: 'contextmenu' });
  ran.push('handler');
  expect(ran).toEqual(['commit', 'handler']);
});

test('a queued then finishes its commands before focus can advance the next send', async () => {
  const rt = await freshRuntime('queue-focus');
  rt.clock.agent = true;
  const log = [];
  let dispatchFocus;
  const field = { isConnected: true, addEventListener(_type, f) { dispatchFocus = f; } };
  rt.useCommands({
    focus: () => () => dispatchFocus({ type: 'focus', target: field }),
    mark: () => value => log.push(value),
  });
  rt.on(field, 'focus', rt.act(() => { log.push('focus'); }), rt.onFocus);
  const slot = rt.sig(null, '?n'), reply = rt.mut('reply', slot, [], 'n', 1, 1);
  rt.data.answer = (_source, [n]) => { log.push(`send:${n}`); return { v: n }; };
  rt.queues([[slot]]);
  reply.then = rt.act(n => {
    if (n === 1) rt.C('focus', []);
    rt.C('mark', [`then:${n}`]);
  }, ['n']);
  rt.commit(() => { rt.M(reply, 'reply', [1]); rt.M(reply, 'reply', [2]); });
  rt.advance(0, false);
  expect(log).toEqual(['send:1', 'focus', 'then:1', 'send:2', 'then:2']);
});

test('nested focus runs between commands and refuses a focus loop at the queue bound', async () => {
  const rt = await freshRuntime('focus-commands');
  rt.clock.agent = true;
  const fields = new Map(), heard = [];
  let blocked = false, loop = false;
  for (const id of ['a', 'b', 'c']) {
    const field = { isConnected: true, addEventListener(_type, f) { fields.set(id, () => f({ type: 'focus', target: field })); } };
    rt.on(field, 'focus', rt.act(() => {
      heard.push(id);
      if (loop) rt.C('focus', [id === 'a' ? 'b' : 'a']);
      else if (id === 'a') { rt.C('focus', ['b']); rt.C('focus', ['c']); }
      else if (id === 'b') blocked = true;
    }), rt.onFocus);
  }
  rt.useCommands({ focus: () => id => { if (id !== 'c' || !blocked) fields.get(id)(); } });
  const start = () => {
    rt.every(0, rt.act(() => rt.C('focus', ['a'])), true, 'focus');
    return rt.advance(0, false);
  };
  expect(start()).toBe(false);
  expect(heard).toEqual(['a', 'b']);
  heard.length = 0;
  loop = true;
  expect(start()).toBe(false);
  expect(heard).toHaveLength(4096);
  expect(rt.journal.filter(line => line.includes('held focus queue is full (4096)'))).toHaveLength(1);
});

test('selection skips a binding retired by a due then during immediate delivery', async () => {
  globalThis.requestAnimationFrame = f => queueMicrotask(f);
  globalThis.document = { getElementById: () => ({}) };
  try {
    const rt = await freshRuntime('selection-binding', 'tail => tail()');
    rt.clock.agent = true;
    rt.useShared(); rt.pr({}); await rt.pieces();
    const field = { isConnected: true, addEventListener() {} };
    let selected = false;
    rt.onSelect(field, rt.act(() => { selected = true; }));
    const reply = rt.mut('reply', rt.sig(null, '?n'), [], 'n', 0, 1);
    rt.data.answer = () => ({ v: 1 });
    reply.then = rt.act(() => { field.isConnected = false; }, ['n']);
    rt.commit(() => rt.M(reply, 'reply', []));
    field.$select();
    expect([field.isConnected, selected]).toEqual([false, false]);
  } finally { delete globalThis.document; delete globalThis.requestAnimationFrame; }
});
