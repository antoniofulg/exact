import { afterEach, expect, mock, test } from 'bun:test';
import { createTimerScheduler } from '../web/timer-glue.js';
const rt = {};
mock.module('./rt-link.js', () => ({ rt }));
mock.module('./clock.js', () => ({ useTimerWait: control => rt.timerWait = control }));
const { timerWaits } = await import('./timer-waits.js');
const globals = ['document', 'window', 'IntersectionObserver', 'requestAnimationFrame', 'cancelAnimationFrame', 'requestIdleCallback', 'setTimeout', 'clearTimeout'];
const original = Object.fromEntries(globals.map(name => [name, Object.getOwnPropertyDescriptor(globalThis, name)]));
afterEach(() => {
  for (const name of globals) {
    if (original[name]) { Object.defineProperty(globalThis, name, original[name]); }
    else { delete globalThis[name]; }
  }
});
function fixture() {
  let now = 0, serial = 0, intersect;
  const frames = new Map(), timeouts = new Map(), idles = new Map(), events = new Map(), fired = [];
  const scroller = { scrollLeft: 0, scrollTop: 0, isConnected: true };
  const document = {
    hidden: false, documentElement: { prepend() {} }, scrollingElement: scroller, timeline: {}, animations: [],
    addEventListener(type, f) { events.set(type, f); }, getAnimations() { return this.animations; },
    createElement() { return { style: {}, setAttribute() {}, remove() {} }; },
  };
  Object.assign(globalThis, {
    document, window: { onscrollend: null },
    IntersectionObserver: class { constructor(f) { intersect = f; } observe() {} disconnect() {} },
    requestAnimationFrame(f) { frames.set(++serial, f); return serial; }, cancelAnimationFrame(id) { frames.delete(id); },
    requestIdleCallback(f) { idles.set(++serial, f); return serial; },
    setTimeout(f, delay) { timeouts.set(++serial, {f, due: now + delay}); return serial; }, clearTimeout(id) { timeouts.delete(id); },
  });
  for (const key of Object.keys(rt)) { delete rt[key]; }
  Object.assign(rt, { clock: { now: 0, agent: false, timers: [] }, wall: () => now, nextMutation: () => Infinity, busy: () => false,
    advance(to) { rt.clock.now = to; }, drive() {}, fireTimer(t) { fired.push(t.name); t.action?.(); } });
  timerWaits();
  const run = queue => { const pending = [...queue.values()]; queue.clear(); for (const f of pending) { (typeof f === 'function' ? f : f.f)(); } };
  return {
    fired, frames, timeouts, idles, document, scroller,
    now() { return now; },
    at(time) { now = time; rt.clock.now = time; },
    task(wait, action) { const t = {name: 'task' + rt.clock.timers.length, i: rt.clock.timers.length, due: 10, ms: 10, once: true, wait, action}; rt.clock.timers.push(t); return t; },
    check() { rt.timerWait.check(); }, frame() { run(frames); }, idle() { run(idles); },
    timeout() {
      const due = [...timeouts.values()].sort((a,b) => a.due - b.due)[0];
      if (due) {
        now = due.due;
        const ready = [...timeouts].filter(([, task]) => task.due <= now);
        for (const [id] of ready) { timeouts.delete(id); }
        for (const [, task] of ready) { task.f(); }
      }
    },
    event(type, data = {}) { events.get(type)?.({ target: scroller, ...data }); },
    intersect(value) { intersect([{ isIntersecting: value }]); },
  };
}
test('a render installs clock rules without a browser window', () => {
  delete globalThis.window;
  globalThis.document = {};
  delete rt.timerWait;
  rt.clock = { agent: true };

  timerWaits();

  expect(rt.timerWait.execution({ due: 10, wait: 2 }, false)).toBe(10);
});
test('an advance that stops on a journal line ends the check, and drive schedules the rest', () => {
  const f = fixture();
  let advances = 0, drives = 0;
  rt.advance = () => ++advances < 4 ? 'refused advance: 4096 commits in one advance (TIMER_FIRE_LIMIT)' : false;
  rt.drive = () => { drives++; };
  f.task(1); f.task(4); f.at(10); f.check();
  expect([advances, drives, f.fired, f.frames.size, f.idles.size]).toEqual([1, 1, [], 0, 0]);
});
test('a frame wait requests a callback and a stale callback cannot admit after takeover', () => {
  const f = fixture(); f.task(1); f.at(10); f.check();
  expect(f.fired).toEqual([]); expect(f.frames.size).toBe(1);
  const old = [...f.frames.values()][0];
  rt.clock.agent = true; rt.clock.agent = false; old();
  expect(f.fired).toEqual([]);
  f.check(); f.frame(); expect(f.fired).toEqual(['task0']);
});
test('update demand is sampled again when demand ends before its requested callback', () => {
  const f = fixture(); f.task(2); rt.clock.timers.push({frame:true, due:100}); f.at(10); f.check();
  expect(f.fired).toEqual([]);
  rt.clock.timers.pop(); f.check(); expect(f.fired).toEqual(['task0']);
});
test('each admitted batch resamples demand before selecting another held firing', () => {
  const f = fixture();
  f.task(3, () => rt.clock.timers.push({ frame: true, due: 30 })); f.task(2);
  f.at(10); f.check();
  expect(f.fired).toEqual(['task0']);
  f.frame(); expect(f.fired).toEqual(['task0', 'task1']);
});
test('a full admission batch resumes at its original cutoff', () => {
  const f = fixture();
  const cutoffs = [];
  rt.advance = to => { cutoffs.push(to); };
  for (let i = 0; i < 4097; i++) f.task(3);
  f.at(10);
  f.check();
  expect(f.fired.length).toBe(4096);
  expect([...f.timeouts.values()].map(task => task.due)).toEqual([10]);
  f.timeout();
  expect(f.fired.length).toBe(4097);
  expect(f.now()).toBe(10);
  expect(cutoffs).toEqual([10]);
});
test('a full ordinary batch resumes at its original cutoff before admitting a wait', () => {
  for (const drop of [false, true]) {
    const f = fixture();
    let remaining = 4097;
    const cutoffs = [];
    rt.advance = to => {
      cutoffs.push(to);
      if (!remaining) return false;
      remaining--;
      if (drop && remaining === 1) rt.clock.timers.length = 0;
      return true;
    };
    f.task(2, () => { expect(remaining).toBe(0); });
    f.at(10);
    f.check();
    expect(f.fired).toEqual([]);
    expect(remaining).toBe(1);
    f.timeout();
    expect(f.fired).toEqual(drop ? [] : ['task0']);
    expect(cutoffs).toHaveLength(4098);
    expect(new Set(cutoffs)).toEqual(new Set([10]));
  }
});
test('a held continuation interrupts the turn at its original cutoff', () => {
  const f = fixture();
  const waiting = f.task(3);
  const cutoffs = [];
  let held = true;
  rt.mutationHeld = () => held;
  rt.advance = to => {
    cutoffs.push(to);
    if (to >= 11) rt.clock.timers = rt.clock.timers.filter(t => t !== waiting);
    return false;
  };
  f.at(10);
  f.check();
  expect(f.fired).toEqual([]);
  held = false;
  f.at(20);
  f.check();
  expect(cutoffs).toEqual([10, 10]);
  expect(f.fired).toEqual(['task0']);
});
test('touch holds survive pointer cancellation, old scroll completion and the first finger lifting', () => {
  const f = fixture(); f.task(3);
  f.event('touchstart', { changedTouches: [{identifier:1}, {identifier:2}] });
  f.event('pointercancel', { pointerType:'touch', pointerId:1 });
  f.event('scrollend'); f.at(10); f.check();
  expect(f.fired).toEqual([]);
  f.event('touchend', { changedTouches:[{identifier:1}] }); f.frame(); expect(f.fired).toEqual([]);
  f.event('touchend', { changedTouches:[{identifier:2}] }); f.frame(); expect(f.fired).toEqual(['task0']);
});
test('scroll and idle waits include the collection final report and owed scroll event', () => {
  for (const supported of [false, true]) {
    const f = fixture();
    if (!supported) { delete window.onscrollend; }
    let pending = true;
    rt.collectionScrollPending = () => pending;
    f.task(3); f.task(4); f.event('scroll'); f.at(200); f.frame(); f.idle();
    expect(f.fired).toEqual([]);
    f.event('scrollend'); f.frame(); f.idle();
    expect(f.fired).toEqual([]);
    pending = false; f.frame(); f.idle();
    expect(f.fired).toEqual(['task0', 'task1']);
  }
});
test('an idle wait alone keeps an opportunity for an outstanding collection report', () => {
  const f = fixture();
  let pending = true;
  rt.collectionScrollPending = () => pending;
  f.task(4); f.at(10); f.check(); f.idle();
  expect(f.fired).toEqual([]);
  expect(f.frames.size).toBeGreaterThan(0);
  pending = false; f.frame(); f.idle();
  expect(f.fired).toEqual(['task0']);
});
test('movement survives a lift and a delivered offscreen report releases the wait', () => {
  const f = fixture(); f.task(3); f.event('scroll'); f.at(10); f.check();
  f.intersect(true); f.frame(); expect(f.fired).toEqual([]);
  f.intersect(false); expect(f.fired).toEqual(['task0']);
});
test('idle notices a paused animation at its probe', () => {
  const f = fixture();
  const animation = { timeline:f.document.timeline, playState:'running', playbackRate:1, finished:new Promise(() => {}) };
  f.document.animations = [animation]; f.task(4); f.at(10); f.check(); f.idle();
  expect(f.fired).toEqual([]);
  animation.playState = 'paused'; f.timeout(); f.idle(); expect(f.fired).toEqual(['task0']);
});


