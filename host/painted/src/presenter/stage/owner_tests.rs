//! The stage (LLP 1123): a sheet's routes
//! are owners in blocks of their own, which the sheet's handle bands.
use super::*;

/// The frame `ms` on, rendered once.
fn sample(p: &mut Presenter<()>, ms: f64) -> std::sync::Arc<Pixmap> {
    let now = p.host().now() + ms;
    p.tick(now);
    p.frame()
}

/// A pixel's colour, down the sheet's middle.
fn color(frame: &Pixmap, y: f32) -> [u8; 3] {
    let c = frame.pixel(206, y as u32).unwrap();
    [c.red(), c.green(), c.blue()]
}

#[test]
fn a_sheets_route_lies_below_its_handle_shown_and_leaving() {
    const GREEN: [u8; 3] = [0, 255, 0];
    let source = APP.replace(
        r#"text "Top of the modal" testId="form-body""#,
        r##"text "Top of the modal" testId="form-body"
            column testId="form-mark" height=20 background-color="#00ff00""##,
    );
    let mut p = phone_source(&source);
    tap(&mut p, "open-form");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    let shown = sample(&mut p, rest);
    let route = p.host().kernel().node(id(&p, "route-form")).unwrap().frame;
    assert!(near(route.y, SHEET_HANDLE), "{route:?}");
    let body = rect(&mut p, "form-body");
    assert!(near(body.1, STATUS + SHEET_HANDLE), "{body:?}");
    let mark = rect(&mut p, "form-mark");
    let below = mark.1 + mark.3 / 2.0 - STATUS;
    assert_eq!(color(&shown, STATUS + below), GREEN);
    // A frame into its exit after a Back, its kept drawing as it lay
    assert!(p.system_back(p.host().now()));
    p.run_commands(|| ());
    let leaving = sample(&mut p, 16.0);
    let top = p.stage.closing.first().unwrap().top.at(p.host.now());
    assert!(top > STATUS + 1.0, "its exit plays: {top}");
    assert_eq!(color(&leaving, top + below), GREEN, "{top}");
    assert_ne!(color(&leaving, top + below - SHEET_HANDLE), GREEN, "{top}");
}

/// The bar a stage item draws after `route`'s drawing, in the route's own
/// space, with the route's own transform: an unscaled offset to where the bar
/// lies above its border box when the bar is posed with it.
fn bar_in_route(
    items: &[Item],
    route: impl Fn(&Item) -> Option<Place>,
    inset: (f32, f32),
) -> (Transform, Transform) {
    let at = items
        .iter()
        .position(|item| route(item).is_some())
        .expect("the route");
    let posed = route(&items[at]).unwrap().at(inset);
    let bar = (items[at..].iter())
        .find_map(|item| match item {
            Item::Picture(_, ts) => Some(*ts),
            _ => None,
        })
        .expect("its bar");
    (posed, posed.invert().unwrap().pre_concat(bar))
}

/// The sheet fixture with an authored scale in and out of the route pushed
/// inside the sheet, which has a header.
fn scales_source() -> String {
    let parts = "keyframes grow\n  from scale=0.5\nkeyframes shrink\n  to scale=0.5\nstyle Scales\n  ::view-transition-new\n    animation=\"grow 400ms linear both\"\n  ::view-transition-old\n    animation=\"shrink 400ms linear both\"\ncomponent App";
    (APP.replace("component App", parts)).replace(
        r#"testId="route-settings" position="absolute" inset=0
            text "Settings, inside the sheet""#,
        r#"class=Scales testId="route-settings" position="absolute" inset=0
            header
              text "Settings" role="heading"
            text "Settings, inside the sheet""#,
    )
}

/// While an authored part scales a route into and out of a sheet, it is posed
/// about its settled border box's centre, and its bar keeps its place above
/// that border box, posed with it.
#[test]
fn a_scaled_route_in_a_sheet_keeps_its_bar() {
    let source = scales_source();
    let mut p = phone_source(&source);
    tap(&mut p, "open-info");
    after(&mut p, 1000.0);
    tap(&mut p, "open-settings");
    after(&mut p, 200.0);
    let view = id(&p, "route-settings");
    let frame = p.host().kernel().node(view).unwrap().frame;
    let inset = (frame.x, frame.y);
    let live = |item: &Item| match item {
        Item::Route { id, place, .. } if *id == view => Some(*place),
        _ => None,
    };
    let (posed, bar) = bar_in_route(&p.brush.stage.sheets, live, inset);
    assert!(posed.sx < 0.99, "the part scales it: {posed:?}");
    // Its centre stays where it rests
    let Place::Block { origin, .. } = live(
        p.brush
            .stage
            .sheets
            .iter()
            .find(|i| live(i).is_some())
            .unwrap(),
    )
    .unwrap() else {
        unreachable!()
    };
    let (cx, cy) = (frame.width / 2.0, frame.height / 2.0);
    let map = |ts: Transform, (x, y): (f32, f32)| {
        (ts.sx * x + ts.kx * y + ts.tx, ts.ky * x + ts.sy * y + ts.ty)
    };
    let (at, rest) = (
        map(posed, (cx, cy)),
        map(origin, (inset.0 + cx, inset.1 + cy)),
    );
    assert!(near(at.0, rest.0) && near(at.1, rest.1), "{at:?} {rest:?}");
    let (dx, dy) = (-inset.0, SHEET_HANDLE - inset.1);
    let placed = |own: Transform| {
        (own.sx - 1.0).abs() < 1e-3
            && (own.sy - 1.0).abs() < 1e-3
            && near(own.tx, dx)
            && near(own.ty, dy)
    };
    assert!(placed(bar), "arriving: {bar:?} against {dx} {dy}");
    // Its exit, played from its kept drawing, keeps its bar too and is posed about the border box it was drawn with:
    // a reader's fling settles the sheet at its tallest detent, one frame lays the route out taller, and Back follows
    after(&mut p, 1000.0);
    let before = p.host().kernel().node(view).unwrap().frame.height;
    let (modal, [top, highest, _]) = p.nested_sheet_bounds().unwrap();
    let (half, now) = ((top + highest) / 2.0, p.host().now());
    p.reader_sheet_drag(modal, half, None, now);
    p.reader_sheet_drag(modal, half, Some(-1000.0), now);
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let drawn = p.host().kernel().node(view).unwrap().frame;
    assert!(drawn.height > before + 1.0, "{before} to {drawn:?}");
    let key = p.host().kernel().node(view).unwrap().key;
    assert!(p.system_back(p.host().now()));
    p.run_commands(|| ());
    after(&mut p, 200.0);
    let kept = |item: &Item| match item {
        Item::Taped(k, place) if *k == key => Some(*place),
        _ => None,
    };
    let inset = p.brush.kept_in_block(key).unwrap();
    let (posed, bar) = bar_in_route(&p.brush.stage.sheets, kept, inset);
    assert!(posed.sx < 0.99, "the part scales it: {posed:?}");
    assert!(placed(bar), "leaving: {bar:?} against {dx} {dy}");
    let (w, h) = (drawn.width, drawn.height);
    let Some(Place::Block { origin, .. }) = p.brush.stage.sheets.iter().find_map(kept) else {
        unreachable!()
    };
    let (at, rest) = (
        map(posed, (w / 2.0, h / 2.0)),
        map(origin, (inset.0 + w / 2.0, inset.1 + h / 2.0)),
    );
    assert!(near(at.0, rest.0) && near(at.1, rest.1), "{at:?} {rest:?}");
}

