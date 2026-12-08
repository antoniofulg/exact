// @ref LLP 1094.002 D1–D4, D6, D7 — end-to-end browser verification of custom
// `DataTransfer(type=, data=)`, `dropAccept`, `dropReject`, `e.types`,
// `e.items`, single-owner verdicts, nested `dropAccept` hover chains, and
// release-time binding-flip refusal (including native field protection) on both
// `web-js` and WASM backends across Chromium, Firefox, and WebKit.
import { afterAll, beforeAll, expect } from 'bun:test';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { browserMissing } from '../../../scripts/agent-playwright.mjs';
import { chromium, suiteBrowser } from '../../../scripts/agent-launch.mjs';
import { need } from '../../../scripts/coverage.mjs';
import { webCompiler } from '../../web-js/module.mjs';

const root = resolve(import.meta.dir, '../../..');
const wasmDist = process.env.EXACT_WEB_DIST;
const APP = `component App
  state log = ""
  state rejected = ["1002"]
  state childAccept = "x-exact/other"
  state fieldAccept = "text/plain"
  state enterRefuseAccept = "text/plain"
  state overRefuseAccept = "text/plain"
  state showRetireZone = true
  state showSelfRetire = true
  state shiftPad = 0
  state kelvinAccept = "x-exact/K"
  state fieldValue = "kept"
  state plainValue = ""
  action started(e: DragEvent)
    log = \`\${log}start:\${e.types.length}:\${e.items.length};\`
  action ended(e: DragEvent)
    log = \`\${log}end:\${e.dropEffect}:\${e.types.length}:\${e.items.length};\`
  action entered(who: string, e: DragEvent)
    log = \`\${log}enter:\${who}:\${e.types.join(",")};\`
  action left(who: string, e: DragEvent)
    log = \`\${log}leave:\${who}:\${e.types.join(",")};\`
  action dropped(who: string, e: DragEvent)
    let first = match e.items.at(0) { case some(it) => \`\${it.index}:\${it.type}=\${it.data}\`, case none => "none" }
    let fileSuffix = match e.files.at(0) { case some(f) => \`:file=\${f.path}\`, case none => "" }
    log = \`\${log}drop:\${who}:\${e.types.join(",")}:[\${first}]:\${e.text}\${fileSuffix};\`
  action allowChild
    childAccept = "x-exact/landmark"
  action refuseField
    fieldAccept = "none"
  action refuseEnterField(e: DragEvent)
    enterRefuseAccept = "none"
    log = \`\${log}enter-refuse:\${e.types.join(",")};\`
  action refuseOverZone(e: DragEvent)
    overRefuseAccept = "none"
    log = \`\${log}over-refuse:\${e.dropEffect}:\${e.types.join(",")};\`
  action hideRetire
    showRetireZone = false
  action dropSelfRetire(e: DragEvent)
    showSelfRetire = false
    log = \`\${log}drop:self-retire:\${e.text};\`
  action enterShiftChild(e: DragEvent)
    shiftPad = 40
    log = \`\${log}shift-child-enter:\${round(e.offsetX)};\`
  action enterShiftAnc(e: DragEvent)
    log = \`\${log}shift-anc-enter:\${round(e.offsetX)};\`
  action leaveShiftAnc(e: DragEvent)
    log = \`\${log}shift-anc-leave:\${round(e.offsetX)};\`
  action dropShiftChild(e: DragEvent)
    log = \`\${log}shift-child-drop:\${round(e.offsetX)};\`
  action editField(v: string)
    fieldValue = v
  action editPlain(v: string)
    plainValue = v
  view
    column padding=20 row-gap=12 width=640
      row column-gap=8
        button "Allow Child" testId="allow-child" press=allowChild
        button "Refuse Field" testId="refuse-field" press=refuseField
      row column-gap=12
        row testId="card-ok" draggable=true dataTransfer=DataTransfer(type="x-exact/landmark", data="1001") dragstart=started dragend=ended padding=12 width=160 height=48
          text "Landmark 1001"
        row testId="card-rej" draggable=true dataTransfer=DataTransfer(type="x-exact/landmark", data="1002") dragstart=started dragend=ended padding=12 width=160 height=48
          text "Landmark 1002"
        row testId="card-empty" draggable=true dataTransfer=DataTransfer(type="x-exact/tag", data="") dragstart=started dragend=ended padding=12 width=160 height=48
          text "Empty Tag"
        row testId="card-text" draggable=true dataTransfer=DataTransfer(text="intruder") dragstart=started dragend=ended padding=12 width=120 height=48
          text "Plain Text"
      row testId="parent" drop=dropped("parent") dropAccept="x-exact/landmark" dropReject=rejected dragenter=entered("parent") dragleave=left("parent") width=420 height=120
        column testId="child" drop=dropped("child") dropAccept=childAccept dragenter=entered("child") dragleave=left("child") width=200 height=120
          text "Inner Zone"
      row column-gap=12
        column testId="tag-zone" drop=dropped("tag") dropAccept="x-exact/tag" dragenter=entered("tag") dragleave=left("tag") width=200 height=60
          text "Tag Zone"
        input type="text" value=fieldValue input=editField aria-label="Own Drop Field" testId="own-field" drop=dropped("field") dropAccept=fieldAccept dragenter=entered("field") dragleave=left("field") width=200 height=40
      column testId="field-ancestor" drop=dropped("ancestor") dropAccept="x-exact/landmark" dropReject=rejected dragenter=entered("ancestor") dragleave=left("ancestor") padding=8 width=300 height=60
        input type="text" value=plainValue input=editPlain aria-label="Nested Plain Field" testId="plain-field" width=240 height=36
      row column-gap=8
        input type="text" value="" input=editPlain aria-label="Startup Refusing Field" testId="startup-none-field" drop=dropped("startup") dropAccept="none" width=240 height=36
        input type="text" value="" input=editPlain aria-label="Startup Image Field" testId="startup-mime-field" drop=dropped("startup-mime") dropAccept="image/png" width=240 height=36
      row column-gap=8
        column testId="startup-file-blocker" drop=dropped("blocked") dropAccept="none" width=240 height=40
          input type="file" aria-label="Blocked File Picker" testId="startup-file-input" width=220 height=36
        input type="text" value="" input=editPlain aria-label="Startup Enter Refusal Field" testId="startup-enter-refuse" drop=dropped("enter-refuse") dropAccept=enterRefuseAccept dragenter=refuseEnterField width=240 height=36
      row column-gap=8
        row testId="card-file" draggable=true dataTransfer=DataTransfer(files=["assets/sample.txt"]) dragstart=started dragend=ended width=110 height=32
          text "Shipped File"
        column testId="startup-url-zone" drop=dropped("url-only") dropAccept="text/uri-list" width=110 height=32
          text "URL Only"
        column testId="startup-files-zone" drop=dropped("files-only") dropAccept="files" width=110 height=32
          text "Files Only"
        column testId="startup-kelvin-zone" drop=dropped("kelvin") dropAccept=kelvinAccept width=110 height=32
          text "Kelvin"
        row testId="self-card" draggable=true dataTransfer=DataTransfer(text="self") dragstart=started dragend=ended drop=dropped("self") dropAccept="text/plain" width=110 height=32
          text "Self Card"
      row column-gap=8
        row testId="card-retire-file" draggable=true dataTransfer=DataTransfer(files=["assets/retire.txt"]) dragstart=started dragend=ended width=110 height=32
          text "Retire File"
        if showRetireZone
          column testId="startup-retire-zone" drop=dropped("retire-files") dropAccept="files" dragenter=entered("retire-files") dragleave=left("retire-files") width=110 height=32
            text "Retire Zone"
        button "Hide Retire" testId="hide-retire" press=hideRetire
        if showSelfRetire
          column testId="startup-self-retire" drop=dropSelfRetire dropAccept="text/plain" dragenter=entered("self-retire") dragleave=left("self-retire") width=110 height=32
            text "Self Retire"
        column testId="startup-over-refuse" drop=dropped("over-refuse") dropAccept=overRefuseAccept dragenter=entered("over-refuse") dragover=refuseOverZone dragleave=left("over-refuse") width=110 height=32
          text "Over Refuse"
      row testId="startup-shift-outer" drop=dropped("shift-outer") dropAccept="text/plain" width=260 height=32
        row testId="startup-shift-anc" padding-left=shiftPad dragenter=enterShiftAnc dragleave=leaveShiftAnc width=260 height=32
          column testId="startup-shift-child" drop=dropShiftChild dropAccept="text/plain" dragenter=enterShiftChild width=180 height=32
            text "Shift Child"
      text log testId="log"
`;

