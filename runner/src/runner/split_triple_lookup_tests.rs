use super::{boot, stack_src, view};
use crate::instance::{count_allocations, peak_allocation_bytes};
use exact_kernel::ViewId;
use exact_plan::Value;
use std::fmt::Write;

#[test]
fn stack_split_middle_reads_cached_stack_without_cloning_history() {
    let source = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state seen = 0
  action pushWork(area: string)
    nav = push(nav, path("work", area))
  action peekBack
    seen = depth(back(nav))
  view
    main
      button press=peekBack testId="peek"
        text "peek"
      if seen > 0
        text `${seen}`
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId=`work-${e.params.area}`
            text e.params.area
"#;
    let measure = |count: usize, cold_cache: bool| {
        let mut r = boot(source, "/");
        for i in 0..count {
            r.act("pushWork", vec![Value::str(&format!("area-{i}"))])
                .unwrap();
        }
        let dash = view(&r, "dash");
        let peek = view(&r, "peek");
        let works: Vec<ViewId> = (0..count)
            .map(|i| view(&r, &format!("work-area-{i}")))
            .collect();
        // Warm the plan site cache before measuring steady-state queries.
        assert!(r.stack_split_triple(dash));
        if cold_cache {
            // Evict RouterContext's single-entry read cache with a transient `back(nav)` value.
            assert!(r.foresee(peek).is_some());
        }
        let (non_matching, non_match_allocs) = count_allocations(|| {
            works[1..]
                .iter()
                .filter(|&&w| r.stack_split_middle(w))
                .count()
        });
        assert_eq!(non_matching, 0);
        assert_eq!(
            non_match_allocs, 0,
            "cold={cold_cache}: non-qualifying Work views must allocate nothing"
        );
        if cold_cache {
            assert!(r.foresee(peek).is_some());
        }
        let ((matched, matched_count), total_allocs) = count_allocations(|| {
            let mut found = None;
            let mut hits = 0usize;
            for &w in &works {
                if r.stack_split_middle(w) {
                    found = Some(w);
                    hits += 1;
                }
            }
            (found, hits)
        });
        assert_eq!(matched, Some(works[0]));
        assert_eq!(matched_count, 1);
        total_allocs
    };
    for cold_cache in [false, true] {
        let allocs_16 = measure(16, cold_cache);
        let allocs_128 = measure(128, cold_cache);
        assert!(
            allocs_128 <= 8,
            "cold={cold_cache}: querying 128 pushed Work views made {allocs_128} allocations (expected O(1), no history cloning)"
        );
        assert_eq!(
            allocs_128, allocs_16,
            "cold={cold_cache}: allocations must not grow with stack depth (16: {allocs_16}, 128: {allocs_128})"
        );
    }
}

#[test]
fn many_layout_variants_store_each_site_once() {
    let mut source = String::from(
        r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state variant = 400
  view
    main
      for e in stack(nav) key=e.id
"#,
    );
    for k in 0..800 {
        let _ = write!(
            source,
            r#"        if variant == {k}
          if e.name == "dashboard"
            column navigationKey=`${{e.id}}` navigationSplit="split" testId="dash"
              text "d"
          else if e.name == "work"
            column navigationKey=`${{e.id}}` navigationSplit="280" testId="work"
              text "w"
"#
        );
    }
    let r = boot(&source, "/work/hvac");
    let (roots, middles) = r.split_middle_sites();
    assert_eq!(roots.len(), 800, "each of the 800 root sites stored once");
    assert_eq!(
        middles.len(),
        800,
        "each of the 800 middle sites stored once"
    );
    assert!(roots.windows(2).all(|w| w[0].0 < w[1].0));
    assert!(r.stack_split_triple(view(&r, "dash")));
    assert!(r.stack_split_middle(view(&r, "work")));
}

