// Launch facts shared by the agent CLI, programmatic driver and test runner.
import { faultPayloadKind, faultPrefixKey, faultPrefixPayload, faultSpecOf, fixtureResponse, fixtureStream, parseFaults } from '../host/web/faults.js';
import { equalJson } from '../host/web-js/declared-values.js';
import { editQuery } from '../host/web/agent-parameters.js';

export const AGENT_EPOCH = '2026-01-01T00:00:00Z';
/** The executor names `exactPage().platform` reports (`runner/src/page.rs` `Platform::name`). */
export const AGENT_PLATFORMS = ['android', 'ios', 'linux', 'macos', 'terminal', 'tvos', 'web', 'windows', 'watchos', 'headless'];

/** The hosts `open` carries a drive on. */
export const DRIVEN_HOSTS = ['web', 'macos', 'mac', 'ios', 'linux', 'android', 'windows', 'host', 'host-ios'];

/** Driven native hosts whose HTTP stack exposes `set-cookie` and `set-cookie2` to data code (LLP 1195.000 D5, LLP 1158.000 D3). */
export const DRIVEN_NATIVE_HOSTS = new Set(DRIVEN_HOSTS.filter(h => h !== 'web'));

/** The fault table's launch lines (LLP 1103 D3; the runner's `Faults::parse`): `<prefix>` or `<prefix>\t<times>`, or a reload's whole entry. Refused here, before any process starts, as the host would. */
export function faultSpec(spec, host = 'web') {
  const native = DRIVEN_NATIVE_HOSTS.has(host);
  const options = { allowSetCookie: native, allowHoldSource: native };
  const lines = String(spec ?? '').split('\n').filter(l => l.trim());
  for (const line of lines) {
    let [prefix, ...fields] = line.split('\t');
    const counts = fields.slice(0, 4);
    if (!prefix && fields[4]) {
      const encodedPrefix = faultPrefixPayload(prefix, JSON.parse(fields[4]), options);
      if (encodedPrefix !== null) { prefix = encodedPrefix; fields[4] = ''; }
    }
    if (!prefix) throw new Error('fail fetch: each fault names a non-empty URL prefix');
    if (fields[4]) {
      const o = JSON.parse(fields[4]);
      const kind = faultPayloadKind(o, options);
      if (kind === 'hold') {
        if (fields[6] !== undefined && !/^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/.test(fields[6])) throw new Error('hold fetch: method must be an HTTP token');
      } else if (kind === 'holdSource') {
        // Count, prefix and method constraints are enforced by `parseFaults` below.
      } else if (kind === 'source') {
        if (o.message !== undefined && o.message !== null && typeof o.message !== 'string') throw new Error('fail source: message must be a string');
      } else {
        if (kind === 'stream') { const s = fixtureStream(o.stream, options); if (fields[6]?.toUpperCase() === 'HEAD' && s.steps !== undefined) throw new Error('answer stream: explicit `method HEAD` cannot declare a streaming 2xx schedule'); }
        else fixtureResponse(o, options);
      }
    }
    if (fields.length > 7 || (fields[5] !== undefined && !/^\d+$/.test(fields[5])) || counts.some((c, i) => !(c === '-' || /^\d+$/.test(c)) && !(i === 3 && /^[01]$/.test(c)))) throw new Error(`fail fetch: an unreadable fault line: ${JSON.stringify(line)}`);
    if (counts[0] === '0') throw new Error('fail fetch: `times` is a positive integer');
  }
  const out = lines.join('\n'); if (lines.some(l => l.split('\t')[5]) && new TextEncoder().encode(out).length > 65536) throw new Error('answer fetch: launch fixtures exceed 64 KiB'); parseFaults(out, options); return out;
}

/** `address` as every browser carrier opens it: under the agent, with the launch facts, the drive's auth fixture,
 * whose sign-in URLs a held request shows whole (LLP 1146 D4), its storage, and hatches off when the drive turns them
 * off (LLP 1075.003.000.001 §2.6). */
