//! A faulted render's checkpoint (`fail source`, `answer source`): the rows a
//! `Source` rule settled, which a driven boot restores instead of asking again.

use super::*;
use exact_runner::time::with_launch_faults;
use exact_runner::{Outcome, ResourceChange, Response, Runner, Viewport};

const FAIL_FEED_ONCE: &str = "feed\t1\t1\t0\t1\t{\"source\":true}\t0";

fn width(width: f64) -> Viewport {
    Viewport {
        width,
        height: 800.,
        ..Default::default()
    }
}

fn ok(body: &[u8]) -> Outcome {
    Outcome::Response(Response {
        status: 200,
        headers: vec![],
        body: body.to_vec(),
    })
}

/// A render of `plan` under the `faults` launch table.
fn render<D: DataSource>(plan: &exact_plan::Plan, data: D, faults: &str, at: Viewport) -> Host<D> {
    exact_web::link(exact_web_capabilities::ALL);
    with_launch_faults(Some(faults.into()), || {
        Host::boot(&plan.encode(), data, at, "/").unwrap().0
    })
}

/// A runner render of `plan` under `faults`, for a test that answers its requests.
fn render_runner(plan: &exact_plan::Plan, faults: &str, at: Viewport) -> Runner<Says> {
    exact_web::link(exact_web_capabilities::ALL);
    with_launch_faults(Some(faults.into()), || {
        let kernel = exact_web::host::template::kernel();
        Runner::boot_at(plan, Says(""), kernel, at, "/", 0., Default::default()).unwrap()
    })
}

/// A driven boot of `runner`'s document that revalidates the answers at
/// `open`, under `launch_faults` (pass `""` so a shell's
/// `EXACT_AGENT_FAIL_FETCH` never reaches it).
fn drive_with<D: DataSource, E: DataSource>(
    runner: &Runner<E>,
    data: D,
    launch_faults: &str,
    open: &str,
    snapshot: Vec<(String, Vec<u8>)>,
    at: Viewport,
) -> (Host<D>, String) {
    let plan = runner.plan().encode();
    let page = checkpoint(runner, "/");
    let root = exact_web::document::project(runner, "/").unwrap().root;
    let driven = format!("{} driven:{open}", digest(&plan, "/", &page, &root));
    with_launch_faults(Some(launch_faults.into()), || {
        Host::boot_checkpoint(&plan, data, &page, &driven, snapshot, None, at, "/").unwrap()
    })
}

fn drive<D: DataSource, E: DataSource>(
    runner: &Runner<E>,
    data: D,
    open: &str,
    snapshot: Vec<(String, Vec<u8>)>,
    at: Viewport,
) -> (Host<D>, String) {
    drive_with(runner, data, "", open, snapshot, at)
}

#[test]
fn a_checkpoint_carries_only_source_rules() {
    for bad in [
        r#""faults":"""#,
        r#""faults":"https://api.example/feed\t1\t1\t0\t1\t\t0""#,
        r#""faults":"https://api.example/h\t-\t-\t0\t1\t{\"hold\":true}\t0""#,
        r#""faults":"https://api.example/s\t-\t-\t0\t1\t{\"stream\":{\"status\":200,\"headers\":{},\"events\":[]}}\t0""#,
        r#""faults":"feed\t-\t-\t0\t1\t{\"holdSource\":true}\t0""#,
        r#""faults":"feed\t-\t-\t0\t0\t{\"holdSource\":true}\t0""#,
        r#""faultRows":[[["a","feed",[],"x"],null,true,false,false,false,["bad"],false,false]]"#,
        r#""faultRows":[[["a","feed",[],"x"],null,true,false,false,false,[[],"nope","m","",false],false,false]]"#,
        r#""faultRows":[[["a","feed",[],"x"],null,true,false,false,false,[[],"error","m",""],false,false]]"#,
        r#""faultRows":[[["a","feed",[],"x"],null,true,false,false,false,[[],"offline","m","overrun",true],false,false]]"#,
        r#""faultRows":[[["a","feed",[],"x"],null,true,false,false,false,[[],"error","m","other",true],false,false]]"#,
        r#""faultRows":[[["a","feed",[],"x"],null,false,false,true,false,null,false,true]]"#,
        r#""faultRows":[[["a","feed",[],"x"],null,false,true,true,true,null,false,true]]"#,
        r#""faultRows":[[["a","feed",[],"x"],null,true,false,false,false,null,false,true]]"#,
        r#""faultRows":[[["a","feed",[],"x"],null,false,false,false,false,null,false,false]]"#,
    ] {
        let page =
            format!(r#"{{"location":"/","time":0,"logic":null,"answers":[],"pending":[],{bad}}}"#);
        assert!(read_checkpoint(&page).is_err(), "should refuse: {page}");
    }
    assert!(read_checkpoint(
        r#"{"location":"/","time":0,"logic":null,"answers":[],"pending":[],"faults":"feed\t1\t0\t1\t1\t{\"source\":true}\t0\n"}"#
    )
    .is_ok());

    let plan = contract::compile(
        "component App\n  resource a = feed() as shape string\n  view\n    text (failed(a) ? \"FAIL\" : a)\n",
    )
    .unwrap();
    let fetch = exact_runner::runner::Checkpoint {
        location: "/".into(),
        faults: Some("https://api.example/feed\t1\t1\t0\t1\t\t0\n".into()),
        ..Default::default()
    };
    let kernel = exact_web::host::template::kernel();
    let viewport = Default::default();
    let refused = Runner::boot_checkpoint(
        plan,
        Says("LIVE"),
        kernel,
        &fetch,
        vec![],
        Default::default(),
        viewport,
        "/",
    )
    .err()
    .unwrap();
    assert!(
        matches!(refused, exact_runner::RunnerError::InvalidFaults(_)),
        "{refused:?}"
    );
}

#[test]
fn fault_rows_match_by_resource_and_source_names() {
    let rendered_plan = contract::compile(
        "component App\n  resource a = feed() as shape string\n  view\n    text (failed(a) ? \"FAIL\" : a)\n",
    )
    .unwrap();
    let rendered = render(&rendered_plan, Says("LIVE"), FAIL_FEED_ONCE, width(600.));
    let root = rendered.document().unwrap().root;
    assert!(root.contains("FAIL"), "{root}");
    // A changed plan with another resource at the same index inherits nothing.
    let changed = contract::compile(
        "component App\n  resource b = other() as shape string\n  view\n    text (failed(b) ? \"FAIL\" : b)\n",
    )
    .unwrap()
    .encode();
    let page = checkpoint(rendered.runner(), "/");
    assert!(page.contains("\"faultRows\""), "{page}");
    let driven = format!("{} driven:", digest(&changed, "/", &page, &root));
    let (host, _) = with_launch_faults(Some(String::new()), || {
        let at = Default::default();
        Host::boot_checkpoint(
            &changed,
            Says("OTHER"),
            &page,
            &driven,
            vec![],
            None,
            at,
            "/",
        )
        .unwrap()
    });
    let root = host.document().unwrap().root;
    assert!(root.contains("OTHER") && !root.contains("FAIL"), "{root}");
}

#[test]
fn a_store_readers_failure_is_not_a_fault_row() {
    use exact_runner::failure::FailureCode;
    struct Profile;
    impl DataSource for Profile {
        fn grants(&self) -> &str {
            "secret.keep token\n"
        }
        fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
            unreachable!()
        }
        fn answer(
            &mut self,
            store: &mut Store,
            src: &str,
            _: &[Value],
        ) -> Result<Answer, DataError> {
            match (src, store.get("token")) {
                ("otherSrc", _) => Ok(Answer::Now(Value::str("OTHER"))),
                ("loadProfile", Some(token)) => {
                    Ok(Answer::Now(Value::str(&format!("USER:{token}"))))
                }
                ("loadProfile", None) => Err(DataError::Failed(
                    FailureCode::Error,
                    "token missing".into(),
                    String::new(),
                )),
                _ => unreachable!("{src}"),
            }
        }
    }
    let plan = contract::compile(
        "component App\n  resource other = otherSrc() as shape string\n  resource profile = loadProfile() as shape string\n  view\n    text (failed(other) ? \"O=FAIL\" : other) + \"|\" + (failed(profile) ? \"P=FAIL\" : profile)\n",
    )
    .unwrap();
    let fail_other = "otherSrc\t1\t1\t0\t1\t{\"source\":true}\t0";
    let rendered = render(&plan, Profile, fail_other, width(600.));
    assert!(rendered.document().unwrap().root.contains("O=FAIL|P=FAIL"));
    let parsed = read_checkpoint(&checkpoint(rendered.runner(), "/")).unwrap();
    assert_eq!(parsed.fault_rows.len(), 1, "{parsed:?}");
    assert_eq!(parsed.fault_rows[0].answer.0, "other");
    let token = vec![("token".into(), b"tok123".to_vec())];
    let (host, _) = drive(rendered.runner(), Profile, "", token, width(600.));
    let root = host.document().unwrap().root;
    assert!(root.contains("O=FAIL|USER:tok123"), "{root}");
}

