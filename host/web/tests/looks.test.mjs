import { hostFixtureFile as readFileSync, hostFixtureModule } from './glue-fixture.mjs';
// State looks in a real browser (LLP 1121 D8, stage 8 B): a `:hover` look as the
// host writes it into the page's looks sheet (src/host/looks.rs), over a node's
// inline base, at once; `:active` lowered to the press paint (LLP 1061 D7), whose
// opacity is an absolute target eased from what shows (the hover's included) and
// whose paint goes over the hover; a hover look replaces the unsaid wash; rows neither names show the base, also a base
// that moves while pressed; a disabled node takes no look.
import { expect, beforeAll, afterAll } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { cdpBrowser, chromium, DESKTOP_INPUT } from '../../../scripts/agent-launch.mjs';
import { withLook } from '../look.mjs';
import { serveBuildTree } from '../serve.mjs';
import { webCompiler } from '../../web-js/module.mjs';
import { need } from '../../../scripts/coverage.mjs';
import { readyPage } from './page.mjs';
import { fileURLToPath } from 'node:url';

const WEB = resolve(fileURLToPath(new URL('..', import.meta.url)));
const ROOT = resolve(WEB, '../..');
const { unavailable } = chromium();
const check = need('chrome', unavailable);

const sheet = withLook(readFileSync(resolve(WEB, 'index.html'), 'utf8')).match(/<style>[\s\S]*?<\/style>/)[0];
// As `looks::rules` writes a `:hover` look (a yellow face at 0.8); `:active` is the node's press paint as the
// host writes it (LLP 1061 D7: a blue face, an absolute opacity of 0.6).
const on = ':not(:disabled,[disabled]:not([disabled="false"]))';
const hover = at => `:where(html:not([data-exact-input=touch])) ${at}:hover${on}{background-color:rgba(255,255,0,1)!important;opacity:0.8!important;--exact-hover-wash:none!important;}`;
const rules = `@media (any-hover:hover){${['3', '6', '7', '9', '11'].map(id => hover(`[data-view="${id}"]`)).join('')}${hover('[data-exact-looks="1"]')}}[data-exact-looks="1"][data-exact-held~=hover]${on}{background-color:rgba(255,255,0,1)!important;opacity:0.8!important;}[data-exact-looks="2"]:focus-visible${on},[data-exact-looks="2"][data-exact-held~=focus-visible]${on}{background-color:rgba(0,255,255,1)!important;}`;
// A node with its own transition on what its look sets: the wasm host's (a view the looks sheet has rules for) and
// the JS target's (`data-exact-looks`).
const eased = 'width:100px;height:40px;background-color:#ffffff;opacity:1;transition:background-color 400ms linear,opacity 400ms linear';
const press = 'scale:calc(var(--exact-scale,1) * var(--exact-press-factor,1))!important;--exact-press:0.95;--exact-press-background-color:rgba(0,0,255,1);--exact-press-opacity-to:0.6;';
// The wasm host's rules for a boundary (21) below a holder (20), as `looks.rs` writes them in the boundary's modes:
// the holder's hover colour, and its press colour, which the input glue paints the boundary with when the holder is
// pressed (`--exact-press-color-below-20`).
const boundary = `@media (any-hover:hover){${hover('[data-view="20"]')}:where(:where(html:not([data-exact-input=touch])) [data-view="20"]:hover${on}) [data-view="21"]{color:rgba(0,170,0,1)!important;}}[data-view="21"]{--exact-press-color-below-20:rgba(0,0,204,1);}`;
const page = sheet + `<style id="exact-looks">${rules}${boundary}</style>
<div id="exact-root" style="padding:20px">
  <div id="card" data-view="3" data-exact-on="press" tabindex="0" style="${press}width:100px;height:100px;background-color:#ffffff;border:2px solid #000000">c</div>
  <div id="away" style="height:100px"></div>
  <div id="bare" data-view="5" data-exact-on="press" style="width:100px;height:40px">b</div>
  <style>#exact-root#exact-root .drawn { background-image: linear-gradient(red, blue); }</style>
  <div id="image" class="drawn" data-view="6" data-exact-on="press" style="width:100px;height:40px">i</div>
  <div id="outer" data-view="7" data-exact-on="press" style="padding:10px"><div id="inner" data-view="8" data-exact-on="press" style="width:100px;height:40px">n</div></div>
  <div data-listrows><div><div id="in-row" data-view="9" data-exact-on="press" style="width:100%;height:40px">r</div></div></div>
  <div id="eased" data-view="11" style="${eased}">e</div>
  <div id="eased-js" data-exact-looks="1" style="${eased}"><span id="eased-js-in">j</span></div>
  <div id="focused" data-exact-looks="2" tabindex="0" style="${eased}">f</div>
  <div id="delayed" data-exact-looks="1" style="width:100px;height:40px;background-color:#ffffff;transition:background-color 0s linear 300ms">d</div>
  <div id="holder" data-view="20" data-exact-on="press" style="--exact-press-color:rgba(204,0,204,1);color:rgb(102,102,102);width:100px;height:40px">
    <div id="boundary" data-view="21" data-exact-from="20" style="color:rgb(255,255,255)">t</div>
  </div>
</div>
<script type="module">
  import { createInputHandlers } from './input-glue.js';
  createInputHandlers({ root: document.getElementById('exact-root'), views: new Map([[20, document.getElementById('holder')]]), retiredViews: new Set(), ready: () => true, inertAncestor: () => false, dispatch() {} });
  // As the wasm glue keeps the looks sheet's rules, by view.
  document.getElementById('exact-looks').exactRules = new Map([[11, '[data-view="11"]:hover{}']]);
  window.ready = true;
</script>`;

