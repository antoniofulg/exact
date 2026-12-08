use super::parts::decode;
use super::*;

const LINKED: crate::grants::GrantsLink = Some(&crate::grants::LINKED);

/// [`super::check_grants`] in an archive that links I/O.
fn check_grants(
    s: &Session,
    admitted: &str,
    scope: Option<&str>,
    web: Option<&str>,
) -> Result<(), String> {
    super::check_grants(LINKED, s, admitted, scope, web)
}

fn session(callback: &str) -> Session {
    Session {
            url: "https://bsky.social/oauth/authorize?client_id=https%3A%2F%2Fapp.example%2Fc.json&request_uri=urn%3Ax&id_token_hint=secret".into(),
            callback: callback.into(),
            state: "s1".into(),
            logout: false,
            prepared: None,
            ephemeral: false,
            message: None,
        }
}

#[test]
fn session_origins_use_effective_ports_and_wildcard_ports() {
    for (grant, url, expected) in [
        (
            "https://login.example:443",
            "https://login.example/authorize",
            true,
        ),
        (
            "https://login.example",
            "https://login.example:443/authorize",
            true,
        ),
        (
            "https://*.example.com:8443",
            "https://login.example.com:8443/authorize",
            true,
        ),
        (
            "https://*.example.com:8443",
            "https://login.example.com/authorize",
            false,
        ),
        (
            "https://*.example.com:8443",
            "https://example.com:8443/authorize",
            false,
        ),
        (
            "https://*.example.com:8443",
            "https://notexample.com:8443/authorize",
            false,
        ),
    ] {
        assert_eq!(
            origin_admits(LINKED, grant, &Url::parse(url).unwrap()),
            expected,
            "{grant}: {url}"
        );
    }
}

/// A held sign-in to the drive's declared fixture shows its URL whole,
/// for `authorize`; any other keeps D7's redaction, a loopback one
/// included, and only a loopback origin under the agent is a fixture
/// (LLP 1146 D4).
#[test]
fn a_declared_fixture_s_sign_in_shows_its_url_whole_and_no_other_does() {
    let at = |url: &str| Session {
        url: url.into(),
        callback: "app.test:/cb".into(),
        state: "s".into(),
        logout: false,
        prepared: None,
        ephemeral: false,
        message: None,
    };
    let fixture = "http://127.0.0.1:4400";
    let own = at("http://127.0.0.1:4400/p/spec/authorize?client_id=c&code_challenge=x");
    assert!(
        own.summary_with(Some(fixture)).contains(
            r#""url":"http://127.0.0.1:4400/p/spec/authorize?client_id=c&code_challenge=x""#
        ),
        "{}",
        own.summary_with(Some(fixture))
    );
    let other = at("http://127.0.0.1:4401/authorize?client_id=c&code_challenge=x");
    assert!(!other.summary_with(Some(fixture)).contains("\"url\""));
    assert!(!own.summary_with(None).contains("\"url\""));
    assert_eq!(
        declared_fixture(Some(fixture.into()), true).as_deref(),
        Some(fixture)
    );
    assert_eq!(declared_fixture(Some(fixture.into()), false), None);
    assert_eq!(
        declared_fixture(Some("https://login.example".into()), true),
        None
    );
    assert_eq!(declared_fixture(None, true), None);
}

#[test]
fn an_auth_session_grant_is_an_origin() {
    for good in [
        "auth.session https://login.example",
        "auth.session http://127.0.0.1:4400/",
        "auth.session https://*.okta.com",
    ] {
        assert_eq!(
            session_grant_refusal(&format!("net.fetch https://a.test\n{good}")),
            None,
            "{good}"
        );
    }
    assert_eq!(
            session_grant_refusal("auth.session http://127.0.0.1:4540/p/salesforce").as_deref(),
            Some("grants: `auth.session http://127.0.0.1:4540/p/salesforce` is not an origin. An auth.session grant names a scheme, host and port, and admits every sign-in page there; write `auth.session http://127.0.0.1:4540`")
        );
    let refusal = session_grant_refusal("auth.session login.example").unwrap();
    assert!(
        refusal.ends_with("admits every sign-in page there"),
        "{refusal}"
    );
    // A bare grant names no origin, and another word is not this grant.
    let bare = session_grant_refusal(
        "net.fetch https://a.test
  auth.session  ",
    )
    .unwrap();
    assert!(
        bare.starts_with("grants: `auth.session` names no origin"),
        "{bare}"
    );
    assert_eq!(
        session_grant_refusal("auth.sessions https://x.test/a"),
        None
    );
}

