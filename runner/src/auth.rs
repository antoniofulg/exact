//! `openAuthSession` (LLP 1069.006): a request to `exact-auth:` whose body
//! names an authorization URL, the callback it returns to and the `state` it
//! carries. Every host's arm asks this module first, so one rule checks the
//! grants, holds the request for the agent, accepts a callback, and keeps the
//! one-sheet rule; the host only opens the platform's surface (an
//! `ASWebAuthenticationSession`, a popup, a loopback receiver) and reports
//! what came back.
//!
//! @ref LLP 1069.006 D1 (the request and its statuses) / D2 (`auth.session`
//! and `auth.callback`) / D3 (the host's own scheme, host and path match;
//! one sheet per window; supersession) / D7 (the substitute: a hold the
//! agent answers with a callback URL, checked the same way)
//! @ref LLP 1133.005 D9 (a loopback callback: several at once, one per
//! port; exactly one `code` or `error`)
//!
//! The reply is HTTP-shaped: 200 carries the callback URL (delivery, not a
//! sign-in), 499 `cancelled`, 403 the grant, 409 `already open`, 428 `popup
//! blocked` (web), 501 no system browser, 502 anything else (`port in use`
//! included). A callback URL carries a code, so no journal line, hold
//! summary or refusal here ever includes one.

use crate::json::{field_bool, field_str, quote};
use parts::{query_pairs, Url};

mod parts;
use crate::{DataSource, Outcome, RequestOut, Response, Runner};

/// The reserved URL of an auth session request.
pub const AUTH_URL: &str = "exact-auth:";

/// The path of the web's callback page, on the app's own origin (D4).
pub const WEB_CALLBACK_PATH: &str = "/.exact/auth/callback";

/// One request's session: what the host opens and what it accepts back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// The authorization URL.
    pub url: String,
    /// The callback this request returns to, exactly.
    pub callback: String,
    /// The `state` the callback must carry, exactly once.
    pub state: String,
    /// This is an RP-initiated logout, whose return carries no sign-in answer
    /// and may omit `state`.
    pub logout: bool,
    /// The web's blank window reserved synchronously at the press. Other
    /// hosts ignore it.
    pub prepared: Option<String>,
    /// Ask for no shared cookies (`prefersEphemeralWebBrowserSession`).
    pub ephemeral: bool,
    /// The sentence a loopback callback's page shows under its heading, in
    /// place of the host's own (LLP 1133.005 D9).
    pub message: Option<String>,
}

/// The longest `message` a loopback callback's page shows, in characters.
const MESSAGE_CHARS: usize = 500;

impl Session {
    /// The request body, `{"url","callback","state","logout","prepared","ephemeral","message"}`.
    pub fn from_json(json: &str) -> Result<Session, String> {
        let text = |k: &str| field_str(json, k).filter(|v| !v.is_empty());
        let (Some(url), Some(callback), Some(state)) =
            (text("url"), text("callback"), text("state"))
        else {
            return Err("an auth session needs url, callback and a non-empty state".into());
        };
        if bent_http(&url) {
            return Err("the authorization URL is not a plain http: or https: URL".into());
        }
        if bent_http(&callback) {
            return Err("the callback is not a scheme:/path or https://host/path".into());
        }
        let parts = Url::parse(&url).ok_or("the authorization URL is not absolute")?;
        if !matches!(parts.scheme.as_str(), "https" | "http") || parts.authority.is_none() {
            return Err("the authorization URL is not http: or https:".into());
        }
        if parts.authority.is_some_and(|a| a.contains('@')) {
            return Err("the authorization URL carries userinfo".into());
        }
        let callback_parts = Url::parse(&callback)
            .filter(|c| c.fragment.is_none() && c.query.is_none())
            .ok_or("the callback is not a scheme:/path or https://host/path")?;
        if matches!(callback_parts.scheme.as_str(), "http" | "https")
            && callback_parts.authority.is_none()
        {
            return Err("the callback is not a scheme:/path or https://host/path".into());
        }
        if callback_parts.authority.is_some_and(|a| a.contains('@')) {
            return Err("the callback carries userinfo".into());
        }
        let message = field_str(json, "message");
        if message.as_ref().is_some_and(|m| {
            m.is_empty() || m.chars().count() > MESSAGE_CHARS || m.chars().any(char::is_control)
        }) {
            return Err(format!(
                "the callback page's message is one line of plain text, 1 to {MESSAGE_CHARS} characters"
            ));
        }
        Ok(Session {
            url,
            callback,
            state,
            logout: field_bool(json, "logout"),
            prepared: field_str(json, "prepared").filter(|v| !v.is_empty()),
            ephemeral: field_bool(json, "ephemeral"),
            message,
        })
    }

