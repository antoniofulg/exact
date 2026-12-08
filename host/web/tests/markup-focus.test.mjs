import { expect } from 'bun:test';
import { engines, engineTest, editorPage, settle, setupCaseWrap } from './markup-focus-fixture.mjs';

// Delayed editor installation and markdown-off downgrade carry the active focus request's
// `preventScroll` option: `preventScroll=true` keeps scroll at 0 across upgrade and downgrade
// (including through an earlier capture-phase `focus` listener even when an earlier `window`
// capture listener stops `focusout`/`blur` propagation — without discarding edits or leaking
// listeners if removed — a same-element no-op focus, an outgoing blur handler that nests
// `focus("far", true)` + `blur("far")`, a pre-registered `window` capture bounce on a real
// Tab press, a directly focused or inner-focused iframe, or a state-preserving `moveBefore()`),
// while moving focus via Tab, `focus(id)`, `focus(id, preventScroll=false)`, `selectText(id)`,
// DOM remove+reinsert, a fresh raw `focus()` after a stopped `blur`/`focusout`, or a raw
// `focus()` inside an outgoing blur or focusout handler scrolls back into view as on main
// (expo/exact#2782). Note: WebKit itself occasionally scrolls when focus leaves an iframe
// even on plain `focus({ preventScroll: true })`, so case 11 zeroes scroll after the iframe
// leave before asserting editor upgrade/downgrade carry.
for (const engine of engines) for (const runtime of [false, true]) engineTest[engine](`${engine}${runtime ? ' (JS runtime)' : ''}: replacing a focused Markdown textarea carries active preventScroll`, async () => {
  await editorPage(engine, runtime, async page => {
    const setup = () => setupCaseWrap(page);

    // 0. Run BEFORE any `preventScroll` command initializes Exact's listeners:
    // earlier `window`/`document` capture listeners (including ones that stop `focusout`/`blur`
    // propagation before Exact sees them) exercise deferred editor install/downgrade (preserving
    // live edits/selection and avoiding leaks on removal), untrusted events + stopped-blur fresh
    // raw `focus()`, and pre-registered capture `focus` bounces driven by a real Tab key.
    await setup();
    let earlyCapture;
    let tabBounce;
    try {
      earlyCapture = await page.evaluate(async () => {
        const editorEl = await window.mountEditor(document.getElementById('far'));
        const before = document.getElementById('before');
        before.focus();
        document.getElementById('spacer').style.height = '3000px';
        window.scrollTo(0, 0);
        await window.frames(1);
        let mode = 'none', switched = 0, targetEditor = null, rawDone = false, winFocusHook = null, stopFarBlur = false;
        const onWinBlur = event => {
          if (stopFarBlur && event.target?.id === 'far') { event.stopImmediatePropagation(); return; }
          if (event.target !== before) return;
          if (mode === 'stop-both') event.stopImmediatePropagation();
        };
        const onWinFocusout = event => {
          if (stopFarBlur && event.target?.id === 'far') { event.stopImmediatePropagation(); return; }
          if (event.target !== before) return;
          if (mode === 'stop-focusout' || mode === 'stop-both') {
            event.stopImmediatePropagation();
          } else if (mode === 'stop-focusout-raw' && !rawDone) {
            rawDone = true;
            event.stopImmediatePropagation();
            targetEditor.focus({ preventScroll: true });
          }
        };
        const onWinFocus = event => winFocusHook?.(event);
        const onDocFocus = event => {
          if (event.target !== targetEditor) return;
          switched++;
          targetEditor.removeAttribute('markup');
          targetEditor.exactMarkup.sync();
        };
        // Register on `window` capture BEFORE the first `focus(..., true)` initializes Exact.
        window.addEventListener('blur', onWinBlur, true);
        window.addEventListener('focusout', onWinFocusout, true);
        window.addEventListener('focus', onWinFocus, true);
        document.addEventListener('focus', onDocFocus, true);
        window.__setWinFocusHook = fn => { winFocusHook = fn; };
        window.__cleanupEarly = () => {
          window.removeEventListener('blur', onWinBlur, true);
          window.removeEventListener('focusout', onWinFocusout, true);
          window.removeEventListener('focus', onWinFocus, true);
          document.removeEventListener('focus', onDocFocus, true);
          delete window.__setWinFocusHook;
          delete window.__cleanupEarly;
        };

        // 0a. Earlier `window` capture `focusout` stops immediate propagation + capture `focus` downgrades.
        mode = 'stop-focusout';
        targetEditor = editorEl;
        window.command('focus', ['far', true]);
        const afterDowngrade = [switched, document.activeElement?.id ?? '', document.activeElement?.tagName ?? '', await window.settled()];
        const native = document.getElementById('far');
        native.setAttribute('markup', 'markdown');
        const upgraded = await window.mountEditor(native);
        const afterReupgrade = [document.activeElement?.id ?? '', upgraded.classList.contains('exact-markdown-editor'), await window.settled()];

        // 0b. Earlier `window` capture `focusout` stops immediate propagation AND calls raw `focus()`.
        mode = 'none';
        before.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        targetEditor = upgraded;
        rawDone = false;
        mode = 'stop-focusout-raw';
        window.command('focus', ['far', true]);
        const stopFocusoutRaw = [document.activeElement?.id ?? '', document.activeElement?.tagName ?? '', (await window.settled()) > 2000];

        // 0c. Earlier `window` capture stops immediate propagation on BOTH `blur` and `focusout`.
        mode = 'none';
        const native2 = document.getElementById('far');
        native2.setAttribute('markup', 'markdown');
        const upgraded2 = await window.mountEditor(native2);
        before.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        targetEditor = upgraded2;
        mode = 'stop-both';
        window.command('focus', ['far', true]);
        const stopBoth = [document.activeElement?.id ?? '', document.activeElement?.tagName ?? '', await window.settled()];

        // 0d. Deferred `install()` inside a pre-registered `window` capture `focus` listener with
        // stopped `focusout`: writing `value` and selection to the live field after `install()` is kept.
        mode = 'none';
        const native3 = document.getElementById('far');
        native3.setAttribute('markup', 'markdown');
        const install = await exact.installMarkupEditor;
        before.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        targetEditor = null;
        let syncUpgraded = null;
        winFocusHook = event => {
          if (event.target !== native3) return;
          winFocusHook = null;
          const live = install(native3, { live: node => node.isConnected, select() {}, replace(el) { syncUpgraded = el; } });
          live.value = 'edited-ps';
          live.setSelectionRange(1, 5);
        };
        mode = 'stop-focusout';
        window.command('focus', ['far', true]);
        const stopFocusoutInstall = [
          document.activeElement?.id ?? '',
          syncUpgraded?.classList.contains('exact-markdown-editor') ?? false,
          syncUpgraded?.value ?? '',
          syncUpgraded?.selectionStart ?? -1,
          syncUpgraded?.selectionEnd ?? -1,
          await window.settled(),
        ];

        // 0e. Deferred `install()` on ordinary `focus("far")` keeps a write to the live field and scrolls.
        mode = 'none';
        syncUpgraded.removeAttribute('markup');
        syncUpgraded.exactMarkup.sync();
        const native4 = document.getElementById('far');
        native4.setAttribute('markup', 'markdown');
        native4.value = 'initial';
        before.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        let ordUpgraded = null;
        winFocusHook = event => {
          if (event.target !== native4) return;
          winFocusHook = null;
          install(native4, { live: node => node.isConnected, select() {}, replace(el) { ordUpgraded = el; } });
          document.getElementById('far').value = 'edited-ord';
          document.getElementById('far').setSelectionRange(2, 6);
        };
        window.command('focus', ['far']);
        const deferredOrdEdit = [
          ordUpgraded?.classList.contains('exact-markdown-editor') ?? false,
          ordUpgraded?.value ?? '',
          ordUpgraded?.selectionStart ?? -1,
          ordUpgraded?.selectionEnd ?? -1,
          (await window.settled()) > 2000,
        ];

        // 0f. Deferred `install()` followed by removing the textarea allocates no editor listeners.
        const temp = document.createElement('textarea');
        temp.id = 'temp-far';
        temp.setAttribute('markup', 'markdown');
        temp.value = 'temp';
        ordUpgraded.after(temp);
        before.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        let tempReplaced = 0, addedListeners = 0;
        const origDocAdd = document.addEventListener.bind(document);
        const origWinAdd = window.addEventListener.bind(window);
        document.addEventListener = (t, ...r) => { if (t === 'selectionchange') addedListeners++; return origDocAdd(t, ...r); };
        window.addEventListener = (t, ...r) => { if (t === 'pointerup' || t === 'pointercancel') addedListeners++; return origWinAdd(t, ...r); };
        try {
          winFocusHook = event => {
            if (event.target !== temp) return;
            winFocusHook = null;
            install(temp, { live: node => node.isConnected, select() {}, replace() { tempReplaced++; } });
            temp.remove();
          };
          window.command('focus', ['temp-far', true]);
        } finally {
          document.addEventListener = origDocAdd;
          window.addEventListener = origWinAdd;
        }
        const deferredRemoved = [tempReplaced, addedListeners, temp.isConnected];

        // 0g. Deferred `sync()` downgrade preserves a value edit made after calling `sync()`.
        before.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        winFocusHook = event => {
          if (event.target !== ordUpgraded) return;
          winFocusHook = null;
          ordUpgraded.removeAttribute('markup');
          ordUpgraded.exactMarkup.sync();
          ordUpgraded.value = 'down-edit';
        };
        window.command('focus', ['far', true]);
        const deferredDowngradeEdit = [
          document.activeElement?.tagName ?? '',
          document.getElementById('far')?.value ?? '',
          await window.settled(),
        ];

        // 0h. Window capture stopping `far`'s `blur` and `focusout`: untrusted FocusEvents leave
        // `preventScroll=true` intact, while blurring to BODY and calling raw `far.focus()` clears it.
        const native5 = document.getElementById('far');
        native5.setAttribute('markup', 'markdown');
        before.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        stopFarBlur = true;
        window.command('focus', ['far', true]);
        window.dispatchEvent(new FocusEvent('blur'));
        window.dispatchEvent(new FocusEvent('focus'));
        native5.dispatchEvent(new FocusEvent('focus', { relatedTarget: null }));
        const keptUntrusted = await window.mountEditor(native5);
        const afterUntrusted = [keptUntrusted.classList.contains('exact-markdown-editor'), await window.settled()];
        keptUntrusted.removeAttribute('markup');
        keptUntrusted.exactMarkup.sync();
        const native6 = document.getElementById('far');
        native6.setAttribute('markup', 'markdown');
        native6.blur();
        const blurredToBody = document.activeElement?.tagName === 'BODY';
        native6.focus();
        await window.frames();
        window.scrollTo(0, 0);
        await window.frames(1);
        const freshInstalled = await window.mountEditor(native6);
        await window.frames();
        const freshRawScrolled = Math.round(window.scrollY) > 2000;
        stopFarBlur = false;

        // Prepare 0i: downgrade back to a plain textarea and arm the pre-registered `window`
        // capture listener before Playwright sends a real `Tab` key press.
        freshInstalled.removeAttribute('markup');
        freshInstalled.exactMarkup.sync();
        const native7 = document.getElementById('far');
        native7.setAttribute('markup', 'markdown');
        before.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        window.__tabBounced = 0;
        window.__setWinFocusHook(event => {
          if (event.target !== native7) return;
          window.__setWinFocusHook(null);
          window.__tabBounced++;
          window.command('focus', ['before', true]);
          window.command('focus', ['far', true]);
        });

        return {
          afterDowngrade, afterReupgrade, stopFocusoutRaw, stopBoth, stopFocusoutInstall,
          deferredOrdEdit, deferredRemoved, deferredDowngradeEdit,
          afterUntrusted, blurredToBody, freshRawScrolled,
        };
      });

      // 0i. Real Tab key press bounced by the pre-registered `window` capture listener into
      // `focus("before", true)` + `focus("far", true)`: Chromium and WebKit run a microtask
      // checkpoint between the pre-registered listener and Exact's listener on the same Tab event.
      await page.keyboard.press('Tab');
      await settle(page);
      tabBounce = await page.evaluate(async () => {
        const native7 = document.getElementById('far');
        await window.frames();
        window.scrollTo(0, 0);
        await window.frames(1);
        const bouncedInstalled = await window.mountEditor(native7);
        return [window.__tabBounced, document.activeElement?.id ?? '', bouncedInstalled.classList.contains('exact-markdown-editor'), await window.settled()];
      });
    } finally {
      await page.evaluate(() => window.__cleanupEarly?.());
    }
    expect(earlyCapture).toEqual({
      afterDowngrade: [1, 'far', 'TEXTAREA', 0],
      afterReupgrade: ['far', true, 0],
      stopFocusoutRaw: ['far', 'TEXTAREA', true],
      stopBoth: ['far', 'TEXTAREA', 0],
      stopFocusoutInstall: ['far', true, 'edited-ps', 1, 5, 0],
      deferredOrdEdit: [true, 'edited-ord', 2, 6, true],
      deferredRemoved: [0, 0, false],
      deferredDowngradeEdit: ['TEXTAREA', 'down-edit', 0],
      afterUntrusted: [true, 0],
      blurredToBody: true,
      freshRawScrolled: true,
    });
    expect(tabBounce).toEqual([1, 'far', true, 0]);

    // 1. Tab to the textarea, expand content above by 3000px, then install: must scroll into view.
    await setup();
    await page.locator('#before').focus();
    await page.keyboard.press('Tab');
    await settle(page);
    const tabUpgrade = await page.evaluate(async () => {
      const far = document.getElementById('far');
      const tabbed = document.activeElement === far;
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      await window.frames(1);
      const beforeInstall = Math.round(window.scrollY);
      const current = await window.mountEditor(far);
      await window.frames();
      return { tabbed, beforeInstall, active: document.activeElement?.id ?? '', installed: current.classList.contains('exact-markdown-editor'), scrollY: Math.round(window.scrollY) };
    });
    expect(tabUpgrade.tabbed).toBe(true);
    expect(tabUpgrade.beforeInstall).toBe(0);
    expect(tabUpgrade.active).toBe('far');
    expect(tabUpgrade.installed).toBe(true);
    expect(tabUpgrade.scrollY).toBeGreaterThan(2000);

    // 2. Tab to the installed editor, expand content above by 3000px, then downgrade: must scroll into view.
    await page.evaluate(() => {
      document.getElementById('spacer').style.height = '0px';
      window.scrollTo(0, 0);
    });
    await page.locator('#before').focus();
    await page.keyboard.press('Tab');
    await settle(page);
    const tabDowngrade = await page.evaluate(async () => {
      const current = document.getElementById('far');
      const tabbed = document.activeElement === current;
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      await window.frames(1);
      const beforeDowngrade = Math.round(window.scrollY);
      current.removeAttribute('markup');
      current.exactMarkup.sync();
      await window.frames();
      return { tabbed, beforeDowngrade, active: document.activeElement?.id ?? '', tag: document.activeElement?.tagName ?? '', scrollY: Math.round(window.scrollY) };
    });
    expect(tabDowngrade.tabbed).toBe(true);
    expect(tabDowngrade.beforeDowngrade).toBe(0);
    expect(tabDowngrade.active).toBe('far');
    expect(tabDowngrade.tag).toBe('TEXTAREA');
    expect(tabDowngrade.scrollY).toBeGreaterThan(2000);

    // 3. `focus("far", preventScroll=true)` offscreen stays at scrollY=0 across install, refocus, and downgrade.
    await setup();
    const prevented = await page.evaluate(async () => {
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      const far = document.getElementById('far');
      window.command('focus', ['far', true]);
      const beforeInstall = [document.activeElement?.id ?? '', await window.settled()];
      const current = await window.mountEditor(far);
      const afterInstall = [document.activeElement?.id ?? '', current.classList.contains('exact-markdown-editor'), await window.settled()];
      current.blur();
      window.scrollTo(0, 0);
      window.command('focus', ['far', true]);
      const afterRefocus = [document.activeElement?.id ?? '', await window.settled()];
      current.removeAttribute('markup');
      current.exactMarkup.sync();
      const afterDowngrade = [document.activeElement?.id ?? '', document.activeElement?.tagName ?? '', await window.settled()];
      return { beforeInstall, afterInstall, afterRefocus, afterDowngrade };
    });
    expect(prevented).toEqual({
      beforeInstall: ['far', 0],
      afterInstall: ['far', true, 0],
      afterRefocus: ['far', 0],
      afterDowngrade: ['far', 'TEXTAREA', 0],
    });

    // 4. Moving focus clears `preventScroll`; a no-op `focus` on the already-focused
    // field preserves the option from the call that moved focus.
    await setup();
    await page.evaluate(() => {
      window.command('focus', ['far', true]);
      document.getElementById('far').blur();
    });
    await page.locator('#before').focus();
    await page.keyboard.press('Tab');
    await settle(page);
    const afterBlurTab = await page.evaluate(async () => {
      const far = document.getElementById('far');
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      await window.frames(1);
      const before = Math.round(window.scrollY);
      await window.mountEditor(far);
      await window.frames();
      return [before, document.activeElement?.id ?? '', Math.round(window.scrollY)];
    });
    expect(afterBlurTab[0]).toBe(0);
    expect(afterBlurTab[1]).toBe('far');
    expect(afterBlurTab[2]).toBeGreaterThan(2000);

    await setup();
    const sameFieldNoop = await page.evaluate(async () => {
      const far = document.getElementById('far');
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      await window.frames(1);
      window.command('focus', ['far', true]);
      window.command('focus', ['far']);
      const afterOmitted = [document.activeElement?.id ?? '', Math.round(window.scrollY)];
      const current = await window.mountEditor(far);
      await window.frames();
      const afterOmittedInstall = [document.activeElement?.id ?? '', current.classList.contains('exact-markdown-editor'), Math.round(window.scrollY)];

      // Explicit `false` on the already-focused editor also preserves `preventScroll=true`.
      window.command('focus', ['far', false]);
      current.removeAttribute('markup');
      current.exactMarkup.sync();
      await window.frames();
      const afterExplicitFalseDowngrade = [document.activeElement?.id ?? '', document.activeElement?.tagName ?? '', Math.round(window.scrollY)];

      // Moving focus away and back with `focus("far", false)` clears `preventScroll`,
      // and a following no-op `focus("far", true)` on the already-focused field keeps `false`.
      const native = document.getElementById('far');
      native.setAttribute('markup', 'markdown');
      document.getElementById('before').focus();
      window.command('focus', ['far', false]);
      window.command('focus', ['far', true]);
      await window.frames();
      window.scrollTo(0, 0);
      await window.frames(1);
      const beforeMovedInstall = Math.round(window.scrollY);
      await window.mountEditor(native);
      await window.frames();
      const afterMovedFalseInstall = [beforeMovedInstall, document.activeElement?.id ?? '', Math.round(window.scrollY)];
      return { afterOmitted, afterOmittedInstall, afterExplicitFalseDowngrade, afterMovedFalseInstall };
    });
    expect(sameFieldNoop.afterOmitted).toEqual(['far', 0]);
    expect(sameFieldNoop.afterOmittedInstall).toEqual(['far', true, 0]);
    expect(sameFieldNoop.afterExplicitFalseDowngrade).toEqual(['far', 'TEXTAREA', 0]);
    expect(sameFieldNoop.afterMovedFalseInstall[0]).toBe(0);
    expect(sameFieldNoop.afterMovedFalseInstall[1]).toBe('far');
    expect(sameFieldNoop.afterMovedFalseInstall[2]).toBeGreaterThan(2000);

    // 5. A nested nonfocusable `focus(id)` from an outgoing blur handler must not
    // erase the outer `focus("far", preventScroll=true)` option across install or downgrade;
    // moving focus back via `selectText("far")` clears it so a subsequent upgrade scrolls.
    await setup();
    const nestedBlur = await page.evaluate(async () => {
      const wrap = document.getElementById('case-wrap');
      const col = document.createElement('div');
      col.id = 'nonfocusable';
      col.style.width = '40px';
      col.style.height = '20px';
      wrap.prepend(col);
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      const before = document.getElementById('before');
      before.focus();
      let blurCalls = 0;
      before.addEventListener('blur', () => {
        blurCalls++;
        window.command('focus', ['nonfocusable']);
      });
      const far = document.getElementById('far');
      window.command('focus', ['far', true]);
      const beforeInstall = [blurCalls, document.activeElement?.id ?? '', Math.round(window.scrollY)];
      const current = await window.mountEditor(far);
      await window.frames();
      const afterInstall = [document.activeElement?.id ?? '', current.classList.contains('exact-markdown-editor'), Math.round(window.scrollY)];
      current.removeAttribute('markup');
      current.exactMarkup.sync();
      await window.frames();
      const afterDowngrade = [document.activeElement?.id ?? '', document.activeElement?.tagName ?? '', Math.round(window.scrollY)];

      // Moving focus to `far` with `selectText("far")` clears `preventScroll` so upgrade scrolls.
      const native = document.getElementById('far');
      native.setAttribute('markup', 'markdown');
      before.focus();
      window.command('selectText', ['far']);
      await window.frames();
      window.scrollTo(0, 0);
      await window.frames(1);
      await window.mountEditor(native);
      await window.frames();
      const afterSelectTextUpgrade = [document.activeElement?.id ?? '', Math.round(window.scrollY)];
      return { beforeInstall, afterInstall, afterDowngrade, afterSelectTextUpgrade };
    });
    expect(nestedBlur.beforeInstall).toEqual([1, 'far', 0]);
    expect(nestedBlur.afterInstall).toEqual(['far', true, 0]);
    expect(nestedBlur.afterDowngrade).toEqual(['far', 'TEXTAREA', 0]);
    expect(nestedBlur.afterSelectTextUpgrade[0]).toBe('far');
    expect(nestedBlur.afterSelectTextUpgrade[1]).toBeGreaterThan(2000);

    // 6. An internal host `autofocus` (or direct `el.focus({ preventScroll: true })`) on a
    // previously hidden offscreen Markdown editor is not a Contract `focus(..., preventScroll=true)`
    // command, so switching it to source mode still scrolls into view as on main.
    await setup();
    const autofocusDowngrade = await page.evaluate(async isJsRuntime => {
      const wrap = document.getElementById('case-wrap');
      document.getElementById('spacer').style.height = '3000px';
      const far = document.getElementById('far');
      far.setAttribute('autofocus', '');
      far.style.display = 'none';
      const current = await window.mountEditor(far);
      document.body.focus();
      window.scrollTo(0, 0);
      current.style.display = '';
      if (isJsRuntime) {
        const { autofocus, mayFocus } = await import('./focus.js');
        mayFocus();
        autofocus(wrap);
      } else {
        current.focus({ preventScroll: true });
      }
      await window.frames(1);
      const beforeDowngrade = [document.activeElement?.id ?? '', Math.round(window.scrollY)];
      current.removeAttribute('markup');
      current.exactMarkup.sync();
      await window.frames();
      return {
        beforeDowngrade,
        active: document.activeElement?.id ?? '',
        tag: document.activeElement?.tagName ?? '',
        scrollY: Math.round(window.scrollY),
      };
    }, runtime);
    expect(autofocusDowngrade.beforeDowngrade).toEqual(['far', 0]);
    expect(autofocusDowngrade.active).toBe('far');
    expect(autofocusDowngrade.tag).toBe('TEXTAREA');
    expect(autofocusDowngrade.scrollY).toBeGreaterThan(2000);

    // 7. An outgoing blur handler's `focus("far", preventScroll=true)` moves focus during
    // an outer plain `focus("far")`; the editor it installs then takes the inner option.
    await setup();
    const nestedSame = await page.evaluate(async () => {
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      const install = await exact.installMarkupEditor;
      const before = document.getElementById('before');
      window.command('focus', ['before', true]);
      let current = null;
      before.addEventListener('blur', () => {
        window.command('focus', ['far', true]);
        current = install(document.getElementById('far'), { live: el => el.isConnected, select() {}, replace(el) { current = el; } });
      }, { once: true });
      window.command('focus', ['far']);
      return [document.activeElement?.id ?? '', current?.classList.contains('exact-markdown-editor') ?? false, await window.settled()];
    });
    expect(nestedSame).toEqual(['far', true, 0]);

    // 8. A capture-phase `focus` listener that runs before Exact's moves focus away and
    // back to `far` while the first focus event is still being dispatched. The field keeps
    // the newest request's option, however the first focus was made.
    await setup();
    const bounced = await page.evaluate(async () => {
      document.getElementById('spacer').style.height = '3000px';
      // `raw` is a script's own `focus({ preventScroll: true })`, not a Contract command.
      const bounce = async (first, then) => {
        const far = document.getElementById('far');
        document.getElementById('before').focus();
        const onFocus = event => {
          if (event.target !== far) return;
          window.removeEventListener('focus', onFocus, true);
          window.command('focus', ['before', true]);
          if (then === 'raw') far.focus({ preventScroll: true });
          else window.command('focus', ['far', then]);
        };
        window.addEventListener('focus', onFocus, true);
        if (first === 'raw') far.focus({ preventScroll: true });
        else window.command('focus', ['far', first]);
        // Firefox applies a plain focus's own scroll a frame later; let it land first.
        await window.frames();
        window.scrollTo(0, 0);
        await window.frames(1);
        const installedAt = Math.round(window.scrollY);
        const current = await window.mountEditor(far);
        await window.frames();
        const result = [installedAt, document.activeElement?.id ?? '', current.classList.contains('exact-markdown-editor'), Math.round(window.scrollY)];
        current.removeAttribute('markup');
        current.exactMarkup.sync();
        document.getElementById('far').setAttribute('markup', 'markdown');
        return result;
      };
      const results = {};
      for (const [first, then] of [[true, true], [false, true], ['raw', true], [true, false], [true, 'raw']]) {
        results[`${first} then ${then}`] = await bounce(first, then);
      }
      return results;
    });
    const scrolled = Object.fromEntries(Object.entries(bounced).map(([name, [at, id, installed, y]]) => [name, [at, id, installed, y > 2000]]));
    expect(scrolled).toEqual({
      'true then true': [0, 'far', true, false],
      'false then true': [0, 'far', true, false],
      'raw then true': [0, 'far', true, false],
      'true then false': [0, 'far', true, true],
      'true then raw': [0, 'far', true, true],
    });

    // 9. Removing and reinserting a `preventScroll=true`-focused field (or an ancestor)
    // invalidates the stored option even when the browser fires no `blur` (Firefox, WebKit).
    await setup();
    await page.evaluate(() => {
      const wrap = document.getElementById('case-wrap');
      document.getElementById('before').remove();
      document.body.prepend(wrap);
      const far = document.getElementById('far');
      window.command('focus', ['far', true]);
      const parent = far.parentNode;
      far.remove();
      parent.append(far);
      window.otherFocuses = 0;
      window.trackFocus = event => { if (event.target !== far) window.otherFocuses++; };
      document.addEventListener('focus', window.trackFocus, true);
    });
    await page.keyboard.press('Tab');
    await settle(page);
    const afterReinsert = await page.evaluate(async () => {
      document.removeEventListener('focus', window.trackFocus, true);
      const far = document.getElementById('far');
      const tabbed = [document.activeElement?.id ?? '', window.otherFocuses];
      await window.frames();
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      await window.frames(1);
      const installed = await window.mountEditor(far);
      await window.frames();
      const tabScrollY = Math.round(window.scrollY);
      installed.removeAttribute('markup');
      installed.exactMarkup.sync();
      const native = document.getElementById('far');
      native.setAttribute('markup', 'markdown');
      document.getElementById('spacer').style.height = '0px';
      window.scrollTo(0, 0);
      // Synchronous ancestor removal, reinsertion and raw `focus()` before any microtask.
      const holder = document.createElement('div');
      native.before(holder);
      holder.append(native);
      window.command('focus', ['far', true]);
      holder.remove();
      document.getElementById('case-wrap').append(holder);
      native.focus();
      await window.frames();
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      await window.frames(1);
      await window.mountEditor(native);
      await window.frames();
      return { tabbed, tabScrolled: tabScrollY > 2000, syncScrolled: Math.round(window.scrollY) > 2000 };
    });
    expect(afterReinsert).toEqual({ tabbed: ['far', 0], tabScrolled: true, syncScrolled: true });

    // 10. A raw DOM `focus()` inside an outgoing `blur`, `focusout` or earlier capture `blur`
    // handler does not inherit an outer Contract `focus("far", preventScroll=true)` option,
    // including when an earlier capture `focus` listener downgrades synchronously; a nested
    // Contract `focus("far", preventScroll=true)` or a stopped `focusout` keeps it.
    await setup();
    const blurNested = await page.evaluate(async () => {
      const runCase = async mode => {
        const before = document.getElementById('before');
        const far = document.getElementById('far');
        document.getElementById('spacer').style.height = '0px';
        window.scrollTo(0, 0);
        before.focus();
        let done = false;
        const cleanups = [];
        const listen = (target, type, fn, cap = false) => {
          target.addEventListener(type, fn, cap);
          cleanups.push(() => target.removeEventListener(type, fn, cap));
        };
        if (mode === 'blur-raw-early-capture') {
          const editorEl = await window.mountEditor(far);
          document.getElementById('spacer').style.height = '3000px';
          window.scrollTo(0, 0);
          await window.frames(1);
          listen(before, 'blur', () => { if (!done) { done = true; editorEl.focus({ preventScroll: true }); } });
          listen(window, 'focus', event => {
            if (event.target !== editorEl) return;
            editorEl.removeAttribute('markup');
            editorEl.exactMarkup.sync();
          }, true);
          window.command('focus', ['far', true]);
          for (const off of cleanups) off();
          await window.frames();
          const scrolled = Math.round(window.scrollY) > 2000;
          document.getElementById('far').setAttribute('markup', 'markdown');
          return [document.activeElement?.id ?? '', scrolled];
        }
        if (mode === 'blur-raw') {
          listen(before, 'blur', () => { if (!done) { done = true; far.focus(); } });
        } else if (mode === 'focusout-raw') {
          listen(before, 'focusout', () => { if (!done) { done = true; far.focus(); } });
        } else if (mode === 'win-blur-raw') {
          listen(window, 'blur', e => { if (e.target === before && !done) { done = true; far.focus(); } }, true);
        } else if (mode === 'blur-refocus-raw') {
          listen(before, 'blur', () => { if (!done) { done = true; before.focus(); } });
          listen(before, 'focus', () => { if (done) far.focus(); });
        } else if (mode === 'blur-contract-true') {
          listen(before, 'blur', () => { if (!done) { done = true; window.command('focus', ['far', true]); } });
        } else if (mode === 'focusout-stop') {
          listen(before, 'focusout', e => { if (!done) { done = true; e.stopPropagation(); } });
        }
        window.command('focus', ['far', true]);
        for (const off of cleanups) off();
        await window.frames();
        document.getElementById('spacer').style.height = '3000px';
        window.scrollTo(0, 0);
        await window.frames(1);
        const current = await window.mountEditor(far);
        await window.frames();
        const scrolled = Math.round(window.scrollY) > 2000;
        current.removeAttribute('markup');
        current.exactMarkup.sync();
        document.getElementById('far').setAttribute('markup', 'markdown');
        return [document.activeElement?.id ?? '', scrolled];
      };
      const out = {};
      for (const mode of ['blur-raw', 'focusout-raw', 'win-blur-raw', 'blur-refocus-raw', 'blur-raw-early-capture', 'blur-contract-true', 'focusout-stop']) {
        out[mode] = await runCase(mode);
      }
      return out;
    });
    expect(blurNested).toEqual({
      'blur-raw': ['far', true],
      'focusout-raw': ['far', true],
      'win-blur-raw': ['far', true],
      'blur-refocus-raw': ['far', true],
      'blur-raw-early-capture': ['far', true],
      'blur-contract-true': ['far', false],
      'focusout-stop': ['far', false],
    });

    // 11. Focusing `far` with `preventScroll=true` from a directly focused or inner-focused
    // `<iframe>` carries `preventScroll=true` across editor installation and early-capture
    // downgrade, while a raw `focus()` inside the iframe's blur handler still does not inherit it.
    // WebKit itself occasionally scrolls when focus leaves an iframe, so zero scroll after the
    // iframe focus settles before measuring what editor upgrade/downgrade carries.
    await setup();
    const fromIframe = await page.evaluate(async isWebKit => {
      const wrap = document.getElementById('case-wrap');
      const frame = document.createElement('iframe');
      frame.id = 'frame';
      frame.srcdoc = '<!doctype html><input id="inner">';
      frame.style.width = '120px';
      frame.style.height = '40px';
      const loaded = new Promise(ok => frame.addEventListener('load', ok, { once: true }));
      wrap.prepend(frame);
      await loaded;

      // 11a. Directly focused iframe (`focus("frame")`) -> `focus("far", true)` -> install.
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      window.command('focus', ['frame']);
      await window.frames(1);
      window.scrollTo(0, 0);
      const far = document.getElementById('far');
      window.command('focus', ['far', true]);
      const directFocusY = await window.settled();
      const beforeInstall = document.activeElement?.id ?? '';
      window.scrollTo(0, 0);
      await window.frames(1);
      const installed = await window.mountEditor(far);
      const directInstall = [document.activeElement?.id ?? '', installed.classList.contains('exact-markdown-editor'), await window.settled()];

      // 11b. Directly focused iframe -> `focus("far", true)` with early-capture downgrade.
      window.scrollTo(0, 0);
      window.command('focus', ['frame']);
      await window.frames(1);
      window.scrollTo(0, 0);
      const onCapFocus = event => {
        if (event.target !== installed) return;
        installed.removeAttribute('markup');
        installed.exactMarkup.sync();
      };
      window.addEventListener('focus', onCapFocus, true);
      try {
        window.command('focus', ['far', true]);
      } finally {
        window.removeEventListener('focus', onCapFocus, true);
      }
      const directEarlyY = await window.settled();
      const directEarlyDowngrade = [document.activeElement?.id ?? '', document.activeElement?.tagName ?? ''];
      window.scrollTo(0, 0);
      await window.frames(1);
      const downgraded = document.getElementById('far');
      downgraded.setAttribute('markup', 'markdown');
      const reupgraded = await window.mountEditor(downgraded);
      const directEarlyReupgrade = [document.activeElement?.id ?? '', reupgraded.classList.contains('exact-markdown-editor'), await window.settled()];

      // 11c. Focus inside the iframe's document -> `focus("far", true)` -> install.
      reupgraded.removeAttribute('markup');
      reupgraded.exactMarkup.sync();
      const native = document.getElementById('far');
      native.setAttribute('markup', 'markdown');
      frame.contentDocument.getElementById('inner').focus();
      await window.frames(1);
      window.scrollTo(0, 0);
      window.command('focus', ['far', true]);
      const innerFocusY = await window.settled();
      window.scrollTo(0, 0);
      await window.frames(1);
      const upgraded = await window.mountEditor(native);
      const innerInstall = [document.activeElement?.id ?? '', upgraded.classList.contains('exact-markdown-editor'), await window.settled()];

      // 11d. A raw `focus()` inside the iframe's own `blur` handler (on engines that blur
      // the iframe element) must not inherit the outer `preventScroll=true`.
      upgraded.removeAttribute('markup');
      upgraded.exactMarkup.sync();
      const plain = document.getElementById('far');
      plain.setAttribute('markup', 'markdown');
      window.scrollTo(0, 0);
      window.command('focus', ['frame']);
      let frameBlurred = false;
      const onFrameBlur = () => {
        if (frameBlurred) return;
        frameBlurred = true;
        plain.focus({ preventScroll: true });
      };
      frame.addEventListener('blur', onFrameBlur);
      try {
        window.command('focus', ['far', true]);
      } finally {
        frame.removeEventListener('blur', onFrameBlur);
      }
      await window.frames();
      window.scrollTo(0, 0);
      await window.frames(1);
      await window.mountEditor(plain);
      await window.frames();
      const frameBlurRaw = frameBlurred ? Math.round(window.scrollY) > 2000 : true;
      const nonWebKitNoScroll = isWebKit ? true : (directFocusY === 0 && directEarlyY === 0 && innerFocusY === 0);
      return { beforeInstall, directInstall, directEarlyDowngrade, directEarlyReupgrade, innerInstall, frameBlurRaw, nonWebKitNoScroll };
    }, engine === 'webkit');
    expect(fromIframe).toEqual({
      beforeInstall: 'far',
      directInstall: ['far', true, 0],
      directEarlyDowngrade: ['far', 'TEXTAREA'],
      directEarlyReupgrade: ['far', true, 0],
      innerInstall: ['far', true, 0],
      frameBlurRaw: true,
      nonWebKitNoScroll: true,
    });

    // 12. A state-preserving `moveBefore()` keeps `preventScroll=true` and updates the
    // observed ancestor chain so a later removal of the new parent still invalidates it;
    // where `moveBefore()` drops focus without `blur`, refocusing clears `preventScroll`.
    await setup();
    const afterMoveBefore = await page.evaluate(async () => {
      if (typeof Element.prototype.moveBefore !== 'function') return { supported: false };
      const install = await exact.installMarkupEditor;
      const wrap = document.getElementById('case-wrap');
      const portal = document.createElement('div');
      portal.id = 'portal';
      wrap.append(portal);

      // 12a. Direct `moveBefore(far)` + microtask -> install with page at 0 stays at 0
      // (when focus is preserved).
      const far = document.getElementById('far');
      document.getElementById('spacer').style.height = '3000px';
      window.scrollTo(0, 0);
      await window.frames(1);
      window.command('focus', ['far', true]);
      portal.moveBefore(far, null);
      const preservedDirect = document.activeElement === far;
      await Promise.resolve();
      if (!preservedDirect) {
        far.focus();
        await window.frames();
        window.scrollTo(0, 0);
        await window.frames(1);
        await window.mountEditor(far);
        await window.frames();
        return { supported: true, preserved: false, refocusedScrolled: Math.round(window.scrollY) > 2000 };
      }
      await window.frames(1);
      window.scrollTo(0, 0);
      await window.frames(1);
      const beforeDirect = Math.round(window.scrollY);
      const movedInstalled = await window.mountEditor(far);
      const directAfterMicrotask = [beforeDirect, document.activeElement?.id ?? '', movedInstalled.classList.contains('exact-markdown-editor'), await window.settled()];

      // 12b. Ancestor `moveBefore(holder)` synchronously followed by `install()` (before
      // any microtask drains the observer) stays at 0, and moving/removing the new parent
      // afterwards still observes the updated ancestor chain.
      movedInstalled.removeAttribute('markup');
      movedInstalled.exactMarkup.sync();
      const native = document.getElementById('far');
      native.setAttribute('markup', 'markdown');
      const holder = document.createElement('div');
      holder.id = 'holder';
      wrap.append(holder);
      holder.append(native);
      const portal2 = document.createElement('div');
      portal2.id = 'portal2';
      wrap.append(portal2);
      document.getElementById('before').focus();
      window.scrollTo(0, 0);
      await window.frames(1);
      window.command('focus', ['far', true]);
      portal2.moveBefore(holder, null);
      const preservedAncestor = document.activeElement === native;
      // Flush Chromium's own moveBefore layout before zeroing scroll, with no microtask yet.
      void document.body.offsetHeight;
      window.scrollTo(0, 0);
      const beforeSync = Math.round(window.scrollY);
      const syncInstalled = install(native, { live: node => node.isConnected, select() {}, replace() {} });
      const ancestorSync = [preservedAncestor, beforeSync, document.activeElement?.id ?? '', syncInstalled.classList.contains('exact-markdown-editor'), await window.settled()];

      // Re-watch check: move the editor into `portal`, wait for the observer, move `portal`
      // again (still keeping `preventScroll=true`), then remove `portal2`, reinsert, and
      // raw-focus -> downgrade must now scroll.
      portal.moveBefore(syncInstalled, null);
      await Promise.resolve();
      portal2.moveBefore(portal, null);
      await window.frames(1);
      window.scrollTo(0, 0);
      await window.frames(1);
      const beforeSecond = Math.round(window.scrollY);
      syncInstalled.removeAttribute('markup');
      syncInstalled.exactMarkup.sync();
      const afterSecondMove = [beforeSecond, document.activeElement?.id ?? '', document.activeElement?.tagName ?? '', await window.settled()];

      const plainAgain = document.getElementById('far');
      plainAgain.setAttribute('markup', 'markdown');
      portal2.remove();
      wrap.append(portal2);
      plainAgain.focus();
      await window.frames();
      window.scrollTo(0, 0);
      await window.frames(1);
      await window.mountEditor(plainAgain);
      await window.frames();
      const removedNewParentScrolled = Math.round(window.scrollY) > 2000;
      return { supported: true, preserved: true, directAfterMicrotask, ancestorSync, afterSecondMove, removedNewParentScrolled };
    });
    if (!afterMoveBefore.supported) {
      expect(afterMoveBefore).toEqual({ supported: false });
    } else if (!afterMoveBefore.preserved) {
      expect(afterMoveBefore).toEqual({ supported: true, preserved: false, refocusedScrolled: true });
    } else {
      expect(afterMoveBefore).toEqual({
        supported: true,
        preserved: true,
        directAfterMicrotask: [0, 'far', true, 0],
        ancestorSync: [true, 0, 'far', true, 0],
        afterSecondMove: [0, 'far', 'TEXTAREA', 0],
        removedNewParentScrolled: true,
      });
    }

    // 13. Stopping `focusout` propagation (or removing the outgoing field in `blur`) must not
    // leave outer attribution suspended when an early capture `focus` listener downgrades the
    // incoming Markdown editor; raw `focus()` during a stopped `focusout` or early `window`
    // capture `blur` or `focusout` still must not inherit `preventScroll=true`.
    await setup();
    const stoppedFocusout = await page.evaluate(async () => {
      const runMode = async mode => {
        const before = document.getElementById('before');
        const far = document.getElementById('far');
        far.setAttribute('markup', 'markdown');
        const editorEl = await window.mountEditor(far);
        document.getElementById('spacer').style.height = '3000px';
        window.scrollTo(0, 0);
        before.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        let done = false;
        const cleanups = [];
        const listen = (target, type, fn, cap = false) => {
          target.addEventListener(type, fn, cap);
          cleanups.push(() => target.removeEventListener(type, fn, cap));
        };
        if (mode === 'stop-prop') {
          listen(before, 'focusout', e => { if (!done) { done = true; e.stopPropagation(); } });
        } else if (mode === 'stop-immediate') {
          listen(before, 'focusout', e => { if (!done) { done = true; e.stopImmediatePropagation(); } });
        } else if (mode === 'stop-prop-raw') {
          listen(before, 'focusout', e => {
            if (done) return;
            done = true;
            e.stopPropagation();
            editorEl.focus({ preventScroll: true });
          });
        } else if (mode === 'remove-in-blur') {
          const temp = document.createElement('input');
          temp.id = 'temp-before';
          before.before(temp);
          temp.focus();
          await window.frames(1);
          window.scrollTo(0, 0);
          listen(temp, 'blur', () => { if (!done) { done = true; temp.remove(); } });
        } else if (mode === 'win-blur-raw-early') {
          listen(window, 'blur', e => {
            if (e.target !== before || done) return;
            done = true;
            editorEl.focus({ preventScroll: true });
          }, true);
        } else if (mode === 'win-focusout-raw-early') {
          listen(window, 'focusout', e => {
            if (e.target !== before || done) return;
            done = true;
            editorEl.focus({ preventScroll: true });
          }, true);
        }
        listen(window, 'focus', event => {
          if (event.target !== editorEl) return;
          editorEl.removeAttribute('markup');
          editorEl.exactMarkup.sync();
        }, true);
        window.command('focus', ['far', true]);
        for (const off of cleanups) off();
        const maxY = await window.settled();
        const result = [document.activeElement?.id ?? '', document.activeElement?.tagName ?? '', maxY > 2000];
        document.getElementById('far').setAttribute('markup', 'markdown');
        return result;
      };
      const out = {};
      for (const mode of ['stop-prop', 'stop-immediate', 'stop-prop-raw', 'remove-in-blur', 'win-blur-raw-early', 'win-focusout-raw-early']) {
        out[mode] = await runMode(mode);
      }
      return out;
    });
    expect(stoppedFocusout).toEqual({
      'stop-prop': ['far', 'TEXTAREA', false],
      'stop-immediate': ['far', 'TEXTAREA', false],
      'stop-prop-raw': ['far', 'TEXTAREA', true],
      'remove-in-blur': ['far', 'TEXTAREA', false],
      'win-blur-raw-early': ['far', 'TEXTAREA', true],
      'win-focusout-raw-early': ['far', 'TEXTAREA', true],
    });

    // 14. During `focus("far", preventScroll=true)`, an outgoing `blur` or `focusout` handler
    // that focuses and blurs `far` leaves the outer request pending so the resumed incoming
    // focus (Chromium, WebKit) keeps `preventScroll=true`; an early capture `focus` bounce
    // through a third element still retires the outer request so raw refocus scrolls.
    await setup();
    const nestedFocusBlur = await page.evaluate(async () => {
      const wrap = document.getElementById('case-wrap');
      const other = document.createElement('button');
      other.id = 'other';
      other.textContent = 'other';
      wrap.prepend(other);
      const runNested = async (eventType, innerKind) => {
        const before = document.getElementById('before');
        const far = document.getElementById('far');
        document.getElementById('spacer').style.height = '3000px';
        before.focus();
        await window.frames(1);
        window.scrollTo(0, 0);
        await window.frames(1);
        let ran = false;
        const onOut = () => {
          if (ran) return;
          ran = true;
          if (innerKind === 'contract') {
            window.command('focus', ['far', true]);
            window.command('blur', ['far']);
          } else {
            far.focus({ preventScroll: true });
            far.blur();
          }
        };
        before.addEventListener(eventType, onOut);
        try {
          window.command('focus', ['far', true]);
        } finally {
          before.removeEventListener(eventType, onOut);
        }
        await window.frames();
        if (document.activeElement !== far) return ['not-resumed', Math.round(window.scrollY)];
        const beforeY = Math.round(window.scrollY);
        const installed = await window.mountEditor(far);
        const afterY = await window.settled();
        installed.removeAttribute('markup');
        installed.exactMarkup.sync();
        document.getElementById('far').setAttribute('markup', 'markdown');
        return ['resumed', beforeY, afterY];
      };
      const blurContract = await runNested('blur', 'contract');
      const blurRaw = await runNested('blur', 'raw');
      const focusoutContract = await runNested('focusout', 'contract');

      // Early capture `focus` bounce through `other` (not `before`) then raw `far.focus()` must scroll.
      const before = document.getElementById('before');
      const far = document.getElementById('far');
      before.focus();
      await window.frames(1);
      window.scrollTo(0, 0);
      await window.frames(1);
      const onCapBounce = event => {
        if (event.target !== far) return;
        window.removeEventListener('focus', onCapBounce, true);
        other.focus({ preventScroll: true });
        far.focus({ preventScroll: true });
      };
      window.addEventListener('focus', onCapBounce, true);
      window.command('focus', ['far', true]);
      await window.frames();
      window.scrollTo(0, 0);
      await window.frames(1);
      const bouncedInstalled = await window.mountEditor(far);
      await window.frames();
      const thirdBounceScrolled = Math.round(window.scrollY) > 2000;
      bouncedInstalled.removeAttribute('markup');
      bouncedInstalled.exactMarkup.sync();
      document.getElementById('far').setAttribute('markup', 'markdown');
      return { blurContract, blurRaw, focusoutContract, thirdBounceScrolled };
    });
    for (const key of ['blurContract', 'blurRaw', 'focusoutContract']) {
      if (nestedFocusBlur[key][0] === 'resumed') {
        expect(nestedFocusBlur[key]).toEqual(['resumed', 0, 0]);
      } else {
        expect(nestedFocusBlur[key]).toEqual(['not-resumed', 0]);
      }
    }
    expect(nestedFocusBlur.thirdBounceScrolled).toBe(true);
  });
}, 60000);
