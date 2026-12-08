//! Three-column split navigation answers in the runner (LLP 1127 D1, "A third column").

use exact_kernel::{Kernel, ViewId};
use exact_plan::{Opcode, RegionKind, Stdlib, StrId, Value};
use exact_runner::{CollectionFeedback, DataError, DataSource, Event, RowMeasurement, Runner};

struct NoData;
impl DataSource for NoData {
    fn query(&mut self, name: &str, _: &[Value]) -> Result<Value, DataError> {
        panic!("unexpected {name}")
    }
}

fn view(r: &Runner<Box<dyn DataSource>>, test_id: &str) -> ViewId {
    let k = r.kernel();
    k.node_by_key(k.find_by_test_id(test_id)[0]).unwrap().id
}

fn boot(source: &str, url: &str) -> Runner<Box<dyn DataSource>> {
    let plan = contract::bake(contract::compile(source).unwrap(), crate::boxed(NoData)).unwrap();
    Runner::boot(
        plan,
        crate::boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        url,
    )
    .unwrap()
}

fn stack_app(decls: &str, body: &str) -> String {
    format!(
        r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
{decls}  view
    main
      for e in stack(nav) key=e.id
{body}"#
    )
}

fn nav_app(decls: &str, body: &str) -> String {
    format!(
        r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
{decls}  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${{top(nav).id}}` navigationBack="back" navigate=follow
      for e in stack(nav) key=e.id
{body}"#
    )
}

const FIXTURE: &str = r#"routes nav
  dashboard "/"
    work "/work/:area"
      detail "/work/:area/:id"
component App
  action follow(url: string)
    nav = go(nav, url)
  action swap(area: string)
    nav = replace(nav, path("work", area))
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash" position="absolute" inset=0
            list testId="areas"
              link href="/work/hvac" testId="area-hvac"
                text "HVAC"
              link href="/work/plumbing" testId="area-plumbing"
                text "Plumbing"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId=`work-${e.params.area}` position="absolute" inset=0
            button press=swap("plumbing") testId="swap"
              text "Swap"
            list testId=`list-${e.params.area}`
              link href=path("detail", e.params.area, "1") testId=`row-${e.params.area}-1`
                text "One"
        else
          column navigationKey=`${e.id}` testId=`detail-${e.params.area}` position="absolute" inset=0
            text e.params.id
"#;

#[test]
fn three_column_split_answers_for_root_middle_detail_and_replace() {
    let mut r = boot(FIXTURE, "/");
    let root = r.kernel().roots()[0];
    let dash = view(&r, "dash");
    let areas = view(&r, "areas");
    let area_hvac = view(&r, "area-hvac");

    // Depth 1: Dashboard only.
    assert!(r.stack_split_triple(dash));
    assert!(!r.stack_split_middle(dash));
    let d1 = r.stack_split(dash, None).unwrap();
    assert!(d1.asked);
    assert_eq!(d1.placeholder, None);
    assert_eq!(d1.list, Some(areas));
    assert!(!d1.grid);
    assert_eq!(d1.current, None);
    assert_eq!(d1.width, None);
    assert!(d1.rows.is_empty());
    assert!(d1.locations.is_empty());

    // Depth 2: Dashboard > Work List.
    r.dispatch(root, Event::Navigate("/work/hvac".into()))
        .unwrap();
    let work = view(&r, "work-hvac");
    let list_hvac = view(&r, "list-hvac");
    assert!(r.stack_split_triple(dash));
    assert!(!r.stack_split_middle(dash));
    assert!(!r.stack_split_triple(work));
    assert!(r.stack_split_middle(work));
    let d2_dash = r.stack_split(dash, None).unwrap();
    assert_eq!(d2_dash.rows, vec![(work, area_hvac)]);
    assert_eq!(d2_dash.locations, vec![(work, "/work/hvac".into())]);
    let mid = r.stack_split(work, None).unwrap();
    assert!(mid.asked);
    assert_eq!(mid.width, Some(280.0));
    assert_eq!(mid.list, Some(list_hvac));
    assert_eq!(mid.placeholder, None);
    assert!(mid.rows.is_empty());
    assert!(mid.locations.is_empty());

    // Depth 3: Dashboard > Work List > Work Detail.
    r.dispatch(root, Event::Navigate("/work/hvac/1".into()))
        .unwrap();
    let detail = view(&r, "detail-hvac");
    let row_hvac_1 = view(&r, "row-hvac-1");
    assert!(r.stack_split_triple(dash));
    assert!(!r.stack_split_middle(dash));
    assert!(!r.stack_split_triple(work));
    assert!(r.stack_split_middle(work));
    assert!(!r.stack_split_triple(detail));
    assert!(!r.stack_split_middle(detail));
    let d3_dash = r.stack_split(dash, None).unwrap();
    assert_eq!(d3_dash.rows, vec![(work, area_hvac)]);
    assert_eq!(
        d3_dash.locations,
        vec![(work, "/work/hvac".into()), (detail, "/work/hvac/1".into()),]
    );
    let mid_d3 = r.stack_split(work, None).unwrap();
    assert!(mid_d3.asked);
    assert_eq!(mid_d3.width, Some(280.0));
    assert_eq!(mid_d3.list, Some(list_hvac));
    assert_eq!(mid_d3.rows, vec![(detail, row_hvac_1)]);
    assert_eq!(mid_d3.locations, vec![(detail, "/work/hvac/1".into())]);
    assert_eq!(r.stack_split(detail, None), None);

    // Replace Work List in place at position 1.
    r.dispatch(root, Event::Navigate("/work/hvac".into()))
        .unwrap();
    r.dispatch(view(&r, "swap"), Event::Press).unwrap();
    let plumbing = view(&r, "work-plumbing");
    assert!(r.stack_split_triple(dash));
    assert!(!r.stack_split_middle(dash));
    assert!(r.stack_split_middle(plumbing));
    let swapped = r.stack_split(plumbing, None).unwrap();
    assert!(swapped.asked);
    assert_eq!(swapped.width, Some(280.0));
    assert_eq!(swapped.list, Some(view(&r, "list-plumbing")));
}

#[test]
fn non_recognized_forms_answer_false() {
    let cases: &[(&str, String, &str, &str)] = &[
        (
            "shared route element with computed ask",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
      detail "/work/:area/:id"
component App
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      for e in stack(nav) key=e.id
        column navigationKey=`${e.id}` navigationSplit=(e.name == "dashboard" ? "split" : (e.name == "work" ? "280" : "none")) testId=e.name
          text e.name
"#
            .into(),
            "dashboard",
            "work",
        ),
        (
            "middle under else",
            nav_app(
                "",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#,
            ),
            "dash",
            "work",
        ),
        (
            "guard is not a string constant",
            nav_app(
                "  state middleName = \"work\"\n",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == middleName
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#,
            ),
            "dash",
            "work",
        ),
        (
            "match stack(nav).at(1)",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
      match stack(nav).at(1)
        case some(m)
          column navigationKey=`${m.id}` navigationSplit="280" testId="work"
            text "work"
        case none
          column
            text "none"
"#
            .into(),
            "dash",
            "work",
        ),
        (
            "work not declared under dashboard (sibling)",
            r#"routes nav
  dashboard "/"
  work "/work/:area"
component App
  action follow(url: string)
    nav = push(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#
            .into(),
            "dash",
            "work",
        ),
        (
            "work not declared directly under dashboard (grandchild)",
            r#"routes nav
  dashboard "/"
    area "/work"
      work "/work/:area"
component App
  action follow(url: string)
    nav = push(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#
            .into(),
            "dash",
            "work",
        ),
        (
            "root in a tab",
            r#"routes nav
  tab dashboard "/"
    work "/work/:area"
component App
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#
            .into(),
            "dash",
            "work",
        ),
        (
            "root with computed ask",
            nav_app(
                "  state rootSplit = \"split\"\n",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit=rootSplit testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#,
            ),
            "dash",
            "work",
        ),
        (
            "root asking only via placeholder box",
            nav_app(
                "",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` testId="dash"
            column navigationSplit="placeholder"
              text "empty"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#,
            ),
            "dash",
            "work",
        ),
        (
            "middle binding literal navigationPresentation",
            nav_app(
                "",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" navigationPresentation="modal" testId="work"
            text "work"
"#,
            ),
            "dash",
            "work",
        ),
        (
            "middle binding computed navigationPresentation",
            nav_app(
                "  state pres = \"\"\n",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" navigationPresentation=pres testId="work"
            text "work"
"#,
            ),
            "dash",
            "work",
        ),
        (
            "middle saying none",
            nav_app(
                "",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="none" testId="work"
            text "work"
"#,
            ),
            "dash",
            "work",
        ),
        (
            "non-router for over ordinary records whose field 1 matches route names",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
shape Item
  id: string
  kind: string
component App
  state items: Item[] = [Item(id="0", kind="dashboard"), Item(id="1", kind="work")]
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      for e in items key=e.id
        if e.kind == "dashboard"
          column navigationKey=e.id navigationSplit="split" testId="dash"
            text "dash"
        else if e.kind == "work"
          column navigationKey=e.id navigationSplit="280" testId="work"
            text "work"
"#
            .into(),
            "dash",
            "work",
        ),
        (
            "root and middle in separate for regions",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
      for e in stack(nav) key=e.id
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#
            .into(),
            "dash",
            "work",
        ),
    ];

    for (label, source, dash_id, work_id) in cases {
        let mut r = boot(source, "/");
        let root = r.kernel().roots()[0];
        let dash = view(&r, dash_id);
        assert!(
            !r.stack_split_triple(dash),
            "{label}: stack_split_triple should be false at depth 1"
        );
        r.dispatch(root, Event::Navigate("/work/hvac".into()))
            .unwrap();
        let dash = view(&r, dash_id);
        let work = view(&r, work_id);
        assert!(
            !r.stack_split_triple(dash),
            "{label}: stack_split_triple should be false at depth 2"
        );
        assert!(
            !r.stack_split_middle(work),
            "{label}: stack_split_middle should be false at depth 2"
        );
    }
}

