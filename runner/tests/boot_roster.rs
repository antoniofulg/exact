//! Boot extension roster routing and compiled-value decline (LLP 1133 D7, #3361).
use exact_kernel::{Kernel, NodeType, PropId};
use exact_plan::{
    asm::Asm, builder::PlanBuilder, BindingKind, BindingsRow, MutationMode, Opcode, Plan,
    RegionKind, TypeKind, TypesId,
};
use exact_runner::time::{launching_with, Launch};
use exact_runner::{
    Answer, DataError, DataSource, Dispatch, Outcome, Reply, Response, Runner, Store, Value, Work,
};
use serde_json::{json, Value as Json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

struct StubData {
    ready: Arc<AtomicBool>,
    fail_queries: Arc<AtomicBool>,
    fail_activate: Arc<AtomicBool>,
    save_answer: &'static str,
    sends: Arc<Mutex<Vec<String>>>,
}

impl StubData {
    fn ready() -> Self {
        Self {
            ready: Arc::new(AtomicBool::new(true)),
            fail_queries: Arc::new(AtomicBool::new(false)),
            fail_activate: Arc::new(AtomicBool::new(false)),
            save_answer: "wrote",
            sends: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn unready() -> Self {
        Self {
            ready: Arc::new(AtomicBool::new(false)),
            fail_queries: Arc::new(AtomicBool::new(false)),
            fail_activate: Arc::new(AtomicBool::new(false)),
            save_answer: "wrote",
            sends: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl DataSource for StubData {
    fn ready(&self) -> bool {
        self.ready.load(Ordering::Relaxed)
    }

    fn activate(&mut self) -> Result<(), DataError> {
        if self.fail_activate.load(Ordering::Relaxed) {
            return Err(DataError::Unavailable("activation failed".into()));
        }
        self.ready.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        if self.fail_queries.load(Ordering::Relaxed) {
            return Err(DataError::Unavailable(format!(
                "{source}: activation failed"
            )));
        }
        Ok(Value::str("ok"))
    }

    fn answer(&mut self, _: &mut Store, source: &str, _: &[Value]) -> Result<Answer, DataError> {
        if source == "saveItem" {
            self.sends.lock().unwrap().push(source.to_owned());
            return Ok(Answer::Now(Value::str(self.save_answer)));
        }
        if self.fail_queries.load(Ordering::Relaxed) {
            return Err(DataError::Unavailable(format!(
                "{source}: activation failed"
            )));
        }
        Ok(Answer::Now(Value::str("ok")))
    }

    fn grants(&self) -> &str {
        "device.local-auth purpose.lock\n"
    }
}

fn json_outcome(value: &Json) -> Outcome {
    Outcome::Response(Response {
        status: 200,
        headers: Vec::new(),
        body: value.to_string().into_bytes(),
    })
}

fn enum_ty(b: &mut PlanBuilder, name: &str, members: &[&str]) -> TypesId {
    let owned: Vec<String> = members.iter().map(|m| (*m).to_owned()).collect();
    b.named_string_enum(name, &owned)
}

fn substitute_status() -> Value {
    Value::record(vec![
        Value::Bool(true),
        Value::str("faceID"),
        Value::str("prompt"),
        Value::NONE,
    ])
}

fn local_auth_plan(with_compiled_initial: bool) -> Plan {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let boolean = b.primitive(TypeKind::Bool);
    let number = b.primitive(TypeKind::Number);
    let string = b.primitive(TypeKind::String);
    let state_enum = enum_ty(
        &mut b,
        "AuthState",
        &["unknown", "granted", "prompt", "denied"],
    );
    let bio_enum = enum_ty(&mut b, "Biometry", &["none", "faceID", "other"]);
    let android_status = b.record("AndroidLocalAuthStatus", &[("label", string)]);
    let opt_android_status = b.option(android_status);
    let status_ty = b.record(
        "LocalAuthStatus",
        &[
            ("available", boolean),
            ("biometry", bio_enum),
            ("state", state_enum),
            ("android", opt_android_status),
        ],
    );
    let auth_ty = b.record("LocalAuthentication", &[("timestamp", number)]);
    let opt_auth_ty = b.option(auth_ty);

    let status_source = b.source("localAuthStatus", &[], status_ty);
    b.module(
        status_source,
        ("local-auth", "@exact/local-auth"),
        "localAuthStatus",
        false,
        true,
        "never",
        "",
        &json!({
            "default": {
                "available": true,
                "biometry": "faceID",
                "state": "prompt"
            },
            "permission": {
                "name": "local-auth",
                "status": "localAuthStatus",
                "field": "state",
                "denied": "PERMISSION_DENIED"
            }
        })
        .to_string(),
    );

    let auth_source = b.source("authenticate", &[], auth_ty);
    b.module(
        auth_source,
        ("local-auth", "@exact/local-auth"),
        "authenticate",
        true,
        false,
        "never",
        "",
        &json!({
            "check": {
                "ticket": "presence",
                "allow": {},
                "cancel": "USER_CANCEL"
            },
            "fill": { "timestamp": "now" },
            "permission": {
                "name": "local-auth",
                "status": "localAuthStatus",
                "field": "state",
                "denied": "PERMISSION_DENIED",
                "asks": { "biometry": "faceID" }
            }
        })
        .to_string(),
    );

    // Compiled substitute answer (as a build bakes today): prompt/faceID, android: none.
    let compiled = substitute_status();
    b.resource(
        "status",
        "localAuthStatus",
        &[],
        status_ty,
        with_compiled_initial.then_some(&compiled),
    );

    let none = b.constant(&Value::NONE);
    let checked_slot = b.slot("checked", opt_auth_ty, none);
    let checked_mut = b.mutation("checked", checked_slot, auth_ty);
    let auth_name = b.str("authenticate");
    let mut body = Asm::new();
    body.send(checked_mut, auth_name, 0);
    let body = b.code(body);
    b.action("check", &[], &[checked_slot], body);

    b.node(NodeType::View as u8, None, None, 0, &[], &[], None);
    b.finish().unwrap()
}

fn pump(r: &mut Runner<StubData>) {
    for _ in 0..8 {
        let requests = r.take_requests();
        let announced = r.apply_announced().0;
        if requests.is_empty() && announced.is_empty() {
            return;
        }
        for out in requests {
            let outcome = match r.native_work(&out.request) {
                Dispatch::Run(Work::Now(work)) => work(),
                Dispatch::Run(Work::Later(work)) => {
                    let slot = Arc::new(Mutex::new(None));
                    let writer = slot.clone();
                    work(Reply::new(move |o| *writer.lock().unwrap() = Some(o)));
                    let outcome = slot.lock().unwrap().take().expect("fixture replied");
                    outcome
                }
                _ => continue,
            };
            let _ = r.fulfill(out.ticket, outcome);
        }
    }
}

fn install_local_auth_handler(r: &Runner<StubData>) -> Arc<Mutex<Vec<Json>>> {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    r.native_slot()
        .host_packages(Some(Arc::new(move |body, reply| {
            let req: Json = serde_json::from_slice(&body).unwrap();
            let answer = if req.get("send").and_then(Json::as_str) == Some("authenticate") {
                json!({ "timestamp": 42 })
            } else {
                json!({
                    "available": true,
                    "biometry": "other",
                    "state": "granted",
                    "android": { "label": "Fingerprint" }
                })
            };
            seen.lock().unwrap().push(req);
            reply.send(json_outcome(&answer));
        })));
    calls
}

#[test]
fn boot_roster_declines_compiled_local_auth_status_and_reads_bound_implementation_once() {
    let plan = local_auth_plan(true);
    let launch = Launch {
        module_target: Some("android"),
        bound_extensions: vec!["local-auth".into()],
        ..Launch::NONE
    };
    let mut r = launching_with(launch, || {
        Runner::boot(
            plan,
            StubData::ready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });

    // First frame shows pending placeholder (unknown / none / android: none), never the compiled value.
    assert!(
        r.has_pending(),
        "status must be pending before Android answers"
    );
    let first = r.resource("status").expect("placeholder shown");
    assert_eq!(
        *first,
        Value::record(vec![
            Value::Bool(false),
            Value::str("none"),
            Value::str("unknown"),
            Value::NONE,
        ]),
        "compiled substitute value must be declined when routed to Real"
    );

    let calls = install_local_auth_handler(&r);
    pump(&mut r);

    let recorded = calls.lock().unwrap();
    let reads: Vec<&Json> = recorded
        .iter()
        .filter(|c| c.get("source").and_then(Json::as_str) == Some("localAuthStatus"))
        .collect();
    assert_eq!(
        reads.len(),
        1,
        "expected exactly one implementation read: {recorded:?}"
    );
    let settled = r.resource("status").expect("settled status");
    assert_eq!(
        *settled,
        Value::record(vec![
            Value::Bool(true),
            Value::str("other"),
            Value::str("granted"),
            Value::some(Value::record(vec![Value::str("Fingerprint")])),
        ]),
        "first settled value must be Android's with the android field"
    );
}

#[test]
fn boot_roster_resolves_first_turn_authenticate_send_once() {
    let plan = local_auth_plan(true);
    let launch = Launch {
        module_target: Some("android"),
        bound_extensions: vec!["local-auth".into()],
        ..Launch::NONE
    };
    let mut r = launching_with(launch, || {
        Runner::boot(
            plan,
            StubData::ready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    let calls = install_local_auth_handler(&r);

    // Send authenticate in the first turn before post-boot bind_extensions.
    r.act("check", Vec::new()).unwrap();
    assert!(
        r.device_holds().is_empty(),
        "must not park a substitute hold when boot already routed local-auth: {:?}",
        r.device_holds()
    );
    pump(&mut r);

    // Post-boot bind must not replay the send or issue a second status read.
    r.bind_extensions(&["local-auth"], &[]);
    pump(&mut r);

    let recorded = calls.lock().unwrap();
    let sends: Vec<&Json> = recorded
        .iter()
        .filter(|c| c.get("send").and_then(Json::as_str) == Some("authenticate"))
        .collect();
    assert_eq!(sends.len(), 1, "expected authenticate once: {recorded:?}");
    let reads: Vec<&Json> = recorded
        .iter()
        .filter(|c| c.get("source").and_then(Json::as_str) == Some("localAuthStatus"))
        .collect();
    assert_eq!(reads.len(), 1, "expected one status read: {recorded:?}");
    assert_eq!(
        r.slot("checked"),
        Some(&Value::some(Value::record(vec![Value::Number(42.0)])))
    );
}

#[test]
fn boot_roster_substitute_rows_answer_synchronously_without_adopting_stale_initial() {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let number = b.primitive(TypeKind::Number);
    let string = b.primitive(TypeKind::String);

    let battery_src = b.source("getBattery", &[], number);
    b.module(
        battery_src,
        ("device", "@exact/device"),
        "getBattery",
        false,
        false,
        "never",
        "",
        &json!({ "default": 0.5 }).to_string(),
    );
    let web_only_src = b.source("webOnly", &[], string);
    b.module(
        web_only_src,
        ("local-auth", "@exact/local-auth"),
        "webOnly",
        false,
        false,
        "never",
        "",
        &json!({ "default": "sub", "implementationTargets": ["web"] }).to_string(),
    );
    let runner_kept_src = b.source("activeCalls", &[], string);
    b.module(
        runner_kept_src,
        ("voip", "@exact/voip"),
        "activeCalls",
        false,
        false,
        "never",
        "",
        &json!({ "runner": true, "listed": { "state": "calls" }, "default": "none" }).to_string(),
    );

    b.resource(
        "battery",
        "getBattery",
        &[],
        number,
        Some(&Value::Number(0.85)),
    );
    b.resource(
        "web",
        "webOnly",
        &[],
        string,
        Some(&Value::str("baked-web")),
    );
    b.resource(
        "calls",
        "activeCalls",
        &[],
        string,
        Some(&Value::str("baked-calls")),
    );
    b.node(NodeType::View as u8, None, None, 0, &[], &[], None);

    let launch = Launch {
        module_target: Some("android"),
        bound_extensions: vec!["local-auth".into(), "voip".into()],
        ..Launch::NONE
    };
    let r = launching_with(launch, || {
        Runner::boot(
            b.finish().unwrap(),
            StubData::ready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });

    assert!(
        !r.has_pending(),
        "boot-roster substitute rows must settle synchronously from their substitute"
    );
    assert_eq!(r.resource("battery"), Some(&Value::Number(0.5)));
    assert_eq!(r.resource("web"), Some(&Value::str("sub")));
    // Runner-kept `listed` starts empty rather than adopting stale compiled `"baked-calls"`.
    assert_eq!(r.resource("calls"), Some(&Value::str("")));
}

#[test]
fn queued_write_after_failed_activation_does_not_run() {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let string = b.primitive(TypeKind::String);
    let opt_string = b.option(string);
    let status_src = b.source("localAuthStatus", &[], string);
    b.module(
        status_src,
        ("local-auth", "@exact/local-auth"),
        "localAuthStatus",
        false,
        true,
        "never",
        "",
        &json!({ "default": "prompt" }).to_string(),
    );
    b.resource(
        "status",
        "localAuthStatus",
        &[],
        string,
        Some(&Value::str("prompt")),
    );
    b.resource("item", "loadItem", &[], string, Some(&Value::str("baked")));

    let none = b.constant(&Value::NONE);
    let slot = b.slot("saved", opt_string, none);
    let m = b.mutation("saved", slot, string);
    b.set_mutation_mode(m, MutationMode::Queue);
    let write_name = b.str("saveItem");
    let mut body = Asm::new();
    body.send(m, write_name, 0);
    let body = b.code(body);
    b.action("save", &[], &[slot], body);
    b.node(NodeType::View as u8, None, None, 0, &[], &[], None);

    let data = StubData::unready();
    data.fail_activate.store(true, Ordering::Relaxed);
    let sends = data.sends.clone();
    let launch = Launch {
        module_target: Some("android"),
        bound_extensions: vec!["local-auth".into()],
        ..Launch::NONE
    };
    let mut r = launching_with(launch, || {
        Runner::boot(
            b.finish().unwrap(),
            data,
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });

    // Queue a write before activation, then bind and fail data-source activation.
    r.act("save", Vec::new()).unwrap();
    assert_eq!(r.queued(), vec![("saved".to_owned(), 1)]);
    r.bind_extensions(&["local-auth"], &[]);
    r.release_modules();
    assert!(
        sends.lock().unwrap().is_empty(),
        "bind must not deliver queued write before ready"
    );

    assert!(r.data().activate().is_err());
    assert!(r.data_ready().unwrap().is_none());
    r.advance(0.0).unwrap();
    assert!(
        sends.lock().unwrap().is_empty(),
        "queued write must not run when activation failed"
    );
    assert_eq!(r.queued(), vec![("saved".to_owned(), 1)]);
}

#[test]
fn deferred_send_for_unready_source_or_held_modules_is_not_delivered_prematurely() {
    // Part A: send deferred because data source is not ready, even with boot roster + bind.
    let plan = local_auth_plan(true);
    let launch = Launch {
        module_target: Some("android"),
        bound_extensions: vec!["local-auth".into()],
        ..Launch::NONE
    };
    let mut r = launching_with(launch, || {
        Runner::boot(
            plan,
            StubData::unready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    let calls = install_local_auth_handler(&r);
    r.act("check", Vec::new()).unwrap();
    r.bind_extensions(&["local-auth"], &[]);
    pump(&mut r);
    {
        let recorded = calls.lock().unwrap();
        assert!(
            recorded.is_empty(),
            "deferred send must not be delivered before data_ready: {recorded:?}"
        );
    }

    // Part B: send deferred under hold_modules (no boot roster, Apple path) stays held until bind.
    let mut r_apple = Runner::boot(
        local_auth_plan(true),
        StubData::ready(),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    r_apple.set_module_target("ios");
    let apple_calls = install_local_auth_handler(&r_apple);
    r_apple.hold_modules();
    r_apple.act("check", Vec::new()).unwrap();
    pump(&mut r_apple);
    assert!(
        apple_calls.lock().unwrap().is_empty(),
        "held module send must not be delivered while modules are held"
    );
    assert!(r_apple.device_holds().is_empty());
}

#[test]
fn boot_roster_and_post_boot_bind_issue_one_read_between_them() {
    let plan = local_auth_plan(true);
    let launch = Launch {
        module_target: Some("android"),
        bound_extensions: vec!["local-auth".into()],
        ..Launch::NONE
    };
    let mut r = launching_with(launch, || {
        Runner::boot(
            plan,
            StubData::ready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    let calls = install_local_auth_handler(&r);
    pump(&mut r);
    assert_eq!(calls.lock().unwrap().len(), 1);

    // Post-boot bind with the same roster: other effects run (journal line), no second read.
    r.bind_extensions(&["local-auth"], &[]);
    let (applied, err) = r.apply_announced();
    assert!(err.is_none());
    assert!(
        applied.is_empty(),
        "boot-routed row must not be re-announced: {applied:?}"
    );
    pump(&mut r);
    assert_eq!(
        calls.lock().unwrap().len(),
        1,
        "boot and post-boot bind must issue one read total"
    );
    let logs = exact_runner::agent::handle(&r, r#"{"op":"logs"}"#);
    assert!(logs.contains("modules bound here: local-auth"), "{logs}");
}

#[test]
fn second_bind_with_same_roster_announces_as_origin_main() {
    let plan = local_auth_plan(true);
    let launch = Launch {
        module_target: Some("android"),
        bound_extensions: vec!["local-auth".into()],
        ..Launch::NONE
    };
    let mut r = launching_with(launch, || {
        Runner::boot(
            plan,
            StubData::ready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    let calls = install_local_auth_handler(&r);
    pump(&mut r);
    assert_eq!(calls.lock().unwrap().len(), 1);

    // First post-boot bind consumes boot_routed without re-announcing.
    r.bind_extensions(&["local-auth"], &[]);
    pump(&mut r);
    assert_eq!(calls.lock().unwrap().len(), 1);

    // Second bind announces local-auth.localAuthStatus as origin/main does.
    r.bind_extensions(&["local-auth"], &[]);
    pump(&mut r);
    assert_eq!(
        calls.lock().unwrap().len(),
        2,
        "second bind must re-announce and issue a second read"
    );
}

#[test]
fn bind_adding_name_announces_only_what_boot_did_not_route() {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let string = b.primitive(TypeKind::String);
    let s1 = b.source("localAuthStatus", &[], string);
    b.module(
        s1,
        ("local-auth", "@exact/local-auth"),
        "localAuthStatus",
        false,
        true,
        "never",
        "",
        &json!({ "default": "prompt" }).to_string(),
    );
    let s2 = b.source("getBattery", &[], string);
    b.module(
        s2,
        ("device", "@exact/device"),
        "getBattery",
        false,
        true,
        "never",
        "",
        &json!({ "default": "50%" }).to_string(),
    );
    b.resource(
        "status",
        "localAuthStatus",
        &[],
        string,
        Some(&Value::str("prompt")),
    );
    b.resource("battery", "getBattery", &[], string, None);
    b.node(NodeType::View as u8, None, None, 0, &[], &[], None);

    let launch = Launch {
        module_target: Some("android"),
        bound_extensions: vec!["local-auth".into()],
        ..Launch::NONE
    };
    let mut r = launching_with(launch, || {
        Runner::boot(
            b.finish().unwrap(),
            StubData::ready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    r.native_slot()
        .host_packages(Some(Arc::new(move |body, reply| {
            let req: Json = serde_json::from_slice(&body).unwrap();
            let src = req["source"].as_str().unwrap_or("").to_owned();
            seen.lock().unwrap().push(src.clone());
            let val = if src == "getBattery" {
                "99%"
            } else {
                "granted"
            };
            reply.send(json_outcome(&json!(val)));
        })));

    // Boot asked localAuthStatus and answered unbound getBattery from its substitute.
    assert_eq!(r.resource("battery"), Some(&Value::str("50%")));
    pump(&mut r);
    assert_eq!(*calls.lock().unwrap(), vec!["localAuthStatus"]);

    // First bind adds "device": announces device.getBattery, skips local-auth.localAuthStatus.
    r.bind_extensions(&["local-auth", "device"], &[]);
    pump(&mut r);
    assert_eq!(
        *calls.lock().unwrap(),
        vec!["localAuthStatus", "getBattery"]
    );
    assert_eq!(r.resource("battery"), Some(&Value::str("99%")));
}

#[test]
fn first_bind_changing_route_from_agent_to_real_announces() {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let string = b.primitive(TypeKind::String);
    let src = b.source("geoStatus", &[], string);
    b.module(
        src,
        ("geo", "@exact/geo"),
        "geoStatus",
        false,
        true,
        "never",
        "",
        &json!({ "implementation": true, "default": "baked" }).to_string(),
    );
    b.resource("geo", "geoStatus", &[], string, Some(&Value::str("baked")));
    b.node(NodeType::View as u8, None, None, 0, &[], &[], None);

    let launch = Launch {
        module_target: Some("android"),
        agent_extensions: vec!["geo".into()],
        ..Launch::NONE
    };
    let mut r = launching_with(launch, || {
        Runner::boot(
            b.finish().unwrap(),
            StubData::ready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    // Route::Agent also declines the compiled value.
    assert!(r.has_pending());
    assert_eq!(r.resource("geo"), Some(&Value::str("")));

    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    r.native_slot()
        .host_packages(Some(Arc::new(move |body, reply| {
            let req: Json = serde_json::from_slice(&body).unwrap();
            seen.lock().unwrap().push(req);
            reply.send(json_outcome(&json!("live")));
        })));
    pump(&mut r);
    {
        let log = calls.lock().unwrap();
        assert_eq!(log.len(), 2, "expected preferred then geoStatus: {log:?}");
        assert!(log[0].get("preferred").is_some() && log[0].get("source").is_none());
        assert_eq!(log[1]["source"], "geoStatus");
    }

    // Changing route Agent -> Real on the first bind announces the row.
    r.bind_extensions(&["geo"], &[]);
    pump(&mut r);
    {
        let log = calls.lock().unwrap();
        let reads = log.iter().filter(|m| m["source"] == "geoStatus").count();
        assert_eq!(
            reads, 2,
            "expected second read after Agent -> Real: {log:?}"
        );
    }
}

#[test]
fn no_boot_roster_matches_origin_main_trace() {
    // Compiled value adopted at boot with no roster, matching origin/main.
    let mut baked = Runner::boot(
        local_auth_plan(true),
        StubData::ready(),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    assert!(!baked.has_pending());
    assert_eq!(baked.resource("status"), Some(&substitute_status()));
    assert!(baked.take_requests().is_empty());

    // Without compiled initial, substitute answers at boot and every bind announces.
    let mut r = Runner::boot(
        local_auth_plan(false),
        StubData::ready(),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    assert!(!r.has_pending());
    assert_eq!(r.resource("status"), Some(&substitute_status()));
    let calls = install_local_auth_handler(&r);
    r.bind_extensions(&["local-auth"], &[]);
    pump(&mut r);
    assert_eq!(calls.lock().unwrap().len(), 1);

    r.bind_extensions(&["local-auth"], &[]);
    pump(&mut r);
    assert_eq!(calls.lock().unwrap().len(), 2);
}

#[test]
fn retargeting_before_bind_clears_boot_routed() {
    let plan = local_auth_plan(true);
    let launch = Launch {
        module_target: Some("android"),
        bound_extensions: vec!["local-auth".into()],
        ..Launch::NONE
    };
    let mut r = launching_with(launch, || {
        Runner::boot(
            plan,
            StubData::ready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    let calls = install_local_auth_handler(&r);
    pump(&mut r);
    assert_eq!(calls.lock().unwrap().len(), 1);

    // Changing module target clears boot_routed and retargets.
    r.set_module_target("ios");
    pump(&mut r);
    assert_eq!(calls.lock().unwrap().len(), 2);

    // Subsequent bind_extensions sees boot_routed cleared and announces as origin/main.
    r.bind_extensions(&["local-auth"], &[]);
    pump(&mut r);
    assert_eq!(calls.lock().unwrap().len(), 3);
}

#[test]
fn refused_data_ready_drops_unsent_write_and_never_retries_it() {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let number = b.primitive(TypeKind::Number);
    let string = b.primitive(TypeKind::String);
    let opt_string = b.option(string);
    let status_src = b.source("localAuthStatus", &[], string);
    b.module(
        status_src,
        ("local-auth", "@exact/local-auth"),
        "localAuthStatus",
        false,
        true,
        "never",
        "",
        &json!({ "default": "prompt" }).to_string(),
    );
    b.resource(
        "status",
        "localAuthStatus",
        &[],
        string,
        Some(&Value::str("prompt")),
    );

    let none = b.constant(&Value::NONE);
    let slot = b.slot("saved", opt_string, none);
    let m = b.mutation("saved", slot, string);
    let write_name = b.str("saveItem");
    let mut body = Asm::new();
    body.send(m, write_name, 0);
    let body = b.code(body);
    b.action("save", &[], &[slot], body);

    // Divide by zero when the unsent write lands `some("bad")`, refusing data_ready's commit.
    let bad = b.str("bad");
    let mut guard = Asm::new();
    let ok_label = guard.label();
    let end_label = guard.label();
    guard
        .number(1.0)
        .load_slot(slot)
        .str(bad)
        .simple(Opcode::Some)
        .simple(Opcode::Eq)
        .jump_if_false(ok_label)
        .number(0.0)
        .jump(end_label)
        .place(ok_label)
        .number(1.0)
        .place(end_label)
        .simple(Opcode::Div);
    let guard = b.code(guard);
    b.derive("guard", number, guard);
    b.node(NodeType::View as u8, None, None, 0, &[], &[], None);

    let mut data = StubData::unready();
    data.save_answer = "bad";
    let ready = data.ready.clone();
    let sends = data.sends.clone();
    let launch = Launch {
        module_target: Some("android"),
        bound_extensions: vec!["local-auth".into()],
        ..Launch::NONE
    };
    let mut r = launching_with(launch, || {
        Runner::boot(
            b.finish().unwrap(),
            data,
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    r.act("save", Vec::new()).unwrap();
    r.bind_extensions(&["local-auth"], &[]);
    assert!(sends.lock().unwrap().is_empty());

    // data_ready runs the unsent write, refuses its commit on `guard`, drops the unsent write
    // with an `unsent_refused` journal entry, and commits the rollback recovery.
    ready.store(true, Ordering::Relaxed);
    assert!(r.data_ready().unwrap().is_some());
    assert_eq!(sends.lock().unwrap().len(), 1);
    assert_eq!(r.slot("saved"), Some(&Value::NONE));
    assert!(
        r.journal().any(|line| {
            line.contains("send saved, made before the data source was ready, refused: data_ready was refused")
        }),
        "expected unsent_refused journal line"
    );

    // A subsequent data_ready and advance must not re-run the dropped unsent write.
    let _ = r.data_ready().unwrap();
    r.advance(0.0).unwrap();
    assert_eq!(sends.lock().unwrap().len(), 1);
    assert_eq!(r.slot("saved"), Some(&Value::NONE));
    assert_eq!(
        r.journal()
            .filter(|line| {
                line.contains(
                "send saved, made before the data source was ready, refused: data_ready was refused"
            )
            })
            .count(),
        1
    );
}

fn purchases_catalog_plan() -> Plan {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let string = b.primitive(TypeKind::String);
    let src = b.source("getDetails", &[], string);
    b.module(
        src,
        ("purchases", "@exact/purchases"),
        "getDetails",
        false,
        true,
        "never",
        "",
        &json!({
            "implementation": true,
            "default": "[]",
            "catalog": [{ "id": "plus.yearly", "price": "$9.99" }]
        })
        .to_string(),
    );
    b.resource(
        "products",
        "getDetails",
        &[],
        string,
        Some(&Value::str("[]")),
    );
    b.node(NodeType::View as u8, None, None, 0, &[], &[], None);
    b.finish().unwrap()
}

fn install_purchases_handler(r: &Runner<StubData>) -> Arc<Mutex<Vec<Json>>> {
    let messages = Arc::new(Mutex::new(Vec::new()));
    let catalog: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let seen = messages.clone();
    r.native_slot()
        .host_packages(Some(Arc::new(move |body, reply| {
            let req: Json = serde_json::from_slice(&body).unwrap();
            seen.lock().unwrap().push(req.clone());
            if let Some(preferred) = req.get("preferred").filter(|_| req.get("source").is_none()) {
                let ids: Vec<String> = preferred["catalog"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|item| item["id"].as_str().map(str::to_owned))
                    .collect();
                *catalog.lock().unwrap() = ids;
                reply.send(json_outcome(&json!({})));
                return;
            }
            let answer = catalog.lock().unwrap().join(",");
            reply.send(json_outcome(&json!(answer)));
        })));
    messages
}

#[test]
fn agent_boot_read_receives_preferred_catalog_on_common_dispatch_and_bind_does_not_reread() {
    // 1. Direct Runner caller installs handler and pumps without calling any extra boot helper.
    let launch = Launch {
        module_target: Some("android"),
        agent_extensions: vec!["purchases".into()],
        ..Launch::NONE
    };
    let mut r = launching_with(launch, || {
        Runner::boot(
            purchases_catalog_plan(),
            StubData::ready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    assert!(r.has_pending());
    assert_eq!(r.resource("products"), Some(&Value::str("")));

    let messages = install_purchases_handler(&r);
    pump(&mut r);

    assert_eq!(
        r.resource("products"),
        Some(&Value::str("plus.yearly")),
        "first boot agent read must receive catalog before getDetails"
    );
    {
        let log = messages.lock().unwrap();
        assert_eq!(log.len(), 2, "expected preferred then getDetails: {log:?}");
        assert!(log[0].get("preferred").is_some() && log[0].get("source").is_none());
        assert_eq!(log[1]["source"], "getDetails");
    }

    // Matching post-boot bind neither resends preferred nor re-reads getDetails.
    r.bind_extensions(&[], &["purchases"]);
    pump(&mut r);
    {
        let log = messages.lock().unwrap();
        assert_eq!(
            log.len(),
            2,
            "post-boot bind must not duplicate preferred or getDetails: {log:?}"
        );
    }

    // 2. Binding identical roster before pumping also delivers preferred once before one read.
    let launch = Launch {
        module_target: Some("android"),
        agent_extensions: vec!["purchases".into()],
        ..Launch::NONE
    };
    let mut bound_first = launching_with(launch, || {
        Runner::boot(
            purchases_catalog_plan(),
            StubData::ready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    let messages = install_purchases_handler(&bound_first);
    bound_first.bind_extensions(&[], &["purchases"]);
    pump(&mut bound_first);
    assert_eq!(
        bound_first.resource("products"),
        Some(&Value::str("plus.yearly"))
    );
    let log = messages.lock().unwrap();
    assert_eq!(log.len(), 2, "expected preferred then getDetails: {log:?}");
    assert!(log[0].get("preferred").is_some() && log[0].get("source").is_none());
    assert_eq!(log[1]["source"], "getDetails");
}

fn remountable_baked_child_plan() -> Plan {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let boolean = b.primitive(TypeKind::Bool);
    let string = b.primitive(TypeKind::String);
    let src = b.source("localAuthStatus", &[], string);
    b.module(
        src,
        ("local-auth", "@exact/local-auth"),
        "localAuthStatus",
        false,
        true,
        "never",
        "",
        &json!({ "default": "prompt" }).to_string(),
    );

    let init_true = b.constant(&Value::Bool(true));
    let show = b.slot("show", boolean, init_true);
    let mut hide = Asm::new();
    hide.bool(false).store_slot(show);
    let hide = b.code(hide);
    b.action("hide", &[], &[show], hide);
    let mut mount = Asm::new();
    mount.bool(true).store_slot(show);
    let mount = b.code(mount);
    b.action("mount", &[], &[show], mount);

    let root = b.node(NodeType::View as u8, None, None, 0, &[], &[], None);
    let mut cond = Asm::new();
    cond.load_slot(show);
    let cond = b.code(cond);
    let unit = b.constant(&Value::Unit);
    let (_, arms) = b.region(RegionKind::When, Some(root), None, 0, cond, unit, 2);

    let status = b.resource(
        "status",
        "localAuthStatus",
        &[],
        string,
        Some(&Value::str("baked")),
    );
    b.set_resource_owner(status, arms[0]);

    let mut read = Asm::new();
    read.load_resource(status);
    let read = b.code(read);
    let tid = b.constant(&Value::str("child-status"));
    b.node(
        NodeType::Text as u8,
        None,
        Some(arms[0]),
        0,
        &[
            BindingsRow {
                kind: BindingKind::Prop,
                id: PropId::Text as u16,
                expr: read,
                written: false,
            },
            BindingsRow {
                kind: BindingKind::Prop,
                id: PropId::TestId as u16,
                expr: tid,
                written: false,
            },
        ],
        &[],
        None,
    );
    b.finish().unwrap()
}

fn text_of(r: &Runner<StubData>, test_id: &str) -> String {
    let k = r.kernel();
    let key = k.find_by_test_id(test_id)[0];
    k.node_by_key(key)
        .unwrap()
        .props
        .str(PropId::Text)
        .unwrap_or("")
        .to_owned()
}

#[test]
fn no_boot_roster_keeps_compiled_value_on_remount_after_late_bind_while_boot_roster_declines_it() {
    // 1. Host with no boot roster (Apple/web/terminal): late bind + child remount keeps
    // compiled "baked" while pending, matching origin/main.
    let mut no_roster = Runner::boot(
        remountable_baked_child_plan(),
        StubData::ready(),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    assert_eq!(text_of(&no_roster, "child-status"), "baked");
    no_roster.act("hide", Vec::new()).unwrap();
    no_roster.bind_extensions(&["local-auth"], &[]);
    no_roster.act("mount", Vec::new()).unwrap();
    assert!(no_roster.has_pending());
    assert_eq!(
        text_of(&no_roster, "child-status"),
        "baked",
        "no-roster host must keep compiled value while remounted child read is pending"
    );

    // 2. Host with a boot roster: even after first bind consumes boot_routed, a remounted
    // child still declines compiled "baked" and shows its placeholder while pending.
    let launch = Launch {
        module_target: Some("android"),
        bound_extensions: vec!["local-auth".into()],
        ..Launch::NONE
    };
    let mut with_roster = launching_with(launch, || {
        Runner::boot(
            remountable_baked_child_plan(),
            StubData::ready(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    assert!(with_roster.has_pending());
    assert_eq!(text_of(&with_roster, "child-status"), "");
    with_roster.act("hide", Vec::new()).unwrap();
    // First bind consumes boot_routed; boot_roster stays true.
    with_roster.bind_extensions(&["local-auth"], &[]);
    with_roster.act("mount", Vec::new()).unwrap();
    assert!(with_roster.has_pending());
    assert_eq!(
        text_of(&with_roster, "child-status"),
        "",
        "boot-roster host must still decline compiled value after first bind consumes boot_routed"
    );
}

#[test]
fn no_boot_roster_empty_bind_keeps_settled_value() {
    let mut r = Runner::boot(
        local_auth_plan(false),
        StubData::ready(),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let calls = install_local_auth_handler(&r);
    r.bind_extensions(&["local-auth"], &[]);
    pump(&mut r);
    let android_status = Value::record(vec![
        Value::Bool(true),
        Value::str("other"),
        Value::str("granted"),
        Value::some(Value::record(vec![Value::str("Fingerprint")])),
    ]);
    assert_eq!(r.resource("status"), Some(&android_status));
    assert_eq!(calls.lock().unwrap().len(), 1);

    // Binding an empty roster does not announce or replace the settled value, as on origin/main.
    r.bind_extensions(&[], &[]);
    let (applied, err) = r.apply_announced();
    assert!(err.is_none(), "{err:?}");
    assert!(
        applied.is_empty(),
        "empty bind must not announce: {applied:?}"
    );
    pump(&mut r);
    assert_eq!(
        r.resource("status"),
        Some(&android_status),
        "empty bind on a no-roster runner must keep the settled value"
    );
    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[test]
fn unbound_linux_get_battery_paints_substitute_before_data_ready_and_pump() {
    let build = || {
        let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
        let number = b.primitive(TypeKind::Number);
        let boolean = b.primitive(TypeKind::Bool);
        let string = b.primitive(TypeKind::String);
        let battery_ty = b.record("Battery", &[("level", number), ("charging", boolean)]);
        let battery_src = b.source("getBattery", &[], battery_ty);
        b.module(
            battery_src,
            ("device", "@exact/device"),
            "getBattery",
            false,
            false,
            "never",
            "",
            &json!({ "default": { "level": 1, "charging": true } }).to_string(),
        );
        let auth_src = b.source("localAuthStatus", &[], string);
        b.module(
            auth_src,
            ("local-auth", "@exact/local-auth"),
            "localAuthStatus",
            false,
            false,
            "never",
            "",
            &json!({ "default": "sub" }).to_string(),
        );
        let fallback = Value::record(vec![Value::Number(-1.0), Value::Bool(false)]);
        let battery_res = b.resource("battery", "getBattery", &[], battery_ty, None);
        b.set_resource_placeholder_value(battery_res, &fallback);
        let auth_res = b.resource("status", "localAuthStatus", &[], string, None);

        let space = b.str(" ");
        let mut battery_expr = Asm::new();
        battery_expr
            .load_resource(battery_res)
            .field(0)
            .call(exact_plan::Stdlib::ToString)
            .str(space)
            .simple(Opcode::Concat)
            .load_resource(battery_res)
            .field(1)
            .call(exact_plan::Stdlib::ToString)
            .simple(Opcode::Concat);
        let battery_code = b.code(battery_expr);
        let mut status_expr = Asm::new();
        status_expr.load_resource(auth_res);
        let status_code = b.code(status_expr);
        let mut battery_pending_expr = Asm::new();
        battery_pending_expr
            .pending_resource(battery_res)
            .call(exact_plan::Stdlib::ToString);
        let battery_pending_code = b.code(battery_pending_expr);
        let mut status_pending_expr = Asm::new();
        status_pending_expr
            .pending_resource(auth_res)
            .call(exact_plan::Stdlib::ToString);
        let status_pending_code = b.code(status_pending_expr);

        let root = b.node(NodeType::View as u8, None, None, 0, &[], &[], None);
        for (tid, expr) in [
            ("battery", battery_code),
            ("status", status_code),
            ("battery-pending", battery_pending_code),
            ("status-pending", status_pending_code),
        ] {
            let tid_expr = b.constant(&Value::str(tid));
            b.node(
                NodeType::Text as u8,
                Some(root),
                None,
                0,
                &[
                    BindingsRow {
                        kind: BindingKind::Prop,
                        id: PropId::Text as u16,
                        expr,
                        written: false,
                    },
                    BindingsRow {
                        kind: BindingKind::Prop,
                        id: PropId::TestId as u16,
                        expr: tid_expr,
                        written: false,
                    },
                ],
                &[],
                None,
            );
        }
        b.finish().unwrap()
    };

    // Unbound Linux `getBattery()` routes to Substitute while `local-auth` is bound (Real).
    // With deferred data activation (`StubData::unready()`), frame 1 before `data_ready()` /
    // `pump()` must paint `"1 true"` (the substitute), never `"-1 false"` (the `else empty(...)`
    // placeholder), while the bound `localAuthStatus()` stays pending.
    let launch = Launch {
        module_target: Some("linux"),
        bound_extensions: vec!["local-auth".into()],
        ..Launch::NONE
    };
    let data = StubData::unready();
    let ready = data.ready.clone();
    let mut r = launching_with(launch, || {
        Runner::boot(
            build(),
            data,
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap()
    });
    assert_eq!(text_of(&r, "battery"), "1 true");
    assert_eq!(text_of(&r, "battery-pending"), "false");
    assert_eq!(text_of(&r, "status"), "");
    assert_eq!(text_of(&r, "status-pending"), "true");

    r.native_slot().host_packages(Some(Arc::new(|_, reply| {
        reply.send(json_outcome(&json!("granted")));
    })));
    ready.store(true, Ordering::Relaxed);
    r.data_ready().unwrap();
    pump(&mut r);
    assert_eq!(text_of(&r, "battery"), "1 true");
    assert_eq!(text_of(&r, "battery-pending"), "false");
    assert_eq!(text_of(&r, "status"), "granted");
    assert_eq!(text_of(&r, "status-pending"), "false");
    assert!(!r.has_pending());

    // A known empty Linux roster (`boot_roster: true`, empty extension lists) with deferred
    // data activation must paint `getBattery()` substitute (`"1 true"`) on frame 1 before
    // `data_ready()` / `pump()`, never `"-1 false"`.
    let empty_roster = launching_with(
        Launch {
            module_target: Some("linux"),
            boot_roster: true,
            ..Launch::NONE
        },
        || {
            Runner::boot(
                build(),
                StubData::unready(),
                Kernel::with_monospace(),
                Default::default(),
                "/",
            )
            .unwrap()
        },
    );
    assert_eq!(text_of(&empty_roster, "battery"), "1 true");
    assert_eq!(text_of(&empty_roster, "battery-pending"), "false");
    assert_eq!(text_of(&empty_roster, "status"), "sub");
    assert_eq!(text_of(&empty_roster, "status-pending"), "false");

    // Without a boot roster (even with `module_target` set), `getBattery` stays on its
    // placeholder until `data_ready()`.
    for launch in [
        Launch::NONE,
        Launch {
            module_target: Some("linux"),
            ..Launch::NONE
        },
    ] {
        let no_roster = launching_with(launch, || {
            Runner::boot(
                build(),
                StubData::unready(),
                Kernel::with_monospace(),
                Default::default(),
                "/",
            )
            .unwrap()
        });
        assert_eq!(text_of(&no_roster, "battery"), "-1 false");
        assert_eq!(text_of(&no_roster, "battery-pending"), "true");
    }
}
