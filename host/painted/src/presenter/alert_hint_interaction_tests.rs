//! `popover="hint"` beside an open shell surface: a tooltip declared inside
//! a shell menu, keys and text input for a control inside a hint, Escape
//! from a surface's own window, agent taps through a modal dialog or on a
//! covered node, wheel input, a `toggle=` menu over a manual select, and the
//! desktop accessibility tree beside a manual select (LLP 1021 D2).
use super::hint_surface_tests::SELECT_IN_HINT_APP;
use super::hint_tests::{act, boot, boot_windowed, click, count, id, tap};
use super::*;
use exact_runner::Value;

fn picked(p: &Presenter<()>) -> Option<&Value> {
    p.host.runner().slot("picked")
}

const MENU_TIP_APP: &str = r#"component App
  state rowHits = 0
  state hit = ""
  action noop
    rowHits = rowHits + 1
  action showRowTip
    showPopover("row-tip", source="row-one")
  action showTip
    showPopover("tip", source="open")
  action probe(x: number, y: number)
    hit = match elementFromPoint(x, y) { case some(id) => id, case none => "none" }
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" popovertarget="menu" position="absolute" left=10 top=10 width=100 height=30
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Row one" id="row-one" testId="row-one" press=noop popovertarget="menu" popovertargetaction="hide"
        button "Row two" press=noop popovertarget="menu" popovertargetaction="hide"
        view id="row-tip" testId="row-tip" popover="hint" role="tooltip" width=120 height=30
          text "Row help" testId="row-help"
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=10 top=40 width=220 height=110
        button "Overlay" id="hint-btn" testId="hint-btn" width=220 height=110
"#;

/// A tooltip declared inside an open shell menu shows beside its row: the
/// shell shows the menu's subtree, though the page counts it closed.
#[test]
fn a_tooltip_inside_an_open_shell_menu_shows() {
    for host in ["overlays", "windowed"] {
        let mut p = if host == "overlays" {
            boot(MENU_TIP_APP)
        } else {
            boot_windowed(MENU_TIP_APP)
        };
        let (menu, row_tip) = (id(&p, "menu"), id(&p, "row-tip"));
        tap(&mut p, "open");
        act(&mut p, "showRowTip");
        assert_eq!(p.surface().map(|s| s.node), Some(menu), "{host}");
        assert_eq!(p.alert_roots(), vec![row_tip], "{host}");
        let (x, y, w, h) = p.rect_of(id(&p, "row-help")).expect("tooltip text drawn");
        assert!(w > 0. && h > 0. && x < 280. && y < 210., "{host}: {x},{y}");
        // It closes with the menu that holds it.
        p.key_down("Escape", 10.);
        p.key_down("Escape", 20.);
        p.frame();
        assert!(
            p.surface().is_none() && p.alert_roots().is_empty(),
            "{host}"
        );
    }
}

/// `elementFromPoint()` reads the top layer in the order it paints and is
/// hit: a hint opened over a shell menu is on top of it.
#[test]
fn element_from_point_finds_a_hint_over_a_shell_menu() {
    let mut p = boot(MENU_TIP_APP);
    tap(&mut p, "open");
    act(&mut p, "showTip");
    let (mx, my, mw, mh) = p.brush.top_surface.as_ref().expect("shell menu").rect;
    let (hx, hy, hw, hh) = p.rect_of(id(&p, "hint-btn")).expect("hint button");
    let (ox, oy) = (mx + 4., my + 4.);
    assert!(ox > hx && ox < hx + hw && oy > hy && oy < hy + hh && mw > 8. && mh > 8.);
    let mut probe = |x: f32, y: f32| {
        let point = vec![Value::Number(x.into()), Value::Number(y.into())];
        p.host.runner_mut().act("probe", point).unwrap();
        p.host.runner().slot("hit").cloned()
    };
    assert_eq!(probe(ox, oy), Some(Value::str("hint-btn")));
    assert_eq!(probe(300., 300.), Some(Value::str("none")));
}