#[test]
fn a_callback_matches_scheme_host_path_and_one_state() {
    let s = session("social.exact.bluesky:/oauth");
    assert!(accept(&s, "social.exact.bluesky:/oauth?code=c&state=s1&iss=x").is_ok());
    for (bad, why) in [
        ("social.exact.bluesky:/other?state=s1", "path"),
        ("social.exact.other:/oauth?state=s1", "scheme"),
        ("social.exact.bluesky:/oauth?code=c", "no state"),
        ("social.exact.bluesky:/oauth?state=s2", "not the request's"),
        (
            "social.exact.bluesky:/oauth?state=s1&state=s1",
            "more than once",
        ),
        ("social.exact.bluesky://evil/oauth?state=s1", "host"),
    ] {
        let e = accept(&s, bad).unwrap_err();
        assert!(e.contains(why), "{bad}: {e}");
        assert!(!e.contains("code="), "never the URL");
    }
    let https = session("https://app.example/.exact/auth/callback");
    assert!(accept(&https, "https://APP.example/.exact/auth/callback?state=s1").is_ok());
    assert!(accept(
        &https,
        "https://u@app.example/.exact/auth/callback?state=s1"
    )
    .is_err());
    assert!(accept(
        &https,
        "https://app.example:444/.exact/auth/callback?state=s1"
    )
    .is_err());
    assert!(accept(&https, "http://app.example/.exact/auth/callback?state=s1").is_err());
    assert!(accept(&https, "https://app.example/.exact/auth/callback/?state=s1").is_err());
}

#[test]
fn a_fragment_callback_requires_one_exact_state() {
    for endpoint in ["social.exact.bluesky:/oauth", "https://app.example/cb"] {
        let mut s = session(endpoint);
        s.state = "s +😀".into();
        assert!(accept(
            &s,
            &format!("{endpoint}?tracking=1#state=s+%2B%F0%9F%98%80&id_token=token&code=hybrid")
        )
        .is_ok());
        for suffix in [
            "#id_token=token",
            "#state=wrong",
            "?state=wrong#state=s+%2B%F0%9F%98%80",
            "?state=s+%2B%F0%9F%98%80#state=wrong",
            "#state=s+%2B%F0%9F%98%80&state=wrong",
        ] {
            assert!(
                accept(&s, &format!("{endpoint}{suffix}")).is_err(),
                "{suffix}"
            );
        }
        s.logout = true;
        for suffix in ["#error=denied", "#code=one", "#state=wrong"] {
            assert!(
                accept(&s, &format!("{endpoint}{suffix}")).is_err(),
                "{suffix}"
            );
        }
    }
}

#[test]
fn a_logout_return_has_no_code_or_error_and_may_omit_state() {
    let mut s = session("social.exact.bluesky:/oauth");
    s.logout = true;
    assert!(Session::from_json(&s.to_json()).unwrap().logout);
    for good in [
        "social.exact.bluesky:/oauth",
        "social.exact.bluesky:/oauth?state=s1",
    ] {
        assert!(accept(&s, good).is_ok(), "{good}");
    }
    for bad in [
        "social.exact.bluesky:/oauth?code=c",
        "social.exact.bluesky:/oauth?error=e",
        "social.exact.bluesky:/oauth#id_token=t&state=s1",
        "social.exact.bluesky:/oauth#access_token=t&state=s1",
        "social.exact.bluesky:/oauth#id_token=t",
        "social.exact.bluesky:/oauth?state=wrong",
        "social.exact.bluesky:/oauth?state=s1&state=s1",
    ] {
        assert!(accept(&s, bad).is_err(), "{bad}");
    }
}

#[test]
fn a_session_carries_its_prepared_browser_context() {
    let mut given = session("https://app.example/.exact/auth/callback");
    given.prepared = Some("reserved-window".into());
    assert_eq!(Session::from_json(&given.to_json()).unwrap(), given);
}

/// A loopback receiver's callback is an authorization response: one
/// non-empty `code` or one non-empty `error`, never both.
#[test]
fn a_loopback_callback_carries_exactly_one_code_or_error() {
    let cb = "http://127.0.0.1:4332/cb";
    for good in [
        "?code=c&state=s1",
        "?state=s1&error=access_denied&iss=x",
        "?code=c&state=s1#x",
    ] {
        assert!(one_code_or_error(&format!("{cb}{good}")).is_ok(), "{good}");
    }
    for bad in [
        "?state=s1",
        "?code=&state=s1",
        "?code=a&code=b&state=s1",
        "?code=c&error=e&state=s1",
        "?error=&state=s1",
        // A fragment is not the query; the receiver drops it too.
        "?state=s1&#&code=c",
    ] {
        let e = one_code_or_error(&format!("{cb}{bad}")).unwrap_err();
        assert!(e.contains("exactly one code or error"), "{bad}: {e}");
    }
}

