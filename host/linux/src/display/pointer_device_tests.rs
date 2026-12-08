//! Standalone evdev and VNC multi-device pointer tests (tool, `isPrimary`,
//! independent mouse/wheel position, hybrid `BTN_TOUCH`+`BTN_LEFT` screens,
//! and consecutive multi-click counts).
use super::*;
use exact_painted::presenter::{PainterChoice, PointerKind, ReloadResult};
use std::time::{Duration, UNIX_EPOCH};

fn boot(source: &str, viewport: (f32, f32)) -> (Presenter<()>, Vec<u8>) {
    let plan = contract::compile(source).unwrap().encode();
    let (mut p, err) = Presenter::boot_with(
        &plan,
        (),
        viewport,
        1.,
        Default::default(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(err.is_none(), "{err:?}");
    p.frame();
    (p, plan)
}

fn slot(p: &Presenter<()>, name: &str) -> String {
    p.host()
        .runner()
        .slot(name)
        .and_then(|v| v.as_str())
        .unwrap()
        .to_owned()
}

#[test]
fn evdev_touch_and_mouse_report_their_own_pointer_type_and_consecutive_clicks() {
    let (mut p, _) = boot(
        r#"component App
  state log = ""
  action down(e: PointerEvent)
    log = `${log}d(${e.pointerType},${e.isPrimary});`
  action press(e: MouseEvent)
    log = `${log}b(${e.detail},${e.pointerType});`
  view
    column width=200 height=120
      button "Hit" pointerdown=down press=press testId="btn" width=200 height=80
"#,
        (200., 120.),
    );
    let map = ((200., 120.), 1.);
    let mut at = Pointer::new((100., 40.));
    for (i, tool) in [Some(PointerKind::Touch), Some(PointerKind::Pen), None]
        .into_iter()
        .enumerate()
    {
        let t = 10. + i as f64 * 20.;
        dispatch(&mut p, &mut at, map, InputEvent::TouchDown(1, tool), t).unwrap();
        dispatch(&mut p, &mut at, map, InputEvent::TouchUp(1), t + 10.).unwrap();
    }
    // Four consecutive mouse clicks 100 ms apart report detail 1, 2, 3, 4 without wrapping at 3.
    for i in 0..4u64 {
        let ts = UNIX_EPOCH + Duration::from_millis(100 + i * 100);
        let t = 100. + i as f64 * 100.;
        dispatch(&mut p, &mut at, map, InputEvent::MouseDown(ts, None), t).unwrap();
        dispatch(&mut p, &mut at, map, InputEvent::ButtonUp(None), t + 10.).unwrap();
    }
    assert_eq!(
        slot(&p, "log"),
        concat!(
            "d(touch,true);b(1,touch);",
            "d(pen,true);b(1,pen);",
            "d(touch,true);b(1,);",
            "d(mouse,true);b(1,mouse);",
            "d(mouse,true);b(2,mouse);",
            "d(mouse,true);b(3,mouse);",
            "d(mouse,true);b(4,mouse);",
        )
    );
}

#[test]
fn evdev_concurrent_touchscreens_and_pens_compute_window_wide_is_primary() {
    let (mut p, _) = boot(
        r#"component App
  state log = ""
  action down(e: PointerEvent)
    log = `${log}d(${e.pointerType},${e.isPrimary});`
  action move(e: PointerEvent)
    log = `${log}m(${e.pointerType},${e.isPrimary});`
  action up(e: PointerEvent)
    log = `${log}u(${e.pointerType},${e.isPrimary});`
  action cancel(e: PointerEvent)
    log = `${log}c(${e.pointerType},${e.isPrimary});`
  view
    column width=200 height=120
      box width=200 height=120 pointerdown=down pointermove=move pointerup=up pointercancel=cancel
"#,
        (200., 120.),
    );
    let map = ((200., 120.), 1.);
    let mut at = Pointer::new((40., 40.));
    let send = |p: &mut Presenter<()>, at: &mut Pointer, ev, t| {
        dispatch(p, at, map, ev, t).unwrap();
    };

    // Touchscreen 1 down -> primary; Touchscreen 2 down while 1 held -> secondary.
    send(
        &mut p,
        &mut at,
        InputEvent::Absolute(Some(0.2), Some(0.3), Some((1, Some(PointerKind::Touch)))),
        1.,
    );
    send(
        &mut p,
        &mut at,
        InputEvent::TouchDown(1, Some(PointerKind::Touch)),
        2.,
    );
    send(
        &mut p,
        &mut at,
        InputEvent::Absolute(Some(0.6), Some(0.3), Some((2, Some(PointerKind::Touch)))),
        3.,
    );
    send(
        &mut p,
        &mut at,
        InputEvent::TouchDown(2, Some(PointerKind::Touch)),
        4.,
    );
    // Touchscreen 1 lifts first; Touchscreen 2 keeps moving and lifts as secondary.
    send(&mut p, &mut at, InputEvent::TouchUp(1), 5.);
    send(
        &mut p,
        &mut at,
        InputEvent::Absolute(Some(0.7), Some(0.3), Some((2, Some(PointerKind::Touch)))),
        6.,
    );
    send(&mut p, &mut at, InputEvent::TouchUp(2), 7.);

    // Touchscreen 1 down (primary), Touchscreen 2 down & up while 1 stays held,
    // then Touchscreen 3 down while 1 is still held -> still secondary.
    send(
        &mut p,
        &mut at,
        InputEvent::TouchDown(1, Some(PointerKind::Touch)),
        10.,
    );
    send(
        &mut p,
        &mut at,
        InputEvent::TouchDown(2, Some(PointerKind::Touch)),
        11.,
    );
    send(&mut p, &mut at, InputEvent::TouchUp(2), 12.);
    send(
        &mut p,
        &mut at,
        InputEvent::TouchDown(3, Some(PointerKind::Touch)),
        13.,
    );
    send(&mut p, &mut at, InputEvent::TouchUp(3), 14.);

    // Pen 4 down while Touchscreen 1 is still held -> independent pointerType, so Pen is primary.
    // Pen 5 down while Pen 4 is held -> secondary pen.
    send(
        &mut p,
        &mut at,
        InputEvent::TouchDown(4, Some(PointerKind::Pen)),
        20.,
    );
    send(
        &mut p,
        &mut at,
        InputEvent::TouchDown(5, Some(PointerKind::Pen)),
        21.,
    );
    send(&mut p, &mut at, InputEvent::TouchUp(5), 22.);
    send(&mut p, &mut at, InputEvent::TouchUp(4), 23.);
    send(&mut p, &mut at, InputEvent::TouchUp(1), 24.);

    // Once all contacts lift, a new touchscreen contact is primary again.
    send(
        &mut p,
        &mut at,
        InputEvent::TouchDown(1, Some(PointerKind::Touch)),
        30.,
    );
    send(&mut p, &mut at, InputEvent::TouchUp(1), 31.);

    assert_eq!(
        slot(&p, "log"),
        concat!(
            "d(touch,true);d(touch,false);u(touch,true);m(touch,false);u(touch,false);",
            "d(touch,true);d(touch,false);u(touch,false);d(touch,false);u(touch,false);",
            "c(touch,true);d(pen,true);d(pen,false);u(pen,false);u(pen,true);",
            "d(touch,true);u(touch,true);",
        )
    );
}

#[test]
fn mouse_motion_and_vnc_wheel_stay_independent_of_held_touch() {
    let (mut p, _) = boot(
        r#"component App
  state log = ""
  action down(side: string, e: PointerEvent)
    log = `${log}d(${side},${e.pointerType},${round(e.clientX)});`
  action wheel(side: string, e: WheelEvent)
    log = `${log}w(${side});`
  view
    row width=200 height=120
      box width=100 height=120 pointerdown=down("L") wheel=wheel("L")
      box width=100 height=120 pointerdown=down("R") wheel=wheel("R")
"#,
        (200., 120.),
    );
    let map = ((200., 120.), 1.);
    let mut at = Pointer::new((20., 40.));
    let t0 = UNIX_EPOCH + Duration::from_secs(1);

    // 1) Hold finger at x=20, move relative mouse +140 px right to x=160, and click mouse.
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.1), Some(0.3), Some((1, Some(PointerKind::Touch)))),
        1.,
    )
    .unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::TouchDown(1, Some(PointerKind::Touch)),
        2.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::Motion(140., 0.), 3.).unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::MouseDown(t0, None), 4.).unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::ButtonUp(None), 5.).unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::TouchUp(1), 6.).unwrap();

    // 2) Hold finger at x=20, send VNC pointer at x=160 and VNC wheel: wheel reaches R, not L.
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.1), Some(0.3), Some((1, Some(PointerKind::Touch)))),
        10.,
    )
    .unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::TouchDown(1, Some(PointerKind::Touch)),
        11.,
    )
    .unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.8), Some(0.3), None),
        12.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::Wheel(0., 40., None), 13.).unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::TouchUp(1), 14.).unwrap();

    assert_eq!(
        slot(&p, "log"),
        "d(L,touch,20);d(R,mouse,160);d(L,touch,20);w(R);"
    );
}

