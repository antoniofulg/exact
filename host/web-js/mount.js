// Mounting the view: its regions (`when`, `match`, `each`), the adoption of a rendered page, in slices once its budget
// runs out, the boot, and the page's checkpoint.
import { rt as Link } from './rt-link.js';
import { inOrder, rowKey } from './rows.js';
import { servedKeyText } from './served-keys.js';
import { reloadOnGone } from './generation-reload.js';
import { viewChildren, listRow, listOwner, unwrapListItem, sheetLeaves, refreshPreparedLinkHrefs } from './navigation.js';
import { head } from './document.js';
import { BOOT_AUTOFOCUS, EARLY_FOCUS, autofocus, bootAutofocus, resumeAutofocus, waitRows } from './focus.js';
import {
  Owner,
  onEnd,
  scope,
  mounted,
  end,
  endAll,
  untracked,
  write,
  writeItem,
  sig,
  effect,
  memo,
  sampleInitializer,
  stood,
  commit,
  say,
  stageConsole,
  setQuiet,
  journal,
  inflight,
  Store,
  After,
  Paint,
  Hooks,
  presentArm,
  presentRows,
  data,
  Refused,
  Restoring,
  Why,
  startLate,
  Origin,
} from './rt.js';
import { clock, agentMode } from './clock.js';
import { at, mark, Mismatch } from './tree.js';
import { Leave, exiting } from './pieces.js';
import { Resources } from './resources.js';
import { conforms } from './shape.js';
// `Booting`: while the boot builds the view (`mount`); `start`: the page's time when it mounted, from which its wall
// clock runs, null before then. It may be 0 or less: a paused test clock can read 0 at the mount, and an adopted
// render's clock may have run longer than the page has.
export let Booting = false,
  start = null,
  // Whether the boot adopted the rendered page, so its document is the one the server sent (marks.js)
  Adopted = false;
export const booting = () => Booting && !Restoring;
export let Adopt = false,
  // The parents whose rows a keyed list adopted: one holding rows past the list's (a page built ahead, opened at a
  // query it was not built at) is no projection of this plan either (`mount`).
  AdoptedLists = new Set();
let Replaying = false;
/** Build fresh inside an adopted page (a virtualized list's rows). */
export function unadopted(f) {
  const a = Adopt;
  Adopt = false;
  try {
    return f();
  } finally {
    Adopt = a;
  }
}
/** Whether construction is adopting a rendered page. */
export const adopting = () => Adopt;
/** Placement by `portal` (portal.js), installed by a plan that says it. */
export let Portals = null;
export const usePortals = p => (Portals = p);
/** Adopt a rendered row under `w` (a virtualized list's, LLP 1048.001):
 * one that isn't this plan's projection is built afresh, alone. */
export function adoptRow(w, f) {
  const a = Adopt;
  Adopt = true;
  const endStage = !globalThis.__exactProduction ? stageConsole?.() : null;
  let mismatch = false,
    adopted = false;
  try {
    const out = f();
    adopted = true;
    return out;
  } catch (e) {
    if (!(e instanceof Mismatch)) throw e;
    if (!globalThis.__exactProduction) mismatch = true;
    say(`list: a row built afresh: ${e.message}`);
    w.textContent = '';
    w.$n = undefined;
  } finally {
    if (!globalThis.__exactProduction) endStage?.(!mismatch);
    Adopt = a;
    if (!a && !Replaying) Hooks.adopted?.(adopted);
  }
  return unadopted(f);
}
/** A `head` (LLP 1048.003 D1): its node, which the kernel keeps in the tree, and its fields, the page's while it is
 * the innermost active head (document.js, as runner/src/head.rs). The node is an empty comment, as a region's anchor
 * is: an element there would be a child to every rule of the page's sheet that counts children. Adopting, it is the
 * comment the page serves at the head's place. */
