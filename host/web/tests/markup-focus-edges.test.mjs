import { expect, test } from 'bun:test';
import { focusNode, focusPreventedScroll } from '../navigation/focus.js';
import { engines, engineTest, editorPage, setupCaseWrap } from './markup-focus-fixture.mjs';

// Focus-tracking edge cases across both web targets and all three engines:
// shadow roots (open/closed removal and closed reparenting during `blur`),
// date/time inputs switching type in `blur`, same-origin/nested iframes,
// `<form>` elements whose controls shadow DOM properties (`matches`, `focus`, etc.),
// `<html tabindex="-1">` / `<body tabindex="-1">` origins, and untrusted `FocusEvent`s.
for (const engine of engines) for (const runtime of [false, true]) engineTest[engine](`${engine}${runtime ? ' (JS runtime)' : ''}: preventScroll tracking across shadow, iframe, form, root and untrusted focus edges`, async () => {
  await editorPage(engine, runtime, async page => {
    const setup = () => setupCaseWrap(page);

    // 1. Open and closed shadow roots (removal and reparenting in `blur`) and date input type switch.
    await setup();
    const fromShadow = await page.evaluate(async () => {
      const wrap = document.getElementById('case-wrap');
      document.getElementById('spacer').style.height = '3000px';
      const far = document.getElementById('far');

      // 1a. Single open shadow root, remove inner input in `blur`.
      const host = document.createElement('div');
      host.id = 'shost';
      const sr = host.attachShadow({ mode: 'open' });
      const sinput = document.createElement('input');
      sinput.id = 'sinput';
      sr.append(sinput);
      wrap.prepend(host);
      sinput.focus();
      await window.frames(1);
      window.scrollTo(0, 0);
      await window.frames(1);
      sinput.addEventListener('blur', () => sinput.remove(), { once: true });
      window.command('focus', ['far', true]);
      const installed1 = await window.mountEditor(far);
      const singleRemoved = [document.activeElement?.id ?? '', installed1.classList.contains('exact-markdown-editor'), await window.settled()];
      installed1.removeAttribute('markup');
      installed1.exactMarkup.sync();
      document.getElementById('far').setAttribute('markup', 'markdown');

      // 1b. Nested open shadow roots, remove middle host in `blur`.
      const outer = document.createElement('div');
      outer.id = 'souter';
      const osr = outer.attachShadow({ mode: 'open' });
      const mid = document.createElement('div');
      mid.id = 'smid';
      const msr = mid.attachShadow({ mode: 'open' });
      const deep = document.createElement('input');
      deep.id = 'sdeep';
      msr.append(deep);
      osr.append(mid);
      wrap.prepend(outer);
      deep.focus();
      await window.frames(1);
      window.scrollTo(0, 0);
      await window.frames(1);
      deep.addEventListener('blur', () => mid.remove(), { once: true });
      window.command('focus', ['far', true]);
      const installed2 = await window.mountEditor(document.getElementById('far'));
      const nestedRemoved = [document.activeElement?.id ?? '', installed2.classList.contains('exact-markdown-editor'), await window.settled()];
      installed2.removeAttribute('markup');
      installed2.exactMarkup.sync();
      document.getElementById('far').setAttribute('markup', 'markdown');

      // 1c. Raw `focus()` inside open shadow input's `blur` must not inherit `preventScroll=true`.
      const sinput2 = document.createElement('input');
      sinput2.id = 'sinput2';
      sr.append(sinput2);
      sinput2.focus();
      await window.frames(1);
      window.scrollTo(0, 0);
      await window.frames(1);
      const native3 = document.getElementById('far');
      sinput2.addEventListener('blur', () => native3.focus({ preventScroll: true }), { once: true });
      window.command('focus', ['far', true]);
      await window.frames();
      window.scrollTo(0, 0);
      await window.frames(1);
      const installed3 = await window.mountEditor(native3);
      await window.frames();
      const rawInShadowBlurScrolled = Math.round(window.scrollY) > 2000;
      installed3.removeAttribute('markup');
      installed3.exactMarkup.sync();
      document.getElementById('far').setAttribute('markup', 'markdown');

      // 1d. Date input switching to `type="text"` in `blur` and closed shadow removal/reparenting.
      const checkOrigin = async (make, setupBlur) => {
        const el = make();
        el.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        const curFar = document.getElementById('far');
        const cleanups = [];
        const listen = (target, type, fn, cap = false) => {
          target.addEventListener(type, fn, cap);
          cleanups.push(() => target.removeEventListener(type, fn, cap));
        };
        setupBlur(el, curFar, listen);
        try {
          window.command('focus', ['far', true]);
        } finally {
          for (const off of cleanups) off();
        }
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        const mounted = await window.mountEditor(curFar);
        const y = await window.settled();
        mounted.removeAttribute('markup');
        mounted.exactMarkup.sync();
        document.getElementById('far').setAttribute('markup', 'markdown');
        return [document.activeElement?.id ?? '', y > 2000];
      };
      const mkDate = () => { const d = document.createElement('input'); d.type = 'date'; wrap.prepend(d); return d; };
      const mkClosed = () => {
        const h = document.createElement('div');
        const csr = h.attachShadow({ mode: 'closed' });
        const i = document.createElement('input');
        csr.append(i);
        wrap.prepend(h);
        return i;
      };
      const other = document.createElement('button');
      other.id = 'shadow-other';
      other.textContent = 'other';
      wrap.prepend(other);

      const dateToText = await checkOrigin(mkDate, (d, _f, listen) => listen(d, 'blur', () => { d.type = 'text'; }));
      const dateToTextRaw = await checkOrigin(mkDate, (d, f, listen) => listen(d, 'blur', () => { d.type = 'text'; f.focus({ preventScroll: true }); }));
      const closedRemoved = await checkOrigin(mkClosed, (i, _f, listen) => listen(i, 'blur', () => i.remove()));
      const closedRemovedRaw = await checkOrigin(mkClosed, (i, f, listen) => listen(i, 'blur', () => { i.remove(); f.focus({ preventScroll: true }); }));
      const closedReparented = await checkOrigin(mkClosed, (i, _f, listen) => listen(i, 'blur', () => wrap.prepend(i)));
      const closedReparentedRawBlur = await checkOrigin(mkClosed, (i, f, listen) => listen(i, 'blur', () => { wrap.prepend(i); f.focus({ preventScroll: true }); }));
      const closedReparentedRawFocusout = await checkOrigin(mkClosed, (i, f, listen) => {
        listen(i, 'blur', () => wrap.prepend(i));
        listen(i, 'focusout', () => f.focus({ preventScroll: true }));
      });
      const closedReparentedStopFocusout = await checkOrigin(mkClosed, (i, _f, listen) => {
        listen(i, 'blur', () => wrap.prepend(i));
        listen(window, 'focusout', e => { if (e.target === i) e.stopImmediatePropagation(); }, true);
      });
      const closedReparentedStopFocusoutRedirect = await checkOrigin(mkClosed, (i, f, listen) => {
        let redirected = false;
        listen(i, 'blur', () => wrap.prepend(i));
        listen(window, 'focusout', e => {
          if (e.target !== i || redirected) return;
          redirected = true;
          e.stopImmediatePropagation();
          other.focus({ preventScroll: true });
          f.focus({ preventScroll: true });
        }, true);
      });
      return {
        singleRemoved, nestedRemoved, rawInShadowBlurScrolled,
        dateToText, dateToTextRaw, closedRemoved, closedRemovedRaw,
        closedReparented, closedReparentedRawBlur, closedReparentedRawFocusout,
        closedReparentedStopFocusout, closedReparentedStopFocusoutRedirect,
      };
    });
    expect(fromShadow).toEqual({
      singleRemoved: ['far', true, 0],
      nestedRemoved: ['far', true, 0],
      rawInShadowBlurScrolled: true,
      dateToText: ['far', false],
      dateToTextRaw: ['far', true],
      closedRemoved: ['far', false],
      closedRemovedRaw: ['far', true],
      closedReparented: ['far', false],
      closedReparentedRawBlur: ['far', true],
      closedReparentedRawFocusout: ['far', true],
      closedReparentedStopFocusout: ['far', false],
      closedReparentedStopFocusoutRedirect: ['far', true],
    });

    // 2. Same-origin iframe outgoing blur/focusout: a raw `focus()` called from inside the
    // outgoing frame's `blur`, `focusout`, window `blur`, earlier capture `blur`, or a nested
    // same-origin iframe's `blur` must not inherit the outer `preventScroll=true`, while a
    // nested Contract `focus("far", true)` (including followed by `blur("far")`) keeps it.
    await setup();
    const iframeOutgoing = await page.evaluate(async () => {
      const wrap = document.getElementById('case-wrap');
      document.getElementById('spacer').style.height = '3000px';
      const frame = document.createElement('iframe');
      frame.id = 'out-frame';
      frame.srcdoc = '<!doctype html><input id="inner">';
      frame.style.width = '120px';
      frame.style.height = '40px';
      const loaded = new Promise(ok => frame.addEventListener('load', ok, { once: true }));
      wrap.prepend(frame);
      await loaded;

      const runFrameCase = async mode => {
        const inner = frame.contentDocument.getElementById('inner');
        const far = document.getElementById('far');
        inner.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        let ran = false;
        const cleanups = [];
        const listen = (target, type, fn, cap = false) => {
          target.addEventListener(type, fn, cap);
          cleanups.push(() => target.removeEventListener(type, fn, cap));
        };
        if (mode === 'inner-blur-raw') {
          listen(inner, 'blur', () => { if (!ran) { ran = true; far.focus(); } });
        } else if (mode === 'inner-focusout-raw') {
          listen(inner, 'focusout', () => { if (!ran) { ran = true; far.focus({ preventScroll: true }); } });
        } else if (mode === 'frame-win-blur-raw') {
          listen(frame.contentWindow, 'blur', e => { if (e.target === frame.contentWindow && !ran) { ran = true; far.focus({ preventScroll: true }); } });
        } else if (mode === 'frame-cap-blur-raw') {
          listen(frame.contentWindow, 'blur', e => { if (e.target === inner && !ran) { ran = true; far.focus({ preventScroll: true }); } }, true);
        } else if (mode === 'frame-stop-blur-raw') {
          listen(frame.contentWindow, 'blur', e => { if (e.target === inner && !ran) { ran = true; e.stopImmediatePropagation(); far.focus({ preventScroll: true }); } }, true);
        } else if (mode === 'frame-stop-both') {
          listen(frame.contentWindow, 'blur', e => e.stopImmediatePropagation(), true);
          listen(frame.contentWindow, 'focusout', e => e.stopImmediatePropagation(), true);
        } else if (mode === 'inner-blur-contract') {
          listen(inner, 'blur', () => { if (!ran) { ran = true; window.command('focus', ['far', true]); } });
        } else if (mode === 'inner-blur-contract-blur') {
          listen(inner, 'blur', () => {
            if (ran) return;
            ran = true;
            window.command('focus', ['far', true]);
            window.command('blur', ['far']);
          });
        }
        window.command('focus', ['far', true]);
        for (const off of cleanups) off();
        await window.settled();
        if (mode === 'inner-blur-contract-blur' && document.activeElement !== far) return 'not-resumed';
        window.scrollTo(0, 0);
        await window.frames(1);
        const installed = await window.mountEditor(far);
        await window.frames();
        const scrolled = Math.round(window.scrollY) > 2000;
        installed.removeAttribute('markup');
        installed.exactMarkup.sync();
        document.getElementById('far').setAttribute('markup', 'markdown');
        return [document.activeElement?.id ?? '', scrolled];
      };

      const out = {};
      for (const mode of ['inner-blur-raw', 'inner-focusout-raw', 'frame-win-blur-raw', 'frame-cap-blur-raw', 'frame-stop-blur-raw', 'frame-stop-both', 'inner-blur-contract', 'inner-blur-contract-blur']) {
        out[mode] = await runFrameCase(mode);
      }

      const f1 = document.createElement('iframe');
      f1.id = 'nested-f1';
      f1.srcdoc = '<!doctype html><iframe id="nested-f2" srcdoc="<!doctype html><input id=deep-in>"></iframe>';
      const p1 = new Promise(ok => f1.addEventListener('load', ok, { once: true }));
      wrap.prepend(f1);
      await p1;
      const f2 = f1.contentDocument.getElementById('nested-f2');
      if (f2.contentDocument.readyState !== 'complete') {
        await new Promise(ok => f2.addEventListener('load', ok, { once: true }));
      }
      const deepIn = f2.contentDocument.getElementById('deep-in');
      const far = document.getElementById('far');
      deepIn.focus();
      await window.frames(1);
      window.scrollTo(0, 0);
      await window.frames(1);
      let nestedRan = false;
      const onDeepBlur = () => { if (!nestedRan) { nestedRan = true; far.focus({ preventScroll: true }); } };
      deepIn.addEventListener('blur', onDeepBlur);
      try {
        window.command('focus', ['far', true]);
      } finally {
        deepIn.removeEventListener('blur', onDeepBlur);
      }
      await window.settled();
      window.scrollTo(0, 0);
      await window.frames(1);
      const nestedInst = await window.mountEditor(far);
      await window.frames();
      out['nested-iframe-blur-raw'] = [document.activeElement?.id ?? '', Math.round(window.scrollY) > 2000];
      nestedInst.removeAttribute('markup');
      nestedInst.exactMarkup.sync();
      const far2 = document.getElementById('far');
      far2.setAttribute('markup', 'markdown');
      const stop = e => e.stopImmediatePropagation();
      for (const w of [f1.contentWindow, f2.contentWindow]) {
        w.addEventListener('blur', stop, true);
        w.addEventListener('focusout', stop, true);
      }
      deepIn.focus();
      await window.frames(1);
      window.scrollTo(0, 0);
      await window.frames(1);
      try {
        window.command('focus', ['far', true]);
      } finally {
        for (const w of [f1.contentWindow, f2.contentWindow]) {
          w.removeEventListener('blur', stop, true);
          w.removeEventListener('focusout', stop, true);
        }
      }
      await window.settled();
      window.scrollTo(0, 0);
      await window.frames(1);
      await window.mountEditor(far2);
      await window.frames();
      out['nested-iframe-stop-both'] = [document.activeElement?.id ?? '', Math.round(window.scrollY) > 2000];
      return out;
    });
    expect(iframeOutgoing['inner-blur-raw']).toEqual(['far', true]);
    expect(iframeOutgoing['inner-focusout-raw']).toEqual(['far', true]);
    expect(iframeOutgoing['frame-win-blur-raw']).toEqual(['far', true]);
    expect(iframeOutgoing['frame-cap-blur-raw']).toEqual(['far', true]);
    expect(iframeOutgoing['frame-stop-blur-raw']).toEqual(['far', true]);
    expect(iframeOutgoing['frame-stop-both']).toEqual(['far', false]);
    expect(iframeOutgoing['inner-blur-contract']).toEqual(['far', false]);
    if (iframeOutgoing['inner-blur-contract-blur'] !== 'not-resumed') {
      expect(iframeOutgoing['inner-blur-contract-blur']).toEqual(['far', false]);
    }
    expect(iframeOutgoing['nested-iframe-blur-raw']).toEqual(['far', true]);
    expect(iframeOutgoing['nested-iframe-stop-both']).toEqual(['far', false]);

    // 3. A `<form tabindex="-1">` containing inputs named after DOM properties (`matches`,
    // `localName`, `focus`, `blur`, `ownerDocument`, `shadowRoot`, `parentNode`, `isConnected`,
    // `nodeType`, `id`) must not throw when focused or blurred by `focus(...)` or `blur(...)`.
    await setup();
    const formShadowing = await page.evaluate(async () => {
      const wrap = document.getElementById('case-wrap');
      document.getElementById('spacer').style.height = '3000px';
      const form = document.createElement('form');
      form.id = 'shadow-form';
      form.tabIndex = -1;
      for (const name of ['matches', 'localName', 'focus', 'blur', 'ownerDocument', 'shadowRoot', 'parentNode', 'isConnected', 'nodeType', 'id']) {
        const inp = document.createElement('input');
        inp.name = name;
        form.append(inp);
      }
      wrap.prepend(form);

      // Leave the shadowed `<form>` with `preventScroll=true`.
      HTMLElement.prototype.focus.call(form);
      await window.frames(1);
      window.scrollTo(0, 0);
      await window.frames(1);
      const far = document.getElementById('far');
      window.command('focus', ['far', true]);
      const installed = await window.mountEditor(far);
      const fromFormPrevent = [document.activeElement?.id ?? '', installed.classList.contains('exact-markdown-editor'), await window.settled()];
      installed.removeAttribute('markup');
      installed.exactMarkup.sync();
      document.getElementById('far').setAttribute('markup', 'markdown');

      // Leave the shadowed `<form>` with ordinary `focus("far")` after tracking is initialized.
      HTMLElement.prototype.focus.call(form);
      await window.frames(1);
      window.scrollTo(0, 0);
      await window.frames(1);
      window.command('focus', ['far']);
      await window.frames();
      const fromFormOrdinary = [document.activeElement?.id ?? '', Math.round(window.scrollY) > 2000];

      // Focus and blur the shadowed `<form>` itself through Contract commands.
      window.scrollTo(0, 0);
      await window.frames(1);
      window.command('focus', ['shadow-form', true]);
      const focusedForm = document.activeElement === form;
      window.command('blur', ['shadow-form']);
      const blurredForm = document.activeElement !== form;
      return { fromFormPrevent, fromFormOrdinary, focusedForm, blurredForm };
    });
    expect(formShadowing).toEqual({
      fromFormPrevent: ['far', true, 0],
      fromFormOrdinary: ['far', true],
      focusedForm: true,
      blurredForm: true,
    });

    // 4. Explicitly focusing `<html tabindex="-1">` (which does not match `:focus` in Firefox)
    // or `<body tabindex="-1">` keeps `preventScroll=true` across editor upgrade, while a raw
    // `focus()` inside `<html>`'s `blur` handler (where fired) still scrolls.
    await setup();
    const fromDocRoot = await page.evaluate(async () => {
      document.getElementById('spacer').style.height = '3000px';
      const checkRoot = async el => {
        el.tabIndex = -1;
        try {
          el.focus();
          await window.frames(1);
          window.scrollTo(0, 0);
          await window.frames(1);
          const far = document.getElementById('far');
          window.command('focus', ['far', true]);
          const installed = await window.mountEditor(far);
          const y = await window.settled();
          installed.removeAttribute('markup');
          installed.exactMarkup.sync();
          document.getElementById('far').setAttribute('markup', 'markdown');
          return [document.activeElement?.id ?? '', installed.classList.contains('exact-markdown-editor'), y];
        } finally {
          el.removeAttribute('tabindex');
        }
      };
      const fromHtml = await checkRoot(document.documentElement);
      const fromBody = await checkRoot(document.body);

      document.documentElement.tabIndex = -1;
      let htmlBlurred = false;
      let htmlBlurRawScrolled = true;
      try {
        document.documentElement.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        const far = document.getElementById('far');
        const onBlur = () => {
          if (htmlBlurred) return;
          htmlBlurred = true;
          far.focus({ preventScroll: true });
        };
        document.documentElement.addEventListener('blur', onBlur);
        try {
          window.command('focus', ['far', true]);
        } finally {
          document.documentElement.removeEventListener('blur', onBlur);
        }
        await window.frames();
        window.scrollTo(0, 0);
        await window.frames(1);
        const installed = await window.mountEditor(far);
        await window.frames();
        htmlBlurRawScrolled = htmlBlurred ? Math.round(window.scrollY) > 2000 : true;
        installed.removeAttribute('markup');
        installed.exactMarkup.sync();
        document.getElementById('far').setAttribute('markup', 'markdown');
      } finally {
        document.documentElement.removeAttribute('tabindex');
      }
      return { fromHtml, fromBody, htmlBlurRawScrolled };
    });
    expect(fromDocRoot).toEqual({
      fromHtml: ['far', true, 0],
      fromBody: ['far', true, 0],
      htmlBlurRawScrolled: true,
    });

    // 5. Untrusted synthetic `FocusEvent`s on the focused field or window must not clear
    // `preventScroll=true` or alter focus tracking.
    await setup();
    const untrustedEvents = await page.evaluate(async () => {
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      await window.frames(1);
      const far = document.getElementById('far');
      window.command('focus', ['far', true]);
      far.dispatchEvent(new FocusEvent('focus'));
      far.dispatchEvent(new FocusEvent('blur'));
      far.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
      window.dispatchEvent(new FocusEvent('blur'));
      window.dispatchEvent(new FocusEvent('focus'));
      const installed = await window.mountEditor(far);
      const afterUpgrade = [document.activeElement?.id ?? '', installed.classList.contains('exact-markdown-editor'), await window.settled()];
      installed.dispatchEvent(new FocusEvent('focus'));
      installed.removeAttribute('markup');
      installed.exactMarkup.sync();
      const afterDowngrade = [document.activeElement?.id ?? '', document.activeElement?.tagName ?? '', await window.settled()];
      return { afterUpgrade, afterDowngrade };
    });
    expect(untrustedEvents).toEqual({
      afterUpgrade: ['far', true, 0],
      afterDowngrade: ['far', 'TEXTAREA', 0],
    });
  });
}, 60000);

