//! Painted-host boot extension roster tests (LLP 1133 D7, #3361).
use super::super::packages::BootRoster;
use super::{Nothing, *};
use std::sync::{Arc, Condvar, Mutex};

struct WakeGate {
    ticks: Mutex<u64>,
    changed: Condvar,
}

impl WakeGate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            ticks: Mutex::new(0),
            changed: Condvar::new(),
        })
    }

    fn notify(&self) {
        *self.ticks.lock().unwrap() += 1;
        self.changed.notify_all();
    }

    fn wait_until(&self, mut check: impl FnMut() -> bool, what: &str) {
        let mut seen = *self.ticks.lock().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !check() {
            let guard = self.ticks.lock().unwrap();
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(!remaining.is_zero(), "timed out waiting for {what}");
            let (guard, wait) = self
                .changed
                .wait_timeout_while(guard, remaining, |t| *t == seen)
                .unwrap();
            assert!(!wait.timed_out(), "timed out waiting for {what}");
            seen = *guard;
        }
    }
}

thread_local! {
    static ACTIVE_WAKE: RefCell<Option<Arc<WakeGate>>> = const { RefCell::new(None) };
}

fn start_with_wake(grants: &str) -> crate::executor::Executor {
    let gate = ACTIVE_WAKE
        .with(|slot| slot.borrow().clone())
        .expect("ACTIVE_WAKE installed before boot");
    crate::executor::Executor::start_notifying(grants, move || gate.notify())
}

fn services_with_wake(gate: &Arc<WakeGate>) -> crate::app::Services {
    ACTIVE_WAKE.with(|slot| *slot.borrow_mut() = Some(gate.clone()));
    crate::app::Services::with_image_downloads(start_with_wake)
}

fn decode_shell_requests(words: Option<Vec<i32>>) -> Vec<(i32, u32, String)> {
    let words = words.unwrap_or_default();
    let (mut out, mut at) = (Vec::new(), 0);
    while at < words.len() {
        let kind = words[at];
        let id = words[at + 1] as u32;
        let len = words[at + 2] as usize;
        let body = &words[at + 3..at + 3 + len];
        let text = if !body.is_empty() {
            let n = body[0] as usize;
            let bytes: Vec<u8> = body[1..1 + n.div_ceil(4)]
                .iter()
                .flat_map(|w| w.to_le_bytes())
                .take(n)
                .collect();
            String::from_utf8(bytes).unwrap_or_default()
        } else {
            String::new()
        };
        out.push((kind, id, text));
        at += 3 + len;
    }
    out
}