test('a timeout cannot declare a visible scroll complete after a blocked frame callback', () => {
  const f = fixture(); f.task(3); f.event('scroll'); f.at(1200); f.check();
  expect(f.fired).toEqual([]);
  f.frame(); expect(f.fired).toEqual(['task0']);
});
test('an idle callback resamples frame demand after the previous action', () => {
  const f = fixture();
  f.task(4, () => rt.clock.timers.push({frame:true, due:30})); f.task(4); f.at(10); f.check(); f.idle();
  expect(f.fired).toEqual(['task0']);
  f.check(); f.idle(); expect(f.fired).toEqual(['task0']);
  rt.clock.timers = rt.clock.timers.filter(t => !t.frame); f.check(); f.idle();
  expect(f.fired).toEqual(['task0','task1']);
});

test('a queued idle callback rechecks timer suspension and poison', () => {
  for (const blocked of ['stopped', 'poisoned']) {
    const f = fixture(); f.task(4); f.at(10); f.check();
    expect(f.idles.size).toBe(1);
    if (blocked === 'stopped') { rt.clock.stopped = true; }
    else { rt.poisoned = () => true; }
    f.idle();
    expect(f.fired).toEqual([]);
    if (blocked === 'stopped') {
      rt.clock.stopped = false; f.check(); f.idle();
      expect(f.fired).toEqual(['task0']);
    }
  }
});

