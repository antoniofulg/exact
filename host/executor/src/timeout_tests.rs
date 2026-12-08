//! A request's deadline (`Request::timeout_ms`, TypeScript's `exactTimeout`):
//! the executor cancels the exchange when it passes, replies `Timeout`, and
//! frees the ordered lane for what waits behind it.
use super::*;
use std::io::{Read, Write};

fn timed_out(outcome: &Outcome, ms: u32) -> bool {
    matches!(outcome, Outcome::Failed { kind: FailureKind::Timeout, message }
        if message == &format!("the request timed out after {ms} ms"))
}

#[test]
fn a_held_request_times_out_and_the_ordered_request_behind_it_runs() {
    let (core, fixture, woke) = setup();
    let started = Instant::now();
    core.run(
        job(1, Request::get("https://example.test/hold").timeout(100)),
        None,
    )
    .unwrap();
    core.run(job(2, Request::get("https://example.test/next")), None)
        .unwrap();
    let outcomes = collect(&core, &woke, 2);
    assert!(timed_out(&outcomes[0].1, 100), "{outcomes:?}");
    assert_eq!(outcomes[0].0, 1);
    assert!(matches!(&outcomes[1], (2, Outcome::Response(r)) if r.body == b"done"));
    // Well before the fixture's own minute-long hold gives up.
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(fixture.state.lock().unwrap().2.len(), 2);
}

#[test]
fn a_request_that_answers_in_time_is_unaffected_by_its_deadline() {
    let (core, _fixture, woke) = setup();
    core.run(
        job(1, Request::get("https://example.test/read").timeout(5_000)),
        None,
    )
    .unwrap();
    assert!(matches!(&collect(&core, &woke, 1)[0], (1, Outcome::Response(r)) if r.body == b"done"));
}

const REDIRECT_TIMEOUT_MS: u32 = 180;

struct SlowRedirects {
    started: Arc<std::sync::OnceLock<Instant>>,
}
impl Transport for SlowRedirects {
    fn open(
        &self,
        request: &ibex2::stdlib::fetch::Request,
        signal: &AbortSignal,
    ) -> Result<StreamingResponse, HostError> {
        let hop = request
            .url
            .rsplit('/')
            .next()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap();
        let timeout = Duration::from_millis(REDIRECT_TIMEOUT_MS.into());
        let left = timeout.saturating_sub(self.started.get_or_init(Instant::now).elapsed());
        // Each redirect spends half the remaining exchange budget; the final
        // response crosses it. Each planned hop fits a fresh deadline, so a
        // deadline restarted per hop would let the chain finish.
        let delay = if hop < 5 {
            left / 2
        } else {
            left + timeout / 2
        };
        let (cancel, cancelled) = channel();
        let _registration = signal.register(move || {
            let _ = cancel.send(());
        });
        let _ = cancelled.recv_timeout(delay);
        signal.check()?;
        let mut headers = Headers::default();
        if hop < 5 {
            headers.set_response("location", &format!("https://example.test/{}", hop + 1));
        }
        Ok(ibex2::stdlib::fetch::Response {
            status: if hop < 5 { 302 } else { 200 },
            status_text: "OK".into(),
            headers,
            body: b"done".to_vec(),
            url: request.url.clone(),
            redirected: hop > 0,
        }
        .into_stream(request.body_limit(), signal.clone()))
    }
}

