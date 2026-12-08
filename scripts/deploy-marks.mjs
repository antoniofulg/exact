// Per-stream publisher sequence mark (LLP 1030.000 D3 item 5, expo/exact#3148):
// kept beside the signing keys and raised durably before signing.
import { randomBytes } from 'node:crypto';
import { closeSync, constants, fsyncSync, lstatSync, mkdirSync, openSync, realpathSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, relative, resolve } from 'node:path';
import { takeLock } from '../host/web/build-lock.mjs';
import { Refusal, refuse } from './deploy-signing.mjs';
import { filesystem } from './filesystem.mjs';
import { sha256, streamPath } from './origin.mjs';
import { within } from './paths.mjs';

const MAX_MARK_BYTES = 64, PROBE_BYTES = 4096, MAX_SEGMENT_LEN = 180, NOFOLLOW = constants.O_NOFOLLOW ?? 0;
const UTF8 = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
const has = (v) => v !== undefined && v !== null, isNonNegInt = (n) => Number.isSafeInteger(n) && n >= 0;
function canon(path) {
  const absolute = resolve(path);
  for (let parent = absolute, steps = 0; steps < 4096; steps++) {
    try { return resolve(realpathSync(parent), relative(parent, absolute)); }
    catch (e) { if (e.code !== 'ENOENT' || dirname(parent) === parent) return absolute; parent = dirname(parent); }
  }
  return absolute;
}
const sameDir = (a, b) => a === b || canon(a) === canon(b);
function fail(path, action, e) {
  if (e instanceof Refusal) throw e;
  refuse(`${path}: cannot ${action} stream mark (${e.code && e.code !== 'EXACT_FS_REFUSED' ? `${e.code}: ${e.message}` : e.message})`);
}
export function resolveKeysDir(keys, signer = null, env = process.env) {
  const nonEmpty = (v, label) => (typeof v === 'string' && v ? resolve(v) : refuse(`${label} must be a nonempty path`));
  const keyDir = has(signer?.keysDir) ? nonEmpty(signer.keysDir, 'the signer keys directory') : null;
  const pathDir = has(signer?.path) ? dirname(nonEmpty(signer.path, 'the signing key path')) : null;
  if (keyDir && pathDir && !sameDir(keyDir, pathDir)) refuse(`signer keys directory ${keyDir} does not match signer key path ${signer.path}`);
  const signerDir = keyDir ?? pathDir, explicit = has(keys) ? nonEmpty(keys, 'the signing keys directory') : null;
  if (signerDir && explicit && !sameDir(explicit, signerDir)) refuse(`signing keys directory ${explicit} does not match the loaded signer's directory ${signerDir}`);
  return signerDir ?? explicit ?? (env?.EXACT_SIGNING_KEY_DIR !== undefined ? nonEmpty(env.EXACT_SIGNING_KEY_DIR, 'EXACT_SIGNING_KEY_DIR') : resolve(homedir(), '.config/exact/keys'));
}
// Lowercase ASCII encoding keeps case-distinct streams separate on case-insensitive volumes
// and avoids collisions with Windows device names or `.lock`/temp files.
function encodeSegment(value, label, allowDot = true) {
  if (typeof value !== 'string' || !value || value === '.' || value === '..' || /[\\/\0]/.test(value)) refuse(`invalid ${label} for stream mark: ${JSON.stringify(value)}`);
  const bytes = Buffer.from(value, 'utf8'), hex = (b) => `%${b.toString(16).padStart(2, '0')}`;
  const plain = allowDot ? /^[a-z0-9._-]$/ : /^[a-z0-9_-]$/;
  let out = [...bytes].map((b, i) => (plain.test(String.fromCharCode(b)) && (b !== 46 || i < bytes.length - 1) ? String.fromCharCode(b) : hex(b))).join('');
  if (/^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/.test(out)) out = `${hex(out.charCodeAt(0))}${out.slice(1)}`;
  return out.length > MAX_SEGMENT_LEN ? `~${sha256(bytes)}` : out;
}
function resolveMark(keysDir, app, stream) {
  const keysRoot = resolveKeysDir(keysDir), floors = resolve(keysRoot, 'floors');
  const appRel = `floors/${encodeSegment(typeof app === 'string' ? app : app?.id, 'app id')}`;
  const chanRel = `${appRel}/${encodeSegment(stream?.channel, 'channel')}`;
  const rel = `${chanRel}/${encodeSegment(stream?.compatibilityId, 'compatibility id', false)}`;
  const file = resolve(keysRoot, rel);
  if (!within(floors, file) || file === floors) refuse(`${file}: stream mark escapes ${floors}`);
  return { keysRoot, dirRels: ['floors', appRel, chanRel], rel, file };
}
function readMarkFile(mark, root = null) {
  if (!root) try { root = realpathSync(mark.keysRoot); } catch (e) { if (e.code === 'ENOENT') return null; fail(mark.file, 'read', e); }
  let encoded;
  try { encoded = filesystem({ root, directRoot: true, op: 'get', path: mark.rel, maxBytes: MAX_MARK_BYTES }); } catch (e) { fail(mark.file, 'read', e); }
  if (encoded === null) return null;
  const bytes = Buffer.from(encoded, 'base64');
  if (bytes.length > MAX_MARK_BYTES) refuse(`${mark.file}: stream mark exceeds ${MAX_MARK_BYTES} bytes; expected a nonnegative safe integer`);
  let raw;
  try { raw = UTF8.decode(bytes); } catch (e) { refuse(`${mark.file}: stream mark is not UTF-8 (${e.message})`); }
  const text = raw.replace(/\r?\n$/, ''), value = Number(text);
  if (!/^(?:0|[1-9][0-9]*)$/.test(text) || !Number.isSafeInteger(value)) refuse(`${mark.file}: invalid stream mark ${JSON.stringify(raw)}; expected a nonnegative safe integer`);
  return value;
}
function writeDurable(mark, root, body, probe = false) {
  const destRel = probe ? `${mark.rel}.${process.pid}.${randomBytes(8).toString('hex')}.probe` : mark.rel;
  const bytes = (Buffer.isBuffer(body) ? body : Buffer.from(body)).toString('base64');
  try {
    filesystem({ root, directRoot: true, op: 'put', path: destRel, bytes, immutable: false });
    if (probe) filesystem({ root, directRoot: true, op: 'remove', path: destRel });
    // `exact-filesystem` syncs the temp file and leaf directory; sync the remaining directories we own on Unix.
    if (process.platform !== 'win32') {
      for (const dir of [resolve(root, mark.dirRels[1]), resolve(root, mark.dirRels[0]), root]) {
        const fd = openSync(dir, constants.O_RDONLY | (constants.O_DIRECTORY ?? 0) | NOFOLLOW);
        try { fsyncSync(fd); } finally { closeSync(fd); }
      }
    }
  } catch (e) {
    if (probe) try { filesystem({ root, directRoot: true, op: 'remove', path: destRel }); } catch {}
    fail(mark.file, 'write', e);
  }
}
const inProcessLocks = new Map();
async function withMarkLock(keysDir, app, stream, fn) {
  const mark = resolveMark(keysDir, app, stream), key = resolve(canon(mark.keysRoot), mark.rel);
  const prior = inProcessLocks.get(key) ?? Promise.resolve();
  let done;
  const gate = new Promise((ok) => { done = ok; });
  const tail = prior.then(() => gate);
  inProcessLocks.set(key, tail);
  await prior;
  try {
    let root, release;
    try {
      mkdirSync(mark.keysRoot, { recursive: true, mode: 0o700 });
      root = realpathSync(mark.keysRoot);
      if (filesystem({ root, directRoot: true, op: 'list', path: mark.dirRels[2] }) === null) {
        for (const rel of mark.dirRels) {
          try { mkdirSync(resolve(root, rel), { mode: 0o700 }); } catch (e) { if (e.code !== 'EEXIST') throw e; }
          if (filesystem({ root, directRoot: true, op: 'list', path: rel }) === null) throw new Error(`missing directory ${rel}`);
        }
      }
    } catch (e) { fail(mark.file, 'write', e); }
    try { release = takeLock(resolve(root, `${mark.rel}.lock`), { noFollow: true, writePid: false }); } catch (e) { fail(`${mark.file}.lock`, 'lock', e); }
    try {
      try { if (!lstatSync(resolve(root, mark.dirRels[2])).isDirectory()) throw new Error('stream mark directory disappeared'); } catch (e) { fail(mark.file, 'lock', e); }
      return await fn(mark, root, readMarkFile(mark, root));
    } finally { release(); }
  } finally {
    if (inProcessLocks.get(key) === tail) inProcessLocks.delete(key);
    done();
  }
}