/// A route pushed into a sheet and popped before it is drawn has no bar of
/// its own to leave with, and takes none of the route beneath it.
#[test]
fn a_route_popped_before_it_is_drawn_takes_no_other_routes_bar() {
    let parts = "keyframes shrink\n  to scale=0.5\nstyle Shrinks\n  ::view-transition-old\n    animation=\"shrink 400ms linear both\"\ncomponent App";
    let source = APP
        .replace("component App", parts)
        .replace(
            r#"testId="route-info" position="absolute" inset=0
            text "About" testId="info-body""#,
            r#"testId="route-info" position="absolute" inset=0
            header
              text "About" role="heading"
            text "About" testId="info-body""#,
        )
        .replace(
            r#"testId="route-settings" position="absolute" inset=0
            text "Settings, inside the sheet""#,
            r#"class=Shrinks testId="route-settings" position="absolute" inset=0
            header
              text "Settings" role="heading"
            text "Settings, inside the sheet""#,
        );
    let mut p = phone_source(&source);
    tap(&mut p, "open-info");
    after(&mut p, 1000.0);
    assert!(
        p.stage.sheets[0].bar.is_some(),
        "the sheet's own route's bar"
    );
    tap(&mut p, "open-settings");
    assert!(p.system_back(p.host().now()));
    p.run_commands(|| ());
    let shift = p.stage.shift.as_ref().expect("its exit plays");
    assert!(shift.bar.is_none());
}

/// A sheet that closes right after a pop inside it, with no frame between,
/// slides out with no bar: its last bar picture is of the route the pop took.
#[test]
fn a_sheet_closing_after_a_pop_takes_no_other_routes_bar() {
    let source = APP
        .replace(
            r#"testId="route-info" position="absolute" inset=0
            text "About" testId="info-body""#,
            r#"testId="route-info" position="absolute" inset=0
            header
              text "About" role="heading"
            text "About" testId="info-body""#,
        )
        .replace(
            r#"testId="route-settings" position="absolute" inset=0
            text "Settings, inside the sheet""#,
            r#"testId="route-settings" position="absolute" inset=0
            header
              text "Settings" role="heading"
            text "Settings, inside the sheet""#,
        );
    let mut p = phone_source(&source);
    tap(&mut p, "open-info");
    after(&mut p, 1000.0);
    // A frame during the push, which keeps both routes' drawings and pictures the pushed route's bar
    tap(&mut p, "open-settings");
    after(&mut p, 200.0);
    for _ in 0..2 {
        assert!(p.system_back(p.host().now()));
        p.run_commands(|| ());
    }
    let closing = p.stage.closing.first().expect("the sheet slides out");
    assert!(closing.bar.is_none());
}

/// A predictive Back previews an authored exit about the route's border box
/// as it is laid out now: begun before the first frame at a new detent, which
/// reads the part before it lays the route out taller.
#[test]
fn a_previewed_exit_in_a_sheet_turns_about_the_route_as_laid_out() {
    let mut p = phone_source(&scales_source());
    tap(&mut p, "open-info");
    after(&mut p, 1000.0);
    tap(&mut p, "open-settings");
    after(&mut p, 1000.0);
    let view = id(&p, "route-settings");
    let before = p.host().kernel().node(view).unwrap().frame.height;
    let (modal, [top, highest, _]) = p.nested_sheet_bounds().unwrap();
    let (half, now) = ((top + highest) / 2.0, p.host().now());
    p.reader_sheet_drag(modal, half, None, now);
    p.reader_sheet_drag(modal, half, Some(-1000.0), now);
    let rest = p.stage_settles_at().unwrap();
    p.tick(rest);
    assert!(p.back_progress(0, 0.0, 0, rest));
    assert!(p.back_progress(1, 0.5, 0, rest));
    p.frame();
    let frame = p.host().kernel().node(view).unwrap().frame;
    assert!(frame.height > before + 1.0, "{before} to {frame:?}");
    let items = &p.brush.stage.sheets;
    let place = (items.iter())
        .find_map(|item| match item {
            Item::Route { id, place, .. } if *id == view => Some(*place),
            _ => None,
        })
        .expect("the previewed route");
    let Place::Block { origin, .. } = place else {
        unreachable!()
    };
    let inset = (frame.x, frame.y);
    let posed = place.at(inset);
    assert!(posed.sx < 0.99, "the preview scales it: {posed:?}");
    let map = |ts: Transform, (x, y): (f32, f32)| {
        (ts.sx * x + ts.kx * y + ts.tx, ts.ky * x + ts.sy * y + ts.ty)
    };
    let centre = (frame.width / 2.0, frame.height / 2.0);
    let (at, rest) = (
        map(posed, centre),
        map(origin, (inset.0 + centre.0, inset.1 + centre.1)),
    );
    assert!(near(at.0, rest.0) && near(at.1, rest.1), "{at:?} {rest:?}");
}

/// A sheet that fits its content, a box `height` tall, over a horizontal fold at 300 to 312 points down the window.
fn folded(height: &str) -> Presenter<()> {
    folded_at(height, "fit-content")
}

