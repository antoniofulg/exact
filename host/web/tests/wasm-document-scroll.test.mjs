import { expect } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { chromium, suiteBrowser } from '../../../scripts/agent-launch.mjs';
import { need } from '../../../scripts/coverage.mjs';

const root = resolve(import.meta.dir, '../../..');
const dist = resolve(process.env.EXACT_WEB_DIST ?? resolve(root, 'host/web/dist'));
const compiler = resolve(process.env.CARGO_TARGET_DIR ?? resolve(root, 'target'), 'debug',
  process.platform === 'win32' ? 'contract.exe' : 'contract');
const missingChrome = chromium().unavailable;
const missingFixture = !existsSync(resolve(dist, 'app.wasm'))
  ? 'build the wasm Caltrain fixture with EXACT_WEB_LINK=all bun host/web/build.mjs caltrain-web --wasm'
  : !existsSync(compiler) ? 'build the compiler with cargo build -p contract' : null;
const check = missingChrome ? need('chrome', missingChrome) : need('fixture', missingFixture);

const source = `routes nav
  home "/"
    post "/post"

component App
  action openPost
    nav = push(nav, "/post#comments")
  action back
    nav = back(nav)
  action revealThenNavigate
    scrollIntoView("child")
    showModal(\`fragment-dialog-\${top(nav).id}\`)
  action dismissAndNavigate
    close(\`fragment-dialog-\${top(nav).id}\`)
    openPost()
  action farther
    scrollBy(0, 200)
  view
    main navigationKey=top(nav).id.toString() navigationBack="back"
      for e in stack(nav) key=e.id
        column navigationKey=e.id.toString() navigationBar="none"
          if e.name == "home"
            column
              ScrollFixture(openPost=openPost, dialogId=\`dialog-\${e.id}\`)
              button "Reveal and navigate" testId="reveal-then-navigate" press=revealThenNavigate
              dialog id=\`fragment-dialog-\${e.id}\` focusin=dismissAndNavigate
                button "Continue"
          if e.name == "post"
            scroll document height=100
              image "/pending.png" testId="pending" width=10 height=10
              box height=600
              text "Comments" id="comments"
              button "Continue" testId="continue" press=farther
              button "Back" id="back" press=back
              box height=2000

component ScrollFixture
  props
    openPost: action
    dialogId: string
  state tall = false
  state zero = 0
  state parked = false
  state dialogFocusCount = 0
  state dialogScroll = 0
  state alertScroll = 0
  state scheduled = false
  state renameScheduled = false
  state listId = "rows"
  state mountAutofocus = false
  state autofocusCount = 0
  state dialogHandlesFocus = true
  task delayedScroll when scheduled
    after(10, scrollRows)
  task delayedReveal when scheduled
    after(11, revealRow)
  task delayedScrollAndReveal when renameScheduled
    after(10, documentScrollThenReveal)
  task delayedRename when renameScheduled
    after(20, renameRows)
  action down
    scrollBy(50, 200)
  action show
    tall = true
    down()
  action nonfinite
    scrollBy(1 / zero, 0 / zero)
    scrollBy(0 / zero, 50)
  action bottom
    scrollBy(99999, 99999)
  action top
    scrollBy(-99999, -99999)
  action child
    scrollBy("child", 0, 80)
  action scrollThenRevealRow
    scrollBy("rows", 0, 100)
    scrollIntoView("rows", "r40", block="start")
  action revealRowThenScroll
    scrollIntoView("rows", "r40", block="start")
    scrollBy("rows", 0, 100)
  action smoothlyRevealThenScroll
    scrollIntoView("rows", "r40", block="start", behavior="smooth")
    scrollBy("rows", 0, 100)
  action scrollThenFocus
    mountAutofocus = true
    scrollBy("rows", 0, 100)
    focus("field")
  action noteAutofocus
    autofocusCount = autofocusCount + 1
  action smoothRelativeThenReveal
    scrollBy("rows", 0, 100)
    revealFirstRow()
  action revealFirstRow
    scrollIntoView("rows", "r0", block="start")
  action scrollRows
    scrollBy("rows", 0, 100)
  action revealRow
    scrollIntoView("rows", "r40", block="start")
  action scheduleScrollAndReveal
    scheduled = true
  action scheduleRename
    renameScheduled = true
  action documentScrollThenReveal
    scrollBy(0, 0)
    revealRow()
  action renameRows
    listId = "renamed"
  action downThenModal
    scrollBy(0, 200)
    showModal(dialogId)
  action dismiss
    close(dialogId)
  action showThenDark
    dialogScroll = 300
    showModal(dialogId)
    setScheme("dark")
  action scrollThenShowThenDark
    scrollBy(0, 100)
    showThenDark()
  action scrollThenOpenFromBlur
    dialogHandlesFocus = false
    dialogScroll = 300
    scrollBy(0, 0)
    showModal(dialogId)
  action scrollFromBlur
    scrollBy("dialog-scroll", 0, 80)
  action light
    if dialogHandlesFocus
      dialogFocusCount = dialogFocusCount + 1
      setScheme("light")
      scrollBy("dialog-scroll", 0, 80)
  action scrollThenShowAlert
    scrollBy(0, 100)
    alertScroll = 300
    showModal("alert")
  action parkAndDismiss
    parked = true
    close(dialogId)
  view
    column
      button "Down" testId="down" press=down
      button "Show" testId="show" press=show
      button "Nonfinite" testId="nonfinite" press=nonfinite
      button "Bottom" testId="bottom" press=bottom
      button "Top" testId="top" press=top
      button "Child" testId="child-down" press=child
      button "Modal" testId="down-then-modal" press=downThenModal
      button "Dark modal" testId="show-then-dark" press=showThenDark
      button "Scroll and dark modal" testId="scroll-then-show-then-dark" press=scrollThenShowThenDark
      button "Post" testId="post" press=openPost
      text dialogFocusCount.toString() testId="dialog-focus-count"
      scroll id="child" height=100
        box height=500
      if tall
        scroll document height=100
          box height=2000 width=800
        button "Scroll and reveal row" testId="scroll-then-reveal-row" press=scrollThenRevealRow
        button "Reveal row and scroll" testId="reveal-row-then-scroll" press=revealRowThenScroll
        button "Smoothly reveal row and scroll" testId="smoothly-reveal-then-scroll" press=smoothlyRevealThenScroll
        button "Scroll and focus" testId="scroll-then-focus" press=scrollThenFocus
        button "Smooth relative scroll then reveal" testId="smooth-relative-then-reveal" press=smoothRelativeThenReveal
        button "Schedule scroll and reveal" testId="schedule-scroll-and-reveal" press=scheduleScrollAndReveal
        button "Schedule scroll and rename" testId="schedule-rename" press=scheduleRename
        text autofocusCount.toString() testId="autofocus-count"
        if mountAutofocus
          input id="autofocus-field" autofocus=true focus=noteAutofocus
        input id="field" focusin=revealFirstRow
        input testId="outgoing" blur=scrollFromBlur
        button "Open from blur" testId="open-from-blur" press=scrollThenOpenFromBlur
        list id=listId testId="rows" virtualized=true height=100 estimated-item-height=40
          for n in range(100) key=\`r\${n}\`
            box height=40 testId=\`r\${n}\`
      box id="dialog-target"
      column portal=(parked ? "missing" : "dialog-target")
        dialog id=dialogId testId="dialog" focusin=light
          button "Close" testId="dismiss" press=dismiss
          button "Park and close" testId="park-and-dismiss" press=parkAndDismiss
          scroll id="dialog-scroll" scrollTop=dialogScroll testId="dialog-scroll" height=100
            box height=500
      button "Scroll and show alert" testId="scroll-then-show-alert" press=scrollThenShowAlert
      column id="alert" role="alertdialog" popover="manual" scrollTop=alertScroll testId="alert-scroll" height=100 overflow="auto"
        text "Alert" height=500 flex-shrink=0
        button "Close" popovertarget="alert" popovertargetaction="hide"
`;