export const markPath = (keysDir, app, stream) => resolveMark(keysDir, app, stream).file;
export const readMark = (keysDir, app, stream) => readMarkFile(resolveMark(keysDir, app, stream));
export const needsMarkAdvance = (headSeq, above, mark) => !isNonNegInt(headSeq) || headSeq <= above || (mark !== null && headSeq < mark);
export const behindMarkNotice = (stream, originSeq, mark, seq) => `${streamPath(stream)}: the origin shows seq ${originSeq} and this machine has signed seq ${mark}; publishing seq ${seq}. An earlier publish did not reach the origin, or the origin is serving an old head.`;
const firstUseNotice = (stream, originSeq, detail, file) => `${streamPath(stream)}: this machine had no record of signing this stream (origin shows seq ${originSeq}); ${detail} at ${file}`;

export function allocateSeq(originSeq, above = 0, mark = null, at = 'the stream') {
  if (typeof originSeq === 'bigint' && originSeq >= 0n) {
    if (originSeq >= BigInt(Number.MAX_SAFE_INTEGER)) refuse(`${at} is at seq ${originSeq}, above the largest exact JavaScript seq; a higher repair seq cannot be allocated safely`);
    originSeq = Number(originSeq);
  }
  if (!isNonNegInt(originSeq)) refuse(`${at}: invalid origin sequence floor ${originSeq}`);
  if (!isNonNegInt(above)) refuse('--seq-above needs a nonnegative safe integer with room for the next sequence');
  if (mark !== null && !isNonNegInt(mark)) refuse(`${at}: invalid stream mark ${mark}`);
  const floor = Math.max(originSeq, above, mark ?? 0);
  if (floor >= Number.MAX_SAFE_INTEGER) refuse(`${at} is at the largest exact JavaScript seq; a higher repair seq cannot be allocated safely`);
  const seq = floor + 1;
  if (!Number.isSafeInteger(seq) || seq <= originSeq || seq <= above || (mark !== null && seq <= mark)) throw new Error(`${at}: allocated seq ${seq} is not above floors`);
  return seq;
}
export async function verifyMarksWritable(keysDir, app, streams, { above = 0, signer = null, write = true } = {}) {
  const keysRoot = resolveKeysDir(keysDir, signer);
  const check = (e, cur) => {
    const floorAbove = e.above ?? above, headSeq = e.headSeq !== undefined ? e.headSeq : e.originSeq;
    if (e.unchanged === false || (e.unchanged === true && needsMarkAdvance(headSeq, floorAbove, cur))) {
      const seq = allocateSeq(e.originSeq ?? headSeq ?? 0, floorAbove, cur, e.at ?? streamPath(e));
      e.validate?.(seq);
    }
  };
  for (const stream of streams) check(stream, readMark(keysRoot, app, stream));
  if (!write) return;
  for (const stream of streams) await withMarkLock(keysRoot, app, stream, (mark, root, current) => {
    check(stream, current);
    writeDurable(mark, root, current !== null ? `${current}\n` : Buffer.alloc(PROBE_BYTES, 0x30), current === null);
  });
}
export async function recordCurrentMark(keysDir, app, stream, headSeq, { authenticated = false } = {}) {
  if (!isNonNegInt(headSeq)) refuse(`${streamPath(stream)}: invalid head sequence ${headSeq}`);
  return withMarkLock(keysDir, app, stream, (mark, root, previous) => {
    if (previous !== null && headSeq < previous) return { current: false, mark: previous, notes: [] };
    if (!authenticated || headSeq === 0 || previous === headSeq) return { current: true, mark: previous, notes: [] };
    writeDurable(mark, root, `${headSeq}\n`);
    return { current: true, mark: headSeq, notes: previous === null ? [firstUseNotice(stream, headSeq, `recording seq ${headSeq}`, mark.file)] : [] };
  });
}
export function reserveMark(keysDir, app, stream, { originSeq, above = 0, at = 'the stream', validate, onNotice }, onReserved) {
  return withMarkLock(keysDir, app, stream, async (mark, root, previous) => {
    const seq = allocateSeq(originSeq, above, previous, at);
    validate?.(seq);
    writeDurable(mark, root, `${seq}\n`);
    const notes = previous !== null && originSeq < previous ? [behindMarkNotice(stream, originSeq, previous, seq)]
      : previous === null && originSeq > 0 ? [firstUseNotice(stream, originSeq, `publishing seq ${seq} and recording it`, mark.file)] : [];
    for (const notice of notes) onNotice?.(notice);
    return { seq, previousMark: previous, notes, value: await onReserved?.(seq) };
  });
}
