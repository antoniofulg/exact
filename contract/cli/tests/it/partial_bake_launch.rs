//! Web-bake regression tests for route-scoped plan isolation, device-specific
//! preceding calls, and store-writing fallbacks (expo/exact#3608).

use contract::web_bake::{self, BakeOptions};
use exact_kernel::Kernel;
use exact_plan::Value;
use exact_runner::{Answer, DataError, DataSource, Request, Runner, Store};
use std::collections::BTreeSet;

/// Route-scoped answers live in `BakedAnswers` only, never in `baked.plan`'s
/// resource `initial`/`initial_args`, so a Rust renderer (`render=build`) using
/// the plan runs `/story` live instead of adopting `/`’s answer.
#[test]
fn route_scoped_answers_stay_out_of_baked_plan_for_render_build() {
    #[derive(Default)]
    struct RouteState(String);
    impl DataSource for RouteState {
        fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(source.into()))
        }
        fn answer(
            &mut self,
            _: &mut Store,
            source: &str,
            args: &[Value],
        ) -> Result<Answer, DataError> {
            match source {
                "mark" => {
                    self.0 = args[0].as_str().unwrap_or("").to_owned();
                    Ok(Answer::Now(Value::from(self.0.clone())))
                }
                "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                "seed" => Ok(Answer::Now(Value::from(self.0.clone()))),
                _ => Err(DataError::UnknownSource(source.into())),
            }
        }
        fn grants(&self) -> &str {
            "net.fetch https://example.test\n"
        }
    }

    let src = "routes nav
  home \"/\"
  story \"/story\" render=build

component App
  resource marker = mark(top(nav).name) as shape string
  resource shop = live() as shape string else seed()
  view
    main
      for e in stack(nav) key=e.id
        column
          text marker
          text shop
";
    let unbaked = contract::compile(src).unwrap();
    let baked = web_bake::bake(unbaked, || Ok(RouteState::default()), None, false).unwrap();

    let seed_idx = baked
        .plan
        .resources
        .iter()
        .position(|r| baked.plan.str(r.name) == "shop#else")
        .unwrap();
    assert_eq!(baked.answers.routes, vec!["/".to_owned()]);
    assert_eq!(
        baked.answers.rows.get(&seed_idx),
        Some(&vec![(vec![], Some(Value::str("home")))])
    );
    assert!(
        baked
            .plan
            .bytes(baked.plan.resources[seed_idx].initial)
            .is_empty(),
        "route-scoped answer must stay in BakedAnswers, not Plan.resources.initial"
    );

    // Booting `/story` through the Rust runner must evaluate `seed()` live as `"story"`.
    let runner = Runner::boot_at(
        baked.plan.clone(),
        RouteState::default(),
        Kernel::detached(),
        Default::default(),
        "/story",
        0.0,
        Default::default(),
    )
    .unwrap();
    assert_eq!(runner.resource("marker"), Some(&Value::str("story")));
    assert_eq!(runner.resource("shop#else"), Some(&Value::str("story")));
}

/// When any Rust resource receives a device-specific launch input (persisted
/// state, a persisted `when` gate, `#format`, host facts, query/fragment, or
/// another Rust resource reading the store), 0-arg `else` rows are validated
/// but left unbaked so the launch runs them live against the provider. An
/// unrelated persisted slot read only by the view does not suppress baking.
#[test]
fn preceding_device_specific_rust_calls_keep_zero_arg_fallbacks_live() {
    #[derive(Default)]
    struct SavedSeed {
        saved: String,
        reads_store_in_mark: bool,
        fail_seed: bool,
    }
    impl DataSource for SavedSeed {
        fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(source.into()))
        }
        fn answer(
            &mut self,
            store: &mut Store,
            source: &str,
            args: &[Value],
        ) -> Result<Answer, DataError> {
            match source {
                "mark" => {
                    self.saved = if self.reads_store_in_mark {
                        store.get("shop").unwrap_or("A").to_owned()
                    } else {
                        args.first()
                            .and_then(Value::as_str)
                            .unwrap_or("marked")
                            .to_owned()
                    };
                    Ok(Answer::Now(Value::from(self.saved.clone())))
                }
                "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                "seed" => {
                    if self.fail_seed {
                        Ok(Answer::Later(Request::get("https://example.test/seed")))
                    } else {
                        Ok(Answer::Now(Value::from(self.saved.clone())))
                    }
                }
                _ => Err(DataError::UnknownSource(source.into())),
            }
        }
        fn grants(&self) -> &str {
            "net.fetch https://example.test\nsecret.keep shop\n"
        }
    }

    // 1. Preceding Rust call takes persisted state directly (`mark(shop)`).
    let persisted_src = "component App
  state shop = \"A\" persist
  resource marker = mark(shop) as shape string
  resource live = live() as shape string else seed()
  view
    column
      text marker
      text live