async function withPage(run, agent = true) {
  const temp = mkdtempSync(resolve(tmpdir(), 'exact-wasm-document-scroll-'));
  let browser, server;
  try {
    const entry = resolve(temp, 'app.contract'), plan = resolve(temp, 'app.plan');
    writeFileSync(entry, source);
    const compile = spawnSync(compiler, ['build', entry, '-o', plan], { cwd: root, encoding: 'utf8' });
    expect(compile.status, compile.error?.message ?? compile.stderr).toBe(0);
    server = Bun.serve({ port: 0, hostname: '127.0.0.1', async fetch(request) {
      const path = new URL(request.url).pathname;
      const file = Bun.file(path === '/__plan' ? plan : resolve(dist, '.' + (path === '/' ? '/index.html' : path)));
      return await file.exists() ? new Response(file) : new Response(null, { status: 404 });
    } });
    browser = await suiteBrowser();
    const page = await browser.newPage({ viewport: { width: 400, height: 600 } });
    await page.goto(new URL(agent ? '?agent=1' : '/', server.url).href, { waitUntil: 'commit' });
    await page.waitForFunction(() => document.getElementById('exact-root')?.dataset.bootMs != null, null, { timeout: 30000 });
    await page.evaluate(async () => {
      await globalThis.exact.ready;
      const response = await fetch('/__plan');
      if (!response.ok) throw new Error(`The scroll plan could not be loaded (${response.status})`);
      await globalThis.exact.reload(new Uint8Array(await response.arrayBuffer()), true);
      await globalThis.exact.agentSettled?.({ op: 'clock', settle: true });
    });

    // A real pointer tap could reveal an offscreen button before running its action.
    const press = id => page.getByTestId(id).evaluate(button => button.click());
    await run(page, press);
  } finally {
    await browser?.close();
    server?.stop(true);
    rmSync(temp, { recursive: true, force: true });
  }
}

