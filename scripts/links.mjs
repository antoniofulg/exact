// Verified https links (LLP 1038 D8, amended 2026-11-15 & 2026-12-02): whether an app's web addresses open the
// installed app is declared in Web App Manifest vocabulary (`handle_links`, `scope`, `scope_extensions`), optionally
// refined per origin by `link_scopes`, or paired with raw platform lists (`host.ios.associatedDomains`,
// `host.android.appLinks`). Nothing here reads a file: the manifest is the input, so web, Apple and Android derive
// the same claims.

/** Exact's own paths (the web's sign-in callback page, `host/web/build.mjs`): never claimed, so a sign-in that returns
 * there in a browser stays in the browser. */
import { withBase } from '../host/web-js/route-pattern.js';

export const EXACT_PATHS = '/.exact/';

/** The path of the web's sign-in callback page on the app's origin: `host.web.authCallback`, else Exact's own. */
export const WEB_AUTH_CALLBACK = `${EXACT_PATHS}auth/callback`;
export const authCallbackPath = (manifest) => manifest?.host?.web?.authCallback ?? WEB_AUTH_CALLBACK;
/** Whether `route` is the callback page at `callback` or its script beside it. */
export const callbackRoute = (route, callback) => route === callback || route === `${callback}.js`;
/** What a claim on the app's own origin leaves to the browser: Exact's paths under `base`, and a moved callback page
 * with its script. */
export const ownPaths = (manifest, base = '/') => {
  const page = authCallbackPath(manifest);
  return [withBase(EXACT_PATHS, base), ...(page === WEB_AUTH_CALLBACK ? [] : [page, `${page}.js`])];
};
/** `text`'s origin as the URL Standard serializes it (`:443` dropped, any other port kept), or null. */
const originOf = (text) => { try { return new URL(text).origin; } catch { return null; } };

/** A web popup return must stay in the browser, including its percent-encoded spellings: Exact's path, and on
 * `app.origin` the manifest's `host.web.authCallback`, which a deployed web app grants as its `auth.callback`. */
export const webAuthCallback = (url, manifest) => {
  let path;
  try { path = decodeURIComponent(url.pathname); } catch { return false; } // a malformed escape names no page
  if (url.protocol !== 'https:') return false;
  const own = manifest?.app?.origin && originOf(manifest.app.origin);
  return path.endsWith(WEB_AUTH_CALLBACK) || (!!own && url.origin === own && path === authCallbackPath(manifest));
};

/** The callbacks Android registers: private schemes and native HTTPS endpoints, without HTTP loopback or web popup returns. */
export const androidAuthCallbacks = (callbacks, manifest) => [...new Set(callbacks.filter(callback => {
  const url = new URL(callback);
  return url.protocol !== 'http:' && !webAuthCallback(url, manifest);
}))];

/** `text` as an origin a claim may name, or why it cannot be one. The URL Standard's parser serializes it: the host
 * lower-cased and written as A-labels, `:443` dropped. Another port is refused: Apple's entitlement is
 * `<service>:<fully qualified domain>` (Apple, "Associated Domains Entitlement") and Android fetches `assetlinks.json`
 * from the host itself. */
