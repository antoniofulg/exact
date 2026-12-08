let documentOrigin;
function browserOrigin() {
  if (!globalThis.document) return undefined;
  if (documentOrigin === undefined) {
    // Blob URLs carry the creator's effective origin, including an opaque sandbox origin.
    const url = URL.createObjectURL(new Blob());
    try { documentOrigin = new URL(url).origin; } finally { URL.revokeObjectURL(url); }
  }
  return documentOrigin;
}
// Only the server bundle links the renderer's predicate. A browser module always uses its document.
const renderAdmitsPage = import.meta.exactPageAdmits;
export const hasPageOrigin = () => renderAdmitsPage ? renderAdmitsPage() : /^https?:\/\//.test(browserOrigin() ?? '');
export const matchesPage = url => (url.protocol === "http:" || url.protocol === "https:") &&
  (renderAdmitsPage ? renderAdmitsPage(url.origin) : url.origin === browserOrigin());

// a host on the local network as a URL writes it (LLP 1133.036 D5); with `loopback`, loopback too.
const ipv4 = (text) => {
  const parts = text.split(".");
  if (parts.length !== 4) return null;
  const octets = [];
  for (const part of parts) {
    if (!/^(?:0|[1-9]\d{0,2})$/.test(part)) return null;
    const n = Number(part);
    if (n > 255) return null;
    octets.push(n);
  }
  return octets;
};
const hextets = (text) => {
  if (text.includes(".")) {
    const colon = text.lastIndexOf(":");
    if (colon < 0) return null;
    const octets = ipv4(text.slice(colon + 1));
    if (!octets) return null;
    text = `${text.slice(0, colon + 1)}${((octets[0] << 8) | octets[1]).toString(16)}:${((octets[2] << 8) | octets[3]).toString(16)}`;
  }
  const halves = text.split("::");
  if (halves.length > 2) return null;
  const h = halves[0] === "" ? [] : halves[0].split(":");
  const t = halves.length === 2 ? (halves[1] === "" ? [] : halves[1].split(":")) : null;
  if (t === null ? h.length !== 8 : h.length + t.length >= 8) return null;
  const parts = t === null ? h : [...h, ...Array(8 - h.length - t.length).fill("0"), ...t];
  if (!parts.every((x) => /^[0-9a-f]{1,4}$/.test(x))) return null;
  return parts.map((x) => parseInt(x, 16));
};
// The address a host writes: four octets (an IPv4-mapped IPv6 address by the ones it carries), eight hextets, or null for a name.
const address = (host) => {
  if (typeof host !== "string") return null;
  host = host.toLowerCase();
  if (!host.startsWith("[")) {
    return ipv4(host);
  }
  if (!host.endsWith("]")) return null;
  const s = hextets(host.slice(1, -1));
  if (!s) return null;
  return s.slice(0, 5).every((x) => x === 0) && s[5] === 65535 ? [
    s[6] >> 8,
    s[6] & 255,
    s[7] >> 8,
    s[7] & 255
  ] : s;
};
// Whether `host`, as a URL writes it, is a loopback host (LLP 1016 D6): IPv4 127.0.0.0/8, IPv6 [::1],
// an IPv4-mapped IPv6 address carrying 127.0.0.0/8, or exact `localhost` (at most one trailing dot).
export const isLoopback = (host) => {
  if (typeof host !== "string") return false;
  host = host.toLowerCase();
  const a = address(host);
  if (a?.length === 4) {
    return a[0] === 127;
  }
  if (a) {
    return a.slice(0, 7).every((x) => x === 0) && a[7] === 1;
  }
  return host.replace(/\.$/, "") === "localhost";
};
// The cloud instance metadata service, which no grant admits as local: 169.254.169.254 and EC2's fd00:ec2::254 (exact_grants::is_cloud_metadata).
export const isCloudMetadata = (host) => {
  if (typeof host !== "string") return false;
  const a = address(host.toLowerCase());
  return a?.length === 4 ? a.join(".") === "169.254.169.254" : a?.map((x) => x.toString(16)).join(":") === "fd00:ec2:0:0:0:0:0:254";
};
export const isLocalNetwork = (host, loopback) => {
  if (typeof host !== "string") return false;
  if (loopback && isLoopback(host)) {
    return true;
  }
  host = host.toLowerCase();
  if (isCloudMetadata(host)) {
    return false;
  }
  const a = address(host), name = host.replace(/\.$/, "");
  if (a?.length === 4) {
    return a[0] === 10 || a[0] === 172 && a[1] >= 16 && a[1] <= 31 || a[0] === 192 && a[1] === 168 || a[0] === 169 && a[1] === 254;
  }
  if (a) {
    return (a[0] & 65024) === 64512 || (a[0] & 65472) === 65152;
  }
  return /.\.local$/.test(name);
};
export { address };