";
    let persisted_plan = contract::compile(persisted_src).unwrap();
    let baked = web_bake::bake(
        persisted_plan.clone(),
        || Ok(SavedSeed::default()),
        None,
        false,
    )
    .unwrap();
    let seed_idx = baked
        .plan
        .resources
        .iter()
        .position(|r| baked.plan.str(r.name) == "live#else")
        .unwrap();
    assert!(
        baked
            .plan
            .bytes(baked.plan.resources[seed_idx].initial)
            .is_empty()
            && !baked.answers.rows.contains_key(&seed_idx),
        "0-arg fallback behind persisted Rust call must stay unbaked"
    );

    // Invalid fallback behind persisted Rust call is still refused at build.
    let refused = web_bake::bake(
        persisted_plan,
        || {
            Ok(SavedSeed {
                fail_seed: true,
                ..SavedSeed::default()
            })
        },
        None,
        false,
    )
    .unwrap_err();
    assert!(
        refused.contains("`live#else`") && refused.contains("answers later"),
        "{refused}"
    );

    // 2. Preceding Rust call gated by persisted state (`when show`).
    let gated_src = "component App
  state show = true persist
  resource marker = mark(\"A\") when show as shape string
  resource live = live() as shape string else seed()
  view
    column
      text marker
      text live
";
    let gated = web_bake::bake(
        contract::compile(gated_src).unwrap(),
        || Ok(SavedSeed::default()),
        None,
        false,
    )
    .unwrap();
    let gated_seed = gated
        .plan
        .resources
        .iter()
        .position(|r| gated.plan.str(r.name) == "live#else")
        .unwrap();
    assert!(
        gated
            .plan
            .bytes(gated.plan.resources[gated_seed].initial)
            .is_empty()
            && !gated.answers.rows.contains_key(&gated_seed),
        "0-arg fallback behind persisted-gated Rust call must stay unbaked"
    );

    // 3. Preceding Rust call reads a granted secret directly (`store.get("shop")`).
    let store_mark_src = "component App
  resource marker = mark() as shape string
  resource live = live() as shape string else seed()
  view
    column
      text marker
      text live
";
    let store_mark = web_bake::bake(
        contract::compile(store_mark_src).unwrap(),
        || {
            Ok(SavedSeed {
                reads_store_in_mark: true,
                ..SavedSeed::default()
            })
        },
        None,
        false,
    )
    .unwrap();
    let store_seed = store_mark
        .plan
        .resources
        .iter()
        .position(|r| store_mark.plan.str(r.name) == "live#else")
        .unwrap();
    assert!(
        store_mark
            .plan
            .bytes(store_mark.plan.resources[store_seed].initial)
            .is_empty()
            && !store_mark.answers.rows.contains_key(&store_seed),
        "0-arg fallback behind a store-reading Rust call must stay unbaked"
    );

    // 4. Preceding Rust call reads query parameter (`searchParam`).
    let query_src = "routes nav
  home \"/\"

component App
  resource marker = mark(searchParam(top(nav), \"shop\")) as shape string
  resource live = live() as shape string else seed()
  view
    column
      text marker
      text live
";
    let query_baked = web_bake::bake(
        contract::compile(query_src).unwrap(),
        || Ok(SavedSeed::default()),
        None,
        false,
    )
    .unwrap();
    let query_seed = query_baked
        .plan
        .resources
        .iter()
        .position(|r| query_baked.plan.str(r.name) == "live#else")
        .unwrap();
    assert!(
        query_baked
            .plan
            .bytes(query_baked.plan.resources[query_seed].initial)
            .is_empty()
            && !query_baked.answers.rows.contains_key(&query_seed),
        "0-arg fallback behind query-reading Rust call must stay unbaked"
    );

    // 5. Unrelated persisted slot read only by the view does NOT suppress baking.
    let view_only_src = "component App
  state count = 0 persist
  resource live = live() as shape string else seed()
  view
    column
      text `${count}`
      text live
";
    let view_only = web_bake::bake(
        contract::compile(view_only_src).unwrap(),
        || {
            Ok(SavedSeed {
                saved: "compiled".into(),
                ..SavedSeed::default()
            })
        },
        None,
        false,
    )
    .unwrap();
    let view_seed = view_only
        .plan
        .resources
        .iter()
        .position(|r| view_only.plan.str(r.name) == "live#else")
        .unwrap();
    assert_eq!(
        Value::from_bytes(
            view_only
                .plan
                .bytes(view_only.plan.resources[view_seed].initial)
        )
        .unwrap(),
        Value::str("compiled")
    );
}

/// A fallback that writes or forgets a granted store key must stay live (never
/// baked and skipped at boot) in both mixed (`app.ts` + Rust) and Rust-only
/// builds so downstream store readers observe its write.
#[test]
fn store_writing_fallback_stays_live_in_mixed_and_rust_only_builds() {
    struct StoreWriter {
        forget_instead: bool,
    }
    impl DataSource for StoreWriter {
        fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(source.into()))
        }
        fn answer(
            &mut self,
            store: &mut Store,
            source: &str,
            _: &[Value],
        ) -> Result<Answer, DataError> {
            match source {
                "rustLive" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                "rustSeed" => {
                    if self.forget_instead {
                        store.forget("catalog").map_err(DataError::from)?;
                    } else {
                        store.set("catalog", "ready").map_err(DataError::from)?;
                    }
                    Ok(Answer::Now(Value::str("seed")))
                }
                "readCatalog" => {
                    let v = store.get("catalog").unwrap_or("missing").to_owned();
                    Ok(Answer::Now(Value::from(v)))
                }
                _ => Err(DataError::UnknownSource(source.into())),
            }
        }
        fn grants(&self) -> &str {
            "net.fetch https://example.test\nsecret.keep catalog\n"
        }
    }

    let src = "component App
  resource shop = rustLive() as shape string else rustSeed()
  resource cat = readCatalog() as shape string
  view
    column
      text shop
      text cat
";
    let plan = contract::compile(src).unwrap();
    let rust_sources = vec!["rustLive".to_string(), "rustSeed".to_string()];

    // Mixed build (`validate_only: true`): `rustSeed` writes `catalog` -> stays unbaked.
    for forget_instead in [false, true] {
        let mixed = web_bake::bake_with_options(
            plan.clone(),
            || Ok(StoreWriter { forget_instead }),
            BakeOptions {
                rust_sources: Some(&rust_sources),
                js_secrets: Some(BTreeSet::from(["catalog".into()])),
                rust_secrets: Some(BTreeSet::from(["catalog".into()])),
                validate_only: true,
                ..BakeOptions::default()
            },
        )
        .unwrap();
        let seed_idx = mixed
            .plan
            .resources
            .iter()
            .position(|r| mixed.plan.str(r.name) == "shop#else")
            .unwrap();
        assert!(
            mixed
                .plan
                .bytes(mixed.plan.resources[seed_idx].initial)
                .is_empty()
                && !mixed.answers.rows.contains_key(&seed_idx),
            "store-writing mixed fallback (forget={forget_instead}) must stay unbaked"
        );
    }

    // Rust-only build: `rustSeed` writes `catalog` -> stays unbaked so Wasm runs its write.
    let rust_only = web_bake::bake(
        plan,
        || {
            Ok(StoreWriter {
                forget_instead: false,
            })
        },
        None,
        false,
    )
    .unwrap();
    let seed_idx = rust_only
        .plan
        .resources
        .iter()
        .position(|r| rust_only.plan.str(r.name) == "shop#else")
        .unwrap();
    assert!(
        rust_only
            .plan
            .bytes(rust_only.plan.resources[seed_idx].initial)
            .is_empty()
            && !rust_only.answers.rows.contains_key(&seed_idx),
        "store-writing Rust-only fallback must stay unbaked"
    );
}

