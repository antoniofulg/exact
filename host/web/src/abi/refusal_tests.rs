use super::Bridge;
use exact_runner::{Answer, DataError, DataSource, Request, Store, Value};
use serde_json::{json, Value as Json};

struct Data;
impl DataSource for Data {
    fn query(&mut self, name: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(name.into()))
    }
    fn answer(&mut self, _: &mut Store, _: &str, _: &[Value]) -> Result<Answer, DataError> {
        Ok(Answer::Later(Request::get("https://example.test/pending")))
    }
    fn replacement(&self, _: &[u8], receipt: &str, _: Vec<u8>) -> Result<Self, DataError> {
        if receipt == "activate" {
            Ok(Data)
        } else {
            Err(DataError::Unavailable("invalid replacement".into()))
        }
    }
    fn activate(&mut self) -> Result<(), DataError> {
        Err(DataError::Unavailable("activation failed".into()))
    }
}

fn output<D: DataSource>(bridge: &Bridge<D>, len: u32) -> Json {
    serde_json::from_slice(bridge.output_bytes(len as usize)).unwrap()
}

fn running() -> Bridge<Data> {
    crate::link::link_for_tests();
    let plan = contract::compile(include_str!("../../tests/fixtures/refused-timers.contract"))
        .unwrap()
        .encode();
    let mut bridge = Bridge::new();
    bridge.set_links(crate::HostLinks::ALL);
    bridge.launch_facts.faults = Some(String::new());
    let len = bridge.boot(&plan, Data, 400., 400., "/");
    assert_eq!(output(&bridge, len)["error"], Json::Null);
    bridge
        .host
        .as_mut()
        .unwrap()
        .runner_mut()
        .present_frames(true);
    bridge.advance(10., 0);
    bridge
}

fn preserves_state(refuse: impl FnOnce(&mut Bridge<Data>) -> u32, error: &str) {
    let mut bridge = running();
    check_state(&mut bridge, refuse, error);
}

fn check_state(
    bridge: &mut Bridge<Data>,
    refuse: impl FnOnce(&mut Bridge<Data>) -> u32,
    error: &str,
) {
    let before = output(bridge, bridge.output.len() as u32);
    assert_eq!(before["timer_due_ms"], 1000.);
    assert_eq!(before["frames"], true);
    let len = refuse(bridge);
    let refused = output(bridge, len);
    assert!(
        refused["error"].as_str().is_some_and(|s| s.contains(error)),
        "{refused}"
    );
    assert_eq!(refused["ops"], json!([]), "{refused}");
    for field in ["timers", "timer_due_ms", "frames", "clock"] {
        assert_eq!(refused[field], before[field], "{field}: {refused}");
    }
    let len = bridge.advance(1000., 0);
    assert_eq!(output(bridge, len)["error"], Json::Null);
    assert_eq!(
        bridge.host.as_ref().unwrap().runner().slot("ticks"),
        Some(&Value::Number(1.))
    );
}

macro_rules! invalid_input {
    ($name:ident, $method:ident, $payload:expr, $error:expr) => {
        #[test]
        fn $name() {
            preserves_state(
                |b| {
                    let len = b.input_write($payload);
                    b.$method(len)
                },
                $error,
            );
        }
    };
}

macro_rules! invalid_event {
    ($name:ident, $kind:expr, $error:expr) => {
        #[test]
        fn $name() {
            preserves_state(
                |b| {
                    let len = b.input_write(b"invalid");
                    b.dispatch(0, $kind, len, 500.)
                },
                $error,
            );
        }
    };
}