#[test]
fn grants_admit_the_session_origin_and_the_exact_callback() {
    let grants = "net.fetch https://bsky.social\nauth.session https://bsky.social\nauth.callback social.exact.bluesky:/oauth\nauth.callback https://app.example/.exact/auth/callback";
    let s = session("social.exact.bluesky:/oauth");
    assert!(check_grants(&s, grants, None, None).is_ok());
    let mut other = s.clone();
    other.url = "https://evil.example/authorize".into();
    assert!(check_grants(&other, grants, None, None)
        .unwrap_err()
        .contains("auth.session https://evil.example"));
    // Without I/O no origin is admitted, as under grants that name none.
    assert!(super::check_grants(None, &s, grants, None, None)
        .unwrap_err()
        .contains("outside the app's grants (auth.session https://bsky.social)"));
    let wild = "auth.session https://*.host.bsky.network\nauth.callback x.y:/cb";
    let mut pds = session("x.y:/cb");
    pds.url = "https://morel.us-east.host.bsky.network/oauth/authorize".into();
    assert!(check_grants(&pds, wild, None, None).is_ok());
    let mut unknown = s.clone();
    unknown.callback = "social.exact.bluesky:/other".into();
    assert!(check_grants(&unknown, grants, None, None).is_err());
    // A narrowed source is checked against its own lines.
    assert!(check_grants(&s, grants, Some("auth.session https://bsky.social"), None).is_err());
    // The web: the page's own callback, granted, or implicit on loopback.
    let web = session("https://app.example/.exact/auth/callback");
    assert!(check_grants(&web, grants, None, Some("https://app.example")).is_ok());
    let dev = session("http://127.0.0.1:4173/.exact/auth/callback");
    assert!(check_grants(&dev, grants, None, Some("http://127.0.0.1:4173")).is_ok());
    let far = session("https://other.example/.exact/auth/callback");
    assert!(check_grants(&far, grants, None, Some("https://other.example")).is_err());
}

#[test]
fn a_loopback_callback_is_granted_at_any_port_on_its_ip_literal() {
    let grants =
        "auth.session https://auth.openai.com\nauth.callback http://127.0.0.1/auth/callback";
    let mut s = session("http://127.0.0.1:1455/auth/callback");
    s.url = "https://auth.openai.com/oauth/authorize?state=s1".into();
    assert!(check_grants(&s, grants, None, None).is_ok());
    assert_eq!(
        loopback_callback(&s.callback),
        Some(("127.0.0.1", 1455, "/auth/callback".into()))
    );
    s.callback = "http://127.0.0.1:2/auth/callback".into();
    assert!(check_grants(&s, grants, None, None).is_ok(), "any port");
    for bad in [
        "http://127.0.0.1:1455/auth/other",
        "http://[::1]:1455/auth/callback",
        "http://localhost:1455/auth/callback",
        "http://127.0.0.1/auth/callback",
        "http://127.0.0.1:0/auth/callback",
        "http://127.0.0.1:80/auth/callback",
        "http://127.0.0.1:01455/auth/callback",
        "http://127.0.0.1:+1455/auth/callback",
        "http://127.0.0.1:1455/auth/callback?x=1",
    ] {
        s.callback = bad.into();
        assert!(check_grants(&s, grants, None, None).is_err(), "{bad}");
    }
    s.callback = "http://localhost:1455/auth/callback".into();
    assert!(check_grants(&s, grants, None, None)
        .unwrap_err()
        .contains("RFC 8252"));
    let s = session("http://127.0.0.1:1455/auth/callback");
    assert!(accept(&s, "http://127.0.0.1:1455/auth/callback?code=c&state=s1").is_ok());
    assert!(accept(&s, "http://127.0.0.1:1456/auth/callback?state=s1").is_err());
    // The receiver's rule: a name is decoded too, a trailing escape
    // decodes, a signed one does not.
    let mut t = session("http://127.0.0.1:1455/auth/callback");
    t.state = "s A".into();
    assert!(accept(&t, "http://127.0.0.1:1455/auth/callback?st%61te=s+%41").is_ok());
    assert_eq!(decode("%+4"), "% 4");
    assert_eq!(
        carrier_callback("auth.callback http://127.0.0.1/cb", None, None),
        None
    );
}

