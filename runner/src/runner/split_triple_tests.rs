use crate::Runner;
use exact_kernel::{Kernel, ViewId};

#[path = "split_triple_guards_tests.rs"]
mod guards;
#[path = "split_triple_lookup_tests.rs"]
mod lookup;

pub(super) fn boot(source: &str, url: &str) -> Runner<()> {
    let plan = contract::compile(source).unwrap();
    Runner::boot(plan, (), Kernel::with_monospace(), Default::default(), url).unwrap()
}

pub(super) fn view(r: &Runner<()>, test_id: &str) -> ViewId {
    let k = r.kernel();
    k.node_by_key(k.find_by_test_id(test_id)[0]).unwrap().id
}

pub(super) fn stack_src(extra_routes: &str, decls: &str, body: &str) -> String {
    format!(
        r#"routes nav
  dashboard "/"
    work "/work/:area"
{extra_routes}component App
{decls}  view
    main
      for e in stack(nav) key=e.id
{body}"#
    )
}

#[test]
fn intervening_else_if_reading_item_still_recognizes_middle() {
    let cases = [
        (
            "else if e.name == detail || settings between dashboard and work",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
      detail "/work/:area/:id"
    settings "/settings"
component App
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "detail" || e.name == "settings"
          column navigationKey=`${e.id}` testId="other"
            text "other"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
        ),
        (
            "else if reading e.params between dashboard and work",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.params.area == "closed"
          column navigationKey=`${e.id}` testId="closed"
            text "closed"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
        ),
        (
            "single-route else if before dashboard and between work and dashboard",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
      detail "/work/:area/:id"
    settings "/settings"
component App
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
        else if e.name == "detail"
          column navigationKey=`${e.id}` testId="other"
            text "other"
        else if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
"#,
        ),
    ];
    for (label, source) in cases {
        let r = boot(source, "/work/hvac");
        let (roots, middles) = r.split_middle_sites();
        assert_eq!(roots.len(), 1, "{label}: expected 1 root site");
        assert_eq!(middles.len(), 1, "{label}: expected 1 middle site");
        let dash = view(&r, "dash");
        let work = view(&r, "work");
        assert!(r.stack_split_triple(dash), "{label}: dash");
        assert!(r.stack_split_middle(work), "{label}: work");
        assert!(
            r.stack_split(dash, None).is_some_and(|s| s.asked),
            "{label}"
        );
        assert_eq!(
            r.stack_split(work, None).and_then(|s| s.width),
            Some(280.0),
            "{label}"
        );
    }
}

