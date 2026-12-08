// The browser supplies content-box measurements. Keep resize actions in its
// layout step so later observers see the layout they produce.
const UNDELIVERED = 'resize: ResizeObserver loop completed with undelivered notifications';
const registrations = new Map(), paused = new Set();
let cutoff = 0, nextFrame = false, finishRecheck, registrationOrder = 0;

function depthOf(el) {
  // Include slot and shadow-host edges in the flattened tree's depth.
  // An unrecognized depth is conservatively rechecked next frame.
  for (let depth = 1; depth <= 4096; depth++) {
    el = el.assignedSlot ?? el.parentElement ?? el.parentNode?.host;
    if (!el) return depth;
  }
  return Infinity;
}

function layoutSize(el) {
  if (!el.getClientRects().length) return null;
  if (el.ownerSVGElement) {
    const { width, height } = el.getBBox();
    return { inlineSize: width, blockSize: height };
  }
  const style = getComputedStyle(el);
  const px = property => parseFloat(style[property]) || 0;
  let width = px('width'), height = px('height');
  if (style.boxSizing === 'border-box') {
    const content = (size, start, end, outer, inner) => {
      const borders = px(`border${start}Width`) + px(`border${end}Width`);
      // Ignore rounding of the integer client and offset dimensions.
      const gutter = outer - inner - borders;
      return Math.max(0, size - borders - px(`padding${start}`) - px(`padding${end}`) - (gutter >= 2 ? gutter : 0));
    };
    width = content(width, 'Left', 'Right', el.offsetWidth, el.clientWidth);
    height = content(height, 'Top', 'Bottom', el.offsetHeight, el.clientHeight);
  }
  return style.writingMode.startsWith('horizontal')
    ? { inlineSize: width, blockSize: height }
    : { inlineSize: height, blockSize: width };
}

function sameSize(a, b) {
  return (a?.inlineSize ?? 0) === (b?.inlineSize ?? 0) && (a?.blockSize ?? 0) === (b?.blockSize ?? 0);
}

function remove(el) {
  registrations.delete(el);
  observer.unobserve(el);
  if (paused.delete(el) && !paused.size) {
    finishRecheck?.();
    finishRecheck = undefined;
  }
}

function pause(el, registration) {
  if (paused.has(el)) return;
  observer.unobserve(el);
  paused.add(el);
  if (!finishRecheck) {
    const promise = new Promise(resolve => { finishRecheck = resolve; });
    registration.track?.(promise);
  }
}

function reopen() {
  nextFrame = false;
  cutoff = 0;
  const finish = finishRecheck;
  finishRecheck = undefined;
  for (const el of paused) {
    if (!el.isConnected) { remove(el); continue; }
    registrations.get(el).rechecking = true;
    observer.observe(el);
  }
  paused.clear();
  // ResizeObserver samples after this frame's rAF callbacks. Keep the
  // recheck in flight until that layout has had its delivery opportunity.
  if (finish) requestAnimationFrame(finish);
}

const observer = new ResizeObserver(entries => {
  // The browser's cutoff can be shallower if another observer reported too.
  // Our own shallowest entry gives an upper bound on the browser's cutoff.
  const deliveries = [];
  let shallowest = Infinity;
  for (const { target, contentRect, contentBoxSize: [size] } of entries) {
    if (!target.isConnected) { remove(target); continue; }
    const registration = registrations.get(target);
    if (!registration) continue;
    const { rechecking, carriedOver, last } = registration;
    registration.rechecking = false;
    registration.carriedOver = false;
    // Reobserving resets the browser's last size. An unchanged sample
    // neither runs an action nor sets the cutoff for the next round.
    if (rechecking && last && sameSize(last, size)) continue;
    registration.last = size;
    // Compare two layout reads for the journal. CSSOM and ResizeObserver
    // can round the same size differently.
    registration.lastLayoutSize = layoutSize(target);
    shallowest = Math.min(shallowest, depthOf(target));
    deliveries.push({ target, contentRect, registration, carriedOver: rechecking && carriedOver });
  }
  if (!deliveries.length) return;
  cutoff = Math.max(cutoff, shallowest);
  if (!nextFrame) {
    nextFrame = true;
    requestAnimationFrame(reopen);
  }

  // The browser appends rearmed targets to its observer. Keep the delivery
  // order the actions would have had without temporarily unobserving them.
  deliveries.sort((a, b) => a.registration.order - b.registration.order);
  let journaled = false;
  for (const { target, contentRect, registration, carriedOver } of deliveries) {
    if (!target.isConnected) { remove(target); continue; }
    if (registrations.get(target) !== registration) continue;
    if (carriedOver && !journaled && registration.log) {
      registration.log(UNDELIVERED);
      journaled = true;
    }
    try { registration.deliver(contentRect); }
    catch (error) { reportError(error); }
  }
  // A resize action may change any observed box or move it in the tree.
  // Before the browser gathers the next round, take only the boxes it could
  // skip out of observation. Deeper boxes remain eligible in this layout.
  for (const [el, registration] of registrations) {
    if (!el.isConnected) remove(el);
    else if (paused.has(el) || depthOf(el) <= cutoff) {
      const size = layoutSize(el);
      registration.carriedOver = registration.last ? !sameSize(registration.lastLayoutSize, size) : size !== null;
      pause(el, registration);
    }
  }
  // Both hosts register boxes mounted by an action in promise callbacks.
  queueMicrotask(() => {
    for (const el of paused) {
      const registration = registrations.get(el);
      if (!registration.last) registration.carriedOver = layoutSize(el) !== null;
    }
  });
});

export function observeResize(el, deliver, log, track) {
  const registration = { deliver, log, track, order: ++registrationOrder, last: undefined, lastLayoutSize: null, rechecking: false, carriedOver: false };
  if (registrations.has(el)) remove(el);
  registrations.set(el, registration);
  if (cutoff && depthOf(el) <= cutoff) pause(el, registration);
  else observer.observe(el);
  return () => { if (registrations.get(el) === registration) remove(el); };
}

if (globalThis.exact) globalThis.exact.observeResize = observeResize;