#[test]
fn tablet_hover_right_button_and_wheel_use_the_tablet_position() {
    let (mut p, _) = boot(
        r#"component App
  state log = ""
  action over(h: bool)
    log = `${log}h(${h});`
  action move(e: PointerEvent)
    log = `${log}m(${e.pointerType},${round(e.clientX)});`
  action edge(phase: string, e: PointerEvent)
    log = `${log}${phase}(${e.button},${round(e.clientX)});`
  action wheel(side: string, e: WheelEvent)
    log = `${log}w(${side});`
  view
    row width=200 height=120
      box width=100 height=120 pointerdown=edge("left") wheel=wheel("left")
      box width=100 height=120 hover=over pointermove=move pointerdown=edge("d") pointerup=edge("u") contextmenu=edge("menu") wheel=wheel("tablet")
"#,
        (200., 120.),
    );
    let map = ((200., 120.), 1.);
    let mut at = Pointer::new((10., 10.));
    for (i, event) in [
        InputEvent::Absolute(Some(0.9), Some(0.5), Some((3, Some(PointerKind::Pen)))),
        InputEvent::Absolute(Some(0.9), Some(0.5), Some((3, Some(PointerKind::Mouse)))),
        InputEvent::Aux(2, true, Some(3)),
        InputEvent::Motion(10., 0.),
        InputEvent::Aux(2, false, None),
        InputEvent::Absolute(Some(0.8), Some(0.5), Some((3, Some(PointerKind::Mouse)))),
        InputEvent::Aux(2, false, Some(3)),
        InputEvent::Wheel(0., 40., Some(3)),
    ]
    .into_iter()
    .enumerate()
    {
        dispatch(&mut p, &mut at, map, event, i as f64 + 1.).unwrap();
    }
    assert_eq!(
        slot(&p, "log"),
        "h(true);m(pen,180);m(mouse,180);d(2,180);m(mouse,160);u(2,160);menu(2,160);w(tablet);",
    );
    assert_eq!(at.position, (20., 10.));
}