#[test]
fn a_row_a_source_rule_settled_is_written_only_as_a_fault_row() {
    let plan = contract::compile(
        "source argSrc() as shape string\n  url \"https://api.example/arg\"\ncomponent App\n  state items = [\"k1\"]\n  resource arg = argSrc() as shape string\n  resource a = once() as shape string\n  resource rows = feed(arg) for x in items key=x as shape string\n  view\n    text `${a}|${failed(rows) ? \"F\" : \"OK\"}:${match rows.at(0) { case some(v) => v, case none => \"?\" }}`\n",
    )
    .unwrap();
    let once = "once\t1\t1\t0\t1\t{\"source\":true,\"answer\":\"FIXTURE\"}\t0";
    let mut rendered = with_launch_faults(Some(once.into()), || {
        let kernel = exact_web::host::template::kernel();
        let at = width(600.);
        Runner::boot_at(&plan, Says("OLD"), kernel, at, "/", 0., Default::default()).unwrap()
    });
    // `rows`'s member answered `OLD`, then fails at the arguments `arg` brings.
    let fail = r#"{"op":"prefer","faults":{"failSource":"feed","times":1}}"#;
    let armed = exact_runner::agent::handle(&rendered, fail);
    assert!(!armed.contains("error"), "{armed}");
    let asked = rendered.take_requests();
    rendered
        .fulfill_measured(asked[0].ticket, ok(b"\"v2\""), None)
        .unwrap();
    let shown = "FIXTURE|F:OLD";
    let root = exact_web::document::project(&rendered, "/").unwrap().root;
    assert!(root.contains(shown), "{root}");
    // Neither row is an answer of its source: only `arg` is.
    let parsed = read_checkpoint(&checkpoint(&rendered, "/")).unwrap();
    assert!(
        parsed.answers.iter().all(|(n, ..)| n == "arg"),
        "{parsed:?}"
    );
    assert_eq!(parsed.fault_rows.len(), 2, "{parsed:?}");
    let (driven, batch) = drive(&rendered, Says("LIVE"), "", vec![], width(600.));
    assert!(
        batch.contains("{\"op\":\"adopt\",\"adopted\":true}"),
        "{batch}"
    );
    assert!(driven.document().unwrap().root.contains(shown));
    // A boot that is not driven takes neither: it asks both sources.
    let encoded = plan.encode();
    let page = checkpoint(&rendered, "/");
    let plain = digest(&encoded, "/", &page, &root);
    let (host, _) = with_launch_faults(Some(String::new()), || {
        Host::boot_checkpoint(
            &encoded,
            Says("LIVE"),
            &page,
            &plain,
            vec![],
            None,
            width(600.),
            "/",
        )
        .unwrap()
    });
    let root = host.document().unwrap().root;
    assert!(root.contains("LIVE|OK:LIVE"), "{root}");
}

#[test]
fn a_fault_row_says_whether_a_store_change_asks_it_again() {
    struct Token;
    impl DataSource for Token {
        fn grants(&self) -> &str {
            "secret.keep token\n"
        }
        fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
            unreachable!()
        }
        fn answer(&mut self, store: &mut Store, _: &str, _: &[Value]) -> Result<Answer, DataError> {
            Ok(Answer::Now(Value::str(
                store.get("token").unwrap_or("none"),
            )))
        }
    }
    let plan = contract::compile(
        "component App\n  resource profile = loadProfile() as shape string\n  view\n    text (failed(profile) ? \"F:\" : \"S:\") + profile\n",
    )
    .unwrap();
    let mut rendered = with_launch_faults(Some(String::new()), || {
        let kernel = exact_web::host::template::kernel();
        Runner::boot_at(
            &plan,
            Token,
            kernel,
            width(600.),
            "/",
            0.,
            Default::default(),
        )
        .unwrap()
    });
    // Its live answer read the store; a rule fails its next ask.
    let fail = r#"{"op":"prefer","faults":{"failSource":"loadProfile","times":1}}"#;
    assert!(!exact_runner::agent::handle(&rendered, fail).contains("error"));
    rendered
        .changed(ResourceChange::Source("loadProfile"))
        .unwrap();
    let root = exact_web::document::project(&rendered, "/").unwrap().root;
    assert!(root.contains("F:none"), "{root}");
    let parsed = read_checkpoint(&checkpoint(&rendered, "/")).unwrap();
    assert!(
        parsed.answers.is_empty() && parsed.fault_rows[0].reads,
        "{parsed:?}"
    );
}

#[test]
fn a_one_use_answer_marks_only_the_row_it_answered() {
    let plan = contract::compile(
        "shape Vp\n  width: number\ncomponent App\n  resource vp1 = exactViewport() as shape Vp\n  resource vp2 = exactViewport() as shape Vp\n  view\n    text `${vp1.width},${vp2.width}`\n",
    )
    .unwrap();
    let once = "exactViewport\t1\t1\t0\t1\t{\"source\":true,\"answer\":{\"width\":320}}\t0";
    let mut rendered = render(&plan, Says(""), once, width(600.));
    assert!(rendered.document().unwrap().root.contains("320,600"));
    let parsed = read_checkpoint(&checkpoint(rendered.runner(), "/")).unwrap();
    assert_eq!(parsed.fault_rows.len(), 1, "{parsed:?}");
    assert_eq!(parsed.fault_rows[0].answer.0, "vp1");
    let (host, _) = drive(rendered.runner(), Says(""), "", vec![], width(900.));
    let root = host.document().unwrap().root;
    assert!(root.contains("320,900"), "{root}");
    // A live answer replaces the fixture's, and with it the fault row.
    rendered.runner_mut().set_viewport(900., 800.).unwrap();
    let parsed = read_checkpoint(&checkpoint(rendered.runner(), "/")).unwrap();
    assert!(parsed.fault_rows.is_empty(), "{parsed:?}");
}

#[test]
fn a_carried_source_rule_leaves_a_url_fixtures_revalidation_alone() {
    let plan = contract::compile(
        "source feed() as shape string\n  url \"https://api.example/feed\"\ncomponent App\n  resource a = feed() as shape string\n  view\n    text a\n",
    )
    .unwrap();
    // `pass source feed`: carried in the checkpoint, disarmed.
    let mut rendered = render_runner(&plan, "feed\t-\t-\t0\t0\t{\"source\":true}\t0", width(600.));
    let asked = rendered.take_requests();
    assert_eq!(asked.len(), 1);
    rendered.record_render_request(&asked[0]);
    rendered
        .fulfill_measured(asked[0].ticket, ok(b"\"SERVER\""), None)
        .unwrap();
    let page = checkpoint(&rendered, "/");
    assert!(page.contains("https://api.example/feed") && page.contains("\"faults\""));
    // The driver names answer 0 for an `answer fetch` matching its URL.
    let (host, batch) = drive(&rendered, Says(""), "0", vec![], width(600.));
    assert_eq!(host.runner().pending().len(), 1, "{batch}");
    assert!(batch.contains("https://api.example/feed"), "{batch}");
}