/// An owned child resource that returns `"public"` cleanly on `/public` and
/// reads a granted secret on `/member` with the same arguments must not retain
/// `"public"` in the baked table (which `/member` would display in place of its
/// declared `else empty()` while Wasm loads).
#[test]
fn owned_store_reader_on_another_route_suppresses_cached_tuple() {
    #[derive(Default)]
    struct RouteBadge(String);
    impl DataSource for RouteBadge {
        fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(source.into()))
        }
        fn answer(
            &mut self,
            store: &mut Store,
            source: &str,
            args: &[Value],
        ) -> Result<Answer, DataError> {
            match source {
                "mark" => {
                    self.0 = args[0].as_str().unwrap_or("").to_owned();
                    Ok(Answer::Now(Value::from(self.0.clone())))
                }
                "badge" => {
                    if self.0 == "member" {
                        let role = store.get("role").unwrap_or("guest").to_owned();
                        Ok(Answer::Now(Value::from(role)))
                    } else {
                        Ok(Answer::Now(Value::str("public")))
                    }
                }
                _ => Err(DataError::UnknownSource(source.into())),
            }
        }
        fn grants(&self) -> &str {
            "secret.keep role\n"
        }
    }

    let src = "routes nav
  home \"/\"
  public \"/public\"
  member \"/member\"