#[test]
fn hybrid_screen_device_left_button_drags_and_clicks_at_its_own_coordinates() {
    let (mut p, _) = boot(
        r#"component App
  state log = ""
  action down(e: PointerEvent)
    log = `${log}d(${e.pointerType},${round(e.clientX)},${round(e.clientY)});`
  action move(e: PointerEvent)
    log = `${log}m(${e.pointerType},${round(e.clientX)},${round(e.clientY)});`
  action up(e: PointerEvent)
    log = `${log}u(${e.pointerType},${round(e.clientX)},${round(e.clientY)});`
  view
    column width=200 height=120
      box width=200 height=120 pointerdown=down pointermove=move pointerup=up
"#,
        (200., 120.),
    );
    let map = ((200., 120.), 1.);
    let mut at = Pointer::new((10., 10.));
    let t0 = UNIX_EPOCH + Duration::from_secs(1);

    // 1) Hybrid screen device (id 3) presses BTN_LEFT at (0.2, 0.2), drags to (0.8, 0.6), releases.
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.2), Some(0.2), Some((3, Some(PointerKind::Mouse)))),
        1.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::MouseDown(t0, Some(3)), 2.).unwrap();
    // Relative mouse motion must not disrupt the hybrid screen drag, but keeps mouse position current.
    dispatch(&mut p, &mut at, map, InputEvent::Motion(50., 20.), 3.).unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.8), Some(0.6), Some((3, Some(PointerKind::Mouse)))),
        4.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::ButtonUp(Some(3)), 5.).unwrap();

    // 2) While touchscreen (id 1) holds at (20, 24), hybrid device (id 3) clicks at (140, 60)
    // and drags to (180, 90), using its own coordinates instead of the mouse's or touchscreen's.
    let t1 = t0 + Duration::from_secs(1);
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.1), Some(0.2), Some((1, Some(PointerKind::Touch)))),
        10.,
    )
    .unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::TouchDown(1, Some(PointerKind::Touch)),
        11.,
    )
    .unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.7), Some(0.5), Some((3, Some(PointerKind::Mouse)))),
        12.,
    )
    .unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::MouseDown(t1, Some(3)),
        13.,
    )
    .unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.9), Some(0.75), Some((3, Some(PointerKind::Mouse)))),
        14.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::ButtonUp(Some(3)), 15.).unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::TouchUp(1), 16.).unwrap();

    // Relative mouse still sits at (60, 30) from step 1's Motion(50, 20),
    // and hybrid device (id 3) keeps its own last position (180, 90) across lifts.
    let t2 = t1 + Duration::from_secs(1);
    dispatch(&mut p, &mut at, map, InputEvent::MouseDown(t2, None), 20.).unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::ButtonUp(None), 21.).unwrap();
    let t3 = t2 + Duration::from_secs(1);
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::MouseDown(t3, Some(3)),
        22.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::ButtonUp(Some(3)), 23.).unwrap();

    assert_eq!(
        slot(&p, "log"),
        concat!(
            "m(mouse,40,24);d(mouse,40,24);m(mouse,160,72);u(mouse,160,72);",
            "d(touch,20,24);d(mouse,140,60);m(mouse,180,90);u(mouse,180,90);",
            "d(mouse,60,30);u(mouse,60,30);",
            "d(mouse,180,90);u(mouse,180,90);",
        )
    );
}