const KEYS_APP: &str = r#"component App
  state presses = 0
  state itemHits = 0
  state note = ""
  state picked = "a"
  action hit
    presses = presses + 1
  action hitItem
    itemHits = itemHits + 1
  action edit(v: string)
    note = v
  action choose(v: string)
    picked = v
  action showTip
    showPopover("tip")
  action showField
    showPopover("field-tip")
  action showPlain
    showPopover("plain-tip")
  action showManual
    showPopover("msel")
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" popovertarget="menu" position="absolute" left=10 top=10 width=80 height=30
      select id="sel" testId="sel" value=picked change=choose position="absolute" left=10 top=300 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
      select id="msel" testId="msel" popover="manual" value=picked change=choose position="absolute" left=170 top=300 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Item" press=hitItem popovertarget="menu" popovertargetaction="hide"
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=300 top=10 width=160 height=50
        button "Tip button" testId="tip-btn" autofocus=true press=hit height=30
      view id="field-tip" testId="field-tip" popover="hint" role="tooltip" position="fixed" left=300 top=100 width=200 height=50
        input aria-label="Note" testId="note" autofocus=true value=note input=edit width=160 height=30
      view id="plain-tip" testId="plain-tip" popover="hint" role="tooltip" position="fixed" left=300 top=180 width=160 height=40
        text "Plain"
"#;

fn access_id(p: &mut Presenter<()>, name: &str) -> i32 {
    p.reader_access(1., true);
    let nodes = p.access_tree().0;
    nodes.iter().find(|n| n.name == name).expect(name).id
}

/// A control focused in a hint opened above an open menu or select list
/// takes Enter, Space and typing, and is the accessibility focus, rather
/// than the surface's row.
#[test]
fn a_control_in_a_hint_above_a_surface_takes_its_keys() {
    let mut p = boot(KEYS_APP);
    let (menu, tip_btn) = (id(&p, "menu"), id(&p, "tip-btn"));
    tap(&mut p, "open");
    p.key_down("ArrowDown", 10.);
    act(&mut p, "showTip");
    assert_eq!(p.focus, Some(tip_btn));
    p.key_down("Enter", 20.);
    p.key_down(" ", 30.);
    p.run_commands(|| ());
    p.frame();
    assert_eq!((count(&p, "presses"), count(&p, "itemHits")), (2., 0.));
    assert_eq!(p.surface().map(|s| s.node), Some(menu));
    let button = access_id(&mut p, "Tip button");
    assert_eq!(p.access_focus(), Some(button));

    act(&mut p, "showField");
    assert_eq!(p.focus, Some(id(&p, "note")));
    assert!(p.ime_target().is_some());
    p.key_down("x", 40.);
    p.run_commands(|| ());
    p.frame();
    assert_eq!(p.host.runner().slot("note"), Some(&Value::str("x")));
    assert_eq!(p.surface().map(|s| s.node), Some(menu));
    // Escape closes the hint, the newest box, before the menu.
    p.key_down("Escape", 50.);
    p.frame();
    assert!(p.alert_roots().is_empty());
    assert_eq!(p.surface().map(|s| s.node), Some(menu));
    p.key_down("Escape", 60.);
    p.frame();
    assert!(p.surface().is_none());

    // Beside an open select list.
    let sel = id(&p, "sel");
    click(&mut p, "sel", 100.);
    assert_eq!(p.select_surface(), Some(sel));
    act(&mut p, "showTip");
    p.key_down("Enter", 200.);
    p.run_commands(|| ());
    p.frame();
    assert_eq!(count(&p, "presses"), 3.);
    assert_eq!(p.select_surface(), Some(sel));
}

/// A key from a surface's own window that the surface leaves takes the
/// page's path: Enter activates the control focused in a hint above a
/// menu, and Escape beside a manual select closes the newest hint.
#[test]
fn a_key_a_surface_window_leaves_takes_the_pages_path() {
    let mut p = boot_windowed(KEYS_APP);
    let menu = id(&p, "menu");
    tap(&mut p, "open");
    act(&mut p, "showTip");
    let serial = p.surface().unwrap().serial;
    p.surface_tool(serial, top::event::ENTER, (0., 0.), 0, 10.);
    p.run_commands(|| ());
    p.frame();
    assert_eq!((count(&p, "presses"), count(&p, "itemHits")), (1., 0.));
    p.surface_tool(serial, top::event::ESCAPE, (0., 0.), 0, 20.);
    p.frame();
    assert!(p.alert_roots().is_empty());
    assert_eq!(p.surface().map(|s| s.node), Some(menu));
    p.surface_tool(serial, top::event::ESCAPE, (0., 0.), 0, 30.);
    p.frame();
    assert!(p.surface().is_none());

    let msel = id(&p, "msel");
    act(&mut p, "showManual");
    act(&mut p, "showPlain");
    assert_eq!(p.surface().map(|s| s.node), Some(msel));
    assert_eq!(p.alert_roots(), vec![id(&p, "plain-tip")]);
    let serial = p.surface().unwrap().serial;
    p.surface_tool(serial, top::event::ESCAPE, (0., 0.), 0, 40.);
    p.frame();
    assert!(p.alert_roots().is_empty());
    assert_eq!(p.surface().map(|s| s.node), Some(msel));
}