export function hd(p, fields) {
  const t = Adopt ? mark(p) : p.appendChild(document.createComment(''));
  t.$exactTree = true;
  onEnd(head(t, fields, effect, After));
}
function range(p) {
  if (Adopt) return [mark(p), null];
  const a = document.createComment(''),
    b = document.createComment('');
  p.append(a, b);
  return [a, b];
}
function leave(n) {
  Portals?.rescue(n);
  const shell = n.nodeType === 1 && n.hasAttribute('data-exact-list-item') ? n : null;
  n = shell ? listRow(shell) : n;
  if (n && !exiting(n)) Leave ? Leave(n) : sheetLeaves(n) || n.remove();
  if (shell?.parentNode) unwrapListItem(shell);
}
function clear(a, b) {
  Paint?.list(a.parentNode);
  for (let n = a.nextSibling; n !== b;) {
    const m = n.nextSibling;
    leave(n);
    n = m;
  }
}
function fragment(parent) {
  const frag = document.createDocumentFragment();
  frag.$listOwner = listOwner(parent);
  frag.$parent = parent;
  return frag;
}
function build(b, f, own) {
  const frag = fragment(b.parentNode);
  const s = scope(() => f(frag), own);
  b.before(frag);
  Paint?.list(b.parentNode);
  return s;
}
/** A region's first arm while adopting: built in place, then its end anchor. */
function adoptArm(p, f, own) {
  const s = f ? scope(() => f(p), own) : null;
  return [s, mark(p)];
}
// An owning task can refuse a new instance. Prepare its detached subtree during
// settlement, before any existing scope or DOM range is replaced. Null until the
// plan owns a task (schedule.js `ownedTasks`); then what a commit that stands
// runs to retire the preparations it superseded.
export let PrepareTasks = null;
export function taskRegions() { PrepareTasks = finishTaskScopes; }
const PreparedScopes = new Set();
/** Task owners follow the candidate regions, even while their DOM update waits. */
export function taskScopeLive(s) {
  for (; s; s = s.up) if (s.gone || s.taskCurrent?.() === false) return false;
  return true;
}
function prepareScope(s, current, used, forget) {
  s.taskCurrent = current;
  const prepared = { s, used, committed: false };
  PreparedScopes.add(prepared);
  (s.ends ??= []).push(() => { PreparedScopes.delete(prepared); forget(); });
  const keep = () => {};
  keep.refused = () => {
    if (!prepared.committed && !used()) {
      if (!s.gone) end(s);
      PreparedScopes.delete(prepared);
    }
  };
  stood(keep);
}
/** Once validation succeeds, retire preparations superseded before publication. */
function finishTaskScopes() {
  for (const p of PreparedScopes) {
    if (p.s.gone || p.used()) PreparedScopes.delete(p);
    else if (!untracked(() => taskScopeLive(p.s))) {
      end(p.s);
      PreparedScopes.delete(p);
    } else p.committed = true;
  }
}
function preparedView(view, own, parent) {
  const frag = fragment(parent);
  const s = view ? scope(() => view(frag), own, true) : null;
  return { frag, s, used: false };
}
// Set by compiled plans that declare `sharedElement` (motion.rs): an omitted `sh`
// argument then means the arm or row holds no `sharedElement` node. Without it
// (direct runtime tests), omitted `sh` stays conservative (`1`, any name).
export function sharedRegions() { Link.sharedRegions = true; }
function armRegion(p, subject, a0, a1, matched, sh) {
  let [a, b] = range(p), own = Owner, arm = -1, s = null;
  const guard = globalThis.__exactRender ? memo(subject) : null;
  if (guard) subject = guard;
  const bound = matched ? sig(null) : null;
  const choose = () => {
    const v = subject(), want = (matched ? v != null : v) ? 0 : a1 ? 1 : -1;
    if (matched && v != null) write(bound.n, v);
    return want;
  };
  const viewFor = want => {
    const view = presentArm(want < 0 ? null : want ? a1 : matched ? p2 => a0(p2, bound) : a0, subject, want, bound);
    return guard && view ? parent => {
      Owner.renderInputs = [guard.n];
      view(parent);
    } : view;
  };
  const pending = new Map();
  const ready = PrepareTasks ? memo(() => {
    const want = choose();
    return untracked(() => {
      let made = null;
      if (want !== arm && b) {
        made = pending.get(want);
        if (!made || made.s?.gone) {
          made = preparedView(viewFor(want), own, b.parentNode);
          pending.set(want, made);
          const prepared = made;
          if (made.s) prepareScope(made.s, () => ready().made === prepared,
            () => prepared.used, () => { if (pending.get(want) === prepared) pending.delete(want); });
        }
      }
      return { want, made };
    });
  }) : null;
  const currentScope = () => {
    if (s && ready) {
      const current = s;
      s.taskCurrent = () => ready().want === arm && s === current;
    }
  };
  effect(() => {
    const next = ready?.(), want = next ? next.want : choose();
    if (want === arm) return;
    arm = want;
    if (!b) return untracked(() => { [s, b] = adoptArm(p, viewFor(want), own); currentScope(); });
    untracked(() => {
      if (s) end(s);
      clear(a, b);
      if (next?.made) {
        next.made.used = true;
        s = next.made.s;
        pending.delete(want);
        const resync = Hooks.virtualListsIn?.(next.made.frag);
        refreshPreparedLinkHrefs(next.made.frag);
        b.before(next.made.frag);
        resync?.();
        mounted(s);
        Paint?.list(b.parentNode);
      } else {
        const view = viewFor(want);
        s = view ? build(b, view, own) : null;
      }
      Hooks.virtualRowChanged?.(b.parentNode);
      currentScope();
    });
  }).$r = () => ({ a, b, arm, s, matched, bound, a0, a1, subject, ready, sh });
}
/** `when`: arm 0 while the subject holds, else arm 1 (or nothing). */
export function when(p, subject, a0, a1, sh) { armRegion(p, subject, a0, a1, false, sh); }
/** `match`: arm 0 with the bound value while the subject is `some`, else arm 1. */
export function match(p, subject, a0, a1, sh) { armRegion(p, subject, a0, a1, true, sh); }
function markRow(r) {
  r.start.$rowKey = r.k;
  if (r.start !== r.end) r.start.$rowEnd = r.end;
  else r.start.$row = r;
}
/** An element replaced in place (e.g., `mde` swapping its textarea) keeps its `each` row anchor and key. */
export function replaceRowNode(from, to) {
  const r = from.$row;
  if (!r) return;
  if (r.start === from) r.start = to;
  if (r.end === from) r.end = to;
  if (Object.hasOwn(from, '$rowKey')) {
    to.$rowKey = from.$rowKey;
    delete from.$rowKey;
  }
  to.$row = r;
  delete from.$row;
}
/** `each`: rows by key in item order; a kept row keeps its elements, its
 * item and position are signals its bindings read. */