#[test]
fn separate_outer_if_shown_guards_pair_by_loop_and_declared_parent() {
    let cases = [
        (
            "separate if shown directly under for",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state shown = true
  view
    main
      for e in stack(nav) key=e.id
        if shown
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "dash"
        if shown
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#,
        ),
        (
            "separate if shown inside shared layout column",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state shown = true
  view
    main
      for e in stack(nav) key=e.id
        column
          if shown
            if e.name == "dashboard"
              column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
                text "dash"
          if shown
            if e.name == "work"
              column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                text e.params.area
"#,
        ),
    ];
    for (label, source) in cases {
        let r = boot(source, "/work/hvac");
        let (roots, middles) = r.split_middle_sites();
        assert_eq!(roots.len(), 1, "{label}: expected 1 root site");
        assert_eq!(middles.len(), 1, "{label}: expected 1 middle site");
        assert!(r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(r.stack_split_middle(view(&r, "work")), "{label}: work");
    }
}

#[test]
fn opposite_arms_of_row_independent_condition_do_not_pair() {
    let roomy = "  state roomy = false\n";
    let cases = [
        (
            "asking dash in if roomy, work and plain dash in else",
            stack_src(
                "",
                roomy,
                r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
        else
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
          else
            column navigationKey=`${e.id}` testId="dash-plain"
              text "plain"
"#,
            ),
            Some("dash-plain"),
        ),
        (
            "asking dash in if roomy, work alone in else",
            stack_src(
                "",
                roomy,
                r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
        else
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#,
            ),
            None,
        ),
        (
            "fallback plain dash in else with work outside if roomy",
            stack_src(
                "",
                roomy,
                r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
        else
          column navigationKey=`${e.id}` testId="dash-plain"
            text "plain"
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
            ),
            Some("dash-plain"),
        ),
        (
            "fallback plain dash inside else of if work and else of if roomy",
            stack_src(
                "",
                roomy,
                r#"        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
        else
          if roomy
            if e.name == "dashboard"
              column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
                text "ask"
          else
            column navigationKey=`${e.id}` testId="dash-plain"
              text "plain"
"#,
            ),
            Some("dash-plain"),
        ),
        (
            "wrapped non-top-level dashboard in else with work outside if roomy",
            stack_src(
                "",
                roomy,
                r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
        else
          if e.name == "dashboard"
            column
              column navigationKey=`${e.id}` navigationSplit="split" testId="dash-plain"
                text "wrapped"
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
            ),
            Some("dash-plain"),
        ),
    ];
    for (label, source, plain_id) in cases {
        let r = boot(&source, "/work/hvac");
        let (roots, middles) = r.split_middle_sites();
        assert!(roots.is_empty(), "{label}: expected no paired roots");
        assert!(middles.is_empty(), "{label}: expected no paired middles");
        if let Some(id) = plain_id {
            assert!(!r.stack_split_triple(view(&r, id)), "{label}: plain dash");
        }
        assert!(!r.stack_split_middle(view(&r, "work")), "{label}: work");
    }
}

#[test]
fn inactive_plain_root_in_opposite_arm_does_not_veto_valid_split() {
    let toggle = "  state roomy = true\n  action toggle\n    roomy = !roomy\n";
    let cases = [
        (
            "plain dashboard in else of if roomy",
            stack_src(
                "",
                toggle,
                r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
        else
          if e.name == "dashboard"
            column navigationKey=`${e.id}` testId="dash-plain"
              text "plain"
"#,
            ),
        ),
        (
            "plain fallback in else of if roomy",
            stack_src(
                "",
                toggle,
                r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
        else
          column navigationKey=`${e.id}` testId="dash-plain"
            text "plain"
"#,
            ),
        ),
        (
            "plain dashboard in opposite arm of row-independent match",
            stack_src(
                "",
                "  state mode: option<string> = some(\"wide\")\n  action toggle\n    mode = none\n",
                r#"        match mode
          case some(m)
            if e.name == "dashboard"
              column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
                text m
            else if e.name == "work"
              column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                text e.params.area
          case none
            if e.name == "dashboard"
              column navigationKey=`${e.id}` testId="dash-plain"
                text "plain"
"#,
            ),
        ),
    ];
    for (label, source) in cases {
        let mut r = boot(&source, "/work/hvac");
        let (roots, middles) = r.split_middle_sites();
        assert_eq!(roots.len(), 1, "{label}: expected 1 root site");
        assert_eq!(middles.len(), 1, "{label}: expected 1 middle site");
        assert!(r.stack_split_triple(view(&r, "dash-ask")), "{label}: dash");
        assert!(r.stack_split_middle(view(&r, "work")), "{label}: work");
        r.act("toggle", vec![]).unwrap();
        assert!(
            !r.stack_split_triple(view(&r, "dash-plain")),
            "{label}: plain dash after toggle"
        );
    }

    // One arm has a conflicting plain Dashboard (vetoed); the opposite arm is clean (valid).
    let selective = stack_src(
        "",
        toggle,
        r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-1"
              text "ask1"
          if e.name == "dashboard"
            column navigationKey=`${e.id}` testId="plain-1"
              text "plain1"
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work-1"
              text "w1"
        else
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-2"
              text "ask2"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work-2"
              text "w2"
"#,
    );
    let mut rs = boot(&selective, "/work/hvac");
    let (roots, middles) = rs.split_middle_sites();
    assert_eq!(roots.len(), 1);
    assert_eq!(middles.len(), 1);
    assert!(!rs.stack_split_triple(view(&rs, "dash-1")));
    assert!(!rs.stack_split_triple(view(&rs, "plain-1")));
    assert!(!rs.stack_split_middle(view(&rs, "work-1")));
    rs.act("toggle", vec![]).unwrap();
    assert!(rs.stack_split_triple(view(&rs, "dash-2")));
    assert!(rs.stack_split_middle(view(&rs, "work-2")));

    // A plain Dashboard under an independent `if extra` CAN coexist with `if roomy`'s Work.
    let independent = stack_src(
        "",
        "  state roomy = true\n  state extra = true\n",
        r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text "work"
        if extra
          if e.name == "dashboard"
            column navigationKey=`${e.id}` testId="dash-plain"
              text "plain"
"#,
    );
    let ri = boot(&independent, "/work/hvac");
    let (roots, middles) = ri.split_middle_sites();
    assert!(roots.is_empty());
    assert!(middles.is_empty());
    assert!(!ri.stack_split_triple(view(&ri, "dash-ask")));
    assert!(!ri.stack_split_middle(view(&ri, "work")));
}

#[test]
fn repeated_slot_and_derive_guards_share_compatibility_across_regions() {
    let toggle = "  state wide = true\n  action toggle\n    wide = !wide\n";
    let valid_cases = [
        (
            "asking dash in if wide, plain dash in else, work in second if wide",
            stack_src(
                "",
                toggle,
                r#"        if wide
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
        else
          if e.name == "dashboard"
            column navigationKey=`${e.id}` testId="dash-plain"
              text "plain"
        if wide
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#,
            ),
            true,
        ),
        (
            "plain dash in if !wide does not veto work in if wide",
            stack_src(
                "",
                toggle,
                r#"        if wide
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
        if !wide
          if e.name == "dashboard"
            column navigationKey=`${e.id}` testId="dash-plain"
              text "plain"
        if wide
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#,
            ),
            true,
        ),
        (
            "nested overlapping opposite arms across two slots do not double-count",
            stack_src(
                "",
                "  state a = true\n  state b = true\n",
                r#"        if a
          if b
            if e.name == "dashboard"
              column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
                text "ask"
        else
          if b
            text "b"
          else
            if e.name == "dashboard"
              column navigationKey=`${e.id}` testId="dash-plain"
                text "plain"
        if a
          if b
            if e.name == "work"
              column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                text e.params.area
"#,
            ),
            false,
        ),
        (
            "settled derive repeated across two if guards",
            stack_src(
                "",
                "  state width = 1000\n  derive wide = width >= 840\n",
                r#"        if wide
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
        else
          if e.name == "dashboard"
            column navigationKey=`${e.id}` testId="dash-plain"
              text "plain"
        if wide
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#,
            ),
            false,
        ),
        (
            "outer-owned component slot repeated across two if guards",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state ready = true
  view
    main
      if ready
        Shell(nav=nav)
component Shell
  props
    nav: Router
  state wide = true
  view
    column
      for e in stack(nav) key=e.id
        if wide
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
        else
          if e.name == "dashboard"
            column navigationKey=`${e.id}` testId="dash-plain"
              text "plain"
        if wide
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#
            .to_string(),
            false,
        ),
        (
            "prop-forwarded slot with if show and if !show across regions plus dead contradictory veto",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state wide = true
  view
    main
      Pane(nav=nav, show=wide)
component Pane
  props
    nav: Router
    show: bool
  view
    column
      for e in stack(nav) key=e.id
        if show
          if show
            if e.name == "dashboard"
              column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
                text "ask"
          if !show
            if e.name == "dashboard"
              column navigationKey=`${e.id}` testId="dead-plain"
                text "dead"
        if !show
          if e.name == "dashboard"
            column navigationKey=`${e.id}` testId="dash-plain"
              text "plain"
        if show
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#
            .to_string(),
            false,
        ),
    ];
    for (label, source, can_toggle) in valid_cases {
        let mut r = boot(&source, "/work/hvac");
        assert!(r.stack_split_triple(view(&r, "dash-ask")), "{label}: dash");
        assert!(r.stack_split_middle(view(&r, "work")), "{label}: work");
        if can_toggle {
            r.act("toggle", vec![]).unwrap();
            assert!(
                !r.stack_split_triple(view(&r, "dash-plain")),
                "{label}: plain after toggle"
            );
        }
    }

    let reject_cases = [
        (
            "asking dash in if wide and asking work in else of second if wide do not pair",
            stack_src(
                "",
                "  state wide = false\n",
                r#"        if wide
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
        if wide
          text "wide"
        else
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#,
            ),
        ),
        (
            "per-row component slot repeated across two if guards stays row-dependent",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main
      for e in stack(nav) key=e.id
        RowCell(name=e.name, id=e.id, area=e.params.area)
component RowCell
  props
    name: string
    id: number
    area: string
  state wide = true
  view
    column
      if wide
        if name == "dashboard"
          column navigationKey=`${id}` navigationSplit="split" testId="dash-ask"
            text "ask"
      else
        if name == "dashboard"
          column navigationKey=`${id}` testId="dash-plain"
            text "plain"
      if wide
        if name == "work"
          column navigationKey=`${id}` navigationSplit="280" testId="work"
            text area
"#
            .to_string(),
        ),
    ];
    for (label, source) in reject_cases {
        let r = boot(&source, "/work/hvac");
        let (roots, middles) = r.split_middle_sites();
        assert!(roots.is_empty(), "{label}: no paired roots");
        assert!(middles.is_empty(), "{label}: no paired middles");
        assert!(!r.stack_split_middle(view(&r, "work")), "{label}: work");
    }
}

#[test]
fn layout_only_column_around_route_guard_still_pairs() {
    let valid_cases = [
        (
            "layout-only column around work guard in plain main",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        column
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#,
        ),
        (
            "layout-only column inside else around work guard",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else
          column
            if e.name == "work"
              column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                text e.params.area
"#,
        ),
        (
            "layout-only column around dashboard guard beside work guard",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main
      for e in stack(nav) key=e.id
        column
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "dash"
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
        ),
    ];
    for (label, source) in valid_cases {
        let r = boot(source, "/work/hvac");
        let (roots, middles) = r.split_middle_sites();
        assert_eq!(roots.len(), 1, "{label}: expected 1 root site");
        assert_eq!(middles.len(), 1, "{label}: expected 1 middle site");
        assert!(r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(r.stack_split_middle(view(&r, "work")), "{label}: work");
    }

    // Wrapping inside the guard arm itself (not top-level in the arm) still returns false.
    let nested_in_arm = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#;
    let rn = boot(nested_in_arm, "/work/hvac");
    let (roots, middles) = rn.split_middle_sites();
    assert!(roots.is_empty());
    assert!(middles.is_empty());
    assert!(!rn.stack_split_triple(view(&rn, "dash")));
    assert!(!rn.stack_split_middle(view(&rn, "work")));
}

#[test]
fn row_dependent_first_arm_plain_dashboard_vetoes_middle() {
    let veto_cases = [
        (
            "else if e.name != work mounting plain dashboard beside wide asking dashboard",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state wide = false
  view
    main
      for e in stack(nav) key=e.id
        if wide
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
        else if e.name != "work"
          column navigationKey=`${e.id}` testId="dash"
            text "plain"
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
        ),
        (
            "if e.name == dashboard && compact before asking dashboard",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state compact = true
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "dashboard" && compact
          column navigationKey=`${e.id}` testId="dash"
            text "plain"
        else if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
            text "ask"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
        ),
        (
            "if e.name == dashboard || e.name == settings before asking dashboard",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
    settings "/settings"
component App
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "dashboard" || e.name == "settings"
          column navigationKey=`${e.id}` testId="dash"
            text "plain"
        else if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
            text "ask"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
        ),
        (
            "if i == 0 before asking dashboard",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main
      for e, i in stack(nav) key=e.id
        if i == 0
          column navigationKey=`${e.id}` testId="dash"
            text "plain"
        else if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
            text "ask"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
        ),
    ];
    for (label, source) in veto_cases {
        let r = boot(source, "/work/hvac");
        let (roots, middles) = r.split_middle_sites();
        assert!(roots.is_empty(), "{label}: expected no paired roots");
        assert!(middles.is_empty(), "{label}: expected no paired middles");
        assert!(!r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(!r.stack_split_middle(view(&r, "work")), "{label}: work");
    }

    // Explicit disjunction of non-root literal routes before Dashboard does not veto Dashboard.
    let compound_before_dash = r#"routes nav
  dashboard "/"
    work "/work/:area"
      detail "/work/:area/:id"
    settings "/settings"
    about "/about"
component App
  state compact = false
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
        else if e.name == "detail" || e.name == "settings"
          column navigationKey=`${e.id}` testId="other"
            text "other"
        else if e.name == "about" || (e.name == "detail" || e.name == "settings")
          column navigationKey=`${e.id}` testId="other2"
            text "other2"
        else if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
"#;
    let rc = boot(compound_before_dash, "/work/hvac");
    assert!(rc.stack_split_triple(view(&rc, "dash")));
    assert!(rc.stack_split_middle(view(&rc, "work")));

    // A disjunction mixing a literal route with an unknown condition stays a conservative veto.
    let unknown_disjunction = r#"routes nav
  dashboard "/"
    work "/work/:area"
    detail "/work/:area/:id"
component App
  state compact = false
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
        else if e.name == "detail" || compact
          column navigationKey=`${e.id}` testId="other"
            text "other"
        else if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
"#;
    let ru = boot(unknown_disjunction, "/work/hvac");
    assert!(!ru.stack_split_triple(view(&ru, "dash")));
    assert!(!ru.stack_split_middle(view(&ru, "work")));
}