export function agentPage(address, { facts, storage, env }) {
  const set = [['agent', '1'], ...Object.entries(facts).filter(([key]) => key !== 'failFetch' && key !== 'substitutes' && key !== 'restoreSubstitutes')];
  if (env?.EXACT_AUTH_FIXTURE) set.push(['authFixture', env.EXACT_AUTH_FIXTURE]);
  if (storage !== undefined) set.push(['storage', storage]);
  if ((env?.EXACT_HATCHES ?? process.env.EXACT_HATCHES) === 'off') set.push(['hatches', 'off']);
  address.search = editQuery(address.search, set.map(([key]) => key), set);
  address.href = withFaults(address.href, facts.failFetch); return address;
}

/** Mark a carried fault table (LLP 1103 D3); the carrier installs its bytes before page code. `undefined` keeps the marker. */
export function withFaults(href, failFetch) {
  if (failFetch === undefined) return href;
  failFetch = faultSpec(failFetch);
  const url = new URL(href);
  url.search = editQuery(url.search, ['failFetch'], failFetch ? [['failFetch', '1']] : []);
  return url.href;
}

/** The page address at another date at the clock's zero (a test's `reload`, LLP 1116.009 D1): `epoch` Unix ms, else the address as it is. */
export function withEpoch(href, epoch) {
  if (epoch === undefined) return href;
  const url = new URL(href);
  url.search = editQuery(url.search, ['epoch'], [['epoch', epoch]]);
  return url.href;
}

export function launchFacts({seed, locale, formatLocale, timeZone, epoch, platform, failFetch, substitutes, restoreSubstitutes, env = {}}, host = 'web') {
  seed = Number(seed ?? env.EXACT_AGENT_SEED ?? 1);
  // An ISO date, Unix milliseconds or `now` (the machine's clock, read here, once); hosts are told milliseconds.
  epoch = String(epoch ?? env.EXACT_AGENT_EPOCH ?? AGENT_EPOCH);
  epoch = epoch === 'now' ? Date.now() : /^\d+$/.test(epoch) ? Number(epoch) : /^\d{4}-\d\d-\d\d(T|$)/.test(epoch) ? Date.parse(epoch) : NaN;
  if (!Number.isSafeInteger(epoch) || epoch < 0) throw new Error('epoch: an ISO date, Unix milliseconds at or after 1970, or now');
  locale = locale ?? env.EXACT_AGENT_LOCALE ?? 'en-US';
  timeZone = timeZone ?? env.EXACT_AGENT_TIME_ZONE ?? 'UTC';
  // Below 2^32, as every host draws it (LLP 1116.005 D5): refused, not wrapped.
  if (!Number.isSafeInteger(seed) || seed < 0 || seed >= 2 ** 32) throw new Error('seed: a whole number from 0 through 2^32 - 1 (4294967295)');
  // Refuse malformed drive input before starting a process on any host.
  locale = Intl.getCanonicalLocales(locale)[0];
  if (!locale) throw new Error('locale: a BCP 47 language tag');
  new Intl.DateTimeFormat(locale, {timeZone}).format(0);
  // The Region's format apart from the language (`exactTime().formatLocale`); unsaid, the hosts answer the locale.
  formatLocale = formatLocale ?? env.EXACT_AGENT_FORMAT_LOCALE;
  if (formatLocale !== undefined) formatLocale = Intl.getCanonicalLocales(formatLocale)[0];
  platform = platform ?? env.EXACT_AGENT_PLATFORM;
  if (platform !== undefined && !AGENT_PLATFORMS.includes(platform)) throw new Error(`platform: unknown platform ${JSON.stringify(platform)}; choose from ${AGENT_PLATFORMS.join(', ')}`);
  failFetch = faultSpec(failFetch ?? env.EXACT_AGENT_FAIL_FETCH, host);
  return {seed, locale, timeZone, epoch, ...(platform ? {platform} : {}), ...(substitutes ? {substitutes: {...substitutes}} : {}), ...(restoreSubstitutes ? {restoreSubstitutes: true} : {}), ...(formatLocale ? {formatLocale} : {}), ...(failFetch ? {failFetch} : {})};
}