component App
  resource marker = mark(top(nav).name) as shape string
  view
    main
      for e in stack(nav) key=e.id
        column
          text marker
          Badge()

component Badge
  resource b = badge() as shape string else empty()
  view
    text b
";
    let baked = web_bake::bake(
        contract::compile(src).unwrap(),
        || Ok(RouteBadge::default()),
        None,
        false,
    )
    .unwrap();
    let badge_idx = baked
        .plan
        .resources
        .iter()
        .position(|r| baked.plan.str(r.source) == "badge")
        .unwrap();
    assert!(
        baked
            .plan
            .bytes(baked.plan.resources[badge_idx].initial)
            .is_empty(),
        "owned store-reading tuple must not be in Plan.resources.initial"
    );
    assert!(
        !baked.answers.rows.contains_key(&badge_idx),
        "owned store-reading conflict on /member must suppress /public's cached answer: {:?}",
        baked.answers.rows.get(&badge_idx)
    );
}

/// A mixed (`app.ts` + Rust) build already loads Wasm before mounting, so
/// validating Rust-owned `else` rows must leave them unbaked to run live
/// against the provider (preserving module state like `self.currency`).
#[test]
fn mixed_web_bake_validates_fallbacks_without_baking_them() {
    #[derive(Default)]
    struct CurrencySeed {
        currency: String,
        fail_seed: bool,
    }
    impl DataSource for CurrencySeed {
        fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(source.into()))
        }
        fn answer(
            &mut self,
            _: &mut Store,
            source: &str,
            _: &[Value],
        ) -> Result<Answer, DataError> {
            match source {
                "rustLive" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                "rustSeed" => {
                    if self.fail_seed {
                        Ok(Answer::Later(Request::get("https://example.test/seed")))
                    } else {
                        self.currency = "EUR".into();
                        Ok(Answer::Now(Value::str("seed")))
                    }
                }
                _ => Err(DataError::UnknownSource(source.into())),
            }
        }
        fn grants(&self) -> &str {
            "net.fetch https://example.test\n"
        }
    }

    let src = "component App
  resource shop = rustLive() as shape string else rustSeed()
  view
    text shop