/// `folded`, its sheet's stops `detent`.
fn folded_at(height: &str, detent: &str) -> Presenter<()> {
    let source = format!(
        r##"routes nav
  home "/"
    fitted "/fitted"
component App
  action open(url: string)
    nav = push(nav, url)
  action back
    nav = back(nav)
  view
    main navigationKey=`${{top(nav).id}}` navigationBack="back" viewport-fit="cover" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${{e.id}}` position="absolute" inset=0
            button press=open("/fitted") testId="open" height=40
              text "Open"
        if e.name == "fitted"
          column navigationKey=`${{e.id}}` navigationPresentation="modal" navigationDetent="{detent}" testId="route-fitted" position="absolute" inset=0
            column testId="fitted-body" flex-shrink=0 height="{height}"
"##
    );
    let mut p = phone_source(&source);
    let kernel = p.host.runner_mut().kernel_mut();
    let (w, h) = (WINDOW.size.0, WINDOW.size.1);
    let rows = vec![
        exact_kernel::Rect {
            x: 0.,
            y: 0.,
            width: w,
            height: 300.,
        },
        exact_kernel::Rect {
            x: 0.,
            y: 312.,
            width: w,
            height: h - 312.,
        },
    ];
    kernel.set_segments(1, 2, rows).unwrap();
    p.frame();
    p
}

/// The sheet's route's laid-out frame and the height of the upper segment its update reports, if any.
fn fitted(p: &Presenter<()>) -> (exact_kernel::Frame, f32, Option<f32>) {
    let kernel = p.host().kernel();
    let body = kernel.node(id(p, "fitted-body")).unwrap().frame;
    let route = id(p, "route-fitted");
    let upper = (p.owner_updates().into_iter())
        .find(|(v, _)| *v == route)
        .and_then(|(_, u)| u.segments)
        .map(|g| g.rects[0].height);
    (kernel.node(route).unwrap().frame, body.height, upper)
}

/// @ref LLP 1123 D7, V7 — a fitted sheet whose content reads its own upper segment settles where the content and the
/// allocation agree, from its first frame: its body is 660 points plus half the segment it reports
#[test]
fn a_fitted_sheet_over_a_fold_settles_where_its_content_and_allocation_agree() {
    let mut p = folded("calc(660px + var(--exact-viewport-segment-height-0-0, 0px) * 0.5)");
    tap(&mut p, "open");
    p.frame();
    let (first, body, upper) = fitted(&p);
    let upper = upper.expect("the sheet lies across the fold");
    assert!(near(body, 660.0 + upper * 0.5), "{body} {upper}");
    assert!(
        near(first.height, body),
        "the route holds its body: {first:?} {body}"
    );
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let (rested, body_rested, upper_rested) = fitted(&p);
    assert_eq!((first.height, body), (rested.height, body_rested));
    assert_eq!(Some(upper), upper_rested);
}

/// @ref LLP 1123 D6, D7 — a fitted sheet whose content has no fixed point (its body is its upper segment's height
/// while it crosses the fold, 2000 points once it does not) ends its fit unsettled: the stage shows the last candidate
/// laid out, below the fold, and the kernel lists the route until the sheet goes. That candidate decides the stops too:
/// shorter than `medium`, it drops it, which the 2000 points measured under it would keep
#[test]
fn a_fitted_sheet_with_no_fixed_point_ends_unsettled_until_it_goes() {
    let mut p = folded_at(
        "var(--exact-viewport-segment-height-0-0, 2000px)",
        "medium fit-content",
    );
    tap(&mut p, "open");
    p.frame();
    let route = id(&p, "route-fitted");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let (_, (_, top, _, height)) = p.top_sheet().unwrap();
    let (_, body, upper) = fitted(&p);
    assert!(top > 312.0, "below the fold: {top} {height}");
    assert_eq!((body, upper), (2000.0, None));
    assert!(p.host().kernel().safe_area_unsettled().contains(&route));
    assert!(p.system_back(p.host().now()));
    p.run_commands(|| ());
    p.frame();
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
}

/// @ref LLP 1123 D7, D16, V7 — a `fit-content large` sheet dragged between its stops with no commit: at every drawn
/// step its route's block, band and segments are its allocation's, and the window map follows the drawn step; let go
/// where it started, it keeps its fitted stop
#[test]
fn a_fitted_sheet_dragged_with_no_commit_keeps_its_allocation_and_its_stop() {
    let mut p = folded_at("200px", "fit-content large");
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let route = id(&p, "route-fitted");
    let (_, (_, rested, _, _)) = p.top_sheet().unwrap();
    let t = p.host().now() + 10.0;
    p.pointer_down(206.0, rested + 10.0, t).unwrap();
    // Past the drag's slop
    p.pointer_move(206.0, rested - 10.0, t + 10.0).unwrap();
    // Up, across the fold's top at 300, and back down, each within the stops
    for (i, finger) in [430.0, 270.0, 530.0].into_iter().enumerate() {
        p.pointer_move(206.0, finger, t + 20.0 * (i as f64 + 2.0))
            .unwrap();
        p.frame();
        let (_, (_, top, _, height)) = p.top_sheet().unwrap();
        let update = (p.owner_updates().into_iter())
            .find(|(v, _)| *v == route)
            .map(|(_, u)| u)
            .unwrap();
        let band = update.band.unwrap();
        assert_eq!(band, [48.0, 0.0, 24.0, 0.0]);
        let frame = p.host().kernel().node(route).unwrap().frame;
        assert!(
            near(frame.height, height - band[0] - band[2]),
            "{frame:?} {height}"
        );
        let upper = update.segments.map(|g| g.rects[0].height);
        assert_eq!(upper, (top < 300.0).then_some(300.0 - top), "at {top}");
        // The body, 48 points below the sheet's top and 200 tall, takes a press where it is drawn
        let body = id(&p, "fitted-body");
        let hits: Vec<bool> = [44.0, 52.0, 244.0, 252.0]
            .map(|y| p.hit(206.0, top + y) == Some(body))
            .into();
        assert_eq!(hits, [false, true, true, false], "at {top}");
    }
    // Back where it started, held there so the release is no flick: the finger leads the sheet by the slop
    p.pointer_move(206.0, rested - 10.0, t + 300.0).unwrap();
    p.pointer_move(206.0, rested - 10.0, t + 600.0).unwrap();
    p.pointer_up(206.0, rested - 10.0, t + 620.0).unwrap();
    after(&mut p, 1000.0);
    let (_, (_, top, _, _)) = p.top_sheet().unwrap();
    assert!(near(top, rested), "{top} {rested}");
    assert!(near(
        p.host().kernel().node(route).unwrap().frame.height,
        200.0
    ));
}

/// @ref LLP 1123 D7, D16 — at its fitted stop a sheet's block is at most its maximum, so it is no height container and
/// a body of `50cqh` resolves against what lies further out, here the viewport, as it would wherever the sheet stood
#[test]
fn a_container_height_unit_in_a_fitted_sheet_looks_further_out() {
    let mut p = folded("50cqh");
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let (_, body, _) = fitted(&p);
    assert!(near(body, WINDOW.size.1 * 0.5), "{body}");
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
}

/// @ref LLP 1123 D7 — an open fitted sheet whose content grows fits again and rests at the new value
#[test]
fn a_fitted_sheet_whose_content_grows_fits_again() {
    let mut p = phone_source(
        r##"routes nav
  home "/"
    fitted "/fitted"
component App
  state tall = false
  action open(url: string)
    nav = push(nav, url)
  action back
    nav = back(nav)
  action grow
    tall = true
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" viewport-fit="cover" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` position="absolute" inset=0
            button press=open("/fitted") testId="open" height=40
              text "Open"
        if e.name == "fitted"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent="fit-content" testId="route-fitted" position="absolute" inset=0
            button press=grow testId="grow" height=40 flex-shrink=0
              text "Grow"
            column testId="fitted-body" flex-shrink=0 height=(tall ? 400 : 200)
"##,
    );
    p.frame();
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let (_, (_, short, _, _)) = p.top_sheet().unwrap();
    tap(&mut p, "grow");
    p.frame();
    after(&mut p, 1000.0);
    let (_, (_, tall, _, height)) = p.top_sheet().unwrap();
    let route = id(&p, "route-fitted");
    assert!(near(short - tall, 200.0), "{short} {tall}");
    assert!(
        near(p.host().kernel().node(route).unwrap().frame.height, 440.0),
        "{height}"
    );
}

/// @ref LLP 1123 D7 — a press inside a fitted sheet that has not moved past the drag's slop leaves it at its fitted
/// stop: its block stays at most its maximum, so a `50cqh` body still looks past it
#[test]
fn a_press_inside_a_fitted_sheet_keeps_its_block() {
    let mut p = folded("50cqh");
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let (_, (_, top, _, _)) = p.top_sheet().unwrap();
    let t = p.host().now() + 10.0;
    p.pointer_down(206.0, top + 100.0, t).unwrap();
    p.frame();
    let (_, body, _) = fitted(&p);
    assert!(near(body, WINDOW.size.1 * 0.5), "{body}");
    p.pointer_up(206.0, top + 100.0, t + 50.0).unwrap();
}