// The network tuples validated by admission and read by the test driver.
const networkGrants = new Set([
  "fetch",
  "fetch-subdomains",
  "websocket",
  "websocket-subdomains"
]);
export const schemeGrants = {
  "fetch-scheme": ["http", "https"],
  "websocket-scheme": ["ws", "wss"]
};
// `local-network` (LLP 1133.036 D5): a host on the local network as the URL writes it; with `development`, loopback too.
const localGrants = new Set(["fetch-local-network", "websocket-local-network"]);
// `loopback` (LLP 1016 D6): a loopback host as the URL writes it, at any port, with no trailing modifier.
const loopbackGrants = new Set(["fetch-loopback", "websocket-loopback"]);
export function validNetworkGrant(grant) {
  if (globalThis.__exactFetchSelf !== false && grant[0] === "fetch-self") return grant.length === 1;
  if (networkGrants.has(grant[0])) {
    const [kind, scheme, host, port] = grant;
    if (grant.length !== 4 || typeof host !== "string" || !host || host !== host.toLowerCase()
        || !/^[a-z][a-z0-9+.-]*$/.test(scheme) || !Number.isInteger(port) || port < 0 || port > 65535) return false;
    if (!kind.endsWith("-subdomains")) return true;
    const address = host.startsWith("[") || /^(?:https?|wss?|ftp)$/.test(scheme) && /^[\d.]+$/.test(host);
    return (kind !== "websocket-subdomains" || /^(ws|wss)$/.test(scheme))
      && !address && !host.endsWith(".") && host.split(".").filter(Boolean).length >= 2;
  }
  if (Object.hasOwn(schemeGrants, grant[0])) {
    return grant.length === 2 && schemeGrants[grant[0]].includes(grant[1]);
  }
  if (localGrants.has(grant[0])) {
    return grant.length === 1 || grant.length === 2 && grant[1] === "development";
  }
  if (loopbackGrants.has(grant[0])) {
    return grant.length === 1;
  }
  return false;
}

const networkTuple = (kind, target) => {
  const wildcard = kind.endsWith("-subdomains");
  if (wildcard && !target.includes("://*.")) {
    return null;
  }
  // Userinfo is refused, as in Rust: `https://a.example@evil.com` is evil.com.
  if (target.includes("@") || (wildcard ? target.replace("://*.", "://") : target).includes("*")) {
    return null;
  }
  try {
    const url = new URL(wildcard ? target.replace("://*.", "://") : target);
    const port = Number(url.port || {
      "http:": 80,
      "https:": 443,
      "ws:": 80,
      "wss:": 443,
      "ftp:": 21
    }[url.protocol]);
    if (!url.hostname || !Number.isInteger(port)) {
      return null;
    }
    if (wildcard && (!["", "/"].includes(url.pathname) || url.search || url.hash)) {
      return null;
    }
    return [
      kind,
      url.protocol.slice(0, -1).toLowerCase(),
      url.hostname.toLowerCase(),
      port
    ];
  } catch {
    return null;
  }
};
export function networkGrantTuple(words) {
  const [capability, target] = words;
  if (capability !== "net.fetch" && capability !== "net.websocket") return null;
  if (target === "local-network") {
    return words.length === 2 || words.length === 3 && words[2] === "development" ? [capability === "net.fetch" ? "fetch-local-network" : "websocket-local-network", ...words.slice(2)] : null;
  }
  if (target === "loopback") {
    return words.length === 2 ? [capability === "net.fetch" ? "fetch-loopback" : "websocket-loopback"] : null;
  }
  if (words.length !== 2) return null;
  const scheme = /^[a-z][a-z0-9+.-]*:$/i.test(target) ? target.slice(0, -1).toLowerCase() : null;
  if (scheme != null) {
    const kind = capability === "net.fetch" ? "fetch-scheme" : "websocket-scheme";
    return schemeGrants[kind].includes(scheme) ? [kind, scheme] : null;
  }
  if (capability === "net.fetch") {
    if (globalThis.__exactFetchSelf !== false && target === "self") return ["fetch-self"];
    return networkTuple(target.includes("://*.") ? "fetch-subdomains" : "fetch", target);
  }
  return networkTuple(target.includes("://*.") ? "websocket-subdomains" : "websocket", target);
}
