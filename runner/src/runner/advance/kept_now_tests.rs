use super::super::super::*;
use crate::{failure::FailureCode, time::*, Answer, DataError, Outcome, Request, Response, Store};
use exact_kernel::{Kernel, NodeType};
use exact_plan::{builder::PlanBuilder, TypeKind, Value};

type Ans = Result<Answer, DataError>;
const WHY: &str = "was answered at once, which this runner does not keep yet";

enum Feed {
    Now(Value),
    Err(DataError),
    Ver(bool, usize),
}

struct Fix(Feed, Vec<(String, Vec<Value>)>, Vec<Value>);

impl DataSource for Fix {
    fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
        unreachable!()
    }
    fn answer(&mut self, _: &mut Store, src: &str, args: &[Value]) -> Ans {
        let a = args.first().and_then(Value::as_str).unwrap_or("");
        if src == "y_src" {
            self.2.extend(a.starts_with('a').then(|| Value::str(a)));
            return Ok(Answer::Now(Value::str(&format!("{src}:{a}"))));
        }
        self.1.push((src.into(), args.to_vec()));
        match &self.0 {
            _ if src == "fallback" => Ok(Answer::Now(Value::str("fb"))),
            Feed::Now(v) => Ok(Answer::Now(v.clone())),
            Feed::Err(e) => Err(e.clone()),
            Feed::Ver(true, v) => Ok(Answer::Later(Request::get(&format!("https://x/{a}@{v}")))),
            Feed::Ver(false, v) => Ok(Answer::Now(Value::str(&format!("{a}@{v}")))),
        }
    }
    fn parse(&mut self, _: &mut Store, _: &str, _: &[Value], o: Outcome) -> Ans {
        let Outcome::Response(r) = o else { panic!() };
        let s = std::str::from_utf8(&r.body).unwrap();
        Ok(Answer::Now(Value::str(s)))
    }
}

fn boot(p: Plan, feed: Feed, hold: Option<&str>) -> Result<Runner<Fix>, RunnerError> {
    let mut l = Launch::NONE;
    l.faults = Some(hold.map_or_else(String::new, |s| {
        format!("{s}\t-\t-\t0\t1\t{{\"holdSource\":true}}\t0")
    }));
    let (f, k) = (Fix(feed, vec![], vec![]), Kernel::with_monospace());
    launching_with(l, || Runner::boot(p, f, k, Default::default(), "/"))
}

fn refused<T>(res: Result<T, RunnerError>, src: &str, name: &str) {
    let w = format!("hold source {src}: {name} {WHY}");
    let want = format!("Data {{ resource: {name:?}, error: Unavailable({w:?}) }}");
    assert_eq!(format!("{:?}", res.err().unwrap()), want);
}

fn drain(r: &mut Runner<Fix>, held: bool, buf: &mut Vec<(u64, Outcome)>, at: (u64, usize)) {
    let mut n = 0usize;
    while let Some(reqs) = Some(r.take_requests()).filter(|v| !v.is_empty()) {
        for q in reqs {
            n += 1;
            let u = &q.request.url;
            assert!(n <= 64, "seed={} step={}: drain bound on {u}", at.0, at.1);
            let body = u.strip_prefix("https://x/").unwrap().into();
            let o = Outcome::Response(Response {
                status: 200,
                headers: vec![],
                body,
            });
            if held {
                buf.push((q.ticket, o));
            } else {
                r.fulfill(q.ticket, o).unwrap();
            }
        }
    }
}