#[test]
#[ignore = "async lane: waits on the wall clock (a 180 ms deadline across slow redirect hops, under 3 s); bun scripts/async.mjs runs it"]
fn the_executor_deadline_bounds_a_slow_redirect_chain_as_one_exchange() {
    let started = Arc::new(std::sync::OnceLock::new());
    let grants = "net.fetch https://example.test";
    let owners = (0..WORKERS)
        .map(|_| {
            Some(
                ibex2::host::Host::with_transport(Box::new(SlowRedirects {
                    started: started.clone(),
                }))
                .endow(ibex2::grant::GrantSet::parse(grants).unwrap()),
            )
        })
        .collect();
    let (wake, woke) = channel();
    let core = Core::with_owners(
        owners,
        grants,
        Box::new(move || {
            let _ = wake.send(());
        }),
    );
    let started = Instant::now();
    core.run(
        job(
            1,
            Request::get("https://example.test/0").timeout(REDIRECT_TIMEOUT_MS),
        ),
        None,
    )
    .unwrap();
    let outcomes = collect(&core, &woke, 1);
    assert!(
        timed_out(&outcomes[0].1, REDIRECT_TIMEOUT_MS),
        "{outcomes:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn a_deadline_out_of_range_or_on_work_that_is_not_http_is_refused() {
    // Refused at admission, before any path runs it (the host settles the
    // refusal on the runner's ticket), and nothing reaches the server.
    let (core, fixture, _woke) = setup();
    let mut zero = Request::get("https://example.test/read");
    zero.timeout_ms = Some(0);
    assert_eq!(
        core.run(job(1, zero), None),
        Err("a request timeout must be 1 to 3600000 ms".into())
    );
    let (over, _, _) = setup();
    assert_eq!(
        over.run(
            job(
                2,
                Request::get("https://example.test/read").timeout(exact_runner::MAX_TIMEOUT_MS + 1)
            ),
            None
        ),
        Err("a request timeout must be 1 to 3600000 ms".into())
    );
    let (streams, _, _) = setup();
    let mut stream = Request::get("https://example.test/events").timeout(10);
    stream.stream = true;
    assert_eq!(
        streams.run(job(3, stream), None),
        Err("a stream has no timeout".into())
    );
    // Storage a linked source's `Storage` hands on as asked, since a rule refuses it (exact-data-host).
    for (n, storage, why) in [
        (
            4,
            Request::storage(vec![]).timeout(10),
            "only HTTP takes a timeout",
        ),
        (
            5,
            Request::storage(vec![]).timeout(10).keepalive(),
            "only HTTP takes a timeout",
        ),
        (
            6,
            Request::storage(vec![]).keepalive(),
            "keepalive: only HTTP takes keepalive",
        ),
    ] {
        let (core, _, _) = setup();
        assert_eq!(core.run(job(n, storage), None), Err(why.into()));
    }
    assert!(fixture.state.lock().unwrap().2.is_empty());
    assert_eq!(
        Request::native(vec![]).timeout(10).timeout_refusal(),
        Some("only HTTP takes a timeout")
    );
    let mut stream = Request::get("https://example.test/events").timeout(10);
    stream.stream = true;
    assert_eq!(stream.timeout_refusal(), Some("a stream has no timeout"));
}

#[test]
fn keepalive_is_validated_and_accepted_as_noop_up_to_64_kib() {
    let (core, fixture, woke) = setup();
    let mut ok = Request::post_json("https://example.test/beacon", "");
    ok.body = vec![b'a'; exact_runner::MAX_KEEPALIVE_BYTES];
    core.run(job(1, ok.keepalive().timeout(5_000)), None)
        .unwrap();
    let outcomes = collect(&core, &woke, 1);
    assert!(matches!(&outcomes[0], (1, Outcome::Response(r)) if r.body == b"done"));
    assert_eq!(fixture.state.lock().unwrap().2.len(), 1);

    let (refused_over, f1, _) = setup();
    let mut over = Request::post_json("https://example.test/beacon", "");
    over.body = vec![b'a'; exact_runner::MAX_KEEPALIVE_BYTES + 1];
    assert_eq!(
        refused_over.run(job(2, over.keepalive()), None),
        Err("keepalive: request body exceeds 64 KiB".into())
    );
    let (refused_stream, f2, _) = setup();
    let exact_runner::Answer::Later(stream) =
        exact_runner::Answer::stream(Request::get("https://example.test/events").keepalive())
    else {
        unreachable!()
    };
    assert_eq!(
        refused_stream.run(job(3, stream), None),
        Err("keepalive: a stream cannot use keepalive".into())
    );
    let (refused_scheme, f3, _) = setup();
    assert_eq!(
        refused_scheme.run(
            job(4, Request::get("ftp://example.test/x").keepalive()),
            None
        ),
        Err("keepalive: only HTTP takes keepalive".into())
    );
    for f in [f1, f2, f3] {
        assert!(f.state.lock().unwrap().2.is_empty());
    }
}

/// The platform transport (URLSession on Apple) against servers that never
/// finish: one accepts and never answers, one sends its headers and then a
/// byte every 50 ms, which an idle timeout alone would never end. Each times
/// out on its deadline, and the trickling exchange is torn down.
#[test]
#[ignore = "async lane: a real socket under the platform transport (URLSession), timing-sensitive on a loaded machine; bun scripts/async.mjs runs it"]
fn the_platform_transport_cancels_a_silent_and_a_trickling_server_at_the_deadline() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (closed, closes) = channel::<&'static str>();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let closed = closed.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let which = if head.contains("/trickle") {
                    "trickle"
                } else {
                    "silent"
                };
                if which == "trickle" {
                    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 100000\r\n\r\n");
                    while stream.write_all(b"x").and_then(|()| stream.flush()).is_ok() {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                } else {
                    // Blocks until the client closes the connection.
                    stream
                        .set_read_timeout(Some(Duration::from_secs(60)))
                        .unwrap();
                    while matches!(stream.read(&mut buf), Ok(n) if n > 0) {}
                }
                let _ = closed.send(which);
            });
        }
    });
    let grants = format!("net.fetch http://127.0.0.1:{port}");
    let owners = (0..WORKERS)
        .map(|_| {
            Some(ibex2::host::Host::new().endow(ibex2::grant::GrantSet::parse(&grants).unwrap()))
        })
        .collect();
    let (wake, woke) = channel();
    let core = Core::with_owners(
        owners,
        &grants,
        Box::new(move || {
            let _ = wake.send(());
        }),
    );
    let started = Instant::now();
    core.run(
        job(
            1,
            Request::get(&format!("http://127.0.0.1:{port}/silent")).timeout(300),
        ),
        None,
    )
    .unwrap();
    core.run(
        job(
            2,
            Request::get(&format!("http://127.0.0.1:{port}/trickle")).timeout(400),
        ),
        None,
    )
    .unwrap();
    let outcomes = collect(&core, &woke, 2);
    assert!(timed_out(&outcomes[0].1, 300), "{outcomes:?}");
    assert!(timed_out(&outcomes[1].1, 400), "{outcomes:?}");
    // Ordered: 300 ms, then 400 ms more. The bounds only have to tell the
    // deadline from the servers, which hold for a minute: a heavily loaded
    // machine (load 200+) took over 5 s to see a cancelled socket close.
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(700) && elapsed < Duration::from_secs(30),
        "{elapsed:?}"
    );
    // The trickling exchange is torn down: its server's writes fail. The
    // silent one's socket is URLSession's to close when it likes (it has
    // been seen to keep one past 45 s after the cancel, unread), so only the
    // outcome above is asserted for it.
    let deadline = Instant::now() + Duration::from_secs(45);
    let mut seen = Vec::new();
    while !seen.contains(&"trickle") {
        let left = deadline.saturating_duration_since(Instant::now());
        seen.push(
            closes
                .recv_timeout(left)
                .expect("the trickling connection left open"),
        );
    }
}

