// Timer admission observations and wake planning (LLP 1147).
import { rt } from './rt-link.js';
import { beatAfter, timerOrder } from './beat.js';
import { useTimerWait } from './clock.js';

import { frameAtOrAfter, cap, idleAllowed, ScrollActivity } from './timer-observations.js';
export { frameAtOrAfter, cap, idleAllowed, ScrollActivity } from './timer-observations.js';

export function timerWaits() {
  if (rt.timerWait) { return; }
  const activity = new ScrollActivity(), clock = rt.clock, watched = new WeakMap();
  let frame = 0, idle = 0, timeout = 0, batchWake = 0, generation = 0, intersecting = true, takeoverAt = -Infinity,
    admitting = false, interrupted = null, observed = new WeakMap();
  const heldBy = t => { const mark = observed.get(t); return mark != null && mark.due === t.due && mark.gen === t.gen; };
  const offscreen = () => document.hidden || !intersecting;
  const current = token => token === generation && !clock.agent;
  const requestFrame = () => {
    if (frame || offscreen() || clock.agent) { return; }
    const token = generation;
    frame = requestAnimationFrame(() => { if (!current(token)) { return; } frame = 0; control.check(true); });
  };
  const later = (delay = 0) => {
    clearTimeout(timeout);
    const token = generation;
    timeout = setTimeout(() => { if (!current(token)) { return; } timeout = 0; control.check(); }, Math.min(2147483647, delay));
  };
  function resume(inFrame, cutoff, ordinaryDrained) {
    const token = generation;
    batchWake = setTimeout(() => {
      if (!current(token)) return;
      batchWake = 0;
      control.check(inFrame, cutoff, ordinaryDrained);
    }, 0);
  }
  function fire(t, now) {
    observed.delete(t);
    const nominal = t.due, gen = t.gen;
    if (t.once) { clock.timers.splice(clock.timers.indexOf(t), 1); }
    else { t.due = beatAfter(nominal, t.ms, now); }
    const due = t.due;
    (clock.timerFirings ??= Array(7).fill(0))[t.wait]++;
    admitting = true;
    try { rt.fireTimer(t); } finally { admitting = false; }
    clock.now = Math.max(clock.now, rt.wall());
    if (!t.once && clock.timers.includes(t)) {
      if (t.gen !== gen || t.due !== due) { t.due = clock.now + t.ms; }
      else { t.due = beatAfter(nominal, t.ms, clock.now); }
    }
  }
  const control = useTimerWait({
    generation: () => generation,
    admitting: () => admitting || !!batchWake,
    cutoff(to, wall) { return wall ? Math.min(to, interrupted?.cutoff ?? Infinity) : Math.max(to, takeoverAt); },
    pendingCutoff: () => interrupted?.cutoff ?? Infinity,
    execution(t, wall) { if (!wall && t.due <= takeoverAt) { return takeoverAt; } return !t.wait ? t.due : wall ? cap(t) : t.wait === 1 ? frameAtOrAfter(t.due) : t.due; },
    wake(t) { return !t.wait ? t.due + (t.tolerance ?? 0) : Math.min(cap(t), t.due > clock.now || !heldBy(t) ? t.due : Infinity); },
    check(inFrame = false, cutoff, ordinaryDrained = null) {
      if (clock.stopped) { interrupted = null; observed = new WeakMap(); return; }
      if (control.admitting() || clock.agent || rt.poisoned?.()) { return; }
      if (interrupted) {
        ({ inFrame, cutoff } = interrupted);
        ordinaryDrained = false;
      }
      const now = cutoff ?? Math.max(clock.now, rt.wall());
      if (!ordinaryDrained) {
        if (ordinaryDrained === null && !clock.timers.some(t => t.wait && t.due <= now)) return;
        // A change receipt yields at its publication boundary. Waits must see every receipt due by this cutoff.
        let drained = false;
        for (let steps = 0; steps < 4096; steps++) {
          const step = rt.advance(now, true);
          if (!step) { drained = true; break; }
          if (step !== true) { rt.drive(); return; }
          if (clock.stopped) { observed = new WeakMap(); return; }
          if (clock.agent || rt.poisoned?.()) return;
        }
        if (rt.mutationHeld?.(now)) {
          // Publication can span wakes. Work after this cutoff cannot cancel an eligible wait in this turn.
          interrupted = { inFrame, cutoff: now };
          observed = new WeakMap();
          rt.drive();
          return;
        }
        if (!drained) { resume(inFrame, now, false); return; }
      }
      interrupted = null;
      const supported = 'onscrollend' in window;
      const scrolling = () => !offscreen() && (activity.sample(Math.max(clock.now, rt.wall()), supported, inFrame) || rt.collectionScrollPending?.() === true);
      const held = () => clock.timers.filter(t => t.wait && t.due <= now && cap(t) > now).sort((a, b) => a.due - b.due || timerOrder(a, b));
      // Continuations armed by this batch belong to the next admission turn (LLP 1147 D4).
      for (let steps = 0; steps <= 4096 && !clock.agent && !clock.stopped && !rt.poisoned?.(); steps++) {
        const scroll = scrolling();
        const demand = clock.timers.some(t => t.frame) || scroll || clock.timers.some(t => t.wait === 1 && t.due <= clock.now);
        const waiting = held();
        const next = waiting.find(t => t.wait === 1 ? inFrame || offscreen() : t.wait === 2 ? inFrame || !demand || offscreen() : t.wait === 3 && !scroll);
        if (!next) {
          if (waiting.some(t => t.wait <= 2 || t.wait === 3 && scroll)) { requestFrame(); }
          break;
        }
        if (steps === 4096) {
          resume(inFrame, now, true);
          return;
        }
        fire(next, now);
      }
      if (clock.stopped) { observed = new WeakMap(); return; }
      if (clock.agent || rt.poisoned?.()) { return; }
      if (scrolling() && (activity.moving.size || rt.collectionScrollPending?.() === true) && held().length) { requestFrame(); }
      if (held().some(t => t.wait === 4) && !idle) {
        const token = generation;
        const run = () => {
          if (!current(token)) { return; } idle = 0;
          if (clock.stopped) { observed = new WeakMap(); return; }
          if (batchWake || rt.poisoned?.()) { return; }
          const at = Math.max(clock.now, rt.wall());
          if (rt.mutationHeld?.(at)) { observed = new WeakMap(); rt.drive(); return; }
          clock.now = at;
          const busyScroll = !offscreen() && (activity.sample(at, supported, false) || rt.collectionScrollPending?.() === true);
          const animations = document.getAnimations().filter(a => a.timeline === document.timeline && a.playState === 'running' && a.playbackRate !== 0);
          let next = rt.nextMutation();
          for (const t of clock.timers) { next = Math.min(next, t.wait === 4 && t.due <= at ? cap(t) : t.due); }
          const allowed = idleAllowed({ scroll: busyScroll, demand: clock.timers.some(t => t.frame) || animations.length > 0, applying: rt.busy(), ordinary: rt.nextMutation() <= at || clock.timers.some(t => t.wait !== 4 && t.due <= at), next }, at);
          let admitted = false;
          if (allowed) {
            const t = held().find(t => t.wait === 4);
            if (t) { fire(t, at); admitted = true; rt.drive(); }
          }
          if (animations.length) { const fresh = animations.filter(a => watched.get(a) !== a.finished);
            for (const a of fresh) { watched.set(a, a.finished); }
            if (fresh.length) { Promise.allSettled(fresh.map(a => a.finished)).then(() => { if (current(token)) { control.check(); } }); }
            later(100); }
          else if (admitted && held().some(t => t.wait === 4)) { later(0); }
          else if (held().some(t => t.wait === 4) && Number.isFinite(next)) { later(Math.max(1, next - at)); }
        };
        if (typeof requestIdleCallback === 'function') { idle = requestIdleCallback(run); }
        else if (offscreen()) { idle = setTimeout(run, 0); }
        else { idle = requestAnimationFrame(() => { if (current(token)) { idle = setTimeout(run, 0); } }); }
      }
      for (const t of held()) { observed.set(t, { due: t.due, gen: t.gen }); }
      rt.drive();
    },
    takeover() { generation++; interrupted = null; observed = new WeakMap(); globalThis.cancelAnimationFrame?.(frame); clearTimeout(timeout); clearTimeout(batchWake); rt.pauseTimers?.(); frame = 0; idle = 0; batchWake = 0; },
  });
  let agent = clock.agent;
  Object.defineProperty(clock, 'agent', {
    configurable: true, get: () => agent,
    set(value) {
      if (value && !agent) { takeoverAt = clock.now = Math.max(clock.now, rt.wall()); control.takeover(); }
      if (!value) { takeoverAt = -Infinity; }
      agent = value;
    },
  });
  if (typeof document === 'undefined' || typeof window === 'undefined') { return; }
  const changed = () => { if (!clock.agent) { if (offscreen()) { control.check(); } else { requestFrame(); } } };
  document.addEventListener('scroll', e => { activity.moved(e.target === document ? document.scrollingElement : e.target, rt.wall()); changed(); }, true);
  document.addEventListener('scrollend', e => { activity.ended(e.target === document ? document.scrollingElement : e.target); changed(); }, true);
  for (const type of ['pointerdown', 'pointerup', 'pointercancel', 'touchstart', 'touchend', 'touchcancel']) {
    document.addEventListener(type, e => {
      if (type.startsWith('touch')) { for (const t of e.changedTouches) { type === 'touchstart' ? activity.hold('t' + t.identifier, e.target) : activity.lift('t' + t.identifier); } }
      else if (e.pointerType !== 'touch') { type === 'pointerdown' ? activity.hold('p' + e.pointerId, e.target) : activity.lift('p' + e.pointerId); }
      changed();
    }, { passive: true, capture: true });
  }
  document.addEventListener('wheel', () => { activity.wheelUntil = rt.wall() + 100; requestFrame(); }, { passive: true, capture: true });
  document.addEventListener('visibilitychange', changed);
  window.visualViewport?.addEventListener('scroll', () => { activity.moved(window.visualViewport, rt.wall()); changed(); }, { passive: true });
  window.visualViewport?.addEventListener('scrollend', () => { activity.ended(window.visualViewport); changed(); }, { passive: true });
  if (typeof IntersectionObserver === 'function') {
    const cover = document.createElement('div');
    cover.style.cssText = 'position:fixed;inset:0;pointer-events:none'; cover.setAttribute('aria-hidden', 'true');
    // Prepend ahead of `<head>` so `head + body` and `<body>:last-child` both hold without invalidating `<body>`.
    document.documentElement.prepend(cover);
    new IntersectionObserver(entries => { intersecting = entries.at(-1).isIntersecting; changed(); }).observe(cover);
  }
}
