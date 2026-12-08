use super::{boot, stack_src, view};

#[test]
fn outer_owned_component_state_and_match_bindings_are_row_independent() {
    let valid_cases = [
        (
            "component state owned by outer if ready (inactive plain dash in else)",
            true,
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
  state roomy = true
  action toggle
    roomy = !roomy
  view
    column
      for e in stack(nav) key=e.id
        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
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
        (
            "component state owned by outer for panes (inactive plain dash in else)",
            true,
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state panes = ["main"]
  view
    main
      for p in panes key=p
        Shell(nav=nav)
component Shell
  props
    nav: Router
  state roomy = true
  action toggle
    roomy = !roomy
  view
    column
      for e in stack(nav) key=e.id
        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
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
        (
            "component mutation owned by outer if ready (inactive plain dash in else)",
            false,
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
  mutation save as shape number
  view
    column
      for e in stack(nav) key=e.id
        if !pending(save)
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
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
        (
            "match binding m read by inner if m == wide (inactive plain dash in else)",
            false,
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state mode: option<string> = some("wide")
  view
    main
      for e in stack(nav) key=e.id
        match mode
          case some(m)
            if m == "wide"
              if e.name == "dashboard"
                column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
                  text m
              else if e.name == "work"
                column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                  text e.params.area
            else
              if e.name == "dashboard"
                column navigationKey=`${e.id}` testId="dash-plain"
                  text "plain"
          case none
            column
              text "none"
"#,
        ),
    ];
    for (label, has_owned_slot, source) in valid_cases {
        let r = boot(source, "/work/hvac");
        if has_owned_slot {
            assert!(
                r.plan.slots.iter().any(|s| s.owner.is_some()),
                "{label}: expected arm-owned slot in plan"
            );
        } else if label.contains("mutation") {
            assert!(
                r.plan.mutations.iter().any(|m| m.owner.is_some()),
                "{label}: expected arm-owned mutation in plan"
            );
        }
        let (roots, middles) = r.split_middle_sites();
        assert_eq!(roots.len(), 1, "{label}: expected 1 root site");
        assert_eq!(middles.len(), 1, "{label}: expected 1 middle site");
        assert!(r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(r.stack_split_middle(view(&r, "work")), "{label}: work");
    }

    let reject_cases = [
        (
            "component state owned by outer if ready: opposite arms do not pair",
            true,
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
  state roomy = false
  action toggle
    roomy = !roomy
  view
    column
      for e in stack(nav) key=e.id
        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "ask"
        else
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#,
        ),
        (
            "match binding m read by inner if m == wide: opposite arms do not pair",
            false,
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state mode: option<string> = some("narrow")
  view
    main
      for e in stack(nav) key=e.id
        match mode
          case some(m)
            if m == "wide"
              if e.name == "dashboard"
                column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
                  text m
            else
              if e.name == "work"
                column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                  text e.params.area
          case none
            column
              text "none"
"#,
        ),
        (
            "per-row component state inside for stays row-dependent and vetoes",
            true,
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
  state roomy = true
  action toggle
    roomy = !roomy
  view
    column
      if roomy
        if name == "dashboard"
          column navigationKey=`${id}` navigationSplit="split" testId="dash"
            text "ask"
        else if name == "work"
          column navigationKey=`${id}` navigationSplit="280" testId="work"
            text area
      else
        if name == "dashboard"
          column navigationKey=`${id}` testId="dash-plain"
            text "plain"
"#,
        ),
        (
            "row-dependent match binding inside for stays row-dependent and vetoes",
            false,
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main
      for e in stack(nav) key=e.id
        match (e.id >= 0 ? some("wide") : none)
          case some(m)
            if m == "wide"
              if e.name == "dashboard"
                column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
                  text m
              else if e.name == "work"
                column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                  text e.params.area
            else
              if e.name == "dashboard"
                column navigationKey=`${e.id}` testId="dash-plain"
                  text "plain"
          case none
            column
              text "none"
"#,
        ),
    ];
    for (label, has_owned_slot, source) in reject_cases {
        let r = boot(source, "/work/hvac");
        if has_owned_slot {
            assert!(
                r.plan.slots.iter().any(|s| s.owner.is_some()),
                "{label}: expected arm-owned slot in plan"
            );
        }
        let (roots, middles) = r.split_middle_sites();
        assert!(roots.is_empty(), "{label}: expected no paired roots");
        assert!(middles.is_empty(), "{label}: expected no paired middles");
        assert!(!r.stack_split_middle(view(&r, "work")), "{label}: work");
    }
}

#[test]
fn route_guard_rebases_unsettled_derive_owner_frame_depth() {
    // 1. Outer-loop prop thunk `show=(p.kind == "wide")` must not be mistaken for `e.name`.
    let outer_show = r#"shape Pane
  id: string
  kind: string
routes nav
  dashboard "/"
    work "/work/:area"
component App
  state panes: Pane[] = [Pane(id="p0", kind="wide")]
  view
    main
      for p in panes key=p.id
        PaneStack(nav=nav, show=(p.kind == "wide"))
component PaneStack
  props
    nav: Router
    show: bool
  view
    column
      for e in stack(nav) key=e.id
        if show
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "d"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#;
    let r_show = boot(outer_show, "/work/hvac");
    assert!(
        r_show.stack_split_triple(view(&r_show, "dash")),
        "outer p.kind == wide prop must not exclude dashboard"
    );
    assert!(
        r_show.stack_split_middle(view(&r_show, "work")),
        "outer p.kind == wide prop must not exclude work"
    );

    // 2. Inner prop thunk `isWork=(e.name == "work")` tested under `if shown` (d=1, cut=1) matches.
    let inner_thunk = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state shown = true
  view
    main
      for e in stack(nav) key=e.id
        RowGuard(id=e.id, area=e.params.area, shown=shown, isDash=(e.name == "dashboard"), isWork=(e.name == "work"))
component RowGuard
  props
    id: number
    area: string
    shown: bool
    isDash: bool
    isWork: bool
  view
    column
      if shown
        if isDash
          column navigationKey=`${id}` navigationSplit="split" testId="dash"
            text "d"
        else if isWork
          column navigationKey=`${id}` navigationSplit="280" testId="work"
            text area
"#;
    let r_inner = boot(inner_thunk, "/work/hvac");
    assert!(
        r_inner.stack_split_triple(view(&r_inner, "dash")),
        "inner e.name == dashboard prop under if shown should match"
    );
    assert!(
        r_inner.stack_split_middle(view(&r_inner, "work")),
        "inner e.name == work prop under if shown should match"
    );

    // 3. Outer-loop prop thunks `p.name == "work" / "other" / "dashboard"` must never match `e.name`.
    let outer_is_work = r#"shape Pane
  id: string
  name: string
routes nav
  dashboard "/"
    work "/work/:area"
component App
  state panes: Pane[] = [Pane(id="p0", name="work")]
  view
    main
      for p in panes key=p.id
        PaneStack(nav=nav, isWork=(p.name == "work"))
component PaneStack
  props
    nav: Router
    isWork: bool
  view
    column
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "d"
        if isWork
          column navigationKey=`${e.id}` navigationSplit="280" testId=`work-${e.name}`
            text e.name
"#;
    let outer_is_other = r#"shape Pane
  id: string
  name: string
routes nav
  dashboard "/"
    work "/work/:area"
    other "/other"
component App
  state panes: Pane[] = [Pane(id="p0", name="other")]
  view
    main
      for p in panes key=p.id
        PaneStack(nav=nav, isOther=(p.name == "other"))
component PaneStack
  props
    nav: Router
    isOther: bool
  view
    column
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
        if isOther
          column navigationKey=`${e.id}` testId=`plain-${e.name}`
            text e.name
"#;
    let outer_else_dash = r#"shape Pane
  id: string
  name: string
routes nav
  dashboard "/"
    work "/work/:area"
component App
  state panes: Pane[] = [Pane(id="p0", name="other")]
  view
    main
      for p in panes key=p.id
        PaneStack(nav=nav, isDash=(p.name == "dashboard"))
component PaneStack
  props
    nav: Router
    isDash: bool
  view
    column
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
        if isDash
          text "ignored"
        else
          column navigationKey=`${e.id}` testId=`fb-${e.name}`
            text e.name
"#;
    for (label, source, work_id) in [
        (
            "outer p.name == work must not become middle guard",
            outer_is_work,
            "work-work",
        ),
        (
            "outer p.name == other must veto dashboard",
            outer_is_other,
            "work",
        ),
        (
            "else of outer p.name == dashboard must not exclude dashboard",
            outer_else_dash,
            "work",
        ),
    ] {
        let r = boot(source, "/work/hvac");
        let (roots, middles) = r.split_middle_sites();
        assert!(roots.is_empty(), "{label}: no paired roots");
        assert!(middles.is_empty(), "{label}: no paired middles");
        assert!(!r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(!r.stack_split_middle(view(&r, work_id)), "{label}: work");
    }
}

#[test]
fn inner_for_plain_root_vetoes_middle() {
    let decls = "  state roomy = false\n  state xs = [\"a\"]\n";
    let veto_cases = [
        (
            "unguarded plain dashboard inside inner for",
            stack_src(
                "",
                decls,
                r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "a"
        else
          for x in xs key=x
            column navigationKey=`${e.id}` testId="dash"
              text x
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
            ),
        ),
        (
            "guarded plain dashboard inside inner for",
            stack_src(
                "",
                decls,
                r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "a"
        else
          for x in xs key=x
            if e.name == "dashboard"
              column navigationKey=`${e.id}` testId="dash"
                text x
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
            ),
        ),
        (
            "nested stack(nav) loop under else mounting plain dashboard",
            stack_src(
                "",
                "  state roomy = false\n",
                r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "a"
        else
          for x in stack(nav) key=x.id
            if x.name == "dashboard"
              column navigationKey=`${x.id}` testId="dash"
                text "p"
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
            ),
        ),
        (
            // The inner loop reads `e.name == "dashboard"` as a row-independent condition;
            // the outer loop must still read it as a route guard.
            "outer-item guard inside nested stack(nav) loop",
            stack_src(
                "",
                "",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "a"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
        for x in stack(nav) key=x.id
          if e.name == "dashboard"
            column navigationKey=`${x.id}` testId="plain"
              text "p"
"#,
            ),
        ),
    ];
    for (label, source) in veto_cases {
        let r = boot(&source, "/work/hvac");
        assert!(!r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(!r.stack_split_middle(view(&r, "work")), "{label}: work");
    }
    let ok_decls = "  state roomy = true\n  state xs = [\"a\"]\n";
    let valid_cases = [
        (
            "inner for in opposite arm of if roomy",
            stack_src(
                "",
                ok_decls,
                r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "a"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
        else
          for x in xs key=x
            column navigationKey=`${e.id}` testId="plain"
              text x
"#,
            ),
        ),
        (
            "inner for guarded by unrelated route",
            stack_src(
                "    other \"/other\"\n",
                ok_decls,
                r#"        if roomy
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "a"
        else
          for x in xs key=x
            if e.name == "other"
              column navigationKey=`${e.id}` testId="other"
                text x
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
            ),
        ),
    ];
    for (label, source) in valid_cases {
        let r = boot(&source, "/work/hvac");
        assert!(r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(r.stack_split_middle(view(&r, "work")), "{label}: work");
    }
}

#[test]
fn presented_root_and_indented_tab_child_are_rejected() {
    let cases = [
        (
            "root modal",
            stack_src(
                "",
                "",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" navigationPresentation="modal" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
            ),
        ),
        (
            "root popover",
            stack_src(
                "",
                "",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" navigationPresentation="popover" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
            ),
        ),
        (
            "root computed modal",
            stack_src(
                "",
                "  state pres = \"modal\"\n",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" navigationPresentation=pres testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
            ),
        ),
        (
            "root computed empty",
            stack_src(
                "",
                "  state pres = \"\"\n",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" navigationPresentation=pres testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
            ),
        ),
        (
            "presented root in else vetoes work outside if wide",
            stack_src(
                "",
                "  state wide = false\n",
                r#"        if wide
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "a"
        else
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" navigationPresentation="fullscreen" testId="dash"
              text "f"
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
            ),
        ),
        (
            "presented middle does not pair",
            stack_src(
                "",
                "",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" navigationPresentation="modal" testId="work"
            text e.params.area
"#,
            ),
        ),
    ];
    for (label, source) in cases {
        let r = boot(&source, "/work/hvac");
        let (roots, middles) = r.split_middle_sites();
        assert!(roots.is_empty() && middles.is_empty(), "{label}: no pair");
        assert!(!r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(!r.stack_split_middle(view(&r, "work")), "{label}: work");
    }
    // Indented `tab` child under a parentless root must not enter `parents`.
    let tab_child = r#"routes nav
  dashboard "/"
    tab work "/work"
component App
  action setup
    nav = push(replace(nav, "/"), "/work")
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "w"
"#;
    let mut rt = boot(tab_child, "/work");
    rt.act("setup", vec![]).unwrap();
    let (roots, middles) = rt.split_middle_sites();
    assert!(roots.is_empty() && middles.is_empty());
    assert!(!rt.stack_split_triple(view(&rt, "dash")));
    assert!(!rt.stack_split_middle(view(&rt, "work")));
    // Literal empty `navigationPresentation=""` on root stays admitted.
    let ok = boot(
        &stack_src(
            "",
            "",
            r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" navigationPresentation="" testId="dash"
            text "d"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#,
        ),
        "/work/hvac",
    );
    assert!(ok.stack_split_triple(view(&ok, "dash")));
    assert!(ok.stack_split_middle(view(&ok, "work")));
}

#[test]
fn linked_tabpanel_enclosing_stack_does_not_qualify_for_triple() {
    let linked_panel = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main navigationKey=`${top(nav).id}` navigationBack="back"
      column role="tabpanel" id="panel-main"
        for e in stack(nav) key=e.id
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "d"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
      row role="tablist"
        button role="tab" aria-controls="panel-main" aria-selected=true
          text "Main"
"#;
    let computed_panel = linked_panel
        .replace("component App\n", "component App\n  state tabbed = true\n")
        .replace(
            "role=\"tabpanel\"",
            "role=(tabbed ? \"tabpanel\" : \"region\")",
        );
    let if_in_panel = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state show = true
  view
    main navigationKey=`${top(nav).id}` navigationBack="back"
      column role="tabpanel" id="panel-main"
        if show
          for e in stack(nav) key=e.id
            if e.name == "dashboard"
              column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
                text "d"
            else if e.name == "work"
              column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                text e.params.area
      row role="tablist"
        button role="tab" aria-controls="panel-main" aria-selected=true
          text "Main"
"#;
    let wrapped_panel = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main
      column role="tabpanel"
        column
          for e in stack(nav) key=e.id
            if e.name == "dashboard"
              column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
                text "d"
            else if e.name == "work"
              column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                text e.params.area
"#;
    let inner_panel = stack_src(
        "",
        "",
        r#"        column role="tabpanel"
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "d"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#,
    );
    for (label, src) in [
        ("linked tabpanel", linked_panel),
        ("computed panel role", &computed_panel),
        ("branch inside linked tabpanel", if_in_panel),
        ("wrapped stack inside tabpanel", wrapped_panel),
        ("tabpanel inside stack loop", &inner_panel),
    ] {
        let r = boot(src, "/work/hvac");
        assert!(!r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(!r.stack_split_middle(view(&r, "work")), "{label}: work");
    }
    let region_ctrl = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main
      column role="tabpanel"
        text "sibling"
      column role="region"
        for e in stack(nav) key=e.id
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "d"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#;
    let rc = boot(region_ctrl, "/work/hvac");
    assert!(rc.stack_split_triple(view(&rc, "dash")));
    assert!(rc.stack_split_middle(view(&rc, "work")));
}