#[test]
fn a_child_whose_gate_closed_before_boot_has_not_failed() {
    let plan = contract::compile(
        "shape Vp\n  width: number\ncomponent App\n  state show = true\n  resource vp = exactViewport() as shape Vp\n  view\n    column\n      if show\n        Child(narrow=vp.width < 700)\ncomponent Child\n  props\n    narrow: bool\n  resource row = feed(\"a\") when narrow as shape string\n  view\n    text (failed(row) ? \"FAILED\" : \"OK\")\n",
    )
    .unwrap();
    let rendered = render(&plan, Says("LIVE"), FAIL_FEED_ONCE, width(600.));
    assert!(rendered.document().unwrap().root.contains("FAILED"));
    let (mut host, _) = drive(rendered.runner(), Says("LIVE"), "", vec![], width(900.));
    let root = host.document().unwrap().root;
    assert!(root.contains("OK") && !root.contains("FAILED"), "{root}");
    assert!(host.runner().failed_resources().is_empty());
    host.runner_mut().set_viewport(920., 800.).unwrap();
    assert!(host.document().unwrap().root.contains("OK"));
}

#[test]
fn a_sleeping_rows_fixture_value_shows_until_its_gate_opens() {
    let plan = contract::compile(
        "shape Vp\n  width: number\nsource gateSrc() as shape bool\n  url \"https://api.example/gate\"\ncomponent App\n  resource gate = gateSrc() as shape bool\n  resource vp = exactViewport() when !gate as shape Vp\n  view\n    text `${vp.width}|${current(vp) ? \"C\" : \"I\"}`\n",
    )
    .unwrap();
    let once = "exactViewport\t1\t1\t0\t1\t{\"source\":true,\"answer\":{\"width\":321}}\t0";
    let mut rendered = render_runner(&plan, once, width(600.));
    let gate = rendered.take_requests();
    assert_eq!(gate.len(), 1);
    rendered
        .fulfill_measured(gate[0].ticket, ok(b"true"), None)
        .unwrap();
    let root = exact_web::document::project(&rendered, "/").unwrap().root;
    assert!(root.contains("321|I"), "{root}");
    let parsed = read_checkpoint(&checkpoint(&rendered, "/")).unwrap();
    assert_eq!(parsed.fault_rows.len(), 1, "{parsed:?}");
    assert!(parsed.fault_rows[0].asleep);
    let (mut host, batch) = drive(&rendered, Says(""), "", vec![], width(900.));
    assert!(
        batch.contains("{\"op\":\"adopt\",\"adopted\":true}"),
        "{batch}"
    );
    assert!(host.document().unwrap().root.contains("321|I"));
    // Opening the gate asks the viewport, which reads this client's width.
    let runner = host.runner_mut();
    runner.changed(ResourceChange::Source("gateSrc")).unwrap();
    let reopen = runner.take_requests();
    assert_eq!(reopen.len(), 1);
    runner
        .fulfill_measured(reopen[0].ticket, ok(b"false"), None)
        .unwrap();
    let root = host.document().unwrap().root;
    assert!(root.contains("900|C"), "{root}");
}

#[test]
fn a_sleeping_childs_fixture_value_outlasts_its_arguments() {
    let plan = contract::compile(
        "source gateSrc() as shape bool\n  url \"https://api.example/gate\"\ncomponent App\n  state show = true\n  resource gate = gateSrc() as shape bool\n  view\n    column\n      if show\n        Child(g=gate)\ncomponent Child\n  props\n    g: bool\n  resource row = feed(\"k\", g) when !g as shape string\n  view\n    text `${row}|${current(row) ? \"C\" : \"I\"}`\n",
    )
    .unwrap();
    let once = "feed\t1\t1\t0\t1\t{\"source\":true,\"answer\":\"FIXTURE\"}\t0";
    let mut rendered = render_runner(&plan, once, width(600.));
    let gate = rendered.take_requests();
    assert_eq!(gate.len(), 1);
    // Closing the gate changes the row's arguments as it puts it to sleep.
    rendered
        .fulfill_measured(gate[0].ticket, ok(b"true"), None)
        .unwrap();
    let root = exact_web::document::project(&rendered, "/").unwrap().root;
    assert!(root.contains("FIXTURE|I"), "{root}");
    let (booted, batch) = drive(&rendered, Says("LIVE"), "", vec![], width(600.));
    assert!(
        batch.contains("{\"op\":\"adopt\",\"adopted\":true}"),
        "{batch}"
    );
    let root = booted.document().unwrap().root;
    assert!(root.contains("FIXTURE|I"), "{root}");
}

/// A plan whose `modSrc` a module answers: `request` is when it asks
/// (`never`, `when-prompt`), `substitute` its development stand-in.
fn module_plan(baked: Option<&str>, request: &str, substitute: &str) -> exact_plan::Plan {
    let plan = contract::compile(
        "component App\n  resource r = modSrc() as shape string\n  view\n    text (pending(r) ? \"P:\" : \"S:\") + r\n",
    )
    .unwrap();
    let source = (plan.sources.iter())
        .position(|s| plan.str(s.name) == "modSrc")
        .unwrap();
    let mut builder = exact_plan::builder::PlanBuilder::from_plan(plan);
    if let Some(v) = baked {
        builder.set_resource_initial(exact_plan::ResourcesId(0), &Value::str(v));
        builder.set_resource_initial_args(exact_plan::ResourcesId(0), &[]);
    }
    let names = ("ext", "@fixture/ext");
    let source = exact_plan::SourcesId(source as u32);
    builder.module(
        source, names, "modSrc", false, false, request, "", substitute,
    );
    builder.finish().unwrap()
}

/// A data source whose readiness a test turns on (`activate`).
struct Ready(bool);

impl DataSource for Ready {
    fn ready(&self) -> bool {
        self.0
    }
    fn activate(&mut self) -> Result<(), DataError> {
        self.0 = true;
        Ok(())
    }
    fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
        unreachable!()
    }
}

fn boot_module(plan: &exact_plan::Plan, faults: &str, ready: bool) -> Runner<Ready> {
    exact_web::link(exact_web_capabilities::ALL);
    with_launch_faults(Some(faults.into()), || {
        let kernel = exact_web::host::template::kernel();
        let at = Default::default();
        Runner::boot(plan.clone(), Ready(ready), kernel, at, "/").unwrap()
    })
}

#[test]
fn a_fixture_value_whose_refresh_was_in_flight_boots_pending() {
    let permission = r#"{"default":"LIVE","permission":{"name":"loc","status":"status","field":"state","denied":"NotAllowedError"}}"#;
    let plan = module_plan(None, "when-prompt", permission);
    let once = "modSrc\t1\t1\t0\t1\t{\"source\":true,\"answer\":\"FIXTURE\"}\t0";
    let mut rendered = boot_module(&plan, once, true);
    rendered.changed(ResourceChange::Source("modSrc")).unwrap();
    assert_eq!(rendered.pending().len(), 1);
    let parsed = read_checkpoint(&checkpoint(&rendered, "/")).unwrap();
    assert_eq!(parsed.fault_rows.len(), 1, "{parsed:?}");
    assert!(parsed.fault_rows[0].again);

    let (ready, _) = drive(&rendered, Ready(true), "", vec![], Default::default());
    assert!(ready.document().unwrap().root.contains("P:FIXTURE"));
    assert_eq!(ready.runner().pending().len(), 1);

    // Its source unready, it stays pending, as rendered, and is asked once it can.
    let (mut late, batch) = drive(&rendered, Ready(false), "", vec![], Default::default());
    assert!(
        batch.contains("{\"op\":\"adopt\",\"adopted\":true}"),
        "{batch}"
    );
    assert!(late.document().unwrap().root.contains("P:FIXTURE"));
    let runner = late.runner_mut();
    assert!(runner.take_requests().is_empty());
    runner.data().activate().unwrap();
    runner.data_ready().unwrap();
    let asked = runner.take_requests();
    assert_eq!(asked.len(), 1);
    assert!(late.document().unwrap().root.contains("P:FIXTURE"));
    // The module's request waits on its permission; allowing it answers live.
    let runner = late.runner_mut();
    let continuation = asked[0].request.continuation.unwrap();
    assert!(matches!(
        runner.dispatch_work(continuation),
        exact_runner::Dispatch::Held
    ));
    let hold = runner.device_holds()[0].ticket;
    let allow = exact_runner::HoldAnswer::Choice("allow".into());
    runner.answer_hold(hold, &allow).unwrap();
    let released = runner.release_work();
    assert_eq!(released.len(), 1);
    let exact_runner::Dispatch::Run(exact_runner::Work::Now(work)) =
        released.into_iter().next().unwrap().1
    else {
        panic!("expected the module's substitute to run");
    };
    runner
        .fulfill_measured(asked[0].ticket, work(), None)
        .unwrap();
    assert!(late.document().unwrap().root.contains("S:LIVE"));
}