/// @ref LLP 1123 D7 — raising the keyboard while a fitted sheet is gliding into place snaps it above the keys at its
/// fitted height (ending its entrance glide cleanly) without introducing a spurious `medium` stop, and dismissing the
/// keyboard returns it over the foot
#[test]
fn a_fitted_sheet_settles_above_a_keyboard_raised_during_its_entrance() {
    let mut p = folded_at("200px", "medium fit-content");
    tap(&mut p, "open");
    after(&mut p, 16.0);
    assert!(
        p.stage.sheets[0].top.moving(p.host().now()),
        "mid-entrance before keyboard"
    );
    assert_eq!(p.set_window(keyboard(300.0)), None);
    p.frame();
    assert!(
        p.stage.sheets[0].entrance.is_none() && !p.stage.sheets[0].top.moving(p.host().now()),
        "the keyboard snap ended the entrance glide"
    );
    let (_, (_, top, _, height)) = p.top_sheet().unwrap();
    let route = id(&p, "route-fitted");
    let frame = p.host().kernel().node(route).unwrap().frame;
    assert!(near(frame.height, 200.0), "{frame:?}");
    assert!(near(height, SHEET_HANDLE + 200.0), "{height}");
    assert!(near(top + height, H - 300.0), "{top} + {height}");
    assert_eq!(p.stage.sheets[0].words, vec![vec!["fit-content"]]);
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
    // Lowering the keyboard restores the resting height over the foot
    assert_eq!(p.set_window(WINDOW), None);
    p.frame();
    let (_, (_, rested, _, rested_h)) = p.top_sheet().unwrap();
    assert!(near(rested_h, SHEET_HANDLE + 200.0 + FOOT), "{rested_h}");
    assert!(near(rested + rested_h, H), "{rested} + {rested_h}");
}

/// @ref LLP 1123 D7, D16 — a fitted sheet's update reports the final keyboard the stage placed
/// it against, never mid-dismissal progress over a sheet already resting at its no-keyboard stop
#[test]
fn a_fitted_sheet_keeps_its_content_height_through_keyboard_dismissal_progress() {
    let mut p = folded_at("200px", "fit-content");
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    assert_eq!(p.set_window(keyboard(300.0)), None);
    p.frame();
    // Dismissing the keyboard snaps the sheet back to its no-keyboard rest while Android reports
    // intermediate keyboard heights through `set_keyboard_progress`; the content root stays 200
    // and no fitted transaction re-runs during keyboard animation ticks.
    assert_eq!(p.set_window(WINDOW), None);
    p.frame();
    let before_measured = p.stage.sheets[0].measured;
    for progress in [240.0, 160.0, 80.0, 0.0] {
        p.set_keyboard_progress(Some(progress));
        p.frame();
        assert_eq!(
            p.stage.sheets[0].measured, before_measured,
            "progress {progress}: keyboard animation must not re-run fitted measurement"
        );
        let route = id(&p, "route-fitted");
        let frame = p.host().kernel().node(route).unwrap().frame;
        assert!(
            near(frame.height, 200.0),
            "progress {progress}: route height squeezed to {frame:?}"
        );
        assert!(p.host().kernel().safe_area_unsettled().is_empty());
    }
}

/// @ref LLP 1123 D7, V7 — a pushed route that becomes a fitted sheet at the same width drops
/// the page's geometry while it waits and takes the sheet's own block, band and segments from
/// its first frame as a sheet
#[test]
fn a_pushed_route_that_becomes_a_fitted_sheet_takes_the_sheets_own_geometry() {
    let source = r##"routes nav
  home "/"
    item "/item"
component App
  state modal = false
  action open(url: string)
    nav = push(nav, url)
  action back
    nav = back(nav)
  action promote
    modal = true
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" viewport-fit="cover" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` position="absolute" inset=0
            button press=open("/item") testId="open" height=40
              text "Open"
        if e.name == "item"
          column navigationKey=`${e.id}` navigationPresentation=(modal ? "modal" : "push") navigationDetent=(modal ? "fit-content" : "large") testId="route-fitted" position="absolute" inset=0
            button press=promote testId="promote" height=40 flex-shrink=0
              text "Promote"
            column testId="fitted-body" flex-shrink=0 height="calc(620px + var(--exact-viewport-segment-height-0-0, 0px) * 0.5)"
"##;
    let mut p = phone_source(source);
    let kernel = p.host.runner_mut().kernel_mut();
    let (w, h) = (WINDOW.size.0, WINDOW.size.1);
    let rows = vec![
        exact_kernel::Rect {
            x: 0.,
            y: 0.,
            width: w,
            height: 300.,
        },
        exact_kernel::Rect {
            x: 0.,
            y: 312.,
            width: w,
            height: h - 312.,
        },
    ];
    kernel.set_segments(1, 2, rows).unwrap();
    p.frame();
    tap(&mut p, "open");
    p.frame();
    assert!(p.top_sheet().is_none(), "starts as a pushed page route");
    let (_, page_body, page_upper) = fitted(&p);
    assert_eq!(page_upper, Some(300.0));
    assert!(near(page_body, 620.0 + 300.0 * 0.5), "{page_body}");
    // Promoting the pushed route to a fitted modal sheet at the same width drops the page's
    // 300-point upper segment and settles in its sheet allocation on the first frame as a sheet.
    tap(&mut p, "promote");
    p.frame();
    assert!(p.top_sheet().is_some());
    let (first, body, upper) = fitted(&p);
    let upper = upper.expect("sheet lies across the horizontal fold");
    assert!(
        upper < 300.0,
        "must use the sheet's upper segment, not the page's: {upper}"
    );
    assert!(near(body, 620.0 + upper * 0.5), "{body} {upper}");
    assert!(
        near(first.height, 40.0 + body),
        "route holds its button + body: {first:?} {body}"
    );
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
}

/// @ref LLP 1123 D7 — a shell without bars (desktop) presents no fitted bottom sheet: the modal keeps its page box,
/// leaves `exactSafeAreaUnsettled()` empty, and a route pushed inside it takes a block at that box's origin
#[test]
fn a_fitted_modal_on_a_desktop_shell_takes_no_sheet_fit_and_places_its_pushed_route() {
    let source = r##"routes nav
  home "/"
    fitted "/fitted"
      inner "/fitted/inner"
component App
  action open(url: string)
    nav = push(nav, url)
  action back
    nav = back(nav)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" viewport-fit="cover" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` position="absolute" inset=0
            button press=open("/fitted") testId="open" height=40
              text "Open"
        if e.name == "fitted"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent="fit-content" testId="route-fitted" position="absolute" top=40 left=20 width=320 height=240
            button press=open("/fitted/inner") testId="open-inner" height=40
              text "Inner"
        if e.name == "inner"
          column navigationKey=`${e.id}` testId="route-inner" position="absolute" inset=0
            text "Inside" testId="inner-body"
"##;
    let mut p = boot_source(source);
    p.frame();
    assert!(!p.stage_presents());
    tap(&mut p, "open");
    p.frame();
    assert!(p.top_sheet().is_none());
    let modal = id(&p, "route-fitted");
    assert_eq!(p.host().kernel().host_block(modal), None);
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
    tap(&mut p, "open-inner");
    p.frame();
    let inner = id(&p, "route-inner");
    let block = p.host().kernel().host_block(inner).expect("inner block");
    assert_eq!(
        (block.width, block.height),
        (
            exact_kernel::BlockAxis::Is(320.0),
            exact_kernel::BlockAxis::Is(240.0)
        )
    );
    let modal_key = p.host().kernel().node(modal).unwrap().key;
    assert_eq!(p.sheet_block_origin(modal_key), Some((20.0, 40.0)));
}

