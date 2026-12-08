import { hostFixtureFile as readFileSync } from './glue-fixture.mjs';
import { afterAll, expect } from 'bun:test';
import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { suiteBrowser } from '../../../scripts/agent-launch.mjs';
import { buildEditor } from '../../web-js/module.mjs';
import { browserMissing } from '../../../scripts/agent-playwright.mjs';
import { engineTests } from '../../../scripts/coverage.mjs';

const WEB = resolve(fileURLToPath(new URL('..', import.meta.url)));
export const engines = ['chromium', 'firefox', 'webkit'];
const missing = new Map(await Promise.all(engines.map(async e => [e, await browserMissing(e)])));
export const engineTest = await engineTests(engines, { missing: e => missing.get(e) });
const wasm = engines.some(e => !missing.get(e)) ? readFileSync(await buildEditor()) : null;
const HOST_FILES = {
  '/markup-editor.js': '../markup-editor.js',
  '/navigation.js': '../navigation.js',
  '/atoms.js': '../atoms.js',
  '/geometry-glue.js': '../geometry-glue.js',
};

const launched = new Map();
function browser(engine) {
  if (!launched.has(engine)) launched.set(engine, suiteBrowser(engine));
  return launched.get(engine);
}
afterAll(async () => { for (const b of launched.values()) await (await b.catch(() => null))?.close(); }, 60000);

export const settle = page => page.evaluate(() => new Promise(ok => requestAnimationFrame(() => setTimeout(ok))));

export const setupCaseWrap = page => page.evaluate(() => {
  document.getElementById('case-wrap')?.remove();
  const wrap = document.createElement('div');
  wrap.id = 'case-wrap';
  const before = document.createElement('input');
  before.id = 'before';
  const spacer = document.createElement('div');
  spacer.id = 'spacer';
  spacer.style.height = '0px';
  const far = document.createElement('textarea');
  far.id = 'far';
  far.setAttribute('markup', 'markdown');
  far.value = 'offscreen body';
  far.style.width = '400px';
  far.style.height = '120px';
  wrap.append(before, spacer, far);
  document.body.append(wrap);
  window.scrollTo(0, 0);
  window.frames = async (n = 2) => {
    for (let i = 0; i < n; i++) await new Promise(r => requestAnimationFrame(r));
  };
  window.settled = async () => {
    const seen = [Math.round(window.scrollY)];
    for (let i = 0; i < 2; i++) {
      await new Promise(r => requestAnimationFrame(r));
      seen.push(Math.round(window.scrollY));
    }
    return Math.max(...seen);
  };
  window.mountEditor = async el => {
    const install = await exact.installMarkupEditor;
    return install(el, { live: node => node.isConnected, select() {}, replace() {} });
  };
});

export async function editorPage(engine, runtime, drive) {
  const server = Bun.serve({ port: 0, hostname: '127.0.0.1', fetch(request) {
    const path = new URL(request.url).pathname;
    if (HOST_FILES[path]) {
      return new Response(readFileSync(new URL(HOST_FILES[path], import.meta.url)), { headers: { 'content-type': 'text/javascript' } });
    }
    if (path === '/markup-editor.wasm') return new Response(wasm, { headers: { 'content-type': 'application/wasm' } });
    if (path === '/names.js') return new Response('export const sourceTypes = {};', { headers: { 'content-type': 'text/javascript' } });
    if (runtime && path === '/commands.js') {
      return new Response(readFileSync(new URL('../../web-js/commands.js', import.meta.url)), { headers: { 'content-type': 'text/javascript' } });
    }
    if (runtime && path === '/rt.js') {
      return new Response(readFileSync(new URL('../../web-js/rt.js', import.meta.url)), { headers: { 'content-type': 'text/javascript' } });
    }
    if (runtime && path.endsWith('.js')) {
      const js = path.startsWith('/web/') ? resolve(WEB, path.slice(5)) : resolve(WEB, '../web-js', path.slice(1));
      return new Response(readFileSync(existsSync(js) ? js : resolve(WEB, path.slice(1))), { headers: { 'content-type': 'text/javascript' } });
    }
    return new Response(`<!doctype html><meta charset="utf-8"><textarea id="editor" markup="markdown" style="width:500px;height:240px">initial</textarea>
      <script type="module">
        globalThis.exact = {};
        const field = document.getElementById('editor');
        window.logs = [];
        if (${runtime}) {
          const { mde, useCommands } = await import('./rt.js');
          const commands = await import('./commands.js');
          useCommands({ preventDefault: commands.preventDefault, stopPropagation: commands.stopPropagation });
          window.command = (name, args) => commands[name](s => logs.push(s))(...args);
          mde(field);
        } else {
          await import('./markup-editor.js');
          const { runFocusCommands } = await import('./navigation.js');
          window.command = (name, args) => runFocusCommands([{ name, args }], { root: document.body, ready: true, inertAncestor: () => false, log: s => logs.push(s) });
          const install = await exact.installMarkupEditor;
          install(field, { live: el => el.isConnected, select() {}, replace() {} });
          window.ready = true;
        }
      </script>`, { headers: { 'content-type': 'text/html' } });
  } });
  const context = await (await browser(engine)).newContext();
  try {
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(`http://127.0.0.1:${server.port}/`);
    await page.waitForFunction(runtime ? () => document.getElementById('editor')?.exactMarkup : () => window.ready);
    await drive(page);
    expect(errors).toEqual([]);
  } finally { await context.close(); server.stop(true); }
}