fn baked_local_auth_plan() -> Vec<u8> {
    use exact_kernel::NodeType;
    use exact_plan::{asm::Asm, builder::PlanBuilder, TypeKind, Value};
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let boolean = b.primitive(TypeKind::Bool);
    let number = b.primitive(TypeKind::Number);
    let string = b.primitive(TypeKind::String);
    let state = b.named_string_enum(
        "AuthState",
        &[
            "unknown".into(),
            "granted".into(),
            "prompt".into(),
            "denied".into(),
        ],
    );
    let biometry = b.named_string_enum(
        "Biometry",
        &["none".into(), "faceID".into(), "other".into()],
    );
    let android_status = b.record("AndroidLocalAuthStatus", &[("label", string)]);
    let opt_android = b.option(android_status);
    let status_ty = b.record(
        "LocalAuthStatus",
        &[
            ("available", boolean),
            ("biometry", biometry),
            ("state", state),
            ("android", opt_android),
        ],
    );
    let auth_ty = b.record("LocalAuthentication", &[("timestamp", number)]);
    let opt_auth = b.option(auth_ty);

    let status_src = b.source("localAuthStatus", &[], status_ty);
    b.module(
        status_src,
        ("local-auth", "@exact/local-auth"),
        "localAuthStatus",
        false,
        true,
        "never",
        "",
        &json!({
            "default": { "available": true, "biometry": "faceID", "state": "prompt" },
            "permission": {
                "name": "local-auth",
                "status": "localAuthStatus",
                "field": "state",
                "denied": "PERMISSION_DENIED"
            }
        })
        .to_string(),
    );
    let auth_src = b.source("authenticate", &[], auth_ty);
    b.module(
        auth_src,
        ("local-auth", "@exact/local-auth"),
        "authenticate",
        true,
        false,
        "never",
        "",
        &json!({
            "check": { "ticket": "presence", "allow": {}, "cancel": "USER_CANCEL" },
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
    let compiled = Value::record(vec![
        Value::Bool(true),
        Value::str("faceID"),
        Value::str("prompt"),
        Value::NONE,
    ]);
    b.resource("status", "localAuthStatus", &[], status_ty, Some(&compiled));

    let none = b.constant(&Value::NONE);
    let checked_slot = b.slot("checked", opt_auth, none);
    let checked_mut = b.mutation("checked", checked_slot, auth_ty);
    let auth_name = b.str("authenticate");
    let mut body = Asm::new();
    body.send(checked_mut, auth_name, 0);
    let body = b.code(body);
    b.action("check", &[], &[checked_slot], body);

    b.node(NodeType::View as u8, None, None, 0, &[], &[], None);
    b.finish().unwrap().encode()
}

#[derive(Default)]
struct GrantedNothing;
impl DataSource for GrantedNothing {
    fn query(
        &mut self,
        name: &str,
        _: &[exact_runner::Value],
    ) -> Result<exact_runner::Value, exact_runner::DataError> {
        Err(exact_runner::DataError::UnknownSource(name.into()))
    }
    fn grants(&self) -> &str {
        "device.local-auth purpose.lock\n"
    }
}

thread_local! {
    static LOCAL_AUTH_CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

struct DesktopLocalAuth;
impl Package for DesktopLocalAuth {
    fn new(_: Context) -> Self {
        Self
    }
    fn later(&mut self, name: &str, _: &Json, _: Option<&Json>, reply: Reply) {
        LOCAL_AUTH_CALLS.with(|c| c.borrow_mut().push(name.to_owned()));
        if name == "authenticate" {
            reply.send(json!({ "timestamp": 77 }));
        } else {
            reply.send(json!({
                "available": true,
                "biometry": "other",
                "state": "granted"
            }));
        }
    }
}

/// Re-exec in a subprocess with `EXACT_AGENT` and `EXACT_AGENT_BIND` cleared so
/// desktop boot-roster tests are isolated from the caller's environment and
/// sibling tests that mutate process-wide env vars.
fn in_clean_env(child_env: &str, test_path: &str) -> bool {
    if std::env::var_os(child_env).is_some() {
        return true;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test_path])
        .env(child_env, "1")
        .env_remove("EXACT_AGENT")
        .env_remove("EXACT_AGENT_BIND")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

#[test]
fn desktop_boot_roster_declines_compiled_value_and_issues_one_read_via_inbox() {
    if !in_clean_env(
        "EXACT_TEST_DESKTOP_BOOT_ROSTER",
        "presenter::requests::packages_tests::boot_roster::desktop_boot_roster_declines_compiled_value_and_issues_one_read_via_inbox",
    ) {
        return;
    }
    LOCAL_AUTH_CALLS.with(|c| c.borrow_mut().clear());
    let gate = WakeGate::new();
    let plan = baked_local_auth_plan();
    let mut config = crate::app::Config::from_env(&plan, "{}");
    config.services = services_with_wake(&gate);
    config.agent = false;
    config.packages = vec![Entry::of::<DesktopLocalAuth>("local-auth")];

    let (mut p, error) = crate::app::boot_presenter_with_painter::<GrantedNothing>(
        &mut config,
        (400., 800.),
        crate::presenter::PainterBoot::cpu(),
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");

    // Boot declined the compiled substitute value and left status pending on its placeholder.
    assert!(p.host().runner().has_pending());
    let first: Json = serde_json::from_str(&exact_runner::agent::handle(
        p.host().runner(),
        r#"{"op":"state"}"#,
    ))
    .unwrap();
    assert_eq!(first["resources"]["status"]["state"], "unknown", "{first}");
    assert_eq!(first["resources"]["status"]["biometry"], "none", "{first}");

    // The boot call waits in the presenter inbox until the first turn; serve_packages added no second read.
    gate.wait_until(
        || {
            p.executor.begin_pump();
            !p.requests.inbox.lock().unwrap().queued.is_empty()
        },
        "boot call in presenter inbox",
    );
    p.run_commands(GrantedNothing::default);
    gate.wait_until(
        || {
            let _ = p.pump(0.0);
            !p.host().runner().has_pending()
        },
        "boot call reply settled",
    );

    let after: Json = serde_json::from_str(&exact_runner::agent::handle(
        p.host().runner(),
        r#"{"op":"state"}"#,
    ))
    .unwrap();
    assert_eq!(after["resources"]["status"]["state"], "granted", "{after}");
    assert_eq!(
        LOCAL_AUTH_CALLS.with(|c| c.borrow().clone()),
        vec!["localAuthStatus"],
        "desktop boot and post-boot serve_packages must issue one read total"
    );

    // First-turn send routes straight through the bound package once.
    p.host_mut().runner_mut().act("check", Vec::new()).unwrap();
    let _ = p.after_commit();
    gate.wait_until(
        || {
            p.executor.begin_pump();
            !p.requests.inbox.lock().unwrap().queued.is_empty()
        },
        "send call in presenter inbox",
    );
    p.run_commands(GrantedNothing::default);
    gate.wait_until(
        || {
            let _ = p.pump(0.0);
            !p.host().runner().has_pending()
        },
        "send reply settled",
    );
    assert_eq!(
        LOCAL_AUTH_CALLS.with(|c| c.borrow().clone()),
        vec!["localAuthStatus", "authenticate"]
    );
}

#[test]
fn android_shell_boot_roster_preserves_target_queues_module_request_and_avoids_second_read() {
    let gate = WakeGate::new();
    let plan = baked_local_auth_plan();
    let mut config = crate::app::Config::from_env(&plan, "{}");
    config.services = services_with_wake(&gate);
    config.agent = false;
    let roster = BootRoster {
        target: "android",
        real: vec!["local-auth".into()],
        agent: Vec::new(),
    };
    let (mut p, error) = crate::app::boot_presenter_with_roster::<GrantedNothing>(
        &mut config,
        (400., 800.),
        crate::presenter::PainterBoot::cpu(),
        Some(roster),
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    assert!(p.has_shell(), "Android shell must be registered from boot");
    assert_eq!(
        p.requests.target,
        Some("android"),
        "delivered serve_packages must preserve the Android module target"
    );
    assert!(p.host().runner().has_pending());
    let first: Json = serde_json::from_str(&exact_runner::agent::handle(
        p.host().runner(),
        r#"{"op":"state"}"#,
    ))
    .unwrap();
    assert_eq!(first["resources"]["status"]["state"], "unknown", "{first}");
    assert_eq!(
        first["resources"]["status"]["android"],
        Json::Null,
        "{first}"
    );

    // Mirror CanvasHost::boot (serve_requests) and first turn (run_commands + post-boot bind).
    p.serve_requests();
    gate.wait_until(
        || {
            p.executor.begin_pump();
            !p.requests.inbox.lock().unwrap().queued.is_empty()
        },
        "Android boot read in presenter inbox",
    );
    p.run_commands(GrantedNothing::default);

    // Post-boot bind (CanvasHost::requests): same target and roster must not re-announce.
    p.say_target("android");
    p.bind_modules(vec!["local-auth".into()], Vec::new());
    assert!(
        !p.host().has_announced(),
        "post-boot Android bind must not re-announce boot-routed local-auth"
    );

    let queued = decode_shell_requests(p.take_requests());
    assert_eq!(queued.len(), 1, "{queued:?}");
    assert_eq!(queued[0].0, 11, "module request kind 11");
    let id = queued[0].1;
    assert!(p.answer_request(
        id,
        Some(
            &json!({
                "available": true,
                "biometry": "other",
                "state": "granted",
                "android": { "label": "Fingerprint" }
            })
            .to_string()
        )
    ));
    gate.wait_until(
        || {
            let _ = p.pump(0.0);
            !p.host().runner().has_pending()
        },
        "Android module answer settled",
    );

    let after: Json = serde_json::from_str(&exact_runner::agent::handle(
        p.host().runner(),
        r#"{"op":"state"}"#,
    ))
    .unwrap();
    assert_eq!(after["resources"]["status"]["state"], "granted", "{after}");
    assert_eq!(
        after["resources"]["status"]["android"]["label"], "Fingerprint",
        "first settled status must carry the android field: {after}"
    );
    // No second read was queued for the shell.
    p.run_commands(GrantedNothing::default);
    assert_eq!(p.take_requests(), None);
}

fn purchases_catalog_plan() -> Vec<u8> {
    use exact_kernel::NodeType;
    use exact_plan::{builder::PlanBuilder, TypeKind, Value};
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
    b.finish().unwrap().encode()
}

thread_local! {
    static PURCHASES_EVENTS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

struct AgentCatalogPurchases {
    catalog: Vec<String>,
}

impl Package for AgentCatalogPurchases {
    fn new(_: Context) -> Self {
        Self {
            catalog: Vec::new(),
        }
    }

    fn preferred(&mut self, values: &Json, _: &Json) {
        PURCHASES_EVENTS.with(|e| e.borrow_mut().push("preferred"));
        self.catalog = values["catalog"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| item["id"].as_str().map(str::to_owned))
            .collect();
    }

    fn later(&mut self, name: &str, _: &Json, _: Option<&Json>, reply: Reply) {
        assert_eq!(name, "getDetails");
        PURCHASES_EVENTS.with(|e| e.borrow_mut().push("getDetails"));
        reply.send(json!(self.catalog.join(",")));
    }
}

#[test]
fn android_and_desktop_agent_boot_reads_receive_preferred_catalog_before_call() {
    if !in_clean_env(
        "EXACT_TEST_AGENT_CATALOG_BOOT",
        "presenter::requests::packages_tests::boot_roster::android_and_desktop_agent_boot_reads_receive_preferred_catalog_before_call",
    ) {
        return;
    }
    let plan = purchases_catalog_plan();

    // 1. Android shell under agent: preferred (carrying catalog) is queued before getDetails.
    let gate = WakeGate::new();
    let mut config = crate::app::Config::from_env(&plan, "{}");
    config.services = services_with_wake(&gate);
    config.agent = true;
    let roster = BootRoster {
        target: "android",
        real: Vec::new(),
        agent: vec!["purchases".into()],
    };
    let (mut p, error) = crate::app::boot_presenter_with_roster::<Nothing>(
        &mut config,
        (400., 800.),
        crate::presenter::PainterBoot::cpu(),
        Some(roster),
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.serve_requests();
    gate.wait_until(
        || {
            p.executor.begin_pump();
            p.requests.inbox.lock().unwrap().queued.len() >= 2
        },
        "preferred and getDetails in Android inbox",
    );
    p.run_commands(|| Nothing);
    p.say_target("android");
    p.bind_modules(Vec::new(), vec!["purchases".into()]);
    assert!(!p.host().has_announced());

    let queued = decode_shell_requests(p.take_requests());
    assert_eq!(
        queued.len(),
        2,
        "expected preferred then getDetails: {queued:?}"
    );
    assert_eq!((queued[0].0, queued[1].0), (11, 11));
    let first: Json = serde_json::from_str(&queued[0].2).unwrap();
    let second: Json = serde_json::from_str(&queued[1].2).unwrap();
    assert!(first.get("source").is_none());
    assert_eq!(
        first["preferred"]["catalog"][0]["id"], "plus.yearly",
        "{first}"
    );
    assert_eq!(second["source"], "getDetails", "{second}");

    assert!(p.answer_request(queued[0].1, Some("{}")));
    assert!(p.answer_request(queued[1].1, Some("\"plus.yearly\"")));
    gate.wait_until(
        || {
            let _ = p.pump(0.0);
            !p.host().runner().has_pending()
        },
        "Android agent getDetails settled",
    );
    let state: Json = serde_json::from_str(&exact_runner::agent::handle(
        p.host().runner(),
        r#"{"op":"state"}"#,
    ))
    .unwrap();
    assert_eq!(state["resources"]["products"], "plus.yearly", "{state}");
    p.run_commands(|| Nothing);
    assert_eq!(p.take_requests(), None);

    // 2. Desktop under agent: preferred runs before later("getDetails") with no race and no reread.
    PURCHASES_EVENTS.with(|e| e.borrow_mut().clear());
    let gate = WakeGate::new();
    let mut config = crate::app::Config::from_env(&plan, "{}");
    config.services = services_with_wake(&gate);
    config.agent = true;
    config.packages = vec![Entry::of::<AgentCatalogPurchases>("purchases")];
    let (mut p, error) = crate::app::boot_presenter_with_painter::<Nothing>(
        &mut config,
        (400., 800.),
        crate::presenter::PainterBoot::cpu(),
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    gate.wait_until(
        || {
            p.executor.begin_pump();
            p.requests.inbox.lock().unwrap().queued.len() >= 2
        },
        "preferred and getDetails in desktop inbox",
    );
    p.run_commands(|| Nothing);
    gate.wait_until(
        || {
            let _ = p.pump(0.0);
            !p.host().runner().has_pending()
        },
        "desktop agent getDetails settled",
    );
    let state: Json = serde_json::from_str(&exact_runner::agent::handle(
        p.host().runner(),
        r#"{"op":"state"}"#,
    ))
    .unwrap();
    assert_eq!(state["resources"]["products"], "plus.yearly", "{state}");
    assert_eq!(
        PURCHASES_EVENTS.with(|e| e.borrow().clone()),
        vec!["preferred", "getDetails"],
        "desktop agent must receive preferred once before a single getDetails read"
    );
}

#[cfg(unix)]
#[test]
fn android_boot_presence_check_queues_shell_request_instead_of_failing() {
    const CHILD: &str = "EXACT_TEST_ANDROID_BOOT_PRESENCE";
    const APP: &str = "dev.exact.test.boot.presence";
    const GRANTS: &str = "device.local-auth purpose.lock\nsecret.keep token user-presence\n";

    let Some(_) = std::env::var_os(CHILD) else {
        let root = std::env::temp_dir().join(format!(
            "exact-android-boot-presence-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("presenter::requests::packages_tests::boot_roster::android_boot_presence_check_queues_shell_request_instead_of_failing")
            .env(CHILD, "1")
            .env("HOME", &root)
            .env("XDG_DATA_HOME", root.join("share"))
            .env("XDG_CACHE_HOME", root.join("cache"))
            .env("EXACT_STORE", "real")
            .env_remove("EXACT_AGENT")
            .env_remove("EXACT_AGENT_BIND")
            .env_remove("EXACT_AGENT_STORAGE")
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    };

    fn keystore(op: u32, request: &str, value: &str) -> Result<String, String> {
        let r: Json = serde_json::from_str(request).unwrap();
        match op {
            1 => {
                let dir = std::path::PathBuf::from(r["dir"].as_str().unwrap());
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join(r["account"].as_str().unwrap()), value).unwrap();
                Ok(String::new())
            }
            _ => Ok("1".into()),
        }
    }

    #[derive(Default)]
    struct BootUnlockData;
    impl DataSource for BootUnlockData {
        fn app_id(&self) -> &str {
            APP
        }
        fn grants(&self) -> &str {
            GRANTS
        }
        fn query(
            &mut self,
            name: &str,
            _: &[exact_runner::Value],
        ) -> Result<exact_runner::Value, exact_runner::DataError> {
            Err(exact_runner::DataError::UnknownSource(name.into()))
        }
        fn answer(
            &mut self,
            _: &mut exact_runner::Store,
            source: &str,
            _: &[exact_runner::Value],
        ) -> Result<exact_runner::Answer, exact_runner::DataError> {
            if source == "unlockToken" {
                return Ok(exact_runner::Answer::Later(exact_runner::Request::native(
                    br#"{"presence":"unlock","name":"token","reason":"Unlock"}"#.to_vec(),
                )));
            }
            Err(exact_runner::DataError::UnknownSource(source.into()))
        }
        fn parse(
            &mut self,
            _: &mut exact_runner::Store,
            _: &str,
            _: &[exact_runner::Value],
            outcome: exact_runner::Outcome,
        ) -> Result<exact_runner::Answer, exact_runner::DataError> {
            let exact_runner::Outcome::Response(resp) = outcome else {
                return Ok(exact_runner::Answer::Now(exact_runner::Value::str("err")));
            };
            let v: Json = serde_json::from_slice(&resp.body).unwrap_or_default();
            let text = v["value"]
                .as_str()
                .or_else(|| v["error"].as_str())
                .unwrap_or("")
                .to_owned();
            Ok(exact_runner::Answer::Now(exact_runner::Value::str(&text)))
        }
    }

    crate::presence_secrets::on_keystore(keystore);
    let mut seed = crate::presence_secrets::backend(APP, GRANTS).expect("presence backend");
    seed.backend.enqueue(
        "token",
        exact_runner::presence::Op::Write(Some(b"top-secret".to_vec())),
        None,
    );
    let _ = seed.backend.pump(&exact_runner::presence::Env {
        can_lock: true,
        moves: true,
        now_ms: 0.0,
        faults: exact_runner::presence::Faults::NONE,
    });
    assert_eq!(
        seed.backend.occupancy("token"),
        Some(exact_runner::presence::Occupancy::Locked)
    );
    drop(seed);

    let mut b = exact_plan::builder::PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let string = b.primitive(exact_plan::TypeKind::String);
    let status_src = b.source("localAuthStatus", &[], string);
    b.module(
        status_src,
        ("local-auth", "@exact/local-auth"),
        "localAuthStatus",
        false,
        true,
        "never",
        "",
        &json!({
            "default": "prompt",
            "authenticator": {},
            "permission": {
                "name": "local-auth",
                "status": "localAuthStatus",
                "field": "state",
                "denied": "PERMISSION_DENIED"
            }
        })
        .to_string(),
    );
    let _ = b.source("unlockToken", &[], string);
    b.resource("secret", "unlockToken", &[], string, None);
    b.node(
        exact_kernel::NodeType::View as u8,
        None,
        None,
        0,
        &[],
        &[],
        None,
    );
    let plan = b.finish().unwrap().encode();

    let gate = WakeGate::new();
    let mut config = crate::app::Config::from_env(&plan, "{}");
    config.services = services_with_wake(&gate);
    config.agent = false;
    let roster = BootRoster {
        target: "android",
        real: vec!["local-auth".into()],
        agent: Vec::new(),
    };
    let (mut p, error) = crate::app::boot_presenter_with_roster::<BootUnlockData>(
        &mut config,
        (400., 800.),
        crate::presenter::PainterBoot::cpu(),
        Some(roster),
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    assert!(p.has_shell());
    assert!(
        !p.host()
            .runner()
            .journal()
            .any(|line| line.contains("NotSupportedError") || line.contains("no shell")),
        "boot presence check must not fail with NotSupportedError"
    );

    let queued = decode_shell_requests(p.take_requests());
    let presence = queued
        .iter()
        .find(|(kind, _, _)| *kind == 12)
        .expect("boot presence check must queue Request::Presence (kind 12)");
    let ask: Json = serde_json::from_str(&presence.2).unwrap();
    assert_eq!(ask["name"], "token", "{ask}");
    assert_eq!(ask["account"], "token#1", "{ask}");

    let reply = json!({
        "call": ask["call"],
        "status": "read",
        "value": "top-secret"
    })
    .to_string();
    p.host_mut().runner_mut().presence_reply(reply.as_bytes());
    gate.wait_until(
        || {
            let _ = p.pump(0.0);
            !p.host().runner().has_pending()
        },
        "presence reply settled",
    );
    let state: Json = serde_json::from_str(&exact_runner::agent::handle(
        p.host().runner(),
        r#"{"op":"state"}"#,
    ))
    .unwrap();
    assert_eq!(state["resources"]["secret"], "top-secret", "{state}");
}

thread_local! {
    static FAILED_ACTIVATE_SENDS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct FailingActivationData;
impl DataSource for FailingActivationData {
    fn ready(&self) -> bool {
        false
    }
    fn activate(&mut self) -> Result<(), exact_runner::DataError> {
        Err(exact_runner::DataError::Unavailable(
            "module failed to load".into(),
        ))
    }
    fn query(
        &mut self,
        name: &str,
        _: &[exact_runner::Value],
    ) -> Result<exact_runner::Value, exact_runner::DataError> {
        if name == "saveItem" {
            FAILED_ACTIVATE_SENDS.with(|s| s.borrow_mut().push(name.to_owned()));
            return Ok(exact_runner::Value::str("wrote"));
        }
        Ok(exact_runner::Value::str("ok"))
    }
    fn grants(&self) -> &str {
        "device.local-auth purpose.lock\n"
    }
}

#[test]
fn presenter_boot_roster_keeps_queued_write_unrun_after_failed_activation() {
    if !in_clean_env(
        "EXACT_TEST_BOOT_ROSTER_FAILED_ACTIVATE",
        "presenter::requests::packages_tests::boot_roster::presenter_boot_roster_keeps_queued_write_unrun_after_failed_activation",
    ) {
        return;
    }
    FAILED_ACTIVATE_SENDS.with(|s| s.borrow_mut().clear());
    let mut b = exact_plan::builder::PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let string = b.primitive(exact_plan::TypeKind::String);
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
        Some(&exact_plan::Value::str("prompt")),
    );
    b.resource(
        "item",
        "loadItem",
        &[],
        string,
        Some(&exact_plan::Value::str("baked")),
    );
    let none = b.constant(&exact_plan::Value::NONE);
    let slot = b.slot("saved", opt_string, none);
    let m = b.mutation("saved", slot, string);
    b.set_mutation_mode(m, exact_plan::MutationMode::Queue);
    let write_name = b.str("saveItem");
    let mut body = exact_plan::asm::Asm::new();
    body.send(m, write_name, 0);
    let body = b.code(body);
    b.action("save", &[], &[slot], body);
    b.node(
        exact_kernel::NodeType::View as u8,
        None,
        None,
        0,
        &[],
        &[],
        None,
    );
    let plan = b.finish().unwrap().encode();

    let mut config = crate::app::Config::from_env(&plan, "{}");
    config.agent = false;
    config.packages = vec![Entry::of::<DesktopLocalAuth>("local-auth")];
    let (mut p, error) = crate::app::boot_presenter_with_painter::<FailingActivationData>(
        &mut config,
        (400., 800.),
        crate::presenter::PainterBoot::cpu(),
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.host_mut().runner_mut().act("save", Vec::new()).unwrap();
    assert_eq!(p.host().runner().queued(), vec![("saved".to_owned(), 1)]);

    let _ = p.frame();
    p.first_pixel();
    assert_eq!(p.data_state(), -1);
    assert!(p
        .activation_error()
        .is_some_and(|e| e.contains("module failed to load")));
    p.run_commands(FailingActivationData::default);
    let _ = p.pump(0.0);
    let _ = p.advance(0.0);
    assert!(FAILED_ACTIVATE_SENDS.with(|s| s.borrow().is_empty()));
    assert_eq!(p.host().runner().queued(), vec![("saved".to_owned(), 1)]);
}

thread_local! {
    static ACTIVATE_EVENTS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

struct LaunchEffectPackage;
impl Package for LaunchEffectPackage {
    fn new(_: Context) -> Self {
        Self
    }
    fn preferred(&mut self, _: &Json, _: &Json) {
        ACTIVATE_EVENTS.with(|e| e.borrow_mut().push("preferred"));
    }
    fn later(&mut self, name: &str, _: &Json, _: Option<&Json>, reply: Reply) {
        assert_eq!(name, "ping");
        ACTIVATE_EVENTS.with(|e| e.borrow_mut().push("ping"));
        reply.send(json!({}));
    }
}

fn content_region_launch_effect_plan() -> Vec<u8> {
    use exact_kernel::{NodeType, PropId, StyleId};
    use exact_plan::{asm::Asm, builder::PlanBuilder, BindingKind, BindingsRow, TypeKind, Value};
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let unit = b.primitive(TypeKind::Unit);
    let src = b.source("ping", &[], unit);
    b.module(
        src,
        ("badge", "@exact/badge"),
        "ping",
        true,
        false,
        "never",
        "",
        &json!({ "effect": true, "implementation": true }).to_string(),
    );
    let ping_name = b.str("ping");
    let mut body = Asm::new();
    body.command(ping_name, 0);
    let body = b.code(body);
    b.action("launch", &[], &[], body);

    let root = b.node(NodeType::View as u8, None, None, 0, &[], &[], None);
    let owner_id = b.constant(&Value::str("owner"));
    let w400 = b.constant(&Value::Number(400.0));
    let h200 = b.constant(&Value::Number(200.0));
    let hidden = b.constant(&Value::str("hidden"));
    let owner = b.node(
        NodeType::View as u8,
        Some(root),
        None,
        0,
        &[
            BindingsRow {
                kind: BindingKind::Prop,
                id: PropId::Id as u16,
                expr: owner_id,
                written: false,
            },
            BindingsRow {
                kind: BindingKind::Style,
                id: StyleId::Width as u16,
                expr: w400,
                written: true,
            },
            BindingsRow {
                kind: BindingKind::Style,
                id: StyleId::Height as u16,
                expr: h200,
                written: true,
            },
            BindingsRow {
                kind: BindingKind::Style,
                id: StyleId::OverflowX as u16,
                expr: hidden,
                written: true,
            },
            BindingsRow {
                kind: BindingKind::Style,
                id: StyleId::OverflowY as u16,
                expr: hidden,
                written: true,
            },
        ],
        &[],
        None,
    );
    let content_id = b.constant(&Value::str("content"));
    b.node(
        NodeType::View as u8,
        Some(owner),
        None,
        0,
        &[BindingsRow {
            kind: BindingKind::Prop,
            id: PropId::Id as u16,
            expr: content_id,
            written: false,
        }],
        &[],
        None,
    );
    let pending_id = b.constant(&Value::str("pending"));
    b.node(
        NodeType::Text as u8,
        Some(owner),
        None,
        0,
        &[BindingsRow {
            kind: BindingKind::Prop,
            id: PropId::Id as u16,
            expr: pending_id,
            written: false,
        }],
        &[],
        None,
    );
    b.finish().unwrap().encode()
}

#[test]
fn content_region_activate_statement_reaches_bound_package() {
    if !in_clean_env(
        "EXACT_TEST_CONTENT_REGION_LAUNCH_EFFECT",
        "presenter::requests::packages_tests::boot_roster::content_region_activate_statement_reaches_bound_package",
    ) {
        return;
    }
    let plan = content_region_launch_effect_plan();
    let region = crate::content_region::ContentRegionRegistration {
        activate: Some("launch"),
        owner: "owner",
        content: "content",
        pending: "pending",
    };

    for (agent, expected) in [(false, vec!["ping"]), (true, vec!["preferred", "ping"])] {
        ACTIVATE_EVENTS.with(|e| e.borrow_mut().clear());
        let gate = WakeGate::new();
        let mut config = crate::app::Config::from_env(&plan, "{}");
        config.services = services_with_wake(&gate);
        config.agent = agent;
        config.content_region = Some(region);
        config.packages = vec![Entry::of::<LaunchEffectPackage>("badge")];
        let (mut p, error) = crate::app::boot_presenter_with_painter::<Nothing>(
            &mut config,
            (400., 800.),
            crate::presenter::PainterBoot::cpu(),
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        assert!(
            !p.host()
                .runner()
                .journal()
                .any(|line| line.contains("NotSupportedError")),
            "launch statement must not fail NotSupportedError"
        );
        p.run_commands(|| Nothing);
        assert_eq!(
            ACTIVATE_EVENTS.with(|e| e.borrow().clone()),
            expected,
            "bound package must receive launch statement (agent={agent})"
        );
    }
}

#[derive(Default)]
struct DeferredBatteryData;
impl DataSource for DeferredBatteryData {
    fn ready(&self) -> bool {
        false
    }
    fn query(
        &mut self,
        name: &str,
        _: &[exact_runner::Value],
    ) -> Result<exact_runner::Value, exact_runner::DataError> {
        Err(exact_runner::DataError::UnknownSource(name.into()))
    }
}

#[test]
fn desktop_empty_roster_paints_unbound_battery_substitute_before_data_ready() {
    use exact_kernel::NodeType;
    use exact_plan::{builder::PlanBuilder, TypeKind, Value};
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let number = b.primitive(TypeKind::Number);
    let boolean = b.primitive(TypeKind::Bool);
    let battery_ty = b.record(
        "BatteryManager",
        &[("level", number), ("charging", boolean)],
    );
    let src = b.source("getBattery", &[], battery_ty);
    b.module(
        src,
        ("device", "@exact/device"),
        "getBattery",
        false,
        false,
        "never",
        "",
        &json!({ "default": { "level": 1, "charging": true } }).to_string(),
    );
    let res = b.resource("battery", "getBattery", &[], battery_ty, None);
    b.set_resource_placeholder_value(
        res,
        &Value::record(vec![Value::Number(-1.0), Value::Bool(false)]),
    );
    b.node(NodeType::View as u8, None, None, 0, &[], &[], None);
    let plan = b.finish().unwrap().encode();

    let mut config = crate::app::Config::from_env(&plan, "{}");
    config.packages = Vec::new();
    let (p, error) = crate::app::boot_presenter_with_painter::<DeferredBatteryData>(
        &mut config,
        (400., 800.),
        crate::presenter::PainterBoot::cpu(),
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let state: Json = serde_json::from_str(&exact_runner::agent::handle(
        p.host().runner(),
        r#"{"op":"state"}"#,
    ))
    .unwrap();
    assert_eq!(state["resources"]["battery"]["level"], 1.0, "{state}");
    assert_eq!(state["resources"]["battery"]["charging"], true, "{state}");
    assert!(!p.host().runner().has_pending());
    // An empty roster binds nothing, so no package handler answers a native call.
    let slot = p.host().runner().native_slot();
    assert!(slot.handler().is_none() && slot.extension_handler().is_none());
}
