// A field the browser focused from its served `autofocus` before the runtime ran hears that focus once, at the boot, as
// on a page the runtime draws, and so does the field the reader left the focus in then (capture.js, page-checkpoint.js
// `early`, focus.js `autofocus`, host/render/src/direct.rs `boot_swap_js`; LLP 1035.000 D9, LLP 1048.001 D5).
import { expect } from 'bun:test';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { need } from '../../scripts/coverage.mjs';
import { chromium, suiteBrowser } from '../../scripts/agent-launch.mjs';
import { renderedPages } from './rendered-pages.mjs';

const chromeTest = need('chrome', chromium().unavailable);

// `early` is rendered in both builds: a reader acts on it before its runtime starts.
const source = render => `routes nav
  home "/" render=${render}
  bounce "/bounce" render=${render}
  disabled "/disabled" render=${render}
  wide "/wide" render=${render}
  named "/named" render=${render}
  late "/late" render=${render}
  early "/early" render=build activate=interaction
  prefill "/prefill" render=build activate=interaction
  stale "/stale" render=build activate=interaction
  clean "/clean" render=build activate=interaction
  two "/two" render=build
  inert "/inert" render=build
  press "/press" render=build
  bare "/bare" render=build
  streamed "/streamed" render=build
  twoInput "/two-input" render=build
  caret "/caret" render=build activate=interaction
  lazyStay "/lazy-stay" render=build
  lazyStayAfter "/lazy-stay-after" render=build
  lazyArrived "/lazy-arrived" render=build
  trail "/trail" render=build
  trailDisabled "/trail-disabled" render=build
  trailRebuilt "/trail-rebuilt" render=build
  trailKept "/trail-kept" render=build
  swapped "/swapped" render=build
  later "/later" render=build
  swappedOff "/swapped-off" render=build
  staleRow "/stale-row" render=build
  staleDisabled "/stale-disabled" render=build
  staleInert "/stale-inert" render=build
  staleVisibility "/stale-visibility" render=build
  staleDisplay "/stale-display" render=build
  enableTail "/enable-tail" render=${render}
  lazyTwoPost "/lazy-two-post" render=${render}
  streamStale "/stream-stale" render=build
  connectAuto "/connect-auto" render=build
  rebuiltDisabled "/rebuilt-disabled" render=build
  rebuiltBlur "/rebuilt-blur" render=build
  armed "/armed" render=build

shape Viewport
  width: number

component Root
  resource viewport = exactViewport() as shape Viewport
  state focused = 0
  state keys = 0
  state log = ""
  state draft = ""
  state armed = false
  action noop
    focused = focused
  action arm
    armed = true
  action onFocus
    focused = focused + 1
    log = \`\${log}focus;\`
  action onKey(k: string)
    keys = keys + 1
  action within(who: string, e: FocusEvent)
    log = \`\${log}\${who}:\${e.target}:\${match e.relatedTarget { case some(id) => id, case none => "-" }};\`
  action bounce
    log = \`\${log}box:focus;\`
    focus("next")
  action nextFocused
    log = \`\${log}next:focus;\`
  action typed(v: string)
    log = \`\${log}input:\${v};\`
  action prefill
    draft = "prefill"
    log = \`\${log}prefill;\`
  action drafted(v: string)
    draft = v
    log = \`\${log}input:\${v};\`
  action cleaned(v: string)
    draft = "CLEAN"
    log = \`\${log}input:\${v};\`
  action committed(v: string)
    log = \`\${log}commit:\${v};\`
  action refocus
    log = \`\${log}press;\`
    blur()
    focus("box")
  action resetCaret
    log = \`\${log}caret;\`
    setSelectionRange("box", 0, 0)
  view
    column
      if top(nav).name == "home"
        column focusin=within("outer")
          column focusin=within("inner")
            input id="box" autofocus=true focus=onFocus key=onKey aria-label="Search"
      if top(nav).name == "bounce"
        column focusin=within("in")
          input id="box" autofocus=true focus=bounce aria-label="Box"
          input id="next" focus=nextFocused aria-label="Next"
      if top(nav).name == "disabled"
        Disabled()
      if top(nav).name == "wide"
        column
          input id="first" autofocus=(viewport.width < 640) aria-label="First"
          column inert=(viewport.width >= 640)
            input id="inert" autofocus=true aria-label="Inert"
          column focusin=within("w")
            input id="second" autofocus=true aria-label="Second"
      if top(nav).name == "named"
        column focusin=within("n")
          input id=(viewport.width >= 640 ? "wide" : "narrow") autofocus=true aria-label="Named"
      if top(nav).name == "late"
        Late()
      if top(nav).name == "early"
        column focusin=within("e")
          input id="box" autofocus=true focus=onFocus input=typed aria-label="Box" testId="box"
          input id="other" input=typed aria-label="Other" testId="other"
      if top(nav).name == "prefill"
        input id="box" autofocus=true value=draft focus=prefill input=drafted aria-label="Box" testId="box"
      if top(nav).name == "stale"
        column focusin=within("s")
          input id="box" autofocus=true focus=bounce aria-label="Box"
          input id="next" aria-label="Next"
          input id="other" input=typed aria-label="Other" testId="other"
      if top(nav).name == "clean"
        column
          input id="code" value=draft input=cleaned change=committed aria-label="Code" testId="code"
          button press=noop testId="nest-btn"
            text "Nest"
      if top(nav).name == "two"
        column focusin=within("t")
          input id="first" autofocus=true focus=onFocus aria-label="First"
          input id="second" autofocus=true aria-label="Second"
      if top(nav).name == "inert"
        column inert=(viewport.width >= 640)
          input id="box" autofocus=true focus=onFocus input=typed aria-label="Box"
      if top(nav).name == "press"
        column
          input id="box" focus=onFocus aria-label="Box" testId="box"
          button press=refocus testId="go"
            text "Go"
      if top(nav).name == "bare"
        column
          input id="box" autofocus=true aria-label="Bare"
      if top(nav).name == "streamed"
        column focusin=within("outer")
          text "Heading"
          column focusin=within("inner")
            input id="box" autofocus=true focus=onFocus aria-label="Search"
      if top(nav).name == "twoInput"
        column focusin=within("ti")
          input id="first" autofocus=true input=typed aria-label="First" testId="first"
          input id="second" autofocus=true focus=onFocus aria-label="Second" testId="second"
      if top(nav).name == "caret"
        input id="box" autofocus=true focus=resetCaret input=typed aria-label="Box" testId="box"
      if top(nav).name == "lazyStay"
        LazyStay(after=false)
      if top(nav).name == "lazyStayAfter"
        LazyStay(after=true)
      if top(nav).name == "lazyArrived"
        LazyArrived()
      if top(nav).name == "trail"
        Trail(mode="wide")
      if top(nav).name == "trailDisabled"
        Trail(mode="disabled")
      if top(nav).name == "trailRebuilt"
        Trail(mode="rebuilt")
      if top(nav).name == "trailKept"
        Trail(mode="kept")
      if top(nav).name == "swapped"
        column focusin=within("sw")
          input id="first" autofocus=(viewport.width < 640) focus=onFocus aria-label="First"
          input id="second" autofocus=true focus=onFocus aria-label="Second"
      if top(nav).name == "later"
        column
          input id="box" autofocus=armed focus=onFocus aria-label="Box" testId="box"
          button press=arm testId="arm"
            text "Arm"
      if top(nav).name == "swappedOff"
        column focusin=within("so")
          input id="off" autofocus=true disabled=true aria-label="Off"
          input id="first" autofocus=(viewport.width < 640) focus=onFocus aria-label="First"
          input id="second" autofocus=true focus=onFocus aria-label="Second"
      if top(nav).name == "staleRow"
        StaleRow(mode="disabled", withLate=false)
      if top(nav).name == "staleDisabled"
        StaleRow(mode="disabled", withLate=true)
      if top(nav).name == "staleInert"
        StaleRow(mode="inert", withLate=true)
      if top(nav).name == "staleVisibility"
        StaleRow(mode="visibility", withLate=true)
      if top(nav).name == "staleDisplay"
        StaleRow(mode="display", withLate=true)
      if top(nav).name == "enableTail"
        EnableTail()
      if top(nav).name == "lazyTwoPost"
        LazyTwoPost()
      if top(nav).name == "streamStale"
        StreamStale()
      if top(nav).name == "connectAuto"
        ConnectAuto()
      if top(nav).name == "rebuiltDisabled"
        RebuiltRow(disabled=true)
      if top(nav).name == "rebuiltBlur"
        RebuiltRow(disabled=false)
      if top(nav).name == "armed"
        Armed()
      text \`plain \${focused}\` testId="focused"
      text log testId="log"
      text \`keys \${keys}\` testId="keys"

component Disabled
  resource viewport = exactViewport() as shape Viewport
  state focused = 0
  state left = 0
  action onFocus
    focused = focused + 1
  action onLeave
    left = left + 1
  view
    column focusout=onLeave
      text \`disabled \${focused} \${left}\` testId="disabled"
      for n in range(3000) key=n
        row
          if n == 2999
            input id="box" autofocus=true disabled=(viewport.width >= 640) focus=onFocus aria-label="Box"
          else
            text "Row"

component Late
  resource viewport = exactViewport() as shape Viewport
  state log = ""
  action hit(who: string)
    log = \`\${log}\${who};\`
  view
    column
      text log testId="late"
      input id="first" autofocus=(viewport.width < 640) focus=hit("first") aria-label="First"
      for n in range(4000) key=n
        row
          if n == 100
            input id="narrow" autofocus=(viewport.width < 640) focus=hit("narrow") aria-label="Narrow"
          else if n == 3999
            input id="second" autofocus=(viewport.width >= 640) focus=hit("second") aria-label="Second"
          else
            text "Row"
      input id="third" autofocus=true focus=hit("third") aria-label="Third"

component LazyStay
  props
    after: bool
  state open = false
  state log = ""
  action show
    open = true
  action hit(who: string)
    log = \`\${log}\${who};\`
  view
    column
      text log testId="lazy-stay"
      input id="first" autofocus=true focus=hit("first") aria-label="First"
      button press=show testId="open-search"
        text "Open"
      if open && !after
        input id="search" autofocus=true focus=hit("search") aria-label="Search"
      for n in range(4000) key=n
        row
          if n == 3999
            input id="second" autofocus=true focus=hit("second") aria-label="Second"
          else
            text "Row"
      if open && after
        input id="search" autofocus=true focus=hit("search") aria-label="Search"

// The field the browser focuses is the one after the list: the row's own field is narrow-only, or always disabled, or
// its row is built afresh at a desktop width without it, or with it ("kept").
component Trail
  props
    mode: string
  resource viewport = exactViewport() as shape Viewport
  state count = 4000
  state log = ""
  action shrink
    count = 1
  action hit(who: string)
    log = \`\${log}\${who};\`
  view
    column
      text log testId="trail"
      column press=shrink testId="trail-shrink"
        text "Shrink"
      for n in range(count) key=n
        row
          if n == 3999 && (mode == "rebuilt" || mode == "kept")
            if viewport.width < 640
              column
                input id="second" autofocus=true focus=hit("second") aria-label="Second"
            else
              article
                input id="second" autofocus=(mode == "kept") focus=hit("second") aria-label="Second"
          else if n == 3999
            input id="second" autofocus=(mode == "disabled" || viewport.width >= 640) disabled=(mode == "disabled") focus=hit("second") aria-label="Second"
          else
            text "Row"
      input id="third" autofocus=true focus=hit("third") aria-label="Third"

// The last row's field, focusable as rendered, becomes unfocusable at desktop width once its row adopts.
component StaleRow
  props
    mode: string
    withLate: bool
  resource viewport = exactViewport() as shape Viewport
  state log = ""
  action hit(who: string)
    log = \`\${log}\${who};\`
  action within(who: string, e: FocusEvent)
    log = \`\${log}\${who}:\${e.target};\`
  view
    column focusin=within("col")
      text log testId="stale-row"
      for n in range(4000) key=n
        row
          if n == 3999
            if mode == "disabled"
              input id="box" disabled=(viewport.width >= 640) focus=hit("focus") focusout=hit("left") aria-label="Box"
            else if mode == "inert"
              input id="box" inert=(viewport.width >= 640) focus=hit("focus") focusout=hit("left") aria-label="Box"
            else if mode == "visibility"
              input id="box" visibility=(viewport.width >= 640 ? "hidden" : "visible") focus=hit("focus") focusout=hit("left") aria-label="Box"
            else
              input id="box" display=(viewport.width >= 640 ? "none" : "block") focus=hit("focus") focusout=hit("left") aria-label="Box"
          else
            text "Row"
      if withLate
        input id="late" autofocus=true focus=hit("late") aria-label="Late"

// A button click enables a previously disabled autofocus field after a waiting list while rows still wait.
component EnableTail
  state ready = false
  state log = ""
  action enable
    ready = true
    log = \`\${log}click;\`
  action hit(who: string)
    log = \`\${log}\${who};\`
  view
    column
      text log testId="enable-tail"
      button press=enable testId="enable-go"
        text "Go"
      for n in range(4000) key=n
        row
          text "Row"
      input id="tail" autofocus=true disabled=(!ready) focus=hit("tail") aria-label="Tail"

// Clicking Go mounts two post-boot autofocus fields while rows wait; blurring the first leaves focus on body.
component LazyTwoPost
  state open = false
  state log = ""
  action show
    open = true
  action hit(who: string)
    log = \`\${log}\${who};\`
  view
    column
      text log testId="lazy-two-post"
      input id="first" autofocus=true aria-label="First"
      button press=show testId="two-post-go"
        text "Go"
      if open
        input id="a" autofocus=true aria-label="A"
        input id="b" autofocus=true focus=hit("b") aria-label="B"
      for n in range(4000) key=n
        row
          text "Row"

// Streamed page with an autofocus field A and a second field B.
component StreamStale
  state log = ""
  action hit(who: string)
    log = \`\${log}\${who};\`
  view
    column
      text log testId="stream-stale"
      input id="a" autofocus=true focus=hit("a") aria-label="A"
      input id="b" focus=hit("b") aria-label="B"

// Narrow render disables the first autofocus field so the browser focuses nothing; connect() enables and focuses it.
component ConnectAuto
  resource viewport = exactViewport() as shape Viewport
  state log = ""
  action hit(who: string)
    log = \`\${log}\${who};\`
  view
    column
      text log testId="connect-auto"
      input id="first" autofocus=(viewport.width < 640) disabled=(viewport.width < 640) focus=hit("first") aria-label="First"
      input id="second" autofocus=(viewport.width >= 640) focus=hit("second") aria-label="Second"

// Row 3999 mismatches at desktop width and rebuilds either disabled or enabled with a focus handler that blurs.
component RebuiltRow
  props
    disabled: bool
  resource viewport = exactViewport() as shape Viewport
  state log = ""
  action hit(who: string)
    log = \`\${log}\${who};\`
  action hitBlur
    log = \`\${log}box;\`
    blur()
  view
    column
      text log testId="rebuilt-disabled"
      for n in range(4000) key=n
        row
          if n == 3999
            if viewport.width < 640
              column
                text "N"
            else
              article
                text "W"
            input id="box" disabled=(viewport.width >= 640 && disabled) focus=hitBlur aria-label="Box"
          else
            text "Row"
      input id="late" autofocus=true focus=hit("late") aria-label="Late"

// At a desktop width the field is disabled until the button is pressed; the autofocus field is after the list.
component Armed
  resource viewport = exactViewport() as shape Viewport
  state armed = false
  state log = ""
  action arm
    armed = true
    log = \`\${log}arm;\`
  action hit(who: string)
    log = \`\${log}\${who};\`
  view
    column
      text log testId="armed"
      button press=arm testId="arm-box"
        text "Arm"
      input id="box" disabled=(viewport.width >= 640 && !armed) focus=hit("box") aria-label="Box"
      for n in range(4000) key=n
        row
          text "Row"
      input id="late" autofocus=true focus=hit("late") aria-label="Late"

component LazyArrived
  state log = ""
  action onFocus
    log = \`\${log}focus;\`
    blur()
  action typed(v: string)
    log = \`\${log}input:\${v};\`
  view
    column
      text log testId="lazy-arrived"
      for n in range(4000) key=n
        row
          if n == 3999
            input id="box" autofocus=true focus=onFocus input=typed aria-label="Box"
          else
            text "Row"
`;