/// @ref LLP 1123 D7 — a full-size fitted sheet whose clearance depends on whether it reaches the status bar settles
/// below the status bar when short (0 top overlap, rounded corners) and flush at y = 0 when tall enough to enter it
/// (full status-bar overlap, square corners)
#[test]
fn a_full_size_fitted_sheet_clears_the_status_bar_only_where_it_reaches_it() {
    let source = r##"routes nav
  home "/"
    full "/full"
component App
  state tall = false
  action open(url: string)
    nav = push(nav, url)
  action back
    nav = back(nav)
  action grow
    tall = true
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" viewport-fit="cover" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` position="absolute" inset=0
            button press=open("/full") testId="open" height=40
              text "Open"
        if e.name == "full"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent="fit-content" navigationFullSizeContent="true" navigationGrabber="hidden" testId="route-full" position="absolute" inset=0
            button press=grow testId="grow" height=40 flex-shrink=0
              text "Grow"
            column testId="full-body" flex-shrink=0 height=(tall ? 810 : 780)
"##;
    let mut p = phone_source(source);
    p.frame();
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    // 40 + 780 = 820, plus 24 foot = 844 -> top 72 > 52 status bar: 0 overlap, rounded corners
    let (_, (_, top, _, height)) = p.top_sheet().unwrap();
    let route = id(&p, "route-full");
    assert!(near(top, H - 820.0 - FOOT), "{top} {height}");
    assert!(near(p.stage.sheets[0].top_inset, 0.0));
    assert_eq!(
        p.stage.sheets[0].corners,
        [SHEET_CORNER, SHEET_CORNER, 0.0, 0.0]
    );
    assert!(near(p.host().kernel().node(route).unwrap().frame.y, 0.0));
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
    // Growing to 40 + 810 = 850 enters the 52-point status bar (850 + 24 = 874 -> top 42 < 52), whose overlap pushes
    // the sheet flush to y = 0 with full status-bar clearance and square corners
    tap(&mut p, "grow");
    p.frame();
    after(&mut p, 1000.0);
    let (_, (_, top, _, height)) = p.top_sheet().unwrap();
    assert!(near(top, 0.0) && near(height, H), "{top} {height}");
    assert!(near(p.stage.sheets[0].top_inset, STATUS));
    assert_eq!(p.stage.sheets[0].corners, [0.0, 0.0, 0.0, 0.0]);
    assert!(near(p.host().kernel().node(route).unwrap().frame.y, STATUS));
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
}

/// @ref LLP 1123 D7 — a fitted sheet that refits to the same value with no carried state does not leave a dangling
/// start round on the owner to poison a later layout's solve
#[test]
fn a_fitted_sheet_refitting_to_the_same_value_leaves_no_dangling_start() {
    let source = r##"routes nav
  home "/"
    fitted "/fitted"
component App
  state count = 0
  state read = false
  action open(url: string)
    nav = push(nav, url)
  action back
    nav = back(nav)
  action bump
    count = count + 1
  action addReader
    read = true
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" viewport-fit="cover" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` position="absolute" inset=0
            button press=open("/fitted") testId="open" height=40
              text "Open"
        if e.name == "fitted"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent="fit-content" testId="route-fitted" position="absolute" inset=0
            button press=bump testId="bump" height=40 flex-shrink=0
              text `Count ${count}`
            button press=addReader testId="add-reader" height=40 flex-shrink=0
              text "Read"
            if read
              column testId="reader" height="calc(40px + var(--exact-layout-margins-inset-top))" flex-shrink=0
            column testId="fitted-body" height=120 flex-shrink=0
"##;
    let mut p = phone_source(source);
    p.frame();
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    // An unrelated text edit triggers a refit that lands on the same height with an empty carry
    tap(&mut p, "bump");
    p.frame();
    assert_eq!(
        p.host().kernel().pending_fit_starts(),
        0,
        "an empty carry leaves no dangling start round"
    );
    // Adding an observation reader on a later commit still gets a clean solve and settles
    tap(&mut p, "add-reader");
    p.frame();
    after(&mut p, 1000.0);
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
    assert!(near(
        p.host()
            .kernel()
            .node(id(&p, "reader"))
            .unwrap()
            .frame
            .height,
        40.0
    ));
}

/// @ref LLP 1123 D7 — `place_sheets` stages owner updates before adopting the trial's carry so the band update does
/// not wipe the adopted reader inputs and force a re-solve on publication
#[test]
fn a_fitted_sheet_adopts_its_trial_inputs_after_stage_owners() {
    let source = r##"routes nav
  home "/"
    fitted "/fitted"
component App
  action open(url: string)
    nav = push(nav, url)
  action back
    nav = back(nav)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" viewport-fit="cover" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` position="absolute" inset=0
            button press=open("/fitted") testId="open" height=40
              text "Open"
        if e.name == "fitted"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent="fit-content" testId="route-fitted" position="absolute" inset=0
            row align-items="baseline" flex-shrink=0
              column testId="taker" -exact-safe-area-ignore="container top" padding-top=16 height=10 width=60 flex-shrink=0
              column height=20 width=60 flex-shrink=0
"##;
    let mut p = phone_source(source);
    p.frame();
    p.stage.adopted_rounds = usize::MAX;
    p.stage.adopted_measured = 0;
    tap(&mut p, "open");
    p.frame();
    assert!(
        p.stage.adopted_measured >= 1,
        "adopted taker measurements must survive stage_owners into publication layout"
    );
    assert_eq!(
        p.stage.adopted_rounds, 0,
        "adopted trial inputs settle on publication without re-solving"
    );
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
    let taker = p.host().kernel().node(id(&p, "taker")).unwrap().frame;
    assert!(near(taker.height, 10.0 + 16.0 + SHEET_HANDLE), "{taker:?}");
}

/// @ref LLP 1123 D7 — a refit while a `fit-content large` sheet rests at `large` drops its carry on that pass rather
/// than leaking its start round into a later drag back to `fit-content`
#[test]
fn a_refit_away_from_the_fitted_stop_drops_its_carry() {
    let source = r##"routes nav
  home "/"
    fitted "/fitted"
component App
  state tall = false
  action open(url: string)
    nav = push(nav, url)
  action back
    nav = back(nav)
  action grow
    tall = true
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" viewport-fit="cover" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` position="absolute" inset=0
            button press=open("/fitted") testId="open" height=40
              text "Open"
        if e.name == "fitted"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent="fit-content large" testId="route-fitted" position="absolute" inset=0
            button press=grow testId="grow" height=40 flex-shrink=0
              text "Grow"
            column testId="taker" -exact-safe-area-ignore="container top" padding-top="var(--exact-layout-margins-inset-top)" height=(tall ? 300 : 180) flex-shrink=0
"##;
    let mut p = phone_source(source);
    p.frame();
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    // Drag the sheet to `large` and let it settle there
    let (modal, [top, highest, _]) = p.nested_sheet_bounds().unwrap();
    let now = p.host().now();
    p.reader_sheet_drag(modal, (top + highest) / 2.0, None, now);
    p.reader_sheet_drag(modal, highest, Some(-1000.0), now);
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    assert_eq!(p.stage.sheets[0].words[p.stage.sheets[0].at], vec!["large"]);
    // Refitting while resting at `large` must drop its carry immediately
    tap(&mut p, "grow");
    p.frame();
    assert!(
        p.stage.sheets[0].carry.is_none(),
        "carry from refit at large is dropped"
    );
    assert_eq!(p.host().kernel().pending_fit_starts(), 0);
    // Returning to `fit-content` lands at the updated height with no stale start
    let (modal, [_, highest, _]) = p.nested_sheet_bounds().unwrap();
    let fitted_top = p.viewport.1 - p.stage.sheets[0].heights[0];
    let now = p.host().now();
    p.reader_sheet_drag(modal, (highest + fitted_top) / 2.0, None, now);
    p.reader_sheet_drag(modal, fitted_top, Some(0.0), now);
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    assert_eq!(
        p.stage.sheets[0].words[p.stage.sheets[0].at],
        vec!["fit-content"]
    );
    assert_eq!(p.host().kernel().pending_fit_starts(), 0);
    let (_, (_, _, _, h)) = p.top_sheet().unwrap();
    assert!(near(h, SHEET_HANDLE + 40.0 + 300.0 + FOOT), "{h}");
}