#[test]
fn a_fixture_value_equal_to_the_bake_stays_the_fixtures() {
    let plan = module_plan(Some("BAKE"), "never", r#"{"default":"LIVE"}"#);
    let once = "modSrc\t1\t1\t0\t1\t{\"source\":true,\"answer\":\"BAKE\"}\t0";
    let mut rendered = boot_module(&plan, once, false);
    rendered.data().activate().unwrap();
    rendered.data_ready().unwrap();
    let parsed = read_checkpoint(&checkpoint(&rendered, "/")).unwrap();
    assert_eq!(parsed.fault_rows.len(), 1, "{parsed:?}");
    assert_eq!(parsed.fault_rows[0].answer.3, Value::str("BAKE"));
    let (mut host, _) = drive(&rendered, Ready(false), "", vec![], Default::default());
    host.runner_mut().data().activate().unwrap();
    host.runner_mut().data_ready().unwrap();
    let root = host.document().unwrap().root;
    assert!(root.contains("S:BAKE"), "{root}");
}

#[test]
fn a_driven_boot_merges_checkpoint_source_rules_into_launch_faults() {
    let plan = contract::compile(
        "component App\n  resource a = feed() as shape string\n  resource b = other() as shape string\n  view\n    text (failed(a) ? \"F\" : a) + \"|\" + (failed(b) ? \"F\" : b)\n",
    )
    .unwrap();
    let rendered = render(&plan, Says("LIVE"), FAIL_FEED_ONCE, width(600.));
    assert!(rendered.document().unwrap().root.contains("F|LIVE"));
    let launch = format!("{FAIL_FEED_ONCE}\nother\t1\t1\t0\t1\t{{\"source\":true}}\t0");
    // Answer 0 is `b` (`other`), which the driver marks for revalidation because `other` is absent from `cp.faults`.
    let (host, _) = drive_with(
        rendered.runner(),
        Says("LIVE"),
        &launch,
        "0",
        vec![],
        width(600.),
    );
    let root = host.document().unwrap().root;
    assert!(root.contains("F|F"), "{root}");
    let spec = host.runner().faults().spec();
    assert!(
        spec.contains("feed\t1\t0\t1\t1\t") && spec.contains("other\t1\t0\t1\t1\t"),
        "{spec}"
    );
}

#[test]
fn another_logics_checkpoint_lends_no_source_rules() {
    struct Revised;
    impl DataSource for Revised {
        fn revision(&self) -> Option<&str> {
            Some("v2")
        }
        fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
            Ok(Value::str("LIVE"))
        }
    }
    let plan = contract::compile(
        "component App\n  resource a = feed() as shape string\n  view\n    text (failed(a) ? \"F\" : a)\n",
    )
    .unwrap();
    // `v1`'s render spent `fail source feed times 1`; this boot's launch arms it afresh.
    let spent = exact_runner::runner::Checkpoint {
        location: "/".into(),
        logic: Some("v1".into()),
        faults: Some("feed\t1\t0\t1\t1\t{\"source\":true}\t1\n".into()),
        ..Default::default()
    };
    let booted = with_launch_faults(Some(FAIL_FEED_ONCE.into()), || {
        let kernel = exact_web::host::template::kernel();
        let (at, delivery) = (Default::default(), Default::default());
        Runner::boot_checkpoint(plan, Revised, kernel, &spent, vec![], delivery, at, "/").unwrap()
    });
    assert_eq!(booted.failed_resources().len(), 1);
    assert!(booted
        .faults()
        .spec()
        .contains("feed\t1\t0\t1\t1\t{\"source\":true}\t1"));
}

#[test]
fn a_sleeping_application_rows_fixture_value_wakes_on_boot() {
    let plan = contract::compile(
        "shape Vp\n  width: number\nsource gateSrc() as shape bool\n  url \"https://api.example/gate\"\ncomponent App\n  resource gate = gateSrc() as shape bool\n  resource vp = exactViewport() as shape Vp\n  resource row = feed() when (!gate || vp.width >= 800) as shape string\n  view\n    text `${row}|${current(row) ? \"C\" : \"I\"}`\n",
    )
    .unwrap();
    let once = "feed\t1\t1\t0\t1\t{\"source\":true,\"answer\":\"FIXTURE\"}\t0";
    let mut rendered = render_runner(&plan, once, width(600.));
    let gate = rendered.take_requests();
    assert_eq!(gate.len(), 1);
    rendered
        .fulfill_measured(gate[0].ticket, ok(b"true"), None)
        .unwrap();
    let root = exact_web::document::project(&rendered, "/").unwrap().root;
    assert!(root.contains("FIXTURE|I"), "{root}");
    // Gate still closed on boot: keeps fixture value, not current, and asks nothing.
    let (mut closed, batch) = drive(&rendered, Says("LIVE"), "", vec![], width(600.));
    assert!(
        batch.contains("{\"op\":\"adopt\",\"adopted\":true}"),
        "{batch}"
    );
    assert!(closed.document().unwrap().root.contains("FIXTURE|I"));
    closed.runner_mut().set_viewport(900., 800.).unwrap();
    assert!(closed.document().unwrap().root.contains("LIVE|C"));
    // Gate already open on boot: wakes and asks `feed()` for LIVE.
    let (opened, _) = drive(&rendered, Says("LIVE"), "", vec![], width(900.));
    let root = opened.document().unwrap().root;
    assert!(root.contains("LIVE|C"), "{root}");
}

#[test]
fn a_reopened_fixture_rows_pending_wake_stays_not_current() {
    let permission = r#"{"default":"LIVE","permission":{"name":"loc","status":"status","field":"state","denied":"NotAllowedError"}}"#;
    let base = contract::compile(
        "source gateSrc() as shape bool\n  url \"https://api.example/gate\"\ncomponent App\n  resource gate = gateSrc() as shape bool\n  resource r = modSrc() when !gate as shape string\n  view\n    text `${pending(r) ? \"P\" : \"S\"}|${current(r) ? \"C\" : \"I\"}|${r}`\n",
    )
    .unwrap();
    let source = (base.sources.iter())
        .position(|s| base.str(s.name) == "modSrc")
        .unwrap();
    let mut builder = exact_plan::builder::PlanBuilder::from_plan(base);
    builder.module(
        exact_plan::SourcesId(source as u32),
        ("ext", "@fixture/ext"),
        "modSrc",
        false,
        false,
        "when-prompt",
        "",
        permission,
    );
    let plan = builder.finish().unwrap();
    let once = "modSrc\t1\t1\t0\t1\t{\"source\":true,\"answer\":\"FIXTURE\"}\t0";
    let mut rendered = boot_module(&plan, once, true);
    let gate = rendered.take_requests();
    assert_eq!(gate.len(), 1);
    rendered
        .fulfill_measured(gate[0].ticket, ok(b"true"), None)
        .unwrap();
    assert!(exact_web::document::project(&rendered, "/")
        .unwrap()
        .root
        .contains("S|I|FIXTURE"));
    rendered.changed(ResourceChange::Source("gateSrc")).unwrap();
    let reopen = rendered.take_requests();
    assert_eq!(reopen.len(), 1);
    rendered
        .fulfill_measured(reopen[0].ticket, ok(b"false"), None)
        .unwrap();
    let root = exact_web::document::project(&rendered, "/").unwrap().root;
    assert!(root.contains("P|I|FIXTURE"), "{root}");

    let (booted, batch) = drive(&rendered, Ready(true), "", vec![], Default::default());
    assert!(
        batch.contains("{\"op\":\"adopt\",\"adopted\":true}"),
        "{batch}"
    );
    let root = booted.document().unwrap().root;
    assert!(root.contains("P|I|FIXTURE"), "{root}");
}