export function each(p, list, key, row, pure, _region, sh) {
  row = presentRows(row, list, key);
  const guard = globalThis.__exactRender ? memo(list) : null;
  if (guard) list = guard;
  let [a, b] = range(p),
    own = Owner;
  let rows = new Map(),
    single = false,
    order = null,
    // This list's rows that wait for a slice, until it next changes.
    waiting = null;
  const pending = new Map();
  const prepare = () => {
    const items = list(),
      // rows go where the end anchor is: at an arm's top, `p` is the fragment the arm was built in
      parent = b?.parentNode ?? p;
    // A key that reads more than its item and index (a slot) is read tracked, re-keying the rows as the runner's; a
    // pure one only where needed.
    const keyInputs = guard && !pure ? [] : null;
    const keys = pure
        ? null
        : items.map((item, i) => {
            if (!keyInputs) return key(() => item, () => i);
            const [value, inputs] = sampleInitializer(() => key(() => item, () => i));
            keyInputs.push(inputs);
            return value;
          }),
      keyAt = i =>
        keys
          ? keys[i]
          : key(
              () => items[i],
              () => i,
            );
    return untracked(() => {
      // Conditional arms leave their build fragment.
      if (b) p = a.parentNode;
      // Rows moving or leaving are adopted rows (a row waiting for its slice
      // shows its rendered values until then, and adopts at the current ones).
      // Another list's waiting rows keep their slices: no row's adoption reads
      // outside its own element.
      if (b && waiting?.size) for (const x of [...waiting]) adoptLazy(x);
      // Keys that didn't move: new items to their rows, nothing else (LLP 1071.000 D2).
      if (pure && order && items.length === order.length) {
        let i = 0;
        for (; i < items.length; i++) {
          const item = items[i],
            r = order[i];
          if (r.item.n.v === item) continue;
          const k = keyAt(i);
          if (rowKey(k) !== r.k) break;
          writeItem(r.item.n, item);
        }
        if (i === items.length) return;
      }
      // A row's place in the last pass is its `at`; repeats count once a key repeats.
      const next = new Map(),
        gone = new Map(rows),
        seen = new Map();
      items.forEach((item, i) => {
        const k = rowKey(keyAt(i), next, seen);
        const inputs = guard ? [guard.n, ...(keyInputs?.[i] ?? [])] : null;
        if (k.startsWith('d')) journal.push(`each: repeated key ${k}`);
        let r = rows.get(k) ?? pending.get(k);
        if (r?.s?.gone) r = null;
        if (r) {
          if (inputs && r.s) r.s.renderInputs = inputs;
          gone.delete(k);
          r.old = r.at;
          if (!Object.is(r.item.n.v, item)) writeItem(r.item.n, item);
          if (r.index.n.v !== i) write(r.index.n, i);
        } else if (!b) {
          // Adopting: the row's elements are in place, in item order.
          r = { k, item: sig(item), index: sig(i) };
          AdoptedLists.add(p);
          if (single && i && performance.now() > AdoptBy) {
            // Past the adoption's budget, a row of one element waits for a
            // slice (`lazy`); a press on it or a change to its list adopts it first.
            let e = at(p);
            while (e && e.nodeType !== 1) e = e.nextSibling;
            if (!e) throw new Mismatch(`adoption: expected a row, found nothing`);
            p.$n = e.nextSibling;
            r.start = r.end = e;
            lazy([p, r, row, own, (waiting ??= new Set())]);
          } else {
            const next = at(p),
              last = next ? next.previousSibling : p.lastChild;
            // A served row of anything but one element begins at its own anchor.
            const served = next?.nodeType === 8 ? mark(p) : null;
            r.s = buildRow(p, r, row, own, false, inputs);
            // A row of one element is that element, as a fresh build keeps it
            // (a region at its top would have put its own anchors beside it).
            const first = last ? last.nextSibling : p.firstChild;
            if (served) [r.start, r.end] = [served, mark(p)];
            else if (first && first.nodeType === 1 && first.nextSibling === at(p)) r.start = r.end = first;
            else {
              r.start = document.createComment('');
              p.insertBefore(r.start, first ?? at(p));
              r.end = mark(p);
            }
            if (!i) single = r.start.nodeType === 1;
          }
        } else {
          r = { k, item: sig(item), index: sig(i) };
          const frag = fragment(parent);
          r.s = buildRow(frag, r, row, own, !!PrepareTasks, inputs);
          if (PrepareTasks) {
            pending.set(k, r);
            const made = r;
            prepareScope(r.s, () => (prepared()?.next ?? rows).get(k) === made,
              () => !made.frag, () => { if (pending.get(k) === made) pending.delete(k); });
          }
          // A row of one element is that element (a region at its top would
          // have put its own anchors beside it); any other is bracketed.
          if (frag.childNodes.length === 1 && frag.firstChild.nodeType === 1) r.start = r.end = frag.firstChild;
          else {
            r.start = document.createComment('');
            r.end = document.createComment('');
            frag.prepend(r.start);
            frag.append(r.end);
          }
          r.frag = frag;
        }
        r.k = k;
        markRow(r);
        if (PrepareTasks && r.s) r.s.taskCurrent = () => (prepared()?.next ?? rows).get(k) === r;
        next.set(k, r);
      });
      return { next, gone, parent };
    });
  };
  const prepared = PrepareTasks ? memo(prepare) : prepare;
  effect(() => {
    const result = prepared();
    if (!result) return;
    untracked(() => {
      const { next, gone } = result;
      // Resolve the live parent from the anchor at apply time: a nested `each`
      // prepared inside a `when` arm moves from the arm's fragment into the DOM
      // before its own row update runs.
      const parent = b?.parentNode ?? result.parent;
      const list = (order = [...next.values()]);
      for (let i = 0; i < list.length; i++) list[i].at = i;
      // Every row goes and the region is all its parent holds: emptied at once, but not where the parent holds a modal
      // route, which may leave (navigation.js `sheetLeaves`).
      if (
        gone.size &&
        b &&
        !Leave &&
        list.every(r => r.frag) &&
        !a.previousSibling &&
        !b.nextSibling &&
        !viewChildren(parent).some(r => ['modal', 'popover'].includes(r.getAttribute('navigationPresentation')))
      ) {
        endAll(gone);
        Portals?.rescue(parent);
        parent.textContent = '';
        parent.append(a, b);
      } else if (gone.size) {
        endAll(gone);
        for (const r of gone.values()) {
          let n = r.start;
          while (n) {
            const m = n.nextSibling;
            leave(n);
            if (n === r.end) break;
            n = m;
          }
        }
      }
      // Order, from the last row back: kept rows on the longest run already in
      // order stay; any other moves before the row after it; new rows go in
      // one fragment per run.
      if (b) {
        const stay = inOrder(list);
        let anchor = b,
          batch = null,
          first = null,
          batchScopes = null;
        const flush = () => {
          if (batch) {
            const resync = batchScopes ? Hooks.virtualListsIn?.(batch) : null;
            if (batchScopes) refreshPreparedLinkHrefs(batch);
            parent.insertBefore(batch, anchor);
            resync?.();
            if (batchScopes) for (let j = batchScopes.length - 1; j >= 0; j--) mounted(batchScopes[j]);
            anchor = first;
            batch = null;
            batchScopes = null;
          }
        };
        for (let i = list.length - 1; i >= 0; i--) {
          const r = list[i];
          if (r.frag) {
            if (batch) batch.prepend(r.frag);
            else batch = r.frag;
            if (r.s?.deferMount) (batchScopes ??= []).push(r.s);
            first = r.start;
            r.frag = null;
            pending.delete(r.k);
            continue;
          }
          flush();
          if (!stay.has(i) && Portals) Portals.moveRange(parent, r.start, r.end, anchor);
          else if (!stay.has(i)) {
            const f = document.createDocumentFragment();
            let n = r.start;
            while (n) {
              const m = n.nextSibling;
              f.append(n);
              if (n === r.end) break;
              n = m;
            }
            parent.insertBefore(f, anchor);
          }
          anchor = r.start;
        }
        flush();
      }
      rows = next;
      Paint?.list(parent);
      if (b) Hooks.virtualRowChanged?.(parent);
      b ??= mark(p);
    });
  }).$r = () => ({ a, b, rows, order, pure, list, key, prepared: prepared !== prepare ? prepared : null, sh, lazy: !!waiting?.size }); // for shared.js
}
// Adoption in slices (LLP 1048.001): a keyed list's rows adopt in the
// adoption's own task until its budget runs out, then in tasks of a few
// milliseconds after it, so no one task holds the page. A row still waiting
// adopts as the reader's pointer or focus reaches it, before a press, key or
// edit can (page-checkpoint.js `hear`); a list that changes adopts its own
// rows still waiting first. A waiting row shows its rendered values, and its
// bindings take the current ones when it adopts (a structure that no longer
// matches builds that row afresh). Only a row of one element can wait: the
// document does not say where any other row ends until the row is built, so
// a list of such rows adopts whole, in the boot or in the slice that reaches it.
const ADOPT_MS = 16,
  SLICE_MS = 8;