invalid_event!(invalid_press, 0, "invalid press modifiers");
invalid_event!(invalid_scroll, 13, "invalid scroll");
invalid_event!(invalid_height_release, 15, "invalid height release");
invalid_event!(invalid_transform_geometry, 16, "invalid transform event");
invalid_event!(invalid_transform_release, 17, "invalid transform event");
invalid_event!(invalid_reorder, 18, "invalid reorder event");
invalid_event!(invalid_picked_files, 26, "invalid picked files");
invalid_event!(invalid_checked_change, 24, "invalid checked state");
invalid_event!(invalid_checked_input, 25, "invalid checked state");
invalid_input!(
    invalid_surface_record,
    surface_record,
    b"\xff",
    "surface record: invalid UTF-8"
);
invalid_input!(invalid_topic, changed, b"\xff", "changed: invalid UTF-8");
invalid_input!(
    invalid_place,
    set_place,
    b"en-US",
    "place: expected locale NUL timeZone"
);
invalid_input!(
    invalid_mode_encoding,
    set_mode,
    b"\xff",
    "mode: invalid UTF-8"
);
invalid_input!(
    invalid_mode_pins,
    set_mode,
    b"invalid",
    "mode: write axis=value pins"
);
invalid_input!(rejected_mode_pins, set_mode, b"missing=value", "mode:");
invalid_input!(
    invalid_design_encoding,
    design_rows,
    b"\xff",
    "live: invalid UTF-8"
);
invalid_input!(
    invalid_design_frame,
    design_rows,
    b"invalid",
    "live: not a forma batch or snapshot"
);
invalid_input!(
    invalid_collection_length,
    collection_feedback,
    b"\x01",
    "collection"
);

#[test]
fn explicit_refusal() {
    preserves_state(
        |b| b.refuse("invalid \"module\"\nreplacement"),
        "invalid \"module\"\nreplacement",
    );
}

#[test]
fn failed_fresh_boot() {
    preserves_state(|b| b.boot(&[], Data, 400., 400., "/"), "boot:");
}

#[test]
fn failed_plan_reload() {
    preserves_state(
        |b| {
            b.input_write(&[]);
            b.boot_plan(0, Data, 400., 400., "/")
        },
        "boot:",
    );
}

#[test]
fn invalid_module_lengths() {
    preserves_state(
        |b| b.boot_module([usize::MAX, 1, 0], Data, false),
        "invalid module generation lengths",
    );
}

#[test]
fn invalid_module_receipt_encoding() {
    preserves_state(
        |b| {
            b.input_write(b"\xff");
            b.boot_module([0, 1, 0], Data, false)
        },
        "invalid utf-8",
    );
}

#[test]
fn rejected_module_replacement() {
    preserves_state(
        |b| {
            b.input_write(b"invalid");
            b.boot_module([0, 7, 0], Data, false)
        },
        "invalid replacement",
    );
}

#[test]
fn failed_module_activation() {
    preserves_state(
        |b| {
            b.input_write(b"activate");
            b.boot_module([0, 8, 0], Data, false)
        },
        "activation failed",
    );
}

#[test]
fn module_replacement_while_pending() {
    let mut bridge = running();
    let kernel = bridge.host.as_ref().unwrap().runner().kernel();
    let view = kernel
        .node_by_key(kernel.find_by_test_id("fetch")[0])
        .unwrap()
        .id;
    bridge.dispatch(view, 0, 0, 10.);
    assert!(bridge.host.as_ref().unwrap().runner().has_pending());
    check_state(
        &mut bridge,
        |b| b.boot_module([0, 0, 0], Data, false),
        "module replacement waits for in-flight requests",
    );
}

#[test]
fn refusal_before_boot_has_no_wake() {
    let mut bridge = Bridge::<Data>::new();
    let len = bridge.refuse("not booted");
    let refused = output(&bridge, len);
    assert_eq!(refused["ops"], json!([]));
    assert_eq!(refused["timers"], false);
    assert!(refused["timer_due_ms"].is_null());
    assert_ne!(refused["frames"], true);
}