export function launchEnvironment(facts, host) {
  return {...(facts.substitutes && host !== 'web' ? {EXACT_AGENT_SUBSTITUTES: JSON.stringify({ values: facts.substitutes, restore: !!facts.restoreSubstitutes, target: host })} : {}), ...(host !== 'web' ? {TZ: facts.timeZone} : {}), EXACT_AGENT_SEED: String(facts.seed), EXACT_AGENT_LOCALE: facts.locale, EXACT_AGENT_TIME_ZONE: facts.timeZone, EXACT_AGENT_EPOCH: String(facts.epoch), ...(facts.formatLocale ? {EXACT_AGENT_FORMAT_LOCALE: facts.formatLocale} : {}), ...(facts.platform ? {EXACT_AGENT_PLATFORM: facts.platform} : {}), ...(facts.failFetch ? {EXACT_AGENT_FAIL_FETCH: facts.failFetch} : {})};
}

/** When `prefer platform` runs on a different host, check whether a mounted native view or hatch is unavailable here. */
export function unsupportedPlatformView(nodes, manifest, scope, preferred, line, testName) {
  if (!preferred || preferred === scope || !manifest || !Array.isArray(nodes)) return null;
  const modules = new Map();
  for (const item of Array.isArray(manifest.modules) ? manifest.modules : []) {
    if (typeof item === 'string') modules.set(item, null);
    else if (item?.tag) modules.set(item.tag, Array.isArray(item.hosts) ? item.hosts : null);
  }
  const hatches = manifest.hatches && !Array.isArray(manifest.hatches) && typeof manifest.hatches === 'object' ? manifest.hatches : null;
  for (const node of nodes) {
    if (node.type === 'NativeView') {
      const tag = node.props?.nativeViewModuleName ?? node.module;
      if (tag && modules.has(tag)) {
        const hosts = modules.get(tag);
        if (hosts && !hosts.includes(scope)) {
          return `line ${line}: prefer platform ${JSON.stringify(preferred)} mounted native view ${JSON.stringify(tag)}, which ${scope} does not provide (only ${hosts.join(', ')}); scope this test with \`test ${JSON.stringify(testName)} on ${hosts.join(', ')}\``;
        }
        if (scope === 'linux' && (!hosts || !hosts.includes('linux'))) {
          return `line ${line}: prefer platform ${JSON.stringify(preferred)} mounted native view ${JSON.stringify(tag)}, which ${scope} does not provide; scope this test with \`test ${JSON.stringify(testName)} on ${preferred}\``;
        }
      }
    }
    const word = node.props?.hatch;
    if (word && hatches && Array.isArray(hatches[word]) && !hatches[word].includes(scope)) {
      return `line ${line}: prefer platform ${JSON.stringify(preferred)} mounted hatch ${JSON.stringify(word)}, which ${scope} does not provide (only ${hatches[word].join(', ')}); scope this test with \`test ${JSON.stringify(testName)} on ${hatches[word].join(', ')}\``;
    }
  }
  return null;
}

/** What had failed when a test launched: nothing (LLP 1146 D4). */
export const NO_FAILURES = Object.freeze({ failures: {}, failed: {}, mutations: {}, faults: {}, sourceFaultMessages: {}, journal: 0 });

const faultMarkKey = (f) => {
  const prefix = f.family === 'source' || f.family === 'holdSource' ? f.prefix : faultPrefixKey(f.prefix);
  return f.family !== undefined || f.method !== undefined
    ? JSON.stringify([f.family ?? 'fetch', prefix, f.method ?? null])
    : prefix;
};