#[test]
fn independent_deadlines_include_time_queued_behind_busy_workers() {
    let (core, fixture, woke) = setup();
    for ticket in 1..WORKERS as u64 {
        core.run(
            job(
                ticket,
                Request::get("https://example.test/hold").independent_http(1 << 20),
            ),
            None,
        )
        .unwrap();
    }
    fixture.wait_held(WORKERS - 1);
    let ticket = WORKERS as u64;
    core.run(
        job(
            ticket,
            Request::get("https://example.test/never-sent")
                .independent_http(1 << 20)
                .timeout(100),
        ),
        None,
    )
    .unwrap();
    let outcomes = collect(&core, &woke, 1);
    assert_eq!(outcomes[0].0, ticket);
    assert!(timed_out(&outcomes[0].1, 100), "{outcomes:?}");
    assert!(!fixture
        .state
        .lock()
        .unwrap()
        .2
        .iter()
        .any(|url| url.ends_with("/never-sent")));
    fixture.release();
    collect(&core, &woke, WORKERS - 1);
    until_settled(&core);
}

#[test]
fn response_fixture_deadlines_include_time_queued_behind_busy_workers() {
    let (core, fixture, woke) = setup();
    for ticket in 1..WORKERS as u64 {
        core.run(
            job(
                ticket,
                Request::get("https://example.test/hold").independent_http(1 << 20),
            ),
            None,
        )
        .unwrap();
    }
    fixture.wait_held(WORKERS - 1);
    let ticket = WORKERS as u64;
    core.run_owned(
        job(
            ticket,
            Request::get("https://example.test/never-sent")
                .independent_http(1 << 20)
                .timeout(100),
        ),
        Some(OwnedWork::HttpResponse(Arc::new(|| {
            panic!("expired fixture delivered")
        }))),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut outcomes = Vec::new();
    while Instant::now() < deadline {
        core.begin_pump();
        outcomes.extend(core.drain().into_iter().map(|(t, o, _)| (t, o)));
        if !outcomes.is_empty() {
            break;
        }
        let _ = woke.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    }
    fixture.release();
    assert_eq!(outcomes.len(), 1, "queued fixture did not expire");
    assert_eq!(outcomes[0].0, ticket);
    assert!(timed_out(&outcomes[0].1, 100), "{outcomes:?}");
    assert!(!fixture
        .state
        .lock()
        .unwrap()
        .2
        .iter()
        .any(|url| url.ends_with("/never-sent")));
    fixture.release();
    collect(&core, &woke, WORKERS - 1);
    until_settled(&core);
}