#[test]
fn a_fixture_value_whose_live_refresh_failed_boots_failed() {
    let permission = r#"{"default":"LIVE","permission":{"name":"loc","status":"status","field":"state","denied":"NotAllowedError"}}"#;
    let base = contract::compile(
        "component App\n  resource r = modSrc() as shape string\n  view\n    text (pending(r) ? \"P:\" : \"S:\") + r + \"|\" + match failure(r) { case some(f) => f.code + \":\" + f.message, case none => \"OK\" }\n",
    )
    .unwrap();
    let source = (base.sources.iter())
        .position(|s| base.str(s.name) == "modSrc")
        .unwrap();
    let mut builder = exact_plan::builder::PlanBuilder::from_plan(base);
    builder.module(
        exact_plan::SourcesId(source as u32),
        ("ext", "@fixture/ext"),
        "modSrc",
        false,
        false,
        "when-prompt",
        "",
        permission,
    );
    let plan = builder.finish().unwrap();
    let once = "modSrc\t1\t1\t0\t1\t{\"source\":true,\"answer\":\"FIXTURE\"}\t0";
    let mut rendered = boot_module(&plan, once, true);
    rendered.changed(ResourceChange::Source("modSrc")).unwrap();
    let asked = rendered.take_requests();
    assert_eq!(asked.len(), 1);
    let continuation = asked[0].request.continuation.unwrap();
    assert!(matches!(
        rendered.dispatch_work(continuation),
        exact_runner::Dispatch::Held
    ));
    let hold = rendered.device_holds()[0].ticket;
    let deny = exact_runner::HoldAnswer::Choice("deny".into());
    rendered.answer_hold(hold, &deny).unwrap();
    let released = rendered.release_work();
    assert_eq!(released.len(), 1);
    let exact_runner::Dispatch::Run(exact_runner::Work::Now(work)) =
        released.into_iter().next().unwrap().1
    else {
        panic!("expected the module's substitute to run");
    };
    rendered
        .fulfill_measured(asked[0].ticket, work(), None)
        .unwrap();
    let shown = "S:FIXTURE|NotAllowedError:ext.modSrc: NotAllowedError";
    let root = exact_web::document::project(&rendered, "/").unwrap().root;
    assert!(root.contains(shown), "{root}");

    // The checkpoint carries the failure whole, and a driven boot shows it, asking nothing.
    let parsed = read_checkpoint(&checkpoint(&rendered, "/")).unwrap();
    assert_eq!(parsed.fault_rows.len(), 1, "{parsed:?}");
    let failure = parsed.fault_rows[0].failure.as_ref().unwrap();
    assert_eq!(failure.1.reason(), "NotAllowedError");
    let (booted, batch) = drive(&rendered, Ready(true), "", vec![], Default::default());
    assert!(
        batch.contains("{\"op\":\"adopt\",\"adopted\":true}"),
        "{batch}"
    );
    assert!(booted.document().unwrap().root.contains(shown));
    assert!(booted.runner().pending().is_empty());
}

#[test]
fn keyed_family_members_use_canonical_js_numeric_keys() {
    let plan = contract::compile(
        "component App\n  state items = [0.0000001, 0.0000002, 1000000000000000000000]\n  resource rows = feed(\"same\") for x in items key=x as shape string\n  view\n    text `${failed(rows) ? \"F\" : \"OK\"}:${match rows.at(0) { case some(v) => v, case none => \"?\" }}|${match rows.at(1) { case some(v) => v, case none => \"?\" }}|${match rows.at(2) { case some(v) => v, case none => \"?\" }}`\n",
    )
    .unwrap();
    let rendered = render(&plan, Says("OK"), FAIL_FEED_ONCE, width(600.));
    assert!(rendered.document().unwrap().root.contains("F:|OK|OK"));
    let page = checkpoint(rendered.runner(), "/");
    let parsed = read_checkpoint(&page).unwrap();
    assert_eq!(parsed.fault_rows.len(), 1, "{parsed:?}");
    assert_eq!(parsed.fault_rows[0].path.as_deref(), Some("n:1e-7"));
    let keys: Vec<&str> = parsed.member_keys.iter().map(|(_, k)| k.as_str()).collect();
    assert_eq!(keys, vec!["n:2e-7", "n:1e+21"]);
    let (host, batch) = drive(rendered.runner(), Says("LIVE"), "", vec![], width(600.));
    assert!(
        batch.contains("{\"op\":\"adopt\",\"adopted\":true}"),
        "{batch}"
    );
    let root = host.document().unwrap().root;
    assert!(root.contains("F:|OK|OK"), "{root}");
}

#[test]
fn a_keyed_fixture_row_pending_at_new_arguments_restores_and_reissues() {
    struct PendingFeed {
        ready: bool,
        asked: Vec<Vec<Value>>,
    }
    impl DataSource for PendingFeed {
        fn ready(&self) -> bool {
            self.ready
        }
        fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
            unreachable!()
        }
        fn answer(
            &mut self,
            _: &mut exact_runner::Store,
            _: &str,
            args: &[Value],
        ) -> Result<exact_runner::Answer, DataError> {
            assert!(self.ready, "asked before ready");
            self.asked.push(args.to_vec());
            Ok(exact_runner::Answer::Later(exact_runner::Request::get(
                "https://api.example/feed",
            )))
        }
    }
    let plan = contract::compile(
        "source argSrc() as shape string\n  url \"https://api.example/arg\"\ncomponent App\n  state items = [\"k1\"]\n  resource q = argSrc() as shape string\n  resource rows = feed(q) for k in items key=k as shape string\n  view\n    text `${pending(rows) ? \"P\" : \"S\"}|${current(rows) ? \"C\" : \"I\"}|${match rows.at(0) { case some(v) => v, case none => \"?\" }}`\n",
    )
    .unwrap();
    let once = "feed\t1\t1\t0\t1\t{\"source\":true,\"answer\":\"FIXTURE\"}\t0";
    exact_web::link(exact_web_capabilities::ALL);
    let mut rendered = with_launch_faults(Some(once.into()), || {
        let kernel = exact_web::host::template::kernel();
        let data = PendingFeed {
            ready: true,
            asked: vec![],
        };
        Runner::boot_at(
            &plan,
            data,
            kernel,
            width(600.),
            "/",
            0.,
            Default::default(),
        )
        .unwrap()
    });
    // `q` starts on placeholder "", so `rows[k1]` answered `"FIXTURE"` from `feed("")`.
    let reqs = rendered.take_requests();
    assert_eq!(reqs.len(), 1);
    // `q` answers `"v2"`, so `rows[k1]` keeps `"FIXTURE"` while `feed("v2")` is pending.
    rendered
        .fulfill_measured(reqs[0].ticket, ok(b"\"v2\""), None)
        .unwrap();
    let root = exact_web::document::project(&rendered, "/").unwrap().root;
    assert!(root.contains("P|I|FIXTURE"), "{root}");
    assert_eq!(rendered.data_ref().asked, vec![vec![Value::str("v2")]]);

    // Ready and unready driven boots both adopt `"P|I|FIXTURE"` and reissue `feed("v2")` once ready.
    for ready in [true, false] {
        let (mut booted, batch) = drive(
            &rendered,
            PendingFeed {
                ready,
                asked: vec![],
            },
            "",
            vec![],
            width(600.),
        );
        assert!(
            batch.contains("{\"op\":\"adopt\",\"adopted\":true}"),
            "ready={ready}: {batch}"
        );
        let root = booted.document().unwrap().root;
        assert!(root.contains("P|I|FIXTURE"), "ready={ready}: {root}");
        if ready {
            assert_eq!(
                booted.runner().data_ref().asked,
                vec![vec![Value::str("v2")]]
            );
        } else {
            assert!(booted.runner().data_ref().asked.is_empty());
            booted.runner_mut().data().ready = true;
            booted.runner_mut().data_ready().unwrap();
            assert_eq!(
                booted.runner().data_ref().asked,
                vec![vec![Value::str("v2")]]
            );
            let root = booted.document().unwrap().root;
            assert!(root.contains("P|I|FIXTURE"), "after data_ready: {root}");
        }
    }

    // No-`else` record shape: waking a sleeping fixture row when `!ready` keeps the fixture (never refuses boot).
    let rec_plan = contract::compile(
        "shape Box\n  label: string\ncomponent App\n  state open = false\n  resource r = feed() when open as shape Box\n  action toggle\n    open = !open\n  view\n    text `${pending(r) ? \"P\" : \"S\"}|${current(r) ? \"C\" : \"I\"}|${r.label}`\n",
    )
    .unwrap();
    let rec_once = "feed\t1\t1\t0\t1\t{\"source\":true,\"answer\":{\"label\":\"FIXTURE\"}}\t0";
    let mut rec_rendered = with_launch_faults(Some(rec_once.into()), || {
        let kernel = exact_web::host::template::kernel();
        let data = PendingFeed {
            ready: true,
            asked: vec![],
        };
        Runner::boot_at(
            &rec_plan,
            data,
            kernel,
            width(600.),
            "/",
            0.,
            Default::default(),
        )
        .unwrap()
    });
    // Open once to take the fixture, then close so the checkpoint stores a sleeping `FaultRow`.
    rec_rendered.act("toggle", vec![]).unwrap();
    rec_rendered.act("toggle", vec![]).unwrap();
    let mut cp = read_checkpoint(&checkpoint(&rec_rendered, "/")).unwrap();
    assert!(cp.fault_rows[0].asleep && cp.fault_rows[0].slept && cp.fault_rows[0].value_fault);
    // Boot an open-gate plan with `!ready` against the sleeping checkpoint: keeps FIXTURE, pending & slept.
    let open_plan = contract::compile(
        "shape Box\n  label: string\ncomponent App\n  state open = true\n  resource r = feed() when open as shape Box\n  view\n    text `${pending(r) ? \"P\" : \"S\"}|${current(r) ? \"C\" : \"I\"}|${r.label}`\n",
    )
    .unwrap();
    cp.faults = None;
    let mut unready_wake = with_launch_faults(Some(String::new()), || {
        Runner::boot_checkpoint(
            &open_plan,
            PendingFeed {
                ready: false,
                asked: vec![],
            },
            exact_web::host::template::kernel(),
            &cp,
            vec![],
            Default::default(),
            width(600.),
            "/",
        )
        .unwrap()
    });
    let wake_root = exact_web::document::project(&unready_wake, "/")
        .unwrap()
        .root;
    assert!(wake_root.contains("P|I|FIXTURE"), "{wake_root}");
    assert!(unready_wake.data_ref().asked.is_empty());
    unready_wake.data().ready = true;
    unready_wake.data_ready().unwrap();
    assert_eq!(unready_wake.data_ref().asked.len(), 1);
}