const faultFailureCount = (f) => f.failureHits ?? (
  f.family === 'hold' || f.family === 'holdSource' ? 0
    : f.family === 'source' ? f.hits
    : f.stream ? (f.stream.body !== undefined && f.stream.status >= 400 ? f.hits : 0)
    : !f.response || f.response.status >= 400 ? f.hits : 0
);

/** What has failed so far, to compare with an earlier mark (`unarranged`): each resource's refusals (`state.failures`,
 * a development build's) and its latest reason, each send's failure, how often each fault fired, and the journal's cursor. */
export async function failureMark(s) {
  const state = await s.state();
  const journal = (await s.op({ op: 'logs', since: Number.MAX_SAFE_INTEGER }).catch(() => null))?.next ?? 0;
  const list = state.faults ?? [];
  // A masked family can give two entries one key (`password.rs`), so their counts add.
  const faults = new Map();
  for (const f of list) faults.set(faultMarkKey(f), (faults.get(faultMarkKey(f)) ?? 0) + faultFailureCount(f));
  return {
    failures: Object.fromEntries(Object.entries(state.failures ?? {}).map(([name, f]) => [name, f.count])),
    failed: state.failed ?? {},
    mutations: state.mutationFailures ?? {},
    faults: Object.fromEntries(faults),
    sourceFaultMessages: Object.fromEntries(list.filter((f) => f.family === 'source').map((f) => [faultMarkKey(f), f.message ?? 'source failed (driver fault)'])),
    journal,
  };
}

/** The failures between two marks that the test did not arrange (LLP 1146 D4): a resource refused while no fault
 * fired (a fault's failures are the test's), a send that failed whose name no `expect refusal` gives and no source
 * fault arranged, and the runner's churn alerts. One line each. */
export function unarranged(was, now, { refusals = [], churn = [] } = {}) {
  const out = [];
  const hitsOf = (map, key) => (Object.hasOwn(map, key) ? map[key] : 0);
  const faulted = Object.entries(now.faults).some(([key, hits]) => hits > hitsOf(was.faults, key));
  if (!faulted) {
    for (const [name, count] of Object.entries(now.failures)) {
      if (refusals.includes(name)) continue;
      const more = count - hitsOf(was.failures, name);
      if (more > 0) out.push(`resource ${name} was refused ${more === 1 ? 'once' : `${more} times`}${Object.hasOwn(now.failed, name) && now.failed[name] ? ` (${now.failed[name]})` : ''}`);
    }
    // A host that counts no refusals still names what failed.
    for (const [name, why] of Object.entries(now.failed)) if (!refusals.includes(name) && !Object.hasOwn(now.failures, name) && !Object.hasOwn(was.failed, name)) out.push(`resource ${name} failed (${why})`);
  }
  const firedSourceMessages = new Set(
    Object.entries(now.sourceFaultMessages ?? {})
      .filter(([key]) => hitsOf(now.faults, key) > hitsOf(was.faults, key))
      .map(([, message]) => message),
  );
  for (const [name, f] of Object.entries(now.mutations)) {
    if (refusals.includes(name) || (Object.hasOwn(was.mutations, name) && JSON.stringify(f) === JSON.stringify(was.mutations[name]))) continue;
    if (f.code === 'error' && firedSourceMessages.has(f.message)) continue;
    out.push(`send ${name} failed (${f.code}: ${f.message})`);
  }
  return [...out, ...churn];
}

/** The runner's churn alerts in journal lines (`query.rs` `count_churn`), without their time stamps. */
export function churnLines(lines) {
  return (Array.isArray(lines) ? lines : []).map(String).filter((l) => / was asked \d+ times in a second/.test(l)).map((l) => l.replace(/^t=\S+\s+/, ''));
}