let AdoptBy = Infinity;
// `LazyLists`, each list's waiting rows, and `AdoptingLazy`, whether a waiting row is being adopted or built, are the
// boot's autofocus's (focus.js `waitRows`), kept only where the plan can carry autofocus on a rendered document.
const Lazy = [],
  LazyRows = new Map(),
  LazyLists = BOOT_AUTOFOCUS ? new Set() : null;
let LazyAt = 0,
  LazyTask = null,
  AdoptingLazy = 0;
let RecordingControls = null;
export const REPLAY_SITE = 'data-exact-replay';
/** Collect a replacement's control identities while its row builds. */
export function recordControlSites(sites, build) {
  const was = RecordingControls;
  RecordingControls = sites;
  try {
    return build();
  } finally {
    RecordingControls = was;
  }
}
function buildRow(p, r, row, own, prepared, inputs) {
  return scope(() => {
    if (Adopt || RecordingControls || globalThis.__exactRender) Owner.$eachKey = r.k;
    if (inputs) Owner.renderInputs = inputs;
    row(p, r.item, r.index, r.k);
  }, own, prepared);
}
/** The site fixes a control's enclosing arms for this plan. Row keys supply the dynamic part of its identity. */
export function controlSite(el, site) {
  if (!globalThis.__exactRender && !RecordingControls) return;
  const keys = [];
  for (let s = Owner; s; s = s.up) {
    if (s.$row) {
      keys.push(s.$row.wrapper.getAttribute('data-listitemkey'));
    } else if (s.$eachKey !== undefined) {
      const [, repeat, kind, value] = /^(?:d(\d+):)?(string|number|boolean):([\s\S]*)$/.exec(s.$eachKey);
      if (kind === 'string' && !value.isWellFormed()) return;
      keys.push(servedKeyText(kind === 'string' ? value : kind === 'number' ? Number(value) : value === 'true', Number(repeat ?? 0)));
    }
  }
  if (!keys.length || keys.includes(null)) return;
  const id = `${site} ${keys.reverse().join(' ')}`;
  if (RecordingControls) RecordingControls.set(id, RecordingControls.has(id) ? null : el);
  else el.setAttribute(REPLAY_SITE, id);
}
/** Whether a rendered row still waits to be adopted. */
export const rowsWait = () => LazyRows.size > 0;
// Each list's waiting set holds its rows in ascending DOM order, so its first live row is its earliest.
function waitingForAutofocus(el, inside) {
  if (!LazyLists.size) return false;
  if (inside) return !!Waiting.at(el);
  for (const set of LazyLists) {
    for (const x of set) {
      const row = x[1].start;
      if (x[1].s || x[3]?.gone || !row.isConnected) { set.delete(x); LazyRows.delete(row); continue; }
      if (!el || row === el || (row.compareDocumentPosition(el) & 4)) return true;
      break;
    }
    if (!set.size) LazyLists.delete(set);
  }
  return false;
}
if (BOOT_AUTOFOCUS) waitRows(waitingForAutofocus, () => Booting || AdoptingLazy > 0);
// `x`: a waiting row's parent, row, builder, owner and its list's waiting rows.
function lazy(x) {
  Paint?.wait(x[1].start);
  Lazy.push(x);
  LazyRows.set(x[1].start, x);
  x[4].add(x);
  if (BOOT_AUTOFOCUS) LazyLists.add(x[4]);
}
/** Adopt in place. On a rebuild, give the reader the replacement for each proven control. */
function adoptLazy(x, defer = false) {
  const [p, r, row, own, waiting] = x,
    old = r.start;
  LazyRows.delete(old);
  waiting.delete(x);
  // A row whose list left (its region's arm ended) has nothing to adopt.
  if (r.s || own?.gone || !old.isConnected) return false;
  const keep = Documents?.keep(old),
    save = p.$n,
    a = Adopt;
  p.$n = old;
  Adopt = true;
  const endStage = !globalThis.__exactProduction ? stageConsole?.() : null;
  let mismatch = false,
    adopted = false,
    restore;
  if (BOOT_AUTOFOCUS) AdoptingLazy++;
  try {
    r.s = buildRow(p, r, row, own);
    adopted = true;
    return false;
  } catch (e) {
    if (!(e instanceof Mismatch)) throw e;
    if (!globalThis.__exactProduction) {
      mismatch = true;
      endStage?.(false);
    }
    say(`each: a row built afresh: ${e.message}`);
    Adopt = false;
    const frag = fragment(p);
    const build = () => buildRow(frag, r, row, own);
    const sites = keep && new Map();
    r.s = keep ? recordControlSites(sites, build) : build();
    restore = keep?.(frag, sites);
    if (frag.childNodes.length === 1 && frag.firstChild.nodeType === 1) r.start = r.end = frag.firstChild;
    else {
      r.start = document.createComment('');
      r.end = document.createComment('');
      frag.prepend(r.start);
      frag.append(r.end);
    }
    old.replaceWith(frag);
  } finally {
    if (BOOT_AUTOFOCUS) AdoptingLazy--;
    if (!globalThis.__exactProduction && !mismatch) endStage?.(true);
    markRow(r);
    Adopt = a;
    p.$n = save;
    if (!a && !Replaying) {
      if (defer && adopted) queueMicrotask(() => Hooks.adopted?.(true));
      else Hooks.adopted?.(adopted);
    }
  }
  return { focus: restore?.() ?? false };
}
// A language change adopts every waiting row, whose text is the render's (language-assets.js; a build with languages
// exports this).
function adoptAll() {
  while (LazyAt < Lazy.length) adoptLazy(Lazy[LazyAt++]);
  lazyDone();
}
function lazyDone() {
  // A waiting row may hold the page's scroller, which the page's marks see only once the row is adopted. The last
  // one adopted, by a slice or by the reader's act, the marks are run (document-scroll.js `markDocument`): a change
  // of the mark here turns the root's `display` under the rows adopted before, laid out under the mark as it was.
  if (Lazy.length && !LazyRows.size) Hooks.documentScroll?.mark();
  if (LazyAt < Lazy.length || !Lazy.length) return;
  Lazy.length = LazyAt = 0;
  LazyRows.clear();
  inflight.n--;
  Documents?.hear(document.getElementById('exact-root'));
  if (BOOT_AUTOFOCUS) resumeAutofocus();
}
// What page-checkpoint.js adopts waiting rows with as the reader reaches them: the row a node is in, its adoption
// outside a commit, and the check that none waits any more.
const Waiting = {
  at(target) {
    for (let n = target; n && n.nodeType === 1; n = n.parentNode) {
      const x = LazyRows.get(n);
      if (x) return x;
    }
  },
  adopt(x, defer) {
    const rebuilt = adoptLazy(x, defer);
    Paint?.flush();
    return rebuilt;
  },
  done: lazyDone,
};
/** A drag from outside the page sends none of the pointer events that adopt a waiting row, so the file drop guard adopts
 * the row on the drag's path before the drop owners choose a zone. Answers whether that row was built afresh. */