#[test]
fn repeated_navigation_key_candidates_allocate_nothing() {
    for virtualized in [false, true] {
        let list_open = if virtualized {
            "list virtualized=true width=400 height=4000 estimated-item-height=20"
        } else {
            "main"
        };
        let source = format!(
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state firstWork = ""
  state seen = 0
  action pushWork(area: string)
    nav = push(nav, path("work", area))
  action snapFirst
    firstWork = `${{top(nav).id}}`
  action peekBack
    seen = depth(back(nav))
  view
    column
      button press=peekBack testId="peek"
        text "peek"
      if seen > 0
        text `${{seen}}`
      {list_open}
        for e in stack(nav) key=e.id
          column height=20
            if e.name == "dashboard"
              column navigationKey=`${{e.id}}` navigationSplit="split" testId="dash" height=20
                text "dash"
            else if e.name == "work"
              column navigationKey=firstWork navigationSplit="280" testId=`work-${{e.params.area}}` height=20
                text e.params.area
"#
        );
        for count in [16usize, 128] {
            let mut r = boot(&source, "/");
            for i in 0..count {
                r.act("pushWork", vec![Value::str(&format!("area-{i}"))])
                    .unwrap();
                if i == 0 {
                    r.act("snapFirst", vec![]).unwrap();
                }
            }
            if virtualized {
                let c = &r.collections()[0];
                let fb = crate::CollectionFeedback {
                    view: c.view,
                    revision: c.revision,
                    scroll_sequence: c.scroll_sequence + 1,
                    offset: 0.0,
                    port_cross: 400.0,
                    port_main: 16_384.0,
                    cross: 400.0,
                    padding: [0.0; 2],
                    measurements: Vec::new(),
                    focus_view: None,
                    interaction_view: None,
                };
                assert!(r.collection_feedback(fb).unwrap().error.is_none());
            }
            let dash = view(&r, "dash");
            let peek = view(&r, "peek");
            let works: Vec<ViewId> = (0..count)
                .map(|i| view(&r, &format!("work-area-{i}")))
                .collect();
            assert!(r.stack_split_triple(dash));
            for cold_cache in [false, true] {
                if cold_cache {
                    assert!(r.foresee(peek).is_some());
                }
                let ((matched, hits), allocs) = count_allocations(|| {
                    let mut first = None;
                    let mut n = 0usize;
                    for &w in &works {
                        if r.stack_split_middle(w) {
                            first = Some(w);
                            n += 1;
                        }
                    }
                    (first, n)
                });
                assert_eq!(
                    matched,
                    Some(works[0]),
                    "virtualized={virtualized} count={count} cold={cold_cache}"
                );
                assert_eq!(
                    hits, 1,
                    "virtualized={virtualized} count={count} cold={cold_cache}"
                );
                assert_eq!(
                    allocs, 0,
                    "virtualized={virtualized} count={count} cold={cold_cache}: repeated-key sweep must make 0 allocations"
                );
            }
        }
    }
}

