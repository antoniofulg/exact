import { expect, test } from 'bun:test';
import { runInNewContext } from 'node:vm';

const source = await Bun.file(new URL('../resize-glue.js', import.meta.url)).text();
const LOOP = 'ResizeObserver loop completed with undelivered notifications.';

function fixture() {
  let deliver;
  const observed = new Map(), frames = [], log = [], uncaught = [];
  class ResizeObserver {
    constructor(callback) { deliver = callback; }
    observe(target) { if (!observed.has(target)) observed.set(target, null); }
    unobserve(target) { observed.delete(target); }
  }
  const observeResize = runInNewContext(source.replace(/^export /gm, '') + '\nobserveResize', {
    ResizeObserver,
    getComputedStyle: target => ({ width: `${target.width}px`, height: '0px', writingMode: 'horizontal-tb' }),
    queueMicrotask,
    requestAnimationFrame(callback) { frames.push(callback); },
    reportError: error => uncaught.push(error.message),
  });

  // Like the browser, each round broadcasts only below the previous round's
  // shallowest target, and reports an error if it had to skip any samples.
  function render() {
    frames.splice(0).forEach(frame => frame());
    let depth = 0;
    for (let round = 0; round < 4; round++) {
      const entries = [];
      let shallowest = Infinity, skipped = false;
      for (const [target, last] of observed) {
        if (target.width === last) continue;
        if (target.depth <= depth) {
          skipped = true;
        } else {
          shallowest = Math.min(shallowest, target.depth);
          observed.set(target, target.width);
          entries.push({
            target, contentRect: { width: target.width },
            contentBoxSize: [{ inlineSize: target.width, blockSize: 0 }],
          });
        }
      }
      if (!entries.length) {
        if (skipped) uncaught.push(LOOP);
        return;
      }
      depth = shallowest;
      deliver(entries);
    }
    throw new Error('test layout exceeded its depth bound');
  }

  const root = { depth: 1 };
  const box = (parentElement, width) => ({
    parentElement, width, depth: parentElement.depth + 1, isConnected: true,
    getClientRects() { return [{}]; },
  });
  return { observeResize, render, root, box, frames, log, uncaught };
}

test('a resize action observes deeper boxes now and rechecks shallower boxes next layout', async () => {
  const { observeResize, render, root, box, frames, log, uncaught } = fixture();
  const outer = box(root, 100), sibling = box(root, 30), unchanged = box(root, 80);
  const child = box(outer, 20), retired = box(root, 90);
  const record = (name, width) => log.push([name, width]);
  const journal = line => log.push(line);
  let pending = 0;
  const track = promise => { pending++; promise.then(() => { pending--; }); };
  observeResize(unchanged, r => record('unchanged', r.width), journal, track);
  observeResize(outer, ({ width }) => {
    record('outer', width);
    if (width === 0) throw new Error('an action failed');
    outer.width = 0;
    observeResize(child, r => record('child', r.width), journal, track);
    observeResize(sibling, r => record('sibling', r.width), journal, track);
    const stop = observeResize(retired, r => record('retired', r.width), journal, track);
    stop();
  }, journal, track);

  render();
  expect(log).toEqual([['unchanged', 80], ['outer', 100], ['child', 20]]);
  expect(uncaught).toEqual([]);
  expect(pending).toBe(1);

  render();
  expect(log.slice(3)).toEqual([
    'resize: ResizeObserver loop completed with undelivered notifications',
    ['outer', 0], ['sibling', 30],
  ]);
  expect(uncaught).toEqual(['an action failed']);
  expect(pending).toBe(2);

  render();
  await Promise.resolve();
  expect(pending).toBe(1);
  render();
  await Promise.resolve();
  expect(pending).toBe(0);
  expect(log).toHaveLength(6);
  expect(uncaught).toEqual(['an action failed']);
  expect(frames).toEqual([]);
});

test('a same-depth box registered in a resize action microtask journals its first recheck', async () => {
  const { observeResize, render, root, box, log, uncaught } = fixture();
  const outer = box(root, 100), sibling = box(root, 30);
  const journal = line => log.push(line);
  observeResize(outer, ({ width }) => {
    log.push(['outer', width]);
    Promise.resolve().then(() => {
      observeResize(sibling, r => log.push(['sibling', r.width]), journal);
    });
  }, journal);

  render();
  await Promise.resolve();
  expect(log).toEqual([['outer', 100]]);

  render();
  expect(log).toEqual([
    ['outer', 100],
    'resize: ResizeObserver loop completed with undelivered notifications',
    ['sibling', 30],
  ]);
  expect(uncaught).toEqual([]);
});

test('a paused box that first changes between layouts reports its size without a loop line', () => {
  const { observeResize, render, root, box, log, uncaught } = fixture();
  const target = box(root, 100);
  observeResize(target, r => log.push(r.width), line => log.push(line));

  render();
  target.width = 200;
  render();

  expect(log).toEqual([100, 200]);
  expect(uncaught).toEqual([]);
});

test('an unchanged parent recheck does not lower the cutoff for a child action', () => {
  const { observeResize, render, root, box, log, uncaught } = fixture();
  const parent = box(root, 100), child = box(parent, 100);
  observeResize(parent, r => log.push(['parent', r.width]));
  observeResize(child, ({ width }) => {
    log.push(['child', width]);
    if (width === 200) child.width = 300;
  });

  render();
  child.width = 200;
  render();
  expect(log).toEqual([['parent', 100], ['child', 100], ['child', 200]]);

  render();
  expect(log.at(-1)).toEqual(['child', 300]);
  expect(uncaught).toEqual([]);
});