check('wasm scrollBy clamps document and child scrolls and runs before a following modal command', () =>
  withPage(async (page, press) => {
    const offsets = () => page.evaluate(() => ({
      x: scrollX,
      y: scrollY,
      child: document.getElementById('child').scrollTop,
    }));
    const travel = () => page.evaluate(() => {
      const port = document.scrollingElement;
      return { x: port.scrollWidth - port.clientWidth, y: port.scrollHeight - port.clientHeight };
    });

    expect(await travel()).toEqual({ x: 0, y: 0 });
    await press('down');
    expect(await offsets()).toEqual({ x: 0, y: 0, child: 0 });

    await press('child-down');
    expect(await offsets()).toEqual({ x: 0, y: 0, child: 80 });
    await press('show');
    expect(await offsets()).toEqual({ x: 50, y: 200, child: 80 });
    await press('nonfinite');
    expect(await offsets()).toEqual({ x: 50, y: 250, child: 80 });

    const end = await travel();
    expect(end.x).toBeGreaterThan(50);
    expect(end.y).toBeGreaterThan(250);
    await press('bottom');
    expect(await offsets()).toEqual({ ...end, child: 80 });
    await press('top');
    expect(await offsets()).toEqual({ x: 0, y: 0, child: 80 });

    await press('down-then-modal');
    expect(await page.getByTestId('dialog').evaluate(dialog => dialog.open)).toBe(true);
    await press('dismiss');
    expect(await page.getByTestId('dialog').evaluate(dialog => dialog.open)).toBe(false);
    expect(await offsets()).toEqual({ x: 0, y: 200, child: 80 });

    const { lines } = await page.evaluate(() => globalThis.exact.agentSettled({ op: 'logs' }));
    expect(lines.filter(line => line.includes('scrollBy') && line.includes('refused'))).toEqual([]);
  }), 60000);