#[test]
fn generation_and_epoch_continue_across_plan_replacement_and_fresh_boot() {
    crate::link::link_for_tests();
    let a = contract::compile("component App\n  view\n    text \"A\"\n")
        .unwrap()
        .encode();
    let b = contract::compile("component App\n  view\n    text \"B\"\n")
        .unwrap()
        .encode();
    let mut bridge = Bridge::new();
    let mut previous = 0;
    for (i, plan) in [&a, &b, &a, &a].into_iter().enumerate() {
        let len = if i == 0 || i == 3 {
            bridge.boot(plan, Data, 400., 400., "/")
        } else {
            bridge.input_write(plan);
            bridge.boot_plan(plan.len(), Data, 400., 400., "/")
        };
        assert_eq!(output(&bridge, len)["error"], Json::Null);
        let runner = bridge.host.as_ref().unwrap().runner();
        assert_eq!(runner.generation(), i as u64 + 1);
        assert!(runner.kernel().epoch() > previous);
        previous = runner.kernel().epoch();
    }
    let page = crate::document::checkpoint(bridge.host.as_ref().unwrap().runner(), "/");
    for (index, page) in [page, "invalid checkpoint".into()].into_iter().enumerate() {
        bridge.checkpoint = Some(("digest".into(), page));
        let len = bridge.boot(&a, Data, 400., 400., "/");
        assert_eq!(output(&bridge, len)["error"], Json::Null);
        let runner = bridge.host.as_ref().unwrap().runner();
        assert_eq!(runner.generation(), index as u64 + 5);
        assert!(runner.kernel().epoch() > previous);
        previous = runner.kernel().epoch();
    }
}

// A person's act is the same event to the decoder's checks (LLP 1123 D6): an
// invalid one is refused before the clock moves.
invalid_event!(
    invalid_marked_height_release,
    15 | exact_runner::Event::ACT_KIND,
    "invalid height release"
);

/// The marked form of a plain change is a change, not an unknown kind (LLP 1123 D6).
#[test]
fn a_marked_change_is_a_change() {
    let mut bridge = running();
    let len = bridge.input_write(b"x");
    let n = bridge.dispatch(0, 1 | exact_runner::Event::ACT_KIND, len, 500.);
    let out = output(&bridge, n);
    let error = out["error"].as_str().unwrap_or("");
    assert!(!error.contains("unknown event kind"), "{out}");
}

/// The web host's own check reads a marked typed event as the same event: a
/// marked height release out of range is refused before the clock moves.
#[test]
fn the_hosts_check_refuses_a_marked_typed_event_before_the_clock_moves() {
    let mut bridge = running();
    let before = bridge.host.as_ref().unwrap().runner().now_ms();
    let release = exact_runner::Event::HeightRelease {
        height: 1e40,
        velocity: 0.,
    };
    let host = bridge.host.as_mut().unwrap();
    let batch = host.dispatch_at(0, exact_runner::Event::Act(Box::new(release)), 5000.);
    assert!(batch.contains("invalid height release"), "{batch}");
    assert_eq!(bridge.host.as_ref().unwrap().runner().now_ms(), before);
}

#[test]
fn wasm_agent_refuses_source_holds_before_changing_state() {
    let mut b = running();
    let table = |b: &Bridge<Data>| b.host.as_ref().unwrap().runner().faults().json();
    for (v, k) in [("hold", r"hold\u0053ource"), ("release", "releaseSource")] {
        let req = format!(
            r#"{{"\u006fp":"prefer","op":"settle","faults":{{"{k}":"feed","dropStream":""}}}}"#
        );
        let (was, n) = (table(&b), b.input_write(req.as_bytes()));
        let out = b.agent(n);
        let r = output(&b, out);
        assert!(r["error"] == format!("{v} source is unavailable on this host"));
        assert!(r["ops"].is_null() && r["generation"].is_number() && table(&b) == was);
    }
}