    /// The body a source sends: `openAuthSession`'s own spelling.
    pub fn to_json(&self) -> String {
        let mut s = String::from("{\"url\":");
        quote(&self.url, &mut s);
        s.push_str(",\"callback\":");
        quote(&self.callback, &mut s);
        s.push_str(",\"state\":");
        quote(&self.state, &mut s);
        s.push_str(&format!(",\"logout\":{}", self.logout));
        if let Some(prepared) = &self.prepared {
            s.push_str(",\"prepared\":");
            quote(prepared, &mut s);
        }
        s.push_str(&format!(",\"ephemeral\":{}", self.ephemeral));
        if let Some(message) = &self.message {
            s.push_str(",\"message\":");
            quote(message, &mut s);
        }
        s.push('}');
        s
    }

    /// The hold's inspection summary (D7): the authorization URL's origin
    /// and path, its query's parameter names, and the values of `client_id`
    /// and `request_uri` only (a URL can carry an `id_token_hint`); the
    /// callback, `state` and `ephemeral`.
    pub fn summary(&self) -> String {
        self.summary_with(fixture_origin().as_deref())
    }

    /// The summary, with the drive's declared auth fixture, if any.
    fn summary_with(&self, fixture: Option<&str>) -> String {
        let parts = Url::parse(&self.url);
        let (origin, path, query) = parts.as_ref().map_or((String::new(), "", ""), |p| {
            (
                p.origin().unwrap_or_default(),
                p.path,
                p.query.unwrap_or(""),
            )
        });
        let mut s = String::from("{\"origin\":");
        quote(&origin, &mut s);
        s.push_str(",\"path\":");
        quote(path, &mut s);
        s.push_str(",\"params\":[");
        let mut shown = String::new();
        for (i, (name, value)) in query_pairs(query).enumerate() {
            if i > 0 {
                s.push(',');
            }
            quote(&name, &mut s);
            if matches!(name.as_str(), "client_id" | "request_uri") {
                shown.push(',');
                quote(&name, &mut shown);
                shown.push(':');
                quote(&value, &mut shown);
            }
        }
        s.push(']');
        s.push_str(&shown);
        // The drive's declared fixture server (its app's own server, named
        // by the authored test's driver): its URL is shown whole, so the
        // test's `authorize` can follow it (LLP 1146 D4). Any other URL,
        // loopback included, keeps D7's redaction.
        if !origin.is_empty() && fixture == Some(origin.as_str()) {
            s.push_str(",\"url\":");
            quote(&self.url, &mut s);
        }
        s.push_str(",\"callback\":");
        if Url::parse(&self.callback).is_some_and(|p| {
            p.authority.is_some_and(|a| a.contains('@'))
                || (matches!(p.scheme.as_str(), "http" | "https") && p.authority.is_none())
        }) {
            quote("<redacted callback>", &mut s);
        } else {
            quote(&self.callback, &mut s);
        }
        s.push_str(",\"state\":");
        quote(&self.state, &mut s);
        s.push_str(&format!(
            ",\"logout\":{},\"ephemeral\":{}}}",
            self.logout, self.ephemeral
        ));
        s
    }
}

/// A sign-in's answer, in the query or the fragment (RFC 6749 §4.1.2, §4.2.2; OpenID Connect
/// Core 1.0 §3.2.2.5). A logout return carries none of these (LLP 1069.006 D3).
fn sign_in_response(name: &str) -> bool {
    matches!(name, "code" | "error" | "id_token" | "access_token")
}

/// Whether `a` and `b` are equal, in time that depends on their lengths only.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// The auth fixture an agent drive declared (`EXACT_AUTH_FIXTURE`, LLP 1146
/// D4): a loopback origin only, and only under the agent, which reads it.
fn fixture_origin() -> Option<String> {
    let agent = std::env::var_os("EXACT_AGENT").is_some();
    declared_fixture(std::env::var("EXACT_AUTH_FIXTURE").ok(), agent)
}

/// The fixture `value` declares, under the agent and when it is loopback.
fn declared_fixture(value: Option<String>, agent: bool) -> Option<String> {
    let origin = value?;
    let parsed = Url::parse(&origin)?;
    (loopback(&parsed) && agent).then_some(origin)
}