test('the wasm scheduler requests a frame when its nominal check first reports held work', () => {
  const f = fixture(), firings = [];
  let waiting = [10, -1, -1, -1];
  const scheduler = createTimerScheduler({ now: f.now, advance() {}, release(kinds, cutoff) {
    if (waiting[0] >= 0 && waiting[0] <= cutoff) { waiting = [-2, -1, -1, -1]; }
    if ((kinds & 2) && waiting[0] === -2) { waiting = [-1, -1, -1, -1]; firings.push(cutoff); }
    scheduler.update(firings.length ? null : 110, false, waiting);
    return {};
  } });
  scheduler.update(110, false, waiting);
  f.timeout();
  expect(f.now()).toBe(10);
  expect(firings).toEqual([]);
  expect(f.frames.size).toBe(1);
  f.frame();
  expect(firings).toEqual([10]);
  scheduler.dispose();
});
test('the wasm scheduler joins collection acknowledgement before releasing a scroll wait', () => {
  const f = fixture(), firings = [];
  let waiting = [-1, -1, 10, -1], pending = true;
  const scheduler = createTimerScheduler({now:f.now, advance() {}, scrollPending:() => pending, release(kinds) {
    waiting = [-1, -1, -2, -1];
    if (kinds & 8) {waiting[2] = -1; firings.push('published');}
    scheduler.update(null, false, waiting);
    return {};
  }});
  scheduler.update(110, false, waiting); f.at(10); f.frame();
  expect(firings).toEqual([]);
  pending = false; f.frame();
  expect(firings).toEqual(['published']);
  scheduler.dispose();
});

test('the wasm scheduler resamples idle demand and discards callbacks after reset', () => {
  const f = fixture(), firings = [];
  let count = 2, waiting = [-1, -1, -1, 10], demand = false;
  const scheduler = createTimerScheduler({ now: f.now, advance() {}, present() {}, release(kinds, cutoff) {
    if ((kinds & 16) && count) { count--; firings.push(cutoff); demand = true; }
    waiting = [-1, -1, -1, count ? -2 : -1];
    scheduler.update(1010, demand, waiting);
    return {};
  } });
  scheduler.update(1010, false, waiting);
  f.timeout(); f.idle();
  expect(firings).toEqual([10]);
  f.timeout(); f.idle();
  expect(firings).toEqual([10]);
  demand = false; scheduler.update(1010, false, waiting); f.timeout();
  const stale = [...f.idles.values()][0];
  expect(stale).toBeDefined();
  scheduler.reset(); stale();
  expect(firings).toEqual([10]);
  scheduler.dispose();
});