";
    let plan = contract::compile(src).unwrap();
    let rust_sources = vec!["rustLive".to_owned(), "rustSeed".to_owned()];
    let baked = web_bake::bake(
        plan.clone(),
        || Ok(CurrencySeed::default()),
        Some(&rust_sources),
        true,
    )
    .unwrap();
    let seed_idx = baked
        .plan
        .resources
        .iter()
        .position(|r| baked.plan.str(r.name) == "shop#else")
        .unwrap();
    assert!(
        baked
            .plan
            .bytes(baked.plan.resources[seed_idx].initial)
            .is_empty()
            && baked.answers.is_empty(),
        "mixed validation must leave Rust fallbacks unbaked to run live at boot"
    );
    let err = web_bake::bake(
        plan,
        || {
            Ok(CurrencySeed {
                fail_seed: true,
                ..CurrencySeed::default()
            })
        },
        Some(&rust_sources),
        true,
    )
    .unwrap_err();
    assert!(
        err.contains("`shop#else`") && err.contains("answers later"),
        "{err}"
    );
}

/// `BakeOptions.delivery` supplies the build's real `production`, `version`,
/// and `build_number` facts to `exactDelivery()` during web baking so a
/// production build never bakes a development fallback.
#[test]
fn delivery_facts_propagate_into_web_bake() {
    #[derive(Default)]
    struct DeliverySeed(String);
    impl DataSource for DeliverySeed {
        fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(source.into()))
        }
        fn answer(
            &mut self,
            _: &mut Store,
            source: &str,
            args: &[Value],
        ) -> Result<Answer, DataError> {
            match source {
                "saveDelivery" => {
                    let prod = matches!(args.first(), Some(Value::Bool(true)));
                    let ver = args.get(1).and_then(Value::as_str).unwrap_or("");
                    let build = args.get(2).and_then(Value::as_str).unwrap_or("");
                    self.0 = format!("{}:{ver}:{build}", if prod { "prod" } else { "dev" });
                    Ok(Answer::Now(Value::from(self.0.clone())))
                }
                "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                "seed" => Ok(Answer::Now(Value::from(self.0.clone()))),
                _ => Err(DataError::UnknownSource(source.into())),
            }
        }
        fn grants(&self) -> &str {
            "net.fetch https://example.test\n"
        }
    }

    let src = "shape DeliveryInfo
  production: bool
  version: string
  buildNumber: string

component App
  resource d = exactDelivery() as shape DeliveryInfo
  resource saved = saveDelivery(d.production, d.version, d.buildNumber) as shape string
  resource shop = live() as shape string else seed()
  view
    column
      text saved
      text shop
";
    let plan = contract::compile(src).unwrap();
    let baked = web_bake::bake_with_options(
        plan,
        || Ok(DeliverySeed::default()),
        BakeOptions {
            delivery: exact_runner::Delivery {
                production: true,
                version: "2.1.0".into(),
                build_number: "42".into(),
                ..exact_runner::Delivery::default()
            },
            ..BakeOptions::default()
        },
    )
    .unwrap();
    let seed_idx = baked
        .plan
        .resources
        .iter()
        .position(|r| baked.plan.str(r.name) == "shop#else")
        .unwrap();
    assert_eq!(
        baked.answers.rows.get(&seed_idx),
        Some(&vec![(vec![], Some(Value::str("prod:2.1.0:42")))])
    );
}

/// When an earlier Rust resource takes an argument beside a 0-arg `else` row,
/// both rows stay in `BakedAnswers` (recording `Some` for settled calls and
/// `None` for pending calls so a browser-side float mismatch can defer and
/// invalidate the fallback), while a transcendental `when` gate leaves the
/// fallback unbaked (`wait=true`).
#[test]
fn preceding_arg_taking_rust_call_keeps_fallback_deferrable_and_tracks_pending_args() {
    #[derive(Default)]
    struct FloatRemember {
        saved: String,
        remember_later: bool,
    }
    impl DataSource for FloatRemember {
        fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(source.into()))
        }
        fn answer(
            &mut self,
            _: &mut Store,
            source: &str,
            args: &[Value],
        ) -> Result<Answer, DataError> {
            match source {
                "remember" => {
                    let n = match args.first() {
                        Some(Value::Number(n)) => *n,
                        _ => 0.0,
                    };
                    self.saved = format!("{n}");
                    if self.remember_later {
                        Ok(Answer::Later(Request::get("https://example.test/rem")))
                    } else {
                        Ok(Answer::Now(Value::from(self.saved.clone())))
                    }
                }
                "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                "seed" => Ok(Answer::Now(Value::from(self.saved.clone()))),
                _ => Err(DataError::UnknownSource(source.into())),
            }
        }
        fn grants(&self) -> &str {
            "net.fetch https://example.test\n"
        }
    }

    let src = "component App
  resource rem = remember(sin(24 / 13)) as shape string
  resource shop = live() as shape string else seed()
  view
    column
      text rem
      text shop