#[test]
fn if_else_if_variant_chain_uses_linear_peak_construction_storage() {
    let measure = |variants: usize| {
        let mut source = String::from(
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state variant = 0
  view
    main
      for e in stack(nav) key=e.id
"#,
        );
        for k in 0..variants {
            let kw = if k == 0 { "if" } else { "else if" };
            let _ = write!(
                source,
                r#"        {kw} variant == {k}
          if e.name == "dashboard"
            column navigationKey=`${{e.id}}` navigationSplit="split" testId="dash"
              text "d"
          else if e.name == "work"
            column navigationKey=`${{e.id}}` navigationSplit="280" testId="work"
              text "w"
"#
            );
        }
        let r = boot(&source, "/work/hvac");
        let dash = view(&r, "dash");
        let work = view(&r, "work");
        let (is_triple, peak_bytes) = peak_allocation_bytes(|| r.stack_split_triple(dash));
        assert!(is_triple, "variants={variants}: dash");
        assert!(r.stack_split_middle(work), "variants={variants}: work");
        let (roots, middles) = r.split_middle_sites();
        assert_eq!(roots.len(), variants);
        assert_eq!(middles.len(), variants);
        peak_bytes
    };
    let peak_112 = measure(112);
    let peak_224 = measure(224);
    assert!(
        peak_224 * 10 <= peak_112 * 25,
        "peak construction storage must scale linearly (112: {peak_112} B, 224: {peak_224} B)"
    );
    assert!(
        peak_224 < 250_000,
        "peak construction storage for 224 chained variants too large: {peak_224} B"
    );

    // Distinct route names under shared row-independent guards must scale linearly
    // (both plain non-root routes and distinct root+child routes).
    for with_children in [false, true] {
        let measure_shared = |n: usize| {
            let mut source = String::from(
                r#"routes nav
  dashboard "/"
    work "/work/:area"
"#,
            );
            for k in 0..n {
                let _ = writeln!(source, "  r{k} \"/r{k}\"");
                if with_children {
                    let _ = writeln!(source, "    c{k} \"/r{k}/c\"");
                }
            }
            source.push_str("component App\n");
            for k in 0..n {
                let _ = writeln!(source, "  state g{k} = true");
            }
            source.push_str("  view\n    main\n      for e in stack(nav) key=e.id\n");
            for k in 0..n {
                let _ = writeln!(source, "{}if g{k}", " ".repeat(8 + k * 2));
            }
            let pad = " ".repeat(8 + n * 2);
            let _ = write!(
                source,
                r#"{pad}if e.name == "dashboard"
{pad}  column navigationKey=`${{e.id}}` navigationSplit="split" testId="dash"
{pad}    text "d"
{pad}else if e.name == "work"
{pad}  column navigationKey=`${{e.id}}` navigationSplit="280" testId="work"
{pad}    text "w"
"#
            );
            for k in 0..n {
                let _ = write!(
                    source,
                    r#"{pad}if e.name == "r{k}"
{pad}  column navigationKey=`${{e.id}}`
{pad}    text "r"
"#
                );
            }
            let r = boot(&source, "/work/hvac");
            let dash = view(&r, "dash");
            let (is_triple, peak_bytes) = peak_allocation_bytes(|| r.stack_split_triple(dash));
            assert!(is_triple, "children={with_children} shared={n}: dash");
            assert!(
                r.stack_split_middle(view(&r, "work")),
                "children={with_children} shared={n}: work"
            );
            peak_bytes
        };
        let shared_40 = measure_shared(40);
        let shared_80 = measure_shared(80);
        assert!(
            shared_80 * 10 <= shared_40 * 25 && shared_80 < 200_000,
            "children={with_children}: peak storage with distinct routes under shared guards must scale linearly (40: {shared_40} B, 80: {shared_80} B)"
        );
    }

    // One wide `||` guard naming N root routes with N keyed fallback sites in either arm.
    fn or_tree(terms: &[String]) -> String {
        if terms.len() == 1 {
            return terms[0].clone();
        }
        let mid = terms.len() / 2;
        format!("({} || {})", or_tree(&terms[..mid]), or_tree(&terms[mid..]))
    }
    for true_arm in [false, true] {
        let measure_fallback = |n: usize| {
            let mut source = String::from(
                r#"routes nav
  dashboard "/"
    work "/work/:area"
"#,
            );
            let mut terms = if true_arm {
                Vec::new()
            } else {
                vec!["e.name == \"dashboard\"".to_string()]
            };
            for k in 0..n {
                let _ = writeln!(source, "  r{k} \"/r{k}\"\n    c{k} \"/r{k}/c\"");
                terms.push(format!("e.name == \"r{k}\""));
            }
            source
                .push_str("component App\n  view\n    main\n      for e in stack(nav) key=e.id\n");
            let _ = writeln!(source, "        if {}", or_tree(&terms));
            if true_arm {
                for k in 0..n {
                    let _ = write!(
                        source,
                        r#"          column navigationKey=`${{e.id}}`
            text "f{k}"
"#
                    );
                }
                source.push_str(
                    r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "w"
"#,
                );
            } else {
                source.push_str(
                    r#"          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "d"
        else
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text "w"
"#,
                );
                for k in 0..n {
                    let _ = write!(
                        source,
                        r#"          column navigationKey=`${{e.id}}`
            text "f{k}"
"#
                    );
                }
            }
            let r = boot(&source, "/work/hvac");
            let dash = view(&r, "dash");
            let (is_triple, peak_bytes) = peak_allocation_bytes(|| r.stack_split_triple(dash));
            assert!(is_triple, "true_arm={true_arm} n={n}: dash");
            assert!(
                r.stack_split_middle(view(&r, "work")),
                "true_arm={true_arm} n={n}: work"
            );
            peak_bytes
        };
        let fb_64 = measure_fallback(64);
        let fb_128 = measure_fallback(128);
        let fb_256 = measure_fallback(256);
        assert!(
            fb_128 * 10 <= fb_64 * 25 && fb_256 * 10 <= fb_128 * 25 && fb_256 < 160_000,
            "true_arm={true_arm} fallback peak storage must scale linearly (64: {fb_64} B, 128: {fb_128} B, 256: {fb_256} B)"
        );
    }

    // Negative controls: unexcluded fallback, true-arm `||` naming dashboard, and duplicate name in `||`.
    for (label, source) in [
        (
            "unexcluded fallback outside shared guard vetoes",
            stack_src(
                "  r0 \"/r0\"\n    c0 \"/r0/c\"\n",
                "",
                r#"        if (e.name == "dashboard" || e.name == "r0")
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "d"
        else
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text "w"
        column navigationKey=`${e.id}`
          text "unexcluded"
"#,
            ),
        ),
        (
            "fallback inside true arm of || naming dashboard vetoes",
            stack_src(
                "  r0 \"/r0\"\n    c0 \"/r0/c\"\n",
                "",
                r#"        if (e.name == "dashboard" || e.name == "r0")
          column navigationKey=`${e.id}`
            text "fallback"
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "w"
"#,
            ),
        ),
        (
            "duplicate dashboard in || guard still vetoes",
            stack_src(
                "",
                "",
                r#"        if (e.name == "dashboard" || e.name == "dashboard")
          column navigationKey=`${e.id}`
            text "dup"
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "w"
"#,
            ),
        ),
    ] {
        let rv = boot(&source, "/work/hvac");
        assert!(!rv.stack_split_triple(view(&rv, "dash")), "{label}: dash");
        assert!(!rv.stack_split_middle(view(&rv, "work")), "{label}: work");
    }
}