#[test]
fn restored_fixture_keeps_fault_origin_after_clearing_live_failure() {
    struct FailLive;
    impl DataSource for FailLive {
        fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::Failed(
                exact_runner::failure::FailureCode::Offline,
                "live down".into(),
                "NET".into(),
            ))
        }
    }
    let plan = contract::compile(
        "component App\n  state open = true\n  resource r = feed() when open as shape string\n  action close\n    open = false\n  view\n    text `${failed(r) ? \"F\" : \"OK\"}:${r}`\n",
    )
    .unwrap();
    let once = "feed\t1\t1\t0\t1\t{\"source\":true,\"answer\":\"FIXTURE\"}\t0";
    let mut rendered = render(&plan, FailLive, once, width(600.));
    rendered
        .runner_mut()
        .changed(ResourceChange::Source("feed"))
        .unwrap();
    assert!(rendered.document().unwrap().root.contains("F:FIXTURE"));

    // Boot from the checkpoint, close the `when` gate to clear the failure, and write a new checkpoint.
    let (mut booted, batch) = drive(rendered.runner(), Says("LIVE"), "", vec![], width(600.));
    assert!(
        batch.contains("{\"op\":\"adopt\",\"adopted\":true}"),
        "{batch}"
    );
    booted.runner_mut().act("close", vec![]).unwrap();
    let next = read_checkpoint(&checkpoint(booted.runner(), "/")).unwrap();
    assert!(
        next.answers.is_empty() && next.fault_rows.len() == 1 && next.fault_rows[0].value_fault,
        "fixture leaked into ordinary answers: {next:?}"
    );

    // Converse: a live value whose refresh failed under `fail source` returns to `answers` once failure clears.
    let mut live_rendered = render(&plan, Says("LIVE"), "", width(600.));
    let armed = exact_runner::agent::handle(
        live_rendered.runner(),
        r#"{"op":"prefer","faults":{"failSource":"feed","times":1}}"#,
    );
    assert!(!armed.contains("error"), "{armed}");
    live_rendered
        .runner_mut()
        .changed(ResourceChange::Source("feed"))
        .unwrap();
    let cp_live = read_checkpoint(&checkpoint(live_rendered.runner(), "/")).unwrap();
    assert!(
        cp_live.answers.is_empty()
            && cp_live.fault_rows.len() == 1
            && !cp_live.fault_rows[0].value_fault
    );
    let (mut live_booted, _) = drive(
        live_rendered.runner(),
        Says("OTHER"),
        "",
        vec![],
        width(600.),
    );
    live_booted.runner_mut().act("close", vec![]).unwrap();
    let next_live = read_checkpoint(&checkpoint(live_booted.runner(), "/")).unwrap();
    assert!(
        next_live.fault_rows.is_empty() && next_live.answers.len() == 1,
        "live value stayed in fault_rows after failure cleared: {next_live:?}"
    );
}

#[test]
fn non_driven_boot_preserves_member_keys_when_discarding_fault_rows() {
    struct Counted(usize);
    impl DataSource for Counted {
        fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
            self.0 += 1;
            Ok(Value::str(if self.0 == 1 { "SECOND" } else { "LIVE" }))
        }
    }
    let plan = contract::compile(
        "component App\n  state items = [\"k1\", \"k2\"]\n  resource rows = feed(\"arg\") for x in items key=x as shape string\n  view\n    text `${match rows.at(0) { case some(v) => v, case none => \"?\" }}|${match rows.at(1) { case some(v) => v, case none => \"?\" }}`\n",
    )
    .unwrap();
    let once = "feed\t1\t1\t0\t1\t{\"source\":true,\"answer\":\"FIXTURE\"}\t0";
    let rendered = render(&plan, Counted(0), once, width(600.));
    assert!(rendered.document().unwrap().root.contains("FIXTURE|SECOND"));

    let plan_bytes = plan.encode();
    let page = checkpoint(rendered.runner(), "/");
    let root = exact_web::document::project(rendered.runner(), "/")
        .unwrap()
        .root;
    let d = digest(&plan_bytes, "/", &page, &root);
    // Non-driven boot discards fault rows, asks `feed` for `k1`, and adopts `SECOND` for `k2`.
    let (host, _) = with_launch_faults(Some(String::new()), || {
        Host::boot_checkpoint(
            &plan_bytes,
            Counted(1),
            &page,
            &d,
            vec![],
            None,
            width(600.),
            "/",
        )
        .unwrap()
    });
    let root = host.document().unwrap().root;
    assert!(root.contains("LIVE|SECOND"), "{root}");
    assert_eq!(host.runner().data_ref().0, 2);
}