";
    let plan = contract::compile(src).unwrap();
    for remember_later in [false, true] {
        let baked = web_bake::bake(
            plan.clone(),
            || {
                Ok(FloatRemember {
                    remember_later,
                    ..FloatRemember::default()
                })
            },
            None,
            false,
        )
        .unwrap();
        let rem_idx = baked
            .plan
            .resources
            .iter()
            .position(|r| baked.plan.str(r.name) == "rem")
            .unwrap();
        let seed_idx = baked
            .plan
            .resources
            .iter()
            .position(|r| baked.plan.str(r.name) == "shop#else")
            .unwrap();
        // Round-trip `EXBA\x03` including both `Some` and `None` entries.
        let decoded = web_bake::BakedAnswers::decode(&baked.answers.encode(), &baked.plan).unwrap();
        assert_eq!(decoded, baked.answers);
        let rem_entries = baked.answers.rows.get(&rem_idx).expect("rem in answers");
        assert_eq!(rem_entries.len(), 1);
        assert_eq!(rem_entries[0].1.is_none(), remember_later);
        // 0-arg `shop#else` stays in `BakedAnswers` (not `initial`) so a deferBoot retry bypasses it.
        assert!(baked
            .plan
            .bytes(baked.plan.resources[seed_idx].initial)
            .is_empty());
        assert!(baked.answers.rows.contains_key(&seed_idx));
    }

    // A transcendental `when` gate leaves `else` unbaked (`wait=true`).
    let gated_src = "component App
  resource rem = remember(1) when sin(24 / 13) > 0.5 as shape string
  resource shop = live() as shape string else seed()
  view
    column
      text rem
      text shop
";
    let gated = web_bake::bake(
        contract::compile(gated_src).unwrap(),
        || Ok(FloatRemember::default()),
        None,
        false,
    )
    .unwrap();
    let seed_idx = gated
        .plan
        .resources
        .iter()
        .position(|r| gated.plan.str(r.name) == "shop#else")
        .unwrap();
    assert!(
        gated
            .plan
            .bytes(gated.plan.resources[seed_idx].initial)
            .is_empty()
            && !gated.answers.rows.contains_key(&seed_idx),
        "transcendental when gate must leave fallback unbaked"
    );
}