// The page module notes each focus it hears, whether it is the runtime's copy of one it heard, each blur and each change,
// and where a page asks (`upper`), writes what the reader types in capitals.
const files = { 'modules/web/index.js': `export function connect({ replayed }) {
  globalThis.connected = true;
  addEventListener('focusin', event => (globalThis.heard ??= []).push(\`\${event.target.id} \${replayed(event)}\`), true);
  addEventListener('focusout', event => (globalThis.left ??= []).push(event.target.id), true);
  addEventListener('change', event => (globalThis.changed ??= []).push(event.target.id), true);
  addEventListener('input', event => {
    if (globalThis.nestedClick && !replayed(event)) document.querySelector('[data-testid="nest-btn"]')?.click();
    if (globalThis.upper && !replayed(event)) event.target.value = event.target.value.toUpperCase();
  }, true);
  if (globalThis.enableAndFocusOnConnect) {
    const el = document.getElementById(globalThis.enableAndFocusOnConnect);
    if (el) { el.disabled = false; el.focus(); }
  }
  if (globalThis.focusOnConnect) document.getElementById(globalThis.focusOnConnect)?.focus();
  if (globalThis.observeAndFocus) {
    const [id, method = 'focus'] = globalThis.observeAndFocus;
    new MutationObserver((_, o) => {
      const el = document.getElementById(id);
      if (el) { o.disconnect(); el[method](); }
    }).observe(document, { childList: true, subtree: true });
  }
}
` };

// What a server streams of a page that paints its boot document first (LLP 1048.005): the style that hides the boot
// document once the settled page arrives, and the script that swaps them, as host/render/src/direct.rs writes them.
const direct = readFileSync(resolve(import.meta.dir, '../render/src/direct.rs'), 'utf8');
const SHELL_HIDDEN = /const SHELL_HIDDEN: &str = "([^"]*)";/.exec(direct)[1];
const swap = (() => {
  const body = direct.slice(direct.indexOf('pub fn boot_swap_js'));
  return [...body.slice(0, body.indexOf('\n}\n')).matchAll(/"((?:[^"\\]|\\.)*)"/g)].map(([, s]) => JSON.parse(`"${s}"`)).join('');
})();

// A window's blur and refocus on the focused field `el` (an expression), which a connected page module hears: headless
// Chromium has no window to leave, so the events are dispatched as the browser sends them.
const refocus = el => `(() => {
  const f = ${el};
  f.dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: null }));
  f.dispatchEvent(new FocusEvent('focus', { relatedTarget: null }));
  f.dispatchEvent(new FocusEvent('focusin', { bubbles: true, relatedTarget: null }));
})()`;

