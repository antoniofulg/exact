//! expo/exact#3608: a web JS build bakes what its Rust module answers now, and
//! its page asks the rest. `web_bake::bake` compiles those answers across
//! static routes and supported locales, validates every `else` row per pass,
//! tracks per-key store and argument-carried taint, and lints the frame as
//! `check` does so a row answered later is not judged by its type's zero.

use crate::source::boxed;
use contract::web_bake::{self, BakeOptions, BakedAnswers};
use contract::BakeError;
use exact_runner::{Answer, DataError, DataSource, InFlight, Request, Store, Value};
use std::collections::{BTreeSet, HashSet};

struct Module;
impl DataSource for Module {
    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }
    fn answer(&mut self, _: &mut Store, source: &str, _: &[Value]) -> Result<Answer, DataError> {
        match source {
            "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
            "seed" => Ok(Answer::Now(Value::str("seed"))),
            _ => Err(DataError::UnknownSource(source.into())),
        }
    }
    fn grants(&self) -> &str {
        "net.fetch https://example.test\n"
    }
}

#[test]
fn a_partial_bake_compiles_what_answers_now_and_lints_the_unanswered_frame() {
    let src = "component App
  state n = 0
  resource shop = live() as shape string else seed()
  resource label = live() as shape string
  action go
    n = n + 1
  view
    column
      text shop
      button appearance=\"none\" press=go testId=\"label\"
        text label
";
    let plan = contract::compile(src).unwrap();
    match contract::bake(plan.clone(), boxed(Module)).unwrap_err() {
        BakeError::Lint { id, .. } => assert_eq!(id, "bake-zero-size"),
        other => panic!("{other:?}"),
    }
    let baked = web_bake::bake(plan, || Ok(boxed(Module)), None, false)
        .unwrap()
        .plan;
    let initial = |name: &str| {
        let row = baked
            .resources
            .iter()
            .find(|r| baked.str(r.name) == name)
            .unwrap();
        baked.bytes(row.initial).to_vec()
    };
    assert_eq!(initial("shop#else"), Value::str("seed").to_bytes());
    assert!(initial("shop").is_empty() && initial("label").is_empty());
    // What no answer could change is still refused.
    let zero = src.replace(
        "appearance=\"none\"",
        "appearance=\"none\" width=0 height=0",
    );
    let err = web_bake::bake(
        contract::compile(&zero).unwrap(),
        || Ok(boxed(Module)),
        None,
        false,
    )
    .unwrap_err();
    assert!(err.contains("bake-zero-size"), "{err}");
}

#[test]
fn web_bake_reuses_one_session_retains_answers_by_args_and_tracks_call_ids_and_taint() {
    #[derive(Default)]
    struct Stateful {
        count: f64,
        clock: bool,
        entropy: bool,
        seen_calls: HashSet<u64>,
        parked_calls: HashSet<u64>,
        forgotten_calls: usize,
    }
    impl DataSource for Stateful {
        fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(source.into()))
        }
        fn ambient_taint(&self, _: &str) -> (bool, bool) {
            (self.clock, self.entropy)
        }
        fn forgotten(&mut self, _: &Store, in_flight: &[InFlight<'_>]) {
            if in_flight.is_empty() {
                self.parked_calls.clear();
                self.forgotten_calls += 1;
            }
        }
        fn answer(
            &mut self,
            store: &mut Store,
            source: &str,
            args: &[Value],
        ) -> Result<Answer, DataError> {
            match source {
                "live" => {
                    let call = store.call().expect("targeted call id");
                    if !self.seen_calls.insert(call) || !self.parked_calls.insert(call) {
                        return Err(DataError::Unavailable(format!("duplicate call id {call}")));
                    }
                    Ok(Answer::Later(Request::get("https://example.test/live")))
                }
                "bumpA" | "bumpB" => {
                    self.count += 1.0;
                    Ok(Answer::Now(Value::Number(self.count)))
                }
                "clockSeed" => {
                    store.observe_clock();
                    self.clock = true;
                    Ok(Answer::Now(Value::Number(0.0)))
                }
                "randOther" => {
                    store.observe_entropy();
                    self.entropy = true;
                    Ok(Answer::Now(Value::str("r")))
                }
                "locFor" => Ok(Answer::Now(Value::str(
                    if args.first().and_then(Value::as_str) == Some("client") {
                        "mv"
                    } else {
                        "sf"
                    },
                ))),
                "station" => {
                    let route = args.first().and_then(Value::as_str).unwrap_or("");
                    let loc = args.get(1).and_then(Value::as_str).unwrap_or("");
                    Ok(Answer::Now(Value::from(format!("{route}:{loc}"))))
                }
                "valueOf" => Ok(Answer::Now(Value::Number(
                    if args.first().and_then(Value::as_str) == Some("client") {
                        42.0
                    } else {
                        7.0
                    },
                ))),
                _ => Err(DataError::UnknownSource(source.into())),
            }
        }
        fn grants(&self) -> &str {
            "net.fetch https://example.test\n"
        }
    }

    // One module session preserves deterministic counter state (1, 2), monotonic
    // call IDs with per-route retirement, and multi-route `(args, value)`
    // retention for both root (`station(top(nav).name, loc)`) and child rows.
    let src = "routes nav
  home \"/\"
  baked \"/baked\" render=build
  client \"/client\"
  item \"/item/:id\"