/// Whether `url` is on a loopback host (`localhost`, `127.0.0.1`, `[::1]`).
fn loopback(url: &Url<'_>) -> bool {
    let host = url.authority.unwrap_or("");
    let host = host.rsplit_once(':').map_or(host, |(h, port)| {
        if port.chars().all(|c| c.is_ascii_digit()) {
            h
        } else {
            host
        }
    });
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// Whether `grant` has the origin-only HTTP(S) URL shape an `auth.session`
/// target requires: no control/whitespace characters, no userinfo or backslash
/// in the authority, and no path beyond `/`, query or fragment.
pub(crate) fn is_session_grant_origin(grant: &str) -> bool {
    Url::parse(grant).is_some_and(|u| {
        matches!(u.scheme.as_str(), "http" | "https")
            && u.authority.is_some_and(|a| !a.contains(['@', '\\']))
            && matches!(u.path, "" | "/")
            && u.query.is_none()
            && u.fragment.is_none()
    })
}

/// `net.fetch`'s grammar for one `auth.session` target: an origin, or
/// `scheme://*.domain` (a subdomain of a domain of two or more labels).
/// The refusal of the first `auth.session` line that is not an origin, for
/// the bake to report. D2 matches a sign-in URL's origin against the grant, so
/// a line with a path (an issuer, say) admits no sign-in at all.
pub fn session_grant_refusal(grants: &str) -> Option<String> {
    grants.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("auth.session")?;
        // Another grant word that begins so (`auth.sessions`) is not this one.
        if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
            return None;
        }
        let grant = rest.trim();
        if grant.is_empty() {
            return Some("grants: `auth.session` names no origin. An auth.session grant names a scheme, host and port, and admits every sign-in page there; write `auth.session https://login.example`, the sign-in page's".into());
        }
        if is_session_grant_origin(grant) {
            return None;
        }
        let url = Url::parse(grant);
        let origin = url.as_ref().filter(|u| {
            matches!(u.scheme.as_str(), "http" | "https") && u.authority.is_some()
        });
        let write = origin
            .and_then(Url::origin)
            .map_or(String::new(), |o| format!("; write `auth.session {o}`"));
        Some(format!(
            "grants: `auth.session {grant}` is not an origin. An auth.session grant names a scheme, host and port, and admits every sign-in page there{write}"
        ))
    })
}

/// Whether `grant` admits `url`'s origin, read through `link`: an archive
/// without I/O admits none, as grants that name none.
fn origin_admits(link: crate::grants::GrantsLink, grant: &str, url: &Url<'_>) -> bool {
    let (Some(link), Some(origin)) = (link, url.origin()) else {
        return false;
    };
    (link.session_admits)(grant, &origin)
}

/// The grant lines that apply: the app's, narrowed by a mixed app's source
/// scope, which may only select lines the app has.
fn effective<'a>(admitted: &'a str, scope: Option<&'a str>) -> Result<Vec<&'a str>, String> {
    let lines = |s: &'a str| -> Vec<&'a str> {
        s.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
    };
    let admitted_lines = lines(admitted);
    match scope {
        None => Ok(admitted_lines),
        Some(scope) => {
            let scoped = lines(scope);
            if scoped.iter().any(|l| !admitted_lines.contains(l)) {
                return Err("the source's grants exceed the app's".into());
            }
            Ok(scoped)
        }
    }
}

/// Every `auth.callback` the grants name, in order.
pub fn callbacks(grants: &str) -> Vec<String> {
    grants
        .lines()
        .filter_map(|l| l.trim().strip_prefix("auth.callback "))
        .map(|c| c.trim().to_string())
        .collect()
}

/// Whether `callback` is a web popup's return, which stays in the browser.
pub fn web_return(callback: &str, page: Option<&str>) -> bool {
    Url::parse(callback).is_some_and(|u| u.web_callback(page))
}

/// This carrier's callback, known before PAR (D2): on the web (the wasm
/// target, which refuses a configured page) `<origin>/.exact/auth/callback`;
/// natively the first private-use scheme the app grants, else its first
/// claimed https callback that is no web return (`page`: the app's
/// configured one, `Store::web_callback`). `None` when there is none.
pub fn carrier_callback(
    grants: &str,
    web_origin: Option<&str>,
    page: Option<&str>,
) -> Option<String> {
    if let Some(origin) = web_origin {
        return Some(format!(
            "{}{WEB_CALLBACK_PATH}",
            origin.trim_end_matches('/')
        ));
    }
    let all = callbacks(grants);
    all.iter()
        .find(|c| Url::parse(c).is_some_and(|u| u.authority.is_none()))
        // A loopback grant names no port, so it is no callback by itself.
        .or_else(|| {
            all.iter()
                .find(|c| Url::parse(c).is_some_and(|u| u.scheme != "http") && !web_return(c, page))
        })
        .cloned()
}