#[test]
fn evdev_interleaved_touch_and_mouse_preserve_owner_and_replacement_hold() {
    let (mut p, plan) = boot(
        r#"component App
  state log = ""
  action press(e: MouseEvent)
    log = `${log}${e.detail}:${e.pointerType};`
  view
    column width=200 height=120
      button "Hit" press=press testId="btn" width=200 height=80
"#,
        (200., 120.),
    );
    let map = ((200., 120.), 1.);
    let mut at = Pointer::new((100., 40.));
    let t0 = UNIX_EPOCH + Duration::from_secs(1);

    // 1) TouchDown -> MouseDown -> Absolute jitter -> TouchUp (ignored, held) -> ButtonUp (fires mouse).
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::TouchDown(1, Some(PointerKind::Touch)),
        10.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::MouseDown(t0, None), 20.).unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.95), Some(0.95), Some((1, Some(PointerKind::Touch)))),
        25.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::TouchUp(1), 30.).unwrap();
    assert_eq!(slot(&p, "log"), "");
    assert!(matches!(
        p.reload(&plan, ()).unwrap(),
        ReloadResult::Held(_)
    ));
    dispatch(&mut p, &mut at, map, InputEvent::ButtonUp(None), 40.).unwrap();
    assert_eq!(slot(&p, "log"), "1:mouse;");
    assert_eq!(p.reload(&plan, ()).unwrap(), ReloadResult::Applied(None));

    // 2) Reverse: MouseDown -> TouchDown -> Motion jitter -> ButtonUp (ignored, held) -> TouchUp (fires touch).
    let t1 = t0 + Duration::from_secs(1);
    dispatch(&mut p, &mut at, map, InputEvent::MouseDown(t1, None), 50.).unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(
            Some(0.5),
            Some(1. / 3.),
            Some((1, Some(PointerKind::Touch))),
        ),
        55.,
    )
    .unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::TouchDown(1, Some(PointerKind::Touch)),
        60.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::Motion(80., 80.), 65.).unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::ButtonUp(None), 70.).unwrap();
    assert_eq!(slot(&p, "log"), "1:mouse;");
    assert!(matches!(
        p.reload(&plan, ()).unwrap(),
        ReloadResult::Held(_)
    ));
    dispatch(&mut p, &mut at, map, InputEvent::TouchUp(1), 80.).unwrap();
    assert_eq!(slot(&p, "log"), "1:mouse;1:touch;");
    assert_eq!(p.reload(&plan, ()).unwrap(), ReloadResult::Applied(None));

    // 3) Return mouse to the button: TouchDown -> MouseDown -> ButtonUp (fires mouse; reload held until TouchUp).
    dispatch(&mut p, &mut at, map, InputEvent::Motion(-80., -80.), 85.).unwrap();
    let t2 = t1 + Duration::from_secs(1);
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::TouchDown(1, Some(PointerKind::Touch)),
        90.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::MouseDown(t2, None), 100.).unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::ButtonUp(None), 110.).unwrap();
    assert_eq!(slot(&p, "log"), "1:mouse;1:touch;1:mouse;");
    assert!(matches!(
        p.reload(&plan, ()).unwrap(),
        ReloadResult::Held(_)
    ));
    dispatch(&mut p, &mut at, map, InputEvent::TouchUp(1), 120.).unwrap();
    assert_eq!(slot(&p, "log"), "1:mouse;1:touch;1:mouse;");
    assert_eq!(p.reload(&plan, ()).unwrap(), ReloadResult::Applied(None));
}

