//! The carrier callback (D2) and the web popup's returns, which no native carrier takes: Exact's page and the app's
//! configured one (`host.web.authCallback`, `Delivery::web_callback`).
use super::{carrier_callback, web_return};

#[test]
fn the_carrier_callback() {
    let grants = "auth.callback https://app.example/.exact/auth/callback\nauth.callback social.exact.bluesky:/oauth";
    assert_eq!(
        carrier_callback(grants, None, None).as_deref(),
        Some("social.exact.bluesky:/oauth")
    );
    assert_eq!(
        carrier_callback(grants, Some("http://127.0.0.1:9/"), None).as_deref(),
        Some("http://127.0.0.1:9/.exact/auth/callback")
    );
    for path in [
        "/.exact/auth/callback",
        "/%2Eexact/auth/callback",
        "/site/%2eexact/auth%2Fcallback",
    ] {
        let grants = format!("auth.callback https://app.example{path}");
        assert_eq!(carrier_callback(&grants, None, None), None, "{path}");
    }
    assert_eq!(carrier_callback("net.fetch https://x", None, None), None);
}

const PAGE: Option<&str> = Some("https://app.example/oauth/callback");

// A deployed web app grants its moved page too: a native build without a scheme took it as its carrier.
#[test]
fn a_native_carrier_never_takes_the_configured_web_page() {
    let moved = "auth.callback https://app.example/oauth/callback\nauth.callback https://app.example/native";
    assert_eq!(
        carrier_callback(moved, None, PAGE).as_deref(),
        Some("https://app.example/native")
    );
    assert_eq!(
        carrier_callback(
            "auth.callback https://app.example/oauth/callback",
            None,
            PAGE
        ),
        None
    );
    // The same path on another origin is that origin's native callback.
    let other = "auth.callback https://other.example/oauth/callback";
    assert_eq!(
        carrier_callback(other, None, PAGE).as_deref(),
        Some("https://other.example/oauth/callback")
    );
    assert!(web_return("https://APP.example/oauth/%63allback", PAGE));
    assert!(!web_return("https://app.example/oauth/callback", None));
}

// Raw authority and path let `:443` and dot segments past the native guard, where scripts/links.mjs's URL parse
// takes them as the page.
#[test]
fn the_web_page_is_matched_as_the_url_standard_reads_it() {
    for callback in [
        "https://app.example:443/oauth/callback",
        "https://app.example/x/../oauth/callback",
        "https://app.example/x/%2E%2e/oauth/./callback",
        "https://app.example/oauth/x/../callback",
    ] {
        assert!(web_return(callback, PAGE), "{callback}");
    }
    assert!(web_return(
        "https://app.example/x/../.exact/auth/callback",
        None
    ));
    let ported = Some("https://app.example:8443/oauth/callback");
    assert!(web_return(
        "https://app.example:8443/oauth/callback",
        ported
    ));
    assert!(!web_return("https://app.example/oauth/callback", ported));
    assert!(!web_return("https://app.example:8443/oauth/callback", PAGE));
    assert!(!web_return("https://app.example/oauth/callback/..", PAGE));
}
