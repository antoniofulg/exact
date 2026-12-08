//! A kept reply's delivery through `Storage` (LLP 1146 D2).

use super::*;

/// The host work these tests hand out (LLP 1047.001 D12).
struct TestWork;
impl exact_runner::HostWork for TestWork {}

/// A child whose answers wait on its continuation 40 and whose kept reply's
/// delivery waits on its continuation 1; it records what it dispatches.
struct Delivering(std::rc::Rc<std::cell::RefCell<Vec<u64>>>);

impl DataSource for Delivering {
    fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
        Ok(Value::Unit)
    }
    fn answer(&mut self, _: &mut Store, _: &str, _: &[Value]) -> Result<Answer, DataError> {
        Ok(Answer::Later(Request::continuation::<TestWork>(40)))
    }
    fn module_delivery(
        &mut self,
        _: &mut Store,
        _: u64,
        _: Outcome,
    ) -> Result<Option<Request>, DataError> {
        Ok(Some(Request::continuation::<TestWork>(1)))
    }
    fn host_continuation(&self, token: u64) -> bool {
        token == 1
    }
    fn dispatch(&mut self, token: u64, _: &Store) -> exact_runner::Dispatch {
        self.0.borrow_mut().push(token);
        exact_runner::Dispatch::Host(token)
    }
}

/// LLP 1146 D2: a kept reply's delivery continuation goes out under one of
/// `Storage`'s tokens, which names the child's on every call, and a commit
/// that lets requests go does not let it go: the runner holds it as module
/// work, not in flight.
#[test]
fn a_kept_replys_delivery_dispatches_the_childs_continuation() {
    let dispatched = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut host = Storage::new(Delivering(dispatched.clone()));
    host.activate().unwrap();
    let mut store = Store::default();
    let target = exact_runner::Target::Resource(0);
    // An answer in flight takes `Storage`'s first token for the child's 40.
    let Ok(Answer::Later(waiting)) = host.answer_for(target, &mut store, "wait", &[]) else {
        panic!("a continuation");
    };
    let waiting = waiting.continuation.expect("a continuation");
    let delivery = host
        .module_delivery(&mut store, 7, exact_runner::Dispatch::again_outcome())
        .unwrap()
        .expect("a request")
        .continuation
        .expect("a continuation");
    assert_ne!(
        delivery, waiting,
        "each continuation has a token of its own"
    );
    assert!(
        host.host_continuation(delivery),
        "the child's 1 is host work"
    );
    assert!(!host.host_continuation(waiting), "the child's 40 is not");
    host.forgotten(
        &store,
        &[exact_runner::InFlight {
            target,
            source: "wait",
            args: &[],
            fetch: None,
            continuation: Some(waiting),
        }],
    );
    assert!(matches!(
        host.dispatch(delivery, &store),
        exact_runner::Dispatch::Host(1)
    ));
    assert!(matches!(
        host.dispatch(waiting, &store),
        exact_runner::Dispatch::Host(40)
    ));
    assert_eq!(dispatched.borrow().as_slice(), [1, 40]);
}

/// Answers one request and settles any refusal `parse` is given as its words.
struct Ruled(Request);

impl DataSource for Ruled {
    fn app_id(&self) -> &str {
        "com.exact.storage-ruled"
    }
    fn grants(&self) -> &str {
        GRANTS
    }
    fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
        Ok(Value::Unit)
    }
    fn answer(&mut self, _: &mut Store, _: &str, _: &[Value]) -> Result<Answer, DataError> {
        Ok(Answer::Later(self.0.clone()))
    }
    fn parse(
        &mut self,
        _: &mut Store,
        _: &str,
        _: &[Value],
        outcome: Outcome,
    ) -> Result<Answer, DataError> {
        let Outcome::Failed {
            kind: FailureKind::Refused,
            message,
        } = outcome
        else {
            panic!("expected Refused outcome in parse, got {outcome:?}");
        };
        Ok(Answer::Now(Value::str(&format!("refused:{message}"))))
    }
}

/// LLP 1016 D4: a request the deadline or keepalive rule refuses reaches admission as asked,
/// deadline first, and its refusal reaches `parse`; storage is not run or made a continuation.
#[test]
fn a_request_the_deadline_or_keepalive_rule_refuses_settles_refused_in_parse() {
    let read = || storage::request("fs.readFile", json!({"path": "app:/data/note"}));
    for (asked, why) in [
        (read().keepalive(), "keepalive: only HTTP takes keepalive"),
        (read().timeout(5_000), "only HTTP takes a timeout"),
        (
            read().timeout(5_000).keepalive(),
            "only HTTP takes a timeout",
        ),
        (
            Request::get("https://x.test/a").timeout(0).keepalive(),
            "a request timeout must be 1 to 3600000 ms",
        ),
    ] {
        let paths = Paths::new();
        let mut host = Storage::new(Ruled(asked.clone()));
        let dirs = paths.directories();
        host.configure_storage(dirs.data, dirs.cache, dirs.temporary)
            .unwrap();
        host.activate().unwrap();
        let mut store = Store::default();
        let Answer::Later(request) = host.answer(&mut store, "op", &[]).unwrap() else {
            panic!("{why}: expected the request to cross to host admission");
        };
        assert_eq!(store.reads(), 0, "{why}");
        assert_eq!(request, asked, "{why}");
        assert_eq!(
            request.timeout_refusal().or(request.keepalive_refusal()),
            Some(why)
        );
        let settled = host
            .parse(
                &mut store,
                "op",
                &[],
                Outcome::Failed {
                    kind: FailureKind::Refused,
                    message: why.into(),
                },
            )
            .unwrap();
        assert_eq!(settled, Answer::Now(Value::str(&format!("refused:{why}"))));
    }
}