#[test]
fn the_summary() {
    let summary = session("social.exact.bluesky:/oauth").summary();
    assert!(summary.starts_with(r#"{"origin":"https://bsky.social","path":"/oauth/authorize","params":["client_id","request_uri","id_token_hint"],"client_id":"https://app.example/c.json","request_uri":"urn:x""#), "{summary}");
    assert!(
        !summary.contains("secret"),
        "never another parameter's value"
    );
    // A loopback URL is redacted unless the drive declared it its fixture.
    let mut local = session("a.b:/c");
    local.url = "http://127.0.0.1:4400/authorize?client_id=c&code_challenge=x".into();
    assert!(!local.summary().contains(r#""url""#), "{}", local.summary());
    assert!(!summary.contains(r#""url""#));
    let body = session("a.b:/c").to_json();
    assert_eq!(Session::from_json(&body).unwrap(), session("a.b:/c"));
    assert!(Session::from_json(r#"{"url":"https://x/","callback":"a.b:/c","state":""}"#).is_err());
    assert!(Session::from_json(r#"{"url":"ftp://x/","callback":"a.b:/c","state":"s"}"#).is_err());
    assert!(Session::from_json(r#"{"url":"https://x/","callback":"a.b://c","state":"s"}"#).is_ok());
    assert!(Session::from_json(r#"{"url":"https://x/","callback":"a.b:c","state":"s"}"#).is_err());
}

/// A loopback callback's page says the app's sentence when it gives one
/// (LLP 1133.005 D9): one line of plain text.
#[test]
fn a_session_carries_the_callback_page_s_message() {
    let mut given = session("http://127.0.0.1:1455/auth/callback");
    given.message = Some("Your sign-in response has been received. You can close this tab.".into());
    assert_eq!(Session::from_json(&given.to_json()).unwrap(), given);
    for bad in ["", "two\nlines", &"x".repeat(MESSAGE_CHARS + 1)] {
        let mut body = given.clone();
        body.message = Some(bad.into());
        assert!(Session::from_json(&body.to_json()).is_err(), "{bad:?}");
    }
}

#[test]
fn authorization_userinfo_is_refused_without_disclosure() {
    let body = r#"{"url":"https://user:review-secret@login.example.com/authorize?code=hidden","callback":"a.b:/cb","state":"s"}"#;
    let error = Session::from_json(body).unwrap_err();
    assert!(error.contains("userinfo"), "{error}");
    assert!(!error.contains("review-secret"), "{error}");
    let body = r#"{"url":"https://login.example.com/authorize","callback":"https://user:review-secret@app.example/cb","state":"s"}"#;
    let error = Session::from_json(body).unwrap_err();
    assert!(error.contains("userinfo"), "{error}");
    assert!(!error.contains("review-secret"), "{error}");
    let mut direct = session("a.b:/cb");
    direct.url = "https://user:review-secret@login.example.com/authorize".into();
    let summary = direct.summary();
    assert!(summary.contains("https://login.example.com"), "{summary}");
    assert!(!summary.contains("review-secret"), "{summary}");
    let error =
        check_grants(&direct, "auth.session https://*.example.com", None, None).unwrap_err();
    assert!(
        error.contains("userinfo") && !error.contains("review-secret"),
        "{error}"
    );
    direct.url = "https://login.example.com/authorize".into();
    direct.callback = "https://user:review-secret@app.example/cb".into();
    assert!(!direct.summary().contains("review-secret"));
    let error = check_grants(
        &direct,
        "auth.session https://login.example.com",
        None,
        None,
    )
    .unwrap_err();
    assert!(
        error.contains("userinfo") && !error.contains("review-secret"),
        "{error}"
    );
}

#[test]
fn backslashed_https_urls_never_reach_a_grant_refusal() {
    for callback in [
        r"https:\/user:review-secret@app.example/cb",
        r"https://\/user:review-secret@app.example/cb",
        "https://app.example/c\tb@user:review-secret",
    ] {
        let body = format!(
            r#"{{"url":"https://login.example.com/authorize","callback":{callback:?},"state":"s"}}"#
        );
        let error = Session::from_json(&body).unwrap_err();
        assert!(!error.contains("review-secret"), "{error}");
        let mut direct = session(callback);
        direct.url = "https://login.example.com/authorize".into();
        let error = check_grants(
            &direct,
            "auth.session https://login.example.com",
            None,
            None,
        )
        .unwrap_err();
        assert!(!error.contains("review-secret"), "{error}");
    }
}

#[test]
fn single_slash_https_callback_never_reaches_a_grant_refusal() {
    let body = r#"{"url":"https://login.example.com/authorize","callback":"https:/user:review-secret@app.example/cb","state":"s"}"#;
    let error = Session::from_json(body).unwrap_err();
    assert!(!error.contains("review-secret"), "{error}");
    let mut direct = session("https:/user:review-secret@app.example/cb");
    direct.url = "https://login.example.com/authorize".into();
    assert!(!direct.summary().contains("review-secret"));
    let error = check_grants(
        &direct,
        "auth.session https://login.example.com",
        None,
        None,
    )
    .unwrap_err();
    assert!(!error.contains("review-secret"), "{error}");
}