export function adoptDropTarget(path) {
  if (!LazyRows.size) return false;
  for (const node of path) {
    const row = node.nodeType === 1 && LazyRows.get(node);
    if (!row) continue;
    const rebuilt = Waiting.adopt(row, true);
    Waiting.done();
    return !!rebuilt;
  }
  return false;
}
function slice() {
  LazyTask = null;
  const end = performance.now() + SLICE_MS;
  // A row that adopts here adopts the rows of a list inside it until the slice ends; the rest wait for later slices
  // (rows of one element, as in the boot).
  AdoptBy = end;
  try {
    while (LazyAt < Lazy.length && performance.now() < end) adoptLazy(Lazy[LazyAt++]);
  } finally {
    AdoptBy = Infinity;
  }
  Paint?.flush();
  if (LazyAt < Lazy.length) {
    if (BOOT_AUTOFOCUS) resumeAutofocus();
    LazyTask = post(slice);
  } else lazyDone();
}
const post = f =>
  globalThis.scheduler?.postTask ? scheduler.postTask(f, { priority: 'user-visible' }) : setTimeout(f);
// ---------------------------------------------------------------- boot
/** What a page does once whatever its state (`work`, which the entry names: build.mjs), in a task of its own after
 * `waits`; the promise settles in the next task, where the entry starts the first render. A reader's press made
 * meanwhile waits for one of the two tasks, not for both as one. A piece that throws is said and the rest still run.
 * Null under the agent's clock and in a render, whose first render starts in the entry's own task. */