let dir, jsServer, wasmServer;
beforeAll(async () => {
  if (webCompiler().cmd === 'cargo') throw new Error('build the compiler first: cargo build -p exact-web-js');
  mkdirSync(resolve(root, 'target'), { recursive: true });
  dir = mkdtempSync(resolve(root, 'target/drag-accept-'));
  const id = wasmDist ? JSON.parse(readFileSync(resolve(wasmDist, 'exact.json'), 'utf8')).app.id : 'test.drag-accept';
  writeFileSync(resolve(dir, 'app.json'), JSON.stringify({ name: 'Drag accept', app: { id, name: 'Drag accept' }, host: { web: {} } }));
  mkdirSync(resolve(dir, 'assets'), { recursive: true });
  writeFileSync(resolve(dir, 'assets/sample.txt'), 'shipped sample\n');
  writeFileSync(resolve(dir, 'assets/retire.txt'), 'retired sample\n');
  writeFileSync(resolve(dir, 'app.contract'), APP);
  const jsDist = resolve(dir, 'dist');
  const build = Bun.spawn([process.execPath, 'host/web-js/build.mjs', 'drag-accept', '--out', jsDist, '--render', 'none'], {
    cwd: root, env: { ...process.env, EXACT_APP_DIR: dir }, stdout: 'pipe', stderr: 'pipe',
  });
  const [status, stdout, stderr] = await Promise.all([build.exited, new Response(build.stdout).text(), new Response(build.stderr).text()]);
  expect({ status, error: status ? stdout + stderr : '' }).toEqual({ status: 0, error: '' });
  const serve = (dist) => Bun.serve({ hostname: '127.0.0.1', port: 0, fetch(req) {
    const path = new URL(req.url).pathname;
    const file = path === '/__plan' ? resolve(jsDist, 'app.plan')
      : path === '/assets/sample.txt' ? resolve(dir, 'assets/sample.txt')
      : path === '/assets/retire.txt' ? resolve(dir, 'assets/retire.txt')
      : resolve(dist, path === '/' ? 'index.html' : path.slice(1));
    return existsSync(file) ? new Response(Bun.file(file)) : new Response('Not found', { status: 404 });
  } });
  jsServer = serve(jsDist);
  if (wasmDist) wasmServer = serve(wasmDist);
}, 120_000);
afterAll(() => { jsServer?.stop(true); wasmServer?.stop(true); if (dir) rmSync(dir, { recursive: true, force: true }); });

async function openApp(page, runtime) {
  if (runtime === 'wasm') {
    await page.goto(new URL('?agent', wasmServer.url).href);
    await page.waitForFunction(() => globalThis.exact?.reload && document.getElementById('exact-root')?.dataset.bootMs != null, null, { timeout: 10_000 });
    await page.evaluate(async () => {
      await exact.ready;
      await exact.reload(new Uint8Array(await (await fetch('/__plan')).arrayBuffer()), true);
    });
  } else {
    await page.goto(jsServer.url.href);
  }
  await page.locator('[data-testid="card-ok"]').waitFor();
  await page.waitForFunction(() => Boolean(globalThis.exact?.documents?.registerDrop && document.querySelector('[data-testid="parent"]')?.exactDrags && document.querySelector('[data-testid="own-field"]')?.exactDrop), null, { timeout: 10_000 });
}

