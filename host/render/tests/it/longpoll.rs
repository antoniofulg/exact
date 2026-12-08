//! A long poll on work that is no HTTP request, through the renderer (LLP 1016.000 D8): refused before its
//! work runs, a refusal of what was asked (its placeholder kept), not a busy render. A request refused by a rule
//! every host applies reaches `parse`.
use super::SITE;
use exact_plan::Value;
use exact_render::{render, Settled};
use exact_runner::{Answer, DataError, DataSource, FailureKind, Outcome, Request, Store};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// The host work these tests hand out (LLP 1047.001 D12).
struct TestWork;
impl exact_runner::HostWork for TestWork {}

static RAN: AtomicUsize = AtomicUsize::new(0);

struct PollsOtherWork;
impl DataSource for PollsOtherWork {
    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }
    fn answer(&mut self, _: &mut Store, _: &str, _: &[Value]) -> Result<Answer, DataError> {
        Ok(Answer::Later(
            Request::continuation::<TestWork>(1).long_poll("since", "seq"),
        ))
    }
    fn continuation(&mut self, _: u64) -> Option<Box<dyn FnOnce() -> Outcome + Send>> {
        Some(Box::new(|| {
            RAN.fetch_add(1, Ordering::SeqCst);
            Outcome::Storage(vec![])
        }))
    }
}

#[test]
fn a_long_poll_on_other_work_is_refused_before_its_work_runs() {
    let plan = contract::compile(
        "component App\n  resource polled = polled() as shape number\n  view\n    text \"x\"\n",
    )
    .unwrap();
    let rendered = render(
        &plan,
        || PollsOtherWork,
        Default::default(),
        "/",
        &SITE,
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(RAN.load(Ordering::SeqCst), 0, "its work never ran");
    // Refused by the environment, as a surface is: the render completes, its placeholder kept.
    assert_eq!(
        rendered.settled,
        Settled::Complete,
        "a refusal, not busy nor its deadline"
    );
}

/// A keepalive POST over Fetch's 64 KiB, or a deadline out of range (LLP 1016 D4), is refused by a rule every host
/// applies: `parse` takes the refusal, as it does on a host, and the render shows what it made of it. So is device
/// work the rule refuses before the environment could.
struct RefusedByRule;
impl DataSource for RefusedByRule {
    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }
    fn answer(&mut self, _: &mut Store, source: &str, _: &[Value]) -> Result<Answer, DataError> {
        Ok(Answer::Later(match source {
            "sent" => {
                let mut beacon = Request::post_json("https://beacon.invalid/batch", "");
                beacon.body = vec![b'a'; exact_runner::MAX_KEEPALIVE_BYTES + 1];
                beacon.keepalive()
            }
            "stored" => Request::storage(vec![]).keepalive(),
            "captured" => Request::capture_surface("ink").timeout(5_000),
            _ => Request::get("https://beacon.invalid/slow").timeout(0),
        }))
    }
    fn parse(
        &mut self,
        _: &mut Store,
        _: &str,
        _: &[Value],
        outcome: Outcome,
    ) -> Result<Answer, DataError> {
        Ok(Answer::Now(Value::str(&match outcome {
            Outcome::Failed {
                kind: FailureKind::Refused,
                message,
            } => format!("refused: {message}"),
            other => format!("{other:?}"),
        })))
    }
}

#[test]
fn a_request_refused_by_rule_reaches_parse() {
    let plan = contract::compile(
        "component App\n  resource sent = sent() as shape string else empty()\n  resource timed = timed() as shape string else empty()\n  resource stored = stored() as shape string else empty()\n  resource captured = captured() as shape string else empty()\n  view\n    column\n      text sent\n      text timed\n      text stored\n      text captured\n",
    )
    .unwrap();
    let rendered = render(
        &plan,
        || RefusedByRule,
        Default::default(),
        "/",
        &SITE,
        Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(
        rendered.settled,
        Settled::Complete,
        "not busy nor its deadline"
    );
    let root = &rendered.document.root;
    assert!(
        root.contains(">refused: keepalive: request body exceeds 64 KiB<"),
        "{root}"
    );
    assert!(
        root.contains(">refused: a request timeout must be 1 to 3600000 ms<"),
        "{root}"
    );
    assert!(
        root.contains(">refused: keepalive: only HTTP takes keepalive<"),
        "{root}"
    );
    assert!(
        root.contains(">refused: only HTTP takes a timeout<"),
        "{root}"
    );
}

/// A `pages=` source's request refused by a rule every host applies reaches its `parse`, which may list pages all the
/// same, and the ordered request it asks next is admitted (LLP 1048.000 D2, LLP 1016 D4).
#[test]
fn a_pages_source_takes_a_refusal_by_rule() {
    struct Listed;
    impl DataSource for Listed {
        fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(source.into()))
        }
        fn answer(&mut self, _: &mut Store, _: &str, _: &[Value]) -> Result<Answer, DataError> {
            let mut beacon = Request::post_json("https://beacon.invalid/batch", "");
            beacon.body = vec![b'a'; exact_runner::MAX_KEEPALIVE_BYTES + 1];
            Ok(Answer::Later(beacon.keepalive()))
        }
        fn continuation(&mut self, _: u64) -> Option<Box<dyn FnOnce() -> Outcome + Send>> {
            Some(Box::new(|| Outcome::Storage(b"fallback".to_vec())))
        }
        fn parse(
            &mut self,
            _: &mut Store,
            _: &str,
            _: &[Value],
            outcome: Outcome,
        ) -> Result<Answer, DataError> {
            Ok(match outcome {
                Outcome::Failed {
                    kind: FailureKind::Refused,
                    message,
                } => {
                    assert_eq!(message, "keepalive: request body exceeds 64 KiB");
                    Answer::Later(Request::continuation::<TestWork>(9))
                }
                Outcome::Storage(page) => Answer::Now(Value::list(vec![Value::str(
                    &String::from_utf8(page).unwrap(),
                )])),
                other => panic!("{other:?}"),
            })
        }
    }
    let plan = contract::compile(
        "routes nav\n  tab home \"/\" render=build\n    post \"/post/:post\" render=build pages=posts()\ncomponent A\n  view\n    text \"a\"\n",
    )
    .unwrap();
    let row = plan
        .routes
        .iter()
        .find(|r| plan.str(r.name) == "post")
        .unwrap();
    let listed = exact_render::pages(&plan, Listed, row, Duration::from_secs(5));
    assert_eq!(listed.unwrap().locations, ["/post/fallback"]);
}