#[test]
fn wasm_advance_reports_needs_apply_for_buffered_answer_source_with_change_task() {
    crate::link::link_for_tests();
    let src = "component App\n  state applied = 0\n  resource n = feed(\"n\") as shape number\n  action apply\n    applied = n\n  task react key=n\n    change(apply)\n  view\n    text `${n}:${applied}`\n";
    let plan = contract::compile(src).unwrap().encode();
    let mut b = Bridge::new();
    b.set_links(crate::HostLinks::ALL);
    b.launch_facts.faults = Some(String::new());
    let len = b.boot(&plan, Data, 400., 400., "/");
    assert_eq!(output(&b, len)["error"], Json::Null);
    let _ = b.advance(0., 2);

    let q = r#"{"op":"prefer","faults":{"answerSource":"feed","value":5}}"#;
    let n = b.input_write(q.as_bytes());
    let out = b.agent(n);
    assert!(output(&b, out)["error"].is_null());

    let n1 = b.advance(0., 2);
    let b1 = output(&b, n1);
    assert_eq!(b1["needsApply"], true, "{b1}");
    assert_eq!(b1["timer_due_ms"], 0.0, "{b1}");
    assert_eq!(
        b.host.as_ref().unwrap().runner().slot("applied"),
        Some(&Value::Number(0.0))
    );
    let n2 = b.advance(0., 2);
    let b2 = output(&b, n2);
    assert_eq!(b2["needsApply"], true, "{b2}");
    assert_eq!(
        b.host.as_ref().unwrap().runner().slot("applied"),
        Some(&Value::Number(5.0))
    );
    let n3 = b.advance(0., 2);
    let b3 = output(&b, n3);
    assert!(b3["needsApply"].is_null(), "{b3}");
}

#[test]
fn wasm_request_active_excludes_superseded_post_from_clock_waits_until_settlement() {
    struct PostData {
        keeps_post: bool,
    }
    impl DataSource for PostData {
        fn query(&mut self, name: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(name.into()))
        }
        fn answer(&mut self, _: &mut Store, _: &str, _: &[Value]) -> Result<Answer, DataError> {
            let mut request = Request::post_json("https://example.test/post", "{}");
            request.fetch = Some(1);
            Ok(Answer::Later(request))
        }
        fn keep_sent(
            &mut self,
            _: &Store,
            let_go: &[exact_runner::InFlight<'_>],
            _: bool,
        ) -> Vec<Option<u64>> {
            let_go
                .iter()
                .map(|_| self.keeps_post.then_some(77))
                .collect()
        }
        fn replacement(&self, _: &[u8], _: &str, _: Vec<u8>) -> Result<Self, DataError> {
            Ok(Self {
                keeps_post: self.keeps_post,
            })
        }
    }

    crate::link::link_for_tests();
    let src =
        "component App\n  resource n = feed(\"n\") as shape number\n  view\n    text `${n}`\n";
    let plan = contract::compile(src).unwrap().encode();
    let mut swap_input = plan.clone();
    swap_input.extend_from_slice(b"module");
    for keeps_post in [false, true] {
        let mut b = Bridge::new();
        b.set_links(crate::HostLinks::ALL);
        b.launch_facts.faults = Some(String::new());
        let len = b.boot(&plan, PostData { keeps_post }, 400., 400., "/");
        assert_eq!(output(&b, len)["error"], Json::Null);
        let ticket = b.host.as_ref().unwrap().runner().in_flight()[0].1;
        assert_eq!(b.request_active(ticket as f64), 1);
        assert_eq!(b.requests_pending(), 1);

        let q = r#"{"op":"prefer","faults":{"answerSource":"feed","value":5}}"#;
        let n = b.input_write(q.as_bytes());
        let out = b.agent(n);
        assert!(output(&b, out)["error"].is_null());

        // Before settlement: transport stays held (`holds == true`), `request_active`
        // reports transport-only (`2`), `requests_pending` reports replacement-only (`2`)
        // so clocks apply `answerSource` first while non-forced module swaps still wait.
        assert!(b.host.as_ref().unwrap().runner().holds(ticket));
        assert_eq!(
            b.request_active(ticket as f64),
            2,
            "keeps_post={keeps_post}"
        );
        assert_eq!(b.requests_pending(), 2, "keeps_post={keeps_post}");
        b.input_write(&swap_input);
        let refused = b.boot_module([plan.len(), 0, 6], PostData { keeps_post }, false);
        assert!(
            output(&b, refused)["error"]
                .as_str()
                .unwrap_or_default()
                .contains("in-flight requests"),
            "keeps_post={keeps_post}: non-forced swap must wait until settlement decides POST ownership"
        );
        assert_eq!(b.request_active(ticket as f64), 2);

        let settled = b.advance(0., 2);
        assert_eq!(output(&b, settled)["error"], Json::Null);
        assert_eq!(
            b.host.as_ref().unwrap().runner().resource("n"),
            Some(&Value::Number(5.0))
        );
        if keeps_post {
            assert_eq!(b.request_active(ticket as f64), 1);
            assert_eq!(b.requests_pending(), 1);
            b.input_write(&swap_input);
            let still_refused = b.boot_module([plan.len(), 0, 6], PostData { keeps_post }, false);
            assert!(output(&b, still_refused)["error"]
                .as_str()
                .unwrap_or_default()
                .contains("in-flight requests"));
        } else {
            assert_eq!(b.request_active(ticket as f64), 0);
            assert_eq!(b.requests_pending(), 0);
            b.input_write(&swap_input);
            let swapped = b.boot_module([plan.len(), 0, 6], PostData { keeps_post }, false);
            assert_eq!(output(&b, swapped)["error"], Json::Null);
        }
    }
}

