//! Window-wide `PointerEvent.isPrimary` across primary, observed secondary,
//! unobserved, and cancelled contacts (LLP 1005 §3).
use super::*;

fn boot(source: &str) -> Presenter<()> {
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (400., 400.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.boxes();
    p
}

fn id(p: &Presenter<()>, name: &str) -> ViewId {
    let k = p.host().kernel();
    k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
}

fn log(p: &Presenter<()>) -> String {
    let k = p.host().kernel();
    let node = k.node_by_key(k.find_by_test_id("log")[0]).unwrap();
    node.props.str(PropId::Text).unwrap_or_default().to_string()
}

#[test]
fn pointer_events_report_is_primary_across_contacts_and_false_on_contextmenu() {
    let source = r#"component App
  state seen = ""
  action note(tag: string, e: PointerEvent)
    seen = `${seen} ${tag}:${e.pointerType}#${e.pointerId}=${e.isPrimary}`
  view
    column width=400 height=400
      row width=400 height=100
        box pointerdown=note("a-d") pointermove=note("a-m") pointerup=note("a-u") contextmenu=note("a-cm") testId="a" width=150 height=100
        box pointerdown=note("b-d") pointermove=note("b-m") pointerup=note("b-u") testId="b" width=150 height=100
      text seen testId="log" height=20
"#;
    let mut p = boot(source);
    p.serve_overlays();
    p.frame();

    // Two touches on sibling nodes: first is primary (true), second is not (false).
    p.set_pointer_kind(PointerKind::Touch);
    p.pointer_down(50., 50., 1.).unwrap();
    assert!(super::finger(
        &mut p,
        1,
        0,
        200.,
        50.,
        PointerKind::Touch,
        2.
    ));
    // First lifts while second stays held; a third touch down is still false,
    // and the second stays false on move and lift.
    p.pointer_up(50., 50., 3.).unwrap();
    assert!(super::finger(
        &mut p,
        2,
        0,
        50.,
        50.,
        PointerKind::Touch,
        4.
    ));
    assert!(super::finger(
        &mut p,
        1,
        2,
        210.,
        50.,
        PointerKind::Touch,
        5.
    ));
    assert!(super::finger(
        &mut p,
        1,
        1,
        210.,
        50.,
        PointerKind::Touch,
        6.
    ));
    assert!(super::finger(
        &mut p,
        2,
        1,
        50.,
        50.,
        PointerKind::Touch,
        7.
    ));
    // Once every touch has lifted, the next touch is primary again.
    p.pointer_down(50., 50., 8.).unwrap();
    p.pointer_up(50., 50., 9.).unwrap();
    assert_eq!(
        log(&p),
        " a-d:touch#2=true b-d:touch#3=false a-u:touch#2=true a-d:touch#4=false b-m:touch#3=false b-u:touch#3=false a-u:touch#4=false a-d:touch#5=true a-u:touch#5=true"
    );

    // A mouse or first pen while a touch is held is primary (true); a second pen is false;
    // a contextmenu is false.
    let mut p = boot(source);
    p.serve_overlays();
    p.frame();
    p.set_pointer_kind(PointerKind::Touch);
    p.pointer_down(50., 50., 1.).unwrap();
    assert!(super::finger(
        &mut p,
        1,
        0,
        200.,
        50.,
        PointerKind::Mouse,
        2.
    ));
    assert!(super::finger(
        &mut p,
        1,
        1,
        200.,
        50.,
        PointerKind::Mouse,
        3.
    ));
    assert!(super::finger(
        &mut p,
        2,
        0,
        200.,
        50.,
        PointerKind::Pen,
        3.5
    ));
    assert!(super::finger(
        &mut p,
        3,
        0,
        200.,
        50.,
        PointerKind::Pen,
        3.6
    ));
    assert!(super::finger(
        &mut p,
        2,
        1,
        200.,
        50.,
        PointerKind::Pen,
        3.7
    ));
    assert!(super::finger(
        &mut p,
        3,
        1,
        200.,
        50.,
        PointerKind::Pen,
        3.8
    ));
    p.pointer_up(50., 50., 4.).unwrap();
    // Desktop right-click contextmenu is false.
    p.set_pointer_kind(PointerKind::Mouse);
    p.context_menu_at_point((50., 50.));
    // Touch long-press contextmenu is false.
    p.set_pointer_kind(PointerKind::Touch);
    p.pointer_down(50., 50., 5.).unwrap();
    assert!(p.long_press(50., 50., 505.));
    assert_eq!(
        log(&p),
        " a-d:touch#2=true b-d:mouse#1=true b-u:mouse#1=true b-d:pen#3=true b-d:pen#4=false b-u:pen#3=true b-u:pen#4=false a-u:touch#2=true a-cm:mouse#1=false a-d:touch#5=true a-cm:touch#5=false"
    );

    // Unobserved secondary contact on a sibling without `pointer*` handlers:
    // lifting the primary while that finger stays down keeps a third touch secondary.
    let sibling_source = r#"component App
  state seen = ""
  action note(tag: string, e: PointerEvent)
    seen = `${seen} ${tag}:${e.pointerType}=${e.isPrimary}`
  view
    column width=400 height=400
      row width=400 height=100
        box pointerdown=note("a-d") pointerup=note("a-u") testId="a" width=150 height=100
        box testId="bg" width=150 height=100
      text seen testId="log" height=20
"#;
    let mut p = boot(sibling_source);
    p.set_pointer_kind(PointerKind::Touch);
    p.pointer_down(50., 50., 1.).unwrap();
    assert!(!super::finger(
        &mut p,
        1,
        0,
        200.,
        50.,
        PointerKind::Touch,
        2.
    ));
    p.pointer_up(50., 50., 3.).unwrap();
    assert!(super::finger(
        &mut p,
        2,
        0,
        50.,
        50.,
        PointerKind::Touch,
        4.
    ));
    assert!(!super::finger(
        &mut p,
        1,
        1,
        200.,
        50.,
        PointerKind::Touch,
        5.
    ));
    assert!(super::finger(
        &mut p,
        2,
        1,
        50.,
        50.,
        PointerKind::Touch,
        6.
    ));
    p.pointer_down(50., 50., 7.).unwrap();
    p.pointer_up(50., 50., 8.).unwrap();
    assert_eq!(
        log(&p),
        " a-d:touch=true a-u:touch=true a-d:touch=false a-u:touch=false a-d:touch=true a-u:touch=true"
    );

    // Two unobserved touches on `bg`: cancelling the primary pending press via
    // `reader_touch_tool(3)` keeps both physical contacts tracked until lift/set_touching(false).
    let mut p = boot(sibling_source);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Touch);
    p.reader_touch_device(0, (200., 50.), "touch", (1., 1.))
        .unwrap();
    assert!(!super::finger(
        &mut p,
        1,
        0,
        220.,
        50.,
        PointerKind::Touch,
        2.
    ));
    p.reader_touch_device(3, (220., 50.), "touch", (2., 2.))
        .unwrap();
    assert!(super::finger(
        &mut p,
        2,
        0,
        50.,
        50.,
        PointerKind::Touch,
        3.
    ));
    assert!(super::finger(
        &mut p,
        2,
        1,
        50.,
        50.,
        PointerKind::Touch,
        4.
    ));
    // Even after Finger 1 lifts, Finger 0 is still physically down on `bg`.
    assert!(!super::finger(
        &mut p,
        1,
        1,
        220.,
        50.,
        PointerKind::Touch,
        5.
    ));
    assert!(super::finger(
        &mut p,
        3,
        0,
        50.,
        50.,
        PointerKind::Touch,
        6.
    ));
    assert!(super::finger(
        &mut p,
        3,
        1,
        50.,
        50.,
        PointerKind::Touch,
        7.
    ));
    p.set_touching(false);
    p.reader_touch_device(0, (50., 50.), "touch", (8., 8.))
        .unwrap();
    p.reader_touch_device(1, (50., 50.), "touch", (9., 9.))
        .unwrap();
    assert_eq!(
        log(&p),
        " a-d:touch=false a-u:touch=false a-d:touch=false a-u:touch=false a-d:touch=true a-u:touch=true"
    );
}