/** Leading fault/fixture/hold launch step into `facts.failFetch`. Returns true if handled. */
export function leadingFaultStep(st, facts, armed, armedSources, early) {
  const add = (line) => { facts.failFetch = [facts.failFetch, line].filter(Boolean).join('\n'); };
  if (st.op === 'fail-fetch') {
    early(st);
    add(st.times == null ? st.prefix : `${st.prefix}\t${st.times}`);
    const key = faultPrefixKey(st.prefix);
    if (st.times != null) armed.set(key, st);
    else armed.delete(key);
    return true;
  }
  if (st.op === 'fail-source') {
    add(faultSpecOf([{ family: 'source', prefix: st.source, ...(st.message != null ? { message: st.message } : {}), times: st.times ?? null, left: st.times ?? null, hits: 0, failureHits: 0, armed: true }]));
    if (st.times != null) armedSources.set(st.source, st.line);
    return true;
  }
  if (st.op === 'answer-source') {
    add(faultSpecOf([{ family: 'source', prefix: st.source, hasAnswer: true, answer: JSON.parse(st.json), times: null, left: null, hits: 0, failureHits: 0, armed: true }]));
    return true;
  }
  if (st.op === 'answer-fetch' || st.op === 'answer-stream') {
    if (st.op === 'answer-fetch' && st.method === undefined) armed.delete(faultPrefixKey(st.prefix));
    add(faultSpecOf([st.op === 'answer-stream' ? { family: 'stream', prefix: st.prefix, method: st.method, hits: 0, armed: true, stream: st.stream } : { prefix: st.prefix, method: st.method, hits: 0, armed: true, response: st.response }]));
    return true;
  }
  if (st.op === 'hold-fetch') {
    add(faultSpecOf([{ family: 'hold', prefix: st.prefix, ...(st.method != null ? { method: st.method } : {}), hits: 0, failureHits: 0, armed: true }]));
    return true;
  }
  return false;
}

/** Mid-test fault/fixture/hold step dispatch for `scripts/agent-test.mjs`. */
export async function runFaultStep(st, { s, n, leading, beforeData, loaded, host, early, unfired, unfiredSource, armed, armedSources, data }) {
  const send = async (faults) => {
    const r = await s.op({ op: 'prefer', faults });
    if (r?.error) throw new Error(r.error);
    return r;
  };
  switch (st.op) {
    case 'fail-fetch':
      if (n < leading) return;
      if (beforeData && !loaded) early(st);
      await unfired(st.prefix);
      await send({ fail: st.prefix, ...(st.times != null ? { times: st.times } : {}) });
      if (st.times != null) armed.set(faultPrefixKey(st.prefix), st);
      return;
    case 'answer-fetch':
      if (n < leading) return;
      if (st.method === undefined) await unfired(st.prefix);
      await send({ answer: st.prefix, method: st.method, response: st.response });
      return;
    case 'pass-fetch':
      await send({ pass: st.prefix });
      return;
    case 'hold-fetch':
      if (n < leading) return;
      await send({ hold: st.prefix, ...(st.method != null ? { method: st.method } : {}) });
      return;
    case 'release-fetch':
      await send({ release: st.prefix, ...(st.method != null ? { method: st.method } : {}) });
      return;
    case 'fail-source':
      if (n < leading) return;
      await unfiredSource(st.source);
      await send({ failSource: st.source, ...(st.message != null ? { message: st.message } : {}), ...(st.times != null ? { times: st.times } : {}) });
      if (st.times != null) armedSources.set(st.source, st.line);
      return;
    case 'pass-source':
      await send({ passSource: st.source });
      return;
    case 'answer-source':
      if (n < leading) return;
      await send({ answerSource: st.source, value: JSON.parse(st.json) });
      if (!beforeData || loaded) await data();
      return;
    case 'answer-stream':
      if (n < leading) return;
      await send({ answerStream: st.prefix, method: st.method, stream: st.stream });
      return;
    case 'pass-stream':
      await send({ passStream: st.prefix });
      return;
    case 'drop-stream': {
      const r = await s.op({ op: 'prefer', faults: { dropStream: st.prefix } }).catch(e => {
        if (e.reply?.error) throw new Error(e.reply.error);
        throw e;
      });
      if (r?.error) throw new Error(r.error);
      if (r?.dropped !== true) throw new Error(`drop stream is unavailable on ${host}`);
    }
  }
}

