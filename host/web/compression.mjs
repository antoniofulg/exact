// The request headers that choose a representation (Accept-Encoding, RFC 9110 §12.5.3;
// If-None-Match, §13.1.2) and the encoded variants `serve` keeps of a response body.
import { brotliCompress, brotliCompressSync, constants as zlib, gzip, gzipSync } from 'node:zlib';
import { createHash } from 'node:crypto';

// Compressed representations for the production server (`serve.mjs` itself;
// the dev server and drivers send identity bytes). Brotli at quality 11 takes
// seconds for an app's wasm, so a variant is made once per body digest, off
// the request path — the server warms its tree at startup — and a request that
// arrives first gets the identity bytes. A variant no smaller is not kept.

// The media types worth compressing. TrueType and OpenType fonts store their tables uncompressed; WOFF and WOFF2
// compress their own (WOFF 2.0 §5), as raster image, audio and video formats compress their data, and stay out.
// The render host holds the same list (`COMPRESSIBLE`, host/render/src/encode.rs).
export const COMPRESSIBLE = new Set(['application/wasm', 'text/javascript', 'text/css', 'text/html', 'text/plain', 'text/markdown',
  'application/json', 'application/manifest+json', 'application/vnd.exact.envelope+json', 'application/xml', 'image/svg+xml',
  'text/wgsl', 'font/ttf', 'font/otf', 'application/vnd.exact.model', 'application/vnd.exact.texture']);
/** Whether a body of this `Content-Type` is worth compressing: its media type, whatever its parameters. */
export const compressible = type => COMPRESSIBLE.has(type.split(';')[0].trim());
export function compressionCache(limit = 256 * 1024 * 1024) {
  const variants = new Map(), pending = new Map();
  let held = 0;
  const make = (digest, body, encoding) => {
    const key = `${digest}:${encoding}`;
    if (variants.has(key)) return Promise.resolve();
    if (!pending.has(key)) pending.set(key, new Promise(done => {
      const finish = (error, out) => {
        pending.delete(key);
        if (!error && out.length < body.length && held + out.length <= limit) { variants.set(key, out); held += out.length; }
        done();
      };
      if (encoding === 'br') brotliCompress(body, { params: { [zlib.BROTLI_PARAM_QUALITY]: 11, [zlib.BROTLI_PARAM_SIZE_HINT]: body.length } }, finish);
      else gzip(body, { level: 9 }, finish);
    }));
    return pending.get(key);
  };
  return {
    get: (digest, encoding) => variants.get(`${digest}:${encoding}`) ?? null,
    warm: (digest, body) => Promise.all(['br', 'gzip'].map(encoding => make(digest, body, encoding))),
  };
}
export const bodyDigest = body => createHash('sha256').update(body).digest('base64url').slice(0, 32);
/** The encodings a request accepts, per RFC 9110 §12.5.3 (a q of 0 refuses). */
export function acceptedEncodings(header = '') {
  const accepted = new Set();
  for (const part of String(header).split(',')) {
    const [name, ...params] = part.trim().toLowerCase().split(';');
    const q = params.map(p => /^\s*q=([0-9.]+)\s*$/.exec(p)?.[1]).find(Boolean);
    if (name && (q === undefined || Number(q) > 0)) accepted.add(name);
  }
  return accepted;
}
export const matchesETag = (header, etag) => typeof header === 'string'
  && header.split(',').some(tag => { const t = tag.trim(); return t === '*' || t.replace(/^W\//, '') === etag; });

/** Static author assets under `/assets/` and `/deck/` (not injected HTML documents) validate via ETag in dev. */
export const isDevAsset = route => /^\/(assets|deck)\//.test(route) && !/\.html?$/i.test(route);

/** The one byte range `req` asks for, as its match (first and last position, either empty), where a server here answers
 * with it: a GET with no `If-Range` (RFC 9110 §14.2). A range counts the bytes of the representation sent, and a part of
 * a compressed body is no part of the file, so that request is sent the unencoded one. */
export function byteRange(req) {
  const range = req.method !== 'HEAD' && !req.headers['if-range'] && /^bytes=(\d*)-(\d*)$/.exec(req.headers.range ?? '');
  return range && (range[1] || range[2]) ? range : null;
}

// A request URL changes a prebuilt page's link destinations. Encode those bytes
// once for the visit so tracking queries cannot fill the static cache.
export function fileEncoding(req, compression, digest, body, visit) {
  if (!compression) return null;
  const accepted = byteRange(req) ? null : acceptedEncodings(req.headers['accept-encoding']);
  if (!visit) void compression.warm(digest, body);
  return ['br', 'gzip'].find(name => accepted?.has(name) && (visit || compression.get(digest, name)));
}

export function compressPage(body, encoding) {
  if (encoding === 'br') return brotliCompressSync(body, { params: { [zlib.BROTLI_PARAM_QUALITY]: 5 } });
  return encoding === 'gzip' ? gzipSync(body) : body;
}

/** Serve a dev-server response: author assets get `ETag` + `Cache-Control: no-cache` with `304` on `If-None-Match`
 * (keeping `Range` and `HEAD` intact via `sendBody`); all other dev responses keep `Cache-Control: no-store`. */
export function sendDevBody(req, res, route, body, headers, sendBody, status = 200) {
  if (status === 200 && isDevAsset(route)) {
    const bytes = Buffer.isBuffer(body) ? body : Buffer.from(body);
    const etag = `"${bodyDigest(bytes)}"`;
    if (!req.headers.range && matchesETag(req.headers['if-none-match'], etag)) {
      res.writeHead(304, { 'cache-control': 'no-cache', etag, ...(headers.vary ? { vary: headers.vary } : {}) });
      res.end();
      return;
    }
    return sendBody(req, res, bytes, { ...headers, 'cache-control': 'no-cache', etag }, status);
  }
  return sendBody(req, res, body, { ...headers, 'cache-control': 'no-store' }, status);
}