component App
  resource a = live() as shape number else bumpA()
  resource b = live() as shape number else bumpB()
  resource loc = locFor(top(nav).name) as shape string
  resource st = station(top(nav).name, loc) as shape string
  view
    main
      for e in stack(nav) key=e.id
        column
          text `${a},${b},${st}`
          Shelf(name=e.name)

component Shelf
  props
    name: string
  resource val = valueOf(name) as shape number
  view
    text `${val}`
";
    let plan = contract::compile(src).unwrap();
    assert_eq!(web_bake::static_client_routes(&plan), vec!["/", "/client"]);
    let baked = web_bake::bake(plan.clone(), || Ok(Stateful::default()), None, false).unwrap();
    let row_id = |name: &str| {
        baked
            .plan
            .resources
            .iter()
            .position(|r| {
                baked.plan.str(r.name) == name
                    || baked.plan.str(r.name).starts_with(&format!("{name}#"))
            })
            .unwrap()
    };
    // Route-scoped answers stay in `baked.answers.rows`, never `baked.plan.resources.initial`.
    let decoded = BakedAnswers::decode(&baked.answers.encode(), &baked.plan).unwrap();
    assert_eq!(decoded, baked.answers);
    let exact_val = |name: &str| {
        let id = baked
            .plan
            .resources
            .iter()
            .position(|r| baked.plan.str(r.name) == name)
            .unwrap();
        assert!(
            baked
                .plan
                .bytes(baked.plan.resources[id].initial)
                .is_empty(),
            "{name} must stay out of baked.plan when route-scoped"
        );
        decoded.rows[&id][0].1.clone()
    };
    assert_eq!(exact_val("a#else"), Some(Value::Number(1.0)));
    assert_eq!(exact_val("b#else"), Some(Value::Number(2.0)));

    // Root `st` and child `val` both retain distinct `(args, value)` answers for `/` and `/client`.
    let st_entries = &decoded.rows[&row_id("st")];
    assert_eq!(
        st_entries,
        &vec![
            (
                vec![Value::str("home"), Value::str("sf")],
                Some(Value::str("home:sf"))
            ),
            (
                vec![Value::str("client"), Value::str("mv")],
                Some(Value::str("client:mv"))
            ),
        ]
    );
    let val_entries = &decoded.rows[&row_id("val")];
    assert_eq!(
        val_entries,
        &vec![
            (vec![Value::str("home")], Some(Value::Number(7.0))),
            (vec![Value::str("client")], Some(Value::Number(42.0))),
        ]
    );

    // An `else` reading the ambient clock is refused with the prescribed guidance.
    let clock_src = "component App
  resource shop = live() as shape number else clockSeed()
  view
    text `${shop}`
";
    let err = web_bake::bake(
        contract::compile(clock_src).unwrap(),
        || Ok(Stateful::default()),
        None,
        false,
    )
    .unwrap_err();
    assert!(
        err.contains("`shop#else`")
            && err.contains("source `clockSeed`")
            && err.contains("ambient clock")
            && err.contains("`Answer::Now`")
            && err.contains("`else empty(…)`"),
        "{err}"
    );

    // Module-sticky entropy taint from another source in the same session refuses the `else`.
    let sticky_src = "component App
  resource other = randOther() as shape string
  resource shop = live() as shape number else bumpA()
  view
    column
      text other
      text `${shop}`
";
    let err = web_bake::bake(
        contract::compile(sticky_src).unwrap(),
        || Ok(Stateful::default()),
        None,
        false,
    )
    .unwrap_err();
    assert!(
        err.contains("`shop#else`") && err.contains("draws randomness"),
        "{err}"
    );

    // Mixed mode (`validate_only = true`) validates Rust-owned `else` rows and leaves them unbaked.
    let mixed_src = "component App
  resource a = live() as shape number else bumpA()
  resource b = live() as shape number else bumpB()
  view
    text `${a},${b}`
";
    let rust_only = vec!["bumpB".to_string()];
    let mixed_baked = web_bake::bake(
        contract::compile(mixed_src).unwrap(),
        || Ok(Stateful::default()),
        Some(&rust_only),
        true,
    )
    .unwrap();
    let initial_len = |name: &str| {
        mixed_baked
            .plan
            .resources
            .iter()
            .find(|r| mixed_baked.plan.str(r.name) == name)
            .unwrap()
            .initial
            .len
    };
    assert_eq!(initial_len("a#else"), 0);
    assert_eq!(initial_len("b#else"), 0);
    assert!(mixed_baked.answers.is_empty());
}

#[test]
fn web_bake_propagates_clock_and_entropy_taint_through_shared_store_writes() {
    struct FakeMixed {
        taint_clock: bool,
        taint_entropy: bool,
        write_key: &'static str,
        read_key: &'static str,
    }
    impl DataSource for FakeMixed {
        fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(source.into()))
        }
        fn ambient_taint(&self, source: &str) -> (bool, bool) {
            if source == "tsWrite" {
                (self.taint_clock, self.taint_entropy)
            } else {
                (false, false)
            }
        }
        fn answer(
            &mut self,
            store: &mut Store,
            source: &str,
            _: &[Value],
        ) -> Result<Answer, DataError> {
            match source {
                "tsWrite" => {
                    if self.taint_clock {
                        store.observe_clock();
                    }
                    if self.taint_entropy {
                        store.observe_entropy();
                    }
                    store
                        .set(self.write_key, "tainted")
                        .map_err(DataError::from)?;
                    Ok(Answer::Now(Value::str("ok")))
                }
                "rustLive" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                "rustSeed" => {
                    let v = store.get(self.read_key).unwrap_or("default").to_owned();
                    Ok(Answer::Now(Value::from(v)))
                }
                _ => Err(DataError::UnknownSource(source.into())),
            }
        }
        fn grants(&self) -> &str {
            "net.fetch https://example.test\nsecret.keep shared\nsecret.keep ts_only\nsecret.keep rust_only\n"
        }
    }

    let src = "component App
  resource writer = tsWrite() as shape string
  resource shop = rustLive() as shape string else rustSeed()
  view
    column
      text writer
      text shop
