use super::*;

#[test]
fn canonical_origin_prefixes_match_mixed_case_and_default_port_requests() {
    let f = Faults::default();
    f.arm("https://api.example.com/api/", None).unwrap();
    assert!(f.take("https://Api.Example.com:443/api/items"));
    assert!(f.take("HTTPS://API.EXAMPLE.COM:443/api/items"));
    assert!(f.take("https://api.example.com/api/items"));
    assert!(!f.take("https://Api.Example.com:8443/api/items"));
    assert!(!f.take("https://Api.Example.com:443/Api/items"));
    assert!(!f.take("https://Api.Example.com.evil:443/api/items"));
    assert!(!f.take("http://Api.Example.com:80/api/items"));

    let bare = Faults::default();
    bare.arm("https://api.example.com", None).unwrap();
    assert!(bare.take("https://Api.Example.com:443/api/items"));
    assert!(!bare.take("https://Api.Example.com:8443/api/items"));
    assert!(!bare.take("https://Api.Example.com.evil/api/items"));

    let ipv6 = Faults::default();
    ipv6.arm("http://[::1]/api/", None).unwrap();
    assert!(ipv6.take("http://[::1]:80/api/items"));
    assert!(ipv6.take("http://[0:0:0:0:0:0:0:1]:80/api/items"));
    assert!(ipv6.take("http://[0:0:0:0:0:0:0:1]/api/items"));
    assert!(!ipv6.take("http://[0:0:0:0:0:0:0:1]:80/Api/items"));
    assert!(!ipv6.take("http://[::1]:8080/api/items"));

    let ipv6_port = Faults::default();
    ipv6_port.arm("http://[::1]:9/api/", None).unwrap();
    assert!(ipv6_port.take("http://[0:0:0:0:0:0:0:1]:9/api/items"));
    assert!(!ipv6_port.take("http://[0:0:0:0:0:0:0:1]:9/Api/items"));
    assert!(!ipv6_port.take("http://[0:0:0:0:0:0:0:1]:10/api/items"));

    let ipv6_expanded_prefix = Faults::default();
    ipv6_expanded_prefix
        .arm("http://[0:0:0:0:0:0:0:1]:9/api/", None)
        .unwrap();
    assert!(ipv6_expanded_prefix.take("http://[::1]:9/api/items"));

    // Trailing colon keeps raw prefix semantics without matching port 80;
    // mixed-case partial-origin prefixes do not match canonical URLs.
    let raw_partial = Faults::default();
    raw_partial.arm("http://127.0.0.1:", None).unwrap();
    assert!(raw_partial.take("http://127.0.0.1:8080/api"));
    assert!(!raw_partial.take("http://127.0.0.1/api"));
    for (prefix, url) in [
        ("https://Api.Example", "https://api.example.com/v1"),
        ("HTTP://localhost:30", "http://localhost:3000/api"),
        (
            "https://Shop.Example.com:84",
            "https://shop.example.com:8443/v1",
        ),
    ] {
        let partial = Faults::default();
        partial.arm(prefix, None).unwrap();
        assert!(!partial.take(url), "{prefix} should not match {url}");
    }

    // Explicit default port `:443` and expanded IPv6 must not outrank a longer path prefix.
    let prio = Faults::default();
    prio.answer(
        "https://Api.Example.com:443/a",
        &serde_json::json!({"status":200,"headers":{},"body":"short"}),
    )
    .unwrap();
    prio.answer(
        "https://api.example.com/api/",
        &serde_json::json!({"status":200,"headers":{},"body":"specific"}),
    )
    .unwrap();
    let hit = prio
        .take_method("https://Api.Example.com:443/api/items", "GET", true)
        .unwrap()
        .unwrap();
    assert_eq!(hit.body, b"specific");
    prio.answer(
        "http://[0:0:0:0:0:0:0:1]:9/a",
        &serde_json::json!({"status":200,"headers":{},"body":"v6-short"}),
    )
    .unwrap();
    prio.answer(
        "http://[::1]:9/api/",
        &serde_json::json!({"status":200,"headers":{},"body":"v6-specific"}),
    )
    .unwrap();
    let v6_hit = prio
        .take_method("http://[0:0:0:0:0:0:0:1]:9/api/items", "GET", true)
        .unwrap()
        .unwrap();
    assert_eq!(v6_hit.body, b"v6-specific");

    // A declared Contract source with mixed-case host and default port matches a normalized
    // fault prefix, and holding + releasing the same normalized prefix parks and releases it.
    for (source_url, hold_prefix, release_prefix) in [
        (
            "https://Api.Example.com:443/api/items",
            "https://api.example.com/api/",
            "https://Api.Example.com:443/api/",
        ),
        (
            "http://[0:0:0:0:0:0:0:1]:9/api/items",
            "http://[::1]:9/api/",
            "http://[0:0:0:0:0:0:0:1]:9/api/",
        ),
    ] {
        let plan = contract::compile(&format!(
            "shape Item\n  title: string\nsource items() as shape Item\n  url \"{source_url}\"\ncomponent App\n  resource it = items() as shape Item\n  view\n    text `${{it.title}}`\n"
        ))
        .unwrap();
        let mut runner = Runner::boot(
            plan,
            (),
            exact_kernel::Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap();
        let initial = runner.take_requests();
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].request.url, source_url);
        runner.faults().hold_method(hold_prefix, None).unwrap();
        assert!(
            matches!(runner.fault_dispatch(&initial[0]), Some(Dispatch::Held)),
            "{source_url} should be parked"
        );
        let before: serde_json::Value = serde_json::from_str(&runner.faults_json()).unwrap();
        assert_eq!(before[0]["armed"], true);
        assert_eq!(before[0]["parked"], 1);
        runner.release_held_fetches(release_prefix, None).unwrap();
        let after: serde_json::Value = serde_json::from_str(&runner.faults_json()).unwrap();
        assert_eq!(after[0]["armed"], false);
        assert_eq!(after[0]["parked"], 0);
        let released = runner.take_requests();
        assert_eq!(released.len(), 1);
        assert_eq!(released[0].request.url, source_url);
        assert!(runner.release_held_fetches(hold_prefix, None).is_err());
        runner.faults().arm(hold_prefix, None).unwrap();
        assert!(runner.fault_dispatch(&released[0]).is_some());
    }
}