const CREDENTIAL_HEADERS = new Set(['authorization', 'proxy-authorization', 'cookie']);
const COMPARISON_SYMBOLS = { equal: '==', 'not-equal': '!=', 'at-least': '>=', 'at-most': '<=', in: 'in' };

function compareFetchValue(got, comparison, expected, equal = equalJson) {
  if (comparison === 'equal') return equal(got, expected);
  if (comparison === 'not-equal') return !equal(got, expected);
  if (comparison === 'at-least') return typeof got === 'number' && typeof expected === 'number' && got >= expected;
  if (comparison === 'at-most') return typeof got === 'number' && typeof expected === 'number' && got <= expected;
  if (comparison === 'in') return Array.isArray(expected) && expected.some(v => equal(got, v));
  throw new Error(`unknown fetch comparison ${comparison}`);
}

const counted = (n, noun) => `${n} ${noun}${n === 1 ? '' : 's'}`;

// How a failure describes a recorded value: its JSON type and size. A request may carry a secret in any header, field
// name or value, so nothing it carried is printed.
function shapeOf(value) {
  if (value === null) return 'null';
  if (Array.isArray(value)) return `an array of length ${value.length}`;
  if (typeof value === 'object') return `an object with ${counted(Object.keys(value).length, 'field')}`;
  return `a ${typeof value}`;
}

/** Compare the requests a declared `answer fetch` fixture matched (`state.fetches`, #3518) in one revealed `state`
 * read. A failure names the step's own prefix, path and comparison and the recorded value's shape (`shapeOf`) or
 * count, and never the expected operand, which may be a live password's text (LLP 1156.001 D6). */