";
    let plan = contract::compile(src).unwrap();
    let rust_sources = vec!["rustLive".to_string(), "rustSeed".to_string()];

    // Shared key written with entropy -> Rust `else` reading it is refused.
    let err = web_bake::bake_with_options(
        plan.clone(),
        || {
            Ok(FakeMixed {
                taint_clock: false,
                taint_entropy: true,
                write_key: "shared",
                read_key: "shared",
            })
        },
        BakeOptions {
            rust_sources: Some(&rust_sources),
            js_secrets: Some(BTreeSet::from(["shared".into(), "ts_only".into()])),
            rust_secrets: Some(BTreeSet::from(["shared".into(), "rust_only".into()])),
            validate_only: true,
            ..BakeOptions::default()
        },
    )
    .unwrap_err();
    assert!(
        err.contains("`shop#else`") && err.contains("draws randomness"),
        "{err}"
    );

    // Shared key written with ambient clock -> Rust `else` reading it is refused.
    let err = web_bake::bake_with_options(
        plan.clone(),
        || {
            Ok(FakeMixed {
                taint_clock: true,
                taint_entropy: false,
                write_key: "shared",
                read_key: "shared",
            })
        },
        BakeOptions {
            rust_sources: Some(&rust_sources),
            js_secrets: Some(BTreeSet::from(["shared".into(), "ts_only".into()])),
            rust_secrets: Some(BTreeSet::from(["shared".into(), "rust_only".into()])),
            validate_only: true,
            ..BakeOptions::default()
        },
    )
    .unwrap_err();
    assert!(
        err.contains("`shop#else`") && err.contains("ambient clock"),
        "{err}"
    );

    // Both `shared` and `profile` are granted to Rust: TS writes a timestamp to
    // `shared`, Rust reads only `profile` -> per-key tracking allows the seed!
    let ok_per_key = web_bake::bake_with_options(
        plan.clone(),
        || {
            Ok(FakeMixed {
                taint_clock: true,
                taint_entropy: false,
                write_key: "shared",
                read_key: "profile",
            })
        },
        BakeOptions {
            rust_sources: Some(&rust_sources),
            js_secrets: Some(BTreeSet::from(["shared".into()])),
            rust_secrets: Some(BTreeSet::from(["shared".into(), "profile".into()])),
            validate_only: true,
            ..BakeOptions::default()
        },
    )
    .unwrap();
    let per_key_row = ok_per_key
        .plan
        .resources
        .iter()
        .find(|r| ok_per_key.plan.str(r.name) == "shop#else")
        .unwrap();
    assert!(ok_per_key.plan.bytes(per_key_row.initial).is_empty());

    // Disjoint secret (`ts_only` vs `rust_only`): Rust cannot read `ts_only`, so no false positive.
    let ok = web_bake::bake_with_options(
        plan,
        || {
            Ok(FakeMixed {
                taint_clock: false,
                taint_entropy: true,
                write_key: "ts_only",
                read_key: "rust_only",
            })
        },
        BakeOptions {
            rust_sources: Some(&rust_sources),
            js_secrets: Some(BTreeSet::from(["ts_only".into()])),
            rust_secrets: Some(BTreeSet::from(["rust_only".into()])),
            validate_only: true,
            ..BakeOptions::default()
        },
    )
    .unwrap();
    let row = ok
        .plan
        .resources
        .iter()
        .find(|r| ok.plan.str(r.name) == "shop#else")
        .unwrap();
    assert!(ok.plan.bytes(row.initial).is_empty());
}

