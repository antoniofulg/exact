//! LLP 1123 D15: a Mac split item's controls are read on the element that projects the item, the
//! root tablist, a route or a route's own `aside`, and its accessories' on the element shown.

/// A root with tabs whose one route has an inspector `aside`: `tablist`, `route` and `aside` are
/// each element's further attributes, and `other` an element's in the route's content.
fn app(tablist: &str, route: &str, aside: &str, other: &str) -> String {
    format!(
        "routes nav\n  tab home \"/\"\ncomponent App\n  action pick(name: string)\n    nav = select(nav, name)\n  view\n    main navigationKey=`${{top(nav).id}}` navigationBack=\"back\" display=\"flex\" flex-direction=\"column\"\n      column flex=1\n        for t in nav.tabs key=t.name\n          column role=\"tabpanel\" id=`panel-${{t.name}}`\n            for e in t.stack key=e.id\n              row navigationKey=`${{e.id}}` {route}\n                column flex=1 {other}\n                  text \"Home\"\n                aside width=200 {aside}\n                  text \"Inspector\"\n      row role=\"tablist\" {tablist}\n        button role=\"tab\" aria-controls=\"panel-home\" aria-selected=true press=pick(\"home\")\n          text \"Home\"\n      column id=\"tools\" navigationAccessoryContentInsets=\"false\" navigationAccessoryScrollEdgeEffect=\"soft\"\n        text \"Tools\"\n"
    )
}

#[test]
fn split_item_controls_are_read_where_an_item_is_projected() {
    for (tablist, route, aside) in [
        ("navigationSplitItemFullHeight=\"false\" navigationSplitItemBottomAccessory=\"tools\"", "", ""),
        ("", "navigationSplitItemAdjustsForOverlays=\"true\" navigationSplitItemTopAccessory=\"tools\"", ""),
        ("", "", "navigationSplitItemFullHeight=\"true\" navigationSplitItemTopAccessory=\"tools\""),
    ] {
        let source = app(tablist, route, aside, "");
        contract::compile(&source).unwrap_or_else(|e| panic!("{tablist:?} {route:?} {aside:?}: {e}"));
    }
    for (tablist, route, aside, other, says) in [
        ("navigationSplitItemAdjustsForOverlays=\"true\"", "", "", "", "`navigationSplitItemAdjustsForOverlays` is read only on a route"),
        ("", "navigationSplitItemFullHeight=\"true\"", "", "", "`navigationSplitItemFullHeight` is read only on the navigation root's tablist"),
        ("", "", "", "navigationSplitItemTopAccessory=\"tools\"", "`navigationSplitItemTopAccessory` is read only on a route, the navigation root's tablist or a route's own `aside`"),
        ("navigationSplitItemFullHeight=\"no\"", "", "", "", "`navigationSplitItemFullHeight` takes"),
        ("", "navigationSplitItemBottomAccessory=\"\"", "", "", "takes the `id` of the element"),
        ("", "", "", "navigationAccessoryScrollEdgeEffect=\"blurred\"", "`navigationAccessoryScrollEdgeEffect` takes"),
    ] {
        let error = contract::compile(&app(tablist, route, aside, other)).unwrap_err().to_string();
        assert!(error.contains(says), "{tablist:?} {route:?} {aside:?} {other:?}: {error}");
    }
}