/// A browser's URL parser reads a backslash in an http(s) URL as a slash and
/// drops tabs and newlines, so such a URL can carry userinfo this parser does
/// not see as authority: it is refused before anything echoes it.
fn bent_http(raw: &str) -> bool {
    let lower = raw.trim_start().to_ascii_lowercase();
    (lower.starts_with("http:") || lower.starts_with("https:"))
        && raw.contains(['\\', '\t', '\n', '\r'])
}

/// D2's checks: the authorization URL is on a granted `auth.session`
/// origin, and the callback is a granted `auth.callback` — or, on a
/// loopback development page, that page's own callback. `Err` is the 403
/// text, naming the grant it lacks.
pub fn check_grants(
    link: crate::grants::GrantsLink,
    session: &Session,
    admitted: &str,
    scope: Option<&str>,
    web_origin: Option<&str>,
) -> Result<(), String> {
    let lines = effective(admitted, scope)?;
    if bent_http(&session.url) || bent_http(&session.callback) {
        return Err("the authorization URL or callback is not a plain http(s) URL".into());
    }
    let url = Url::parse(&session.url).ok_or("the authorization URL is not absolute")?;
    if url.authority.is_some_and(|a| a.contains('@')) {
        return Err("the authorization URL carries userinfo".into());
    }
    if Url::parse(&session.callback).is_some_and(|u| {
        u.authority.is_some_and(|a| a.contains('@'))
            || (matches!(u.scheme.as_str(), "http" | "https") && u.authority.is_none())
    }) {
        return Err("the callback has userinfo or malformed HTTP(S) authority".into());
    }
    let origin = url.origin().unwrap_or_default();
    if !lines.iter().any(|l| {
        l.strip_prefix("auth.session ")
            .is_some_and(|g| origin_admits(link, g.trim(), &url))
    }) {
        return Err(format!("outside the app's grants (auth.session {origin})"));
    }
    // A loopback callback (LLP 1133.005 D9) is granted at any port; on a
    // native host an `http:` callback is one or nothing.
    let looped = loopback_callback(&session.callback);
    let http = Url::parse(&session.callback).is_some_and(|u| u.scheme == "http");
    if web_origin.is_none() && http && looped.is_none() {
        return Err(format!(
            "a loopback callback is http://127.0.0.1:<port>/<path> or http://[::1]:<port>/<path>, not {} (RFC 8252 §8.3)",
            session.callback
        ));
    }
    let granted = lines.iter().any(|l| {
        l.strip_prefix("auth.callback ")
            .map(str::trim)
            .is_some_and(|g| {
                g == session.callback || looped.is_some() && loopback_admits(g, &session.callback)
            })
    });
    let development = web_origin.is_some_and(|o| {
        session.callback == format!("{}{WEB_CALLBACK_PATH}", o.trim_end_matches('/'))
            && Url::parse(o).is_some_and(|u| loopback(&u))
    });
    if !granted && !development {
        return Err(format!(
            "outside the app's grants (auth.callback {})",
            session.callback
        ));
    }
    Ok(())
}

/// A loopback callback's host (`127.0.0.1` or `[::1]`), port and path
/// (LLP 1133.005 D9): `http://127.0.0.1:<port>/<path>` with a port of 1 to
/// 65535 as a browser writes it in `Host` (no sign or leading zero, not the
/// default 80, which `Host` leaves out), no query and no fragment.
/// `localhost` is none: RFC 8252 §8.3.
pub fn loopback_callback(callback: &str) -> Option<(&'static str, u16, String)> {
    let url = Url::parse(callback)?;
    if url.scheme != "http" || url.query.is_some() || url.fragment.is_some() {
        return None;
    }
    let (host, port) = url.authority?.rsplit_once(':')?;
    let host = match host {
        "127.0.0.1" => "127.0.0.1",
        "[::1]" => "[::1]",
        _ => return None,
    };
    let port = port
        .parse::<u16>()
        .ok()
        .filter(|p| *p > 0 && *p != 80 && p.to_string() == port)?;
    (url.path.starts_with('/') && url.path.len() > 1).then(|| (host, port, url.path.to_string()))
}

/// Whether the grant `http://127.0.0.1/<path>` (or `[::1]`, with no port)
/// admits the loopback `callback`: the same host and path, at any port, as
/// RFC 8252 §7.3 asks of an authorization server.
fn loopback_admits(grant: &str, callback: &str) -> bool {
    let (Some(g), Some((host, _, path))) = (Url::parse(grant), loopback_callback(callback)) else {
        return false;
    };
    g.scheme == "http"
        && g.authority == Some(host)
        && g.path == path
        && g.query.is_none()
        && g.fragment.is_none()
}