#[test]
fn portal_past_kernel_depth_dispatches_and_resolves_middle() {
    let mut s = String::from(
        r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state clicks = 0
  action bump
    clicks = clicks + 1
  view
    main
      column id="host"
"#,
    );
    for d in 0..100 {
        let _ = writeln!(s, "{}column", " ".repeat(6 + d * 2));
    }
    let _ = writeln!(s, "{}column portal=\"host\"", " ".repeat(206));
    for d in 0..40 {
        let _ = writeln!(s, "{}column", " ".repeat(208 + d * 2));
    }
    let p = " ".repeat(288);
    let _ = write!(
        s,
        r#"{p}button press=bump testId="deep-btn"
{p}  text `${{clicks}}`
{p}for e in stack(nav) key=e.id
{p}  if e.name == "dashboard"
{p}    column navigationKey=`${{e.id}}` navigationSplit="split" testId="dash"
{p}      text "d"
{p}  else if e.name == "work"
{p}    column navigationKey=`${{e.id}}` navigationSplit="280" testId="work"
{p}      text e.params.area
"#
    );
    let mut r = boot(&s, "/work/hvac");
    r.dispatch(view(&r, "deep-btn"), crate::Event::Press)
        .unwrap();
    assert_eq!(r.slot("clicks"), Some(&Value::Number(1.0)));
    assert!(r.stack_split_triple(view(&r, "dash")));
    assert!(r.stack_split_middle(view(&r, "work")));
}