// Through CDP: Playwright's `evaluate` is a user gesture, and the boot's focus comes with none.
const evaluate = async (cdp, expression) => {
  const r = await cdp.send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
};
// Until the page's `condition` holds, asked through CDP too.
const until = (cdp, condition) => evaluate(cdp, `new Promise(done => { const look = () => (${condition}) ? done() : setTimeout(look, 10); look(); })`);
// The boot ends in the task that marks it, and any waiting list rows finish when `inflight.n` returns to 0; a frame
// later its commits have painted.
const booted = `new Promise(done => {
  const root = document.getElementById('exact-root');
  const wait = () => globalThis.exact?.inflight?.n ? setTimeout(wait, 10) : requestAnimationFrame(() => done());
  if (root.dataset.bootMs) return wait();
  new MutationObserver((_, o) => { o.disconnect(); wait(); }).observe(root, { attributeFilter: ['data-boot-ms'] });
})`;
// Exhaust the boot adoption budget deterministically (`performance.now` advances 100 ms per read while adopting) and
// restore the real clock when `data-boot-ms` is set so waiting rows are guaranteed to be pending when `body` runs.
const onBootWaiting = body => `(() => {
  const now = performance.now.bind(performance);
  let elapsed = now();
  performance.now = () => elapsed += 100;
  new MutationObserver((_, o) => {
    o.disconnect();
    performance.now = now;
    ${body}
  }).observe(document.getElementById('exact-root'), { attributeFilter: ['data-boot-ms'] });
})()`;
const shown = `({
  text: document.querySelector('[data-testid="focused"]').textContent,
  log: document.querySelector('[data-testid="log"]').textContent,
  keys: document.querySelector('[data-testid="keys"]').textContent,
  active: document.activeElement.id,
  activated: navigator.userActivation.hasBeenActive,
})`;

chromeTest('a served autofocus field hears its focus at the boot once, as one the runtime draws', async () => {
  const browser = await suiteBrowser();
  try {
    for (const render of ['build', 'client']) await renderedPages(source(render), (_, _html, dist) => check(browser, render, dist), files);
  } finally { await browser.close(); }
}, 120000);