/// D3's match, on every host: `got`'s scheme, host and path equal
/// `session.callback`'s exactly (no userinfo; the same port), and its query
/// and fragment together carry `state` exactly once, equal to the request's.
/// A logout carries no sign-in answer, and its state may be absent. `Err`
/// says which check failed, never the URL.
pub fn accept(session: &Session, got: &str) -> Result<(), String> {
    let want = Url::parse(&session.callback).ok_or("the request's callback is unreadable")?;
    let url = Url::parse(got).ok_or("the callback is not an absolute URL")?;
    if url.scheme != want.scheme {
        return Err("the callback's scheme is not the request's".into());
    }
    if url.authority.is_some_and(|a| a.contains('@')) {
        return Err("the callback carries userinfo".into());
    }
    let host = |u: &Url<'_>| u.authority.map(str::to_ascii_lowercase);
    if host(&url) != host(&want) {
        return Err("the callback's host is not the request's".into());
    }
    if url.path != want.path {
        return Err("the callback's path is not the request's".into());
    }
    let mut states = Vec::new();
    let mut has_response = false;
    for (name, value) in
        query_pairs(url.query.unwrap_or("")).chain(query_pairs(url.fragment.unwrap_or("")))
    {
        if name == "state" {
            states.push(value);
        } else if sign_in_response(&name) {
            has_response = true;
        }
    }
    if session.logout && has_response {
        return Err("the logout return carries a sign-in response".into());
    }
    match states.as_slice() {
        [one] if same(one, &session.state) => Ok(()),
        [] if session.logout => Ok(()),
        [] => Err("the callback carries no state".into()),
        [_] => Err("the callback's state is not the request's".into()),
        _ => Err("the callback carries state more than once".into()),
    }
}

/// A loopback callback's further check (LLP 1133.005 D9): it is an
/// authorization response, so its query carries exactly one non-empty
/// `code` and no `error`, or the reverse (RFC 6749 §4.1.2, §4.1.2.1). The
/// receiver answers anything else 400 and keeps listening, so a stray
/// request with the right `state` does not end the sign-in.
pub fn one_code_or_error(got: &str) -> Result<(), String> {
    let query = Url::parse(got).and_then(|u| u.query).unwrap_or("");
    let (mut codes, mut errors) = (Vec::new(), Vec::new());
    for (name, value) in query_pairs(query) {
        match name.as_str() {
            "code" => codes.push(value),
            "error" => errors.push(value),
            _ => {}
        }
    }
    match (codes.as_slice(), errors.as_slice()) {
        ([one], []) | ([], [one]) if !one.is_empty() => Ok(()),
        _ => Err("the callback does not carry exactly one code or error".into()),
    }
}

/// A live session: its ticket, target and request, and whether a loopback
/// receiver waits for it instead of a sheet or popup.
#[derive(Clone, Debug)]
struct Live {
    ticket: u64,
    target: String,
    session: Session,
    listened: bool,
}

impl Live {
    /// D3's match, and for a loopback receiver its further check.
    fn accept(&self, got: &str) -> Result<(), String> {
        accept(&self.session, got)?;
        if self.listened && !self.session.logout {
            one_code_or_error(got)?;
        }
        Ok(())
    }

    /// The address a loopback receiver binds for it: its host and port, since
    /// `127.0.0.1:N` and `[::1]:N` bind independently.
    fn address(&self) -> Option<(&'static str, u16)> {
        let address = loopback_callback(&self.session.callback).map(|(host, port, _)| (host, port));
        address.filter(|_| self.listened)
    }
}

/// The live sessions and the answers settled for them, kept by the runner.
#[derive(Debug, Default)]
pub struct Sessions {
    /// The `auth.callback` endpoints the app's grants declared at boot.
    callbacks: Vec<String>,
    live: Vec<Live>,
    settled: Vec<(u64, Outcome)>,
    /// Tickets whose session a host opened and must cancel once forgotten.
    opened: Vec<u64>,
}

impl Sessions {
    /// None yet, for an app whose grants are `grants`.
    pub(crate) fn declared(grants: &str) -> Self {
        Self {
            callbacks: callbacks(grants),
            ..Self::default()
        }
    }
}

/// What a host does with an `exact-auth:` request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arm {
    /// Answered now (a refusal); the host delivers the settled outcome.
    Settled,
    /// Held for the agent: nothing is shown.
    Held,
    /// Open the platform's surface for this session.
    Present(Session),
}

/// How a host reaches a system browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Browser {
    /// An authentication session (Apple).
    Native,
    /// An Auth Tab or the system browser, returning through a declared callback.
    Android,
    /// A popup to the app's callback page, on this origin (the web).
    Web,
    /// None (Linux, D5).
    None,
}