#[test]
fn document_scroll_by_boots_and_reloads() {
    struct Ready;
    impl DataSource for Ready {
        fn query(&mut self, name: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(name.into()))
        }
        fn replacement(&self, _: &[u8], _: &str, _: Vec<u8>) -> Result<Self, DataError> {
            Ok(Ready)
        }
    }
    crate::link::link_for_tests();
    let doc = contract::compile(
        "component App\n  action down\n    scrollBy(0, 200)\n  view\n    button \"Down\" press=down\n",
    )
    .unwrap()
    .encode();
    let mut bridge = Bridge::new();
    let len = bridge.boot(&doc, Ready, 400., 400., "/");
    let batch = output(&bridge, len);
    assert_eq!(batch["error"], Json::Null, "{batch}");

    let generation = bridge.host.as_ref().unwrap().runner().generation();
    let in_len = bridge.input_write(&doc);
    let len = bridge.boot_plan(in_len, Ready, 400., 400., "/");
    assert_eq!(output(&bridge, len)["error"], Json::Null);
    assert_eq!(
        bridge.host.as_ref().unwrap().runner().generation(),
        generation + 1
    );

    let mut payload = doc.clone();
    let receipt = b"{}";
    let module = b"mod";
    payload.extend_from_slice(receipt);
    payload.extend_from_slice(module);
    bridge.input_write(&payload);
    let len = bridge.boot_module([doc.len(), receipt.len(), module.len()], Ready, true);
    assert_eq!(output(&bridge, len)["error"], Json::Null);
    assert_eq!(
        bridge.host.as_ref().unwrap().runner().generation(),
        generation + 2
    );

    let page = crate::document::checkpoint(bridge.host.as_ref().unwrap().runner(), "/");
    bridge.checkpoint = Some(("digest".into(), page));
    let len = bridge.boot(&doc, Ready, 400., 400., "/");
    assert_eq!(output(&bridge, len)["error"], Json::Null);
    assert_eq!(
        bridge.host.as_ref().unwrap().runner().generation(),
        generation + 3
    );
}