async function check(browser, render, dist) {
  // A location with no page of its own is served the shell, and `?from=` serves another path's page, as a static
  // host's fallback serves them. While `held`, the runtime's entry waits, so the reader acts before it starts; while
  // `streaming`, `/` is that response.
  const entry = JSON.parse(readFileSync(resolve(dist, 'routes.json'), 'utf8')).files['app.js'];
  let hold = null, streaming = null, release;
  const server = Bun.serve({ hostname: '127.0.0.1', port: 0, async fetch(req) {
    const url = new URL(req.url), path = (url.searchParams.get('from') ?? url.pathname).slice(1), page = resolve(dist, path, 'index.html');
    if (streaming && url.pathname === streaming.path) return streaming.response;
    if (path === entry) await hold;
    return new Response(Bun.file(existsSync(page) ? page : /\.\w+$/.test(path) ? resolve(dist, path) : resolve(dist, 'shell.html')));
  } });
  const held = () => {
    let release;
    hold = new Promise(done => { release = done; });
    return () => { hold = null; release(); };
  };
  const open = async (path, { init, arg, width = 1000, waitUntil = 'load' } = {}) => {
    const page = await browser.newPage({ viewport: { width, height: 800 } });
    const cdp = await page.context().newCDPSession(page);
    if (init) await page.addInitScript(init, arg);
    await page.goto(new URL(path, server.url).href, { waitUntil });
    return { page, cdp };
  };
  try {
    // `focus`, then `focusin` from the field out, with no element losing the focus; a later commit delivers
    // nothing, and the next focus is heard as any is.
    const { cdp } = await open('/');
    await evaluate(cdp, booted);
    const first = { text: 'plain 1', log: 'focus;inner:box:-;outer:box:-;', keys: 'keys 0', active: 'box', activated: false };
    expect([render, await evaluate(cdp, shown)]).toEqual([render, first]);
    await evaluate(cdp, `document.getElementById('box').dispatchEvent(new KeyboardEvent('keydown', { key: 'a', bubbles: true }))`);
    expect([render, await evaluate(cdp, shown)]).toEqual([render, { ...first, keys: 'keys 1' }]);
    await evaluate(cdp, `(() => { const box = document.getElementById('box'); box.blur(); box.focus(); })()`);
    expect([render, await evaluate(cdp, shown)]).toEqual([render, { ...first, text: 'plain 2', log: first.log.repeat(2), keys: 'keys 1' }]);
    // A focus handler that moves the focus on: the field that lost it hears no `focusin`.
    const bounced = await open('/bounce');
    await evaluate(bounced.cdp, booted);
    const moved = { text: 'plain 0', log: 'box:focus;next:focus;in:next:box;', keys: 'keys 0', active: 'next', activated: false };
    expect([render, await evaluate(bounced.cdp, shown)]).toEqual([render, moved]);
    // Served another location's page, which the runtime builds afresh: the field the browser focused is gone, and the
    // boot's autofocus focuses the new one.
    const elsewhere = await open('/bounce?from=/');
    await evaluate(elsewhere.cdp, booted);
    expect([render, await evaluate(elsewhere.cdp, shown)]).toEqual([render, moved]);
    // Rendered enabled, the field the browser focused is disabled at this width once its row adopts, which may wait
    // for a slice: it hears no focus, as where the runtime draws it disabled.
    const disabled = await open('/disabled');
    await evaluate(disabled.cdp, booted);
    expect([render, await evaluate(disabled.cdp, `[document.querySelector('[data-testid="disabled"]').textContent, document.activeElement.localName]`)]).toEqual([render, ['disabled 0 0', 'body']]);
    // The browser focused the first field, rendered with `autofocus`; at this width it has none and the next is inert,
    // so the last takes the focus, as where the runtime draws them.
    const wide = await open('/wide');
    await evaluate(wide.cdp, booted);
    expect([render, await evaluate(wide.cdp, shown)]).toMatchObject([render, { log: 'w:second:-;', active: 'second' }]);
    // The field's id at this width is the one its handlers hear.
    const named = await open('/named');
    await evaluate(named.cdp, booted);
    expect([render, await evaluate(named.cdp, shown)]).toMatchObject([render, { log: 'n:wide:-;', active: 'wide' }]);
    // A wide-only autofocus field in a row waiting for its adoption slice beats an unconditional autofocus field
    // after the list, as on a page the runtime draws.
    const late = await open('/late');
    await evaluate(late.cdp, booted);
    expect([render, await evaluate(late.cdp, `[document.querySelector('[data-testid="late"]').textContent, document.activeElement.id]`)]).toEqual([render, ['second;', 'second']]);
    // Clicking Go while waiting rows still adopt enables a previously disabled autofocus field after the list, matching
    // `render=client`.
    {
      if (render === 'build') {
        release = held();
        const enableTail = await open('/enable-tail');
        await evaluate(enableTail.cdp, onBootWaiting(`
          self.clickedWhileWaiting = !!globalThis.exact?.inflight?.n;
          const btn = document.querySelector('[data-testid="enable-go"]');
          btn.focus();
          btn.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1 }));
        `));
        release();
        await evaluate(enableTail.cdp, booted);
        expect([render, await evaluate(enableTail.cdp, `[self.clickedWhileWaiting, document.querySelector('[data-testid="enable-tail"]').textContent, document.activeElement.id]`)]).toEqual([render, [true, 'click;tail;', 'tail']]);
      } else {
        const enableTail = await open('/enable-tail');
        await evaluate(enableTail.cdp, booted);
        await enableTail.page.getByTestId('enable-go').click();
        expect([render, await evaluate(enableTail.cdp, `[document.querySelector('[data-testid="enable-tail"]').textContent, document.activeElement.id]`)]).toEqual([render, ['click;tail;', 'tail']]);
      }
    }
    // Blurring the first of two post-boot autofocus fields to body leaves focus on body as background adoption slices run.
    {
      if (render === 'build') {
        release = held();
        const twoPost = await open('/lazy-two-post');
        await until(twoPost.cdp, `document.activeElement?.id === 'first'`);
        await evaluate(twoPost.cdp, 'document.activeElement.blur()');
        await until(twoPost.cdp, 'document.activeElement === document.body');
        await evaluate(twoPost.cdp, onBootWaiting(`
          const btn = document.querySelector('[data-testid="two-post-go"]');
          btn.focus();
          btn.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1 }));
          self.mountedA = document.activeElement?.id === 'a' && !!globalThis.exact?.inflight?.n;
          document.activeElement.blur();
        `));
        release();
        await evaluate(twoPost.cdp, booted);
        expect([render, await evaluate(twoPost.cdp, `[self.mountedA, document.querySelector('[data-testid="lazy-two-post"]').textContent, document.activeElement.localName]`)]).toEqual([render, [true, '', 'body']]);
      } else {
        const twoPost = await open('/lazy-two-post');
        await evaluate(twoPost.cdp, booted);
        await evaluate(twoPost.cdp, 'document.activeElement.blur()');
        await twoPost.page.getByTestId('two-post-go').click();
        expect(await evaluate(twoPost.cdp, 'document.activeElement.id')).toBe('a');
        await evaluate(twoPost.cdp, 'document.activeElement.blur()');
        await evaluate(twoPost.cdp, 'new Promise(r => requestAnimationFrame(r))');
        expect([render, await evaluate(twoPost.cdp, `[document.querySelector('[data-testid="lazy-two-post"]').textContent, document.activeElement.localName]`)]).toEqual([render, ['', 'body']]);
      }
    }
    if (render === 'client') return;
    // The plan reads the viewport, so the pages that wait for their reader open as narrow as they were rendered: wider,
    // they start the runtime at once (capture.js `w`).
    const narrow = { width: 600 };
    // Typed into before the runtime starts, the field hears its focus before its input.
    const typed = await open('/early', narrow);
    expect(await typed.page.evaluate(() => [globalThis.exact?.ready, document.activeElement.id])).toEqual([undefined, 'box']);
    await typed.page.getByTestId('box').fill('hi');
    await evaluate(typed.cdp, booted);
    expect(await evaluate(typed.cdp, shown)).toMatchObject({ text: 'plain 1', log: 'focus;e:box:-;input:hi;', active: 'box' });
    // The runtime took the acts, and the capture script keeps nothing of what was typed.
    expect(await evaluate(typed.cdp, 'globalThis.exact.q.length')).toBe(0);
    // The reader moves the focus to another field and back, many times, before the runtime starts: the capture script
    // keeps one arrival, which starts no runtime, and the field the focus rests in hears it once, from the field it
    // came from. The page module heard each move, and only the copy is `replayed`.
    const back = await open('/early', narrow);
    await back.page.waitForFunction(() => globalThis.connected);
    await back.page.getByTestId('other').click();
    await back.page.getByTestId('box').click();
    await evaluate(back.cdp, `(() => {
      const box = document.getElementById('box'), other = document.getElementById('other');
      for (let i = 0; i < 100; i++) { other.focus(); box.focus(); }
    })()`);
    expect(await evaluate(back.cdp, '[globalThis.exact.q.length, !!globalThis.exact.ready]')).toEqual([1, false]);
    await back.page.getByTestId('box').fill('hi');
    await evaluate(back.cdp, booted);
    expect(await evaluate(back.cdp, shown)).toMatchObject({ text: 'plain 1', log: 'focus;e:box:other;input:hi;', active: 'box' });
    const heard = await evaluate(back.cdp, 'globalThis.heard');
    expect([heard.length, heard.slice(0, 2), heard.filter(h => h.endsWith('true'))]).toEqual([203, ['other false', 'box false'], ['box true']]);
    // The field's `focus` handler writes its value; the reader's text, typed after the focus came, stays.
    const prefill = await open('/prefill', narrow);
    await prefill.page.getByTestId('box').fill('hi');
    await evaluate(prefill.cdp, booted);
    expect(await evaluate(prefill.cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('box').value]`)).toEqual(['prefill;input:hi;', 'hi']);
    // The reader left the field the browser focused before the runtime started: its `focus` handler, which would move
    // the focus on, never runs, and the focus stays where the reader put it.
    const stale = await open('/stale', narrow);
    await stale.page.getByTestId('other').fill('hi');
    await evaluate(stale.cdp, booted);
    expect(await evaluate(stale.cdp, shown)).toMatchObject({ log: 's:other:box;input:hi;', active: 'other' });
    // A script focuses another field as the page is parsed, so the browser focuses no `autofocus` field (HTML, "flush
    // autofocus candidates"): the served field hears nothing, and the boot leaves the focus where it is.
    const other = await open('/early', { ...narrow, init: () => new MutationObserver((_, observer) => {
      const other = document.getElementById('other');
      if (other) { observer.disconnect(); other.focus(); }
    }).observe(document, { childList: true, subtree: true }) });
    await other.page.getByTestId('other').fill('hi');
    await evaluate(other.cdp, booted);
    expect(await evaluate(other.cdp, shown)).toMatchObject({ text: 'plain 0', log: 'e:other:-;input:hi;', active: 'other' });
    // The field's `input` handler writes its value. It hears the reader's text, as the page module left it where one
    // writes it in capitals (including after a nested `button.click()` inside the `input` listener), and `change` then
    // hears what the handler wrote, as once the runtime runs.
    for (const [upper, nestedClick] of [[false, false], [true, false], [true, true]]) {
      release = held();
      const clean = await open('/clean', { ...narrow, init: upper ? (nestedClick ? () => { globalThis.upper = true; globalThis.nestedClick = true; } : () => { globalThis.upper = true; }) : undefined });
      if (upper) await clean.page.waitForFunction(() => globalThis.connected);
      await clean.page.getByTestId('code').fill('abc');
      await evaluate(clean.cdp, `document.activeElement.blur()`);
      release();
      await evaluate(clean.cdp, booted);
      expect([upper, nestedClick, await evaluate(clean.cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('code').value]`)])
        .toEqual([upper, nestedClick, [`input:${upper ? 'ABC' : 'abc'};commit:CLEAN;`, 'CLEAN']]);
    }
    // A script moves the focus from the field the browser focused to the next `autofocus` field: that is no autofocus
    // of the browser's, and the field the focus rests in hears its arrival.
    release = held();
    const two = await open('/two', { init: () => addEventListener('focus', event => {
      if (event.target.id === 'first' && !self.moved) self.moved = setTimeout(() => { event.target.blur(); document.getElementById('second').focus(); });
    }, true) });
    await until(two.cdp, `document.activeElement.id === 'second'`);
    release();
    await evaluate(two.cdp, booted);
    expect(await evaluate(two.cdp, shown)).toMatchObject({ text: 'plain 0', log: 't:second:-;', active: 'second' });
    // Typed into, the field the browser focused is inert at this width: it hears its input and no focus.
    release = held();
    const inert = await open('/inert');
    await until(inert.cdp, `document.activeElement.id === 'box'`);
    await inert.page.keyboard.type('hi');
    release();
    await evaluate(inert.cdp, booted);
    expect(await evaluate(inert.cdp, shown)).toMatchObject({ text: 'plain 0', log: 'input:hi;' });
    // A press a `focus` listener makes is kept after the focus that came first.
    release = held();
    const listened = await open('/press');
    expect(await evaluate(listened.cdp, `(() => {
      const box = document.getElementById('box');
      box.addEventListener('focus', () => document.querySelector('[data-testid="go"]').click(), { once: true });
      box.focus();
      return globalThis.exact.q.map(t => t.type);
    })()`)).toEqual(['focus', 'click']);
    // The reader presses the button, then focuses the field. The press's handler focuses the field again as it
    // replays, so the field's arrival is heard once.
    const pressed = await open('/press');
    await pressed.page.getByTestId('go').click();
    await pressed.page.getByTestId('box').click();
    release();
    await evaluate(pressed.cdp, booted);
    expect(await evaluate(pressed.cdp, shown)).toMatchObject({ text: 'plain 1', log: 'press;focus;', active: 'box' });
    // The page module connected before the runtime started: it hears the boot's focus as the field does, and no blur.
    release = held();
    const module = await open('/');
    await until(module.cdp, 'globalThis.connected');
    release();
    await evaluate(module.cdp, booted);
    expect(await evaluate(module.cdp, '[globalThis.heard, globalThis.left]')).toEqual([['box false'], null]);
    // Streamed, the boot document shows first. Hiding it takes the focus from its field before the settled page
    // arrives, and its swap gives the focus to the settled field, whose arrival the boot makes again; a reader who
    // left the field for the body before then keeps the focus there.
    const html = readFileSync(resolve(dist, 'index.html'), 'utf8'), at = html.indexOf('<div id="exact-root"'),
      end = html.indexOf('<script type="application/vnd.exact.checkpoint"'), root = html.slice(at, end).trimEnd(),
      to = [...root.matchAll(/data-exact-on=/g)].map((_, i) => i).join(' ');
    const text = new TextEncoder();
    for (const leave of [false, true]) {
      let send;
      streaming = { path: '/', response: new Response(new ReadableStream({ start: controller => {
        send = controller;
        send.enqueue(text.encode(html.slice(0, at) + root.replace('<div id="exact-root"', '<div id="exact-root" data-boot')));
      } }), { headers: { 'Content-Type': 'text/html' } }) };
      const boot = await open('/', { waitUntil: 'commit' });
      await until(boot.cdp, `document.activeElement?.id === 'box'`);
      if (leave) await evaluate(boot.cdp, 'document.activeElement.blur()');
      send.enqueue(text.encode(SHELL_HIDDEN));
      await until(boot.cdp, 'document.activeElement === document.body');
      send.enqueue(text.encode(`${root}<script data-to="${to}">${swap}</script>${html.slice(end)}`));
      send.close();
      streaming = null;
      await until(boot.cdp, `!document.querySelector('[data-boot]')`);
      await evaluate(boot.cdp, booted);
      const settled = leave ? { text: 'plain 0', log: '', active: '' } : first;
      expect([leave, await evaluate(boot.cdp, shown)]).toMatchObject([leave, settled]);
    }
    // Streamed in one chunk (SHELL_HIDDEN, settled root and swap script together) after the page module connected:
    // removing the boot root runs under `exact.quiet`, so the module hears no blur or focusout.
    {
      let send;
      streaming = { path: '/', response: new Response(new ReadableStream({ start: controller => {
        send = controller;
        send.enqueue(text.encode(html.slice(0, at) + root.replace('<div id="exact-root"', '<div id="exact-root" data-boot')));
      } }), { headers: { 'Content-Type': 'text/html' } }) };
      const oneChunk = await open('/', { waitUntil: 'commit' });
      await until(oneChunk.cdp, `document.activeElement?.id === 'box' && globalThis.connected`);
      send.enqueue(text.encode(`${SHELL_HIDDEN}${root}<script data-to="${to}">${swap}</script>${html.slice(end)}`));
      send.close();
      streaming = null;
      await until(oneChunk.cdp, `!document.querySelector('[data-boot]')`);
      await evaluate(oneChunk.cdp, booted);
      expect(await evaluate(oneChunk.cdp, '[globalThis.heard, globalThis.left]')).toEqual([['box false'], null]);
      expect(await evaluate(oneChunk.cdp, shown)).toMatchObject(first);
    }
    // Typing into an autofocus field with no Contract handler on it or its ancestors before boot: boot delivers its
    // focus in place rather than blurring it quietly, so leaving the field later still fires `change`.
    {
      release = held();
      const bare = await open('/bare');
      await until(bare.cdp, `document.activeElement?.id === 'box' && globalThis.connected`);
      await bare.page.keyboard.type('x');
      release();
      await evaluate(bare.cdp, booted);
      expect(await evaluate(bare.cdp, '[document.activeElement.id, document.getElementById("box").value, globalThis.heard, globalThis.left, globalThis.changed]'))
        .toEqual(['box', 'x', ['box false'], null, null]);
      await evaluate(bare.cdp, 'document.activeElement.blur()');
      expect(await evaluate(bare.cdp, 'globalThis.changed')).toEqual(['box']);
    }
    // Blurring and refocusing the first autofocus field before boot is the reader's move, not the browser's autofocus:
    // on `/wide` focus stays on `first`, and on `/` with a connected module boot delivers a `replayed` copy instead
    // of a second un-replayed native focus.
    {
      release = held();
      const refocusedWide = await open('/wide');
      await until(refocusedWide.cdp, `document.activeElement?.id === 'first'`);
      await evaluate(refocusedWide.cdp, `(() => { const f = document.getElementById('first'); f.blur(); f.focus(); })()`);
      release();
      await evaluate(refocusedWide.cdp, booted);
      expect(await evaluate(refocusedWide.cdp, shown)).toMatchObject({ log: '', active: 'first' });

      release = held();
      const refocusedHome = await open('/');
      await until(refocusedHome.cdp, `document.activeElement?.id === 'box' && globalThis.connected`);
      await evaluate(refocusedHome.cdp, `(() => { const b = document.getElementById('box'); b.blur(); b.focus(); })()`);
      release();
      await evaluate(refocusedHome.cdp, booted);
      expect(await evaluate(refocusedHome.cdp, shown)).toMatchObject(first);
      expect(await evaluate(refocusedHome.cdp, '[globalThis.heard, globalThis.left]')).toEqual([['box false', 'box true'], ['box']]);
    }
    // Page module connects before the browser's original autofocus arrives in a streamed document: boot replays the
    // arrival as `replayed(event) === true` so the module does not handle the same focus twice.
    {
      const streamedHtml = readFileSync(resolve(dist, 'streamed/index.html'), 'utf8');
      const splitAt = streamedHtml.indexOf('<input ');
      expect(splitAt).toBeGreaterThan(0);
      release = held();
      let send;
      streaming = { path: '/streamed', response: new Response(new ReadableStream({ start: controller => {
        send = controller;
        send.enqueue(text.encode(streamedHtml.slice(0, splitAt)));
      } }), { headers: { 'Content-Type': 'text/html' } }) };
      const earlyMod = await open('/streamed', { waitUntil: 'commit' });
      await until(earlyMod.cdp, 'globalThis.connected');
      send.enqueue(text.encode(streamedHtml.slice(splitAt)));
      send.close();
      streaming = null;
      await until(earlyMod.cdp, `document.activeElement?.id === 'box'`);
      release();
      await evaluate(earlyMod.cdp, booted);
      expect(await evaluate(earlyMod.cdp, shown)).toMatchObject(first);
      expect(await evaluate(earlyMod.cdp, '[globalThis.heard, globalThis.left]')).toEqual([['box false', 'box true'], null]);
    }
    // Disabling, making inert, or hiding (visibility:hidden) the first autofocus field before boot makes the browser
    // drop focus to the body; capture does not treat that fixup as a reader leave, so boot offers the eligible second.
    for (const [kind, mutate] of [
      ['disabled', 'first.disabled = true'],
      ['inert', 'first.inert = true'],
      ['visibility', 'first.style.visibility = "hidden"'],
    ]) {
      release = held();
      const fixup = await open('/two');
      await until(fixup.cdp, `document.activeElement?.id === 'first'`);
      await evaluate(fixup.cdp, `(() => { const first = document.getElementById('first'); ${mutate}; })()`);
      await until(fixup.cdp, 'document.activeElement === document.body');
      release();
      await evaluate(fixup.cdp, booted);
      expect([kind, await evaluate(fixup.cdp, shown)]).toMatchObject([kind, { text: 'plain 0', log: 't:second:-;', active: 'second' }]);
    }
    // A leave recorded on a discarded document (served at another location) does not suppress autofocus on the fresh
    // replacement document.
    {
      release = held();
      const leftElsewhere = await open('/bounce?from=/');
      await until(leftElsewhere.cdp, `document.activeElement?.id === 'box'`);
      await evaluate(leftElsewhere.cdp, 'document.activeElement.blur()');
      await until(leftElsewhere.cdp, 'document.activeElement === document.body');
      release();
      await evaluate(leftElsewhere.cdp, booted);
      expect(await evaluate(leftElsewhere.cdp, shown)).toEqual(moved);
    }
    // Leaving the browser window or tab fires `focusout` with `relatedTarget === null` while `document.activeElement`
    // stays on the field: capture does not record a body leave, so `/wide` still reassigns autofocus to `second` and
    // `/prefill` still runs `prefill` before `input`.
    {
      release = held();
      const tabWide = await open('/wide');
      await until(tabWide.cdp, `document.activeElement?.id === 'first'`);
      await evaluate(tabWide.cdp, `document.getElementById('first').dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: null }))`);
      release();
      await evaluate(tabWide.cdp, booted);
      expect(await evaluate(tabWide.cdp, shown)).toMatchObject({ log: 'w:second:-;', active: 'second' });

      release = held();
      const tabPrefill = await open('/prefill', narrow);
      await until(tabPrefill.cdp, `document.activeElement?.id === 'box'`);
      await tabPrefill.page.getByTestId('box').fill('hi');
      await evaluate(tabPrefill.cdp, `document.getElementById('box').dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: null }))`);
      release();
      await evaluate(tabPrefill.cdp, booted);
      expect(await evaluate(tabPrefill.cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('box').value]`)).toEqual(['prefill;input:hi;', 'hi']);
    }
    // Leaving focus on the body before boot on `/late` (with 4,000 waiting rows) still suppresses the deferred offer
    // once the waiting rows adopt.
    {
      release = held();
      const leftLate = await open('/late');
      await until(leftLate.cdp, `document.activeElement?.id === 'first'`);
      await evaluate(leftLate.cdp, 'document.activeElement.blur()');
      await until(leftLate.cdp, 'document.activeElement === document.body');
      release();
      await evaluate(leftLate.cdp, booted);
      expect(await evaluate(leftLate.cdp, `[document.querySelector('[data-testid="late"]').textContent, document.activeElement.localName]`)).toEqual(['', 'body']);
    }
    // Typing in one focus visit, blurring and refocusing, then typing again preserves each visit's text so the
    // replayed focus handler (`prefill`) does not overwrite the reader's final text.
    {
      release = held();
      const revisit = await open('/prefill', narrow);
      await until(revisit.cdp, `document.activeElement?.id === 'box'`);
      await revisit.page.keyboard.type('a');
      await evaluate(revisit.cdp, `(() => { const b = document.getElementById('box'); b.blur(); b.focus(); })()`);
      await revisit.page.keyboard.type('b');
      expect(await evaluate(revisit.cdp, `document.getElementById('box').value`)).toBe('ab');
      release();
      await evaluate(revisit.cdp, booted);
      expect(await evaluate(revisit.cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('box').value, document.getElementById('box').selectionStart, document.getElementById('box').selectionEnd]`))
        .toEqual(['input:a;prefill;input:ab;', 'ab', 2, 2]);
    }
    // The location's fragment names the first field, so the browser focuses it and makes no autofocus (HTML, "flush
    // autofocus candidates"): the field keeps the focus and hears it. A fragment that names nothing leaves the autofocus.
    for (const [hash, log, active] of [['#first', '', 'first'], ['#nothing', 'w:second:-;', 'second']]) {
      release = held();
      const fragment = await open(`/wide${hash}`);
      await until(fragment.cdp, `document.activeElement?.id === 'first'`);
      release();
      await evaluate(fragment.cdp, booted);
      expect([hash, await evaluate(fragment.cdp, shown)]).toMatchObject([hash, { log, active }]);
    }
    // Clicking an already-focused field before startup marks a deliberate reader interaction so boot keeps focus there
    // instead of undoing parser autofocus and focusing `/wide`'s `second`.
    {
      release = held();
      const clickedWide = await open('/wide');
      await until(clickedWide.cdp, `document.activeElement?.id === 'first'`);
      await clickedWide.page.locator('#first').click();
      release();
      await evaluate(clickedWide.cdp, booted);
      expect(await evaluate(clickedWide.cdp, shown)).toMatchObject({ log: '', active: 'first' });
    }
    // Typing into the first of two autofocus fields and blurring before startup keeps both initial candidates
    // suppressed through early-event replay so `second` does not steal focus when `input` commits.
    {
      release = held();
      const twoInput = await open('/two-input');
      await until(twoInput.cdp, `document.activeElement?.id === 'first'`);
      await twoInput.page.keyboard.type('hi');
      await evaluate(twoInput.cdp, 'document.activeElement.blur()');
      await until(twoInput.cdp, 'document.activeElement === document.body');
      release();
      await evaluate(twoInput.cdp, booted);
      expect(await evaluate(twoInput.cdp, shown)).toMatchObject({ text: 'plain 0', log: 'input:hi;', active: '' });
    }
    // Delivering `SHELL_HIDDEN` one chunk before the swap after a connected page module heard the boot field's
    // autofocus suppresses the hiding `focusout` so the module does not record the field as blurred.
    {
      const streamedHtml = readFileSync(resolve(dist, 'streamed/index.html'), 'utf8'),
        sAt = streamedHtml.indexOf('<div id="exact-root"'),
        sEnd = streamedHtml.indexOf('<script type="application/vnd.exact.checkpoint"'),
        sRoot = streamedHtml.slice(sAt, sEnd).trimEnd(),
        sTo = [...sRoot.matchAll(/data-exact-on=/g)].map((_, i) => i).join(' '),
        splitBoot = sRoot.indexOf('<input ');
      expect(splitBoot).toBeGreaterThan(0);
      let send;
      streaming = { path: '/streamed', response: new Response(new ReadableStream({ start: controller => {
        send = controller;
        send.enqueue(text.encode(streamedHtml.slice(0, sAt) + sRoot.slice(0, splitBoot).replace('<div id="exact-root"', '<div id="exact-root" data-boot')));
      } }), { headers: { 'Content-Type': 'text/html' } }) };
      const splitSwap = await open('/streamed', { waitUntil: 'commit' });
      await until(splitSwap.cdp, 'globalThis.connected');
      send.enqueue(text.encode(sRoot.slice(splitBoot)));
      await until(splitSwap.cdp, `document.activeElement?.id === 'box' && globalThis.heard?.length === 1`);
      send.enqueue(text.encode(SHELL_HIDDEN));
      await until(splitSwap.cdp, 'document.activeElement === document.body');
      send.enqueue(text.encode(`${sRoot}<script data-to="${sTo}">${swap}</script>${streamedHtml.slice(sEnd)}`));
      send.close();
      streaming = null;
      await until(splitSwap.cdp, `!document.querySelector('[data-boot]')`);
      await evaluate(splitSwap.cdp, booted);
      expect(await evaluate(splitSwap.cdp, '[globalThis.heard, globalThis.left]')).toEqual([['box false', 'box true'], null]);
      expect(await evaluate(splitSwap.cdp, shown)).toMatchObject(first);
    }
    // On an uncontrolled field whose `focus` handler moves the caret without changing the value, replay restores the
    // reader's caret before dispatching `input`.
    {
      release = held();
      const caret = await open('/caret', narrow);
      await until(caret.cdp, `document.activeElement?.id === 'box'`);
      await caret.page.keyboard.type('hi');
      expect(await evaluate(caret.cdp, `[document.getElementById('box').value, document.getElementById('box').selectionStart, document.getElementById('box').selectionEnd]`)).toEqual(['hi', 2, 2]);
      release();
      await evaluate(caret.cdp, booted);
      expect(await evaluate(caret.cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('box').value, document.getElementById('box').selectionStart, document.getElementById('box').selectionEnd]`))
        .toEqual(['caret;input:hi;', 'hi', 2, 2]);
    }
    // A page module that registers its `focusin` listener and focuses a field synchronously inside `connect` receives
    // the boot copy marked `replayed(event) === true`, not a second `false`.
    {
      release = held();
      const focusedInConnect = await open('/two', { init: () => { globalThis.focusOnConnect = 'second'; } });
      await until(focusedInConnect.cdp, `globalThis.connected && document.activeElement?.id === 'second'`);
      release();
      await evaluate(focusedInConnect.cdp, booted);
      expect(await evaluate(focusedInConnect.cdp, 'globalThis.heard')).toEqual(['second false', 'second true']);
      expect(await evaluate(focusedInConnect.cdp, shown)).toMatchObject({ text: 'plain 0', active: 'second' });
    }
    // Leaving focus on `body` before boot while rows wait for adoption suppresses boot candidates in those rows without
    // swallowing a newly mounted post-boot autofocus field (before or after the waiting list).
    for (const path of ['/lazy-stay', '/lazy-stay-after']) {
      release = held();
      const lazyStay = await open(path);
      await until(lazyStay.cdp, `document.activeElement?.id === 'first'`);
      await evaluate(lazyStay.cdp, 'document.activeElement.blur()');
      await until(lazyStay.cdp, 'document.activeElement === document.body');
      await evaluate(lazyStay.cdp, `(() => {
        const btn = document.querySelector('[data-testid="open-search"]');
        btn.focus();
        btn.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
        btn.click();
        btn.blur();
      })()`);
      release();
      await evaluate(lazyStay.cdp, booted);
      expect([path, await evaluate(lazyStay.cdp, `[document.querySelector('[data-testid="lazy-stay"]').textContent, document.activeElement.id]`)]).toEqual([path, ['search;', 'search']]);
      await evaluate(lazyStay.cdp, 'document.activeElement.blur()');
      await evaluate(lazyStay.cdp, 'new Promise(r => requestAnimationFrame(r))');
      expect([path, await evaluate(lazyStay.cdp, `[document.querySelector('[data-testid="lazy-stay"]').textContent, document.activeElement.localName]`)]).toEqual([path, ['search;', 'body']]);
    }
    // When focus already rests on an early-adopted row's autofocus field at boot and its `focus` handler calls `blur()`,
    // finishing earlier rows' adoption slices does not focus the field a second time.
    {
      release = held();
      const lazyArrived = await open('/lazy-arrived');
      await until(lazyArrived.cdp, `document.activeElement?.id === 'box'`);
      await lazyArrived.page.keyboard.type('a');
      release();
      await evaluate(lazyArrived.cdp, booted);
      expect(await evaluate(lazyArrived.cdp, `[document.querySelector('[data-testid="lazy-arrived"]').textContent, document.activeElement.localName]`))
        .toEqual(['focus;input:a;', 'body']);
    }
    // A window/tab blur followed by refocus on the same served autofocus field before boot does not defeat
    // parser-autofocus undo (with or without a connected page module), nor clobber typed text on `/prefill`.
    {
      release = held();
      const tabRefocusWide = await open('/wide');
      await until(tabRefocusWide.cdp, `document.activeElement?.id === 'first' && globalThis.connected`);
      await evaluate(tabRefocusWide.cdp, refocus(`document.getElementById('first')`));
      release();
      await evaluate(tabRefocusWide.cdp, booted);
      expect(await evaluate(tabRefocusWide.cdp, shown)).toMatchObject({ log: 'w:second:-;', active: 'second' });

      release = held();
      const tabRefocusHome = await open('/');
      await until(tabRefocusHome.cdp, `document.activeElement?.id === 'box' && globalThis.connected`);
      await evaluate(tabRefocusHome.cdp, refocus(`document.getElementById('box')`));
      release();
      await evaluate(tabRefocusHome.cdp, booted);
      expect(await evaluate(tabRefocusHome.cdp, shown)).toMatchObject(first);
      expect(await evaluate(tabRefocusHome.cdp, '[globalThis.heard, globalThis.left]')).toEqual([['box false', 'box true'], ['box']]);

      release = held();
      const tabRefocusPrefill = await open('/prefill', narrow);
      await until(tabRefocusPrefill.cdp, `document.activeElement?.id === 'box'`);
      await tabRefocusPrefill.page.getByTestId('box').fill('hi');
      await evaluate(tabRefocusPrefill.cdp, refocus(`document.getElementById('box')`));
      release();
      await evaluate(tabRefocusPrefill.cdp, booted);
      expect(await evaluate(tabRefocusPrefill.cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('box').value]`)).toEqual(['prefill;input:hi;', 'hi']);
    }
    // A page module heard the focus the browser gave the field after the list. The boot takes it back unheard and makes
    // the autofocus once the rows before the field apply their bindings: where that lands on the same field, the module
    // hears its copy; where on another (the row's field, autofocus at this width) or once the row the browser focused
    // is built afresh, that field's focus, a new field's own though it has the same place and autofocus.
    for (const [path, log, heard] of [
      ['/trail', 'second;', ['third false', 'second false']],
      ['/trail-disabled', 'third;', ['third false', 'third true']],
      ['/trail-rebuilt', 'third;', ['second false', 'third false']],
      ['/trail-kept', 'second;', ['second false', 'second false']],
    ]) {
      release = held();
      const trail = await open(path);
      await until(trail.cdp, `globalThis.connected && document.activeElement?.localName === 'input'`);
      await evaluate(trail.cdp, refocus('document.activeElement'));
      release();
      await evaluate(trail.cdp, booted);
      const at = `[document.querySelector('[data-testid="trail"]').textContent, document.activeElement.id, globalThis.heard]`;
      expect([path, await evaluate(trail.cdp, at)]).toEqual([path, [log, log.slice(0, -1), heard]]);
    }
    // Shrinking the waiting list in a commit while `bootMode === 'focus'` delivers the page module's `replayed` copy.
    {
      release = held();
      const shrunk = await open('/trail-disabled');
      await until(shrunk.cdp, `globalThis.connected && document.activeElement?.id === 'third'`);
      await evaluate(shrunk.cdp, refocus('document.activeElement'));
      await evaluate(shrunk.cdp, onBootWaiting(`document.querySelector('[data-testid="trail-shrink"]').click();`));
      release();
      await evaluate(shrunk.cdp, booted);
      expect(await evaluate(shrunk.cdp, `[document.querySelector('[data-testid="trail"]').textContent, document.activeElement.id, globalThis.heard]`))
        .toEqual(['third;', 'third', ['third false', 'third true']]);
    }
    // The field the module heard focused is disabled at this width: nothing hears it leave.
    {
      release = held();
      const disabledHeard = await open('/disabled');
      await until(disabledHeard.cdp, `globalThis.connected && document.activeElement?.id === 'box'`);
      await evaluate(disabledHeard.cdp, refocus('document.activeElement'));
      release();
      await evaluate(disabledHeard.cdp, booted);
      expect(await evaluate(disabledHeard.cdp, `[document.querySelector('[data-testid="disabled"]').textContent, document.activeElement.localName, globalThis.left]`))
        .toEqual(['disabled 0 0', 'body', ['box']]);
    }
    // The reader focuses the field while the boot's offer waits for the rows before it: the field hears it once, and
    // the focus its handler leaves on the body stays there once the rows adopt.
    {
      release = held();
      const reached = await open('/lazy-arrived');
      await until(reached.cdp, `document.activeElement?.id === 'box'`);
      await evaluate(reached.cdp, onBootWaiting(`document.getElementById('box').focus();`));
      release();
      await evaluate(reached.cdp, booted);
      expect(await evaluate(reached.cdp, `[document.querySelector('[data-testid="lazy-arrived"]').textContent, document.activeElement.localName]`))
        .toEqual(['focus;', 'body']);
    }
    // The reader focuses a field while its row waits, and adopting the row makes it unfocusable (disabled, inert,
    // visibility:hidden, or display:none): neither the field nor its ancestor `focusin` hears the dropped focus, and a
    // trailing autofocus field still receives the boot offer.
    {
      release = held();
      const staleRow = await open('/stale-row');
      await evaluate(staleRow.cdp, onBootWaiting(`const box = document.getElementById('box'); self.focusedBeforeAdopt = !box.disabled; box.focus();`));
      release();
      await evaluate(staleRow.cdp, booted);
      expect(await evaluate(staleRow.cdp, `[self.focusedBeforeAdopt, document.querySelector('[data-testid="stale-row"]').textContent, document.activeElement.localName, document.getElementById('box').disabled]`))
        .toEqual([true, '', 'body', true]);
    }
    for (const path of ['/stale-disabled', '/stale-inert', '/stale-visibility', '/stale-display']) {
      release = held();
      const stale = await open(path);
      await evaluate(stale.cdp, onBootWaiting(`const box = document.getElementById('box'); self.focusedBeforeAdopt = !!box.checkVisibility?.({ visibilityProperty: true }) && !box.disabled && !box.inert; box.focus();`));
      release();
      await evaluate(stale.cdp, booted);
      expect([path, await evaluate(stale.cdp, `[self.focusedBeforeAdopt, document.querySelector('[data-testid="stale-row"]').textContent, document.activeElement.id]`)]).toEqual([path, [true, 'late;col:late;', 'late']]);
    }
    // Focusing a waiting row whose adoption rebuilds it with a disabled replacement does not cancel the pending boot
    // autofocus offer for an eligible field after the list.
    {
      release = held();
      const rebuilt = await open('/rebuilt-disabled');
      await evaluate(rebuilt.cdp, onBootWaiting(`const box = document.getElementById('box'); self.focusedBeforeAdopt = !box.disabled; box.focus();`));
      release();
      await evaluate(rebuilt.cdp, booted);
      expect(await evaluate(rebuilt.cdp, `[self.focusedBeforeAdopt, document.querySelector('[data-testid="rebuilt-disabled"]').textContent, document.activeElement.id, document.getElementById('box').disabled]`))
        .toEqual([true, 'late;', 'late', true]);
    }
    // Focusing a waiting row before boot whose adoption rebuilds it and whose `focus` handler calls `blur()` suppresses
    // the boot offer so `late` does not steal focus back from `body`.
    {
      release = held();
      const rebuiltBlur = await open('/rebuilt-blur');
      await until(rebuiltBlur.cdp, `document.activeElement?.id === 'late'`);
      await evaluate(rebuiltBlur.cdp, `document.getElementById('box').focus(); ${onBootWaiting('')}`);
      await until(rebuiltBlur.cdp, `document.activeElement?.id === 'box'`);
      release();
      await evaluate(rebuiltBlur.cdp, booted);
      expect(await evaluate(rebuiltBlur.cdp, `[document.querySelector('[data-testid="rebuilt-disabled"]').textContent, document.activeElement.localName]`))
        .toEqual(['box;', 'body']);
    }
    // Enabling a disabled served `[autofocus]` field and pressing Tab from `body` marks the arrival as explicit focus
    // (not `auto`), so boot keeps focus there instead of moving to the desktop candidate.
    {
      release = held();
      const tabbed = await open('/connect-auto');
      await evaluate(tabbed.cdp, `document.getElementById('first').disabled = false`);
      await tabbed.page.keyboard.press('Tab');
      await until(tabbed.cdp, `document.activeElement?.id === 'first'`);
      release();
      await evaluate(tabbed.cdp, booted);
      expect(await evaluate(tabbed.cdp, `[document.querySelector('[data-testid="connect-auto"]').textContent, document.activeElement.id]`))
        .toEqual(['first;', 'first']);
    }
    // Dispatching synthetic `focus` or `focusout` on a non-active field does not overwrite the active field's arrival.
    {
      release = held();
      const synth = await open('/two');
      await until(synth.cdp, `document.activeElement?.id === 'first'`);
      await evaluate(synth.cdp, `(() => {
        const s = document.getElementById('second');
        s.dispatchEvent(new FocusEvent('focus'));
        s.dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: null }));
      })()`);
      release();
      await evaluate(synth.cdp, booted);
      expect(await evaluate(synth.cdp, shown)).toMatchObject({ text: 'plain 1', active: 'first' });
    }
    // A page module enabling and focusing the first `[autofocus]` input synchronously inside `connect()` is explicit
    // focus, not browser autofocus: at desktop width boot keeps focus there and replays its handler.
    {
      release = held();
      const connectAuto = await open('/connect-auto', { init: () => { globalThis.enableAndFocusOnConnect = 'first'; } });
      await until(connectAuto.cdp, `globalThis.connected && document.activeElement?.id === 'first'`);
      release();
      await evaluate(connectAuto.cdp, booted);
      expect(await evaluate(connectAuto.cdp, `[document.querySelector('[data-testid="connect-auto"]').textContent, document.activeElement.id, globalThis.heard]`))
        .toEqual(['first;', 'first', ['first false', 'first true']]);
    }
    // After the browser has passed over a served disabled `[autofocus]` field, enabling it and calling `focus()` from
    // script before boot is explicit focus (`auto: false`): at desktop width boot keeps focus on `first` instead of
    // moving it to `second`.
    {
      release = held();
      const scriptAuto = await open('/connect-auto');
      await evaluate(scriptAuto.cdp, `new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))`);
      await evaluate(scriptAuto.cdp, `(() => {
        const f = document.getElementById('first');
        f.disabled = false;
        f.focus();
      })()`);
      expect(await evaluate(scriptAuto.cdp, `globalThis.exact.q.map(t => [t.type, t.target.id, t.auto])`))
        .toEqual([['focus', 'first', false]]);
      release();
      await evaluate(scriptAuto.cdp, booted);
      expect(await evaluate(scriptAuto.cdp, `[document.querySelector('[data-testid="connect-auto"]').textContent, document.activeElement.id]`))
        .toEqual(['first;', 'first']);
    }
    // Deleting text from an edited field and handing off `exact.taps()` retains no prior value or edit record in the
    // capture script's closure after garbage collection.
    {
      release = held();
      const cleared = await open('/early', narrow);
      await until(cleared.cdp, `document.activeElement?.id === 'box'`);
      await cleared.page.getByTestId('box').fill('s3cr3t');
      await cleared.page.keyboard.press('Backspace');
      await cleared.page.getByTestId('box').fill('');
      const drained = await evaluate(cleared.cdp, `(() => {
        const taps = globalThis.exact.taps();
        const edit = taps.find(t => t.type === 'input');
        globalThis.__editRef = new WeakRef(edit);
        return [edit?.s?.[0], globalThis.exact.q.length];
      })()`);
      expect(drained).toEqual(['', 0]);
      await cleared.cdp.send('HeapProfiler.collectGarbage');
      await cleared.cdp.send('HeapProfiler.collectGarbage');
      expect(await evaluate(cleared.cdp, 'globalThis.__editRef.deref() ?? null')).toBeNull();
      release();
    }
    // The reader presses the button, then focuses the field, which the boot disables. The press enables it again as it
    // replays, but the focus is on the body: the field's arrival is not heard, and the boot's offer still focuses the
    // autofocus field after the list.
    {
      release = held();
      const armed = await open('/armed');
      await until(armed.cdp, `document.activeElement?.id === 'late'`);
      await armed.page.getByTestId('arm-box').click();
      await evaluate(armed.cdp, `document.getElementById('box').focus(); ${onBootWaiting('')}`);
      expect(await evaluate(armed.cdp, 'globalThis.exact.q.map(t => [t.type, t.target.id || t.target.localName])')).toEqual([['click', 'button'], ['focus', 'box']]);
      release();
      await evaluate(armed.cdp, booted);
      expect(await evaluate(armed.cdp, `[document.querySelector('[data-testid="armed"]').textContent, document.activeElement.id]`)).toEqual(['arm;late;', 'late']);
    }
    // Streamed: what a server sends of a page whose boot document goes first, and the settled document with its swap.
    const parts = (path, settle = root => root) => {
      const html = readFileSync(resolve(dist, path, 'index.html'), 'utf8'), at = html.indexOf('<div id="exact-root"'),
        end = html.indexOf('<script type="application/vnd.exact.checkpoint"'), root = html.slice(at, end).trimEnd(),
        to = [...root.matchAll(/data-exact-on=/g)].map((_, i) => i).join(' ');
      return [html.slice(0, at) + root.replace('<div id="exact-root"', '<div id="exact-root" data-boot'),
        `${settle(root)}<script data-to="${to}">${swap}</script>${html.slice(end)}`];
    };
    const stream = (path, first) => {
      let send;
      streaming = { path, response: new Response(new ReadableStream({ start: controller => {
        send = controller;
        send.enqueue(text.encode(first));
      } }), { headers: { 'Content-Type': 'text/html' } }) };
      return last => { send.enqueue(text.encode(last)); send.close(); streaming = null; };
    };
    // The boot document's autofocus field has none in the settled page: the browser's autofocus of the boot document
    // moves with the swap, and the boot makes the settled page's own, also where a disabled `autofocus` field precedes
    // the one the browser focused.
    for (const [path, within] of [['swapped', 'sw'], ['swapped-off', 'so']]) {
      const [boot, settled] = parts(path, root => root.replace(/<input[^>]*\bid="first"[^>]*>/, tag => tag.replace(/ autofocus(?=[ >])/, '')));
      const finish = stream(`/${path}`, boot);
      const swapped = await open(`/${path}`, { waitUntil: 'commit' });
      await until(swapped.cdp, `document.activeElement?.id === 'first'`);
      finish(SHELL_HIDDEN + settled);
      await until(swapped.cdp, `!document.querySelector('[data-boot]')`);
      await evaluate(swapped.cdp, booted);
      expect([path, await evaluate(swapped.cdp, shown)]).toMatchObject([path, { log: `focus;${within}:second:-;`, active: 'second' }]);
    }
    // Focus lost when a boot control is disabled before `SHELL_HIDDEN` is not restored onto the settled page even when
    // the settled page enables that control again: boot focuses the settled autofocus field `a` instead.
    {
      const [boot, settled] = parts('stream-stale');
      const finish = stream('/stream-stale', boot);
      const staleSwap = await open('/stream-stale', { waitUntil: 'commit' });
      await until(staleSwap.cdp, `document.activeElement?.id === 'a'`);
      await evaluate(staleSwap.cdp, `(() => { const b = document.getElementById('b'); b.focus(); b.disabled = true; })()`);
      await until(staleSwap.cdp, 'document.activeElement === document.body');
      finish(SHELL_HIDDEN + settled);
      await until(staleSwap.cdp, `!document.querySelector('[data-boot]')`);
      await evaluate(staleSwap.cdp, booted);
      expect(await evaluate(staleSwap.cdp, `[document.querySelector('[data-testid="stream-stale"]').textContent, document.activeElement.id]`))
        .toEqual(['a;', 'a']);
    }
    // Focusing and blurring a settled field after `SHELL_HIDDEN` invalidates `exact.h` so the swap does not restore `a`.
    {
      const [boot, settled] = parts('stream-stale'), atSwap = settled.indexOf('<script data-to=');
      let send;
      streaming = {
        path: '/stream-stale',
        response: new Response(new ReadableStream({
          start(controller) {
            send = controller;
            send.enqueue(text.encode(boot));
          },
        }), { headers: { 'Content-Type': 'text/html' } }),
      };
      const s2 = await open('/stream-stale', { waitUntil: 'commit' });
      await until(s2.cdp, `document.activeElement?.id === 'a'`);
      send.enqueue(text.encode(SHELL_HIDDEN + settled.slice(0, atSwap)));
      await until(s2.cdp, `document.querySelectorAll('#exact-root').length === 2 && document.activeElement === document.body`);
      await evaluate(s2.cdp, `(() => { const b = document.querySelector('#exact-root:not([data-boot]) #b'); b.focus(); b.blur(); })()`);
      send.enqueue(text.encode(settled.slice(atSwap)));
      send.close();
      streaming = null;
      await until(s2.cdp, `!document.querySelector('[data-boot]')`);
      await evaluate(s2.cdp, booted);
      expect(await evaluate(s2.cdp, `[document.querySelector('[data-testid="stream-stale"]').textContent, document.activeElement.localName]`))
        .toEqual(['', 'body']);
    }
    // A listener presses a button of the settled page as the swap removes the edited boot field: the press is kept.
    {
      const [boot, settled] = parts('press');
      const finish = stream('/press', boot);
      const pressedInSwap = await open('/press', { waitUntil: 'commit', init: () => addEventListener('change', () => {
        const go = document.querySelector('#exact-root:not([data-boot]) [data-testid="go"]');
        if (go && !self.pressed) { self.pressed = true; go.click(); }
      }, true) });
      await pressedInSwap.page.getByTestId('box').fill('x');
      finish(SHELL_HIDDEN + settled);
      await until(pressedInSwap.cdp, `!document.querySelector('[data-boot]')`);
      await evaluate(pressedInSwap.cdp, booted);
      expect(await evaluate(pressedInSwap.cdp, `[globalThis.pressed, document.querySelector('[data-testid="log"]').textContent]`)).toEqual([true, 'focus;press;focus;']);
    }
    // On a streamed page where the page module installs a `MutationObserver` that explicitly focuses (or selects) the
    // first `[autofocus]` input as it arrives, capture marks it `auto: false`, desktop boot keeps focus there instead
    // of moving to `second`, and prototype focus methods are restored afterwards.
    for (const method of ['focus', 'select']) {
      const [boot, settled] = parts('swapped');
      const loading = boot.slice(0, boot.indexOf('<div id="exact-root"')) + '<div id="exact-root" data-boot>Loading</div>';
      const finish = stream('/swapped', loading);
      const explicit = await open('/swapped', {
        waitUntil: 'commit',
        init: method => {
          globalThis.__origFocus = HTMLElement.prototype.focus;
          globalThis.observeAndFocus = ['first', method];
        },
        arg: method,
      });
      await until(explicit.cdp, 'globalThis.connected');
      finish(SHELL_HIDDEN + settled);
      await until(explicit.cdp, `!document.querySelector('[data-boot]')`);
      await evaluate(explicit.cdp, booted);
      expect([method, await evaluate(explicit.cdp, `[document.querySelector('[data-testid="log"]').textContent, document.activeElement.id, HTMLElement.prototype.focus === globalThis.__origFocus]`)]).toEqual([method, ['focus;sw:first:-;', 'first', true]]);
    }
    // On a streamed page where an eligible `[autofocus]` input parses after first paint is recorded and before
    // `PerformanceObserver` delivers `b()`, `b()` leaves the live eligible element out of `U` so the browser's flush on
    // the next frame is still marked `auto: true` and desktop boot moves focus to `second`.
    {
      const [boot, settled] = parts('swapped');
      const loading = boot.slice(0, boot.indexOf('<div id="exact-root"')) + '<div id="exact-root" data-boot>Loading</div>';
      const finish = stream('/swapped', loading);
      const paintRace = await open('/swapped', {
        waitUntil: 'commit',
        init: () => {
          const PO = globalThis.PerformanceObserver;
          globalThis.PerformanceObserver = class extends PO {
            constructor(cb) {
              super((list, obs) => {
                if (list.getEntries().some(e => e.entryType === 'paint')) {
                  globalThis.__deliverPaint = () => cb(list, obs);
                  globalThis.__paintRecorded = true;
                  return;
                }
                cb(list, obs);
              });
            }
          };
          new MutationObserver((_, o) => {
            if (document.getElementById('first') && globalThis.__deliverPaint) {
              o.disconnect();
              const deliver = globalThis.__deliverPaint;
              globalThis.__deliverPaint = null;
              deliver();
            }
          }).observe(document, { childList: true, subtree: true });
        },
      });
      await until(paintRace.cdp, 'globalThis.__paintRecorded');
      finish(SHELL_HIDDEN + settled);
      await until(paintRace.cdp, `!document.querySelector('[data-boot]')`);
      await evaluate(paintRace.cdp, booted);
      expect(await evaluate(paintRace.cdp, shown)).toMatchObject({ log: 'focus;sw:second:-;', active: 'second' });
    }
    // After `SHELL_HIDDEN` blurs the focused boot input and the swap transfers focus to the settled page, the detached
    // boot root is immediately garbage-collectible while an `activate=interaction` page waits (before `taps()`).
    {
      const [boot, settled] = parts('early');
      const finish = stream('/early', boot);
      const gcSwap = await open('/early', { ...narrow, waitUntil: 'commit' });
      await until(gcSwap.cdp, `document.activeElement?.id === 'box'`);
      await evaluate(gcSwap.cdp, `globalThis.__bootRoot = new WeakRef(document.querySelector('#exact-root[data-boot]'))`);
      finish(SHELL_HIDDEN + settled);
      await until(gcSwap.cdp, `!document.querySelector('[data-boot]')`);
      expect(await evaluate(gcSwap.cdp, `[globalThis.exact.ready === undefined, document.activeElement.id]`))
        .toEqual([true, 'box']);
      await gcSwap.cdp.send('HeapProfiler.collectGarbage');
      await gcSwap.cdp.send('HeapProfiler.collectGarbage');
      expect(await evaluate(gcSwap.cdp, 'globalThis.__bootRoot.deref() ?? null')).toBeNull();
    }
    // A page module writes what the reader types in capitals before the runtime starts: the field's `input` hears what
    // the field shows.
    {
      const upper = await open('/early', { ...narrow, init: () => { globalThis.upper = true; } });
      await upper.page.waitForFunction(() => globalThis.connected);
      await upper.page.getByTestId('box').fill('x');
      await evaluate(upper.cdp, booted);
      expect(await evaluate(upper.cdp, `[document.querySelector('[data-testid="log"]').textContent, document.getElementById('box').value]`)).toEqual(['focus;e:box:-;input:X;', 'X']);
    }
    // A key the reader presses in the field the browser focused makes that focus the reader's: it stays, though the
    // field has no `autofocus` at this width, and on a page that waits for its reader the key starts no runtime.
    {
      release = held();
      const keyed = await open('/wide');
      await until(keyed.cdp, `document.activeElement?.id === 'first'`);
      await keyed.page.keyboard.press('Shift+ArrowLeft');
      release();
      await evaluate(keyed.cdp, booted);
      expect(await evaluate(keyed.cdp, shown)).toMatchObject({ log: '', active: 'first' });
      const waits = await open('/early', narrow);
      await until(waits.cdp, `document.activeElement?.id === 'box'`);
      await waits.page.keyboard.press('End');
      expect(await evaluate(waits.cdp, '[!!globalThis.exact.ready, globalThis.exact.q.map(t => [t.type, t.moved])]')).toEqual([false, [['focus', 1]]]);
    }
    // A field the reader focused before the runtime started has had no autofocus offer: when a press makes its
    // `autofocus` true, it takes the focus from the button, as a field the reader first visits after the boot does.
    {
      release = held();
      const later = await open('/later');
      await later.page.getByTestId('box').click();
      release();
      await evaluate(later.cdp, booted);
      await later.page.getByTestId('arm').click();
      expect(await evaluate(later.cdp, `[document.querySelector('[data-testid="focused"]').textContent, document.activeElement.dataset.testid]`)).toEqual(['plain 2', 'box']);
    }
  } finally { server.stop(true); }
}