const runtimes = [['js', null], ['wasm', wasmDist ? null : 'build a wasm dist and name it with EXACT_WEB_DIST']];
for (const [runtime, runtimeMissing] of runtimes) {
  for (const [engine, missing] of [['chromium', chromium().unavailable], ['firefox', await browserMissing('firefox')], ['webkit', await browserMissing('webkit')]]) {
    need(runtime === 'wasm' ? 'fixture' : engine, runtimeMissing || missing)(`${engine} (${runtime}): custom DataTransfer(type=, data=), dropAccept, dropReject, binding-flip refusal, and empty data="" work end-to-end`, async () => {
      const browser = await suiteBrowser(engine);
      try {
        const page = await browser.newPage({ viewport: { width: 800, height: 700 } });
        const dragWaypoints = async (fromId, waypoints, clickFirst = null, beforeDrop = null) => {
          await openApp(page, runtime);
          if (clickFirst) await page.locator(`[data-testid="${clickFirst}"]`).click();
          const a = await page.locator(`[data-testid="${fromId}"]`).boundingBox();
          const pts = [];
          for (const [id, ox, oy] of waypoints) {
            const b = await page.locator(`[data-testid="${id}"]`).boundingBox();
            pts.push([ox == null ? b.x + b.width / 2 : b.x + ox, oy == null ? b.y + b.height / 2 : b.y + oy]);
          }
          await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2);
          await page.mouse.down();
          for (const [tx, ty] of pts) {
            await page.mouse.move(tx, ty, { steps: 10 });
          }
          if (beforeDrop) await beforeDrop();
          await page.mouse.up();
          await page.waitForTimeout(250);
          return page.locator('[data-testid="log"]').textContent();
        };
        const dragBetween = (fromId, toId, clickFirst = null, offset = null, beforeDrop = null) =>
          dragWaypoints(fromId, [[toId, offset?.[0] ?? null, offset?.[1] ?? null]], clickFirst, beforeDrop);

        // 1. Custom-only drag 1001 dropped on parent (right half, never crossing child): accepted, delivers e.types and e.items[0].
        expect(await dragWaypoints('card-ok', [['card-empty', 140, 24], ['parent', 320, 60]])).toBe(
          'start:0:0;enter:parent:x-exact/landmark;drop:parent:x-exact/landmark:[0:x-exact/landmark=1001]:;end:copy:0:0;',
        );

        // 2. Dragging onto parent, into refusing child, then back onto parent right half: parent enters, leaves over child, re-enters, and drops.
        expect(await dragWaypoints('card-ok', [['card-empty', 140, 24], ['parent', 320, 60], ['child', null, null], ['parent', 320, 60]])).toBe(
          'start:0:0;enter:parent:x-exact/landmark;leave:parent:x-exact/landmark;enter:parent:x-exact/landmark;drop:parent:x-exact/landmark:[0:x-exact/landmark=1001]:;end:copy:0:0;',
        );

        // 3. Rejected custom drag 1002 dropped on parent: refused (dropReject), no enter/drop, dragend gets none!
        expect(await dragWaypoints('card-rej', [['card-empty', 140, 24], ['parent', 320, 60]])).toBe(
          'start:0:0;end:none:0:0;',
        );

        // 4. Matching parent above refusing child: releasing on child delivers nothing; dragend gets none!
        expect(await dragBetween('card-ok', 'child')).toBe(
          'start:0:0;end:none:0:0;',
        );

        // 5. Child flipped to accept x-exact/landmark: child wins (parent does not enter!).
        expect(await dragBetween('card-ok', 'child', 'allow-child')).toBe(
          'start:0:0;enter:child:x-exact/landmark;drop:child:x-exact/landmark:[0:x-exact/landmark=1001]:;end:copy:0:0;',
        );

        // 6. Custom-only drag with empty data="": still liftable and delivered with items[0].data === "".
        expect(await dragWaypoints('card-empty', [['parent', 320, 60], ['tag-zone', null, null]])).toBe(
          'start:0:0;enter:tag:x-exact/tag;drop:tag:x-exact/tag:[0:x-exact/tag=]:;end:copy:0:0;',
        );

        // 7. Release-time binding flip on an own-drop text field (D3, D6): hover sees copy, binding flips to
        //    dropAccept="none" inside `window` capture `drop` (strictly before `document` capture `drop`, with
        //    guaranteed zero intervening `dragover` events across Chromium/Firefox/WebKit) -> single-owner drop
        //    sets dropEffect="none", dispatches no drop, fires dragleave, reports dragend.dropEffect === "none"
        //    (including WebKit JS and WASM), and keeps native field value intact.
        let dragoversAfterFlip = -1;
        const flippedLog = await dragWaypoints(
          'card-text',
          [['parent', 320, 60], ['own-field', null, null]],
          null,
          async () => {
            await page.evaluate(() => {
              window.__oversAfterFlip = 0;
              let flipped = false;
              const onOver = () => { if (flipped) window.__oversAfterFlip++; };
              document.addEventListener('dragover', onOver, true);
              window.addEventListener('drop', () => {
                document.querySelector('[data-testid="refuse-field"]')?.click();
                flipped = true;
              }, { capture: true, once: true });
              window.addEventListener('dragend', () => {
                document.removeEventListener('dragover', onOver, true);
              }, { capture: true, once: true });
            });
          },
        );
        dragoversAfterFlip = await page.evaluate(() => window.__oversAfterFlip);
        expect(dragoversAfterFlip).toBe(0);
        expect(flippedLog).toBe('start:0:0;enter:field:text/plain;leave:field:text/plain;end:none:0:0;');
        expect(await page.locator('[data-testid="own-field"]').inputValue()).toBe('kept');

        // 8. External mixed text/plain + x-exact/landmark drag over an <input> inside an explicit ancestor with
        //    dropAccept="x-exact/landmark" dropReject=["1002"] (D2, D4):
        //    - Rejected external value ("1002"): preserves native hover so Chromium/Firefox/WebKit insert text into
        //      <input> at release and dispatch no Exact `drop`.
        //    - Accepted external value ("1001"): ancestor claims release, blocks <input> insertion, and delivers
        //      [0:x-exact/landmark=1001].
        const externalDragToPlainField = async (customVal) => {
          await openApp(page, runtime);
          await page.evaluate((val) => {
            const fld = document.querySelector('[data-testid="plain-field"]');
            const top = Math.round(fld.getBoundingClientRect().top);
            const src = document.createElement('div');
            src.setAttribute('data-testid', 'ext-source');
            src.setAttribute('draggable', 'true');
            src.textContent = 'External';
            src.style.cssText = `position:fixed;left:480px;top:${top}px;width:100px;height:40px;background:#ccc;`;
            src.addEventListener('dragstart', (ev) => {
              ev.dataTransfer.effectAllowed = 'copy';
              ev.dataTransfer.setData('text/plain', 'inserted');
              ev.dataTransfer.setData('x-exact/landmark', val);
            });
            document.body.append(src);
          }, customVal);
          const srcBox = await page.locator('[data-testid="ext-source"]').boundingBox();
          const fldBox = await page.locator('[data-testid="plain-field"]').boundingBox();
          await page.mouse.move(srcBox.x + srcBox.width / 2, srcBox.y + srcBox.height / 2);
          await page.mouse.down();
          await page.mouse.move(fldBox.x + fldBox.width / 2, fldBox.y + fldBox.height / 2, { steps: 10 });
          await page.mouse.up();
          await page.waitForTimeout(250);
          return {
            log: await page.locator('[data-testid="log"]').textContent(),
            value: await page.locator('[data-testid="plain-field"]').inputValue(),
          };
        };
        const extRej = await externalDragToPlainField('1002');
        expect(extRej.value).toBe('inserted');
        expect(extRej.log).toBe('enter:ancestor:text/plain,x-exact/landmark;leave:ancestor:text/plain,x-exact/landmark;');
        const extOk = await externalDragToPlainField('1001');
        expect(extOk.value).toBe('');
        expect(extOk.log).toBe('enter:ancestor:text/plain,x-exact/landmark;drop:ancestor:text/plain,x-exact/landmark:[0:x-exact/landmark=1001]:;');

        // 8b. Loaded guard: hovering a draggable card over its own accepting drop target and flipping it to
        // `none` on `drop` (refused self-drop -> Cancel verdict) must dispatch no drop and report `dragend` `none`.
        await openApp(page, runtime);
        await page.evaluate(() => {
          window.addEventListener('drop', () => {
            document.querySelector('[data-testid="self-card"]')?.setAttribute('data-dropaccept', 'none');
          }, { capture: true, once: true });
        });
        const sc = await page.locator('[data-testid="self-card"]').boundingBox();
        await page.mouse.move(sc.x + 12, sc.y + sc.height / 2);
        await page.mouse.down();
        await page.mouse.move(sc.x + sc.width - 12, sc.y + sc.height / 2, { steps: 10 });
        await page.mouse.up();
        await page.waitForTimeout(250);
        expect(await page.locator('[data-testid="log"]').textContent()).toBe('start:0:0;end:none:0:0;');

        // 9. Startup window before `input-glue` / `documents-glue` finish loading: mounted own-drop fields
        // (`dropAccept="none"` and `dropAccept="image/png"`) must block dropped text both while pending and after load.
        const freshPage = await browser.newPage({ viewport: { width: 800, height: 800 } });
        let releaseDocs, releaseInput;
        const docsGate = new Promise((r) => { releaseDocs = r; });
        const inputGate = new Promise((r) => { releaseInput = r; });
        let gatedDocs = false;
        let retireFetches = 0;
        await freshPage.route('**/assets/retire.txt', async (route) => {
          retireFetches += 1;
          await route.continue();
        });
        await freshPage.route('**/*documents-glue*', async (route) => {
          gatedDocs = true;
          await docsGate;
          await route.continue();
        });
        if (runtime === 'wasm') {
          await freshPage.route('**/*input-glue*', async (route) => {
            await inputGate;
            await route.continue();
          });
        }
        try {
          if (runtime === 'wasm') {
            await freshPage.goto(new URL('?agent', wasmServer.url).href, { waitUntil: 'domcontentloaded' });
            await freshPage.waitForFunction(() => globalThis.exact?.reload && document.getElementById('exact-root')?.dataset.moduleReady === 'true', null, { timeout: 10_000 });
            await freshPage.evaluate(async () => {
              await exact.reload(new Uint8Array(await (await fetch('/__plan')).arrayBuffer()), true);
            });
          } else {
            await freshPage.goto(jsServer.url.href, { waitUntil: 'domcontentloaded' });
          }
          await freshPage.locator('[data-testid="startup-mime-field"]').waitFor({ state: 'visible', timeout: 10_000 });
          await freshPage.evaluate(() => {
            const src = document.createElement('div');
            src.id = 'startup-ext-src';
            src.draggable = true;
            src.textContent = 'sample';
            Object.assign(src.style, { position: 'fixed', top: '8px', right: '8px', width: '80px', height: '32px' });
            src.addEventListener('dragstart', (ev) => {
              ev.dataTransfer.effectAllowed = 'copy';
              ev.dataTransfer.setData('text/plain', 'startup-intruder');
            });
            document.body.appendChild(src);
          });
          expect(await freshPage.evaluate(() => Boolean(globalThis.exact?.documents?.registerDrop))).toBe(false);
          const dragStartup = async (testId) => {
            const s = await freshPage.locator('#startup-ext-src').boundingBox();
            const f = await freshPage.locator(`[data-testid="${testId}"]`).boundingBox();
            await freshPage.mouse.move(s.x + s.width / 2, s.y + s.height / 2);
            await freshPage.mouse.down();
            await freshPage.mouse.move(f.x + f.width / 2, f.y + f.height / 2, { steps: 10 });
            await freshPage.mouse.up();
            await freshPage.waitForTimeout(200);
            return freshPage.locator(`[data-testid="${testId}"]`).inputValue();
          };
          // Phase 1: neither input-glue (on WASM) nor documents-glue has loaded yet.
          expect(await dragStartup('startup-none-field')).toBe('');
          expect(await dragStartup('startup-mime-field')).toBe('');
          // A valid drop onto an enabled own-drop `dropAccept="text/plain"` field succeeds even before both glues load.
          expect(await dragStartup('own-field')).toBe('kept');
          expect(await freshPage.locator('[data-testid="log"]').textContent()).toContain('drop:field:text/plain:[none]:startup-intruder;');
          // A field whose `dragenter` flips `dropAccept` to `"none"` must run `dragenter`, refuse the drop,
          // keep its input empty, and report `dragend` `"none"` even while documents-glue (and input-glue) is pending.
          if (runtime === 'wasm') {
            await freshPage.waitForFunction(() => Boolean(globalThis.exact?.listenDragOut), null, { timeout: 10_000 });
          }
          const cardTextBox0 = await freshPage.locator('[data-testid="card-text"]').boundingBox();
          const enterRefuseBox = await freshPage.locator('[data-testid="startup-enter-refuse"]').boundingBox();
          const logBeforeEnterRefuse = await freshPage.locator('[data-testid="log"]').textContent();
          await freshPage.mouse.move(cardTextBox0.x + cardTextBox0.width / 2, cardTextBox0.y + cardTextBox0.height / 2);
          await freshPage.mouse.down();
          await freshPage.mouse.move(enterRefuseBox.x + enterRefuseBox.width / 2, enterRefuseBox.y + enterRefuseBox.height / 2, { steps: 10 });
          await freshPage.mouse.up();
          await freshPage.waitForTimeout(250);
          const enterRefuseDelta = (await freshPage.locator('[data-testid="log"]').textContent()).slice(logBeforeEnterRefuse.length);
          expect(enterRefuseDelta).toContain('enter-refuse:text/plain;');
          expect(enterRefuseDelta).not.toContain('drop:enter-refuse:');
          expect(enterRefuseDelta).toContain('end:none:0:0;');
          expect(await freshPage.locator('[data-testid="startup-enter-refuse"]').inputValue()).toBe('');
          // A target whose `dragover` flips `dropAccept` to `"none"` must run its hover frame `dragover`,
          // emit `dragleave`, refuse the drop, and report `dragend` `"none"` even while documents-glue is pending.
          const overRefuseBox = await freshPage.locator('[data-testid="startup-over-refuse"]').boundingBox();
          const logBeforeOverRefuse = await freshPage.locator('[data-testid="log"]').textContent();
          await freshPage.mouse.move(cardTextBox0.x + cardTextBox0.width / 2, cardTextBox0.y + cardTextBox0.height / 2);
          await freshPage.mouse.down();
          await freshPage.mouse.move(overRefuseBox.x + overRefuseBox.width / 2, overRefuseBox.y + overRefuseBox.height / 2, { steps: 10 });
          await freshPage.waitForTimeout(80);
          await freshPage.mouse.up();
          await freshPage.waitForTimeout(250);
          const overRefuseDelta = (await freshPage.locator('[data-testid="log"]').textContent()).slice(logBeforeOverRefuse.length);
          expect(overRefuseDelta).toContain('enter:over-refuse:text/plain;');
          expect(overRefuseDelta).toContain('over-refuse:copy:text/plain;');
          expect(overRefuseDelta).toContain('leave:over-refuse:text/plain;');
          expect(overRefuseDelta).not.toContain('drop:over-refuse:');
          expect(overRefuseDelta).toContain('end:none:0:0;');
          // Release-time newly-eligible child + non-dropAccept ancestor: child dragenter shifts layout by 40px,
          // yet child drop and ancestor enter/leave must preserve pre-shift offsets and exact enter->drop->leave order.
          await freshPage.evaluate(() => {
            const anc = document.querySelector('[data-testid="startup-shift-anc"]');
            const ch = document.querySelector('[data-testid="startup-shift-child"]');
            anc?.setAttribute('disabled', '');
            ch?.setAttribute('disabled', '');
            window.addEventListener('drop', () => {
              anc?.removeAttribute('disabled');
              ch?.removeAttribute('disabled');
            }, { capture: true, once: true });
          });
          const shiftBox = await freshPage.locator('[data-testid="startup-shift-child"]').boundingBox();
          const logBeforeShift = await freshPage.locator('[data-testid="log"]').textContent();
          await freshPage.mouse.move(cardTextBox0.x + cardTextBox0.width / 2, cardTextBox0.y + cardTextBox0.height / 2);
          await freshPage.mouse.down();
          await freshPage.mouse.move(shiftBox.x + 60, shiftBox.y + shiftBox.height / 2, { steps: 10 });
          await freshPage.mouse.up();
          await freshPage.waitForTimeout(250);
          const shiftDelta = (await freshPage.locator('[data-testid="log"]').textContent()).slice(logBeforeShift.length);
          expect(shiftDelta).toContain('shift-child-enter:60;shift-anc-enter:60;shift-child-drop:60;shift-anc-leave:60;');
          if (runtime === 'wasm') {
            // File picker `<input type="file">` inside `dropAccept="none"` must be blocked before glue loads (Chromium CDP file drop).
            if (engine === 'chromium') {
              const cdp = await freshPage.context().newCDPSession(freshPage);
              const fb = await freshPage.locator('[data-testid="startup-file-input"]').boundingBox();
              for (const type of ['dragEnter', 'dragOver', 'drop']) {
                await cdp.send('Input.dispatchDragEvent', { type, x: fb.x + fb.width / 2, y: fb.y + fb.height / 2, data: { items: [], files: [resolve(dir, 'app.json')], dragOperationsMask: 1 } });
              }
              expect(await freshPage.locator('[data-testid="startup-file-input"]').evaluate((el) => el.files.length)).toBe(0);
            }
            // Same-page Exact drag with release-time refusal while both glues are pending must report dragend `none`.
            await freshPage.waitForFunction(() => Boolean(globalThis.exact?.listenDragOut), null, { timeout: 10_000 });
            await freshPage.evaluate(() => {
              window.__startupFlipRan = false;
              window.addEventListener('drop', () => {
                window.__startupFlipRan = true;
                document.querySelector('[data-testid="own-field"]')?.setAttribute('data-dropaccept', 'none');
              }, { capture: true, once: true });
            });
            const cardTextBox = await freshPage.locator('[data-testid="card-text"]').boundingBox();
            const ownBox = await freshPage.locator('[data-testid="own-field"]').boundingBox();
            const logBeforeOwnFlip = await freshPage.locator('[data-testid="log"]').textContent();
            await freshPage.mouse.move(cardTextBox.x + cardTextBox.width / 2, cardTextBox.y + cardTextBox.height / 2);
            await freshPage.mouse.down();
            await freshPage.mouse.move(ownBox.x + ownBox.width / 2, ownBox.y + ownBox.height / 2, { steps: 10 });
            await freshPage.mouse.up();
            await freshPage.waitForTimeout(250);
            expect(await freshPage.evaluate(() => window.__startupFlipRan)).toBe(true);
            const ownFlipDelta = (await freshPage.locator('[data-testid="log"]').textContent()).slice(logBeforeOwnFlip.length);
            expect(ownFlipDelta).toContain('end:none:0:0;');
            expect(ownFlipDelta).not.toContain('drop:field:');
            // Restore own-field dropAccept for Phase 2.
            await freshPage.evaluate(() => {
              document.querySelector('[data-testid="own-field"]')?.setAttribute('data-dropaccept', 'text/plain');
            });

            // Invalid non-ASCII bound `dropAccept="x-exact/K"` (U+212A Kelvin sign) must refuse `x-exact/k` during startup.
            await freshPage.evaluate(() => {
              const src = document.createElement('div');
              src.id = 'startup-ext-k';
              src.draggable = true;
              src.textContent = 'k';
              Object.assign(src.style, { position: 'fixed', top: '88px', right: '8px', width: '80px', height: '32px' });
              src.addEventListener('dragstart', (ev) => {
                ev.dataTransfer.effectAllowed = 'copy';
                ev.dataTransfer.setData('x-exact/k', 'val');
              });
              document.body.appendChild(src);
            });
            const ks = await freshPage.locator('#startup-ext-k').boundingBox();
            const kz = await freshPage.locator('[data-testid="startup-kelvin-zone"]').boundingBox();
            await freshPage.mouse.move(ks.x + ks.width / 2, ks.y + ks.height / 2);
            await freshPage.mouse.down();
            await freshPage.mouse.move(kz.x + kz.width / 2, kz.y + kz.height / 2, { steps: 10 });
            await freshPage.mouse.up();
            await freshPage.waitForTimeout(200);
            expect(await freshPage.locator('[data-testid="log"]').textContent()).not.toContain('drop:kelvin:');

            // Same-page shipped-file drag while both glues are pending: refused by `text/uri-list`, delivered to `files`.
            const cardFileBox = await freshPage.locator('[data-testid="card-file"]').boundingBox();
            const urlZoneBox = await freshPage.locator('[data-testid="startup-url-zone"]').boundingBox();
            const logBeforeUrl = await freshPage.locator('[data-testid="log"]').textContent();
            await freshPage.mouse.move(cardFileBox.x + cardFileBox.width / 2, cardFileBox.y + cardFileBox.height / 2);
            await freshPage.mouse.down();
            await freshPage.mouse.move(urlZoneBox.x + urlZoneBox.width / 2, urlZoneBox.y + urlZoneBox.height / 2, { steps: 10 });
            await freshPage.mouse.up();
            await freshPage.waitForTimeout(250);
            const logAfterUrl = await freshPage.locator('[data-testid="log"]').textContent();
            expect(logAfterUrl.slice(logBeforeUrl.length)).toBe('start:0:0;end:none:0:0;');

            // Dropped shipped file on a target retired BEFORE documents-glue loads must claim the drop, fire
            // `dragleave` on retirement, and neither fetch nor mint a `doc:/` handle once glue loads.
            const cardRetireBox = await freshPage.locator('[data-testid="card-retire-file"]').boundingBox();
            const retireZoneBox = await freshPage.locator('[data-testid="startup-retire-zone"]').boundingBox();
            const logBeforeRetireDrop = await freshPage.locator('[data-testid="log"]').textContent();
            await freshPage.mouse.move(cardRetireBox.x + cardRetireBox.width / 2, cardRetireBox.y + cardRetireBox.height / 2);
            await freshPage.mouse.down();
            await freshPage.mouse.move(retireZoneBox.x + retireZoneBox.width / 2, retireZoneBox.y + retireZoneBox.height / 2, { steps: 10 });
            await freshPage.mouse.up();
            await freshPage.waitForTimeout(200);
            const retireDropDelta = (await freshPage.locator('[data-testid="log"]').textContent()).slice(logBeforeRetireDrop.length);
            expect(retireDropDelta).toContain('enter:retire-files:files,text/plain;');
            expect(retireDropDelta).toContain('end:copy:0:0;');
            const logBeforeHideRetire = await freshPage.locator('[data-testid="log"]').textContent();
            await freshPage.locator('[data-testid="hide-retire"]').click();
            await freshPage.locator('[data-testid="startup-retire-zone"]').waitFor({ state: 'detached', timeout: 5_000 });
            const retireLeaveDelta = (await freshPage.locator('[data-testid="log"]').textContent()).slice(logBeforeHideRetire.length);
            expect(retireLeaveDelta).toContain('leave:retire-files:files,text/plain;');

            // Successful zero-import WASM drop whose action removes its own target must NOT fire `dragleave`.
            const ssrBox = await freshPage.locator('[data-testid="startup-self-retire"]').boundingBox();
            const extBox = await freshPage.locator('#startup-ext-src').boundingBox();
            const logBeforeSelfRetire = await freshPage.locator('[data-testid="log"]').textContent();
            await freshPage.mouse.move(extBox.x + extBox.width / 2, extBox.y + extBox.height / 2);
            await freshPage.mouse.down();
            await freshPage.mouse.move(ssrBox.x + ssrBox.width / 2, ssrBox.y + ssrBox.height / 2, { steps: 10 });
            await freshPage.mouse.up();
            await freshPage.locator('[data-testid="startup-self-retire"]').waitFor({ state: 'detached', timeout: 5_000 });
            await freshPage.waitForTimeout(100);
            const selfRetireDelta = (await freshPage.locator('[data-testid="log"]').textContent()).slice(logBeforeSelfRetire.length);
            expect(selfRetireDelta).toContain('enter:self-retire:text/plain;');
            expect(selfRetireDelta).toContain('drop:self-retire:startup-intruder;');
            expect(selfRetireDelta).not.toContain('leave:self-retire:');

            const filesZoneBox = await freshPage.locator('[data-testid="startup-files-zone"]').boundingBox();
            const logBeforeFiles = await freshPage.locator('[data-testid="log"]').textContent();
            await freshPage.mouse.move(cardFileBox.x + cardFileBox.width / 2, cardFileBox.y + cardFileBox.height / 2);
            await freshPage.mouse.down();
            await freshPage.mouse.move(filesZoneBox.x + filesZoneBox.width / 2, filesZoneBox.y + filesZoneBox.height / 2, { steps: 10 });
            await freshPage.mouse.up();
            await freshPage.waitForTimeout(250);
            const logAfterFiles = await freshPage.locator('[data-testid="log"]').textContent();
            expect(logAfterFiles.slice(logBeforeFiles.length)).toContain('start:0:0;');
            expect(logAfterFiles.slice(logBeforeFiles.length)).toContain('end:copy:0:0;');

            // Rejected custom + text over nested field inside ancestor must still insert natively before input-glue loads.
            await freshPage.evaluate(() => {
              const src = document.createElement('div');
              src.id = 'startup-ext-rej';
              src.draggable = true;
              src.textContent = 'rej';
              Object.assign(src.style, { position: 'fixed', top: '48px', right: '8px', width: '80px', height: '32px' });
              src.addEventListener('dragstart', (ev) => {
                ev.dataTransfer.effectAllowed = 'copy';
                ev.dataTransfer.setData('text/plain', 'early-ok');
                ev.dataTransfer.setData('x-exact/landmark', '1002');
              });
              document.body.appendChild(src);
            });
            const rs = await freshPage.locator('#startup-ext-rej').boundingBox();
            const pf = await freshPage.locator('[data-testid="plain-field"]').boundingBox();
            await freshPage.mouse.move(rs.x + rs.width / 2, rs.y + rs.height / 2);
            await freshPage.mouse.down();
            await freshPage.mouse.move(pf.x + pf.width / 2, pf.y + pf.height / 2, { steps: 10 });
            await freshPage.mouse.up();
            await freshPage.waitForTimeout(200);
            expect(await freshPage.locator('[data-testid="plain-field"]').inputValue()).toBe('early-ok');

            // WASM zero-import startup checks while both input-glue and documents-glue remain gated:
            // (a) driver exactProbe receives preventDefault() on an accepting text/plain target,
            // (b) Cancel dragenter on an editable field beneath an unfiltered listener preserves dropEffect="copy",
            // (c) bound "none,text/plain" and >64 KiB custom payload both emit refusal journal diagnostics,
            // (d) hidden-MIME hover resolving to sample.pdf at release gives departing child and parent identical e.types.
            const wasmEarlyCheck = await freshPage.evaluate(() => {
              const own = document.querySelector('[data-testid="own-field"]');
              const dtProbe = new DataTransfer();
              dtProbe.effectAllowed = 'copy';
              dtProbe.setData('text/plain', 'probe');
              const probeEv = new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: dtProbe });
              probeEv.exactProbe = true;
              own.dispatchEvent(probeEv);

              // Mixed image/png + text exactProbe over an editable field inside dropAccept="image/png" must report Copy.
              const pngZone = document.createElement('div');
              pngZone.setAttribute('data-dropaccept', 'image/png');
              pngZone.exactDrop = { allowed: () => true, capture: () => '1,1' };
              const pngField = document.createElement('input');
              pngZone.appendChild(pngField);
              document.body.appendChild(pngZone);
              const dtPngProbe = new DataTransfer();
              dtPngProbe.effectAllowed = 'copy';
              dtPngProbe.items.add(new File([], 'sample.png', { type: 'image/png' }));
              dtPngProbe.setData('text/plain', 'caption');
              const pngProbeEv = new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: dtPngProbe });
              pngProbeEv.exactProbe = true;
              pngField.dispatchEvent(pngProbeEv);
              const pngProbeResult = { prevented: pngProbeEv.defaultPrevented, verdict: pngProbeEv.exactProbeVerdict };
              pngZone.remove();

              // Cancel dropEffect preservation over a native input beneath an unfiltered dragenter listener.
              const cancelWrap = document.createElement('div');
              const cancelInput = document.createElement('input');
              cancelWrap.appendChild(cancelInput);
              document.body.appendChild(cancelWrap);
              let cancelEntered = false;
              cancelWrap.exactEarlyDrags = {
                allowed: () => true,
                capture: () => '1,1',
                kinds: new Map([['dragenter', () => { cancelEntered = true; }]]),
              };
              const dtCancel = new DataTransfer();
              dtCancel.setData('text/plain', 'plain');
              const cancelEv = new DragEvent('dragenter', { bubbles: true, cancelable: true, dataTransfer: dtCancel });
              Object.defineProperty(cancelEv, 'dataTransfer', {
                value: {
                  types: ['text/plain'],
                  items: [{ kind: 'string', type: 'text/plain' }],
                  effectAllowed: 'copy',
                  dropEffect: 'copy',
                },
              });
              cancelInput.dispatchEvent(cancelEv);
              const cancelResult = { entered: cancelEntered, prevented: cancelEv.defaultPrevented, dropEffect: cancelEv.dataTransfer.dropEffect };
              document.dispatchEvent(new DragEvent('dragend', { bubbles: true, cancelable: true }));
              cancelWrap.remove();

              // Release-time e.types parity on departing image/* child + unfiltered parent when sample.pdf resolves.
              const par = document.createElement('div');
              const ch = document.createElement('div');
              ch.setAttribute('data-dropaccept', 'image/*');
              par.appendChild(ch);
              document.body.appendChild(par);
              const leaveLog = [];
              par.exactEarlyDrags = {
                allowed: () => true,
                capture: () => '2,2',
                kinds: new Map([
                  ['dragenter', () => {}],
                  ['dragleave', (e) => leaveLog.push(['parent', e.exactTypes])],
                ]),
              };
              ch.exactDrop = { allowed: () => true, capture: () => '2,2' };
              ch.exactEarlyDrags = {
                allowed: () => true,
                capture: () => '2,2',
                kinds: new Map([
                  ['dragenter', () => {}],
                  ['dragleave', (e) => leaveLog.push(['child', e.exactTypes])],
                ]),
              };
              const enterHidden = new DragEvent('dragenter', { bubbles: true, cancelable: true });
              Object.defineProperty(enterHidden, 'dataTransfer', {
                value: { types: ['Files'], items: [{ kind: 'file', type: '' }], files: [], effectAllowed: 'copy', dropEffect: 'none' },
              });
              ch.dispatchEvent(enterHidden);
              const dropPdf = new DragEvent('drop', { bubbles: true, cancelable: true });
              const samplePdf = { name: 'sample.pdf', type: 'application/pdf' };
              Object.defineProperty(dropPdf, 'dataTransfer', {
                value: {
                  types: ['Files'],
                  items: [{ kind: 'file', type: 'application/pdf', getAsFile: () => samplePdf }],
                  files: [samplePdf],
                  effectAllowed: 'copy',
                  dropEffect: 'copy',
                },
              });
              ch.dispatchEvent(dropPdf);
              par.remove();

              // Held dragenter on a second drag is dropped if the pending drop flips dropAccept="none" before settling.
              const heldEl = document.createElement('div');
              heldEl.setAttribute('data-dropaccept', 'text/plain,files');
              Object.assign(heldEl.style, { position: 'fixed', top: '8px', left: '8px', width: '80px', height: '40px', zIndex: '99999' });
              const heldLog = [];
              heldEl.exactDrop = { allowed: () => true, capture: () => '3,3' };
              heldEl.exactEarlyDrags = {
                allowed: () => true,
                capture: () => '3,3',
                kinds: new Map([
                  ['dragenter', () => heldLog.push('enter')],
                  ['dragleave', () => heldLog.push('leave')],
                ]),
              };
              document.body.appendChild(heldEl);
              const aTxt = { name: 'a.txt', type: 'text/plain' };
              const dtH1 = { types: ['Files', 'text/plain'], items: [{ kind: 'file', type: 'text/plain', getAsFile: () => aTxt }, { kind: 'string', type: 'text/plain' }], files: [aTxt], effectAllowed: 'copy', dropEffect: 'copy', getData: () => 'first' };
              const hEnter1 = new DragEvent('dragenter', { bubbles: true, cancelable: true, clientX: 20, clientY: 20 });
              Object.defineProperty(hEnter1, 'dataTransfer', { value: dtH1 });
              heldEl.dispatchEvent(hEnter1);
              const hDrop1 = new DragEvent('drop', { bubbles: true, cancelable: true, clientX: 20, clientY: 20 });
              Object.defineProperty(hDrop1, 'dataTransfer', { value: dtH1 });
              heldEl.dispatchEvent(hDrop1);
              hDrop1.exactTaken = true;
              hDrop1.exactWaits?.();
              const hEnter2 = new DragEvent('dragenter', { bubbles: true, cancelable: true, clientX: 20, clientY: 20 });
              Object.defineProperty(hEnter2, 'dataTransfer', { value: { types: ['text/plain'], items: [{ kind: 'string', type: 'text/plain' }], effectAllowed: 'copy', dropEffect: 'none' } });
              heldEl.dispatchEvent(hEnter2);
              heldEl.setAttribute('data-dropaccept', 'none');
              hDrop1.exactLands?.();
              heldEl.remove();

              // Bound "none,text/plain" refusal diagnostic + >64 KiB custom payload diagnostic.
              const bad = document.createElement('div');
              bad.setAttribute('data-dropaccept', 'none,text/plain');
              bad.exactDrop = { allowed: () => true, capture: () => '1,1' };
              document.body.appendChild(bad);
              const badEv = new DragEvent('dragover', { bubbles: true, cancelable: true });
              Object.defineProperty(badEv, 'dataTransfer', {
                value: { types: ['text/plain'], items: [{ kind: 'string', type: 'text/plain' }], effectAllowed: 'copy', dropEffect: 'none' },
              });
              bad.dispatchEvent(badEv);
              bad.remove();

              const customZone = document.querySelector('[data-testid="parent"]');
              const bigDrop = new DragEvent('drop', { bubbles: true, cancelable: true });
              const bigPayload = 'x'.repeat(65537);
              Object.defineProperty(bigDrop, 'dataTransfer', {
                value: {
                  types: ['x-exact/landmark'],
                  items: [{ kind: 'string', type: 'x-exact/landmark' }],
                  files: [],
                  effectAllowed: 'copy',
                  dropEffect: 'copy',
                  getData: (t) => (t === 'x-exact/landmark' ? bigPayload : ''),
                },
              });
              customZone.dispatchEvent(bigDrop);

              // Field-yielding mixed text + lone-surrogate custom drop over nested plain-field still logs Unicode refusal,
              // even when String.prototype.isWellFormed is unavailable.
              const plainFieldEl = document.querySelector('[data-testid="plain-field"]');
              const origIsWellFormed = String.prototype.isWellFormed;
              const fieldBadDrop = new DragEvent('drop', { bubbles: true, cancelable: true });
              Object.defineProperty(fieldBadDrop, 'dataTransfer', {
                value: {
                  types: ['text/plain', 'x-exact/landmark'],
                  items: [{ kind: 'string', type: 'text/plain' }, { kind: 'string', type: 'x-exact/landmark' }],
                  files: [],
                  effectAllowed: 'copy',
                  dropEffect: 'copy',
                  getData: (t) => (t === 'x-exact/landmark' ? '\uD800' : 'native-keep'),
                },
              });
              try {
                delete String.prototype.isWellFormed;
                plainFieldEl.dispatchEvent(fieldBadDrop);
              } finally {
                if (origIsWellFormed) String.prototype.isWellFormed = origIsWellFormed;
              }
              return { probePrevented: probeEv.defaultPrevented, probeVerdict: probeEv.exactProbeVerdict, pngProbeResult, cancelResult, leaveLog, heldLog, fieldBadPrevented: fieldBadDrop.defaultPrevented };
            });
            expect(wasmEarlyCheck.probePrevented).toBe(true);
            expect(wasmEarlyCheck.probeVerdict).toBe('copy');
            expect(wasmEarlyCheck.pngProbeResult).toEqual({ prevented: true, verdict: 'copy' });
            expect(wasmEarlyCheck.cancelResult).toEqual({ entered: true, prevented: false, dropEffect: 'copy' });
            expect(wasmEarlyCheck.leaveLog).toEqual([
              ['child', ['application/pdf', 'files']],
              ['parent', ['application/pdf', 'files']],
            ]);
            expect(wasmEarlyCheck.heldLog).toEqual(['enter']);
            expect(wasmEarlyCheck.fieldBadPrevented).toBe(false);

            // Phase 2 (WASM): documents-glue loads BEFORE input-glue; pending startup file drop resolves with a
            // `doc:/` handle, and own-drop field delivers its drop action without leaking native text into the input.
            releaseDocs();
            if (gatedDocs) {
              await freshPage.waitForFunction(() => Boolean(globalThis.exact?.documents?.registerDrop), null, { timeout: 10_000 });
            }
            await freshPage.waitForFunction(
              () => /drop:files-only:[^;]*:file=doc:\/[^;]+;/.test(document.querySelector('[data-testid="log"]')?.textContent ?? ''),
              null,
              { timeout: 10_000 },
            );
            const logAfterDocsLoad = await freshPage.locator('[data-testid="log"]').textContent();
            expect(retireFetches).toBe(0);
            expect(logAfterDocsLoad).not.toContain('drop:retire-files:');
            expect(logAfterDocsLoad).toContain('drop:files-only:files,text/plain:[none]::file=doc:/1/sample.txt;');
            expect(await dragStartup('startup-none-field')).toBe('');
            expect(await dragStartup('startup-mime-field')).toBe('');
            const logBeforePhase2Own = await freshPage.locator('[data-testid="log"]').textContent();
            expect(await dragStartup('own-field')).toBe('kept');
            const logAfterPhase2Own = await freshPage.locator('[data-testid="log"]').textContent();
            expect(logAfterPhase2Own.slice(logBeforePhase2Own.length)).toContain('drop:field:text/plain:[none]:startup-intruder;');

            // Phase 3 (WASM): input-glue finishes loading as well; read journal written during Phase 1 startup.
            releaseInput();
            const startupLogs = await freshPage.evaluate(async () => {
              const reply = await exact.agent({ op: 'logs', since: 0 });
              return (reply?.entries ?? reply?.lines ?? reply?.logs ?? []).map((x) => (typeof x === 'string' ? x : (x?.text ?? x?.message ?? JSON.stringify(x))));
            });
            expect(startupLogs.some((l) => l.includes('dropAccept: refused: `none` cannot be combined with other tokens'))).toBe(true);
            expect(startupLogs.some((l) => l.includes('drop: custom drag data exceeds 65536 UTF-8 bytes'))).toBe(true);
            expect(startupLogs.some((l) => l.includes('drop: custom drag data is not valid Unicode'))).toBe(true);
          } else {
            // Phase 2 (JS): documents-glue loads and takes full ownership.
            releaseDocs();
            if (gatedDocs) {
              await freshPage.waitForFunction(() => Boolean(globalThis.exact?.documents?.registerDrop), null, { timeout: 10_000 });
            }
          }
          expect(await dragStartup('startup-none-field')).toBe('');
          expect(await dragStartup('startup-mime-field')).toBe('');
        } finally {
          releaseInput?.();
          releaseDocs?.();
          await freshPage.close();
        }
        if (runtime === 'wasm') {
          // 9b. WASM input-glue-first startup phase (input-glue loaded while documents-glue is still gated):
          // verify release-time layout shift preserves pre-shift offsetX=60 and enters/leaves newly-eligible ancestor.
          const inputFirstPage = await browser.newPage({ viewport: { width: 800, height: 800 } });
          let releaseInputFirstDocs;
          const inputFirstDocsGate = new Promise((r) => { releaseInputFirstDocs = r; });
          await inputFirstPage.route('**/*documents-glue*', async (route) => {
            await inputFirstDocsGate;
            await route.continue();
          });
          try {
            await inputFirstPage.goto(new URL('?agent', wasmServer.url).href, { waitUntil: 'domcontentloaded' });
            await inputFirstPage.waitForFunction(() => globalThis.exact?.reload && document.getElementById('exact-root')?.dataset.bootMs != null, null, { timeout: 10_000 });
            await inputFirstPage.evaluate(async () => {
              await exact.ready;
              await exact.reload(new Uint8Array(await (await fetch('/__plan')).arrayBuffer()), true);
            });
            await inputFirstPage.locator('[data-testid="startup-shift-child"]').waitFor({ state: 'visible', timeout: 10_000 });
            await inputFirstPage.waitForFunction(
              () => Boolean(globalThis.exact?.listenDragOut && document[Symbol.for('exact.preGlueDropGuard')]),
              null,
              { timeout: 10_000 },
            );
            expect(await inputFirstPage.evaluate(() => Boolean(globalThis.exact?.documents?.registerDrop))).toBe(false);
            expect(await inputFirstPage.evaluate(() => Boolean(document[Symbol.for('exact.preInputDropGuard')]))).toBe(false);
            await inputFirstPage.evaluate(() => {
              const anc = document.querySelector('[data-testid="startup-shift-anc"]');
              const ch = document.querySelector('[data-testid="startup-shift-child"]');
              anc?.setAttribute('disabled', '');
              ch?.setAttribute('disabled', '');
              window.addEventListener('drop', () => {
                anc?.removeAttribute('disabled');
                ch?.removeAttribute('disabled');
              }, { capture: true, once: true });
            });
            const cardBox = await inputFirstPage.locator('[data-testid="card-text"]').boundingBox();
            const shiftBox = await inputFirstPage.locator('[data-testid="startup-shift-child"]').boundingBox();
            await inputFirstPage.mouse.move(cardBox.x + cardBox.width / 2, cardBox.y + cardBox.height / 2);
            await inputFirstPage.mouse.down();
            await inputFirstPage.mouse.move(shiftBox.x + 60, shiftBox.y + shiftBox.height / 2, { steps: 10 });
            await inputFirstPage.mouse.up();
            await inputFirstPage.waitForTimeout(250);
            expect(await inputFirstPage.locator('[data-testid="log"]').textContent()).toContain(
              'shift-child-enter:60;shift-anc-enter:60;shift-child-drop:60;shift-anc-leave:60;',
            );
          } finally {
            releaseInputFirstDocs?.();
            await inputFirstPage.close();
          }
        }
      } finally {
        await browser.close();
      }
    }, 120_000);
  }
}