#[test]
fn web_bake_covers_locales_validates_every_route_tracks_arg_taint_and_keeps_single_arg_match() {
    // 1. Multi-locale `else seed(t("label"))`: every supported locale table is baked.
    {
        let dir =
            std::env::temp_dir().join(format!("exact-web-bake-locales-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("strings")).unwrap();
        std::fs::write(dir.join("strings/en.json"), r#"{"label":"Shop"}"#).unwrap();
        std::fs::write(dir.join("strings/fr.json"), r#"{"label":"Boutique"}"#).unwrap();
        std::fs::write(
            dir.join("app.contract"),
            "routes nav
  home \"/\"
  client \"/client\"

component App
  resource shop = live() as shape string else seed(t(\"label\"))
  view
    text shop
",
        )
        .unwrap();
        let (plan, _) = contract::compile_path_all(&dir.join("app.contract"), false).unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        struct LocData;
        impl DataSource for LocData {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(
                &mut self,
                _: &mut Store,
                s: &str,
                args: &[Value],
            ) -> Result<Answer, DataError> {
                match s {
                    "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                    "seed" => {
                        let label = args.first().and_then(Value::as_str).unwrap_or("");
                        Ok(Answer::Now(Value::from(format!("seeded:{label}"))))
                    }
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\n"
            }
        }
        assert_eq!(
            web_bake::bake_locales(&plan),
            vec![Some("en".into()), Some("fr".into())]
        );
        let baked = web_bake::bake(plan, || Ok(LocData), None, false).unwrap();
        let row_id = baked
            .plan
            .resources
            .iter()
            .position(|r| baked.plan.str(r.name) == "shop#else")
            .unwrap();
        assert_eq!(
            baked.answers.rows.get(&row_id),
            Some(&vec![
                (vec![Value::str("Shop")], Some(Value::str("seeded:Shop"))),
                (
                    vec![Value::str("Boutique")],
                    Some(Value::str("seeded:Boutique"))
                ),
            ])
        );
    }

    // 2. An `else` that answers `Now` on `/` and `Later` on `/client` via a
    // route-dependent store write must refuse the build naming `/client`.
    {
        struct RouteStoreData;
        impl DataSource for RouteStoreData {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(
                &mut self,
                store: &mut Store,
                s: &str,
                args: &[Value],
            ) -> Result<Answer, DataError> {
                match s {
                    "writeRoute" => {
                        let name = args.first().and_then(Value::as_str).unwrap_or("");
                        store.set("route", name).map_err(DataError::from)?;
                        Ok(Answer::Now(Value::str(name)))
                    }
                    "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                    "routeSeed" => {
                        if store.get("route") == Some("client") {
                            Ok(Answer::Later(Request::get("https://example.test/seed")))
                        } else {
                            Ok(Answer::Now(Value::str("home-seed")))
                        }
                    }
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\nsecret.keep route\n"
            }
        }
        let src = "routes nav
  home \"/\"
  client \"/client\"

component App
  resource marker = writeRoute(top(nav).name) as shape string
  resource shop = live() as shape string else routeSeed()
  view
    column
      text marker
      text shop
";
        let err = web_bake::bake(
            contract::compile(src).unwrap(),
            || Ok(RouteStoreData),
            None,
            false,
        )
        .unwrap_err();
        assert!(
            err.contains("`shop#else`")
                && err.contains("answers later")
                && err.contains("`/client`"),
            "{err}"
        );
    }

    // 3. Argument-carried clock taint: TS returns clock-derived string, Rust
    // resource saves its argument in module state, and `rustSeed()` returns it.
    {
        #[derive(Default)]
        struct ArgLeak {
            saved: String,
        }
        impl DataSource for ArgLeak {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(
                &mut self,
                store: &mut Store,
                s: &str,
                args: &[Value],
            ) -> Result<Answer, DataError> {
                match s {
                    "tsClock" => {
                        store.observe_clock();
                        Ok(Answer::Now(Value::str("1733561117000")))
                    }
                    "rustRecord" => {
                        self.saved = args
                            .first()
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        Ok(Answer::Now(Value::str("recorded")))
                    }
                    "rustLive" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                    "rustSeed" => Ok(Answer::Now(Value::from(self.saved.clone()))),
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\n"
            }
        }
        let src = "routes nav
  home \"/\"
  client \"/client\"

component App
  resource stamp = tsClock() as shape string
  resource rec = rustRecord(stamp) as shape string
  resource shop = rustLive() as shape string else rustSeed()
  view
    column
      text rec
      text shop
";
        let rust_sources = vec![
            "rustRecord".to_owned(),
            "rustLive".to_owned(),
            "rustSeed".to_owned(),
        ];
        let err = web_bake::bake_with_options(
            contract::compile(src).unwrap(),
            || Ok(ArgLeak::default()),
            BakeOptions {
                rust_sources: Some(&rust_sources),
                validate_only: true,
                ..BakeOptions::default()
            },
        )
        .unwrap_err();
        assert!(
            err.contains("`shop#else`") && err.contains("ambient clock"),
            "{err}"
        );
    }

    // 4. Single static route `/` beside `/item/:id` preserves argument matching
    // in `BakedAnswers` for `routeLabel(top(nav).name)` so `/item/42` shows its
    // declared placeholder instead of `"home"`.
    {
        struct SingleRouteData;
        impl DataSource for SingleRouteData {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(
                &mut self,
                _: &mut Store,
                s: &str,
                args: &[Value],
            ) -> Result<Answer, DataError> {
                match s {
                    "routeLabel" => Ok(Answer::Now(Value::record(vec![args[0].clone()]))),
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
        }
        let src = "shape Label
  text: string

routes nav
  home \"/\"
  item \"/item/:id\"

component App
  resource label = routeLabel(top(nav).name) as shape Label else empty(text=\"waiting\")
  view
    text label.text
";
        let plan = contract::compile(src).unwrap();
        assert_eq!(web_bake::static_client_routes(&plan), vec!["/"]);
        let baked = web_bake::bake(plan, || Ok(SingleRouteData), None, false).unwrap();
        let row_id = baked
            .plan
            .resources
            .iter()
            .position(|r| baked.plan.str(r.name) == "label")
            .unwrap();
        assert_eq!(
            baked.answers.rows.get(&row_id),
            Some(&vec![(
                vec![Value::str("home")],
                Some(Value::record(vec![Value::str("home")])),
            )])
        );
    }
}

#[test]
fn web_bake_isolates_passes_defers_ambiguous_answers_tracks_equal_writes_dynamic_rows_and_caps_entries(
) {
    // 1. Fresh provider per route/locale: `seed()` answering `Now` on its first
    // call and `Later` thereafter succeeds on both `/` and `/client`.
    {
        #[derive(Default)]
        struct OnceSeed {
            called: usize,
        }
        impl DataSource for OnceSeed {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(&mut self, _: &mut Store, s: &str, _: &[Value]) -> Result<Answer, DataError> {
                match s {
                    "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                    "seed" => {
                        self.called += 1;
                        if self.called == 1 {
                            Ok(Answer::Now(Value::str("first")))
                        } else {
                            Ok(Answer::Later(Request::get("https://example.test/later")))
                        }
                    }
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\n"
            }
        }
        let src = "routes nav
  home \"/\"
  client \"/client\"

component App
  resource shop = live() as shape string else seed()
  view
    text shop
";
        let baked = web_bake::bake(
            contract::compile(src).unwrap(),
            || Ok(OnceSeed::default()),
            None,
            false,
        )
        .unwrap();
        let row = baked
            .plan
            .resources
            .iter()
            .find(|r| baked.plan.str(r.name) == "shop#else")
            .unwrap();
        assert_eq!(
            Value::from_bytes(baked.plan.bytes(row.initial)).unwrap(),
            Value::str("first")
        );
    }

    // 2. Ambiguous duplicate arguments: `marker(top(nav).name)` saves route in
    // module state and 0-arg `seed()` returns it (`"home"` vs `"client"`).
    // The bake must not emit `"home"` as settled for every route; it defers the
    // ambiguous `else` row so the page waits for Wasm and asks it live.
    {
        #[derive(Default)]
        struct RouteStateful {
            route: String,
        }
        impl DataSource for RouteStateful {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(
                &mut self,
                _: &mut Store,
                s: &str,
                args: &[Value],
            ) -> Result<Answer, DataError> {
                match s {
                    "marker" => {
                        self.route = args
                            .first()
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        Ok(Answer::Now(Value::from(self.route.clone())))
                    }
                    "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                    "seed" => Ok(Answer::Now(Value::from(self.route.clone()))),
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\n"
            }
        }
        let src = "routes nav
  home \"/\"
  client \"/client\"

component App
  resource m = marker(top(nav).name) as shape string
  resource shop = live() as shape string else seed()
  view
    column
      text m
      text shop
";
        let baked = web_bake::bake(
            contract::compile(src).unwrap(),
            || Ok(RouteStateful::default()),
            None,
            false,
        )
        .unwrap();
        let seed_idx = baked
            .plan
            .resources
            .iter()
            .position(|r| baked.plan.str(r.name) == "shop#else")
            .unwrap();
        assert!(baked
            .plan
            .bytes(baked.plan.resources[seed_idx].initial)
            .is_empty());
        assert!(!baked.answers.rows.contains_key(&seed_idx));
    }

    // 3. Equal-value tainted overwrite: TS writes `"0"` cleanly to `shared`,
    // then writes `"0"` again while clock-tainted; Rust `else` reading `shared`
    // must be refused. Conversely, a clean overwrite from an untainted provider
    // replaces a prior key's taint so a subsequent reader succeeds.
    {
        struct EqualWrite {
            clean_reset: bool,
        }
        impl DataSource for EqualWrite {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(
                &mut self,
                store: &mut Store,
                s: &str,
                _: &[Value],
            ) -> Result<Answer, DataError> {
                match s {
                    "tsInit" => {
                        store.set("shared", "0").map_err(DataError::from)?;
                        Ok(Answer::Now(Value::str("init")))
                    }
                    "tsStamp" => {
                        store.observe_clock();
                        store.set("shared", "0").map_err(DataError::from)?;
                        Ok(Answer::Now(Value::str("stamped")))
                    }
                    "rustClean" => {
                        if self.clean_reset {
                            store.set("shared", "fixed").map_err(DataError::from)?;
                        }
                        Ok(Answer::Now(Value::str("cleaned")))
                    }
                    "rustLive" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                    "rustSeed" => {
                        let v = store.get("shared").unwrap_or("none").to_owned();
                        Ok(Answer::Now(Value::from(v)))
                    }
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\nsecret.keep shared\n"
            }
        }
        let src = "component App
  resource a = tsInit() as shape string
  resource b = tsStamp() as shape string
  resource c = rustClean() as shape string
  resource shop = rustLive() as shape string else rustSeed()
  view
    column
      text a
      text b
      text c
      text shop
";
        let plan = contract::compile(src).unwrap();
        let rust_sources = vec![
            "rustClean".to_owned(),
            "rustLive".to_owned(),
            "rustSeed".to_owned(),
        ];
        let err = web_bake::bake_with_options(
            plan.clone(),
            || Ok(EqualWrite { clean_reset: false }),
            BakeOptions {
                rust_sources: Some(&rust_sources),
                js_secrets: Some(BTreeSet::from(["shared".into()])),
                rust_secrets: Some(BTreeSet::from(["shared".into()])),
                validate_only: true,
                ..BakeOptions::default()
            },
        )
        .unwrap_err();
        assert!(
            err.contains("`shop#else`") && err.contains("ambient clock"),
            "{err}"
        );
        let cleaned = web_bake::bake_with_options(
            plan,
            || Ok(EqualWrite { clean_reset: true }),
            BakeOptions {
                rust_sources: Some(&rust_sources),
                js_secrets: Some(BTreeSet::from(["shared".into()])),
                rust_secrets: Some(BTreeSet::from(["shared".into()])),
                validate_only: true,
                ..BakeOptions::default()
            },
        )
        .unwrap();
        let row = cleaned
            .plan
            .resources
            .iter()
            .find(|r| cleaned.plan.str(r.name) == "shop#else")
            .unwrap();
        assert!(cleaned.plan.bytes(row.initial).is_empty());
    }

    // 4. Dynamic `each` members and child-owned resources resolve to their
    // declaring plan row so argument-carried clock taint propagates into the
    // receiving provider (forward and reverse) and through `current(...)`.
    {
        #[derive(Default)]
        struct DynamicLeak {
            saved: String,
        }
        impl DataSource for DynamicLeak {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(
                &mut self,
                store: &mut Store,
                s: &str,
                args: &[Value],
            ) -> Result<Answer, DataError> {
                match s {
                    "tsClockList" => {
                        store.observe_clock();
                        Ok(Answer::Now(Value::list(vec![Value::str("0")])))
                    }
                    "tsIds" => Ok(Answer::Now(Value::list(vec![Value::str("a")]))),
                    "tsClock" => {
                        store.observe_clock();
                        Ok(Answer::Now(Value::str("0")))
                    }
                    "tsStamp" => {
                        store.observe_clock();
                        Ok(Answer::Now(Value::str("0")))
                    }
                    "rustRecord" => {
                        self.saved = format!("{:?}", args);
                        Ok(Answer::Now(Value::str("ok")))
                    }
                    "rustLive" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                    "rustSeed" => Ok(Answer::Now(Value::from(self.saved.clone()))),
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\n"
            }
        }
        let rust_sources = vec![
            "rustRecord".to_owned(),
            "rustLive".to_owned(),
            "rustSeed".to_owned(),
        ];
        for (label, src) in [
            (
                "each-member-arg",
                "component App
  resource ids = tsClockList() as shape string[]
  resource rows = rustRecord(id) for id in ids key=id as shape string
  resource shop = rustLive() as shape string else rustSeed()
  view
    column
      text shop
      for r in rows key=r
        text r
",
            ),
            (
                "owned-child-arg",
                "routes nav
  home \"/\"
  client \"/client\"

component App
  resource stamp = tsClock() as shape string
  resource shop = rustLive() as shape string else rustSeed()
  view
    main
      for e in stack(nav) key=e.id
        column
          text shop
          Child(label=stamp)

component Child
  props
    label: string
  resource rec = rustRecord(label) as shape string
  view
    text rec
",
            ),
            (
                "reverse-ts-each-to-rust",
                "component App
  resource ids = tsIds() as shape string[]
  resource stamps = tsStamp(id) for id in ids key=id as shape string
  resource rec = rustRecord(stamps.join(\",\")) as shape string
  resource shop = rustLive() as shape string else rustSeed()
  view
    column
      text rec
      text shop
",
            ),
            (
                "current-resource-dep",
                "component App
  resource stamp = tsClock() as shape string
  resource rec = rustRecord(current(stamp).toString()) as shape string
  resource shop = rustLive() as shape string else rustSeed()
  view
    column
      text rec
      text shop
",
            ),
        ] {
            let err = web_bake::bake_with_options(
                contract::compile(src).unwrap(),
                || Ok(DynamicLeak::default()),
                BakeOptions {
                    rust_sources: Some(&rust_sources),
                    validate_only: true,
                    ..BakeOptions::default()
                },
            )
            .unwrap_err();
            assert!(
                err.contains("`shop#else`") && err.contains("ambient clock"),
                "{label}: {err}"
            );
        }
    }

    // 5. Owned child resource under `if` across static routes retains distinct
    // `(args, value)` answers per route (and `web_bake::tests` directly checks
    // the 4,096-entry cap without debug panics).
    {
        struct ManyOwned;
        impl DataSource for ManyOwned {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(
                &mut self,
                _: &mut Store,
                s: &str,
                args: &[Value],
            ) -> Result<Answer, DataError> {
                match s {
                    "cell" => {
                        let r = args.first().and_then(Value::as_str).unwrap_or("");
                        let k = args.get(1).and_then(Value::as_str).unwrap_or("");
                        Ok(Answer::Now(Value::from(format!("{r}:{k}"))))
                    }
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
        }
        let src = "routes nav
  home \"/\"
  r0 \"/r0\"
  r1 \"/r1\"

component App
  state on = true
  view
    column
      if on
        Cell(route=top(nav).name, k=\"a\")

component Cell
  props
    route: string
    k: string
  resource v = cell(route, k) as shape string
  view
    text v
";
        let baked = web_bake::bake(
            contract::compile(src).unwrap(),
            || Ok(ManyOwned),
            None,
            false,
        )
        .unwrap();
        let cell_idx = baked
            .plan
            .resources
            .iter()
            .position(|r| baked.plan.str(r.name).starts_with("v#") || baked.plan.str(r.name) == "v")
            .unwrap();
        assert_eq!(baked.answers.rows[&cell_idx].len(), 3);
        assert_eq!(baked.answers.routes, vec!["/", "/r0", "/r1"]);
    }
}

#[test]
fn partial_bake_round_9_regressions() {
    // 1. `exactTime()` inputs exclude only the dependent resource (via `dated`)
    // and never promote to module-sticky ambient clock/entropy taint on an
    // unrelated static resource or an `else` source (LLP 1027.000.000 D2).
    {
        struct TimedData;
        impl DataSource for TimedData {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(
                &mut self,
                _: &mut Store,
                s: &str,
                args: &[Value],
            ) -> Result<Answer, DataError> {
                match s {
                    "fetchFeed" => Ok(Answer::Later(Request::get("https://example.test/feed"))),
                    "seedFeed" => Ok(Answer::Now(Value::str("seed-feed"))),
                    "loadLibrary" => Ok(Answer::Now(Value::from(format!(
                        "lib:{}",
                        match args.first() {
                            Some(Value::Number(n)) => *n,
                            _ => -1.0,
                        }
                    )))),
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\n"
            }
        }
        for (label, time_shape, feed_arg, bake_else) in [
            (
                "epoch-and-seed",
                "shape Time\n  epochAtZero: number\n  seed: number\n",
                "time.epochAtZero",
                false,
            ),
            (
                "resolved-locale",
                "shape Time\n  resolvedLocale: string\n",
                "time.resolvedLocale",
                true,
            ),
        ] {
            let src = format!(
                "{time_shape}component App\n  resource time = exactTime() as shape Time\n  resource feed = fetchFeed({feed_arg}) as shape string else seedFeed()\n  resource chips = loadLibrary(1) as shape string\n  view\n    column\n      text feed\n      text chips\n"
            );
            let baked = web_bake::bake(
                contract::compile(&src).unwrap(),
                || Ok(TimedData),
                None,
                false,
            )
            .unwrap_or_else(|e| panic!("{label}: {e}"));
            let row_id = |name: &str| {
                baked
                    .plan
                    .resources
                    .iter()
                    .position(|r| baked.plan.str(r.name) == name)
                    .unwrap()
            };
            let feed_id = row_id("feed");
            assert!(
                baked
                    .plan
                    .bytes(baked.plan.resources[feed_id].initial)
                    .is_empty(),
                "{label}: feed must stay unbaked"
            );
            let else_id = row_id("feed#else");
            if bake_else {
                assert_eq!(
                    baked.answers.rows.get(&else_id),
                    Some(&vec![(vec![], Some(Value::str("seed-feed")))]),
                    "{label}: feed#else stays baked in BakedAnswers beside arg-taking chips"
                );
            } else {
                assert!(
                    baked
                        .plan
                        .bytes(baked.plan.resources[else_id].initial)
                        .is_empty()
                        && !baked.answers.rows.contains_key(&else_id),
                    "{label}: feed#else stays live when another Rust call reads device exactTime"
                );
            }
            let chips_id = row_id("chips");
            assert!(
                baked
                    .plan
                    .bytes(baked.plan.resources[chips_id].initial)
                    .is_empty(),
                "{label}: arg-taking chips stays out of baked.plan"
            );
            assert_eq!(
                baked.answers.rows.get(&chips_id),
                Some(&vec![(vec![Value::Number(1.0)], Some(Value::str("lib:1")))]),
                "{label}: unrelated static chips stays in BakedAnswers"
            );
        }
    }

    // 2. Pending outcomes conflict with settled answers for the same arguments
    // across baked routes (root and owned, in either order), suppressing the
    // cached value so `/client` shows its fallback while pending.
    {
        #[derive(Default)]
        struct PendingConflict {
            route: String,
            flip: bool,
        }
        impl DataSource for PendingConflict {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(
                &mut self,
                _: &mut Store,
                s: &str,
                args: &[Value],
            ) -> Result<Answer, DataError> {
                match s {
                    "mark" => {
                        self.route = args[0].as_str().unwrap_or("").to_owned();
                        Ok(Answer::Now(Value::from(self.route.clone())))
                    }
                    "loadZero" => {
                        let settled_route = if self.flip { "client" } else { "home" };
                        if self.route == settled_route {
                            Ok(Answer::Now(Value::str("home-only")))
                        } else {
                            Ok(Answer::Later(Request::get("https://example.test/load")))
                        }
                    }
                    "loadKey" => {
                        let key = args[0].as_str().unwrap_or("");
                        if key == "unique" {
                            Ok(Answer::Now(Value::str("unique-ok")))
                        } else if self.route == "home" {
                            Ok(Answer::Now(Value::str("home-same")))
                        } else {
                            Ok(Answer::Later(Request::get("https://example.test/key")))
                        }
                    }
                    "childLoad" => {
                        if self.route == "home" {
                            Ok(Answer::Now(Value::str("child-home-only")))
                        } else {
                            Ok(Answer::Later(Request::get("https://example.test/child")))
                        }
                    }
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\n"
            }
        }
        let src = "routes nav\n  home \"/\"\n  client \"/client\"\n  other \"/other\"\ncomponent App\n  resource m = mark(top(nav).name) as shape string\n  resource z = loadZero() as shape string else empty()\n  resource k = loadKey(top(nav).name == \"other\" ? \"unique\" : \"same\") as shape string else empty()\n  view\n    main\n      for e in stack(nav) key=e.id\n        column\n          text m\n          text z\n          text k\n          Child(tag=\"fixed\")\ncomponent Child\n  props\n    tag: string\n  resource c = childLoad(tag) as shape string else empty()\n  view\n    text c\n";
        for flip in [false, true] {
            let baked = web_bake::bake(
                contract::compile(src).unwrap(),
                || {
                    Ok(PendingConflict {
                        route: String::new(),
                        flip,
                    })
                },
                None,
                false,
            )
            .unwrap();
            let idx = |prefix: &str| {
                baked
                    .plan
                    .resources
                    .iter()
                    .position(|r| {
                        baked.plan.str(r.name) == prefix
                            || baked.plan.str(r.name).starts_with(&format!("{prefix}#"))
                    })
                    .unwrap()
            };
            let z_idx = idx("z");
            let k_idx = idx("k");
            let c_idx = idx("c");
            assert!(
                baked
                    .plan
                    .bytes(baked.plan.resources[z_idx].initial)
                    .is_empty()
                    && !baked.answers.rows.contains_key(&z_idx),
                "flip={flip}: z must be suppressed when Now conflicts with Later"
            );
            assert!(
                baked
                    .plan
                    .bytes(baked.plan.resources[c_idx].initial)
                    .is_empty()
                    && !baked.answers.rows.contains_key(&c_idx),
                "flip={flip}: owned c must be suppressed when Now conflicts with Later"
            );
            // Distinct non-conflicting arg `["unique"]` stays baked while `"same"` is suppressed.
            assert_eq!(
                baked.answers.rows.get(&k_idx),
                Some(&vec![(
                    vec![Value::str("unique")],
                    Some(Value::str("unique-ok"))
                )]),
                "flip={flip}: only non-conflicting key stays baked"
            );
        }
    }

    // 3. Exceeding `MAX_BAKE_PASSES` (4,097 static client routes) falls back to
    // unbaked runtime resolution when there is no `else source()` row, and still
    // refuses when an `else source()` row requires validation.
    {
        let mut routes_src = String::from("routes nav\n  home \"/\"\n");
        for i in 0..4096 {
            use std::fmt::Write as _;
            let _ = writeln!(routes_src, "  r{i} \"/r{i}\"");
        }
        let calls = std::rc::Rc::new(std::cell::Cell::new(0usize));
        struct Counting(std::rc::Rc<std::cell::Cell<usize>>);
        impl DataSource for Counting {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(&mut self, _: &mut Store, s: &str, _: &[Value]) -> Result<Answer, DataError> {
                self.0.set(self.0.get() + 1);
                match s {
                    "ok" | "seed" => Ok(Answer::Now(Value::str("ok"))),
                    "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\n"
            }
        }
        let opt_src = format!(
            "{routes_src}\ncomponent App\n  resource v = ok() as shape string\n  view\n    text v\n"
        );
        let opt_plan = contract::compile(&opt_src).unwrap();
        let opt_baked = web_bake::bake(opt_plan, || Ok(Counting(calls.clone())), None, false)
            .expect("optional baking over pass bound falls back cleanly");
        assert_eq!(calls.get(), 0, "must not run passes over the work bound");
        assert!(opt_baked
            .plan
            .bytes(opt_baked.plan.resources[0].initial)
            .is_empty());
        assert!(opt_baked.answers.is_empty());

        let else_src = format!(
            "{routes_src}\ncomponent App\n  resource v = live() as shape string else seed()\n  view\n    text v\n"
        );
        let err = web_bake::bake(
            contract::compile(&else_src).unwrap(),
            || Ok(Counting(calls.clone())),
            None,
            false,
        )
        .unwrap_err();
        assert!(err.contains("web bake exceeds pass bound"), "{err}");
    }

    // 4. Launch-scoped `BakedAnswers` for `/` + `/item/:id`: 0-arg `else` row
    // stays in `answers.rows` scoped to `answers.routes = ["/"]`, and round-trips
    // cleanly through `BakedAnswers::encode`/`decode`.
    {
        #[derive(Default)]
        struct Scoped(String);
        impl DataSource for Scoped {
            fn query(&mut self, s: &str, _: &[Value]) -> Result<Value, DataError> {
                Err(DataError::UnknownSource(s.into()))
            }
            fn answer(
                &mut self,
                _: &mut Store,
                s: &str,
                args: &[Value],
            ) -> Result<Answer, DataError> {
                match s {
                    "mark" => {
                        self.0 = args[0].as_str().unwrap_or("").to_owned();
                        Ok(Answer::Now(Value::from(self.0.clone())))
                    }
                    "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                    "seed" => Ok(Answer::Now(Value::from(self.0.clone()))),
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\n"
            }
        }
        let src = "routes nav\n  home \"/\"\n  item \"/item/:id\"\ncomponent App\n  resource m = mark(top(nav).name) as shape string\n  resource shop = live() as shape string else seed()\n  view\n    main\n      for e in stack(nav) key=e.id\n        column\n          text m\n          text shop\n";
        let baked = web_bake::bake(
            contract::compile(src).unwrap(),
            || Ok(Scoped::default()),
            None,
            false,
        )
        .unwrap();
        assert_eq!(baked.answers.routes, vec!["/"]);
        let else_idx = baked
            .plan
            .resources
            .iter()
            .position(|r| baked.plan.str(r.name) == "shop#else")
            .unwrap();
        assert_eq!(
            baked.answers.rows.get(&else_idx),
            Some(&vec![(vec![], Some(Value::str("home")))])
        );
        let decoded = web_bake::BakedAnswers::decode(&baked.answers.encode(), &baked.plan).unwrap();
        assert_eq!(decoded, baked.answers);
    }
}