#[test]
fn a_keyed_reveal_after_a_relative_scroll_waits_for_the_browser() {
    crate::link::link_for_tests();
    let plan = contract::compile(
        r#"component App
  state armed = false
  state listId = "list"
  task delayedScroll when armed
    after(10, moveList)
  task delayedReveal when armed
    after(11, revealLaterRow)
  task delayedRename when armed
    after(12, rename)
  action schedule
    armed = true
  action go
    moveList()
    revealRow()
  action moveList
    scrollBy("list", 0, 100)
  action revealRow
    scrollIntoView("list", 40)
  action revealLaterRow
    scrollIntoView("list", 50)
  action rename
    listId = "renamed"
  view
    column
      button "Go" testId="go" press=go
      button "Schedule" testId="schedule" press=schedule
      list id=listId virtualized=true height=100 estimated-item-height=40
        for n in range(100) key=n
          text n.toString() height=40
"#,
    )
    .unwrap()
    .encode();
    let mut bridge = Bridge::new();
    let len = bridge.boot(&plan, Data, 400., 400., "/");
    assert_eq!(output(&bridge, len)["error"], Json::Null);
    let runner = bridge.host.as_ref().unwrap().runner();
    let kernel = runner.kernel();
    let button = |test_id| {
        kernel
            .node_by_key(kernel.find_by_test_id(test_id)[0])
            .unwrap()
            .id
    };
    let (button, schedule) = (button("go"), button("schedule"));
    let len = bridge.dispatch(button, 0, 0, 0.);
    let batch = output(&bridge, len);
    assert_eq!(batch["error"], Json::Null);
    let commands: Vec<_> = batch["ops"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|op| op["op"] == "command")
        .collect();
    assert_eq!(commands.len(), 2, "{batch}");
    assert_eq!(commands[0]["name"], "scrollBy");
    assert_eq!(commands[1]["name"], "scrollIntoViewRow");
    assert_eq!(
        bridge.host.as_ref().unwrap().runner().into_view_json(),
        "[]"
    );

    let len = bridge.input_write(commands[1]["args"][0].as_str().unwrap().as_bytes());
    let reply_len = bridge.into_view(0, len);
    let reply = output(&bridge, reply_len);
    assert_eq!(reply["error"], Json::Null, "{reply}");
    assert!(
        reply["ops"].as_array().unwrap().iter().any(|op| {
            op["op"] == "collections" && op["items"][0]["correction"]["offset"] == 1600
        }),
        "{reply}"
    );

    let len = bridge.dispatch(schedule, 0, 0, 0.);
    assert_eq!(output(&bridge, len)["error"], Json::Null);
    let len = bridge.advance(20., 0);
    let batch = output(&bridge, len);
    assert_eq!(batch["error"], Json::Null);
    let commands: Vec<_> = batch["ops"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|op| op["op"] == "command")
        .collect();
    assert_eq!(commands.len(), 2, "{batch}");
    assert_eq!(commands[0]["name"], "scrollBy");
    assert_eq!(commands[1]["name"], "scrollIntoViewRow");
    let len = bridge.input_write(commands[1]["args"][0].as_str().unwrap().as_bytes());
    let reply_len = bridge.into_view(0, len);
    let reply = output(&bridge, reply_len);
    assert_eq!(reply["error"], Json::Null, "{reply}");
    assert!(
        reply["ops"].as_array().unwrap().iter().any(|op| {
            op["op"] == "collections" && op["items"][0]["correction"]["offset"] == 2000
        }),
        "{reply}"
    );
}

#[test]
fn compositionstart_and_compositionend_dispatch_through_web_abi() {
    crate::link::link_for_tests();
    let plan = contract::compile(
        r#"component App
  state log = ""
  action s(v: string)
    log = `${log}[s:${v}]`
  action e(v: string)
    log = `${log}[e:${v}]`
  view
    column
      input testId="field" value="" compositionstart=s compositionend=e
      text log testId="log"
"#,
    )
    .unwrap()
    .encode();
    let mut bridge = Bridge::new();
    let len = bridge.boot(&plan, Data, 400., 400., "/");
    let boot = output(&bridge, len);
    assert_eq!(boot["error"], Json::Null);
    let field_op = boot["ops"]
        .as_array()
        .unwrap()
        .iter()
        .find(|op| op["op"] == "create" && op["tag"] == "input")
        .unwrap();
    let handlers: Vec<&str> = field_op["handlers"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Json::as_str)
        .collect();
    assert_eq!(handlers, ["compositionstart", "compositionend"]);
    let view = field_op["id"].as_u64().unwrap() as u32;
    let n = bridge.input_write("seed".as_bytes());
    let len = bridge.dispatch(view, 74, n, 10.);
    assert_eq!(output(&bridge, len)["error"], Json::Null);
    let n = bridge.input_write("seed日".as_bytes());
    let len = bridge.dispatch(view, 75, n, 20.);
    let done = output(&bridge, len);
    assert_eq!(done["error"], Json::Null);
    let log_text = done["ops"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|op| op["set"]["text"].as_str());
    assert_eq!(log_text, Some("[s:seed][e:seed日]"));
}
