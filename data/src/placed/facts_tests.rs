//! A worker turn carries every call fact of its store (tests).
use super::*;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

fn send(dispatch: Dispatch) -> Receiver<Outcome> {
    let Dispatch::Run(Work::Later(work)) = dispatch else {
        panic!("an owner turn");
    };
    let (tx, rx) = channel();
    work(Reply::new(move |outcome| {
        tx.send(outcome).unwrap();
    }));
    rx
}

/// A source that answers with the app's web callback its store carries.
struct Page;
impl DataSource for Page {
    fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
        unreachable!()
    }
    fn app_id(&self) -> &str {
        "com.exact.test"
    }
    fn grants(&self) -> &str {
        ""
    }
    fn answer(&mut self, store: &mut Store, _: &str, _: &[Value]) -> Result<Answer, DataError> {
        Ok(Answer::Now(Value::str(
            store.web_callback().unwrap_or("none"),
        )))
    }
}

// A worker's store took the clock and the call id but not the page, so its `authCallback()` picked the browser's.
#[test]
fn a_worker_turn_carries_the_apps_web_callback() {
    let mut placed = Placed::new(Page, Placement::Worker);
    placed.activate().unwrap();
    let mut store = Store::new("", []);
    store.set_web_callback(Some("https://app.example/oauth/callback".into()));
    let target = Target::Resource(0);
    let Answer::Later(request) = placed.answer_for(target, &mut store, "page", &[]).unwrap() else {
        panic!("an owner turn")
    };
    let reply = send(placed.dispatch(request.continuation.unwrap(), &store));
    let outcome = reply.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        placed
            .parse_for(target, &mut store, "page", &[], outcome)
            .unwrap(),
        Answer::Now(Value::str("https://app.example/oauth/callback"))
    );
}