#[test]
fn at_once_kept_values_stand_ins_order_refusals_and_poison() {
    let boot_src = |s, f, h| boot(contract::compile(s).unwrap(), f, h).unwrap();
    let (v, now) = (Value::str, |s: &str| Feed::Now(Value::str(s)));
    let hits = |r: &Runner<Fix>, n: usize| r.faults().json().contains(&format!("\"hits\":{n}"));
    let act = |r: &mut Runner<Fix>, f: Feed, a: &str| {
        r.data().0 = f;
        r.act(a, vec![])
    };
    // 1. Held boot answered at once: placeholder shows, state.pending has hold:source, 1 hit.
    let src = r#"component App
  state div = 1
  resource a = feed("a") as shape string
  resource o = y_src("o") as shape string
  resource d = y_src(a) as shape string
  task gate when true key=(1 / div)
    after(1000, bump)
  action bump
    div = div + 1
  action redo
    refresh a
  action fail_after_settle
    div = 0
    refresh a
  view
    text d
"#;
    let mut r = boot_src(src, now("A0"), Some("feed"));
    assert!(r.resource("a") == Some(&v("")) && r.resource("o") == Some(&v("y_src:o")));
    assert!(r.resources[0].pending && !r.resources[0].current && !r.has_pending() && hits(&r, 1));
    let st = crate::agent::handle(&r, r#"{"op":"state"}"#);
    assert!(st.contains(r#""hold":"source""#) && !st.contains(r#""held":true"#));
    assert_eq!(r.release_source("feed").unwrap().receipts.len(), 1);
    assert!(r.resource("a") == Some(&v("A0")) && r.resource("d") == Some(&v("y_src:A0")));
    assert!(!r.resources[0].pending && r.resources[0].current);
    // 2. Standing value while kept; forced re-ask, invocation cause & rollback hit counts.
    r.faults().hold_source("feed").unwrap();
    r.data().0 = now("A1");
    r.as_cause(provenance::Cause::call(false, 7), |r| {
        r.act_named("redo", vec![])
    })
    .unwrap();
    let t1 = r.kept_requests()[0].1;
    assert!(r.resource("a") == Some(&v("A0")) && r.resources[0].pending);
    assert!(!r.invocation_owns(7) && r.ticket_cause(t1).origin() == crate::CallOrigin::Tool);
    act(&mut r, now("A2"), "redo").unwrap();
    let kept = r.kept_requests();
    assert!(kept.len() == 1 && kept[0].1 != t1 && hits(&r, 2));
    let bad = Feed::Err(DataError::BadArguments("bad".into()));
    assert!(act(&mut r, bad, "redo").is_err() && hits(&r, 2));
    assert!(act(&mut r, now("A3"), "fail_after_settle").is_err() && r.kept_requests() == kept);
    assert!(r.act("bump", vec![]).is_ok() && r.slots[0] == Value::Number(2.0) && hits(&r, 2));
    assert!(r.release_source("feed").is_ok() && r.resource("a") == Some(&v("A2")));
    // 3. Failure arms under a hold keep the failure pending until release (other sources still settle).
    let fail = DataError::Failed(FailureCode::Offline, "net".into(), "NET".into());
    let iface = Feed::Err(DataError::Interface("seam".into()));
    for (feed, want) in [
        (iface, "seam"),
        (Feed::Err(fail), "net"),
        (Feed::Now(Value::Number(1.0)), "outside its shape"),
    ] {
        r.faults().hold_source("feed").unwrap();
        act(&mut r, feed, "redo").unwrap();
        assert!(
            r.kept_requests().len() == 1
                && r.resources[0].pending
                && r.failed_resources().is_empty()
                && r.resource("a") == Some(&v("A2"))
        );
        // Unchanged arguments reuse the kept failure without re-asking.
        assert!(r.act("bump", vec![]).is_ok() && r.kept_requests().len() == 1);
        assert!(r.release_source("feed").unwrap().error.is_none());
        assert!(
            !r.resources[0].pending
                && r.failed_resources().len() == 1
                && r.failed_resources()[0].1.contains(want),
            "{:?} vs {want}",
            r.failed_resources()
        );
    }
    // Exhausted overrun under a hold keeps its failure pending and publishes on release.
    r.faults().hold_source("feed").unwrap();
    act(&mut r, Feed::Err(DataError::Overrun("slow".into())), "redo").unwrap();
    for _ in 0..2 {
        assert!(r.kept_requests().is_empty() && r.advance(r.reask_due_ms().unwrap()).is_ok());
    }
    assert!(
        r.kept_requests().len() == 1 && r.resources[0].pending && r.failed_resources().is_empty()
    );
    assert!(r.release_source("feed").unwrap().error.is_none());
    assert!(
        !r.resources[0].pending
            && r.failed_resources().len() == 1
            && r.failed_resources()[0].1.contains("slow")
    );
    // 4 & 6. Baked stand-in, placeholder, `else` row (fresh & post-bake) and nothing to show.
    let pb = |init: Option<(bool, &[&str])>, late: bool| {
        let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
        let (s, k) = (b.primitive(TypeKind::String), b.constant(&v("same")));
        b.node(NodeType::View as u8, None, None, 0, &[], &[], None);
        let fb = b.resource("fb", "fallback", &[], s, None);
        let main = b.resource("main", "feed", &[k], s, None);
        b.set_resource_placeholder(main, fb);
        let _ = late.then(|| b.set_resource_late(fb));
        if let Some((is_main, args)) = init {
            let id = if is_main { main } else { fb };
            b.set_resource_reader(main, is_main);
            b.set_resource_initial(id, &v("baked"));
            b.set_resource_initial_args(id, &args.iter().map(|a| v(a)).collect::<Vec<_>>());
        }
        b.finish().unwrap()
    };
    for (arg, shown, ph) in [("same", "baked", false), ("other", "fb", true)] {
        let mut r = boot(pb(Some((true, &[arg])), false), now("fresh"), Some("feed")).unwrap();
        assert!(r.resource("main") == Some(&v(shown)) && r.resources[1].pending);
        assert_eq!(r.resources[1].state.as_ref().unwrap().placeholder, ph);
        assert!(r.release_source("feed").is_ok() && r.resource("main") == Some(&v("fresh")));
    }
    let fbs = "fallback";
    for (late, hold, res) in [(false, fbs, "fb"), (true, "feed", "main")] {
        refused(boot(pb(None, late), now("x"), Some(hold)), hold, res);
    }
    let mut r = boot(pb(Some((false, &[])), false), Feed::Ver(true, 0), Some(fbs)).unwrap();
    assert!(r.data().1.iter().all(|(s, _)| s != fbs) && r.resource("main") == Some(&v("baked")));
    refused(r.changed(ResourceChange::Source(fbs)), fbs, "fb");
    // 5. Readiness order: `a = feed(b)` declared before `b = feed("B")`.
    let ord = r#"component App
  resource a = feed(b) as shape string
  resource b = feed("B") as shape string
  view
    text a
"#;
    let mut r = boot_src(ord, Feed::Ver(false, 0), Some("feed"));
    assert_eq!(r.release_source("feed").unwrap().receipts.len(), 1);
    assert!(r.resource("b") == Some(&v("B@0")) && r.resource("a") == Some(&v("B@0@0")));
    // 7. K1 fault: release returns the poisoning publication's error (not an earlier one) and stops.
    let p_src = r#"component App
  resource a = feed("a") as shape number
  resource b = feed("b") as shape number
  resource c = feed("c") as shape number
  derive bad_derive = 1 / ((a == 0 || failed(a)) && b == 1 ? 0 : 1)
  action ra
    refresh a
  action rb
    refresh b
  action rc
    refresh c
  view
    column
      for n in range(b) key=n
        text "ok"
"#;
    let mut r = boot_src(p_src, Feed::Now(Value::Number(1.0)), None);
    r.faults().hold_source("feed").unwrap();
    for (a, n) in [("ra", 0.0), ("rb", -1.0), ("rc", 2.0)] {
        act(&mut r, Feed::Now(Value::Number(n)), a).unwrap();
    }
    let adv = r.release_source("feed").unwrap();
    let err = format!("{:?}", adv.error.unwrap());
    assert!(adv.receipts.is_empty() && r.is_poisoned() && !err.contains("bad_derive"));
    assert!(err.contains("RangeCount") && r.resource("c") == Some(&Value::Number(1.0)));
}

#[test]
fn subject_b_matches_withheld_later_reference() {
    let src = r#"component App
  state ka = "a0"
  state kb = "b0"
  state ky = "y0"
  state show = true
  state keys = ["m0", "m1"]
  resource a = x(ka) as shape string
  resource b = x(kb) as shape string
  resource c = x("c0") when show as shape string
  resource items = x(k) for k in keys as shape string
  resource y = y_src(ky) as shape string
  resource dep = y_src(a) as shape string
  action set(a1: string, b1: string, y1: string, s1: bool, k1: string[])
    ka = a1
    kb = b1
    ky = y1
    show = s1
    keys = k1
  action ra
    refresh a
  action rb
    refresh b
  view
    text dep
"#;
    let (plan, v, mut divs) = (contract::compile(src).unwrap(), Value::str, 0usize);
    let ms = [&["m0", "m1"][..], &["m1", "m2"], &["m2"]];
    for seed in 0u64..16 {
        let mut rng = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1);
        let mut next = || {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            rng >> 33
        };
        let (mut held, mut withheld) = (seed % 2 == 1, Vec::new());
        let mut rr = boot(plan.clone(), Feed::Ver(true, 0), None).unwrap();
        let mut sr = boot(plan.clone(), Feed::Ver(false, 0), held.then_some("x")).unwrap();
        drain(&mut rr, held, &mut withheld, (seed, 0));
        for step in 0..30 {
            rr.data().2.clear();
            sr.data().2.clear();
            let a0 = sr.resource("a").cloned();
            match if step == 29 && held { 1 } else { next() % 10 } {
                0 if !held => sr.faults().hold_source("x").map(|()| held = true).unwrap(),
                1 if held => {
                    held = false;
                    let kept = sr.pending.iter().find_map(|p| match &p.kept {
                        Some(super::super::Kept::Value(x, _))
                            if p.target == Target::Resource(0) =>
                        {
                            p.ask_again.refresh.then(|| x.get(&sr.plan).clone())
                        }
                        _ => None,
                    });
                    for (t, o) in std::mem::take(&mut withheld) {
                        rr.fulfill(t, o).unwrap();
                        drain(&mut rr, false, &mut withheld, (seed, step));
                    }
                    assert!(sr.release_source("x").unwrap().error.is_none());
                    let (rd, sd) = (&rr.data_ref().2, &sr.data_ref().2);
                    if kept.is_some_and(|x| Some(&x) != a0.as_ref() && Some(&x) != sr.resource("a"))
                    {
                        assert!(rd.len() == 2 && sd.len() == 1 && rd[1] == sd[0]);
                        divs += 1;
                    } else {
                        assert_eq!(rd, sd);
                    }
                }
                op @ 2..=6 => {
                    let (mut args, k) = (sr.slots[..5].to_vec(), (op - 2) as usize);
                    args[k] = match k {
                        0..=2 => v(&format!("{}{}", ["a", "b", "y"][k], next() % 3)),
                        3 => Value::Bool(args[3] != Value::Bool(true)),
                        _ => Value::list(ms[next() as usize % 3].iter().map(|s| v(s)).collect()),
                    };
                    rr.act("set", args.clone()).unwrap();
                    sr.act("set", args).unwrap();
                }
                op @ (7 | 8) => {
                    let a = if op == 7 { "ra" } else { "rb" };
                    rr.act(a, vec![]).unwrap();
                    sr.act(a, vec![]).unwrap();
                }
                9 => [&mut rr, &mut sr].into_iter().for_each(|r| {
                    if let Feed::Ver(_, ver) = &mut r.data().0 {
                        *ver += 1;
                    }
                    r.changed(ResourceChange::Source("x")).unwrap();
                }),
                _ => {}
            }
            drain(&mut rr, held, &mut withheld, (seed, step));
            assert_eq!(rr.data().1, sr.data().1, "seed={seed} step={step}");
            for (i, n) in ["a", "b", "c", "items", "y", "dep"].into_iter().enumerate() {
                let f = |r: &Runner<Fix>| (r.resources[i].pending, r.resources[i].current);
                assert_eq!((rr.resource(n), f(&rr)), (sr.resource(n), f(&sr)), "{n}");
            }
            let tr = |r: &Runner<Fix>| crate::agent::handle(r, r#"{"op":"tree"}"#);
            let (rt, st, k) = (tr(&rr), tr(&sr), r#""nodes":"#);
            assert_eq!(rr.failed_resources(), sr.failed_resources());
            assert_eq!(rt.split_once(k).unwrap().1, st.split_once(k).unwrap().1);
        }
    }
    assert!(divs > 0);
}

#[test]
fn sampled_source_cursor_advances_only_when_kept_answer_publishes() {
    let sub = r#"{"default":{"x":1,"timestamp":0},"bounds":{"history":{"default":10}},"samples":{"stream":"accel","rate":10,"bound":"history","cursor":"sequence","stamp":"timestamp"},"track":true}"#;
    let base = contract::compile(
        r#"shape Reading
  x: number
  timestamp: number
shape Batch
  x: number
  timestamp: number
  sequence: number
  samples: Reading[]
  dropped: number
  interrupted: bool
component App
  state fail_at = -1
  resource r = accel() as shape Batch
  derive guard = 1 / (r.sequence == fail_at ? 0 : 1)
  action redo
    refresh r
  action trap_on(seq: number)
    fail_at = seq
  view
    text `${r.sequence}:${r.samples.length}:${guard}`
"#,
    )
    .unwrap();
    let source = (base.sources.iter())
        .position(|s| base.str(s.name) == "accel")
        .unwrap();
    let mut b = PlanBuilder::from_plan(base);
    b.module(
        exact_plan::SourcesId(source as u32),
        ("ext", "@fixture/ext"),
        "accel",
        false,
        false,
        "when-granted",
        "",
        sub,
    );
    let plan = b.finish().unwrap();
    let mut r = boot(plan, Feed::Now(Value::Unit), None).unwrap();
    let seq_and_len = |r: &Runner<Fix>| {
        let Some(Value::Record(fs)) = r.resource("r") else {
            panic!("missing Batch: {:?}", r.resource("r"));
        };
        let Value::Number(seq) = fs[2] else { panic!() };
        let Value::List(ref xs) = fs[3] else { panic!() };
        (seq as usize, xs.len())
    };
    assert_eq!(seq_and_len(&r), (0, 0));

    // Hold `accel`: keep at t=200 (seq 2), supersede at t=400 (seq 4). No samples may be skipped.
    r.faults().hold_source("accel").unwrap();
    r.advance(200.0).unwrap();
    r.act("redo", vec![]).unwrap();
    assert_eq!(seq_and_len(&r), (0, 0));
    r.advance(400.0).unwrap();
    r.act("redo", vec![]).unwrap();
    assert_eq!(seq_and_len(&r), (0, 0));
    assert!(r.release_source("accel").unwrap().error.is_none());
    assert_eq!(seq_and_len(&r), (4, 4));

    // Subsequent ask after standing release continues from cursor 4.
    r.advance(500.0).unwrap();
    r.act("redo", vec![]).unwrap();
    assert_eq!(seq_and_len(&r), (5, 1));

    // A refused publication fails the resource and must not advance the cursor.
    r.act("trap_on", vec![Value::Number(6.0)]).unwrap();
    r.faults().hold_source("accel").unwrap();
    r.advance(600.0).unwrap();
    r.act("redo", vec![]).unwrap();
    assert!(r.release_source("accel").unwrap().error.is_none());
    assert_eq!(r.failed_resources().len(), 1);
    assert_eq!(seq_and_len(&r), (5, 1));
    r.act("trap_on", vec![Value::Number(-1.0)]).unwrap();
    r.advance(700.0).unwrap();
    r.act("redo", vec![]).unwrap();
    assert!(r.failed_resources().is_empty());
    assert_eq!(seq_and_len(&r), (7, 2));
}

/// A native reload's replacement boots on a copy of the live table, which the
/// old session goes on counting into until the commit shares it
/// (`share_faults`): what each counted meanwhile stands, and a spent use of a
/// counted rule stays spent.
#[test]
fn a_replacement_adds_what_its_boot_counted_to_the_live_table() {
    let plan = contract::compile(
        "component App\n  resource r = feed() as shape string\n  resource s = other() as shape string\n  view\n    text r\n",
    )
    .unwrap();
    let entry = |json: &str, prefix: &str| -> (u64, serde_json::Value) {
        let entries: serde_json::Value = serde_json::from_str(json).unwrap();
        let e = (entries.as_array().unwrap().iter())
            .find(|e| e["prefix"] == prefix)
            .unwrap()
            .clone();
        (e["hits"].as_u64().unwrap(), e["left"].clone())
    };
    let fix = |v: &str| Fix(Feed::Now(Value::str(v)), vec![], vec![]);
    let mut launch = Launch::NONE;
    launch.faults = Some(
        [
            "feed\t-\t-\t0\t1\t{\"holdSource\":true}\t0",
            "other\t2\t2\t0\t1\t{\"source\":true}\t0",
            "https://api.test/\t-\t-\t0\t1\t\t0",
        ]
        .join("\n"),
    );
    let k = Kernel::with_monospace;
    let boot = || Runner::boot(plan.clone(), fix("V1"), k(), Default::default(), "/");
    let live = launching_with(launch, boot).unwrap();
    let json = live.faults().json();
    assert_eq!(entry(&json, "feed").0, 1);
    assert_eq!(entry(&json, "other"), (1, 1.into()));

    let mut carried = live.carry();
    carried.resources.clear();
    let mut next =
        Runner::boot_carrying(plan, fix("V2"), k(), &carried, Default::default(), "/").unwrap();
    let json = next.faults().json();
    assert_eq!(entry(&json, "feed").0, 2);
    assert_eq!(entry(&json, "other"), (2, 0.into()));
    // Before the commit the old session's long poll takes the fetch fault
    // and its hold keeps one more result.
    assert!(live.faults().take("https://api.test/poll"));
    live.faults().count_hold_source_hit("feed");

    next.share_faults(live.faults());
    let json = next.faults().json();
    assert_eq!(json, live.faults().json());
    assert_eq!(entry(&json, "feed").0, 3);
    assert_eq!(entry(&json, "other"), (2, 0.into()));
    assert_eq!(entry(&json, "https://api.test/").0, 1);
}

/// A rule the live session arms again before the commit keeps its own count
/// and uses, armed the same or not: the replacement's use of the earlier
/// arming adds only to the rule's failures.
#[test]
fn a_rule_armed_again_before_the_commit_keeps_its_uses() {
    let compile = |src: &str| contract::compile(src).unwrap();
    let live_plan =
        compile("component App\n  resource s = other() as shape string\n  view\n    text s\n");
    let next_plan =
        compile("component App\n  resource r = feed() as shape string\n  view\n    text r\n");
    let fix = || Fix(Feed::Now(Value::str("V")), vec![], vec![]);
    let k = Kernel::with_monospace;
    for message in [None, Some("again")] {
        let mut launch = Launch::NONE;
        launch.faults = Some("feed\t1\t1\t0\t1\t{\"source\":true}\t0".into());
        let boot = || Runner::boot(live_plan.clone(), fix(), k(), Default::default(), "/");
        let live = launching_with(launch, boot).unwrap();
        let mut carried = live.carry();
        carried.resources.clear();
        let at = Default::default();
        let mut next =
            Runner::boot_carrying(next_plan.clone(), fix(), k(), &carried, at, "/").unwrap();
        assert_eq!(next.failed_resources().len(), 1);
        live.faults().arm_source("feed", message, Some(1)).unwrap();
        next.share_faults(live.faults());
        let json: serde_json::Value = serde_json::from_str(&next.faults().json()).unwrap();
        let feed = &json[0];
        let count = |k: &str| feed[k].as_u64();
        let counts = (count("hits"), count("left"), count("failureHits"));
        assert_eq!(counts, (Some(0), Some(1), Some(1)), "{feed}");
    }
}

/// A replacement whose boot kept a result under a hold commits only while the
/// live session still has that hold under the same arming: one released, or
/// released and armed again, before the commit would leave the result kept
/// with no release to publish it.
#[test]
fn a_replacement_commits_only_under_the_holds_it_was_carried() {
    let plan = |src: &str| contract::compile(src).unwrap();
    let live_plan = plan("component App\n  view\n    text \"-\"\n");
    let next_plan =
        plan("component App\n  resource r = feed() as shape string\n  view\n    text r\n");
    let fix = || Fix(Feed::Now(Value::str("V")), vec![], vec![]);
    let k = Kernel::with_monospace;
    for change in [None, Some(false), Some(true)] {
        let mut live = boot(live_plan.clone(), Feed::Now(Value::Unit), Some("feed")).unwrap();
        let (carried, at) = (live.carry(), Default::default());
        let next = Runner::boot_carrying(next_plan.clone(), fix(), k(), &carried, at, "/").unwrap();
        assert!(next.kept_requests().len() == 1 && next.resources[0].pending);
        if let Some(again) = change {
            assert!(live.release_source("feed").unwrap().receipts.is_empty());
            if again {
                live.faults().hold_source("feed").unwrap();
            }
        }
        assert_eq!(next.faults().same_holds(live.faults()), change.is_none());
    }
    // Unchanged, the committed replacement's release publishes what it kept.
    let live = boot(live_plan, Feed::Now(Value::Unit), Some("feed")).unwrap();
    let at = Default::default();
    let mut next = Runner::boot_carrying(next_plan, fix(), k(), &live.carry(), at, "/").unwrap();
    next.share_faults(live.faults());
    assert!(next.release_source("feed").unwrap().error.is_none());
    assert!(next.resource("r") == Some(&Value::str("V")) && !live.faults().source_held("feed"));
}

/// Releasing a session's only launch hold empties its table; a reload in the
/// same launch environment carries that empty table rather than reviving the
/// launch hold.
#[test]
fn a_reload_after_releasing_the_only_launch_hold_does_not_revive_it() {
    let plan = contract::compile(
        "component App\n  resource r = feed() as shape string\n  view\n    text r\n",
    )
    .unwrap();
    let fix = || Fix(Feed::Now(Value::str("V")), vec![], vec![]);
    let k = Kernel::with_monospace;
    let mut launch = Launch::NONE;
    launch.faults = Some("feed\t-\t-\t0\t1\t{\"holdSource\":true}\t0".into());
    let mut live = launching_with(launch.clone(), || {
        Runner::boot(plan.clone(), fix(), k(), Default::default(), "/")
    })
    .unwrap();
    assert!(live.faults().source_held("feed"));
    assert!(live.release_source("feed").unwrap().error.is_none());
    assert!(!live.faults().source_held("feed") && live.faults().is_empty());

    let carried = live.carry();
    let mut next = launching_with(launch, || {
        Runner::boot_carrying(plan, fix(), k(), &carried, Default::default(), "/")
    })
    .unwrap();
    assert!(!next.faults().source_held("feed"));
    assert!(next.faults().same_holds(live.faults()));
    next.share_faults(live.faults());
    assert!(next.kept_requests().is_empty());
    assert_eq!(next.resource("r"), Some(&Value::str("V")));
}

/// `feed` reads the store, or fails with the error given; `writer` keeps its
/// argument there.
struct Stored(Option<DataError>, usize);

impl DataSource for Stored {
    fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
        unreachable!()
    }
    fn answer(&mut self, store: &mut Store, src: &str, args: &[Value]) -> Ans {
        if src == "writer" {
            store.set("token", &format!("{:?}", args[0]))?;
            return Ok(Answer::Now(Value::str("w")));
        }
        self.1 += 1;
        let token = store.get("token").unwrap_or("").to_string();
        self.0
            .clone()
            .map_or(Ok(Answer::Now(Value::str(&token))), Err)
    }
    fn parse(&mut self, _: &mut Store, _: &str, _: &[Value], _: Outcome) -> Ans {
        unreachable!()
    }
    fn grants(&self) -> &str {
        "secret.keep token"
    }
}

/// A held store reader whose ask a later writer's store write repeats fails
/// at once through the seam: the failure is kept, asked once, and the
/// commit stands.
#[test]
fn a_held_store_reader_failing_through_the_seam_is_asked_once() {
    let plan = contract::compile(
        "component App\n  state n = 0\n  resource a = feed() as shape string\n  resource w = writer(n) as shape string\n  action bump\n    n = n + 1\n  view\n    text a + w\n",
    )
    .unwrap();
    let data = Stored(None, 0);
    let mut r = Runner::boot(
        plan,
        data,
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    assert!(r.resources[0].store_reader && r.resource("a") == Some(&Value::str("Number(0.0)")));
    r.faults().hold_source("feed").unwrap();
    *r.data() = Stored(Some(DataError::Interface("seam".into())), 0);
    r.act("bump", vec![]).unwrap();
    assert_eq!(r.data().1, 1);
    assert!(r.kept_requests().len() == 1 && r.resources[0].pending);
    r.act("bump", vec![]).unwrap();
    assert_eq!(r.data().1, 2);
    assert!(r.release_source("feed").unwrap().error.is_none());
    assert!(r.failed_resources().len() == 1 && r.failed_resources()[0].1.contains("seam"));
}