#[test]
fn cancelled_secondary_finger_keeps_subsequent_touch_non_primary() {
    // Removing the primary target cancels observed secondary fingers while they are still held.
    let source = r#"component App
  state showA = true
  state seen = ""
  action hide
    showA = false
  action note(tag: string, e: PointerEvent)
    seen = `${seen} ${tag}=${e.isPrimary}`
  view
    column width=400 height=400
      row width=400 height=100
        if showA
          box pointerdown=note("a-d") pointercancel=note("a-c") testId="a" width=150 height=100
        box pointerdown=note("b-d") pointerup=note("b-u") pointercancel=note("b-c") testId="b" width=150 height=100
        box testId="bg" width=100 height=100
      button "Hide" press=hide testId="hide" width=80 height=40
      text seen testId="log" height=20
"#;
    let mut p = boot(source);
    p.set_pointer_kind(PointerKind::Touch);
    p.pointer_down(50., 50., 1.).unwrap();
    assert!(super::finger(
        &mut p,
        1,
        0,
        200.,
        50.,
        PointerKind::Touch,
        2.
    ));
    // Removing `a` retires the primary contact and runs `cancel_all(..., true)`.
    let hide = id(&p, "hide");
    p.dispatch_press(hide, 3., false);
    // Lift Finger 0 while Finger 1 stays down; Finger 2 on `b` must be non-primary.
    p.pointer_up(50., 50., 4.).unwrap();
    assert!(super::finger(
        &mut p,
        2,
        0,
        50.,
        50.,
        PointerKind::Touch,
        5.
    ));
    assert!(!super::finger(
        &mut p,
        1,
        1,
        200.,
        50.,
        PointerKind::Touch,
        6.
    ));
    assert!(super::finger(
        &mut p,
        2,
        1,
        50.,
        50.,
        PointerKind::Touch,
        7.
    ));
    // Once all contacts lift, a fresh touch is primary again.
    p.pointer_down(50., 50., 8.).unwrap();
    p.pointer_up(50., 50., 9.).unwrap();
    assert_eq!(
        log(&p),
        " a-d=true b-d=false b-c=false b-d=false b-u=false b-d=true b-u=true"
    );

    // Same when `reader_touch_tool(3)` cancels an observed Finger 1 while Finger 0 & 2 are on `bg`.
    let mut p = boot(source);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Touch);
    p.reader_touch_device(0, (350., 50.), "touch", (1., 1.))
        .unwrap();
    assert!(super::finger(
        &mut p,
        1,
        0,
        200.,
        50.,
        PointerKind::Touch,
        2.
    ));
    assert!(!super::finger(
        &mut p,
        2,
        0,
        360.,
        50.,
        PointerKind::Touch,
        3.
    ));
    p.reader_touch_device(3, (360., 50.), "touch", (3., 3.))
        .unwrap();
    p.reader_touch_device(1, (350., 50.), "touch", (4., 4.))
        .unwrap();
    assert!(!super::finger(
        &mut p,
        2,
        1,
        360.,
        50.,
        PointerKind::Touch,
        5.
    ));
    assert!(super::finger(
        &mut p,
        3,
        0,
        200.,
        50.,
        PointerKind::Touch,
        6.
    ));
    // `pointer_lost` clears both `primary_down` and `other_fingers`, so the next touch is primary.
    p.pointer_lost(7.).unwrap();
    p.reader_touch_device(0, (200., 50.), "touch", (8., 8.))
        .unwrap();
    p.reader_touch_device(1, (200., 50.), "touch", (9., 9.))
        .unwrap();
    assert_eq!(
        log(&p),
        " b-d=false b-c=false b-d=false b-c=false b-d=true b-u=true"
    );
}