fn response(status: u16, body: &str) -> Outcome {
    Outcome::Response(Response {
        status,
        headers: vec![("content-type".into(), "text/plain".into())],
        body: body.as_bytes().to_vec(),
    })
}

/// Settle `ticket` with `status` and `body` (a host's report, a refusal, or
/// the agent's answer), for the host's next delivery. The live session ends.
pub fn settle<D: DataSource>(runner: &mut Runner<D>, ticket: u64, status: u16, body: &str) {
    let auth = runner.auth_mut();
    auth.live.retain(|l| l.ticket != ticket);
    auth.opened.retain(|t| *t != ticket);
    auth.settled.push((ticket, response(status, body)));
    let line = match status {
        200 => "callback accepted".to_string(),
        499 => "cancelled".to_string(),
        // A refusal's body is its reason, which never carries the URL (D3).
        other if !body.is_empty() => format!("answered {other}: {body}"),
        other => format!("answered {other}"),
    };
    runner.log(format!("auth {ticket}: {line}"));
}

/// A host's report of how the session for `ticket` ended (D3, D4):
/// `Ok(url)` a callback (accepted here, or 502 with the failed check),
/// `Err((status, message))` a cancellation (499) or a failure. Nothing
/// happens for a ticket with no live session (superseded, or answered).
pub fn complete<D: DataSource>(
    runner: &mut Runner<D>,
    ticket: u64,
    result: Result<&str, (u16, &str)>,
) {
    let Some(live) = runner.auth_mut().find(ticket).cloned() else {
        runner.log(format!("auth {ticket}: a late completion, dropped"));
        return;
    };
    match result {
        Ok(url) => match live.accept(url) {
            Ok(()) => settle(runner, ticket, 200, url),
            Err(why) => settle(runner, ticket, 502, &why),
        },
        Err((status, message)) => settle(runner, ticket, status, message),
    }
}

/// Whether `url` is at `callback`'s endpoint: its scheme, authority and
/// path, whatever the userinfo, query or fragment. It is recognized even
/// with malformed userinfo or query, which `complete` then rejects.
fn at_endpoint(url: &str, callback: &str) -> bool {
    let endpoint = url.split(['?', '#']).next().unwrap_or(url);
    let Some((scheme, rest)) = endpoint.split_once(':') else {
        return false;
    };
    let (host, path) = match rest.strip_prefix("//") {
        Some(after) => {
            let (auth, path) = after.split_at(after.find('/').unwrap_or(after.len()));
            (Some(auth.rsplit_once('@').map_or(auth, |(_, h)| h)), path)
        }
        None => (None, rest),
    };
    Url::parse(callback).is_some_and(|want| {
        want.scheme != "http"
            && want.scheme.eq_ignore_ascii_case(scheme)
            && want.authority.map_or(host.is_none(), |w| {
                host.is_some_and(|g| w.eq_ignore_ascii_case(g))
            })
            && want.path == path
    })
}

/// Whether `url` is at one of the app's declared Android callback endpoints,
/// which [`receive_callback`] consumes before navigation, a sign-in waiting
/// or not. It reads the endpoints declared at boot and runs no app code, so
/// a push arriving in front may ask it (LLP 1133.004 §9 P5).
pub fn is_callback<D: DataSource>(runner: &Runner<D>, url: &str) -> bool {
    runner
        .auth
        .callbacks
        .iter()
        .any(|callback| at_endpoint(url, callback))
}

/// Consume a declared Android callback endpoint before navigation, including
/// stale and cold callbacks. A matching sign-in takes a sign-in answer before
/// a logout with the same state. With no state, the oldest logout at this
/// endpoint is addressed, and a sign-in answer nobody. An addressed logout's
/// sign-in answer settles with 502.
pub fn receive_callback<D: DataSource>(runner: &mut Runner<D>, url: &str) -> bool {
    if !is_callback(runner, url) {
        return false;
    }
    // Read state even if another part of the response is malformed: `complete`
    // must reject that response rather than leave the matching sign-in waiting.
    let (before_fragment, fragment) = url.split_once('#').unwrap_or((url, ""));
    let query = before_fragment.split_once('?').map_or("", |(_, q)| q);
    let params = || query_pairs(query).chain(query_pairs(fragment));
    let states: Vec<_> = params()
        .filter_map(|(name, value)| (name == "state").then_some(value))
        .collect();
    let has_response = params().any(|(name, _)| sign_in_response(&name));
    let waiting: Vec<_> = runner
        .auth_mut()
        .live
        .iter()
        .filter(|live| at_endpoint(url, &live.session.callback))
        .map(|live| {
            (
                live.ticket,
                states.iter().any(|state| same(state, &live.session.state)),
                live.session.logout,
            )
        })
        .collect();
    let waiting: Vec<_> = waiting
        .into_iter()
        .filter(|(ticket, _, _)| runner.holds(*ticket))
        .collect();
    let selected = if states.is_empty() {
        // A state-less return is a logout's (Entra and Cognito send none): the
        // oldest logout at this endpoint takes it, whoever else waits. A
        // state-less sign-in answer is addressed to nobody (LLP 1069.006 D5a).
        (!has_response)
            .then(|| waiting.iter().find(|(_, _, logout)| *logout))
            .flatten()
            .map(|(ticket, _, _)| *ticket)
    } else {
        waiting
            .iter()
            .filter(|(_, matches_state, _)| *matches_state)
            .min_by_key(|(_, _, logout)| has_response && *logout)
            .map(|(ticket, _, _)| *ticket)
    };
    if let Some(ticket) = selected {
        complete(runner, ticket, Ok(url));
    }
    true
}