export function claimedOrigin(text) {
  let url;
  try { url = new URL(text); } catch { return { problem: 'is not a URL' }; }
  if (url.protocol !== 'https:') return { problem: 'is not https' };
  if (url.hostname.includes('*')) return { problem: 'is a wildcard origin, which scope_extensions does not have; claim every subdomain on Apple with applinks:*.<domain> in host.ios.associatedDomains' };
  if (url.port) return { problem: `names port ${url.port}: Apple's applinks: has no port and Android verifies the host itself` };
  if (url.username || url.password || url.pathname !== '/' || /[?#]/.test(text)) return { problem: 'carries a path, query, fragment or user: name the origin alone' };
  return { origin: url.origin, host: url.hostname };
}

/** `text` as a concrete bare hostname for `host.android.appLinks`, normalized through `claimedOrigin`. */
export function claimedHost(text) {
  if (typeof text !== 'string' || !text.trim()) return { problem: 'is not a hostname' };
  if (/:\/\//.test(text)) return { problem: 'includes a scheme; name the hostname alone' };
  if (/[/?#@:\s\\]/.test(text)) return { problem: 'is not a bare hostname (no path, port, user, query or whitespace)' };
  if (text.includes('*')) return { problem: 'is a wildcard host; name each concrete host' };
  const parsed = claimedOrigin(`https://${text}`);
  return parsed.problem ? { problem: `is not a valid hostname (${parsed.problem})` } : parsed;
}

/** The manifest's default `scope`: `start_url` resolved against `.`, its file name, query and fragment removed. */
export const defaultScope = (startUrl = '/') => new URL('.', new URL(startUrl, 'https://scope.invalid')).pathname;

/** The `scope` the app's claim on `app.origin` is narrowed to: as declared, else the default. */
export const effectiveScope = (manifest) => manifest.scope ?? defaultScope(manifest.start_url);

/** The manifest's processed `id` (Web App Manifest, "Processing the id member"): `id` resolved against `start_url`'s
 * origin, or `start_url` when there is none, without its fragment. Null without `app.origin`, which `start_url` is
 * resolved against. */
export function processedId(manifest) {
  const origin = manifest.app?.origin && claimedOrigin(manifest.app.origin).origin;
  if (!origin) return null;
  const start = new URL(manifest.start_url ?? '/', origin);
  const id = manifest.id === undefined ? start : new URL(manifest.id, start.origin);
  id.hash = '';
  return id.href;
}

/** The base app's identities, which the association files name whatever variant a build is for (LLP 1030.008 D8). */
export function baseIdentity(manifest) {
  const id = manifest.app.id, base = manifest.variant?.base ?? id, suffix = id.slice(base.length);
  const unsuffix = (value) => suffix && value?.endsWith(suffix) ? value.slice(0, -suffix.length) : value;
  const android = manifest.host?.android?.id ? unsuffix(manifest.host.android.id) : base;
  // A variant's clip id is its id followed by the base clip id's remainder (`resolveVariant`).
  const clipId = manifest.host?.ios?.appClip?.id, clip = !manifest.host?.ios?.appClip ? null : clipId ? base + clipId.slice(id.length) : `${base}.Clip`;
  return { appId: base, androidPackage: android.replaceAll('-', '_'), clipId: clip };
}

/** The raw Apple list, `host.ios.associatedDomains`, for what has no web name. */
export const rawAppleDomains = (manifest) => Array.isArray(manifest.host?.ios?.associatedDomains) ? manifest.host.ios.associatedDomains : [];

/** The raw Android App Links list, `host.android.appLinks`, normalized and sorted for deterministic emission. */
export function rawAndroidAppLinks(manifest, callbacks = []) {
  const entries = Array.isArray(manifest.host?.android?.appLinks) ? manifest.host.android.appLinks : [];
  if (!entries.length) return [];
  const own = manifest.app?.origin ? claimedOrigin(manifest.app.origin) : null;
  const base = manifest.host?.web?.base ?? '/';
  return entries.flatMap((entry) => {
    const target = claimedHost(entry.host);
    if (!target.host) return [];
    const pathPrefixes = [...(entry.pathPrefixes ?? [])].sort();
    const paths = [...(entry.paths ?? [])].sort();
    if (!pathPrefixes.length && !paths.length) return [];
    const exclude = excluded(own?.host === target.host ? ownPaths(manifest, base) : [], target.origin, callbacks);
    return [{ ...target, scope: pathPrefixes.length === 1 && !paths.length ? pathPrefixes[0] : null, pathPrefixes, paths, exclude }];
  });
}

/** Whether the raw entry `domain` (`applinks:<host>` or `applinks:*.<domain>`, a `?mode=` aside) covers `host`: a
 * wildcard claims the domain it names and its subdomains (Apple, "Supporting associated domains"; TN3155). */
export function appleCovers(domain, host) {
  const name = domain.split('?')[0];
  return name === `applinks:${host}` || (name.startsWith('applinks:*.') && `.${host}`.endsWith(name.slice('applinks:*'.length)));
}

/** The https callback paths on `origin` (`auth.callback` grants), outside Exact's own paths, which a claim excludes. */
const callbackPaths = (origin, callbacks) => callbacks.filter((c) => originOf(c) === origin)
  .map((c) => new URL(c).pathname).filter((p) => !p.startsWith(EXACT_PATHS));
/** A claim's `exclude`: `own` (`ownPaths` on the app's origin) and the callback paths on `origin`, each once. */
const excluded = (own, origin, callbacks) => [...new Set([...own, ...callbackPaths(origin, callbacks)])];

/** Whether a claimed matcher set covers `target` (an excluded path or directory prefix). */
const matchersCover = (pathPrefixes, paths, target) => pathPrefixes.some((p) => target.startsWith(p))
  || paths.some((p) => p === target || (target.endsWith(EXACT_PATHS) && p.startsWith(target)));

/** What `handle_links: "preferred"` claims, each `{ origin, host, scope, pathPrefixes, paths, exclude }`:
 * when `link_scopes` is declared, those explicit per-origin matchers replace the implicit `app.origin` (`scope`)
 * and `scope_extensions` whole-origin claims; otherwise `app.origin` is narrowed to `scope` and each extension origin
 * is claimed whole. `exclude` lists the paths left to the browser (`/.exact/` on `app.origin` and https auth
 * callbacks). Empty for any other `handle_links` value or an invalid manifest (`linkProblems` refuses it). */
export function linkClaims(manifest, callbacks = []) {
  if (manifest.handle_links !== 'preferred') return [];
  const own = manifest.app?.origin ? claimedOrigin(manifest.app.origin) : null;
  const base = manifest.host?.web?.base ?? '/';
  if (Array.isArray(manifest.link_scopes)) {
    return manifest.link_scopes.flatMap((entry) => {
      const target = claimedOrigin(entry.origin);
      if (!target.origin) return [];
      const mount = (p) => own?.origin === target.origin ? withBase(p, base) : p;
      const pathPrefixes = [...(entry.pathPrefixes ?? [])].map(mount).sort();
      const paths = [...(entry.paths ?? [])].map(mount).sort();
      if (!pathPrefixes.length && !paths.length) return [];
      const exclude = excluded(own?.origin === target.origin ? ownPaths(manifest, base) : [], target.origin, callbacks);
      return [{ ...target, scope: pathPrefixes.length === 1 && !paths.length ? pathPrefixes[0] : null, pathPrefixes, paths, exclude }];
    });
  }
  if (!own?.origin) return [];
  const extensions = (manifest.scope_extensions ?? []).map((e) => claimedOrigin(e.origin)).filter((e) => e.origin);
  const scope = withBase(effectiveScope(manifest), base);
  return [{ ...own, scope, pathPrefixes: [scope], paths: [], exclude: excluded(ownPaths(manifest, base), own.origin, callbacks) },
    ...extensions.map((e) => ({ ...e, scope: '/', pathPrefixes: ['/'], paths: [], exclude: excluded([], e.origin, callbacks) }))];
}

/** The `applinks:` entries the claims derive, for iOS, iPadOS and macOS. */
export const appleLinkDomains = (manifest) => linkClaims(manifest).map((c) => `applinks:${c.host}`);

/** An `apple-app-site-association` `applinks` entry's `components` for `claim`: each excluded path first, then
 * exact paths and prefix matchers (Apple, "Supporting associated domains": the first matching component decides). */
export function appleComponents(claim) {
  const excludes = (claim.exclude ?? []).map((p) => ({ '/': p.endsWith(EXACT_PATHS) ? `${p}*` : p, exclude: true }));
  const prefixes = claim.pathPrefixes ?? (claim.scope ? [claim.scope] : []);
  const exact = claim.paths ?? [];
  return [...excludes, ...exact.map((p) => ({ '/': p })), ...prefixes.map((p) => ({ '/': `${p}*` }))];
}

/** Convert one normalized claim (from `linkClaims` or `rawAndroidAppLinks`) into its Android filter descriptor.
 * Single-prefix claims preserve the `{ host, pathPrefix, exclude, allow, claimed }` shape; multi-prefix or exact-path
 * claims emit `{ host, pathPrefix: null, pathPrefixes, paths, exclude, allow: null, allowPrefixes, allowPaths, claimed }`
 * so `withAppLinks` keeps one `<intent-filter>` per host without outer `<data>` bypassing Android 15+ exclusions. */
function androidFilterFor(claim, from15) {
  const prefixes = claim.pathPrefixes ?? (claim.scope ? [claim.scope] : []);
  const paths = claim.paths ?? [];
  const inside = claim.exclude.filter((p) => matchersCover(prefixes, paths, p));
  if (prefixes.length === 1 && !paths.length) {
    const scope = prefixes[0], grouped = inside.length > 0 && (scope === '/' || from15);
    return { host: claim.host, pathPrefix: scope === '/' || grouped ? null : scope, exclude: grouped ? inside : [], allow: scope, claimed: grouped ? [] : inside };
  }
  const grouped = inside.length > 0 && from15;
  return {
    host: claim.host, pathPrefix: null,
    pathPrefixes: grouped ? [] : prefixes, paths: grouped ? [] : paths,
    exclude: grouped ? inside : [], allow: null,
    allowPrefixes: grouped ? prefixes : [], allowPaths: grouped ? paths : [],
    claimed: grouped ? [] : inside,
  };
}

/** Android's App Link filters for both unified `handle_links: "preferred"` claims and raw `host.android.appLinks`.
 * A filter's own `<data>` paths are matched before its `<uri-relative-filter-group>`s and accept what they match
 * (Android, "<uri-relative-filter-group>"), so an excluded path inside a narrowed claim is left out only when the
 * groups carry the claim instead, which releases before 15 ignore: that is done only when `host.android.minimumOS`
 * (default 12) is 15 or newer. */
export function androidLinkFilters(manifest, callbacks = []) {
  const from15 = Number(manifest.host?.android?.minimumOS ?? '12') >= 15;
  return [...linkClaims(manifest, callbacks), ...rawAndroidAppLinks(manifest, callbacks)].map((c) => androidFilterFor(c, from15));
}

/** `host.ios.associatedDomains`'s removed boolean, refused by name. */
export const REMOVED_DOMAINS = {
  true: 'host.ios.associatedDomains: true was removed: declare "handle_links": "preferred", which claims app.origin on iOS, macOS and Android',
  false: 'host.ios.associatedDomains: false was removed: delete it; nothing is claimed unless handle_links is "preferred"',
};

/** Whether a `protocol_handlers` scheme is the web's own: `http` and
 * `https` make a native app a web browser (LLP 1030 D2, 2026-10-20), and
 * no browser registers them (WHATWG HTML's protocol handler safelist). */
export const isWebScheme = (protocol) => ['http', 'https'].includes(protocol.toLowerCase());
export function protocolHandlerProblems({ protocol_handlers = [], host }) {
  const web = protocol_handlers.filter((h) => isWebScheme(h.protocol));
  const pair = web.length && (new Set(web.map((h) => h.protocol.toLowerCase())).size !== 2 || web.some((h) => h.url !== web[0].url || !h.distribution_only !== !web[0].distribution_only));
  const claimed = ['ios', 'macos', 'android'].flatMap((platform) => (host?.[platform]?.urlSchemes ?? []).filter(isWebScheme).map((s) => `host.${platform}.urlSchemes: ${s} is the web's own scheme; declare http and https together in protocol_handlers`));
  for (const scheme of host?.android?.urlSchemes ?? []) {
    if (protocol_handlers.some(({ protocol }) => protocol.toLowerCase() === scheme.toLowerCase())) {
      claimed.push(`host.android.urlSchemes: ${scheme} is also declared in protocol_handlers`);
    }
  }
  return [...claimed, ...protocol_handlers.flatMap(({ protocol }, i) => protocol_handlers.findIndex(h => h.protocol.toLowerCase() === protocol.toLowerCase()) === i ? [] : [`protocol_handlers[${i}].protocol: ${protocol} is declared more than once`]),
    ...(host?.ios?.webBrowser && web.length === 0 ? ['host.ios.webBrowser: declare http and https together in protocol_handlers'] : []),
    ...(pair ? ['protocol_handlers: http and https come together, with one url and one distribution_only: a web browser claims both'] : [])];
}

/** Validate `pathPrefixes` and `paths` on one `link_scopes` or `host.android.appLinks` entry. */
function matcherProblems(entry, at) {
  const problems = [], prefixes = entry.pathPrefixes ?? [], paths = entry.paths ?? [];
  if (!prefixes.length && !paths.length) {
    return [`${at}: declare at least one path in pathPrefixes or paths`];
  }
  const check = (value, where, isPrefix) => {
    if (!/^\/(?!\/)/.test(value) || /[?#\s\\]/.test(value)) {
      return `${where}: ${JSON.stringify(value)} is not an absolute path (one leading /, no query, fragment, backslash or whitespace)`;
    }
    if (value.includes('//')) return `${where}: ${JSON.stringify(value)} contains an empty path segment ("//")`;
    if (value.includes('*')) return `${where}: ${JSON.stringify(value)} contains *, which is literal in Android's filters and a wildcard in Apple's components`;
    if (value.includes('%')) return `${where}: ${JSON.stringify(value)} contains %; write the decoded path without percent-encoding`;
    if (/(^|\/)\.\.?(\/|$)/.test(value)) return `${where}: ${JSON.stringify(value)} has a dot segment`;
    if (isPrefix && !value.endsWith('/')) {
      return `${where}: ${JSON.stringify(value)} must end with "/" so Android pathPrefix does not match sibling prefixes like "${value}x"; use paths for an exact path`;
    }
    return null;
  };
  const seenPrefixes = new Set(), seenPaths = new Set();
  const validPrefixes = [], validPaths = [];
  prefixes.forEach((p, i) => {
    const err = check(p, `${at}.pathPrefixes[${i}]`, true);
    if (err) return problems.push(err);
    if (seenPrefixes.has(p)) return problems.push(`${at}.pathPrefixes[${i}]: ${JSON.stringify(p)} is declared more than once`);
    seenPrefixes.add(p);
    validPrefixes.push(p);
  });
  paths.forEach((p, i) => {
    const err = check(p, `${at}.paths[${i}]`, false);
    if (err) return problems.push(err);
    if (seenPaths.has(p)) return problems.push(`${at}.paths[${i}]: ${JSON.stringify(p)} is declared more than once`);
    seenPaths.add(p);
    validPaths.push(p);
  });
  if (problems.length) return problems;
  for (const p of validPrefixes) {
    for (const other of validPrefixes) {
      if (p !== other && other.startsWith(p)) problems.push(`${at}.pathPrefixes: ${JSON.stringify(p)} already covers ${JSON.stringify(other)}`);
    }
    for (const exact of validPaths) {
      if (exact.startsWith(p)) problems.push(`${at}.paths: ${JSON.stringify(exact)} is already covered by pathPrefix ${JSON.stringify(p)}`);
    }
  }
  return problems;
}

/** What `handle_links`, `scope`, `scope_extensions`, `link_scopes` and `host.android.appLinks` get wrong beyond the
 * schema (LLP 1038 D8), every problem. */
export function linkProblems(manifest) {
  const problems = [], { handle_links: handle, scope, scope_extensions: extensions = [], link_scopes: linkScopes } = manifest;
  const appOrigin = manifest.app?.origin;
  if (scope !== undefined) {
    if (!/^\/(?!\/)/.test(scope) || /[?#]/.test(scope)) problems.push(`scope: ${JSON.stringify(scope)} is not an absolute path on app.origin (one leading /, no query or fragment)`);
    else if (/[*?]/.test(scope)) problems.push(`scope: ${JSON.stringify(scope)} contains *, which is literal on the web and in Android's pathPrefix and a wildcard in Apple's components`);
    else if (/(^|\/)\.\.?(\/|$)/.test(scope)) problems.push(`scope: ${JSON.stringify(scope)} has a dot segment`);
    else {
      const start = new URL(manifest.start_url ?? '/', 'https://scope.invalid');
      if (start.origin !== 'https://scope.invalid' || !start.pathname.startsWith(scope)) problems.push(`start_url: ${manifest.start_url ?? '/'} is outside scope ${scope}, so the web manifest would ignore the scope`);
    }
  }
  const own = appOrigin ? claimedOrigin(appOrigin) : null;
  if (handle === 'preferred') {
    if (!linkScopes && !appOrigin) problems.push('handle_links: "preferred" claims app.origin, which the manifest does not declare');
    else if (own?.problem) problems.push(`app.origin: ${appOrigin} ${own.problem}`);
  }
  if (linkScopes !== undefined) {
    if (handle !== 'preferred') problems.push('link_scopes: requires "handle_links": "preferred"');
    const seenOrigins = new Set();
    linkScopes.forEach((entry, i) => {
      const at = `link_scopes[${i}]`, { origin, problem } = claimedOrigin(entry.origin);
      if (problem) problems.push(`${at}.origin: ${entry.origin} ${problem}`);
      else if (seenOrigins.has(origin)) problems.push(`${at}.origin: ${entry.origin} repeats another entry`);
      else seenOrigins.add(origin);
      problems.push(...matcherProblems(entry, at));
    });
  }
  const seen = new Set(own?.origin ? [own.origin] : []);
  extensions.forEach((entry, i) => {
    if (entry.type !== 'origin') return problems.push(`scope_extensions[${i}].type: ${JSON.stringify(entry.type)} is not "origin", the only type there is`);
    const { origin, problem } = claimedOrigin(entry.origin);
    if (problem) return problems.push(`scope_extensions[${i}].origin: ${entry.origin} ${problem}`);
    if (seen.has(origin)) return problems.push(`scope_extensions[${i}].origin: ${entry.origin} repeats ${own?.origin === origin ? 'app.origin' : 'another entry'}`);
    seen.add(origin);
  });
  const rawApple = rawAppleDomains(manifest).filter((d) => d.startsWith('applinks:'));
  if (handle === 'not-preferred' && rawApple.length) problems.push(`handle_links: "not-preferred" beside host.ios.associatedDomains ${rawApple.join(', ')}: the two disagree on whether links open the app`);
  const rawAndroid = Array.isArray(manifest.host?.android?.appLinks) ? manifest.host.android.appLinks : [];
  if (handle === 'not-preferred' && rawAndroid.length) problems.push(`handle_links: "not-preferred" beside host.android.appLinks: the two disagree on whether links open the app`);
  const seenAndroidHosts = new Set();
  rawAndroid.forEach((entry, i) => {
    const at = `host.android.appLinks[${i}]`, { host, problem } = claimedHost(entry.host);
    if (problem) problems.push(`${at}.host: ${entry.host} ${problem}`);
    else if (seenAndroidHosts.has(host)) problems.push(`${at}.host: ${entry.host} repeats another entry`);
    else seenAndroidHosts.add(host);
    problems.push(...matcherProblems(entry, at));
  });
  if (!problems.length) {
    const claims = linkClaims(manifest);
    for (const { host } of claims) for (const d of rawApple.filter((d) => appleCovers(d, host))) {
      problems.push(`host.ios.associatedDomains: ${d} covers ${host}, which handle_links claims: one source decides each host's paths, so delete it`);
    }
    const claimedHosts = new Set(claims.map((c) => c.host));
    for (const host of seenAndroidHosts) {
      if (claimedHosts.has(host)) {
        problems.push(`host.android.appLinks: ${host} is already claimed by handle_links: one source decides each host's paths, so delete it`);
      }
    }
  }
  return problems;
}

/** Where a build cannot claim what the manifest asks: one line per host that claims nothing natively, or null. */
export function unclaimedNote(manifest, host) {
  if (manifest.handle_links !== 'preferred') return null;
  const why = {
    tvos: 'tvOS claims no links until an app needs them (LLP 1038 D8)', watchos: 'watchOS claims no links until an app needs them (LLP 1038 D8)',
    windows: 'Windows claims no links: its app URI handlers need a packaged app (LLP 1038 D8)',
    linux: 'Linux has no verified link registration (LLP 1038 D8)' }[host];
  return `handle_links "preferred": ${why}, so links open in the browser`;
}

/** What an APK's App Links cannot do on the releases it supports (`host.android.minimumOS`, default 12): below 12, one
 * navigation or auth callback host that fails verification leaves every autoVerify filter of the app unverified (Android, "Verify App Links");
 * below 15, the excluded paths open the app; an excluded path a narrower scope keeps (`claimed`) opens it on every
 * release. Each is said when the app signs in (`signsIn`), the case the exclusions are for. */
export function androidLinkNotes(manifest, filters, { signsIn = false, callbacks = [] } = {}) {
  const minimum = Number(manifest.host?.android?.minimumOS ?? '12'), notes = [];
  const returns = androidAuthCallbacks(callbacks, manifest).map(c => new URL(c)).filter(url => url.protocol === 'https:');
  const hosts = [...new Set([...filters.map(f => f.host), ...returns.map(url => url.hostname)])];
  if (hosts.length > 1 && minimum < 12) notes.push(`App Links: below Android 12 one unverified host of ${hosts.join(', ')} leaves all of them unverified`);
  const paths = (key) => filters.flatMap((f) => f[key].map((p) => `${f.host}${p}`)), excluded = paths('exclude'), claimed = paths('claimed');
  const opens = (list) => `${list.join(', ')} open${list.length === 1 ? 's' : ''} the app rather than the browser`;
  if (signsIn && excluded.length && minimum < 15) notes.push(`App Links: below Android 15 ${opens(excluded)}, since a filter cannot exclude a path there`);
  if (signsIn && claimed.length) notes.push(`App Links: ${opens(claimed)} on every Android release, since the filter's own path, the scope, matches before an exclusion; with host.android.minimumOS "15" the filter leaves ${claimed.length === 1 ? 'it' : 'them'} to the browser`);
  return notes;
}