#[test]
fn finger_held_on_material_bar_makes_page_touch_secondary_through_lift() {
    let source = r#"component App
  state seen = ""
  action note(tag: string, e: PointerEvent)
    seen = `${seen} ${tag}:${e.pointerType}=${e.isPrimary}`
  view
    column width=400 height=300
      box pointerdown=note("d") pointermove=note("m") pointerup=note("u") testId="pad" width=200 height=120
      text seen testId="log" height=20
"#;
    let mut p = boot(source);
    // Hold Finger 1 (tool 1 = finger) on Top Material bar, then touch page element with Finger 2.
    p.bar_tool(crate::presenter::bars::TOP, 0, (20., 20.), 1, 1.);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Touch);
    p.reader_touch_device(0, (50., 50.), "touch", (2., 2.))
        .unwrap();
    // Lift Finger 1 from the bar; Finger 2 must stay secondary through move and lift.
    p.bar_tool(crate::presenter::bars::TOP, 1, (20., 20.), 1, 3.);
    p.reader_touch_device(2, (60., 50.), "touch", (4., 4.))
        .unwrap();
    p.reader_touch_device(1, (60., 50.), "touch", (5., 5.))
        .unwrap();
    p.set_touching(false);

    // Hold Finger 1 on Bottom bar: a page tap + set_touching(false) must not drop the bar hold,
    // so a following finger stays secondary, while a different device (pen) is primary.
    p.bar_tool(crate::presenter::bars::BOTTOM, 0, (20., 20.), 1, 10.);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Touch);
    p.reader_touch_device(0, (50., 50.), "touch", (11., 11.))
        .unwrap();
    p.reader_touch_device(1, (50., 50.), "touch", (12., 12.))
        .unwrap();
    p.set_touching(false);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Touch);
    p.reader_touch_device(0, (50., 50.), "touch", (13., 13.))
        .unwrap();
    p.reader_touch_device(1, (50., 50.), "touch", (14., 14.))
        .unwrap();
    p.set_touching(false);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Pen);
    p.reader_touch_device(0, (50., 50.), "pen", (15., 15.))
        .unwrap();
    p.reader_touch_device(1, (50., 50.), "pen", (16., 16.))
        .unwrap();
    p.set_touching(false);
    // Cancel the Bottom bar hold: next finger is primary again.
    p.bar_tool(crate::presenter::bars::BOTTOM, 3, (20., 20.), 0, 17.);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Touch);
    p.reader_touch_device(0, (50., 50.), "touch", (18., 18.))
        .unwrap();
    p.reader_touch_device(1, (50., 50.), "touch", (19., 19.))
        .unwrap();
    assert_eq!(
        log(&p),
        " d:touch=false m:touch=false u:touch=false d:touch=false u:touch=false d:touch=false u:touch=false d:pen=true u:pen=true d:touch=true u:touch=true"
    );

    // Finding 3: finger on bar, add stylus to bar, lift finger while stylus stays down:
    // remaining active tool mask updates so a page finger is primary and a page stylus is secondary.
    let mut p = boot(source);
    p.bar_tool(crate::presenter::bars::TOP, 0, (20., 20.), 1, 1.);
    p.bar_tool(crate::presenter::bars::TOP, 2, (20., 20.), 1 | 2, 2.);
    p.bar_tool(crate::presenter::bars::TOP, 2, (20., 20.), 2, 3.);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Touch);
    p.reader_touch_device(0, (50., 50.), "touch", (4., 4.))
        .unwrap();
    p.reader_touch_device(1, (50., 50.), "touch", (5., 5.))
        .unwrap();
    p.set_touching(false);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Pen);
    p.reader_touch_device(0, (50., 50.), "pen", (6., 6.))
        .unwrap();
    p.reader_touch_device(1, (50., 50.), "pen", (7., 7.))
        .unwrap();
    p.set_touching(false);
    // Add mouse to bar and lift stylus, leaving only mouse (mask 4): page pen is now primary.
    p.bar_tool(crate::presenter::bars::TOP, 2, (20., 20.), 2 | 4, 8.);
    p.bar_tool(crate::presenter::bars::TOP, 2, (20., 20.), 4, 9.);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Pen);
    p.reader_touch_device(0, (50., 50.), "pen", (10., 10.))
        .unwrap();
    p.reader_touch_device(1, (50., 50.), "pen", (11., 11.))
        .unwrap();
    p.set_touching(false);
    p.bar_tool(crate::presenter::bars::TOP, 1, (20., 20.), 3, 12.);
    assert_eq!(
        log(&p),
        " d:touch=true u:touch=true d:pen=false u:pen=false d:pen=true u:pen=true"
    );
}