impl Sessions {
    fn find(&self, ticket: u64) -> Option<&Live> {
        self.live.iter().find(|l| l.ticket == ticket)
    }

    /// Whether an outcome waits for delivery on a ticket still `held`.
    pub fn has_settled_for(&self, held: impl Fn(u64) -> bool) -> bool {
        self.settled.iter().any(|(t, _)| held(*t))
    }

    /// The live session for `ticket`, as the agent's answer is checked.
    pub fn live(&self, ticket: u64) -> Option<&Session> {
        self.find(ticket).map(|l| &l.session)
    }
}

/// D1–D3 and D7 for one request, on every host: refuse what the grants or
/// the host can't admit (settled now), hold it under the agent, or hand the
/// host the session to open. `web_origin` is the page's origin on the web.
pub fn arm<D: DataSource>(
    runner: &mut Runner<D>,
    out: &RequestOut,
    agent: bool,
    browser: Browser,
    web_origin: Option<&str>,
) -> Arm {
    let fixture = fixture_origin();
    arm_with_fixture(runner, out, agent, browser, web_origin, fixture.as_deref())
}

/// [`arm`], with the agent drive's fixture supplied by a host that cannot
/// read process environment, such as the browser wasm host.
pub fn arm_with_fixture<D: DataSource>(
    runner: &mut Runner<D>,
    out: &RequestOut,
    agent: bool,
    browser: Browser,
    web_origin: Option<&str>,
    fixture: Option<&str>,
) -> Arm {
    let ticket = out.ticket;
    if out.request.reach.origin != crate::CallOrigin::App {
        let origin = out.request.reach.origin;
        runner.ticket_person_required(ticket);
        let message = match origin {
            crate::CallOrigin::Action => {
                "auth sessions are refused during a background action".to_owned()
            }
            _ => format!("person-required ({} origin)", origin.word()),
        };
        settle(runner, ticket, 403, &message);
        return Arm::Settled;
    }
    let body = String::from_utf8_lossy(&out.request.body).into_owned();
    let session = match Session::from_json(&body) {
        Ok(s) => s,
        Err(why) => {
            settle(runner, ticket, 502, &why);
            return Arm::Settled;
        }
    };
    let admitted = runner.data().grants().to_string();
    if let Err(why) = check_grants(
        runner.grants_link(),
        &session,
        &admitted,
        out.request.grants.as_deref(),
        web_origin,
    ) {
        settle(runner, ticket, 403, &why);
        return Arm::Settled;
    }
    // A loopback callback (LLP 1133.005 D9) other than the page's own: a
    // receiver listens for it, which a page cannot.
    let page = web_origin.map(|o| format!("{}{WEB_CALLBACK_PATH}", o.trim_end_matches('/')));
    let listened = loopback_callback(&session.callback).is_some()
        && page.as_deref() != Some(session.callback.as_str());
    if browser == Browser::Web && listened {
        settle(runner, ticket, 501, "a page cannot listen");
        return Arm::Settled;
    }
    // A request for the same target superseded its predecessor (the runner
    // forgot that ticket).
    let still: Vec<u64> = runner.auth_mut().live.iter().map(|l| l.ticket).collect();
    for t in still {
        if !runner.holds(t) {
            let auth = runner.auth_mut();
            auth.live.retain(|l| l.ticket != t);
            auth.opened.retain(|x| *x != t);
        }
    }
    let live = Live {
        ticket,
        target: out.target.clone(),
        session: session.clone(),
        listened,
    };
    // One sheet per window: another target's sheet or popup refuses this
    // one (D3). A loopback sign-in shows none, so several wait at once, each
    // on its own address; a second on one address fails as its bind would.
    let auth = runner.auth_mut();
    if live.address().is_some() && auth.live.iter().any(|l| l.address() == live.address()) {
        settle(runner, ticket, 502, "port in use");
        return Arm::Settled;
    }
    if !listened
        && auth
            .live
            .iter()
            .any(|l| !l.listened && l.target != out.target)
    {
        settle(runner, ticket, 409, "already open");
        return Arm::Settled;
    }
    runner.auth_mut().live.push(live);
    // Under the agent the hold comes first, on every host: a fixture sign-in
    // needs no browser, so a headless Linux drive can complete one (LLP 1146 D4).
    if agent {
        let fixture = declared_fixture(fixture.map(str::to_owned), agent);
        runner.hold_request(
            ticket,
            "auth",
            &out.target,
            &session.summary_with(fixture.as_deref()),
        );
        return Arm::Held;
    }
    let page = runner.delivery().web_callback.clone();
    if browser == Browser::Android
        && (Url::parse(&session.callback).is_some_and(|u| u.scheme == "http")
            || web_return(&session.callback, page.as_deref()))
    {
        settle(runner, ticket, 501, "Android auth does not support loopback or web popup callbacks; use a claimed https or custom-scheme callback");
        return Arm::Settled;
    }
    if browser == Browser::None {
        runner.auth_mut().live.retain(|l| l.ticket != ticket);
        settle(runner, ticket, 501, "no system browser on this host");
        return Arm::Settled;
    }
    runner.auth_mut().opened.push(ticket);
    runner.log(format!("auth {ticket}: opened"));
    Arm::Present(session)
}