#[test]
fn middle_pushed_at_position_two_is_not_middle() {
    let source = r#"routes nav
  dashboard "/"
    other "/other"
    work "/work/:area"
component App
  action pushUrl(url: string)
    nav = push(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=pushUrl
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "other"
          column navigationKey=`${e.id}` testId="other"
            text "other"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId=`work-${e.params.area}`
            text e.params.area
"#;
    // [dashboard, other, work-hvac]: work is at position 2.
    let mut r = boot(source, "/");
    let root = r.kernel().roots()[0];
    let dash = view(&r, "dash");
    r.dispatch(root, Event::Navigate("/other".into())).unwrap();
    r.dispatch(root, Event::Navigate("/work/hvac".into()))
        .unwrap();
    let other = view(&r, "other");
    let work = view(&r, "work-hvac");
    assert!(r.stack_split_triple(dash));
    assert!(!r.stack_split_middle(other));
    assert!(!r.stack_split_middle(work));

    // [dashboard, work-hvac, work-plumbing]: position 1 is middle, position 2 is not.
    let mut r2 = boot(source, "/");
    let root2 = r2.kernel().roots()[0];
    let dash2 = view(&r2, "dash");
    r2.dispatch(root2, Event::Navigate("/work/hvac".into()))
        .unwrap();
    r2.dispatch(root2, Event::Navigate("/work/plumbing".into()))
        .unwrap();
    let work1 = view(&r2, "work-hvac");
    let work2 = view(&r2, "work-plumbing");
    assert!(r2.stack_split_triple(dash2));
    assert!(r2.stack_split_middle(work1));
    assert!(!r2.stack_split_middle(work2));

    // [other, work-hvac] where work's declared parent is dashboard, not other.
    let sibling_root = r#"routes nav
  dashboard "/"
    work "/work/:area"
  other "/other"
component App
  action openUrl(url: string)
    nav = open(nav, url)
  action pushWork
    nav = push(nav, "/work/hvac")
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=openUrl
      for e in stack(nav) key=e.id
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
        else if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "other"
          column navigationKey=`${e.id}` navigationSplit="split" testId="other"
            button press=pushWork testId="push-work"
              text "Push"
"#;
    let mut r3 = boot(sibling_root, "/other");
    let root3 = r3.kernel().roots()[0];
    r3.dispatch(view(&r3, "push-work"), Event::Press).unwrap();
    assert!(!r3.stack_split_triple(view(&r3, "other")));
    assert!(!r3.stack_split_middle(view(&r3, "work")));
    // Opening /work/hvac puts dashboard beneath work; branch order (work before dashboard) still matches.
    r3.dispatch(root3, Event::Navigate("/work/hvac".into()))
        .unwrap();
    assert!(r3.stack_split_triple(view(&r3, "dash")));
    assert!(r3.stack_split_middle(view(&r3, "work")));
}

#[test]
fn compiler_guard_sequence_matches_recognized_form() {
    let plan = contract::bake(contract::compile(FIXTURE).unwrap(), crate::boxed(NoData)).unwrap();
    let router = plan.router.expect("fixture declares a router");
    let stack_each = plan.regions.iter().any(|r| {
        if r.kind != RegionKind::Each {
            return false;
        }
        let ops: Vec<_> = exact_runner::vm::instructions(plan.code(r.subject))
            .map(|r| r.expect("valid bytecode"))
            .collect();
        matches!(
            ops.as_slice(),
            [i0, i1, i2]
                if i0.op == Opcode::LoadSlot
                    && i0.args[0] == router.0 as u64
                    && i1.op == Opcode::Call
                    && i1.args[0] == Stdlib::Stack as u64
                    && i2.op == Opcode::Return
        )
    });
    assert!(
        stack_each,
        "compiler emitted an unexpected subject bytecode sequence for `for e in stack(nav)`"
    );
    let mut matched = Vec::new();
    for region in &plan.regions {
        if region.kind != RegionKind::When {
            continue;
        }
        let ops: Vec<_> = exact_runner::vm::instructions(plan.code(region.subject))
            .map(|r| r.expect("valid bytecode"))
            .collect();
        if let [i0, i1, i2, i3, i4] = ops.as_slice() {
            if i0.op == Opcode::LoadItem
                && i1.op == Opcode::Field
                && i1.args[0] == 1
                && i2.op == Opcode::Str
                && i3.op == Opcode::Eq
                && i4.op == Opcode::Return
            {
                matched.push((i0.args[0], plan.str(StrId(i2.args[0] as u32)).to_owned()));
            }
        }
    }
    assert_eq!(
        matched,
        vec![
            (0, "notfound".to_owned()),
            (1, "dashboard".to_owned()),
            (2, "work".to_owned()),
        ],
        "compiler emitted an unexpected guard bytecode sequence for `if e.name == \"<route>\"`"
    );

    // Numeric width literals lower to the same recognized string form.
    let numeric = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit=300 testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit=280 testId="work"
            text "work"
"#;
    let mut r = boot(numeric, "/");
    let root = r.kernel().roots()[0];
    let dash = view(&r, "dash");
    assert!(r.stack_split_triple(dash));
    r.dispatch(root, Event::Navigate("/work/hvac".into()))
        .unwrap();
    assert!(r.stack_split_middle(view(&r, "work")));
}

#[test]
fn mounted_root_pairing_and_declared_edge_cases() {
    // Mixing an asking and a non-asking Dashboard site in the same `for` container answers
    // false in both states so a mounted middle never pairs with a non-asking root.
    let conditional_root = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state ask = false
  action follow(url: string)
    nav = go(nav, url)
  action toggle
    ask = !ask
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      button press=toggle testId="toggle"
        text "toggle"
      for e in stack(nav) key=e.id
        if ask
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
        else
          if e.name == "dashboard"
            column navigationKey=`${e.id}` testId="dash-plain"
              text "plain"
        if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#;
    let mut r = boot(conditional_root, "/");
    let root = r.kernel().roots()[0];
    r.dispatch(root, Event::Navigate("/work/hvac".into()))
        .unwrap();
    assert!(!r.stack_split_triple(view(&r, "dash-plain")));
    assert!(!r.stack_split_middle(view(&r, "work")));
    r.dispatch(view(&r, "toggle"), Event::Press).unwrap();
    assert!(!r.stack_split_triple(view(&r, "dash-ask")));
    assert!(!r.stack_split_middle(view(&r, "work")));

    // Outer guards (shared or separate), shared layout containers, and intervening
    // `else if` branches all qualify once mounted.
    for (label, decls, body) in [
        (
            "outer if shown wrapping both guards",
            "  state shown = true\n",
            r#"        if shown
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "dash"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text "work"
"#,
        ),
        (
            "separate if shown wrapping each guard",
            "  state shown = true\n",
            r#"        if shown
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "dash"
        if shown
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text "work"
"#,
        ),
        (
            "outer if shown and shared column in plain main",
            "  state shown = true\n",
            r#"        if shown
          column
            if e.name == "dashboard"
              column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
                text "dash"
            else if e.name == "work"
              column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                text "work"
"#,
        ),
        (
            "nested shared columns across if shown",
            "  state shown = true\n",
            r#"        column
          if shown
            column
              if e.name == "dashboard"
                column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
                  text "dash"
              else if e.name == "work"
                column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                  text "work"
"#,
        ),
        (
            "else-if after runtime condition",
            "  state skip = false\n",
            r#"        if skip
          column navigationKey=`${e.id}` testId="skip"
            text "skip"
        else if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#,
        ),
        (
            "intervening compound else-if reading item",
            "",
            r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "other" || e.params.area == "closed"
          column navigationKey=`${e.id}` testId="other"
            text "other"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#,
        ),
    ] {
        let r = boot(&stack_app(decls, body), "/work/hvac");
        assert!(r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(r.stack_split_middle(view(&r, "work")), "{label}: work");
    }

    // Dead shadowed `else if`, nested `if` inside arm 0, and loops mixing asking and
    // non-asking Dashboard sites all answer false.
    for (label, source) in [
        (
            "shadowed duplicate route guard",
            stack_app(
                "",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` testId="dash"
            text "plain"
        else if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash-dead"
            text "dead"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#,
            ),
        ),
        (
            "middle guard nested inside root arm 0",
            stack_app(
                "",
                r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work-dead"
              text "dead"
        else if e.name == "work"
          column navigationKey=`${e.id}` testId="work"
            text "work"
"#,
            ),
        ),
        (
            "row-dependent outer guard over item field",
            stack_app(
                "",
                r#"        if e.id > 0
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text "work"
        else
          if e.name == "dashboard"
            column navigationKey=`${e.id}` testId="dash"
              text "plain"
"#,
            ),
        ),
        (
            "row-dependent outer guard over row index",
            r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    main
      for e, i in stack(nav) key=e.id
        if i > 0
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash-ask"
              text "ask"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text "work"
        else
          if e.name == "dashboard"
            column navigationKey=`${e.id}` testId="dash"
              text "plain"
"#
            .to_owned(),
        ),
    ] {
        let r = boot(&source, "/work/hvac");
        assert!(!r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(!r.stack_split_middle(view(&r, "work")), "{label}: work");
    }

    // Unrelated `tab other` does not veto a parentless, non-tab Dashboard root.
    let unrelated_tab = r#"routes nav
  tab other "/other"
  dashboard "/"
    work "/work/:area"
component App
  action toDash
    nav = replace(nav, "/")
  action toWork
    nav = push(nav, "/work/hvac")
  view
    main navigationKey=`${top(nav).id}` navigationBack="back"
      for e in stack(nav) key=e.id
        if e.name == "other"
          column navigationKey=`${e.id}` testId="other"
            button press=toDash testId="to-dash"
              text "dash"
        else if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            button press=toWork testId="to-work"
              text "work"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#;
    let mut r2 = boot(unrelated_tab, "/other");
    r2.dispatch(view(&r2, "to-dash"), Event::Press).unwrap();
    let dash2 = view(&r2, "dash");
    assert!(r2.stack_split_triple(dash2));
    r2.dispatch(view(&r2, "to-work"), Event::Press).unwrap();
    assert!(r2.stack_split_triple(dash2));
    assert!(r2.stack_split_middle(view(&r2, "work")));

    // Unpresented root binding `navigationPresentation=""` satisfies the root-site rule.
    let empty_pres_root = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" navigationPresentation="" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text "work"
"#;
    let mut r3 = boot(empty_pres_root, "/");
    let root3 = r3.kernel().roots()[0];
    let dash3 = view(&r3, "dash");
    assert!(r3.stack_split_triple(dash3));
    assert!(r3.stack_split(dash3, None).is_some_and(|s| s.asked));
    r3.dispatch(root3, Event::Navigate("/work/hvac".into()))
        .unwrap();
    assert!(r3.stack_split_triple(dash3));
    assert!(r3.stack_split_middle(view(&r3, "work")));

    // Explicitly declared `notfound` child of Dashboard with a literal split ask.
    let declared_notfound = r#"routes nav
  dashboard "/"
    notfound
component App
  action follow(url: string)
    nav = open(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "notfound"
          column navigationKey=`${e.id}` navigationSplit="280" testId="nf"
            text "missing"
"#;
    let mut r4 = boot(declared_notfound, "/");
    let root4 = r4.kernel().roots()[0];
    let dash4 = view(&r4, "dash");
    assert!(r4.stack_split_triple(dash4));
    r4.dispatch(root4, Event::Navigate("/missing".into()))
        .unwrap();
    assert!(r4.stack_split_triple(dash4));
    assert!(r4.stack_split_middle(view(&r4, "nf")));
}

#[test]
fn mounted_loop_pairing_handles_root_key_static_siblings_and_wrappers() {
    // 1. Dashboard with a non-numeric `navigationKey="dashboard"` while Work uses visit id.
    let named_root_key = r#"routes nav
  dashboard "/"
    work "/work/:area"
      detail "/work/:area/:id"
component App
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=(top(nav).name == "dashboard" ? "dashboard" : `${top(nav).id}`) navigationBack="back" navigate=follow
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey="dashboard" navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
        else
          column navigationKey=`${e.id}` testId="detail"
            text e.params.id
"#;
    let mut r1 = boot(named_root_key, "/");
    let root1 = r1.kernel().roots()[0];
    let dash1 = view(&r1, "dash");
    assert!(r1.stack_split_triple(dash1));
    r1.dispatch(root1, Event::Navigate("/work/hvac".into()))
        .unwrap();
    let work1 = view(&r1, "work");
    assert!(r1.stack_split_triple(dash1));
    assert!(
        r1.stack_split_middle(work1),
        "non-numeric root navigationKey should still pair with mounted Work"
    );

    // 2. A static keyed sibling before the stack `for` must not block loop pairing.
    let static_sibling = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      column navigationKey="help" testId="help"
        text "help"
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#;
    let mut r2 = boot(static_sibling, "/");
    let root2 = r2.kernel().roots()[0];
    r2.dispatch(root2, Event::Navigate("/work/hvac".into()))
        .unwrap();
    let help = view(&r2, "help");
    let dash2 = view(&r2, "dash");
    let work2 = view(&r2, "work");
    assert!(!r2.stack_split_triple(help));
    assert!(!r2.stack_split_middle(help));
    assert!(r2.stack_split_triple(dash2));
    assert!(
        r2.stack_split_middle(work2),
        "static keyed sibling before `for` should not hide mounted Dashboard"
    );

    // 3. A wrapper element inside `for e in stack(nav)` around the route guards (under a plain `main`) still matches.
    let wrapped_guards = r#"routes nav
  dashboard "/"
    work "/work/:area"
      detail "/work/:area/:id"
component App
  action toWork
    nav = go(nav, "/work/hvac")
  action toDetail
    nav = go(nav, "/work/hvac/1")
  view
    main
      for e in stack(nav) key=e.id
        column testId=`wrap-${e.name}`
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              button press=toWork testId="go-work"
                text "work"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              button press=toDetail testId="go-detail"
                text e.params.area
          else
            column navigationKey=`${e.id}` testId="detail"
              text e.params.id
"#;
    let mut r3 = boot(wrapped_guards, "/");
    let dash3 = view(&r3, "dash");
    assert!(
        r3.stack_split_triple(dash3),
        "wrapper element around route guards should still recognize Dashboard"
    );
    r3.dispatch(view(&r3, "go-work"), Event::Press).unwrap();
    let work3 = view(&r3, "work");
    assert!(r3.stack_split_triple(dash3));
    assert!(
        r3.stack_split_middle(work3),
        "wrapper element around route guards should still pair mounted Work"
    );
    r3.dispatch(view(&r3, "go-detail"), Event::Press).unwrap();
    let detail3 = view(&r3, "detail");
    assert!(r3.stack_split_triple(dash3));
    assert!(r3.stack_split_middle(work3));
    assert!(!r3.stack_split_middle(detail3));

    // A wrapper element *inside* the `if` arm (so the route is not top-level in the arm) is false.
    let wrapped_inside_arm = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  action toWork
    nav = go(nav, "/work/hvac")
  view
    main
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              button press=toWork testId="go-work"
                text "dash"
        else if e.name == "work"
          column
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text e.params.area
"#;
    let mut r4 = boot(wrapped_inside_arm, "/");
    r4.dispatch(view(&r4, "go-work"), Event::Press).unwrap();
    assert!(!r4.stack_split_triple(view(&r4, "dash")));
    assert!(!r4.stack_split_middle(view(&r4, "work")));

    // Separate `for` loops and multiple live instances of one shared `for` each pair only
    // within their own loop instance.
    let separate_loops = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state panes = ["ask", "plain"]
  action toWork
    nav = go(nav, "/work/hvac")
  view
    main
      button press=toWork testId="go-work"
        text "work"
      for pane in panes key=pane
        if pane == "ask"
          column
            for e in stack(nav) key=e.id
              if e.name == "dashboard"
                column navigationKey=`${e.id}` navigationSplit="split" testId=`dash-${pane}`
                  text "ask"
              else if e.name == "work"
                column navigationKey=`${e.id}` navigationSplit="280" testId=`work-${pane}`
                  text e.params.area
        else
          column
            for e in stack(nav) key=e.id
              if e.name == "dashboard"
                column navigationKey=`${e.id}` testId=`dash-${pane}`
                  text "plain"
              else if e.name == "work"
                column navigationKey=`${e.id}` navigationSplit="280" testId=`work-${pane}`
                  text e.params.area
"#;
    let mut r5 = boot(separate_loops, "/");
    r5.dispatch(view(&r5, "go-work"), Event::Press).unwrap();
    assert!(r5.stack_split_triple(view(&r5, "dash-ask")));
    assert!(!r5.stack_split_triple(view(&r5, "dash-plain")));
    assert!(r5.stack_split_middle(view(&r5, "work-ask")));
    assert!(!r5.stack_split_middle(view(&r5, "work-plain")));

    // Mixing asking and non-asking Dashboard sites inside one shared `for` answers false
    // across all panes so a mounted middle never pairs with a non-asking root.
    let asymmetric_loop = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state panes = ["ask", "plain"]
  view
    main
      for pane in panes key=pane
        column
          for e in stack(nav) key=e.id
            if pane == "ask"
              if e.name == "dashboard"
                column navigationKey=`${e.id}` navigationSplit="split" testId=`dash-${pane}`
                  text "ask"
            else
              if e.name == "dashboard"
                column navigationKey=`${e.id}` testId=`dash-${pane}`
                  text "plain"
            if e.name == "work"
              column navigationKey=`${e.id}` navigationSplit="280" testId=`work-${pane}`
                text e.params.area
"#;
    let r5c = boot(asymmetric_loop, "/work/hvac");
    assert!(!r5c.stack_split_triple(view(&r5c, "dash-ask")));
    assert!(!r5c.stack_split_triple(view(&r5c, "dash-plain")));
    assert!(!r5c.stack_split_middle(view(&r5c, "work-ask")));
    assert!(!r5c.stack_split_middle(view(&r5c, "work-plain")));

    // Combined: static keyed sibling + wrapper around guards + non-numeric Dashboard key,
    // and a position-2 Work route forging row 1's visit id still answers false.
    let combined = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state midKey = ""
  action pushHvac
    nav = push(nav, "/work/hvac")
  action snapMid
    midKey = `${top(nav).id}`
  action pushPlumbing
    nav = push(nav, "/work/plumbing")
  view
    main
      column navigationKey="help" testId="help"
        text "help"
      button press=pushHvac testId="push-hvac"
        text "hvac"
      button press=snapMid testId="snap-mid"
        text "snap"
      button press=pushPlumbing testId="push-plumbing"
        text "plumbing"
      for e in stack(nav) key=e.id
        column testId=`wrap-${e.name}`
          if e.name == "dashboard"
            column navigationKey="dashboard" navigationSplit="split" testId="dash"
              text "dash"
          else if e.name == "work"
            column navigationKey=midKey navigationSplit="280" testId=`work-${e.params.area}`
              text e.params.area
"#;
    let mut r6 = boot(combined, "/");
    r6.dispatch(view(&r6, "push-hvac"), Event::Press).unwrap();
    r6.dispatch(view(&r6, "snap-mid"), Event::Press).unwrap();
    r6.dispatch(view(&r6, "push-plumbing"), Event::Press)
        .unwrap();
    assert!(r6.stack_split_triple(view(&r6, "dash")));
    assert!(r6.stack_split_middle(view(&r6, "work-hvac")));
    assert!(!r6.stack_split_middle(view(&r6, "work-plumbing")));

    // 4. Switching a stack list's `virtualized` between false and true keeps both answers identical,
    // including depth 3 and rejecting a position-2 Work route forging row 1's visit id.
    for virtualized in [false, true] {
        let source = format!(
            r#"routes nav
  dashboard "/"
    work "/work/:area"
      detail "/work/:area/:id"
component App
  state forged = ""
  action toDetail
    nav = go(nav, "/work/hvac/1")
  action pushForged
    forged = `${{top(nav).id}}`
    nav = push(nav, "/work/plumbing")
  view
    list virtualized={virtualized} width=400 height=400
      for e in stack(nav) key=e.id
        column testId=`wrap-${{e.name}}`
          if e.name == "dashboard"
            column navigationKey=`${{e.id}}` navigationSplit="split" testId="dash"
              text "dash"
          else if e.name == "work"
            column navigationKey=(forged == "" ? `${{e.id}}` : forged) navigationSplit="280" testId=`work-${{e.params.area}}`
              button press=toDetail testId="go-detail"
                text e.params.area
              button press=pushForged testId="push-forged"
                text "forge"
          else
            column navigationKey=`${{e.id}}` testId="detail"
              text e.params.id
"#
        );
        let mut r = boot(&source, "/work/hvac");
        let dash = view(&r, "dash");
        let work = view(&r, "work-hvac");
        assert!(
            r.stack_split_triple(dash),
            "virtualized={virtualized}: Dashboard should qualify"
        );
        assert!(
            r.stack_split_middle(work),
            "virtualized={virtualized}: Work at /work/hvac should qualify"
        );
        r.dispatch(view(&r, "go-detail"), Event::Press).unwrap();
        assert!(r.stack_split_triple(dash));
        assert!(r.stack_split_middle(work));
        assert!(!r.stack_split_middle(view(&r, "detail")));

        let mut r_forged = boot(&source, "/work/hvac");
        r_forged
            .dispatch(view(&r_forged, "push-forged"), Event::Press)
            .unwrap();
        assert!(r_forged.stack_split_triple(view(&r_forged, "dash")));
        assert!(r_forged.stack_split_middle(view(&r_forged, "work-hvac")));
        assert!(!r_forged.stack_split_middle(view(&r_forged, "work-plumbing")));
    }
}

#[test]
fn scrolled_unmounted_root_keeps_middle_true() {
    // Virtualized list scrolling Dashboard out of the window leaves Work mounted at
    // position 1 with Dashboard at position 0, so `stack_split_middle` stays true.
    let tall_virtual = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  view
    list virtualized=true width=400 height=100 estimated-item-height=5000
      for e in stack(nav) key=e.id
        column testId=`wrap-${e.name}` height=5000
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash" height=5000
              text "dash"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work" height=5000
              text e.params.area
"#;
    let mut rv = boot(tall_virtual, "/work/hvac");
    let send = |r: &mut Runner<Box<dyn DataSource>>, offset: f64| {
        let c = &r.collections()[0];
        let fb = CollectionFeedback {
            view: c.view,
            revision: c.revision,
            scroll_sequence: c.scroll_sequence + 1,
            offset,
            port_cross: 400.0,
            port_main: 100.0,
            cross: 400.0,
            padding: [0.0; 2],
            measurements: c
                .rows
                .iter()
                .map(|row| RowMeasurement {
                    view: row.view,
                    epoch: row.epoch,
                    size: 5000.0,
                })
                .collect(),
            focus_view: None,
            interaction_view: None,
        };
        let res = r.collection_feedback(fb).unwrap();
        assert!(res.error.is_none(), "{:?}", res.error);
    };
    // At offset 4950 the 100 px port straddles row 0 ([0, 5000]) and row 1 ([5000, 10000]).
    send(&mut rv, 4950.0);
    assert!(rv.stack_split_triple(view(&rv, "dash")));
    assert!(rv.stack_split_middle(view(&rv, "work")));
    // Scrolling to 8000 unmounts Dashboard while Work stays mounted at position 1.
    send(&mut rv, 8000.0);
    assert!(
        rv.kernel().find_by_test_id("dash").is_empty(),
        "Dashboard row 0 should be unmounted at offset 8000"
    );
    let work = view(&rv, "work");
    assert!(
        rv.stack_split_middle(work),
        "stack_split_middle must stay true while Work remains at position 1"
    );
    // Scrolling back into range remounts Dashboard with both queries still true.
    send(&mut rv, 4950.0);
    assert!(rv.stack_split_triple(view(&rv, "dash")));
    assert!(rv.stack_split_middle(view(&rv, "work")));
}

#[test]
fn read_only_middle_query_does_not_inflate_rows_scanned() {
    // Read-only `stack_split_middle` must not pollute `lookup_rows` / `last_instance_work().rows_scanned`.
    let mut baseline = boot(FIXTURE, "/work/hvac");
    let mut queried = boot(FIXTURE, "/work/hvac");
    assert!(queried.stack_split_middle(view(&queried, "work-hvac")));
    baseline.act("swap", vec![Value::str("plumbing")]).unwrap();
    queried.act("swap", vec![Value::str("plumbing")]).unwrap();
    assert_eq!(
        queried.last_instance_work().rows_scanned,
        baseline.last_instance_work().rows_scanned,
        "read-only stack_split_middle must not inflate next commit's rows_scanned"
    );

    // Also verify an unrelated slot update (0 rows scanned) stays 0 after `stack_split_middle`.
    let with_counter = r#"routes nav
  dashboard "/"
    work "/work/:area"
component App
  state count = 0
  action bump
    count = count + 1
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow
      text `${count}`
      for e in stack(nav) key=e.id
        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else if e.name == "work"
          column navigationKey=`${e.id}` navigationSplit="280" testId="work"
            text e.params.area
"#;
    let mut c_base = boot(with_counter, "/work/hvac");
    let mut c_query = boot(with_counter, "/work/hvac");
    assert!(c_query.stack_split_middle(view(&c_query, "work")));
    c_base.act("bump", vec![]).unwrap();
    c_query.act("bump", vec![]).unwrap();
    assert_eq!(c_base.last_instance_work().rows_scanned, 0);
    assert_eq!(c_query.last_instance_work().rows_scanned, 0);
}

#[test]
fn keyed_wrappers_answer_false_and_layout_columns_pair() {
    // Keyed wrappers around the route guards answer false for both queries.
    for (label, decls, body) in [
        (
            "modal element inside else wrapping middle guard",
            "",
            r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else
          column navigationKey=`${e.id}` navigationPresentation="modal"
            if e.name == "work"
              column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                text "work"
"#,
        ),
        (
            "keyed modal wrapper inside for around both guards",
            "",
            r#"        column navigationKey=`${e.id}` navigationPresentation="modal"
          if e.name == "dashboard"
            column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
              text "dash"
          else if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text "work"
"#,
        ),
        (
            "keyed wrapper around if shown and inner column",
            "  state shown = true\n",
            r#"        column navigationKey=`${e.id}` navigationPresentation="modal"
          if shown
            column
              if e.name == "dashboard"
                column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
                  text "dash"
              else if e.name == "work"
                column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                  text "work"
"#,
        ),
    ] {
        let r = boot(&stack_app(decls, body), "/work/hvac");
        assert!(!r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(!r.stack_split_middle(view(&r, "work")), "{label}: work");
    }

    // Layout-only columns around the Work guard still pair by loop and declared root route.
    for (label, body) in [
        (
            "plain element inside else wrapping middle guard",
            r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        else
          column
            if e.name == "work"
              column navigationKey=`${e.id}` navigationSplit="280" testId="work"
                text "work"
"#,
        ),
        (
            "layout-only column around work guard under for",
            r#"        if e.name == "dashboard"
          column navigationKey=`${e.id}` navigationSplit="split" testId="dash"
            text "dash"
        column
          if e.name == "work"
            column navigationKey=`${e.id}` navigationSplit="280" testId="work"
              text "work"
"#,
        ),
    ] {
        let r = boot(&stack_app("", body), "/work/hvac");
        assert!(r.stack_split_triple(view(&r, "dash")), "{label}: dash");
        assert!(r.stack_split_middle(view(&r, "work")), "{label}: work");
    }
}