// Unit test for trusted window reactivation across a microtask checkpoint (Blink and WebKit
// run a microtask checkpoint between `window` `focus` and element `focus` on reactivation;
// headless browsers cannot deactivate the OS window) and rejection of untrusted events.
test('window reactivation preserves preventScroll across a microtask checkpoint and clears after the task', async () => {
  const listeners = new Map();
  const win = {
    MessageChannel,
    addEventListener(type, fn, capture) {
      if (!capture) return;
      const list = listeners.get(type) ?? [];
      list.push(fn);
      listeners.set(type, list);
    },
  };
  let hasFocus = true;
  const body = { nodeType: 1, localName: 'body', isConnected: true, matches: () => false };
  const doc = {
    defaultView: win,
    body,
    documentElement: { nodeType: 1, localName: 'html', isConnected: true, matches: () => false },
    activeElement: body,
    hasFocus: () => hasFocus,
  };
  body.ownerDocument = doc;
  doc.documentElement.ownerDocument = doc;
  let ts = 10;
  const emit = (type, target, { relatedTarget = null, isTrusted = true } = {}) => {
    const event = { type, target, relatedTarget, isTrusted, eventPhase: 1, timeStamp: ++ts, composedPath: () => [target] };
    for (const fn of [...(listeners.get(type) ?? [])]) fn(event);
    event.eventPhase = 0;
  };
  const nextTask = () => new Promise(ok => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = () => { port1.close(); port2.close(); ok(); };
    port2.postMessage(null);
  });
  const makeEl = id => {
    const el = {
      id,
      nodeType: 1,
      localName: 'textarea',
      isConnected: true,
      ownerDocument: doc,
      parentNode: body,
      matches: sel => sel === ':focus' && doc.activeElement === el,
      focus() {
        const prev = doc.activeElement;
        if (prev === el) return;
        doc.activeElement = el;
        if (prev && prev !== body) {
          emit('blur', prev, { relatedTarget: el });
          emit('focusout', prev, { relatedTarget: el });
        }
        emit('focus', el, { relatedTarget: prev === body ? null : prev });
      },
    };
    return el;
  };

  const far = makeEl('far');
  focusNode(far, { preventScroll: true });
  expect(focusPreventedScroll(far)).toBe(true);

  // Untrusted events do nothing.
  emit('focus', far, { isTrusted: false });
  emit('blur', far, { isTrusted: false });
  emit('focusout', far, { isTrusted: false });
  emit('blur', win, { isTrusted: false });
  emit('focus', win, { isTrusted: false });
  expect(focusPreventedScroll(far)).toBe(true);

  // Real window deactivation -> reactivation with a microtask checkpoint between window focus and element focus.
  hasFocus = false;
  emit('blur', far, { relatedTarget: null });
  emit('blur', win, { relatedTarget: null });
  hasFocus = true;
  emit('focus', win, { relatedTarget: null });
  await Promise.resolve();
  emit('focus', far, { relatedTarget: null });
  expect(focusPreventedScroll(far)).toBe(true);

  // A second window blur before the first reactivation's cleanup task runs must not be clobbered.
  hasFocus = false;
  emit('blur', win, { relatedTarget: null });
  hasFocus = true;
  emit('focus', win, { relatedTarget: null });
  hasFocus = false;
  emit('blur', win, { relatedTarget: null });
  await nextTask();
  hasFocus = true;
  emit('focus', win, { relatedTarget: null });
  await Promise.resolve();
  emit('focus', far, { relatedTarget: null });
  expect(focusPreventedScroll(far)).toBe(true);

  // If no element focus follows window reactivation before the task ends, `windowBlurred` clears
  // so a subsequent raw focus after a stopped blur clears `preventScroll`.
  hasFocus = false;
  emit('blur', win, { relatedTarget: null });
  hasFocus = true;
  emit('focus', win, { relatedTarget: null });
  await nextTask();
  emit('focus', far, { relatedTarget: null });
  expect(focusPreventedScroll(far)).toBe(false);
});