#[test]
fn deep_match_binding_past_depth_63_stays_row_independent() {
    let build = |depth: usize, scrutinee: &str, outer_match: bool| {
        let mut s = String::from(
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state shown = true
  state mode: option<string> = some("wide")
  view
    main
"#,
        );
        let mut indent = 6usize;
        if outer_match {
            let _ = writeln!(s, "      match mode\n        case some(m)");
            indent += 4;
        }
        let _ = writeln!(s, "{}for e in stack(nav) key=e.id", " ".repeat(indent));
        indent += 2;
        for _ in 0..depth {
            let _ = writeln!(s, "{}if shown", " ".repeat(indent));
            indent += 2;
        }
        if !outer_match {
            let mp = " ".repeat(indent);
            let _ = writeln!(s, "{mp}match {scrutinee}\n{mp}  case some(m)");
            indent += 4;
        }
        let p = " ".repeat(indent);
        let _ = write!(
            s,
            r#"{p}if m == "wide"
{p}  if e.name == "dashboard"
{p}    column navigationKey=`${{e.id}}` navigationSplit="split" testId="dash"
{p}      text m
{p}  else if e.name == "work"
{p}    column navigationKey=`${{e.id}}` navigationSplit="280" testId="work"
{p}      text e.params.area
{p}else
{p}  if e.name == "dashboard"
{p}    column navigationKey=`${{e.id}}` testId="dash-plain"
{p}      text "p"
"#
        );
        let mp = " ".repeat(if outer_match { 8 } else { indent - 2 });
        let _ = writeln!(s, "{mp}case none\n{mp}  column\n{mp}    text \"n\"");
        s
    };
    for (label, src, expect) in [
        ("depth 65 row-indep match", build(65, "mode", false), true),
        (
            "depth 65 row-dep match",
            build(65, "(e.id >= 0 ? some(\"wide\") : none)", false),
            false,
        ),
        ("depth 62 outer match", build(62, "mode", true), true),
        (
            "depth 63 outer match (saturated)",
            build(63, "mode", true),
            false,
        ),
    ] {
        let r = boot(&src, "/work/hvac");
        assert_eq!(
            r.stack_split_triple(view(&r, "dash")),
            expect,
            "{label}: dash"
        );
        assert_eq!(
            r.stack_split_middle(view(&r, "work")),
            expect,
            "{label}: work"
        );
    }
}