#[test]
fn equivalent_canonical_prefixes_tie_break_consistently_with_web() {
    let forward = Faults::default();
    forward
        .answer(
            "https://api.example:443/a",
            &serde_json::json!({"status":201,"headers":{},"body":"first"}),
        )
        .unwrap();
    forward
        .answer(
            "https://api.example/a",
            &serde_json::json!({"status":202,"headers":{},"body":"second"}),
        )
        .unwrap();
    let hit = forward
        .take_method("https://api.example/a", "GET", true)
        .unwrap()
        .unwrap();
    assert_eq!(hit.status, 202);
    assert_eq!(hit.body, b"second");

    let reverse = Faults::default();
    reverse
        .answer(
            "https://api.example/a",
            &serde_json::json!({"status":202,"headers":{},"body":"first"}),
        )
        .unwrap();
    reverse
        .answer(
            "https://api.example:443/a",
            &serde_json::json!({"status":201,"headers":{},"body":"second"}),
        )
        .unwrap();
    let rev_hit = reverse
        .take_method("https://api.example/a", "GET", true)
        .unwrap()
        .unwrap();
    assert_eq!(rev_hit.status, 201);

    // Method-scoped beats unscoped at equal canonical length regardless of arming order;
    // two method-scoped equivalents also pick the last armed.
    let method = Faults::default();
    method
        .answer_method(
            "https://api.example:443/a",
            Some("GET"),
            &serde_json::json!({"status":201,"headers":{},"body":"scoped-first"}),
        )
        .unwrap();
    method
        .answer(
            "https://api.example/a",
            &serde_json::json!({"status":202,"headers":{},"body":"any"}),
        )
        .unwrap();
    assert_eq!(
        method
            .take_method("https://api.example/a", "GET", true)
            .unwrap()
            .unwrap()
            .status,
        201
    );
    method
        .answer_method(
            "https://api.example/a",
            Some("GET"),
            &serde_json::json!({"status":203,"headers":{},"body":"scoped-second"}),
        )
        .unwrap();
    assert_eq!(
        method
            .take_method("https://api.example/a", "GET", true)
            .unwrap()
            .unwrap()
            .status,
        203
    );

    // Relative path prefixes never match absolute URLs (matching web-js `dropStreams`).
    assert!(!url_starts_with_prefix(
        "https://app.example/events",
        "/events"
    ));
}

#[test]
fn raw_ipv4_prefixes_rank_by_their_literal_length() {
    let faults = Faults::default();
    let ip = "http://127.0.0.1";
    faults
        .answer(
            ip,
            &serde_json::json!({"status":201,"headers":{},"body":""}),
        )
        .unwrap();
    faults
        .answer(
            "http://127.0",
            &serde_json::json!({"status":202,"headers":{},"body":""}),
        )
        .unwrap();
    for (url, status) in [
        ("http://127.0.0.1/items", 201),
        ("http://127.0.0.2/items", 202),
    ] {
        assert_eq!(
            faults
                .take_method(url, "GET", true)
                .unwrap()
                .unwrap()
                .status,
            status
        );
    }
}

#[test]
fn pass_fetch_disarms_an_equivalent_prefix_and_rearming_replaces_it() {
    let faults = Faults::default();
    let canonical = "https://api.example/recipes";
    let equivalent = "https://Api.Example:443/recipes";
    faults.arm(canonical, Some(1)).unwrap();
    assert!(faults.take(canonical));
    faults.arm(equivalent, None).unwrap();
    assert_eq!(faults.table().len(), 1);
    assert_eq!(faults.table()[0].failure_hits, 1);
    assert!(faults.pass(canonical));
    assert!(!faults.take(canonical));
}