#[test]
fn evdev_finger_lift_does_not_activate_concurrent_pen_press() {
    let (mut p, plan) = boot(
        r#"component App
  state log = ""
  action press(e: MouseEvent)
    log = `${log}${e.detail}:${e.pointerType};`
  view
    column width=200 height=120
      button "Hit" press=press testId="btn" width=200 height=80
"#,
        (200., 120.),
    );
    let map = ((200., 120.), 1.);
    let mut at = Pointer::new((100., 40.));

    // Finger (device 1) down, then Pen (device 2) down on the same button.
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::TouchDown(1, Some(PointerKind::Touch)),
        10.,
    )
    .unwrap();
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::TouchDown(2, Some(PointerKind::Pen)),
        20.,
    )
    .unwrap();
    // Finger (device 1) lifts first: must not activate the pen's press or drop pen's hold.
    dispatch(&mut p, &mut at, map, InputEvent::TouchUp(1), 30.).unwrap();
    assert_eq!(slot(&p, "log"), "");
    assert!(matches!(
        p.reload(&plan, ()).unwrap(),
        ReloadResult::Held(_)
    ));
    // Real pen (device 2) lift fires the pen press and releases replacement hold.
    dispatch(&mut p, &mut at, map, InputEvent::TouchUp(2), 40.).unwrap();
    assert_eq!(slot(&p, "log"), "1:pen;");
    assert_eq!(p.reload(&plan, ()).unwrap(), ReloadResult::Applied(None));
}

#[test]
fn active_local_touch_does_not_freeze_vnc_mouse_drag() {
    let (mut p, _) = boot(
        r#"component App
  state log = ""
  action down(e: PointerEvent)
    log = `${log}d(${round(e.clientX)},${round(e.clientY)});`
  action move(e: PointerEvent)
    log = `${log}m(${round(e.clientX)},${round(e.clientY)});`
  action up(e: PointerEvent)
    log = `${log}u(${round(e.clientX)},${round(e.clientY)});`
  view
    column width=200 height=120
      box testId="pad" width=200 height=120 pointerdown=down pointermove=move pointerup=up
"#,
        (200., 120.),
    );
    let map = ((200., 120.), 1.);
    let mut at = Pointer::new((20., 20.));
    let t0 = UNIX_EPOCH + Duration::from_secs(1);

    // Hold local finger (device 1) at (20, 20).
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::TouchDown(1, Some(PointerKind::Touch)),
        10.,
    )
    .unwrap();
    // VNC (source None) moves to (60, 48), presses, drags to (140, 72), and releases while finger stays down.
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.3), Some(0.4), None),
        20.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::MouseDown(t0, None), 21.).unwrap();
    // Local finger jitter must be ignored while VNC mouse owns the drag.
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.15), Some(0.15), Some((1, Some(PointerKind::Touch)))),
        25.,
    )
    .unwrap();
    // VNC mouse drag position MUST reach pointermove and release at the dragged coordinates.
    dispatch(
        &mut p,
        &mut at,
        map,
        InputEvent::Absolute(Some(0.7), Some(0.6), None),
        30.,
    )
    .unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::ButtonUp(None), 40.).unwrap();
    dispatch(&mut p, &mut at, map, InputEvent::TouchUp(1), 50.).unwrap();
    assert_eq!(slot(&p, "log"), "d(20,20);d(60,48);m(140,72);u(140,72);");
}