#[test]
fn early_set_touching_false_before_queued_second_finger_preserves_primary() {
    let source = r#"component App
  state seen = ""
  action note(tag: string, e: PointerEvent)
    seen = `${seen} ${tag}:${e.pointerType}#${e.pointerId}=${e.isPrimary}`
  view
    column width=400 height=300
      row width=400 height=100
        box pointerdown=note("a-d") pointerup=note("a-u") pointercancel=note("a-c") testId="a" width=150 height=100
        box pointerdown=note("b-d") pointerup=note("b-u") pointercancel=note("b-c") testId="b" width=150 height=100
      text seen testId="log" height=20
"#;
    // Finding 2: Android receives finger 0 down, then queues finger 1 down and both lifts while
    // waiting for `under`; even if `set_touching(false)` arrives before the queued events drain,
    // finger 1 must remain secondary and a subsequent fresh touch must be primary again.
    let mut p = boot(source);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Touch);
    p.reader_touch_device(0, (50., 50.), "touch", (1., 1.))
        .unwrap();
    p.set_touching(false);
    assert!(super::finger(
        &mut p,
        1,
        0,
        200.,
        50.,
        PointerKind::Touch,
        2.
    ));
    p.reader_touch_device(1, (50., 50.), "touch", (3., 3.))
        .unwrap();
    assert!(super::finger(
        &mut p,
        1,
        1,
        200.,
        50.,
        PointerKind::Touch,
        4.
    ));
    p.set_touching(true);
    p.reader_touch_device(0, (50., 50.), "touch", (5., 5.))
        .unwrap();
    p.reader_touch_device(1, (50., 50.), "touch", (6., 6.))
        .unwrap();
    p.set_touching(false);
    assert_eq!(
        log(&p),
        " a-d:touch#2=true b-d:touch#3=false a-u:touch#2=true b-u:touch#3=false a-d:touch#4=true a-u:touch#4=true"
    );

    // If a scroll takes the queued touch (`reader_touch_device(3)`) after an early `set_touching(false)`,
    // neither `primary_down` nor cancelled secondary fingers may leak to the next gesture.
    let mut p = boot(source);
    p.set_touching(true);
    p.set_pointer_kind(PointerKind::Touch);
    p.reader_touch_device(0, (50., 50.), "touch", (1., 1.))
        .unwrap();
    p.set_touching(false);
    assert!(super::finger(
        &mut p,
        1,
        0,
        200.,
        50.,
        PointerKind::Touch,
        2.
    ));
    p.reader_touch_device(3, (50., 50.), "touch", (3., 3.))
        .unwrap();
    p.set_touching(true);
    p.reader_touch_device(0, (50., 50.), "touch", (4., 4.))
        .unwrap();
    p.reader_touch_device(1, (50., 50.), "touch", (5., 5.))
        .unwrap();
    p.set_touching(false);
    assert_eq!(
        log(&p),
        " a-d:touch#2=true b-d:touch#3=false b-c:touch#3=false a-c:touch#2=true a-d:touch#4=true a-u:touch#4=true"
    );
}