#[test]
fn a_fixture_value_whose_live_refresh_overran_preserves_error_code() {
    struct OverrunFeed;
    impl DataSource for OverrunFeed {
        fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::Overrun("turn over budget".into()))
        }
    }
    let plan = contract::compile(
        "component App\n  resource r = feed() as shape string\n  view\n    text r + \"|\" + match failure(r) { case some(f) => f.code + \":\" + f.reason + \":\" + f.message, case none => \"OK\" }\n",
    )
    .unwrap();
    let once = "feed\t1\t1\t0\t1\t{\"source\":true,\"answer\":\"FIXTURE\"}\t0";
    exact_web::link(exact_web_capabilities::ALL);
    let mut rendered = with_launch_faults(Some(once.into()), || {
        let kernel = exact_web::host::template::kernel();
        Runner::boot_at(
            &plan,
            OverrunFeed,
            kernel,
            width(600.),
            "/",
            0.,
            Default::default(),
        )
        .unwrap()
    });
    // Exhaust overrun retries on a live refresh after the one-use fixture answered.
    rendered.changed(ResourceChange::Source("feed")).unwrap();
    while let Some(due) = rendered.reask_due_ms() {
        rendered.advance(due).unwrap();
    }
    let shown = "FIXTURE|error:overrun:turn over budget";
    let root = exact_web::document::project(&rendered, "/").unwrap().root;
    assert!(root.contains(shown), "{root}");

    let parsed = read_checkpoint(&checkpoint(&rendered, "/")).unwrap();
    let failure = &parsed.fault_rows[0].failure.as_ref().unwrap().1;
    assert!(failure.is_overrun() && failure.exposed_code() == "error");

    let (booted, batch) = drive(&rendered, Says("LIVE"), "", vec![], width(600.));
    assert!(
        batch.contains("{\"op\":\"adopt\",\"adopted\":true}"),
        "{batch}"
    );
    let root = booted.document().unwrap().root;
    assert!(root.contains(shown), "{root}");
}

/// A build-time answer for width 600 standing in at 900, whose ask there
/// fails, boots from the checkpoint as the render showed it: current only
/// where its call's arguments are these, `with` aside, and never taken for
/// the source's answer at 600, where it is asked.
#[test]
fn baked_stand_in_failed_at_other_width_keeps_current_after_checkpoint_boot() {
    struct UnreadyFeed {
        ready: bool,
    }
    impl DataSource for UnreadyFeed {
        fn ready(&self) -> bool {
            self.ready
        }
        fn query(&mut self, _: &str, args: &[Value]) -> Result<Value, DataError> {
            Ok(Value::str(&format!("LIVE:{args:?}")))
        }
    }
    let (w600, w900) = (Value::Number(600.0), Value::Number(900.0));
    for (call, baked, asked, current, live) in [
        (
            "feed(vp.width)",
            vec![w600.clone()],
            vec![w900.clone()],
            "I",
            "[Number(600.0)]",
        ),
        (
            "feed(\"a\") with vp.width",
            vec![Value::str("a"), w600],
            vec![Value::str("a"), w900],
            "C",
            "[Str(\"a\"), Number(600.0)]",
        ),
    ] {
        let mut plan = contract::compile(&format!(
            "shape Vp\n  width: number\ncomponent App\n  resource vp = exactViewport() as shape Vp\n  resource r = {call} as shape string\n  view\n    text `${{failed(r) ? \"F\" : \"OK\"}}|${{current(r) ? \"C\" : \"I\"}}|${{r}}`\n",
        ))
        .unwrap();
        let idx = (plan.resources.iter())
            .position(|r| plan.str(r.name) == "r")
            .unwrap();
        let mut builder = exact_plan::builder::PlanBuilder::from_plan(plan);
        let id = exact_plan::ResourcesId(idx as u32);
        builder.set_resource_initial(id, &Value::str("BAKE600"));
        builder.set_resource_initial_args(id, &baked);
        plan = builder.finish().unwrap();

        exact_web::link(exact_web_capabilities::ALL);
        let mut rendered = with_launch_faults(Some(FAIL_FEED_ONCE.into()), || {
            let kernel = exact_web::host::template::kernel();
            let at = width(900.);
            let data = UnreadyFeed { ready: false };
            Runner::boot_at(&plan, data, kernel, at, "/", 0., Default::default()).unwrap()
        });
        rendered.data().ready = true;
        rendered.data_ready().unwrap();
        let shown = format!("F|{current}|BAKE600");
        let before = exact_web::document::project(&rendered, "/").unwrap().root;
        assert!(before.contains(&shown), "{call}: {before}");
        let parsed = read_checkpoint(&checkpoint(&rendered, "/")).unwrap();
        assert_eq!(parsed.fault_rows.len(), 1, "{call}: {parsed:?}");
        assert_eq!(parsed.fault_rows[0].failure.as_ref().unwrap().0, asked);

        for ready in [true, false] {
            let (booted, batch) = drive(&rendered, UnreadyFeed { ready }, "", vec![], width(900.));
            let adopted = batch.contains("{\"op\":\"adopt\",\"adopted\":true}");
            assert!(adopted, "{call} ready={ready}: {batch}");
            let root = booted.document().unwrap().root;
            assert!(root.contains(&shown), "{call} ready={ready}: {root}");
            // At the bake's own width the stand-in is no answer: it is asked.
            let (booted, _) = drive(&rendered, UnreadyFeed { ready }, "", vec![], width(600.));
            let root = booted.document().unwrap().root;
            let want = if ready {
                format!("OK|C|LIVE:{live}")
            } else {
                format!("OK|{current}|BAKE600")
            };
            assert!(root.contains(&want), "{call} ready={ready}: {root}");
        }
    }
}

/// A fault row's standing value still shows, pending, once a new width ends
/// the failure it carried, until its source answers, as on the JS target.
/// `feed(width)`, whose readiness a test sets, recording each width asked.
struct UnreadyByWidth {
    ready: bool,
    asks: Vec<f64>,
}

impl DataSource for UnreadyByWidth {
    fn ready(&self) -> bool {
        self.ready
    }
    fn query(&mut self, _: &str, args: &[Value]) -> Result<Value, DataError> {
        let Value::Number(w) = args[0] else {
            panic!("expected width");
        };
        self.asks.push(w);
        Ok(Value::str(if w == 600.0 { "LIVE" } else { "LIVE900" }))
    }
}

#[test]
fn unready_boot_at_new_width_preserves_standing_live_value_after_clearing_failure() {
    let plan = contract::compile(
        "shape Vp\n  width: number\ncomponent App\n  resource vp = exactViewport() as shape Vp\n  resource r = feed(vp.width) as shape string\n  view\n    text `${pending(r) ? \"P\" : \"S\"}|${failed(r) ? \"F\" : \"OK\"}|${current(r) ? \"C\" : \"I\"}|${r}`\n",
    )
    .unwrap();
    let mut rendered = render(
        &plan,
        UnreadyByWidth {
            ready: true,
            asks: vec![],
        },
        "",
        width(600.),
    );
    assert!(rendered.document().unwrap().root.contains("S|OK|C|LIVE"));
    let armed = exact_runner::agent::handle(
        rendered.runner(),
        r#"{"op":"prefer","faults":{"failSource":"feed","times":1}}"#,
    );
    assert!(!armed.contains("error"), "{armed}");
    rendered
        .runner_mut()
        .changed(ResourceChange::Source("feed"))
        .unwrap();
    assert!(rendered.document().unwrap().root.contains("S|F|C|LIVE"));

    let (mut booted, _) = drive(
        rendered.runner(),
        UnreadyByWidth {
            ready: false,
            asks: vec![],
        },
        "",
        vec![],
        width(900.),
    );
    let root = booted.document().unwrap().root;
    assert!(root.contains("P|OK|I|LIVE"), "{root}");
    assert!(booted.runner().data_ref().asks.is_empty());

    // Another resize before `data_ready()` keeps the standing value too.
    booted.runner_mut().set_viewport(1000., 800.).unwrap();
    let root = booted.document().unwrap().root;
    assert!(root.contains("P|OK|I|LIVE"), "{root}");
    assert!(booted.runner().data_ref().asks.is_empty());

    booted.runner_mut().data().ready = true;
    booted.runner_mut().data_ready().unwrap();
    let root = booted.document().unwrap().root;
    assert!(root.contains("S|OK|C|LIVE900"), "{root}");
    assert_eq!(booted.runner().data_ref().asks, vec![1000.0]);

    // A fault row whose rendered value is a placeholder keeps that placeholder
    // across resizes before its source is ready instead of adopting the bake.
    let mut baked = plan.clone();
    let idx = (baked.resources.iter())
        .position(|r| baked.str(r.name) == "r")
        .unwrap();
    let mut builder = exact_plan::builder::PlanBuilder::from_plan(baked);
    let id = exact_plan::ResourcesId(idx as u32);
    builder.set_resource_initial(id, &Value::str("BAKE"));
    builder.set_resource_initial_args(id, &[Value::Number(900.0)]);
    baked = builder.finish().unwrap();

    let rendered_ph = render(
        &baked,
        UnreadyByWidth {
            ready: true,
            asks: vec![],
        },
        FAIL_FEED_ONCE,
        width(600.),
    );
    assert!(rendered_ph.document().unwrap().root.contains("S|F|I|</"));
    let (mut ph_boot, _) = drive(
        rendered_ph.runner(),
        UnreadyByWidth {
            ready: false,
            asks: vec![],
        },
        "",
        vec![],
        width(600.),
    );
    assert!(ph_boot.document().unwrap().root.contains("S|F|I|</"));
    for w in [900., 1000.] {
        ph_boot.runner_mut().set_viewport(w, 800.).unwrap();
        let root = ph_boot.document().unwrap().root;
        assert!(
            root.contains("P|OK|I|</") && !root.contains("BAKE"),
            "{root}"
        );
        assert!(ph_boot.runner().data_ref().asks.is_empty());
    }
    ph_boot.runner_mut().data().ready = true;
    ph_boot.runner_mut().data_ready().unwrap();
    let root = ph_boot.document().unwrap().root;
    assert!(root.contains("S|OK|C|LIVE900"), "{root}");
    assert_eq!(ph_boot.runner().data_ref().asks, vec![1000.0]);
    assert!(!ph_boot
        .runner()
        .journal()
        .any(|line| line.contains("answered differently from the page's answer")));
}