#[test]
fn sibling_eager_loop_is_not_scanned_by_middle_lookup() {
    let items: String = (0..1024)
        .map(|i| format!("{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!(
        r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state items = [{items}]
  state firstWork = ""
  action pushWork(area: string)
    nav = push(nav, path("work", area))
  action snap
    firstWork = `${{top(nav).id}}`
  view
    main
      for x in items key=x
        text `${{x}}`
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${{e.id}}` navigationSplit="split" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=firstWork navigationSplit="280" testId=`work-${{e.params.area}}`
            text e.params.area
"#
    );
    let mut r = boot(&source, "/");
    for i in 0..8 {
        r.act("pushWork", vec![Value::str(&format!("a{i}"))])
            .unwrap();
        if i == 0 {
            r.act("snap", vec![]).unwrap();
        }
    }
    let work0 = view(&r, "work-a0");
    let work7 = view(&r, "work-a7");
    assert!(r.stack_split_triple(view(&r, "dash")));
    let site = r.plan_site_of(work0).unwrap();
    let each = r.split_middle_sites().1[&site].0;
    let up = |v| r.kernel.node(v)?.parent;
    let tree = r.tree.as_ref().unwrap();
    assert_eq!(
        tree.in_row(work0, each, 1, up, (&r.plan, |v| r.ids.site(v))),
        (Some(site), 0),
        "sibling 1024-row eager loop must not be scanned for row 1"
    );
    assert_eq!(
        tree.in_row(work7, each, 1, up, (&r.plan, |v| r.ids.site(v))),
        (None, 0),
        "sibling 1024-row eager loop must not be scanned for repeated-key miss"
    );
    let ((hit, miss), allocs) =
        count_allocations(|| (r.stack_split_middle(work0), r.stack_split_middle(work7)));
    assert_eq!((hit, miss, allocs), (true, false, 0));
}

#[test]
fn route_name_keys_recognize_middle_column() {
    let named_keys = r#"routes nav
  dashboard "/"
    work "/work/:area"
      detail "/work/:area/:id"
component App
  action pushUrl(url: string)
    nav = push(nav, url)
  view
    main navigationKey=top(nav).name navigationBack="back" navigate=pushUrl
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=e.name navigationSplit="split" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=e.name navigationSplit="280" testId=`work-${e.params.area}`
            text e.params.area
        else
          column navigationKey=e.name testId="detail"
            text e.params.id
"#;
    let mut rn = boot(named_keys, "/work/hvac/1");
    assert!(rn.stack_split_triple(view(&rn, "dash")));
    assert!(rn.stack_split_middle(view(&rn, "work-hvac")));
    assert!(!rn.stack_split_middle(view(&rn, "detail")));
    rn.act("pushUrl", vec![Value::str("/work/plumbing")])
        .unwrap();
    let (work_hvac, work_plumbing) = (view(&rn, "work-hvac"), view(&rn, "work-plumbing"));
    let ((hit, miss), allocs) = count_allocations(|| {
        (
            rn.stack_split_middle(work_hvac),
            rn.stack_split_middle(work_plumbing),
        )
    });
    assert_eq!((hit, miss, allocs), (true, false, 0));
}

#[test]
fn pushed_root_past_row_zero_does_not_qualify_for_triple() {
    for virtualized in [false, true] {
        let list_open = if virtualized {
            "list virtualized=true width=400 height=4000 estimated-item-height=20"
        } else {
            "main"
        };
        let source = format!(
            r#"routes nav
  other "/other"
  dashboard "/"
    work "/work/:area"
component App
  action pushUrl(url: string)
    nav = push(nav, url)
  view
    column
      {list_open}
        for e in stack(nav) key=e.id
          column height=20
            if e.name == "dashboard"
              column navigationKey=`${{e.id}}` navigationSplit="split" testId=`dash-${{e.id}}` height=20
                text "d"
            else if e.name == "work"
              column navigationKey=`${{e.id}}` navigationSplit="280" testId="work" height=20
                text e.params.area
"#
        );
        // Start at Other (which renders no route element), then push Dashboard and Work.
        let mut r = boot(&source, "/other");
        r.act("pushUrl", vec![Value::str("/")]).unwrap();
        r.act("pushUrl", vec![Value::str("/work/hvac")]).unwrap();
        let dash = (0..8)
            .find_map(|id| {
                r.kernel()
                    .find_by_test_id(&format!("dash-{id}"))
                    .first()
                    .copied()
            })
            .map(|k| r.kernel().node_by_key(k).unwrap().id)
            .unwrap();
        let work = view(&r, "work");
        assert!(
            !r.stack_split_triple(dash),
            "virtualized={virtualized}: pushed Dashboard over unrendered Other must not qualify"
        );
        assert!(
            !r.stack_split_middle(work),
            "virtualized={virtualized}: Work over pushed Dashboard must not qualify"
        );

        // Start at Dashboard, push Work, then push a second Dashboard at row 2.
        let mut r2 = boot(&source, "/");
        r2.act("pushUrl", vec![Value::str("/work/hvac")]).unwrap();
        r2.act("pushUrl", vec![Value::str("/")]).unwrap();
        let mut dashes: Vec<ViewId> = Vec::new();
        for id in 0..8 {
            if let Some(&k) = r2.kernel().find_by_test_id(&format!("dash-{id}")).first() {
                dashes.push(r2.kernel().node_by_key(k).unwrap().id);
            }
        }
        assert_eq!(dashes.len(), 2);
        // Warm cache, then check zero-allocation steady-state root queries.
        assert!(r2.stack_split_triple(dashes[0]));
        let ((first_ok, second_ok), allocs) = count_allocations(|| {
            (
                r2.stack_split_triple(dashes[0]),
                r2.stack_split_triple(dashes[1]),
            )
        });
        assert_eq!(
            (first_ok, second_ok, allocs),
            (true, false, 0),
            "virtualized={virtualized}: row-0 Dashboard qualifies and pushed row-2 Dashboard does not"
        );
    }
}

#[test]
fn failed_find_keeps_rows_scanned_count() {
    let nested_lists = r#"component App
  state groups = ["g0", "g1", "g2"]
  state rows = ["a", "b"]
  view
    main
      for g in groups key=g
        list virtualized=true width=200 height=200 estimated-item-height=20 testId=`list-${g}`
          for x in rows key=x
            text x height=20
"#;
    let rl = boot(nested_lists, "/");
    let third_list = view(&rl, "list-g2");
    let wrapper = rl.kernel.node(third_list).unwrap().children()[0];
    let mut scanned = 0usize;
    let found =
        rl.tree
            .as_ref()
            .unwrap()
            .find(wrapper, |v| rl.kernel.node(v)?.parent, &mut scanned);
    assert!(found.is_none());
    assert_eq!(scanned, 3, "failed lookup must retain rows scanned");
}