/// The neutral host's painted select list leaves the keys to a control
/// focused in a hint opened above it.
#[test]
fn a_painted_select_list_leaves_keys_to_a_hint_above_it() {
    if !crate::presenter::control::range_tests::in_neutral_child() {
        return;
    }
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(KEYS_APP),
        (),
        (560., 420.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.frame();
    let sel = id(&p, "sel");
    click(&mut p, "sel", 10.);
    assert_eq!(p.menu, Some(sel));
    act(&mut p, "showTip");
    p.key_down("ArrowDown", 100.);
    p.key_down("Enter", 110.);
    p.run_commands(|| ());
    p.frame();
    assert_eq!(count(&p, "presses"), 1.);
    assert_eq!(p.menu, Some(sel));
    assert_eq!(picked(&p), Some(&Value::str("a")));
}

/// The agent's tap reaches what a pointer would: a manual select's row is
/// inert under a modal dialog that does not hold it, and a node the
/// surface covers is refused unless a hint above the surface holds it.
#[test]
fn an_agent_tap_is_refused_where_a_pointer_cannot_reach() {
    let source = r##"component App
  state picked = "a"
  action choose(v: string)
    picked = v
  action openDialog
    showModal("dlg")
  action showOuter
    showPopover("outer")
  action showInner
    showPopover("inner")
  view
    box position="relative" width="100%" height="100%"
      select id="outer" testId="outer" popover="manual" value=picked change=choose position="absolute" left=10 top=300 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b" testId="outer-b"
      dialog id="dlg" testId="dlg" closedby="none" background-color="#ffffff" width=240 height=140
        select id="inner" testId="inner" popover="manual" value=picked change=choose width=140 height=32
          option "Alpha" value="a"
          option "Beta" value="b" testId="inner-b"
"##;
    let mut p = boot(source);
    act(&mut p, "showOuter");
    act(&mut p, "openDialog");
    assert_eq!(p.surface().map(|s| s.node), Some(id(&p, "outer")));
    assert!(p.tap(id(&p, "outer-b")).is_err());
    assert_eq!(picked(&p), Some(&Value::str("a")));
    // One the dialog holds stays live.
    let mut p = boot(source);
    act(&mut p, "openDialog");
    act(&mut p, "showInner");
    assert_eq!(p.surface().map(|s| s.node), Some(id(&p, "inner")));
    tap(&mut p, "inner-b");
    assert_eq!(picked(&p), Some(&Value::str("b")));

    // tip (1) -> its select's list (2) covering tip-btn: the button is covered.
    let mut p = boot(SELECT_IN_HINT_APP);
    let (tip, in_tip, tip_btn) = (id(&p, "tip"), id(&p, "in-tip"), id(&p, "tip-btn"));
    act(&mut p, "showTip");
    click(&mut p, "in-tip", 10.);
    let (sx, sy, sw, sh) = p.brush.top_surface.as_ref().expect("select list").rect;
    let (bx, by, bw, bh) = p.rect_of(tip_btn).unwrap();
    let (cx, cy) = (bx + bw / 2., by + bh / 2.);
    assert!(cx > sx && cx < sx + sw && cy > sy && cy < sy + sh);
    assert!(p.tap(tip_btn).is_err());
    assert_eq!(count(&p, "tipHits"), 0.);
    assert_eq!(p.select_surface(), Some(in_tip));
    assert_eq!(p.alert_roots(), vec![tip]);

    // A shell menu covering the invoker of a hint opened after it.
    let source = r#"component App
  state saveHits = 0
  action hitSave
    saveHits = saveHits + 1
  action showTip
    showPopover("tip", source="save")
  view
    box position="relative" width="100%" height="100%"
      button "Menu" id="menu-btn" testId="menu-btn" popovertarget="menu" position="absolute" left=10 top=10 width=100 height=30
      button "Save" id="save" testId="save" press=hitSave popovertarget="tip" position="absolute" left=10 top=42 width=100 height=40
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Row One" press=hitSave popovertarget="menu" popovertargetaction="hide"
        button "Row Two" press=hitSave popovertarget="menu" popovertargetaction="hide"
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=300 top=10 width=160 height=60
        text "Tip"
"#;
    let mut p = boot(source);
    let (menu, save) = (id(&p, "menu"), id(&p, "save"));
    tap(&mut p, "menu-btn");
    act(&mut p, "showTip");
    let (mx, my, mw, mh) = p.brush.top_surface.as_ref().expect("shell menu").rect;
    let (sx, sy, sw, sh) = p.rect_of(save).unwrap();
    let (cx, cy) = (sx + sw / 2., sy + sh / 2.);
    assert!(cx > mx && cx < mx + mw && cy > my && cy < my + mh);
    assert!(p.tap(save).is_err());
    assert_eq!(count(&p, "saveHits"), 0.);
    assert_eq!(p.surface().map(|s| s.node), Some(menu));
    assert_eq!(p.alert_roots(), vec![id(&p, "tip")]);
}

const MANUAL_SELECT_APP: &str = r#"component App
  state picked = "a"
  state toggles = 0
  state noteText = "hello"
  action choose(v: string)
    picked = v
  action noop
    picked = picked
  action toggled(e: ToggleEvent)
    toggles = toggles + 1
  action showManual
    showPopover("msel")
  action hideManual
    hidePopover("msel")
  action showCard
    showPopover("card")
  action showMenu
    showPopover("tmenu")
  action showScrollTip
    showPopover("scroll-tip")
  action unpop
    asPop = false
  state asPop = true
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" popovertarget="menu" position="absolute" left=10 top=10 width=80 height=30
      button "Hide select" testId="hide" press=hideManual position="absolute" left=100 top=10 width=100 height=30
      select id="msel" testId="msel" popover=(asPop ? some("manual") : none) value=picked change=choose position="absolute" left=10 top=60 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
      box testId="pane" overflow-y="auto" position="absolute" left=300 top=300 width=150 height=80
        box height=400
      column id="card" testId="card" popover="auto" role="dialog" position="fixed" left=300 top=60 width=180 height=60
        button "Card button" height=30
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Item" press=noop popovertarget="menu" popovertargetaction="hide"
      column id="tmenu" testId="tmenu" popover="auto" role="menu" toggle=toggled
        button "Toggle item" press=noop popovertarget="tmenu" popovertargetaction="hide"
      box id="scroll-tip" testId="scroll-tip" popover="hint" role="tooltip" overflow-y="auto" position="fixed" left=300 top=150 width=150 height=80
        box height=400
"#;

/// On a desktop a manual select is part of the page's accessibility tree,
/// at its place in the window, beside the live page and earlier popovers.
#[test]
fn a_desktop_reads_the_live_page_beside_a_manual_select() {
    let mut p = boot(MANUAL_SELECT_APP);
    act(&mut p, "showCard");
    act(&mut p, "showManual");
    assert_eq!(p.surface().map(|s| s.node), Some(id(&p, "msel")));
    assert_eq!(p.alert_roots(), vec![id(&p, "card")]);
    p.reader_access(1., true);
    let (nodes, host, _) = p.access_tree();
    assert_eq!(host, 0);
    assert_eq!(p.access_origin(), (0., 0.));
    for name in ["Hide select", "Card button", "Alpha", "Beta"] {
        assert!(nodes.iter().any(|n| n.name == name), "{name}: {nodes:?}");
    }
    let (sx, sy, sw, sh) = p.brush.top_surface.as_ref().expect("select list").rect;
    let beta = nodes.iter().find(|n| n.name == "Beta").unwrap().rect;
    assert!(beta[0] >= sx && beta[1] >= sy && beta[0] < sx + sw && beta[1] < sy + sh);
    let hide = id(&p, "hide");
    assert!(p.set_focus(Some(hide), 10.).is_none());
    let node = access_id(&mut p, "Hide select");
    assert_eq!(p.access_focus(), Some(node));
}

/// Opening a `toggle=` menu beside a desktop's manual select paints it in
/// the page and keeps the select open.
#[test]
fn a_toggle_menu_beside_a_manual_select_keeps_it_open() {
    let mut p = boot(MANUAL_SELECT_APP);
    let msel = id(&p, "msel");
    act(&mut p, "showManual");
    act(&mut p, "showMenu");
    assert_eq!(p.surface().map(|s| s.node), Some(msel));
    assert_eq!(p.alert_roots(), vec![id(&p, "tmenu")]);
    assert_eq!(count(&p, "toggles"), 1.);
}

/// A wheel beside a manual select, or over a hint above a shell menu,
/// scrolls what is under it.
#[test]
fn a_wheel_beside_a_surface_scrolls_what_is_under_it() {
    let mut p = boot(MANUAL_SELECT_APP);
    let (pane, scroll_tip) = (id(&p, "pane"), id(&p, "scroll-tip"));
    act(&mut p, "showManual");
    let (x, y, w, h) = p.rect_of(pane).unwrap();
    p.wheel_at(x + w / 2., y + h / 2., 0., 60.);
    p.frame();
    assert_eq!(p.scroll_of(pane).1, 60.);
    act(&mut p, "hideManual");

    tap(&mut p, "open");
    act(&mut p, "showScrollTip");
    let (x, y, w, h) = p.rect_of(scroll_tip).unwrap();
    p.wheel_at(x + w / 2., y + h / 2., 0., 40.);
    p.frame();
    assert_eq!(p.scroll_of(scroll_tip).1, 40.);
    assert_eq!(p.surface().map(|s| s.node), Some(id(&p, "menu")));
}

/// A select shown as a popover closes when its `popover` attribute goes,
/// as HTML hides a popover whose state changes.
#[test]
fn a_select_popover_closes_when_its_popover_attribute_goes() {
    for host in ["overlays", "windowed"] {
        let mut p = if host == "overlays" {
            boot(MANUAL_SELECT_APP)
        } else {
            boot_windowed(MANUAL_SELECT_APP)
        };
        act(&mut p, "showManual");
        assert_eq!(p.surface().map(|s| s.node), Some(id(&p, "msel")), "{host}");
        act(&mut p, "unpop");
        p.tell_shell();
        p.frame();
        assert!(p.surface().is_none(), "{host}");
    }
}

/// A text field in a hint beside a shell menu is the page's: its text runs
/// lie in the window where the field does, whatever the menu's place.
#[test]
fn a_hint_field_beside_a_shell_menu_keeps_its_text_runs_in_place() {
    let source = r#"component App
  state note = "hello"
  action noop
    note = note
  action edit(v: string)
    note = v
  action showTip
    showPopover("tip")
  view
    box position="relative" width="100%" height="100%"
      button "Open menu" testId="open" popovertarget="menu" position="absolute" left=200 top=150 width=90 height=30
      column id="menu" popover="auto" role="menu"
        button "Item" press=noop popovertarget="menu" popovertargetaction="hide"
      view id="tip" popover="hint" role="tooltip" position="fixed" left=10 top=10 width=160 height=50
        input aria-label="Note" value=note input=edit width=140 height=30
"#;
    let mut p = boot(source);
    tap(&mut p, "open");
    act(&mut p, "showTip");
    let origin = p.desktop_surface_access().expect("shell menu").1;
    assert!(origin.0 > 100. && origin.1 > 100., "{origin:?}");
    let mut tree = crate::presenter::accesskit::WindowTree::default();
    let (update, _) = tree.update(&mut p, "App", (560., 420.), 1., false, |_| false);
    let node = |id| &update.nodes.iter().find(|(at, _)| *at == id).unwrap().1;
    let (field, _) = (update.nodes.iter())
        .find(|(_, n)| n.label() == Some("Note"))
        .expect("hint field");
    let bounds = node(*field).bounds().expect("field bounds");
    let layer = node(node(*field).children()[0]);
    let t = layer.transform().expect("text layer").as_coeffs();
    let inside = |v: f64, from: f64, to: f64| v >= from - 1. && v <= to + 1.;
    assert!(
        inside(t[4], bounds.x0, bounds.x1) && inside(t[5], bounds.y0, bounds.y1),
        "text layer at ({}, {}) outside the field {bounds:?}",
        t[4],
        t[5]
    );
}

/// Moving the accessibility focus to a shell menu's row takes the keys
/// from a control focused in a hint above the menu.
#[test]
fn accessibility_focus_on_a_menu_row_takes_the_keys_from_a_hint() {
    let mut p = boot(KEYS_APP);
    tap(&mut p, "open");
    act(&mut p, "showTip");
    assert_eq!(p.focus, Some(id(&p, "tip-btn")));
    let row = access_id(&mut p, "Item");
    assert!(p.access_focus_node(row, 10.));
    assert_eq!(p.access_focus(), Some(row));
    assert_eq!(p.focus, None);
    p.key_down("Enter", 20.);
    p.run_commands(|| ());
    p.frame();
    assert_eq!((count(&p, "presses"), count(&p, "itemHits")), (0., 1.));
}

/// A surface's own window under a modal box that does not hold its manual
/// select chooses nothing, and the arrows and Tab it sends a control
/// focused in a hint above a menu go to that control's page.
#[test]
fn a_surface_window_leaves_input_it_cannot_take() {
    let source = r##"component App
  state picked = "a"
  action choose(v: string)
    picked = v
  action showManual
    showPopover("msel")
  action openDialog
    showModal("dlg")
  view
    box position="relative" width="100%" height="100%"
      select id="msel" testId="msel" popover="manual" value=picked change=choose position="absolute" left=10 top=60 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
      dialog id="dlg" testId="dlg" closedby="none" background-color="#ffffff" width=240 height=140
        text "Busy"
"##;
    let mut p = boot_windowed(source);
    act(&mut p, "showManual");
    act(&mut p, "openDialog");
    let shown = p.surface().expect("the select stays open");
    let (serial, (x, y, w, h)) = (shown.serial, shown.targets[1].rect);
    let (x, y) = (x + w / 2., y + h / 2.);
    p.surface_tool(serial, 0, (x, y), 1, 10.);
    p.surface_tool(serial, 1, (x, y), 1, 20.);
    p.surface_tool(serial, top::event::DOWN, (0., 0.), 0, 30.);
    p.run_commands(|| ());
    p.frame();
    assert_eq!(picked(&p), Some(&Value::str("a")));
    assert_eq!(p.desktop_surface_access().and_then(|(row, _)| row), None);

    let mut p = boot_windowed(KEYS_APP);
    tap(&mut p, "open");
    act(&mut p, "showTip");
    let serial = p.surface().unwrap().serial;
    for what in [top::event::TAB, top::event::DOWN, top::event::RIGHT] {
        p.surface_tool(serial, what, (0., 0.), 0, 40.);
    }
    assert_eq!(p.desktop_surface_access().and_then(|(row, _)| row), None);
    assert_eq!(p.surface().map(|s| s.node), Some(id(&p, "menu")));
}

const COVERED_APP: &str = r#"component App
  state picked = "a"
  state underHits = 0
  state rowHits = 0
  action choose(v: string)
    picked = v
  action hitUnder
    underHits = underHits + 1
  action hitRow
    rowHits = rowHits + 1
  action showManual
    showPopover("msel")
  action hideManual
    hidePopover("msel")
  action showTip
    showPopover("tip", source="open")
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" popovertarget="menu" position="absolute" left=300 top=10 width=100 height=30
      select id="msel" testId="msel" popover="manual" value=picked change=choose position="absolute" left=10 top=10 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
        option "Gamma" value="c"
      button "Under" testId="under" press=hitUnder position="absolute" left=10 top=60 width=140 height=24
      button "Beside" testId="beside" press=hitUnder position="absolute" left=10 top=300 width=140 height=30
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Row one" testId="row-one" press=hitRow popovertarget="menu" popovertargetaction="hide"
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=250 top=0 width=300 height=200
        text "Tip"
"#;

/// The agent's tap reaches what a pointer at its aim point would: a page
/// button a manual select's list covers, or a menu row a hint covers, is
/// refused; one beside them is tapped.
#[test]
fn an_agent_tap_refuses_a_node_a_box_above_it_covers() {
    let mut p = boot(COVERED_APP);
    act(&mut p, "showManual");
    let (sx, sy, sw, sh) = p.brush.top_surface.as_ref().expect("select list").rect;
    let (ux, uy, uw, uh) = p.rect_of(id(&p, "under")).unwrap();
    let (cx, cy) = (ux + uw / 2., uy + uh / 2.);
    assert!(
        cx > sx && cx < sx + sw && cy > sy && cy < sy + sh,
        "the list covers it"
    );
    assert!(p.tap(id(&p, "under")).is_err());
    tap(&mut p, "beside");
    assert_eq!(count(&p, "underHits"), 1.);
    act(&mut p, "hideManual");

    tap(&mut p, "open");
    act(&mut p, "showTip");
    assert_eq!(p.surface().map(|s| s.node), Some(id(&p, "menu")));
    assert!(p.tap(id(&p, "row-one")).is_err());
    assert_eq!(count(&p, "rowHits"), 0.);
    assert_eq!(p.surface().map(|s| s.node), Some(id(&p, "menu")));
}

const FOCUS_BACK_APP: &str = r#"component App
  state hits = 0
  action hit
    hits = hits + 1
  action showTip
    showPopover("tip", source="save")
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" popovertarget="menu" position="absolute" left=10 top=10 width=100 height=30
      button "Save" id="save" testId="save" position="absolute" left=300 top=300 width=100 height=30
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Item" press=hit popovertarget="menu" popovertargetaction="hide"
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=300 top=10 width=160 height=50
        button "Tip button" testId="tip-btn" autofocus=true height=30
"#;

/// A hint closing beside an open shell menu gives the focus back only to
/// what can take it: not a page control the menu makes inert. The menu's
/// invoker takes it when the menu closes.
#[test]
fn a_hint_closing_beside_a_shell_menu_focuses_nothing_under_it() {
    let mut p = boot(FOCUS_BACK_APP);
    tap(&mut p, "open");
    act(&mut p, "showTip");
    assert_eq!(p.focus, Some(id(&p, "tip-btn")));
    p.key_down("Escape", 10.);
    p.frame();
    assert!(p.alert_roots().is_empty());
    assert_eq!(p.focus, None);
    p.key_down("Escape", 20.);
    p.frame();
    assert!(p.surface().is_none());
    assert_eq!(p.focus, Some(id(&p, "open")));
}

/// A page scrollbar dragged across a manual select's list keeps its moves:
/// the drag is the page's until it lets go.
#[test]
fn a_page_scrollbar_drag_keeps_its_moves_over_a_manual_select() {
    let source = r#"component App
  state picked = "a"
  action choose(v: string)
    picked = v
  action showManual
    showPopover("msel")
  view
    box position="relative" width="100%" height="100%"
      select id="msel" testId="msel" popover="manual" value=picked change=choose position="absolute" left=10 top=10 width=200 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
        option "Gamma" value="c"
      box testId="pane" overflow-y="auto" position="absolute" left=220 top=10 width=100 height=200
        box height=1000
"#;
    let mut p = boot(source);
    p.set_scrollbars(false);
    p.frame();
    act(&mut p, "showManual");
    let pane = id(&p, "pane");
    let bar = *(p.brush.scrollbars.bars.iter())
        .find(|b| b.id == pane && b.vertical)
        .expect("the pane's scrollbar");
    let (sx, sy, sw, sh) = p.brush.top_surface.as_ref().expect("select list").rect;
    let (x, y) = (sx + sw / 2., sy + sh / 2.);
    assert!(y > bar.track.1 && y < bar.track.1 + bar.track.3);
    p.pointer_down(bar.thumb.0 + bar.thumb.2 / 2., bar.thumb.1 + 2., 0.)
        .unwrap();
    assert!(p.brush.scrollbars.drag.is_some());
    p.pointer_move(x, y, 1.).unwrap();
    p.frame();
    assert!(p.scroll_of(pane).1 > 0.);
    p.pointer_up(x, y, 2.).unwrap();
    assert!(p.brush.scrollbars.drag.is_none());
}