#[test]
fn ios_split_and_sidebar_controls_validate_placement_and_values() {
    for (tablist, route) in [
        (
            "navigationSidebarHidden=\"true\" navigationSidebarPlacement=\"sidebar\" navigationSidebarLayout=\"tile\"",
            "",
        ),
        (
            "navigationSidebarHidden=\"false\" navigationSidebarPlacement=\"tab-bar\" navigationSidebarLayout=\"overlap\"",
            "",
        ),
        (
            "navigationSidebarPlacement=\"automatic\" navigationSidebarLayout=\"automatic\"",
            "navigationPrimaryColumnWidth=\"320px\" navigationSupplementaryColumnWidth=\"25%\" navigationInspectorWidth=\"auto\"",
        ),
        (
            "",
            "navigationPrimaryColumnWidth=\"280\" navigationPrimaryColumnMinWidth=\"200px\" navigationPrimaryColumnMaxWidth=\"400\" navigationSupplementaryColumnMinWidth=\"auto\" navigationSupplementaryColumnMaxWidth=\"360px\" navigationInspectorMinWidth=\"260\" navigationInspectorMaxWidth=\"420px\"",
        ),
        (
            "",
            "navigationSplitDisplayMode=\"one-beside-secondary\" navigationSplitBehavior=\"tile\"",
        ),
        (
            "",
            "navigationSplitDisplayMode=\"two-displace-secondary\" navigationSplitBehavior=\"displace\"",
        ),
    ] {
        let source = app(tablist, route, "", "");
        contract::compile(&source).unwrap_or_else(|e| panic!("{tablist:?} {route:?}: {e}"));
    }

    for (tablist, route, other, says) in [
        (
            "navigationPrimaryColumnWidth=\"300\"",
            "",
            "",
            "`navigationPrimaryColumnWidth` is read only on a route",
        ),
        (
            "",
            "",
            "navigationSplitDisplayMode=\"tile\"",
            "`navigationSplitDisplayMode` is read only on a route",
        ),
        (
            "",
            "navigationSidebarHidden=\"true\"",
            "",
            "`navigationSidebarHidden` is read only on the navigation root's tablist",
        ),
        (
            "",
            "",
            "navigationSidebarPlacement=\"sidebar\"",
            "`navigationSidebarPlacement` is read only on the navigation root's tablist",
        ),
        (
            "",
            "navigationPrimaryColumnWidth=\"0\"",
            "",
            "`navigationPrimaryColumnWidth` takes",
        ),
        (
            "",
            "navigationPrimaryColumnWidth=\"120%\"",
            "",
            "`navigationPrimaryColumnWidth` takes",
        ),
        (
            "",
            "navigationPrimaryColumnMinWidth=\"30%\"",
            "",
            "`navigationPrimaryColumnMinWidth` takes",
        ),
        (
            "",
            "navigationInspectorMaxWidth=\"-10px\"",
            "",
            "`navigationInspectorMaxWidth` takes",
        ),
        (
            "",
            "navigationSplitDisplayMode=\"three-columns\"",
            "",
            "`navigationSplitDisplayMode` takes",
        ),
        (
            "",
            "navigationSplitBehavior=\"slide\"",
            "",
            "`navigationSplitBehavior` takes",
        ),
        (
            "navigationSidebarHidden=\"yes\"",
            "",
            "",
            "`navigationSidebarHidden` takes",
        ),
        (
            "navigationSidebarPlacement=\"floating\"",
            "",
            "",
            "`navigationSidebarPlacement` takes",
        ),
        (
            "navigationSidebarLayout=\"stacked\"",
            "",
            "",
            "`navigationSidebarLayout` takes",
        ),
    ] {
        let error = contract::compile(&app(tablist, route, "", other))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(says),
            "{tablist:?} {route:?} {other:?}: {error}"
        );
    }
}

#[test]
fn geometry_feedback_fence_refuses_split_and_sidebar_controls() {
    let shapes = "\
shape Rect
  x: number
  y: number
  width: number
  height: number
shape G
  available: bool
  frame: option<Rect>
";
    let split_fed = format!(
        "{shapes}\
routes nav
  tab home \"/\"
component App
  resource g = exactGeometry(\"hero\") as shape G
  derive wide = match g.frame {{ case some(f) => f.width > 900, case none => false }}
  action pick(name: string)
    nav = select(nav, name)
  view
    main navigationKey=`${{top(nav).id}}` navigationBack=\"back\" display=\"flex\" flex-direction=\"column\"
      column flex=1
        for t in nav.tabs key=t.name
          column role=\"tabpanel\" id=`panel-${{t.name}}`
            for e in t.stack key=e.id
              row navigationKey=`${{e.id}}` navigationPrimaryColumnWidth=(wide ? \"320px\" : \"240px\")
                column id=\"hero\"
                  text \"Home\"
      row role=\"tablist\"
        button role=\"tab\" aria-controls=\"panel-home\" aria-selected=true press=pick(\"home\")
          text \"Home\"
"
    );
    let err = contract::compile(&split_fed).unwrap_err();
    assert_eq!(err.id, "bake-geometry-feedback", "{}", err.message);
    assert!(
        err.message.contains("navigationPrimaryColumnWidth"),
        "expected navigationPrimaryColumnWidth in fence error, got: {}",
        err.message
    );

    let sidebar_fed = format!(
        "{shapes}\
routes nav
  tab home \"/\"
component App
  resource g = exactGeometry(\"hero\") as shape G
  derive wide = match g.frame {{ case some(f) => f.width > 700, case none => false }}
  action pick(name: string)
    nav = select(nav, name)
  view
    main navigationKey=`${{top(nav).id}}` navigationBack=\"back\" display=\"flex\" flex-direction=\"column\"
      column flex=1
        for t in nav.tabs key=t.name
          column role=\"tabpanel\" id=`panel-${{t.name}}`
            for e in t.stack key=e.id
              row navigationKey=`${{e.id}}`
                column id=\"hero\"
                  text \"Home\"
      row role=\"tablist\" navigationSidebarHidden=(wide ? \"false\" : \"true\")
        button role=\"tab\" aria-controls=\"panel-home\" aria-selected=true press=pick(\"home\")
          text \"Home\"
"
    );
    let err = contract::compile(&sidebar_fed).unwrap_err();
    assert_eq!(err.id, "bake-geometry-feedback", "{}", err.message);
    assert!(
        err.message.contains("navigationSidebarHidden"),
        "expected navigationSidebarHidden in fence error, got: {}",
        err.message
    );
}