export const ahead = (work, waits) =>
  typeof document !== 'object' || agentMode()
    ? null
    : Promise.all(waits).then(() => new Promise(next => {
        for (const f of work) {
          try {
            f();
          } catch (e) {
            say(`ahead of the first render: ${e?.message ?? e}`);
          }
        }
        post(next);
      }));
/** Build the view into `#exact-root` and start the clock. */
export function mount(f, after, defer) {
  const root = document.getElementById('exact-root');
  // A press on a `retainFocus` node keeps the focus where it is (an
  // editor's), as the web host's glue does: the browser's focus move on
  // pointerdown is prevented, unless the contact is on an editor.
  root?.addEventListener('pointerdown', ev => {
    const t = ev.target;
    if (!(t.closest?.('input, textarea, select') || t.isContentEditable) && t.closest?.('[retainFocus="true"]'))
      ev.preventDefault();
  });
  // Under the agent, and in a render, the clock is the driver's: no timer runs by itself.
  clock.agent = agentMode();
  // (a build kept no more: the page again, once)
  if (!clock.agent && typeof window !== 'undefined') reloadOnGone(window);
  Store.load();
  // Ask again each page answer that read the store when the device's store holds the app's own entries, which the
  // render never had (LLP 1048.000 D6); `res` does so for one made later. A dev reload's carried answers have no page
  // checkpoint, so this rule does not apply to them, as in the runner's carried boot.
  if (Store.map.size && checkpoint().kept) {
    for (const r of Resources) {
      if (r.store && r.stand === 'page' && !r.fault) {
        r.baked = true;
      }
    }
  }
  if (EARLY_FOCUS) checkpoint();
  // The reader's acts are taken before the boot changes the document: emptying it blurs its focused field, which is no
  // act of the reader's.
  const replay = Documents?.early(Waiting, root);
  // A document whose page links no reader (page-checkpoint.js: its plan renders none) is built afresh, as one
  // rendered at another location or without its named answers.
  if (checkpoint().afresh || (!Documents && document.querySelector('script[type="application/vnd.exact.checkpoint"]')))
    root.textContent = '';
  const bootCause = Origin.current ?? Origin.cause();
  // End the view if its commit is refused after `scope` returns (the list check below, settlement, or its tree
  // update), before rollback settles and flushes; a throw inside `f` ends its scope in `scope`.
  const buildView = () => {
    const view = scope(() => f(root));
    stood(Object.assign(() => {}, { refused: () => { if (!view.gone) end(view); } }));
  };
  const attempt = fresh => {
    let built = false;
    Adopt = !fresh && !!(checkpoint().kept && root.firstChild);
    // Elapsed time continues from where a render's clock stopped.
    start = clock.start = performance.now() - clock.now;
    const adopting = Adopt;
    AdoptBy = performance.now() + ADOPT_MS;
    Booting = true;
    const endStage = !globalThis.__exactProduction && adopting ? stageConsole?.() : null;
    if (!globalThis.__exactProduction) setQuiet?.(2);
    let booted = Origin.as(bootCause, () =>
      commit(
        () => {
          startLate();
          buildView();
          for (const p of AdoptedLists) {
            let n = at(p);
            while (n && n.nodeType !== 1) n = n.nextSibling;
            if (n) throw new Mismatch("adoption: a list's document holds more rows than its items");
          }
          built = true;
        },
        adopting ? 'adopt' : 'boot',
      ),
    );
    if (!globalThis.__exactProduction) setQuiet?.(0);
    AdoptedLists.clear();
    Adopt = false;
    AdoptBy = Infinity;
    if (!built || booted === false) {
      Lazy.length = LazyAt = 0;
      LazyRows.clear();
      if (BOOT_AUTOFOCUS) LazyLists.clear();
    }
    Adopted = adopting && built && booted !== false;
    if (!Adopted) Hooks.adopted?.(false);
    if (!globalThis.__exactProduction) endStage?.(Adopted);
    if (!built && adopting && !Refused?.deferBoot) {
      // The document isn't this plan's projection: build afresh (and say so).
      say(`adoption abandoned ${Why}`);
      root.textContent = '';
      if (!globalThis.__exactProduction) setQuiet?.(2);
      booted = Origin.as(bootCause, () =>
        commit(() => {
          startLate();
          buildView();
          built = true;
        }, 'boot'),
      );
      if (!globalThis.__exactProduction) setQuiet?.(0);
    }
    Booting = false;
    return built && booted !== false;
  };
  const finishMount = () => {
    // the runner's journal line (LLP 1012 logs)
    say(`boot: ${root.getElementsByTagName('*').length} nodes, epoch ${clock.epoch}`);
    if (Adopted) say('adopted the document');
    // Rows waiting are in flight, for the agent's `clock settle`.
    if (Lazy.length) {
      inflight.n++;
      Documents?.hear(root, Waiting);
      LazyTask = post(slice);
    }
    root.dataset.bootMs = String(Math.round(performance.now()));
    // The document's autofocus (LLP 1035.000 D9), then each commit's mounts (`commit`, focus.js). A rendered page offers
    // it once the rows the reader reached are adopted and before the reader's early acts replay (page-checkpoint.js).
    // Replay pre-activation input before reconciling resting hover, including lazy rows adopted during replay,
    // so a later pointer move cannot run a hover handler that removes an earlier click's target.
    let replayed = false;
    Replaying = true;
    try {
      if (BOOT_AUTOFOCUS && replay) replay(bootAutofocus, Adopted);
      else {
        autofocus(root);
        replay?.();
      }
      replayed = true;
    } finally {
      Replaying = false;
      if (Adopted) Hooks.adopted?.(replayed);
    }
    return after?.();
  };
  const qBefore = data.q.length;
  if (!attempt(false)) {
    root.textContent = '';
    if (defer && Refused?.deferBoot) {
      data.q.length = qBefore;
      for (const r of Resources) r.waiting = false;
      defer(() => {
        data.skipBaked = true;
        let ok;
        try {
          ok = attempt(true);
        } finally {
          data.skipBaked = false;
        }
        if (!ok) {
          if (EARLY_FOCUS) replay?.(null);
          root.textContent = '';
          throw new Error(`boot refused ${Why}`);
        }
        return finishMount();
      });
      return null;
    }
    if (EARLY_FOCUS) replay?.(null);
    // A boot whose settlement refused (a derive outside its type) is refused whole, as `Runner::boot` fails: nothing
    // shows.
    throw new Error(`boot refused ${Why}`);
  }
  return finishMount();
}
/** The page's checkpoint (LLP 1048.000 D6; page-checkpoint.js `read`), read once: none on a page whose plan renders no
 * document, which links no reader. */
let Checkpoint = null,
  Documents = null;
// A document's answer from the reader's own device was the render's: `res` asks it again, as a bake's
// (LLP 1048.007 D2).
export const READER = new Set(['exactViewport', 'exactPage']);
export const documents = d => {
  Documents = d;
};
export const checkpoint = () => (Checkpoint ??= Documents?.read() ?? { kept: null });
/** A declared resource's page answer when it names `source` and fits `type` (a list's element's: each.js
 * `keptMember`). */
export function keptAnswer(name, source, type) {
  const kept = checkpoint().kept?.get(name),
    answer = kept?.source === source ? kept.answers.find(a => a[4] === undefined) : undefined;
  return answer && (!type || conforms(answer[1], type)) ? answer : undefined;
}