/// A keyed member's fault row is its key's at a new width, as a declared
/// resource's is: its standing value shows, pending, until its source answers.
#[test]
fn a_keyed_fault_row_keeps_its_standing_value_at_new_arguments() {
    let plan = contract::compile(
        "shape Vp\n  width: number\ncomponent App\n  state items = [\"k\"]\n  resource vp = exactViewport() as shape Vp\n  resource rows = feed(vp.width) for x in items key=x as shape string\n  view\n    text `${pending(rows) ? \"P\" : \"S\"}|${failed(rows) ? \"F\" : \"OK\"}|${match rows.at(0) { case some(v) => v, case none => \"?\" }}`\n",
    )
    .unwrap();
    let source = |ready| UnreadyByWidth {
        ready,
        asks: vec![],
    };
    let mut rendered = render(&plan, source(true), "", width(600.));
    let armed = exact_runner::agent::handle(
        rendered.runner(),
        r#"{"op":"prefer","faults":{"failSource":"feed","times":1}}"#,
    );
    assert!(!armed.contains("error"), "{armed}");
    (rendered.runner_mut())
        .changed(ResourceChange::Source("feed"))
        .unwrap();
    assert!(rendered.document().unwrap().root.contains("S|F|LIVE"));
    let parsed = read_checkpoint(&checkpoint(rendered.runner(), "/")).unwrap();
    assert_eq!(parsed.fault_rows.len(), 1, "{parsed:?}");
    assert!(parsed.fault_rows[0].path.is_some());

    let (mut booted, _) = drive(rendered.runner(), source(false), "", vec![], width(900.));
    let root = booted.document().unwrap().root;
    assert!(root.contains("P|OK|LIVE"), "{root}");
    booted.runner_mut().data().ready = true;
    booted.runner_mut().data_ready().unwrap();
    let root = booted.document().unwrap().root;
    assert!(root.contains("S|OK|LIVE900"), "{root}");
    assert_eq!(booted.runner().data_ref().asks, vec![900.0]);
}

/// A driven Wasm boot checks the carried source rules beside the page's
/// non-source fault table bytes once it accepts the checkpoint's location and
/// logic: a matching over-budget merge is refused, while a stale page or an
/// unreadable checkpoint boots fresh.
#[test]
fn a_driven_wasm_boot_bounds_carried_source_rules_beside_page_faults() {
    struct Rev(&'static str);
    impl DataSource for Rev {
        fn revision(&self) -> Option<&str> {
            Some(self.0)
        }
        fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
            Ok(Value::str("LIVE"))
        }
    }
    let plan = contract::compile(
        "component App\n  resource a = feed() as shape string\n  view\n    text (failed(a) ? \"F\" : a)\n",
    )
    .unwrap();
    let big = "x".repeat(35_000);
    let rule = format!("feed\t1\t1\t0\t1\t{{\"source\":true,\"message\":\"{big}\"}}\t0");
    let rendered = render(&plan, Rev("v1"), &rule, width(600.));
    let plan_bytes = plan.encode();
    let page = checkpoint(rendered.runner(), "/");
    let root = exact_web::document::project(rendered.runner(), "/")
        .unwrap()
        .root;
    let d = digest(&plan_bytes, "/", &page, &root);

    // Matching location and logic: 35 KB source rule + 35,100 page bytes exceeds 64 KiB.
    let over = format!("{d} driven:;35100");
    let err = with_launch_faults(Some(String::new()), || {
        Host::boot_checkpoint(
            &plan_bytes,
            Rev("v1"),
            &page,
            &over,
            vec![],
            None,
            width(600.),
            "/",
        )
        .err()
        .unwrap()
    });
    assert!(format!("{err:?}").contains("64 KiB"), "{err:?}");

    // Stale location or stale logic discards the checkpoint before merging rules.
    let (stale_loc, _) = with_launch_faults(Some(String::new()), || {
        Host::boot_checkpoint(
            &plan_bytes,
            Rev("v1"),
            &page,
            &over,
            vec![],
            None,
            width(600.),
            "/other",
        )
        .unwrap()
    });
    assert!(stale_loc.document().unwrap().root.contains("LIVE"));

    let (stale_logic, _) = with_launch_faults(Some(String::new()), || {
        Host::boot_checkpoint(
            &plan_bytes,
            Rev("v2"),
            &page,
            &over,
            vec![],
            None,
            width(600.),
            "/",
        )
        .unwrap()
    });
    assert!(stale_logic.document().unwrap().root.contains("LIVE"));

    // Within 64 KiB, a matching boot adopts and keeps the carried rule.
    let fits = format!("{d} driven:;100");
    let (ok_host, batch) = with_launch_faults(Some(String::new()), || {
        Host::boot_checkpoint(
            &plan_bytes,
            Rev("v1"),
            &page,
            &fits,
            vec![],
            None,
            width(600.),
            "/",
        )
        .unwrap()
    });
    assert!(batch.contains("\"adopted\":true"), "{batch}");
    assert!(ok_host.document().unwrap().root.contains(">F<"));

    // Unreadable checkpoint `faults` passed through `driven:` logs and boots fresh.
    let bogus =
        r#"{"location":"/","time":0,"logic":null,"answers":[],"pending":[],"faults":"bogus"}"#;
    let (fresh, _) = with_launch_faults(Some(String::new()), || {
        Host::boot_checkpoint(
            &plan_bytes,
            Rev("v1"),
            bogus,
            "d driven:",
            vec![],
            None,
            width(600.),
            "/",
        )
        .unwrap()
    });
    assert!(fresh.document().unwrap().root.contains("LIVE"));
    assert!(fresh
        .runner()
        .journal()
        .any(|line| line.contains("the checkpoint doesn't read")));

    // 2,200 copies of `1e20` expand from ~13 KiB in serde_json to ~48 KiB in JS `JSON.stringify`,
    // exceeding 64 KiB beside a 30,000-byte fetch body on reload.
    let num_plan = contract::compile(
        "component App\n  resource a = feed() as shape number[]\n  view\n    text `${a.length}`\n",
    )
    .unwrap()
    .encode();
    let nums = vec!["1e20"; 2200].join(",");
    let expanded_rule =
        format!("feed\t-\t-\t0\t1\t{{\\\"source\\\":true,\\\"answer\\\":[{nums}]}}\t0\\n");
    let expanded_page = format!(
        r#"{{"location":"/","time":0,"logic":"v1","answers":[],"pending":[],"faults":"{expanded_rule}"}}"#
    );
    let expanded_err = with_launch_faults(Some(String::new()), || {
        Host::boot_checkpoint(
            &num_plan,
            Rev("v1"),
            &expanded_page,
            "d driven:;30100",
            vec![],
            None,
            width(600.),
            "/",
        )
        .err()
        .unwrap()
    });
    assert!(
        format!("{expanded_err:?}").contains("64 KiB"),
        "{expanded_err:?}"
    );
}