check('wasm scrollBy releases a fragment held while an image loads', () =>
  withPage(async (page, press) => {
    const imageReady = Promise.withResolvers();
    await page.route('**/pending.png', async route => {
      await imageReady.promise;
      await route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>' });
    });
    try {
      await press('post');
      await page.waitForFunction(() => document.activeElement?.id === 'comments', null, { timeout: 5000 });
      const image = page.getByTestId('pending');
      expect(await image.evaluate(el => el.complete)).toBe(false);
      await image.evaluate(el => {
        globalThis.imageLoaded = new Promise(done => el.addEventListener('load', done, { once: true }));
      });
      const fragmentY = await page.evaluate(() => scrollY);
      expect(fragmentY).toBeGreaterThan(0);
      await press('continue');
      expect(await page.evaluate(() => scrollY)).toBe(fragmentY + 200);
      imageReady.resolve();
      await page.evaluate(() => globalThis.imageLoaded);
      expect(await page.evaluate(() => scrollY)).toBe(fragmentY + 200);
    } finally {
      imageReady.resolve();
    }
  }), 60000);

check('wasm keyed reveals and relative scrolls run in authored order', () =>
  withPage(async (page, press) => {
    const port = page.getByTestId('rows');
    const settle = () => page.evaluate(() => globalThis.exact.agentSettled({ op: 'clock', settle: true }));
    await press('show');
    await press('scroll-then-reveal-row');
    expect(await port.evaluate(el => el.scrollTop)).toBe(1600);
    await settle();
    await press('scroll-then-reveal-row');
    expect(await port.evaluate(el => el.scrollTop)).toBe(1600);
    await port.evaluate(el => { el.scrollTop = 0; });
    await settle();
    await press('reveal-row-then-scroll');
    expect(await port.evaluate(el => el.scrollTop)).toBe(1700);
    await settle();
    expect(await port.evaluate(el => el.scrollTop)).toBe(1700);
  }), 60000);

check('wasm focus actions observe the preceding relative scroll and take precedence over autofocus', () =>
  withPage(async (page, press) => {
    await press('show');
    const port = page.getByTestId('rows');
    await press('scroll-then-focus');
    expect(await port.evaluate(el => el.scrollTop)).toBe(0);
    expect(await page.evaluate(() => document.activeElement?.id)).toBe('field');
    expect(await page.getByTestId('autofocus-count').textContent()).toBe('0');
  }), 60000);

check('wasm orders relative scrolls and keyed reveals from two timers in one advance', () =>
  withPage(async (page, press) => {
    await press('show');
    const { clock } = await page.evaluate(() => globalThis.exact.agentSettled({ op: 'clock', land: true }));
    await press('schedule-scroll-and-reveal');
    await page.evaluate(to => globalThis.exact.agentSettled({ op: 'clock', to }), clock + 20);
    expect(await page.getByTestId('rows').evaluate(el => el.scrollTop)).toBe(1600);
  }), 60000);

check('a deferred wasm reveal identifies its list before the next timer renames it', () =>
  withPage(async (page, press) => {
    await press('show');
    const { clock } = await page.evaluate(() => globalThis.exact.agentSettled({ op: 'clock', land: true }));
    await press('schedule-rename');
    await page.evaluate(to => globalThis.exact.agentSettled({ op: 'clock', to }), clock + 30);
    const port = page.getByTestId('rows');
    expect(await port.getAttribute('id')).toBe('renamed');
    expect(await port.evaluate(el => el.scrollTop)).toBe(1600);
  }), 60000);

