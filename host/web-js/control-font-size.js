// Kernel-parity validation, numeric normalization, and clamping for dynamic `font-size`
// bindings on `-exact-control-size` `select`/`input` controls (LLP 1069.011.001 D8, #3641).
// Imported only by plans that bind a dynamic `font-size` on such a control.
import { hasCssFunction } from './regions.js';
import { invalidStyle } from './rt.js';

const FS_WS = /^[\t\n\f\r ]+|[\t\n\f\r ]+$/g;
const FS_NUM = /^[+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?$/i;
const FS_LEN = /^([+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?)(px|rem|em|ch|lh|[sld]?v[wh]|vmin|vmax|cq[whib]|cqmin|cqmax)$/i;
const FS_PX = /^([+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?)px$/i;
const FS_PX_UNIT = { px: 1, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6, pt: 96 / 72, pc: 16, ch: 8, lh: 16 };
const FS_MATH_UNIT = /^(?:rem|[sld]?v[wh]|vmin|vmax|cq[whib]|cqmin|cqmax)$/i;
const FS_MATH_CONST = { e: Math.E, pi: Math.PI, infinity: Infinity, '-infinity': -Infinity, nan: NaN };
const FS_MATH_FN = /^(?:calc|min|max|clamp)$/i;
const FS_MATH_CALL = /^(?:calc|min|max|clamp)\(/i;
const FS_FLOOR = 'max(var(--exact-control-floor,0px),1em)';
const FS_AUTHORED_PROP = '--exact-control-authored-font-size';
const FS_AUTHORED_CLAMP = `max(var(--exact-control-floor,0px),var(${FS_AUTHORED_PROP}))`;
const FS_LARGEST = 33_554_432;

// Literal `-0` is unsigned zero per CSS Values 4 §10.9.2 (`kernel/src/style/calc/parse.rs`).
const fsParseNum = (s) => Math.max(-Number.MAX_VALUE, Math.min(Number.MAX_VALUE, Number(s) + 0));

const fsWrap = (v) =>
  FS_MATH_CALL.test(v)
    ? { ok: true, authored: v, css: FS_AUTHORED_CLAMP }
    : { ok: true, authored: null, css: `max(var(--exact-control-floor,0px),${v})` };

const fsPick = (a, b, isMax) => {
  if (Number.isNaN(a) || Number.isNaN(b)) return NaN;
  const aFirst = a === b ? Object.is(a, -0) !== isMax : (a < b) !== isMax;
  return aFirst ? a : b;
};

const fsVal = (v, u) =>
  Number.isNaN(v) ? `(NaN * 1${u})`
  : v === Infinity ? `(infinity * 1${u})`
  : v === -Infinity ? `(-infinity * 1${u})`
  : Object.is(v, -0) ? `(-1 * 0${u})`
  : `${v}${u}`;

const fsStrip = (s) => (s.startsWith('(') && s.endsWith(')') ? s.slice(1, -1) : s);

const fsIsPure = (node) => node.terms !== undefined && !node.rest?.length;

const fsCss = (node) => {
  if (node.s !== undefined) return node.s;
  const entries = [...node.terms].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
  const rest = node.rest ?? [];
  if (entries.length === 1 && !rest.length) return fsVal(entries[0][1], entries[0][0]);
  if (!entries.length && rest.length === 1) return rest[0].sign < 0 ? `(-1 * ${rest[0].s})` : rest[0].s;
  const parts = [];
  for (const [u, v] of entries) {
    if (!parts.length) parts.push(fsVal(v, u));
    else if (v < 0 && !Number.isNaN(v)) parts.push(` - ${fsVal(-v, u)}`);
    else parts.push(` + ${fsVal(v, u)}`);
  }
  for (const { sign, s } of rest) {
    if (!parts.length) parts.push(sign < 0 ? `(-1 * ${s})` : s);
    else if (sign < 0) parts.push(` - ${s}`);
    else parts.push(` + ${s}`);
  }
  return `(${parts.join('')})`;
};

const fsAdd = (a, b, minus) => {
  const terms = new Map();
  const rest = [];
  const push = (node, neg) => {
    if (node.s !== undefined) {
      rest.push({ sign: neg ? -1 : 1, s: node.s });
      return;
    }
    for (const [u, v] of node.terms) {
      terms.set(u, (terms.get(u) ?? 0) + (neg ? -v : v));
    }
    if (node.rest) {
      for (const item of node.rest) {
        rest.push({ sign: neg ? -item.sign : item.sign, s: item.s });
      }
    }
  };
  push(a, false);
  push(b, minus);
  return rest.length ? { t: 'l', terms, rest } : { t: 'l', terms };
};

const fsScale = (a, k) => {
  if (fsIsPure(a)) {
    const terms = new Map();
    for (const [u, v] of a.terms) terms.set(u, v * k);
    return { t: 'l', terms };
  }
  const ks = Number.isNaN(k) ? 'NaN'
    : k === Infinity ? 'infinity'
    : k === -Infinity ? '-infinity'
    : Object.is(k, -0) ? '(-1 * 0)'
    : String(k);
  return { t: 'l', s: `(${ks} * ${fsCss(a)})` };
};

const fsMinMax = (args, isMax) => {
  const out = [];
  for (const arg of args) {
    if (fsIsPure(arg) && arg.terms.size === 1) {
      const [[u, v]] = arg.terms;
      const existing = out.find((o) => fsIsPure(o) && o.terms.size === 1 && o.terms.has(u));
      if (existing) {
        existing.terms.set(u, fsPick(existing.terms.get(u), v, isMax));
        continue;
      }
    }
    out.push(fsIsPure(arg) ? { t: 'l', terms: new Map(arg.terms) } : arg);
  }
  if (out.length === 1) return out[0];
  return { t: 'l', s: `${isMax ? 'max' : 'min'}(${out.map((x) => fsStrip(fsCss(x))).join(', ')})` };
};

const fsClamp = (lo, val, hi) => {
  const present = [lo, val, hi].filter(Boolean);
  const unit = present.every((a) => fsIsPure(a) && a.terms.size === 1) ? [...val.terms.keys()][0] : null;
  if (unit && present.every((a) => a.terms.has(unit))) {
    let x = val.terms.get(unit);
    if (hi) x = fsPick(x, hi.terms.get(unit), false);
    if (lo) x = fsPick(lo.terms.get(unit), x, true);
    return { t: 'l', terms: new Map([[unit, x]]) };
  }
  return { t: 'l', s: `clamp(${[lo, val, hi].map((x) => (x ? fsStrip(fsCss(x)) : 'none')).join(', ')})` };
};

function fsTokens(raw) {
  const out = [];
  let i = 0, ws = false;
  const n = raw.length;
  const esc = () => {
    if (i + 1 >= n || /[\n\f\r]/.test(raw[i + 1])) return null;
    i++;
    const h = /^[0-9a-f]{1,6}/i.exec(raw.slice(i));
    if (h) {
      i += h[0].length;
      if (i < n && /[\t\n\f\r ]/.test(raw[i])) {
        if (raw[i] === '\r' && raw[i + 1] === '\n') i++;
        i++;
      }
      const cp = parseInt(h[0], 16);
      return cp === 0 || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff) ? '\uFFFD' : String.fromCodePoint(cp);
    }
    return raw[i++];
  };
  const ident = () => {
    let s = '';
    while (i < n) {
      if (raw[i] === '\\') {
        const c = esc();
        if (c === null) return null;
        s += c;
      } else if (/[\w\u0080-\uffff-]/.test(raw[i])) s += raw[i++];
      else break;
    }
    return s;
  };
  const isIdentStart = (at) => {
    const ch = raw[at];
    if (!ch) return false;
    if (ch === '\\' || /[a-z_\u0080-\uffff]/i.test(ch)) return true;
    return ch === '-' && (raw[at + 1] === '\\' || /[a-z_\u0080-\uffff-]/i.test(raw[at + 1] ?? ''));
  };
  const isNumStart = (at) => {
    let j = at;
    if (raw[j] === '+' || raw[j] === '-') j++;
    return /\d/.test(raw[j] ?? '') || (raw[j] === '.' && /\d/.test(raw[j + 1] ?? ''));
  };
  while (i < n) {
    const c = raw[i];
    if (/[\t\n\f\r ]/.test(c)) { ws = true; i++; continue; }
    if (c === '/' && raw[i + 1] === '*') { const end = raw.indexOf('*/', i + 2); i = end < 0 ? n : end + 2; continue; }
    if ('(),*/'.includes(c)) { out.push({ k: c, ws }); ws = false; i++; continue; }
    if ((c === '+' || c === '-') && !isNumStart(i) && !(c === '-' && isIdentStart(i))) {
      out.push({ k: c, ws }); ws = false; i++; continue;
    }
    if (isNumStart(i)) {
      const num = /^[+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?/i.exec(raw.slice(i));
      if (!num) return null;
      i += num[0].length;
      if (raw[i] === '%') return null;
      const unit = isIdentStart(i) ? ident() : '';
      if (unit === null) return null;
      out.push({ k: unit ? 'd' : 'n', v: num[0], u: unit.toLowerCase(), ws });
      ws = false;
      continue;
    }
    if (isIdentStart(i)) {
      const id = ident();
      if (!id) return null;
      if (raw[i] === '(') { i++; out.push({ k: 'f', v: id.toLowerCase(), ws }); }
      else out.push({ k: 'i', v: id.toLowerCase(), ws });
      ws = false;
      continue;
    }
    return null;
  }
  return out;
}

/** Kernel-parity CSS length math parser and simplifier for `StyleId::FontSize` (`kernel/src/style/calc`). */
function parseFontSizeMath(raw) {
  const toks = fsTokens(raw);
  if (!toks || !toks.length || toks[0].k !== 'f' || !FS_MATH_FN.test(toks[0].v)) return null;
  let i = 0, values = 0;
  const sum = (d) => {
    let left = prod(d);
    if (!left) return null;
    while (i < toks.length && (toks[i].k === '+' || toks[i].k === '-')) {
      const op = toks[i];
      if (!op.ws || i + 1 >= toks.length || !toks[i + 1].ws) return null;
      i++;
      const right = prod(d);
      if (!right || right.t !== left.t) return null;
      left = left.t === 'n'
        ? { t: 'n', v: op.k === '-' ? left.v - right.v : left.v + right.v }
        : fsAdd(left, right, op.k === '-');
    }
    return left;
  };
  const prod = (d) => {
    const first = atom(d);
    if (!first) return null;
    let len = first.t === 'l' ? first : null;
    let k = first.t === 'n' ? first.v : 1;
    let hasK = first.t === 'n';
    while (i < toks.length && (toks[i].k === '*' || toks[i].k === '/')) {
      const op = toks[i++].k;
      const right = atom(d);
      if (!right) return null;
      if (op === '/') {
        if (right.t !== 'n') return null;
        k *= 1 / right.v;
        hasK = true;
      } else if (right.t === 'l') {
        if (len) return null;
        len = right;
      } else {
        k *= right.v;
        hasK = true;
      }
    }
    if (!len) return { t: 'n', v: k };
    return hasK ? fsScale(len, k) : len;
  };
  const atom = (d) => {
    const t = toks[i++];
    if (!t) return null;
    if (t.k === 'n') return ++values <= 32 ? { t: 'n', v: fsParseNum(t.v) } : null;
    if (t.k === 'i') return Object.hasOwn(FS_MATH_CONST, t.v) && ++values <= 32 ? { t: 'n', v: FS_MATH_CONST[t.v] } : null;
    if (t.k === 'd') {
      if (++values > 32) return null;
      const num = fsParseNum(t.v);
      if (Object.hasOwn(FS_PX_UNIT, t.u)) {
        return { t: 'l', terms: new Map([['px', num * FS_PX_UNIT[t.u]]]) };
      }
      if (FS_MATH_UNIT.test(t.u)) {
        return { t: 'l', terms: new Map([[t.u, num]]) };
      }
      return null;
    }
    if (t.k === '(') {
      if (d >= 32) return null;
      const v = sum(d + 1);
      const close = toks[i++];
      if (!v || (close && close.k !== ')')) return null;
      return v;
    }
    if (t.k === 'f' && FS_MATH_FN.test(t.v)) {
      if (d >= 32) return null;
      if (t.v === 'calc') {
        const v = sum(d + 1);
        const close = toks[i++];
        if (!v || (close && close.k !== ')')) return null;
        return v;
      }
      const args = [];
      let ty = null;
      for (;;) {
        const none = t.v === 'clamp' && args.length !== 1 && toks[i]?.k === 'i' && toks[i].v === 'none'
          && (!toks[i + 1] || toks[i + 1].k === ',' || toks[i + 1].k === ')');
        if (none) { i++; args.push(null); }
        else {
          const a = sum(d + 1);
          if (!a || (ty && ty !== a.t)) return null;
          ty = a.t;
          args.push(a);
        }
        const sep = toks[i++];
        if (sep?.k === ',') continue;
        if (!sep || sep.k === ')') break;
        return null;
      }
      if (!ty || (t.v === 'clamp' && args.length !== 3)) return null;
      if (ty === 'n') {
        if (t.v === 'clamp') {
          let x = args[1].v;
          if (args[2]) x = fsPick(x, args[2].v, false);
          if (args[0]) x = fsPick(args[0].v, x, true);
          return { t: 'n', v: x };
        }
        const isMax = t.v === 'max';
        let x = args[0].v;
        for (let j = 1; j < args.length; j++) x = fsPick(x, args[j].v, isMax);
        return { t: 'n', v: x };
      }
      return t.v === 'clamp' ? fsClamp(args[0], args[1], args[2]) : fsMinMax(args, t.v === 'max');
    }
    return null;
  };
  const res = atom(0);
  if (!res || res.t !== 'l' || i < toks.length) return null;
  if (fsIsPure(res) && res.terms.size === 1) {
    const [[u, v]] = res.terms;
    if (u === 'px') {
      if (Number.isNaN(v)) return '0px';
      const px = Math.max(0, Math.fround(Math.max(-FS_LARGEST, Math.min(FS_LARGEST, v))) + 0);
      return `${px}px`;
    }
    if (u !== 'rem' && Number.isFinite(v)) return v < 0 ? '0px' : `${v === 0 ? 0 : v}${u}`;
  }
  const s = fsCss(res);
  return /^(?:min|max|clamp)\(/i.test(s) ? s : `calc(${fsStrip(s)})`;
}

/** Validate, normalize, and clamp a bound `font-size` on a `-exact-control-size` `select`/`input`
 *  to match `exact_kernel::StyleProps::set_dynamic(StyleId::FontSize, ...)` before clamping to `--exact-control-floor`. */
export function parseControlFontSize(raw, mapped, textStyles) {
  if (raw == null) return { ok: true, authored: null, css: raw };
  let val = raw;
  if (mapped !== raw) {
    if (mapped == null) return { ok: true, authored: null, css: mapped };
    if (typeof mapped === 'string') {
      const mt = mapped.replace(FS_WS, '');
      if (!mt || /^(?:unset|inherit)$/i.test(mt)) return { ok: true, authored: null, css: FS_FLOOR };
      if (hasCssFunction(mt, 'var')) return fsWrap(mt);
    }
    val = mapped;
  }
  if (typeof val === 'number') {
    if (val >= 0 && Number.isFinite(Math.fround(val))) {
      return fsWrap(`${val === 0 ? 0 : val}px`);
    }
    return { ok: false, authored: null, css: FS_FLOOR };
  }
  if (typeof val !== 'string') return { ok: false, authored: null, css: FS_FLOOR };
  const t = val.replace(FS_WS, '');
  if (!t || /^(?:unset|inherit)$/i.test(t)) return { ok: true, authored: null, css: FS_FLOOR };
  if (textStyles) {
    const lower = t.toLowerCase();
    if (Object.hasOwn(textStyles, lower)) {
      return fsWrap(textStyles[lower]);
    }
    if (lower.startsWith('min(') && t.endsWith(')')) {
      const inner = t.slice(4, -1), comma = inner.indexOf(',');
      if (comma >= 0) {
        const a = inner.slice(0, comma).replace(FS_WS, ''), b = inner.slice(comma + 1).replace(FS_WS, '');
        const al = a.toLowerCase(), bl = b.toLowerCase();
        const aStyle = Object.hasOwn(textStyles, al), bStyle = Object.hasOwn(textStyles, bl);
        if (aStyle !== bStyle) {
          const rem = aStyle ? textStyles[al] : textStyles[bl];
          const pm = FS_PX.exec(aStyle ? b : a);
          if (pm) {
            const px = Math.fround(Number(pm[1]));
            if (Number.isFinite(px) && px > 0) {
              return fsWrap(`min(${rem}, ${px}px)`);
            }
          }
          return { ok: false, authored: null, css: FS_FLOOR };
        }
      }
    }
  }
  if (t.includes('(')) {
    const math = parseFontSizeMath(t);
    return math !== null ? fsWrap(math) : { ok: false, authored: null, css: FS_FLOOR };
  }
  if (FS_NUM.test(t)) {
    return Number(t) === 0 ? fsWrap('0px') : { ok: false, authored: null, css: FS_FLOOR };
  }
  const len = FS_LEN.exec(t);
  if (len) {
    const n = Number(len[1]), u = len[2].toLowerCase();
    if (n >= 0 && Number.isFinite(Math.fround(n))) {
      if (u === 'ch' || u === 'lh') {
        const px = Math.fround(n * (u === 'ch' ? 8 : 16));
        if (Number.isFinite(px)) return fsWrap(`${px === 0 ? 0 : px}px`);
      } else {
        return fsWrap(`${n === 0 ? 0 : n}${u}`);
      }
    }
  }
  return { ok: false, authored: null, css: FS_FLOOR };
}

export function controlFontSize(e, raw, mapped, textStyles) {
  const res = parseControlFontSize(raw, mapped, textStyles);
  if (!res.ok) invalidStyle(e, 'font-size', raw);
  const prev = e.style.getPropertyValue(FS_AUTHORED_PROP);
  if (res.authored != null) {
    if (prev !== res.authored) e.style.setProperty(FS_AUTHORED_PROP, res.authored);
  } else if (prev) {
    e.style.removeProperty(FS_AUTHORED_PROP);
  }
  return res.css;
}