let server;
const suite = unavailable ? null : await cdpBrowser({ args: ['--window-size=600,900', DESKTOP_INPUT] });
const cdp = suite?.cdp;
beforeAll(async () => {
  if (unavailable) return;
  server = createServer((req, res) => {
    if (req.url === '/') { res.writeHead(200, { 'content-type': 'text/html' }); res.end(page); return; }
    const module = hostFixtureModule(req.url.slice(1));
    if (module === null) { res.writeHead(404); res.end(); return; }
    res.writeHead(200, { 'content-type': 'text/javascript' }); res.end(module);
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
});
afterAll(async () => {
  await suite?.close();
  server?.close();
});

check('a look snaps through an authored transition, entering and leaving; a base change still eases', async () => {
  const { targetId, sessionId } = await suite.page();
  const call = (method, params) => cdp.send(method, params, sessionId);
  const evaluate = async (expression) => {
    const reply = await call('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (reply.exceptionDetails) throw new Error(reply.exceptionDetails.exception?.description ?? reply.exceptionDetails.text);
    return reply.result.value;
  };
  try {
    await readyPage(cdp, sessionId, `http://127.0.0.1:${server.address().port}/`);
    const at = (id) => evaluate(`(() => { const r = document.getElementById('${id}').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
    const mouse = (type, [x, y]) => call('Input.dispatchMouseEvent', { type, x, y, button: 'none', buttons: 0, clickCount: 1 });
    // What shows right after the edge, and the transitions that started on the node since the last look (none: it
    // snapped; a transition started and cancelled still counts, by its transitionrun).
    await evaluate(`window.runs = new Map(); document.addEventListener('transitionrun', e => runs.set(e.target.id, (runs.get(e.target.id) ?? 0) + 1), true)`);
    const shows = (id) => evaluate(`new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => { const e = document.getElementById('${id}'), s = getComputedStyle(e), n = runs.get('${id}') ?? 0; runs.delete('${id}'); r([s.backgroundColor, Number(s.opacity).toFixed(2), n]); })))`).then(([bg, o, n]) => n ? [bg, o, `${n} transitions`] : [bg, o]);
    const away = await at('away');
    for (const id of ['eased', 'eased-js']) {
      await mouse('mouseMoved', await at(id));
      expect(await shows(id)).toEqual(['rgb(255, 255, 0)', '0.80']); // into the look, at once
      await mouse('mouseMoved', away);
      expect(await shows(id)).toEqual(['rgb(255, 255, 255)', '1.00']); // and out of it, at once
    }
    // A pointer crossing is one still change, its mouse events' twins taken as the same edge.
    await evaluate(`window.pulses = 0; new MutationObserver(r => { pulses += r.filter(m => m.oldValue === null).length; }).observe(document.getElementById('eased-js'), { attributes: true, attributeOldValue: true, attributeFilter: ['data-exact-snap'] })`);
    await mouse('mouseMoved', await at('eased-js'));
    await mouse('mouseMoved', away);
    expect(await evaluate('pulses')).toBe(2);
    // Moving within the node (onto a child) is no edge: nothing is touched.
    await mouse('mouseMoved', await at('eased-js'));
    await evaluate(`window.snaps = 0; new MutationObserver(r => { window.snaps += r.length; }).observe(document.getElementById('eased-js'), { attributes: true, attributeFilter: ['data-exact-snap'] })`);
    await mouse('mouseMoved', await at('eased-js-in'));
    expect(await shows('eased-js')).toEqual(['rgb(255, 255, 0)', '0.80']);
    expect(await evaluate('window.snaps')).toBe(0);
    await mouse('mouseMoved', away);
    // A delay alone would hold the look back: it snaps too.
    await mouse('mouseMoved', await at('delayed'));
    expect((await shows('delayed'))[0]).toBe('rgb(255, 255, 0)');
    await mouse('mouseMoved', away);
    expect((await shows('delayed'))[0]).toBe('rgb(255, 255, 255)');
    // A click, then a key: the key turns the focused node's focus look on, at once.
    await call('Input.dispatchMouseEvent', { type: 'mousePressed', x: (await at('focused'))[0], y: (await at('focused'))[1], button: 'left', buttons: 1, clickCount: 1 });
    await call('Input.dispatchMouseEvent', { type: 'mouseReleased', x: (await at('focused'))[0], y: (await at('focused'))[1], button: 'left', buttons: 0, clickCount: 1 });
    await mouse('mouseMoved', away);
    expect(await evaluate(`[document.activeElement.id, document.activeElement.matches(':focus-visible')]`)).toEqual(['focused', false]);
    await evaluate(`document.getAnimations().forEach(a => a.finish())`);
    await call('Input.dispatchKeyEvent', { type: 'keyDown', key: 'ArrowDown', code: 'ArrowDown', windowsVirtualKeyCode: 40 });
    await call('Input.dispatchKeyEvent', { type: 'keyUp', key: 'ArrowDown', code: 'ArrowDown', windowsVirtualKeyCode: 40 });
    expect(await evaluate(`document.getElementById('focused').matches(':focus-visible')`)).toBe(true);
    expect(await evaluate(`new Promise(r => requestAnimationFrame(() => r((e => [getComputedStyle(e).backgroundColor, e.getAnimations().filter(a => a.transitionProperty).length])(document.getElementById('focused')))))`)).toEqual(['rgb(0, 255, 255)', 0]);
    await evaluate(`document.getElementById('focused').blur()`);
    // A pointer's focus shows no focus look: nothing is held still (a base transition there runs on), nor is hovering
    // a node whose only look is its focus.
    await evaluate(`window.snapped = 0; new MutationObserver(r => { window.snapped += r.length; }).observe(document.getElementById('focused'), { attributes: true, attributeFilter: ['data-exact-snap'] })`);
    await mouse('mouseMoved', await at('focused'));
    await call('Input.dispatchMouseEvent', { type: 'mousePressed', x: (await at('focused'))[0], y: (await at('focused'))[1], button: 'left', buttons: 1, clickCount: 1 });
    await call('Input.dispatchMouseEvent', { type: 'mouseReleased', x: (await at('focused'))[0], y: (await at('focused'))[1], button: 'left', buttons: 0, clickCount: 1 });
    await evaluate(`document.getElementById('focused').blur()`);
    await mouse('mouseMoved', away);
    expect(await evaluate('window.snapped')).toBe(0);
    // A focus look: focus coming and going, at once. (Focusing reads style before its focus events come, so a
    // transition can start there and be ended at once: what shows, not whether one ran, is the check.)
    await evaluate(`document.getElementById('focused').focus({ focusVisible: true })`);
    expect(await evaluate(`document.getElementById('focused').matches(':focus-visible')`)).toBe(true);
    expect((await shows('focused')).slice(0, 2)).toEqual(['rgb(0, 255, 255)', '1.00']);
    await evaluate(`document.getElementById('focused').blur()`);
    expect((await shows('focused')).slice(0, 2)).toEqual(['rgb(255, 255, 255)', '1.00']);
    // A held state's edges (stage 8 E's hold) are held still the same way: hover, and a keyboard's focus look.
    await evaluate(`exact.hold(document.getElementById('eased-js'), 'hover', () => {})`);
    expect(await shows('eased-js')).toEqual(['rgb(255, 255, 0)', '0.80']);
    await evaluate(`exact.hold(null, null)`);
    expect(await shows('eased-js')).toEqual(['rgb(255, 255, 255)', '1.00']);
    await evaluate(`exact.hold(document.getElementById('focused'), 'focus-visible', () => {})`);
    expect(await shows('focused')).toEqual(['rgb(0, 255, 255)', '1.00']);
    await evaluate(`exact.hold(null, null)`);
    expect(await shows('focused')).toEqual(['rgb(255, 255, 255)', '1.00']);
    // A base change still eases as authored.
    expect(await evaluate(`(e => { getComputedStyle(e).backgroundColor; e.style.backgroundColor = '#000000'; getComputedStyle(e).backgroundColor; return e.getAnimations().filter(a => a.transitionProperty === 'background-color').length; })(document.getElementById('eased'))`)).toBe(1);
  } finally {
    await cdp.send('Target.closeTarget', { targetId });
  }
}, 30_000);

check('a hover look composes over the base, under the press paint', async () => {
  const { targetId, sessionId } = await suite.page();
  const call = (method, params) => cdp.send(method, params, sessionId);
  const evaluate = async (expression) => {
    const reply = await call('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (reply.exceptionDetails) throw new Error(reply.exceptionDetails.exception?.description ?? reply.exceptionDetails.text);
    return reply.result.value;
  };
  try {
    await readyPage(cdp, sessionId, `http://127.0.0.1:${server.address().port}/`);
    const at = (id) => evaluate(`(() => { const r = document.getElementById('${id}').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
    const mouse = (type, [x, y], buttons = 0) => call('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', buttons, clickCount: 1 });
    const settle = () => evaluate(`(document.getAnimations().forEach(a => a.finish()), new Promise(r => requestAnimationFrame(() => r())))`); // and their finish events
    // A colour as rgb(), whichever form it computes to (the press paint's is its look beneath's).
    const now = () => evaluate(`(() => { const card = document.getElementById('card'), own = getComputedStyle(card), s = exact.pressShown?.(card) ?? own, n = c => c.replace(/^color\\(srgb ([\\d.]+) ([\\d.]+) ([\\d.]+)( \\/ [\\d.]+)?\\)$/, (_, r, g, b, a) => { const v = [r, g, b].map(x => x * 255); return v.every(Number.isInteger) && !a ? 'rgb(' + v.join(', ') + ')' : _; }); return [n(s.backgroundColor), n(own.borderRightColor), Number(s.opacity).toFixed(2)]; })()`);
    const look = async () => { await settle(); return now(); };
    const card = await at('card'), away = await at('away');

    await mouse('mouseMoved', card);
    expect(await now()).toEqual(['rgb(255, 255, 0)', 'rgb(0, 0, 0)', '0.80']); // :hover, at once
    await mouse('mousePressed', card, 1);
    // The press eases from what shows, the hover's 0.8, to its absolute 0.6 (not 0.6 of 0.8).
    const opacity = Number((await now())[2]);
    expect(opacity).toBeGreaterThanOrEqual(0.6);
    expect(opacity).toBeLessThanOrEqual(0.8);
    expect(await look()).toEqual(['rgb(0, 0, 255)', 'rgb(0, 0, 0)', '0.60']); // the press paint over the hover
    // The base moves while pressed: a row the press doesn't paint shows the new base.
    await evaluate(`Object.assign(document.getElementById('card').style, { backgroundColor: '#eeeeee', borderRightColor: '#123456' })`);
    expect(await look()).toEqual(['rgb(0, 0, 255)', 'rgb(18, 52, 86)', '0.60']);
    // A live edit of the look beneath (its sheet, not the node's style) is what the press eases over now.
    // (The look beneath: what the paint's background-color is written from, its value at 0.)
    const beneath = () => evaluate(`(() => { const said = document.adoptedStyleSheets.flatMap(s => [...s.cssRules]).find(r => r.selectorText?.includes('data-exact-painting'))?.style.getPropertyValue('background-color') ?? ''; return 'rgb(' + [...said.matchAll(/calc\\((\\d+) \\+/g)].map(m => m[1]).join(', ') + ')'; })()`);
    expect(await beneath()).toBe('rgb(255, 255, 0)');
    await evaluate(`(s => { s.textContent = s.textContent.replace('255,255,0', '0,255,255'); })(document.getElementById('exact-looks'))`);
    await evaluate('new Promise(ok => setTimeout(ok, 0))');
    expect(await beneath()).toBe('rgb(0, 255, 255)');
    // A CSSOM write (the JS target's tokens, modes.js) no observer sees: modes.js calls the glue's hook.
    await evaluate(`document.getElementById('exact-looks').sheet.cssRules[0].cssRules[0].style.setProperty('background-color', 'rgb(255, 0, 255)', 'important')`);
    await evaluate('exact.repaintPress()');
    expect(await beneath()).toBe('rgb(255, 0, 255)');
    await evaluate(`(s => { s.textContent = s.textContent.replace('0,255,255', '255,255,0'); })(document.getElementById('exact-looks'))`);
    await mouse('mouseReleased', card);
    expect(await look()).toEqual(['rgb(255, 255, 0)', 'rgb(18, 52, 86)', '0.80']); // the hover again
    await mouse('mouseMoved', away);
    expect(await now()).toEqual(['rgb(238, 238, 238)', 'rgb(18, 52, 86)', '1.00']); // and the new base, at once

    // The look is the whole hover: it replaces the unsaid wash (LLP 1129), which a node with no look keeps, and leaves
    // an image of the author's (the JS target's in a class); one inside the node keeps its own wash; the stronger
    // wash of a row's press still shows.
    const image = (id) => evaluate(`getComputedStyle(document.getElementById('${id}')).backgroundImage`);
    await mouse('mouseMoved', card);
    expect(await image('card')).toBe('none');
    await mouse('mouseMoved', await at('bare'));
    expect(await image('bare')).toStartWith('linear-gradient(');
    await mouse('mouseMoved', await at('image'));
    expect([await image('image'), (await evaluate(`getComputedStyle(document.getElementById('image')).backgroundColor`))]).toEqual(['linear-gradient(rgb(255, 0, 0), rgb(0, 0, 255))', 'rgb(255, 255, 0)']);
    await mouse('mouseMoved', await at('inner'));
    expect([await image('outer'), await image('inner')]).toEqual(['none', expect.stringMatching(/^linear-gradient\(/)]);
    await mouse('mouseMoved', await at('in-row'));
    expect(await image('in-row')).toBe('none');
    await mouse('mousePressed', await at('in-row'), 1);
    expect(await image('in-row')).toStartWith('linear-gradient(');
    await mouse('mouseReleased', await at('in-row'));
    await mouse('mouseMoved', away);

    // Reduce Motion: the press's colours still ease (the press is feedback); a hover still snaps.
    await call('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
    await mouse('mouseMoved', card);
    expect(await now()).toEqual(['rgb(255, 255, 0)', 'rgb(18, 52, 86)', '0.80']);
    await mouse('mousePressed', card, 1);
    expect(await evaluate(`document.getElementById('card').hasAttribute('data-exact-painting')`)).toBe(true);
    expect((await now())[0]).not.toBe('rgb(0, 0, 255)'); // eased in, not snapped
    await mouse('mouseReleased', card);
    await settle();
    await call('Emulation.setEmulatedMedia', { features: [] });

    // A disabled node takes no look (a box says `disabled` as the hosts write it).
    await mouse('mouseMoved', away);
    await evaluate(`document.getElementById('card').setAttribute('disabled', '')`);
    await mouse('mouseMoved', card);
    expect(await look()).toEqual(['rgb(238, 238, 238)', 'rgb(18, 52, 86)', '1.00']);
    // Nor a press: no paint, no scale.
    await mouse('mousePressed', card, 1);
    expect(await evaluate(`['data-pressed', 'data-exact-painting'].map(a => document.getElementById('card').hasAttribute(a))`)).toEqual([false, false]);
    expect(await look()).toEqual(['rgb(238, 238, 238)', 'rgb(18, 52, 86)', '1.00']);
    await mouse('mouseReleased', card);
    // Nor by key (Space on the focused box).
    await evaluate(`document.getElementById('card').focus()`);
    await call('Input.dispatchKeyEvent', { type: 'keyDown', key: ' ', code: 'Space', windowsVirtualKeyCode: 32 });
    expect(await evaluate(`['data-pressed', 'data-exact-painting'].map(a => document.getElementById('card').hasAttribute(a))`)).toEqual([false, false]);
    await call('Input.dispatchKeyEvent', { type: 'keyUp', key: ' ', code: 'Space', windowsVirtualKeyCode: 32 });
  } finally {
    await cdp.send('Target.closeTarget', { targetId });
  }
}, 60000);

check('hover scale transitions its paint and hit target while keeping layout and press composition', async () => {
  const { targetId, sessionId } = await suite.page();
  const call = (method, params) => cdp.send(method, params, sessionId);
  const evaluate = async expression => {
    const reply = await call('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (reply.exceptionDetails) throw new Error(reply.exceptionDetails.exception?.description ?? reply.exceptionDetails.text);
    return reply.result.value;
  };
  try {
    await readyPage(cdp, sessionId, `http://127.0.0.1:${server.address().port}/`);
    // `composed`: a static press (css.rs: an important product, `--exact-scale` transitioned); `computed`: a
    // bound `-exact-press-scale` (rows.rs: the same product, written as an ordinary declaration), held down at 0.5.
    for (const kind of ['plain', 'composed', 'computed']) {
      const composed = kind === 'composed', computed = kind === 'computed';
      await call('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 500, y: 800 });
      await evaluate(`(() => {
        document.getElementById('scale-card')?.remove();
        const el = document.createElement('div'); el.id='scale-card'; el.dataset.view='12';
        el.style.cssText='position:fixed;left:200px;top:200px;width:100px;height:100px;scale:1;transition:scale 150ms linear;background:red';
        if (${composed}) el.style.cssText += ';--exact-scale:1;--exact-press-factor:0.9;scale:calc(var(--exact-scale,1) * var(--exact-press-factor,1))!important;transition:--exact-scale 150ms linear';
        if (${computed}) el.style.cssText += ';--exact-press:0.5;--exact-press-factor:0.5;scale:calc(var(--exact-scale,1) * var(--exact-press-factor,1))';
        document.getElementById('exact-root').append(el);
        const rule='[data-view="12"]:hover${on}{--exact-scale:1.2!important;scale:calc(var(--exact-scale,1) * var(--exact-press-factor,1))!important}';
        const sheet=document.getElementById('exact-looks'); sheet.textContent += rule; sheet.exactRules.set(12,rule);
        getComputedStyle(el).scale;
      })()`);
      await call('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 250, y: 250 });
      const values = await evaluate(`(() => {
        const e=document.getElementById('scale-card'); getComputedStyle(e).scale;
        const a=e.getAnimations().find(a => a instanceof CSSTransition && ['scale','--exact-scale'].includes(a.transitionProperty));
        if (!a) return null;
        a.pause(); a.currentTime=75;
        return [e.offsetWidth,e.getBoundingClientRect().width,Number.parseFloat(getComputedStyle(e).scale)];
      })()`);
      expect(values).not.toBeNull();
      expect(values[0]).toBe(100);
      // Halfway: the look's 1.2 times the press's factor, never the look's 1.2 alone over a computed press.
      expect(values[1]).toBeCloseTo(composed ? 99 : computed ? 55 : 110, 2);
      expect(values[2]).toBeCloseTo(composed ? 0.99 : computed ? 0.55 : 1.1, 3);
      const held = await evaluate(`(() => { const e=document.getElementById('scale-card'); for(const a of e.getAnimations()) a.finish(); return Number.parseFloat(getComputedStyle(e).scale); })()`);
      expect(held).toBeCloseTo(composed ? 1.08 : computed ? 0.6 : 1.2, 3);
      await call('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 500, y: 800 });
      const left = await evaluate(`(() => { const e=document.getElementById('scale-card'); for(const a of e.getAnimations()) a.finish(); return [e.offsetWidth,Number.parseFloat(getComputedStyle(e).scale)]; })()`);
      expect(left).toEqual([100, composed ? 0.9 : computed ? 0.5 : 1]);
    }
  } finally { await cdp.send('Target.closeTarget', { targetId }); }
}, 60000);

// The wasm target (LLP 1121 D8): a boundary that writes the colour around it again takes the colour of a look above
// it, and a press above it paints it with the press's colour in its own modes (`--exact-press-color-below-<view>`), found
// by its `data-exact-from`; the release gives its own colour back.
check("a look's and a press's colour reach a boundary below, in its own modes", async () => {
  const { targetId, sessionId } = await suite.page();
  const call = (method, params) => cdp.send(method, params, sessionId);
  const evaluate = async (expression) => {
    const reply = await call('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (reply.exceptionDetails) throw new Error(reply.exceptionDetails.exception?.description ?? reply.exceptionDetails.text);
    return reply.result.value;
  };
  try {
    await readyPage(cdp, sessionId, `http://127.0.0.1:${server.address().port}/`);
    const [x, y] = await evaluate(`(() => { const r = document.getElementById('holder').getBoundingClientRect(); return [r.x + r.width / 2, r.y + 5]; })()`);
    const mouse = (type, buttons = 0, at = [x, y]) => call('Input.dispatchMouseEvent', { type, x: at[0], y: at[1], button: type === 'mouseMoved' ? 'none' : 'left', buttons, clickCount: 1 });
    // The boundary's colour once every ease has finished.
    const colour = () => evaluate(`(document.getAnimations().forEach(a => a.finish()), new Promise(r => requestAnimationFrame(() => r(getComputedStyle(document.getElementById('boundary')).color))))`);
    expect(await colour()).toBe('rgb(255, 255, 255)');
    await mouse('mouseMoved');
    expect(await colour()).toBe('rgb(0, 170, 0)');
    await mouse('mousePressed', 1);
    expect(await colour()).toBe('color(srgb 0 0 0.8)'); // the press's colour in the boundary's modes, not the holder's
    await mouse('mouseReleased');
    await mouse('mouseMoved', 0, await evaluate(`(() => { const r = document.getElementById('away').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`));
    // The paint ends (its ease finished), and its rule on the boundary with it.
    expect(await evaluate(`(document.getAnimations().forEach(a => a.finish()), new Promise(r => { const e = document.getElementById('holder'); if (!e.hasAttribute('data-exact-painting')) return r(true); setTimeout(() => r(false), 5000); new MutationObserver((_, o) => { if (!e.hasAttribute('data-exact-painting')) { o.disconnect(); r(true); } }).observe(e, { attributes: true, attributeFilter: ['data-exact-painting'] }); }))`)).toBe(true);
    expect(await colour()).toBe('rgb(255, 255, 255)');
  } finally {
    await cdp.send('Target.closeTarget', { targetId });
  }
}, 60000);

check('compiled Contract select sharing a field style with input applies hover and Tab focus-visible borders', async () => {
  if (webCompiler().cmd === 'cargo') throw new Error('build the compiler first: cargo build -p exact-web-js');
  const dir = realpathSync(mkdtempSync(resolve(tmpdir(), 'exact-select-looks-')));
  const dist = resolve(dir, 'dist');
  const source = `style Field
  border-radius=8
  :hover
    border-color="#ff0000"
  :focus-visible
    border-color="#00aa00"

component App
  state kind = "a"
  action pick(x: string)
    kind = x
  view
    column padding=24 gap=12
      text "Away" testId="away"
      input class=Field width=160 aria-label="Name" testId="name"
      select class=Field width=160 value=kind change=pick aria-label="Kind" testId="kind"
        option value="a"
          text "A"
        option value="b"
          text "B"
      input class=Field border="1px solid #888888" width=160 aria-label="Bordered" testId="bordered-input"
      select class=Field border="1px solid #888888" width=160 value=kind change=pick aria-label="BorderedKind" testId="bordered-select"
        option value="a"
          text "A"
        option value="b"
          text "B"
`;
  writeFileSync(resolve(dir, 'app.json'), JSON.stringify({ name: 'Select Looks', app: { id: 'test.select-looks', name: 'Select Looks' }, host: { web: {} } }));
  writeFileSync(resolve(dir, 'app.contract'), source);
  let appServer, targetId;
  try {
    const built = spawnSync(process.execPath, ['host/web-js/build.mjs', 'select-looks', '--out', dist, '--render', 'none'], {
      cwd: ROOT, env: { ...process.env, EXACT_APP_DIR: dir }, encoding: 'utf8', timeout: 60000,
    });
    expect(built.status, `${built.stdout}\n${built.stderr}`).toBe(0);
    appServer = createServer((req, res) => serveBuildTree(dist, req, res));
    await new Promise((ok) => appServer.listen(0, '127.0.0.1', ok));
    const opened = await suite.page();
    targetId = opened.targetId;
    const call = (method, params) => cdp.send(method, params, opened.sessionId);
    const evaluate = async (expression) => {
      const reply = await call('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
      if (reply.exceptionDetails) throw new Error(reply.exceptionDetails.exception?.description ?? reply.exceptionDetails.text);
      return reply.result.value;
    };
    await call('Page.navigate', { url: `http://127.0.0.1:${appServer.address().port}/` });
    await evaluate(`new Promise((ok, bad) => { const end = Date.now() + 15000; const step = () => { if (document.getElementById('exact-root')?.dataset.bootMs != null) ok(); else if (Date.now() > end) bad(new Error('boot timeout')); else setTimeout(step, 20); }; step(); })`);
    await evaluate(`globalThis.exact?.ready`);
    const q = (id) => `document.querySelector('[data-testid="${id}"]')`;
    const at = (id) => evaluate(`(() => { const r = ${q(id)}.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
    const border = (id) => evaluate(`new Promise(r => requestAnimationFrame(() => { const s = getComputedStyle(${q(id)}); r([s.borderTopWidth, s.borderTopStyle, s.borderTopColor]); }))`);
    const mouse = (pos) => call('Input.dispatchMouseEvent', { type: 'mouseMoved', x: pos[0], y: pos[1], button: 'none', buttons: 0, clickCount: 1 });
    const tab = async () => {
      await call('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
      await call('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
    };
    const away = await at('away');

    // Issue #3623's exact shared style: input devolves to appearance:none (0px border),
    // while select keeps Exact's 1px solid sheet border and applies :hover and :focus-visible.
    expect(await evaluate(`${q('name')}.hasAttribute('data-native')`)).toBe(false);
    expect((await border('name'))[0]).toBe('0px');
    const [restWidth, restStyle, restColor] = await border('kind');
    expect([restWidth, restStyle]).toEqual(['1px', 'solid']);
    expect(restColor).not.toBe('rgb(255, 0, 0)');
    expect(restColor).not.toBe('rgb(0, 170, 0)');
    await mouse(await at('kind'));
    expect(await border('kind')).toEqual(['1px', 'solid', 'rgb(255, 0, 0)']);
    await mouse(away);
    expect(await border('kind')).toEqual(['1px', 'solid', restColor]);
    await evaluate(`${q('name')}.focus()`);
    await tab();
    expect(await evaluate(`[document.activeElement.dataset.testid, document.activeElement.matches(':focus-visible')]`)).toEqual(['kind', true]);
    expect(await border('kind')).toEqual(['1px', 'solid', 'rgb(0, 170, 0)']);
    await evaluate(`${q('kind')}.blur()`);
    expect(await border('kind')).toEqual(['1px', 'solid', restColor]);

    // Bordered shared style: both input and select paint visible hover and Tab focus borders.
    for (const id of ['bordered-input', 'bordered-select']) {
      expect(await border(id)).toEqual(['1px', 'solid', 'rgb(136, 136, 136)']);
      await mouse(await at(id));
      expect(await border(id)).toEqual(['1px', 'solid', 'rgb(255, 0, 0)']);
      await mouse(away);
      expect(await border(id)).toEqual(['1px', 'solid', 'rgb(136, 136, 136)']);
    }
    await evaluate(`${q('bordered-input')}.focus()`);
    await tab();
    expect(await evaluate(`[document.activeElement.dataset.testid, document.activeElement.matches(':focus-visible')]`)).toEqual(['bordered-select', true]);
    expect(await border('bordered-select')).toEqual(['1px', 'solid', 'rgb(0, 170, 0)']);
  } finally {
    if (targetId) await cdp.send('Target.closeTarget', { targetId });
    if (appServer) await new Promise((ok) => appServer.close(ok));
    rmSync(dir, { recursive: true, force: true });
  }
}, 90000);