test('wake keeps past-due unchecked waits finite and restores them after clock.stopped', () => {
  const f = fixture();
  const scrollTask = f.task(3), frameTask = f.task(1);
  f.at(20);
  // Before check() observes them, past-due waited timers must wake at due (not Infinity / cap).
  expect(rt.timerWait.wake(scrollTask)).toBe(10);
  expect(rt.timerWait.wake(frameTask)).toBe(10);
  // Once check() holds a timer (scrolling or waiting for a frame), wake falls back to cap without busy-looping.
  f.event('scroll');
  f.check();
  expect(rt.timerWait.wake(scrollTask)).toBe(Infinity);
  expect(rt.timerWait.wake(frameTask)).toBe(110);
  // If a frame callback runs while clock.stopped is true, wake drops the held mark so drive() re-checks after resume.
  rt.clock.stopped = true;
  f.frame();
  expect(f.fired).toEqual([]);
  rt.clock.stopped = false;
  expect(rt.timerWait.wake(scrollTask)).toBe(10);
  expect(rt.timerWait.wake(frameTask)).toBe(10);
});

test('the wasm scheduler keeps timeout wakes armed while requestFrame is pending or deadlines are short', () => {
  let now = 0, serial = 0;
  const frames = new Map(), timers = new Map(), fired = [];
  const runTimeout = () => {
    const [id, task] = [...timers.entries()].sort((a, b) => a[1].due - b[1].due)[0];
    timers.delete(id);
    now = Math.max(now, task.due);
    task.fn();
  };
  const scheduler = createTimerScheduler({
    now: () => now,
    advance(time) {
      fired.push(time);
      scheduler.update(fired.length === 1 ? time + 50 : fired.length === 2 ? time : null);
    },
    raf(fn) { frames.set(++serial, fn); return serial; }, cancel(id) { frames.delete(id); },
    delay(fn, ms) { timers.set(++serial, { fn, ms, due: now + ms }); return serial; }, clearDelay(id) { timers.delete(id); },
  });
  // Trigger 1: pending requestFrame() before a tab hides (rAF paused, each === false) must not suppress timeouts.
  scheduler.update(2000);
  scheduler.requestFrame();
  expect(frames.size).toBe(1);
  expect(timers.size).toBe(1);
  runTimeout();
  expect(fired).toEqual([2000]);
  // Trigger 2: short (<= 133.33ms) and immediate (due <= now) deadlines still wake via timeout while rAF stays paused.
  expect(timers.size).toBe(1);
  expect([...timers.values()][0].ms).toBe(50);
  runTimeout();
  expect(fired).toEqual([2000, 2050]);
  expect(timers.size).toBe(1);
  expect([...timers.values()][0].ms).toBe(0);
  runTimeout();
  expect(fired).toEqual([2000, 2050, 2050]);
  expect(timers.size).toBe(0);
  scheduler.dispose();
});

test('both timer-wait covers prepend ahead of head regardless of body and skip creation without IntersectionObserver', () => {
  for (const hasBody of [true, false]) {
    for (const hasIO of [true, false]) {
      const ops = [], body = hasBody ? {} : null;
      let created = 0, removed = 0;
      const f = fixture();
      f.document.body = body;
      f.document.createElement = () => ({ style: {}, setAttribute() {}, remove() { removed++; }, id: ++created });
      f.document.documentElement = {
        append() { ops.push('append'); },
        insertBefore() { ops.push('insertBefore'); },
        prepend(node) { ops.push(['prepend', node.id]); },
      };
      if (!hasIO) delete globalThis.IntersectionObserver;
      delete rt.timerWait;
      timerWaits();
      const scheduler = createTimerScheduler({ now: f.now, advance() {}, release() { return {}; } });
      scheduler.update(100, false, [10, -1, -1, -1]);
      scheduler.dispose();
      const expected = hasIO ? [['prepend', 1], ['prepend', 2]] : [];
      expect([hasBody, hasIO, ops, created, removed]).toEqual([hasBody, hasIO, expected, hasIO ? 2 : 0, hasIO ? 1 : 0]);
    }
  }
});