/// @ref LLP 1123 D7, V4 — a percentage-height root in a fitted sheet resolves against the no-keyboard maximum
/// content-root height in measure and live layout alike: a 50% root keeps its height with the keyboard up, while an
/// 80% root caps at the sheet's height above the keys and restores when the keys dismiss
#[test]
fn a_percentage_root_in_a_fitted_sheet_keeps_its_value_with_the_keyboard_up() {
    let pct_source = |pct: &str| {
        format!(
            r##"routes nav
  home "/"
    fitted "/fitted"
component App
  action open(url: string)
    nav = push(nav, url)
  action back
    nav = back(nav)
  view
    main navigationKey=`${{top(nav).id}}` navigationBack="back" viewport-fit="cover" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${{e.id}}` position="absolute" inset=0
            button press=open("/fitted") testId="open" height=40
              text "Open"
        if e.name == "fitted"
          column navigationKey=`${{e.id}}` navigationPresentation="modal" navigationDetent="fit-content" testId="route-fitted" position="absolute" inset=0 height="{pct}"
            text "Percent"
"##
        )
    };
    let max_content = H - STATUS - SHEET_HANDLE - FOOT; // 792
                                                        // 50% (396) fits above the 300-point keyboard (tallest 564, content room 516)
    let mut p = phone_source(&pct_source("50%"));
    p.frame();
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let route = id(&p, "route-fitted");
    let down = p.host().kernel().node(route).unwrap().frame.height;
    assert!(near(down, max_content * 0.5), "{down}");
    assert_eq!(p.set_window(keyboard(300.0)), None);
    p.frame();
    let up = p.host().kernel().node(route).unwrap().frame.height;
    assert!(near(up, down), "50% root unchanged by keys: {up} vs {down}");
    let (_, (_, _, _, sheet_h)) = p.top_sheet().unwrap();
    assert!(near(sheet_h, SHEET_HANDLE + down), "{sheet_h}");
    let occ = p.host().kernel().keyboard_facts(route).unwrap().occupancy[3];
    assert!(near(occ, 0.0), "lifted sheet has zero occupancy: {occ}");
    // 80% (633.6) exceeds the 516-point room above the 300-point keys, caps at 516, and restores on dismissal
    let mut p = phone_source(&pct_source("80%"));
    p.frame();
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let route = id(&p, "route-fitted");
    let down = p.host().kernel().node(route).unwrap().frame.height;
    assert!(near(down, max_content * 0.8), "{down}");
    assert_eq!(p.set_window(keyboard(300.0)), None);
    p.frame();
    let up = p.host().kernel().node(route).unwrap().frame.height;
    let room_above_keys = (H - 300.0 - STATUS) - SHEET_HANDLE; // 516
    assert!(near(up, room_above_keys), "capped above keys: {up}");
    assert_eq!(p.set_window(WINDOW), None);
    p.frame();
    let back = p.host().kernel().node(route).unwrap().frame.height;
    assert!(near(back, down), "restored on dismissal: {back} vs {down}");
}

/// @ref LLP 1123 D7 — a fitted sheet hitting a fractional platform maximum publishes that exact allocation height
/// rather than rounding away from the candidate the fit accepted
#[test]
fn a_fitted_sheet_at_a_fractional_maximum_matches_its_accepted_candidate() {
    let mut p = folded("1000px");
    let frac = Window {
        size: (412.0, 916.0 + 2.0 / 3.0),
        ..WINDOW
    };
    assert_eq!(p.set_window(frac), None);
    p.frame();
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let tallest = frac.size.1 - STATUS;
    let modal = p.stage.sheets[0].modal;
    let allocated = p.sheet_allocation(modal).unwrap();
    assert!(
        (allocated - tallest).abs() < 1e-3,
        "exact fractional max {allocated} vs {tallest}"
    );
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
}

/// @ref LLP 1123 D7 — two stacked fitted sheets settle and publish independently, and dismissing the top sheet leaves
/// the outer sheet settled at its own height
#[test]
fn two_stacked_fitted_sheets_settle_independently() {
    let source = r##"routes nav
  home "/"
    outer "/outer"
      inner "/outer/inner"
component App
  action open(url: string)
    nav = push(nav, url)
  action back
    nav = back(nav)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" viewport-fit="cover" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` position="absolute" inset=0
            button press=open("/outer") testId="open-outer" height=40
              text "Outer"
        if e.name == "outer"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent="fit-content" testId="route-outer" position="absolute" inset=0
            button press=open("/outer/inner") testId="open-inner" height=40 flex-shrink=0
              text "Inner"
            column height=160 flex-shrink=0
        if e.name == "inner"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent="fit-content" testId="route-inner" position="absolute" inset=0
            column -exact-safe-area-ignore="container top" padding-top="var(--exact-layout-margins-inset-top)" height=320 flex-shrink=0
"##;
    let mut p = phone_source(source);
    p.frame();
    tap(&mut p, "open-outer");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let (_, (_, _, _, outer_h)) = p.top_sheet().unwrap();
    assert!(near(outer_h, SHEET_HANDLE + 200.0 + FOOT), "{outer_h}");
    tap(&mut p, "open-inner");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    assert_eq!(p.stage.sheets.len(), 2);
    let (_, (_, _, _, inner_h)) = p.top_sheet().unwrap();
    assert!(near(inner_h, SHEET_HANDLE + 320.0 + FOOT), "{inner_h}");
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
    assert!(p.system_back(p.host().now()));
    p.run_commands(|| ());
    after(&mut p, 1000.0);
    assert_eq!(p.stage.sheets.len(), 1);
    let (_, (_, _, _, after_h)) = p.top_sheet().unwrap();
    assert!(near(after_h, outer_h), "{after_h} vs {outer_h}");
}

/// @ref LLP 1123 D7, D16, V7 — on a vertical hinge at 314 points a fitted sheet's first, entering and resting frames
/// agree in the sheet's own coordinates with the segment-derived size 314
#[test]
fn a_fitted_sheet_over_a_vertical_hinge_agrees_entering_and_at_rest() {
    let mut p = folded("var(--exact-viewport-segment-width-0-0, 100px)");
    let (w, h) = (WINDOW.size.0, WINDOW.size.1);
    let cols = vec![
        exact_kernel::Rect {
            x: 0.0,
            y: 0.0,
            width: 314.0,
            height: h,
        },
        exact_kernel::Rect {
            x: 326.0,
            y: 0.0,
            width: w - 326.0,
            height: h,
        },
    ];
    p.host
        .runner_mut()
        .kernel_mut()
        .set_segments(2, 1, cols)
        .unwrap();
    p.frame();
    tap(&mut p, "open");
    p.frame();
    let route = id(&p, "route-fitted");
    let body = id(&p, "fitted-body");
    let first = p.host().kernel().node(route).unwrap().frame.height;
    let first_body = p.host().kernel().node(body).unwrap().frame.height;
    assert!(
        near(first, 314.0) && near(first_body, 314.0),
        "{first} {first_body}"
    );
    after(&mut p, 16.0);
    let entering = p.host().kernel().node(route).unwrap().frame.height;
    assert!(near(entering, 314.0), "{entering}");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let rested = p.host().kernel().node(route).unwrap().frame.height;
    assert!(near(rested, 314.0), "{rested}");
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
}

/// @ref LLP 1123 D7, D16, V7 — a fitted sheet lying wholly below a horizontal fold at 300 to 312 points reports no
/// segments and settles using its reader's `100px` fallback
#[test]
fn a_fitted_sheet_wholly_below_a_horizontal_fold_uses_its_fallback() {
    let mut p = folded("var(--exact-viewport-segment-height-0-0, 100px)");
    tap(&mut p, "open");
    p.frame();
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let (route, body, upper) = fitted(&p);
    assert_eq!(upper, None);
    assert!(
        near(body, 100.0) && near(route.height, 100.0),
        "{route:?} {body}"
    );
    let (_, (_, top, _, _)) = p.top_sheet().unwrap();
    assert!(top > 312.0, "wholly below the fold: {top}");
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
}

/// @ref LLP 1123 D7, D16, V7 — across a vertical hinge at 200 to 212 points, resizing the window from 412 to 420
/// points wide gives the fitted sheet's first resized frame the new block, band and segments together
#[test]
fn a_fitted_sheet_over_a_vertical_hinge_updates_on_window_resize() {
    let mut p = folded("var(--exact-viewport-segment-width-1-0, 100px)");
    let h = WINDOW.size.1;
    let cols = |w: f32| {
        vec![
            exact_kernel::Rect {
                x: 0.0,
                y: 0.0,
                width: 200.0,
                height: h,
            },
            exact_kernel::Rect {
                x: 212.0,
                y: 0.0,
                width: w - 212.0,
                height: h,
            },
        ]
    };
    p.host
        .runner_mut()
        .kernel_mut()
        .set_segments(2, 1, cols(412.0))
        .unwrap();
    p.frame();
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    let route = id(&p, "route-fitted");
    assert!(near(
        p.host().kernel().node(route).unwrap().frame.height,
        200.0
    ));
    // Resize window from 412 to 420 with the updated right segment (208 = 420 - 212) delivered on the resize
    p.host
        .runner_mut()
        .kernel_mut()
        .set_segments(2, 1, cols(420.0))
        .unwrap();
    assert_eq!(
        p.set_window(Window {
            size: (420.0, h),
            ..WINDOW
        }),
        None
    );
    p.frame();
    let frame = p.host().kernel().node(route).unwrap().frame;
    assert!(
        near(frame.width, 420.0) && near(frame.height, 208.0),
        "{frame:?}"
    );
    let update = (p.owner_updates().into_iter())
        .find(|(v, _)| *v == route)
        .map(|(_, u)| u)
        .unwrap();
    let segs = update.segments.expect("still spans the vertical hinge");
    assert!(near(segs.rects[1].width, 208.0), "{segs:?}");
    assert_eq!(update.band, Some([SHEET_HANDLE, 0.0, FOOT, 0.0]));
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
}

/// Toggling a non-fitted, non-full-size sheet's grabber applies its
/// updated band in `project_bars` before commit layout so the toggle settles in a single layout
/// pass while keeping `sync_reach` scroll claims and pushed/barred sheet routes coherent.
#[test]
fn a_sheet_grabber_toggle_lays_out_once() {
    let source = APP
        .replace(
            "  action back",
            "  state hidden = false\n  action toggle\n    hidden = !hidden\n  action back",
        )
        .replace(
            "testId=\"route-info\"",
            "navigationGrabber=(hidden ? \"hidden\" : \"visible\") testId=\"route-info\"",
        )
        .replace(
            "text \"About\" testId=\"info-body\"",
            "scroll flex=1 testId=\"sheet-scroll\"\n              column height=900\n                button press=toggle testId=\"toggle\" width=70 height=44\n                  text \"Toggle\"",
        )
        .replace(
            "text \"Settings, inside the sheet\" testId=\"settings-body\"",
            "header display=\"flex\" flex-direction=\"row\" align-items=\"center\"\n              h1\n                text \"Prefs\"\n              text \"Sub\"\n            button press=toggle testId=\"toggle-pushed\" width=70 height=44\n              text \"Toggle\"",
        );
    let mut p = phone_source(&source);
    tap(&mut p, "open-info");
    after(&mut p, 1000.0);
    let top = p.top_sheet().unwrap().1 .1;
    let scroll_key = p.host().kernel().node(id(&p, "sheet-scroll")).unwrap().key;
    assert!(grip(&mut p, top));
    assert!(near(rect(&mut p, "toggle").1, top + SHEET_HANDLE));
    assert!(near(
        p.host().safe_area.scroll_claim(scroll_key).unwrap().insets[0],
        SHEET_HANDLE
    ));

    // Hiding the grabber lowers the sheet band from SHEET_HANDLE to 0 in one layout and updates reach/claims.
    let layouts = p.host.layout_calls;
    let toggle = id(&p, "toggle");
    assert_eq!(p.host.dispatch_at(toggle, Event::Press, p.host.now()), None);
    assert_eq!(p.after_commit(), None);
    after(&mut p, 0.0);
    assert!(near(rect(&mut p, "toggle").1, top));
    assert_eq!(p.host.layout_calls, layouts + 1);
    assert!(!grip(&mut p, top));
    let claim_off = p.host().safe_area.scroll_claim(scroll_key);
    assert!(near(claim_off.map_or(0.0, |c| c.insets[0]), 0.0));
    assert!(!p.host().kernel().facts_await_layout());
    assert!(p.host().kernel().safe_area_unsettled().is_empty());

    // Showing the grabber again restores SHEET_HANDLE in one layout too.
    let layouts = p.host.layout_calls;
    let toggle = id(&p, "toggle");
    assert_eq!(p.host.dispatch_at(toggle, Event::Press, p.host.now()), None);
    assert_eq!(p.after_commit(), None);
    after(&mut p, 0.0);
    assert!(near(rect(&mut p, "toggle").1, top + SHEET_HANDLE));
    assert_eq!(p.host.layout_calls, layouts + 1);
    assert!(grip(&mut p, top));
    assert!(near(
        p.host().safe_area.scroll_claim(scroll_key).unwrap().insets[0],
        SHEET_HANDLE
    ));

    // A route pushed inside the sheet with a projected subtitled header also settles in one layout.
    tap(&mut p, "open-settings");
    after(&mut p, 1000.0);
    let pushed_y_on = rect(&mut p, "toggle-pushed").1;
    let layouts = p.host.layout_calls;
    let toggle_pushed = id(&p, "toggle-pushed");
    assert_eq!(
        p.host
            .dispatch_at(toggle_pushed, Event::Press, p.host.now()),
        None
    );
    assert_eq!(p.after_commit(), None);
    after(&mut p, 0.0);
    assert!(near(
        rect(&mut p, "toggle-pushed").1,
        pushed_y_on - SHEET_HANDLE
    ));
    assert_eq!(p.host.layout_calls, layouts + 1);
}

/// Multi-commit `navigationFullSizeContent` -> grabber toggles before `after_commit()` must not
/// poison `observed-max` with a stale `sheet_top_insets` sum, and window changes / fitted sheets /
/// full-size sheets must bypass the pre-apply snapshot cleanly.
#[test]
fn sheet_band_preapply_skips_stale_full_size_window_and_fitted() {
    let source = r##"routes nav
  home "/"
    info "/info"
shape Vp
  width: number
component App
  state full = true
  state grabber = "hidden"
  state fitted = false
  resource vp = exactViewport() as shape Vp
  action open(url: string)
    nav = push(nav, url)
  action dropFull
    full = false
  action showGrabber
    grabber = "visible"
  action hideGrabber
    grabber = "hidden"
  action makeFitted
    fitted = true
  action back
    nav = back(nav)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" viewport-fit="cover" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` testId="route-home" position="absolute" inset=0 background-color="#ffffff"
            text `${vp.width}` testId="vp-w"
            button press=open("/info") testId="open-info" height=40
              text "About"
        if e.name == "info"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent=(fitted ? "fit-content" : "large") navigationFullSizeContent=(full ? "true" : "false") navigationGrabber=grabber -exact-safe-area-ignore="container top" testId="route-info" position="absolute" inset=0
            box -exact-safe-area-track="observed-max" padding-top="var(--exact-layout-margins-inset-top)" testId="tracked"
              button press=dropFull testId="drop-full" width=70 height=44
                text "DropFull"
              button press=showGrabber testId="show-grabber" width=70 height=44
                text "ShowGrabber"
              button press=hideGrabber testId="hide-grabber" width=70 height=44
                text "HideGrabber"
              button press=makeFitted testId="make-fitted" width=70 height=44
                text "MakeFitted"
"##;
    let mut p = phone_source(source);
    tap(&mut p, "open-info");
    after(&mut p, 1000.0);
    // Start full-size with hidden grabber; verify top overlap is recorded on the modal.
    let modal_key = p.host().kernel().node(id(&p, "route-info")).unwrap().key;
    let status_overlap = p
        .host()
        .bars()
        .sheet_top_insets
        .get(&modal_key)
        .copied()
        .unwrap_or(0.0);
    assert!(
        status_overlap > 0.0,
        "full-size sheet must overlap status bar"
    );

    // Two commits before `after_commit()`: commit 1 turns full-size off (leaving sheet_top_insets
    // stale until sync_sheet_top_insets), commit 2 turns grabber on. Pre-apply must skip so
    // `observed-max` never latches `status_overlap + SHEET_HANDLE`.
    let drop_id = id(&p, "drop-full");
    let show_id = id(&p, "show-grabber");
    assert_eq!(
        p.host.dispatch_at(drop_id, Event::Press, p.host.now()),
        None
    );
    assert_eq!(
        p.host.dispatch_at(show_id, Event::Press, p.host.now()),
        None
    );
    assert_eq!(p.after_commit(), None);
    after(&mut p, 0.0);
    let tracked_y = rect(&mut p, "tracked").1;
    let drop_y = rect(&mut p, "drop-full").1;
    // Tracked box observes the top band under `-exact-safe-area-ignore="container top"`:
    // observed-max holds `max(status_overlap, SHEET_HANDLE)`, never poisoned to `status_overlap + SHEET_HANDLE`.
    let expected_max = status_overlap.max(SHEET_HANDLE);
    assert!(
        near(drop_y - tracked_y, expected_max),
        "observed-max must hold {expected_max}, not stale sum {}: tracked_y={tracked_y}, drop_y={drop_y}",
        status_overlap + SHEET_HANDLE
    );
    assert!(near(
        p.host().bars().bands.get(&id(&p, "route-info")).unwrap()[0],
        SHEET_HANDLE
    ));

    // A window change (with exactViewport() reader committing inside set_window_view) clears the
    // snapshot before commit layout so stale bounds/insets are never paired with the new band.
    assert_eq!(
        p.set_window(Window {
            size: (916.0, 412.0),
            bars: [24.0, 0.0, 24.0, 0.0],
            cutout: [0.0, 0.0, 0.0, 44.0],
            ..WINDOW
        }),
        None
    );
    after(&mut p, 0.0);
    assert!(p.host().kernel().safe_area_unsettled().is_empty());

    // Fitted sheet toggling grabber settles cleanly via its trial path.
    tap(&mut p, "make-fitted");
    after(&mut p, 1000.0);
    tap(&mut p, "hide-grabber");
    after(&mut p, 0.0);
    assert!(near(
        p.host().bars().bands.get(&id(&p, "route-info")).unwrap()[0],
        0.0
    ));
    assert!(p.host().kernel().safe_area_unsettled().is_empty());
}

#[test]
fn predictive_back_sheet_scale_reaches_owner_window_map() {
    let mut p = folded_at("200px", "fit-content large");
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap();
    p.tick(rest);
    p.frame();
    let route = id(&p, "route-fitted");
    assert!(p.back_progress(0, 0.0, 0, rest));
    assert!(p.back_progress(1, 0.5, 0, rest));
    p.frame();
    let update = (p.owner_updates().into_iter())
        .find(|(v, _)| *v == route)
        .map(|(_, u)| u)
        .expect("sheet owner update");
    let wm = update.window_map.expect("sheet window map").0;
    assert!(
        wm[0] < 0.99 && near(wm[0], wm[3]),
        "expected predictive scale in window_map: {wm:?}"
    );
    let frame = p.host().kernel().node(route).unwrap().frame;
    let (_, (_, top, _, _)) = p.top_sheet().unwrap();
    let expected_tx = (1.0 - wm[0]) * (frame.width / 2.0);
    let expected_ty = top + (1.0 - wm[0]) * (p.viewport.1 - top);
    assert!(
        near(wm[4], expected_tx) && near(wm[5], expected_ty),
        "wm={wm:?} expected=({expected_tx}, {expected_ty})"
    );
}

#[test]
fn background_height_motion_does_not_refit_open_fitted_sheet_while_inner_motion_does() {
    let mut p = folded_at("200px", "fit-content");
    tap(&mut p, "open");
    let rest = p.stage_settles_at().unwrap();
    p.tick(rest);
    p.frame();
    let outside = p.host().kernel().node(id(&p, "open")).unwrap().key;
    let inside = p.host().kernel().node(id(&p, "fitted-body")).unwrap().key;
    assert!(!p.height_owner_affects_fitted_sheet(outside));
    assert!(p.height_owner_affects_fitted_sheet(inside));
    let pass0 = p.host().kernel().layout_stamp().2;
    assert_eq!(p.stage.passes.0, pass0);
    // An outside height-animation layout advances `passes.0` so `sync_stage` skips refitting
    p.host.layout_unauthored().unwrap();
    let pass1 = p.host().kernel().layout_stamp().2;
    assert!(pass1 > pass0);
    p.note_motion_layout(pass0, Some(outside));
    assert_eq!(
        p.stage.passes.0, pass1,
        "outside motion advances stage pass to skip refit"
    );
    // An inside height-animation layout leaves `passes.0` behind so `sync_stage` refits the sheet
    p.host.layout_unauthored().unwrap();
    let pass2 = p.host().kernel().layout_stamp().2;
    assert!(pass2 > pass1);
    p.note_motion_layout(pass1, Some(inside));
    assert_eq!(
        p.stage.passes.0, pass1,
        "inside motion leaves stage pass stale to trigger refit"
    );
}