/// A host that decides agent mode itself (the Apple session, as for
/// `share`) holds a session it was handed instead of opening it (D7).
pub fn hold_opened<D: DataSource>(runner: &mut Runner<D>, ticket: u64) {
    let auth = runner.auth_mut();
    let Some(at) = auth.opened.iter().position(|t| *t == ticket) else {
        return;
    };
    auth.opened.remove(at);
    let Some(live) = auth.find(ticket).cloned() else {
        return;
    };
    runner.hold_request(ticket, "auth", &live.target, &live.session.summary());
}

/// The outcome settled for `ticket`, taken for delivery (the web's path).
pub fn take_settled<D: DataSource>(runner: &mut Runner<D>, ticket: u64) -> Option<Outcome> {
    let auth = runner.auth_mut();
    let at = auth.settled.iter().position(|(t, _)| *t == ticket)?;
    Some(auth.settled.remove(at).1)
}

/// Any settled outcome still wanted, for a host that delivers through its
/// admission path (Apple, Linux); settled outcomes for forgotten tickets are
/// dropped.
pub fn take_any_settled<D: DataSource>(runner: &mut Runner<D>) -> Option<(u64, Outcome)> {
    let tickets: Vec<u64> = runner.auth_mut().settled.iter().map(|(t, _)| *t).collect();
    let held: Vec<u64> = tickets.into_iter().filter(|t| runner.holds(*t)).collect();
    let auth = runner.auth_mut();
    auth.settled.retain(|(t, _)| held.contains(t));
    (!auth.settled.is_empty()).then(|| auth.settled.remove(0))
}

/// Sessions a host opened whose tickets the runner no longer holds
/// (superseded, the resource gone, a reload): the host cancels each and
/// drops its late completion (D3). Asked after every commit.
pub fn forgotten<D: DataSource>(runner: &mut Runner<D>) -> Vec<u64> {
    let opened = std::mem::take(&mut runner.auth_mut().opened);
    let (keep, gone): (Vec<u64>, Vec<u64>) = opened.into_iter().partition(|t| runner.holds(*t));
    let auth = runner.auth_mut();
    auth.opened = keep;
    auth.live.retain(|l| !gone.contains(&l.ticket));
    for t in &gone {
        runner.log(format!("auth {t}: cancelled by supersession"));
    }
    gone
}

/// The agent's answer to an auth hold (D7): `type @t <callback URL>` is
/// checked as a host checks a completion, before the hold is spent, so a
/// wrong URL can be corrected; `tap @t cancel` is 499.
pub(crate) fn check_answer<D: DataSource>(
    runner: &mut Runner<D>,
    ticket: u64,
    url: &str,
) -> Result<(), String> {
    let live = runner
        .auth_mut()
        .find(ticket)
        .cloned()
        .ok_or_else(|| format!("not pending: @{ticket}"))?;
    live.accept(url)
}

#[cfg(test)]
#[path = "auth_web_return_tests.rs"]
mod web_return_tests;

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