#[test]
fn asleep_gated_rows_store_writing_fallbacks_and_explicit_notfound_routes() {
    // 1. An asleep `when` resource must not record empty `[]` arguments into
    // `BakedAnswers` (which would fail decoding with `expected 1 arguments, got 0`).
    {
        struct Gated;
        impl DataSource for Gated {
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
                    "remember" => Ok(Answer::Now(Value::from(format!("{:?}", args)))),
                    "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                    "seed" => Ok(Answer::Now(Value::str("seed"))),
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\n"
            }
        }
        let closed_src = "component App
  state show = false
  resource rem = remember(1) when show as shape string
  resource shop = live() as shape string else seed()
  view
    column
      text rem
      text shop
";
        let baked = web_bake::bake(
            contract::compile(closed_src).unwrap(),
            || Ok(Gated),
            None,
            false,
        )
        .unwrap();
        let decoded = web_bake::BakedAnswers::decode(&baked.answers.encode(), &baked.plan)
            .expect("asleep gated resource must not emit malformed 0-arg entry");
        assert_eq!(decoded, baked.answers);
        let rem_idx = baked
            .plan
            .resources
            .iter()
            .position(|r| baked.plan.str(r.name) == "rem")
            .unwrap();
        assert!(!baked.answers.rows.contains_key(&rem_idx));

        // Asleep on `/` and awake on `/open`: only the awake launch records `[1]`.
        let route_gated_src = "routes nav
  home \"/\"
  open \"/open\"

component App
  resource rem = remember(1) when top(nav).name == \"open\" as shape string
  resource shop = live() as shape string else seed()
  view
    column
      text rem
      text shop
";
        let route_baked = web_bake::bake(
            contract::compile(route_gated_src).unwrap(),
            || Ok(Gated),
            None,
            false,
        )
        .unwrap();
        let decoded =
            web_bake::BakedAnswers::decode(&route_baked.answers.encode(), &route_baked.plan)
                .expect("route-gated resource must decode cleanly");
        let rem_idx = route_baked
            .plan
            .resources
            .iter()
            .position(|r| route_baked.plan.str(r.name) == "rem")
            .unwrap();
        assert_eq!(
            decoded.rows.get(&rem_idx),
            Some(&vec![(
                vec![Value::Number(1.0)],
                Some(Value::str("[Number(1.0)]"))
            )])
        );
    }

    // 2. When one fallback writes to the store (`wait=true`), ALL fallbacks in
    // that session stay unbaked so earlier fallbacks run live in dependency order.
    {
        #[derive(Default)]
        struct ChainedElse {
            currency: String,
        }
        impl DataSource for ChainedElse {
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
                    "liveA" => Ok(Answer::Later(Request::get("https://example.test/a"))),
                    "liveB" => Ok(Answer::Later(Request::get("https://example.test/b"))),
                    "seedA" => {
                        self.currency = "EUR".into();
                        Ok(Answer::Now(Value::str("a")))
                    }
                    "seedB" => {
                        store.set("cur", &self.currency).map_err(DataError::from)?;
                        Ok(Answer::Now(Value::from(self.currency.clone())))
                    }
                    _ => Err(DataError::UnknownSource(s.into())),
                }
            }
            fn grants(&self) -> &str {
                "net.fetch https://example.test\nsecret.keep cur\n"
            }
        }
        let src = "component App
  resource a = liveA() as shape string else seedA()
  resource b = liveB() as shape string else seedB()
  view
    column
      text a
      text b
";
        let baked = web_bake::bake(
            contract::compile(src).unwrap(),
            || Ok(ChainedElse::default()),
            None,
            false,
        )
        .unwrap();
        for name in ["a#else", "b#else"] {
            let idx = baked
                .plan
                .resources
                .iter()
                .position(|r| baked.plan.str(r.name) == name)
                .unwrap();
            assert!(
                baked
                    .plan
                    .bytes(baked.plan.resources[idx].initial)
                    .is_empty()
                    && !baked.answers.rows.contains_key(&idx),
                "{name} must remain unbaked when another fallback forces a live launch"
            );
        }
    }

    // 3. Explicit `notfound` (`render=client`) is validated with an unmatched
    // location even beside single-segment dynamic patterns like `/:slug`.
    {
        struct NotFoundCheck {
            notfound_later: bool,
            route: String,
        }
        impl DataSource for NotFoundCheck {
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
                        self.route = args
                            .first()
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        Ok(Answer::Now(Value::from(self.route.clone())))
                    }
                    "live" => Ok(Answer::Later(Request::get("https://example.test/live"))),
                    "seed" => {
                        if self.route == "notfound" && self.notfound_later {
                            Ok(Answer::Later(Request::get("https://example.test/nf")))
                        } else {
                            Ok(Answer::Now(Value::from(format!("seed:{}", self.route))))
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
  slug \"/:slug\"
  notfound

component App
  resource m = mark(top(nav).name) as shape string
  resource shop = live() as shape string else seed()
  view
    main navigationKey=`${top(nav).id}`
      for e in stack(nav) key=e.id
        column navigationKey=`${e.id}`
          text m
          text shop
";
        let plan = contract::compile(src).unwrap();
        let err = web_bake::bake(
            plan.clone(),
            || {
                Ok(NotFoundCheck {
                    notfound_later: true,
                    route: String::new(),
                })
            },
            None,
            false,
        )
        .unwrap_err();
        assert!(
            err.contains("on route `notfound`") && err.contains("answers later"),
            "expected notfound refusal, got: {err}"
        );

        let ok = web_bake::bake(
            plan,
            || {
                Ok(NotFoundCheck {
                    notfound_later: false,
                    route: String::new(),
                })
            },
            None,
            false,
        )
        .unwrap();
        assert_eq!(ok.answers.routes, vec!["/"]);
    }
}
