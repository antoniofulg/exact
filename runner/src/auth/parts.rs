//! The URL pieces sign-in compares, and their percent-decoding.
use super::WEB_CALLBACK_PATH;

/// The pieces of an absolute URL this module compares. Enough for
/// `scheme:/path`, `https://host[:port]/path?query#fragment`; not a general
/// parser.
#[derive(Debug)]
pub(super) struct Url<'a> {
    pub(super) scheme: String,
    pub(super) authority: Option<&'a str>,
    pub(super) path: &'a str,
    pub(super) query: Option<&'a str>,
    pub(super) fragment: Option<&'a str>,
}

impl<'a> Url<'a> {
    pub(super) fn parse(text: &'a str) -> Option<Url<'a>> {
        let colon = text.find(':')?;
        let scheme = &text[..colon];
        let mut chars = scheme.chars();
        if !chars.next()?.is_ascii_alphabetic()
            || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            || text.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return None;
        }
        let rest = &text[colon + 1..];
        let (rest, fragment) = match rest.split_once('#') {
            Some((r, f)) => (r, Some(f)),
            None => (rest, None),
        };
        let (rest, query) = match rest.split_once('?') {
            Some((r, q)) => (r, Some(q)),
            None => (rest, None),
        };
        let (authority, path) = match rest.strip_prefix("//") {
            Some(after) => {
                let end = after.find('/').unwrap_or(after.len());
                (Some(&after[..end]), &after[end..])
            }
            None => (None, rest),
        };
        if authority.is_some_and(str::is_empty) {
            return None;
        }
        if authority.is_none() && !(path.starts_with('/') && !path.starts_with("//")) {
            return None;
        }
        Some(Url {
            scheme: scheme.to_ascii_lowercase(),
            authority,
            path,
            query,
            fragment,
        })
    }

    /// The origin as the URL Standard serializes it: the host lower-cased, the
    /// scheme's default port dropped and any other written as its number.
    pub(super) fn origin(&self) -> Option<String> {
        let host = self.authority?.rsplit('@').next()?.to_ascii_lowercase();
        let (name, port) = match host.rfind(':').filter(|&at| !host[at..].contains(']')) {
            Some(at) => (&host[..at], &host[at + 1..]),
            None => (host.as_str(), ""),
        };
        let default = match self.scheme.as_str() {
            "https" | "wss" => Some(443),
            "http" | "ws" => Some(80),
            _ => None,
        };
        Some(match port.parse::<u16>().ok() {
            _ if port.is_empty() => format!("{}://{name}", self.scheme),
            Some(port) if Some(port) == default => format!("{}://{name}", self.scheme),
            Some(port) => format!("{}://{name}:{port}", self.scheme),
            None => format!("{}://{host}", self.scheme),
        })
    }

    /// The path as the URL Standard resolves it, then decoded: `.` and `..`
    /// segments (`%2e` spelt too) removed before any escape is read, as
    /// scripts/links.mjs `webAuthCallback` reads `URL.pathname`.
    fn resolved_path(&self) -> String {
        let mut out: Vec<&str> = Vec::new();
        let segments: Vec<&str> = self.path.split('/').skip(1).collect();
        for (i, segment) in segments.iter().enumerate() {
            match segment.to_ascii_lowercase().replace("%2e", ".").as_str() {
                ".." => drop(out.pop()),
                "." => {}
                _ => {
                    out.push(segment);
                    continue;
                }
            }
            if i + 1 == segments.len() {
                out.push("");
            }
        }
        decode(&format!("/{}", out.join("/")))
    }

    /// Exact's web page, or `page`: the app's own (`Delivery::web_callback`).
    pub(super) fn web_callback(&self, page: Option<&str>) -> bool {
        let path = self.resolved_path();
        let at = |p: Url| p.origin() == self.origin() && p.resolved_path() == path;
        self.scheme == "https"
            && (path.ends_with(WEB_CALLBACK_PATH) || page.and_then(Url::parse).is_some_and(at))
    }
}

/// A query's `name=value` pairs, percent-decoded, `+` as a space.
pub(super) fn query_pairs(query: &str) -> impl Iterator<Item = (String, String)> + '_ {
    query.split('&').filter(|p| !p.is_empty()).map(|pair| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(name), decode(value))
    })
}

/// `%` and two hex digits as a byte (a trailing one too), `+` a space,
/// anything else as written: the loopback receiver's rule as well
/// (`exact-listen`'s `loopback.rs`), so the two read one `state`.
pub(super) fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| Some(hex(*bytes.get(i + 1)?)? << 4 | hex(*bytes.get(i + 2)?)?))
            .flatten();
        match (bytes[i], escaped) {
            (_, Some(b)) => {
                out.push(b);
                i += 2;
            }
            (b'+', _) => out.push(b' '),
            (b, _) => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