check('a keyed wasm reveal of an aligned row supersedes a pending smooth relative scroll', () =>
  withPage(async (page, press) => {
    await press('show');
    const port = page.getByTestId('rows');
    await port.evaluate(el => {
      el.style.scrollBehavior = 'smooth';
      const child = document.getElementById('child');
      child.style.scrollBehavior = 'smooth';
      globalThis.witnessScroll = new Promise(done => child.addEventListener('scrollend', done, { once: true }));
      // Start both smooth scrolls in the same task and let the independent one finish.
      child.scrollBy(0, 100);
      document.querySelector('[data-testid="smooth-relative-then-reveal"]').click();
    });
    await page.evaluate(() => globalThis.witnessScroll);
    expect(await port.evaluate(el => el.scrollTop)).toBe(0);
  }, false), 60000);

check('wasm relative scrolling supersedes a smooth keyed reveal in the same list', () =>
  withPage(async (page, press) => {
    await press('show');
    await page.evaluate(async () => {
      const { ask } = await import('/glue.js');
      globalThis.revealStatus = () => ask({ op: 'state' }).scrollIntoView?.at(-1)?.status;
    });
    await press('smoothly-reveal-then-scroll');
    const result = await page.waitForFunction(() => {
      const status = globalThis.revealStatus();
      return status && status !== 'pending' ? status : false;
    }, null, { timeout: 5000 });
    expect(await result.jsonValue()).toBe('cancelled');
    expect(await page.getByTestId('rows').evaluate(el => el.scrollTop)).toBe(100);
  }, false), 60000);

check('a wasm reveal leaves fragment navigation started by a later modal focus action in place', () =>
  withPage(async (page, press) => {
    await press('reveal-then-navigate');
    await page.waitForFunction(() => document.activeElement?.id === 'comments', null, { timeout: 5000 });
    expect(await page.getByTestId('continue').evaluate(() => {
      const comments = document.getElementById('comments');
      return { top: comments.getBoundingClientRect().top, focused: document.activeElement === comments };
    })).toEqual({ top: 0, focused: true });
  }), 60000);

check('wasm modal focus actions run before subsequent commands when a scroll precedes the first open', () =>
  withPage(async (page, press) => {
    const scheme = () => page.evaluate(() => document.documentElement.style.colorScheme);
    const focusCount = () => page.getByTestId('dialog-focus-count').textContent();
    await press('show');
    await press('scroll-then-show-then-dark');
    expect(await focusCount()).toBe('1');
    expect(await scheme()).toBe('dark');
    expect(await page.getByTestId('dialog-scroll').evaluate(el => el.scrollTop)).toBe(380);
    await press('dismiss');
    expect(await page.evaluate(() => scrollY)).toBe(300);
  }), 60000);

check('wasm applies authored offsets when a relative scroll precedes opening an alertdialog popover', () =>
  withPage(async (page, press) => {
    await press('show');
    await press('scroll-then-show-alert');
    expect(await page.getByTestId('alert-scroll').evaluate(el => el.scrollTop)).toBe(300);
  }), 60000);

check('wasm applies a dialog offset before its opening blurs the previous input', () =>
  withPage(async (page, press) => {
    await press('show');
    await page.getByTestId('outgoing').focus();
    await press('open-from-blur');
    expect(await page.getByTestId('dialog').evaluate(el => el.open)).toBe(true);
    expect(await page.getByTestId('dialog-scroll').evaluate(el => el.scrollTop)).toBe(380);
  }), 60000);

check('wasm close reaches an open modal parked by the same action', () =>
  withPage(async (page, press) => {
    await press('show-then-dark');
    expect(await page.getByTestId('dialog-scroll').evaluate(el => el.scrollTop)).toBe(380);
    const dialog = page.getByTestId('dialog');
    expect(await dialog.evaluate(el => el.matches(':modal'))).toBe(true);
    await press('park-and-dismiss');
    expect(await dialog.evaluate(el => ({
      parked: el.closest('[data-exact-portals]') !== null,
      modal: el.matches(':modal'),
      open: el.open,
    }))).toEqual({ parked: true, modal: false, open: false });
  }), 60000);