export function fetchExpectation(state, step) {
  const method = step.method?.toUpperCase();
  const key = faultPrefixKey(step.prefix);
  const entry = (state?.fetches ?? []).find(f => f.method?.toUpperCase() === method && faultPrefixKey(f.prefix) === key);
  const label = `fetch ${JSON.stringify(step.prefix)}${method ? ` method ${method}` : ''}`;
  const opSym = COMPARISON_SYMBOLS[step.comparison] ?? step.comparison;
  if (step.kind === 'times') {
    const got = entry?.times ?? 0;
    if (compareFetchValue(got, step.comparison, step.value)) return;
    return { message: `${label} times failed ${opSym} (got ${got})` };
  }
  if (!entry?.times) return { message: `${label}: no matching request` };
  if (!entry.last) throw new Error(`state.fetches for ${label} has no last request: the read was not revealed`);
  if (entry.last.unreadable) return { message: `${label}: the last request could not be read` };
  const { headers, body } = entry.last;
  if (step.kind === 'method') {
    if (compareFetchValue(entry.last.method, step.comparison, step.value)) return;
    return { message: `${label} method failed ${opSym}` };
  }
  if (step.kind === 'header-presence' || step.kind === 'header') {
    const name = step.header.toLowerCase();
    const present = Object.hasOwn(headers, name);
    const count = `the request has ${counted(Object.keys(headers).length, 'header')}`;
    if (step.kind === 'header-presence') {
      if (present === step.present) return;
      return { message: step.present ? `${label} is missing header ${JSON.stringify(name)} (${count})` : `${label} has header ${JSON.stringify(name)}, expected missing` };
    }
    if (CREDENTIAL_HEADERS.has(name)) return { message: `${label} header ${JSON.stringify(name)}: credential headers allow presence checks only` };
    if (!present) return { message: `${label} has no header ${JSON.stringify(name)} (${count})` };
    if (compareFetchValue(headers[name], step.comparison, step.value)) return;
    return { message: `${label} header ${JSON.stringify(name)} failed ${opSym} (got ${shapeOf(headers[name])})` };
  }
  if (step.kind !== 'body') throw new Error(`unknown expect-fetch kind ${step.kind}`);
  const { bodyOverLimit, bodyBinary, bodyUnreadable, bodyBytes } = entry.last;
  if (bodyOverLimit) return { message: `${label} body exceeds 64 KiB${typeof bodyBytes === 'number' ? ` (${bodyBytes} bytes)` : ''}` };
  if (bodyBinary) return { message: `${label} body is not UTF-8 text (${bodyBytes} bytes)` };
  if (bodyUnreadable) return { message: `${label} body could not be read (${bodyUnreadable})` };
  let value, json = true;
  try { value = JSON.parse(body); } catch { json = false; }
  let at = `${label} body`;
  if (step.path && !json) return { message: `${at} is not JSON` };
  for (const seg of step.path ? step.path.split('.') : []) {
    if (Array.isArray(value)) {
      if (!/^(0|[1-9]\d*)$/.test(seg) || Number(seg) >= value.length) return { message: `${at} has no index ${seg} (length ${value.length})` };
      value = value[Number(seg)];
    } else if (value !== null && typeof value === 'object' && Object.hasOwn(value, seg)) {
      value = value[seg];
    } else {
      return { message: `${at} has no field ${JSON.stringify(seg)} (it is ${shapeOf(value)})` };
    }
    at += `.${seg}`;
  }
  // At the whole body a quoted string compares the text, and any other operand the JSON; `in` compares each alternative as it would alone.
  const raw = alt => !step.path && typeof alt === 'string';
  const equal = (got, alt) => raw(alt) ? body === alt : json && equalJson(got, alt);
  const alternatives = step.comparison === 'in' ? step.value : [step.value];
  const readable = json || alternatives.every(raw);
  if (compareFetchValue(value, step.comparison, step.value, equal) && (readable || step.comparison === 'in')) return;
  if (!readable) return { message: `${at} is not JSON` };
  return { message: `${at} failed ${opSym} (got ${shapeOf(json ? value : body)})` };
}

/** Run an `expect-fetch` step against session `s`: one revealed read, which only the comparison sees. */
export async function evaluateFetchExpectation(s, st) {
  return fetchExpectation(await s.state(undefined, undefined, false, false, { reveal: true }), st);
}

/** Resolve a package `substitute.list` entry's runtime `ref` from `state.<state>` (#2454). */
export function listedEntry(state, st) {
  const list = state?.[st.state];
  if (!Array.isArray(list)) return { message: `tap listed ${st.state}: state reports no "${st.state}" list` };
  const keyOf = e => (st.keyField ? e?.[st.keyField] : (e?.id ?? e?.tag ?? e?.name));
  const matched = list.filter(e => keyOf(e) === st.key && (st.kind == null || e?.kind === st.kind));
  if (matched.length === 0) {
    const live = list.map(e => `${JSON.stringify(keyOf(e))}${e?.kind ? ` (kind ${e.kind})` : ''}`);
    return { message: `tap listed ${st.state} ${JSON.stringify(st.key)}${st.kind ? ` kind ${st.kind}` : ''}: no matching entry is listed (listed: ${live.length ? live.join(', ') : 'none'})` };
  }
  if (matched.length > 1) {
    const kinds = matched.map(e => e?.kind).filter(Boolean);
    return { message: `tap listed ${st.state} ${JSON.stringify(st.key)}: ${matched.length} entries match${kinds.length ? `; disambiguate with \`kind ${kinds[0]}\`` : ''}` };
  }
  const ref = matched[0]?.ref;
  return Number.isInteger(ref) && ref > 0 ? { ref } : { message: `tap listed ${st.state} ${JSON.stringify(st.key)}: matched entry carries no numeric ref` };
}
