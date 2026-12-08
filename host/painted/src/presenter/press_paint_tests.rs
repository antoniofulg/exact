//! LLP 1061 D7 on the Linux host (and so on Android's and Windows's, which
//! paint through this presenter): a contact holding a node shows its
//! pressed paint, each property on its own timing ("Timing"), and lets it go
//! when it leaves or lifts; the press colour reaches the text that takes the
//! node's colour, not one with its own.
use super::*;

const APP: &str = r##"component App
  state presses = 0
  action go
    presses = presses + 1
  view
    column width=400 height=400 background-color="#ffffff"
      box press=go transition="all 120ms ease" -exact-press-opacity=0.5 background-color="#00ff00" color="#000000" width=300 height=120 testId="painted"
        :active
          background-color="#0000ff"
          color="#ff0000"
        text "IIIIIIII" font-size=40 testId="inherits"
        text "IIIIIIII" font-size=40 color="#000000" testId="keeps"
"##;

fn boot() -> Presenter<()> {
    boot_source(APP)
}

fn boot_source(source: &str) -> Presenter<()> {
    let (p, error) = Presenter::boot_with_fixture_fonts(
        &contract::compile(source)
            .unwrap_or_else(|e| panic!("{e}"))
            .encode(),
        (),
        (400., 400.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p
}

fn rect(p: &mut Presenter<()>, test_id: &str) -> (f32, f32, f32, f32) {
    let k = p.host().kernel();
    let id = k.node_by_key(k.find_by_test_id(test_id)[0]).unwrap().id;
    p.rect_of(id).unwrap()
}

fn pixel(p: &mut Presenter<()>, x: f32, y: f32) -> [u8; 3] {
    let c = p.frame().pixel(x as u32, y as u32).unwrap().demultiply();
    [c.red(), c.green(), c.blue()]
}

/// Whether any pixel of the box `r` is the press colour's red, over the
/// pressed ground at half opacity.
fn reddened(p: &mut Presenter<()>, r: (f32, f32, f32, f32)) -> bool {
    let frame = p.frame();
    (r.1 as u32..(r.1 + r.3) as u32).any(|y| {
        (r.0 as u32..(r.0 + r.2) as u32).any(|x| {
            let c = frame.pixel(x, y).unwrap().demultiply();
            c.red() > 200 && c.green() < 160 && c.blue() < 200
        })
    })
}

#[test]
fn a_held_contact_shows_the_pressed_paint_and_lets_it_go() {
    let mut p = boot();
    let b = rect(&mut p, "painted");
    let (inherits, keeps) = (rect(&mut p, "inherits"), rect(&mut p, "keeps"));
    // A point of the box's own ground, right of the texts.
    let ground = (b.0 + b.2 - 4., b.1 + 4.);
    assert_eq!(pixel(&mut p, ground.0, ground.1), [0, 255, 0]);
    assert!(!reddened(&mut p, inherits));

    assert!(p.pointer_down(ground.0, ground.1, 0.).unwrap());
    p.clock(30.);
    let part = pixel(&mut p, ground.0, ground.1);
    assert!(part[2] > 0 && part[2] < 255, "eased in: {part:?}");
    p.clock(120.);
    // Blue at half opacity over the white page.
    let held = pixel(&mut p, ground.0, ground.1);
    for (c, want) in held.into_iter().zip([127, 127, 255]) {
        assert!(c.abs_diff(want) <= 1, "{held:?}");
    }
    assert!(
        reddened(&mut p, inherits),
        "the text takes the press colour"
    );
    assert!(
        !reddened(&mut p, keeps),
        "a text with its own colour keeps it"
    );

    // Off the box it goes; back inside it shows again; the lift lets it go.
    p.pointer_move(b.0 + b.2 + 20., ground.1, 120.).unwrap();
    p.clock(240.);
    assert_eq!(pixel(&mut p, ground.0, ground.1), [0, 255, 0]);
    p.pointer_move(ground.0, ground.1, 240.).unwrap();
    p.clock(360.);
    assert_eq!(pixel(&mut p, ground.0, ground.1), held);
    p.pointer_up(ground.0, ground.1, 360.).unwrap();
    p.clock(480.);
    assert_eq!(pixel(&mut p, ground.0, ground.1), [0, 255, 0]);
    assert!(!reddened(&mut p, inherits));
    assert!(!p.host.motion(), "the paint needs no more frames");
}

#[test]
fn press_paint_uses_the_governing_item_for_each_property() {
    let source = APP.replace(
        "transition=\"all 120ms ease\"",
        "transition=\"all 400ms linear, background-color 100ms linear, color 200ms linear 60ms, opacity 0ms 60ms, translate 0ms, scale 200ms linear -50ms\" -exact-press-scale=0.6",
    ).replace(
        "color=\"#ff0000\"",
        "color=\"#ff0000\"\n          translate=\"20px 0px\"",
    );
    let mut p = boot_source(&source);
    p.frame();
    let k = p.host().kernel();
    let id = k.node_by_key(k.find_by_test_id("painted")[0]).unwrap().id;
    p.pointer_down(210., 35., 0.).unwrap();

    p.tick(50.);
    let sample = p.host().presented(id);
    assert_eq!(sample.opacity, 1., "opacity is still in its delay");
    assert_eq!(sample.press_translate, [20., 0., 0., 0.]);
    assert!(
        (sample.press - 0.8).abs() < 1e-6,
        "scale is halfway through"
    );
    let frame = p.frame();
    let rgb = |x, y| {
        let c = frame.pixel(x, y).unwrap().demultiply();
        [c.red(), c.green(), c.blue()]
    };
    assert_eq!(rgb(210, 35), [0, 128, 128]);
    assert!(
        (20..100).any(|x| (0..42).any(|y| rgb(x, y) == [0, 0, 0])),
        "the text is still black"
    );

    p.tick(110.);
    let sample = p.host().presented(id);
    assert_eq!(sample.opacity, 0.5);
    let ground = pixel(&mut p, 210., 35.);
    assert!(
        ground[0].abs_diff(127) <= 1 && ground[2] == 255,
        "{ground:?}"
    );
    assert!(
        p.host().motion(),
        "the foreground and scale are still moving"
    );
    p.tick(260.);
    assert!(reddened(&mut p, (20., 0., 100., 43.)));
    assert!(!p.host().motion());
}

#[test]
fn a_quick_tap_releases_on_the_frame_after_its_pressed_picture() {
    let source = APP.replace("all 120ms ease", "background-color 100ms linear");
    let mut p = boot_source(&source);
    p.presents_pictures(true);
    p.set_live_clock(Some(std::rc::Rc::new(|| 0.)));
    let at = (210., 15.);
    let submit = |p: &mut Presenter<()>| {
        let picture = p.display_frame().unwrap();
        assert!(p.display_complete(&picture));
        let c = picture
            .as_ref()
            .pixel(at.0 as u32, at.1 as u32)
            .unwrap()
            .demultiply();
        ([c.red(), c.green(), c.blue()], picture.carried())
    };
    let (base, old) = submit(&mut p);
    assert_eq!(base, [0, 255, 0]);
    p.pointer_down(at.0, at.1, 0.).unwrap();
    p.pointer_up(at.0, at.1, 5.).unwrap();
    assert_eq!(p.picture_presented(old, 10.), None);
    p.tick(20.);
    let capture = pixel(&mut p, at.0, at.1);
    assert!(
        p.dirty(),
        "the pressed picture is still owed after a capture"
    );
    let (held, pressed) = submit(&mut p);
    assert_eq!(held, capture);
    assert!(held[0].abs_diff(127) <= 1 && held[2] == 255, "{held:?}");

    p.tick(40.);
    assert_eq!(
        pixel(&mut p, at.0, at.1),
        held,
        "the pressed picture has yet to present"
    );
    assert_eq!(p.picture_presented(pressed, 40.), None);
    assert_eq!(
        pixel(&mut p, at.0, at.1),
        held,
        "a capture keeps the release deferred"
    );
    assert!(
        p.dirty(),
        "the release picture is still owed after a capture"
    );
    p.tick(50.);
    assert_eq!(
        submit(&mut p).0,
        [0, 0, 255],
        "opacity lands on the next frame"
    );
    p.tick(100.);
    assert_eq!(
        pixel(&mut p, at.0, at.1),
        [0, 128, 128],
        "the background has its own release"
    );
    p.tick(151.);
    assert_eq!(pixel(&mut p, at.0, at.1), [0, 255, 0]);
    assert!(!p.host().motion());

    p.pointer_down(at.0, at.1, 200.).unwrap();
    p.pointer_up(at.0, at.1, 205.).unwrap();
    let (quick, obsolete) = submit(&mut p);
    assert_eq!(quick, held);
    p.pointer_down(at.0, at.1, 210.).unwrap();
    assert_eq!(p.picture_presented(obsolete, 215.), None);
    p.tick(350.);
    assert_eq!(
        pixel(&mut p, at.0, at.1),
        held,
        "a new press supersedes the deferred release"
    );
}

#[test]
fn a_pan_that_leaves_the_pressed_box_before_its_first_picture_shows_no_press() {
    pan_before_the_first_pressed_picture(38.);
}

#[test]
fn a_pan_that_stays_in_the_pressed_box_before_its_first_picture_shows_no_press() {
    pan_before_the_first_pressed_picture(10.);
}

fn pan_before_the_first_pressed_picture(start_y: f32) {
    let mut p = boot_source(
        r##"component App
  state presses = 0
  state pan_y = 0
  action go
    presses = presses + 1
  action moved(dx: number, dy: number)
    pan_y = pan_y + dy
  view
    column width=400 height=400 pan=moved touch-action="none"
      box press=go width=300 height=40 background-color="#00ff00" transition="background-color 100ms linear"
        :active
          background-color="#0000ff"
"##,
    );
    p.presents_pictures(true);
    p.set_live_clock(Some(std::rc::Rc::new(|| 0.)));
    let first = p.display_frame().unwrap();
    assert!(p.display_complete(&first));
    assert_eq!(p.picture_presented(first.carried(), 0.), None);
    p.set_pointer_kind(PointerKind::Touch);
    assert!(p.pointer_down(210., start_y, 0.).unwrap());
    assert!(p.pointer_move(210., start_y + 20., 5.).unwrap());
    assert_eq!(
        p.host().runner().slot("pan_y").and_then(|v| v.as_number()),
        Some(20.)
    );
    p.tick(16.);
    let frame = p.display_frame().unwrap();
    let color = frame
        .as_ref()
        .pixel(210, start_y as u32)
        .unwrap()
        .demultiply();
    assert_eq!([color.red(), color.green(), color.blue()], [0, 255, 0]);
}

#[test]
fn none_lands_press_paint_at_both_edges() {
    let mut p = boot_source(&APP.replace("all 120ms ease", "none"));
    p.frame();
    p.pointer_down(210., 15., 0.).unwrap();
    let held = pixel(&mut p, 210., 15.);
    assert!(held[0].abs_diff(127) <= 1 && held[2] == 255, "{held:?}");
    assert!(!p.host().motion());
    p.pointer_up(210., 15., 5.).unwrap();
    assert_eq!(pixel(&mut p, 210., 15.), [0, 255, 0]);
    assert!(!p.host().motion());
}

#[test]
fn a_tap_that_disables_its_target_ends_before_the_first_frame() {
    let source = APP.replace(
        "press=go transition",
        "press=go disabled=(presses > 0) transition",
    );
    let mut p = boot_source(&source);
    p.frame();
    p.pointer_down(210., 15., 0.).unwrap();
    p.pointer_up(210., 15., 5.).unwrap();
    assert_eq!(pixel(&mut p, 210., 15.), [0, 255, 0]);
    assert!(!p.host().motion());
}

/// A press ends at once when the page stops presenting, and when a driver
/// takes the clock from the display while a quick tap waits for its picture
/// (LLP 1061 D7 "Timing" items 4 and 5).
#[test]
fn a_press_ends_at_once_when_the_page_or_the_clock_goes() {
    let mut p = boot();
    p.frame();
    p.pointer_down(210., 15., 0.).unwrap();
    p.clock(60.);
    assert!(p.host().pressing());
    p.timer_visibility(true);
    assert!(!p.host().pressing());
    assert_eq!(pixel(&mut p, 210., 15.), [0, 255, 0]);
    p.timer_visibility(false);

    p.presents_pictures(true);
    p.set_live_clock(Some(std::rc::Rc::new(|| 0.)));
    p.pointer_down(210., 15., 100.).unwrap();
    p.pointer_up(210., 15., 105.).unwrap();
    assert!(p.host().pressing(), "the quick tap waits for its picture");
    p.set_live_clock(None);
    assert!(!p.host().pressing());
    assert!(!p.host().motion());
}

/// A press on a node that a commit removes ends with it (item 5).
#[test]
fn a_removed_nodes_press_ends_with_it() {
    let mut p = boot_source(
        r##"component App
  state shown = true
  action hide
    shown = false
  view
    column width=400 height=400 background-color="#ffffff"
      if shown
        box press=hide background-color="#00ff00" width=300 height=120
          :active
            background-color="#0000ff"
      box press=hide width=100 height=30 testId="hide"
"##,
    );
    p.frame();
    p.pointer_down(210., 15., 0.).unwrap();
    p.clock(100.);
    assert!(p.host().pressing());
    let k = p.host().kernel();
    let hide = k.node_by_key(k.find_by_test_id("hide")[0]).unwrap().id;
    let error = p.host.dispatch_at(hide, exact_runner::Event::Press, 100.);
    assert_eq!(error, None);
    assert!(!p.host().pressing());
}

/// A press whose every track is still in its delay needs a timer for the
/// first to start, not display frames.
#[test]
fn a_press_in_its_delay_wakes_on_a_timer() {
    let mut p = boot_source(&APP.replace("all 120ms ease", "all 100ms linear 50ms"));
    p.frame();
    p.pointer_down(210., 15., 0.).unwrap();
    assert_eq!(p.host().motion_due_ms(), Some(50.));
    p.tick(50.);
    assert_eq!(p.host().motion_due_ms(), Some(50.));
}

/// Android's unsaid timing is Compose's spring, which keeps its velocity
/// when it is retargeted, a colour's too (`Animatable.animateTo`).
#[test]
fn an_android_press_retargets_its_colour_with_its_velocity() {
    if !crate::presenter::control::material_tests::material_process() {
        return;
    }
    let mut p = boot_source(&APP.replace(" transition=\"all 120ms ease\"", ""));
    p.frame();
    let k = p.host().kernel();
    let id = k.node_by_key(k.find_by_test_id("painted")[0]).unwrap().id;
    p.pointer_down(210., 15., 0.).unwrap();
    p.tick(20.);
    p.frame();
    let pressing = p.host().presented(id).press_background;
    p.pointer_up(210., 15., 20.).unwrap();
    p.tick(22.);
    let released = p.host().presented(id).press_background;
    assert!(released > pressing, "{released} moves on toward the press");
}

/// Under the agent's clock the paint lands at once both ways (LLP 1061
/// D2): a read between `tap X down` and `tap up` sees it held.
#[test]
fn the_agents_contact_shows_the_paint_at_once() {
    let mut p = boot();
    let b = rect(&mut p, "painted");
    let ground = (b.0 + b.2 - 4., b.1 + 4.);
    let k = p.host().kernel();
    let id = k.node_by_key(k.find_by_test_id("painted")[0]).unwrap().id;
    let down = crate::agent::handle(
        &mut p,
        &format!(
            r#"{{"op":"tap","phase":"down","id":{id},"x":{},"y":{}}}"#,
            ground.0, ground.1
        ),
    );
    assert!(!down.contains("error"), "{down}");
    let held = pixel(&mut p, ground.0, ground.1);
    assert!(held[0].abs_diff(127) <= 1 && held[2] == 255, "{held:?}");
    let up = crate::agent::handle(&mut p, r#"{"op":"tap","phase":"up"}"#);
    assert!(!up.contains("error"), "{up}");
    assert_eq!(pixel(&mut p, ground.0, ground.1), [0, 255, 0]);
    assert!(!p.host.motion());
}

/// LLP 1115 D4: a platform field's text is its own colour, else FieldText;
/// a pressed ancestor's press colour does not reach it, as its `color`
/// doesn't. A field of the author's own (`appearance="none"`) takes it.
#[test]
fn a_pressed_ancestor_leaves_a_native_fields_ink() {
    const FIELDS: &str = r##"component App
  state words = "IIIIIIII"
  action go
    words = words
  action write(value: string)
    words = value
  view
    column width=400 height=400 background-color="#ffffff"
      box press=go color="#000000" width=300 height=200 testId="painted"
        :active
          color="#ff0000"
        input value=words change=write font-size=40 aria-label="Native" testId="native"
        input value=words change=write font-size=40 appearance="none" aria-label="Own" testId="own"
"##;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &contract::compile(FIELDS)
            .unwrap_or_else(|e| panic!("{e}"))
            .encode(),
        (),
        (400., 400.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let b = rect(&mut p, "painted");
    let (native, own) = (rect(&mut p, "native"), rect(&mut p, "own"));
    assert!(!reddened(&mut p, native) && !reddened(&mut p, own));
    let ground = (b.0 + b.2 - 4., b.1 + b.3 - 4.);
    assert!(p.pointer_down(ground.0, ground.1, 0.).unwrap());
    p.clock(200.);
    assert!(
        reddened(&mut p, own),
        "the author's field takes the press colour"
    );
    assert!(!reddened(&mut p, native), "a native field keeps its ink");
}

/// LLP 1104 D4, LLP 1115 D4: an ancestor's moving colour stops at a
/// platform field as its colour does; a field of the author's own takes it.
#[test]
fn an_ancestors_moving_colour_stops_at_a_native_field() {
    const FIELDS: &str = r##"component App
  state red = false
  state words = "IIIIIIII"
  action go
    red = !red
  action write(value: string)
    words = value
  view
    column width=400 height=400 background-color="#ffffff"
      box press=go color=(red ? "#ff0000" : "#000000") transition="color 1s" width=300 height=200 testId="painted"
        input value=words change=write font-size=40 aria-label="Native" testId="native"
        input value=words change=write font-size=40 appearance="none" aria-label="Own" testId="own"
"##;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &contract::compile(FIELDS)
            .unwrap_or_else(|e| panic!("{e}"))
            .encode(),
        (),
        (400., 400.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let b = rect(&mut p, "painted");
    let (native, own) = (rect(&mut p, "native"), rect(&mut p, "own"));
    let ground = (b.0 + b.2 - 4., b.1 + b.3 - 4.);
    assert!(p.pointer_down(ground.0, ground.1, 0.).unwrap());
    p.pointer_up(ground.0, ground.1, 10.).unwrap();
    p.clock(900.);
    assert!(p.host.motion(), "the colour still moves");
    assert!(
        reddened(&mut p, own),
        "the author's field takes the moving colour"
    );
    assert!(!reddened(&mut p, native), "a native field keeps its ink");
}

/// LLP 1121 D8 as amended: a link with no `press` is pressed as CSS's
/// `:active` holds on a link, its press shown while held and let go at the
/// lift; the lift still follows its `href`. A `text` link run is no target.
#[test]
fn a_link_with_no_press_shows_its_active_paint() {
    const LINK: &str = r##"component App
  view
    column width=400 height=400 background-color="#ffffff"
      link href="https://example.com/a" background-color="#00ff00" width=300 height=120 testId="link"
        :active
          background-color="#0000ff"
        text "Away"
      link href="https://example.com/b" width=300 height=120 testId="bare"
        text "Bare"
"##;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &contract::compile(LINK)
            .unwrap_or_else(|e| panic!("{e}"))
            .encode(),
        (),
        (400., 400.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = opened.clone();
    p.set_url_opener(move |url| {
        sink.borrow_mut().push(url.to_owned());
        Ok(())
    });
    let b = rect(&mut p, "link");
    let ground = (b.0 + b.2 - 4., b.1 + 4.);
    assert_eq!(pixel(&mut p, ground.0, ground.1), [0, 255, 0]);
    let key = |p: &Presenter<()>, name| p.host().kernel().find_by_test_id(name)[0];
    p.pointer_down(ground.0, ground.1, 0.).unwrap();
    p.clock(120.);
    assert_eq!(pixel(&mut p, ground.0, ground.1), [0, 0, 255], "held");
    assert!(p.host().pressed(key(&p, "link")));
    p.pointer_up(ground.0, ground.1, 130.).unwrap();
    p.clock(400.);
    assert_eq!(pixel(&mut p, ground.0, ground.1), [0, 255, 0], "let go");
    assert_eq!(*opened.borrow(), ["https://example.com/a"], "followed once");
    // An unsaid link is pressed too: the host's press holds it.
    let bare = rect(&mut p, "bare");
    let (x, y) = (bare.0 + 10., bare.1 + 10.);
    p.pointer_down(x, y, 500.).unwrap();
    assert!(p.host().pressed(key(&p, "bare")));
    p.pointer_up(x, y, 520.).unwrap();
    assert!(!p.host().pressed(key(&p, "bare")));
    assert_eq!(opened.borrow().len(), 2);
}

/// A link that shrinks while held (its `-exact-press-scale`) is followed
/// when a finger lifts where it went down, near its edge: the lift is
/// judged against the box it had unpressed, as any press's is.
#[test]
fn a_shrinking_link_is_followed_from_its_unpressed_box() {
    const LINK: &str = r##"component App
  view
    column width=400 height=400 background-color="#ffffff"
      link href="https://example.com/a" -exact-press-scale=0.5 background-color="#00ff00" width=300 height=120 testId="link"
        text "Away"
"##;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &contract::compile(LINK)
            .unwrap_or_else(|e| panic!("{e}"))
            .encode(),
        (),
        (400., 400.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.set_pointer_kind(crate::presenter::PointerKind::Touch);
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = opened.clone();
    p.set_url_opener(move |url| {
        sink.borrow_mut().push(url.to_owned());
        Ok(())
    });
    let b = rect(&mut p, "link");
    let edge = (b.0 + b.2 - 4., b.1 + 4.);
    p.pointer_down(edge.0, edge.1, 0.).unwrap();
    p.clock(300.);
    p.frame();
    assert_ne!(
        p.hit(edge.0, edge.1),
        Some(
            p.host()
                .kernel()
                .node_by_key(p.host().kernel().find_by_test_id("link")[0])
                .unwrap()
                .id
        ),
        "held, the link has shrunk away from the finger"
    );
    p.pointer_up(edge.0, edge.1, 300.).unwrap();
    assert_eq!(*opened.borrow(), ["https://example.com/a"], "followed once");
}

#[test]
fn active_translate_adds_to_the_base_and_releases_from_the_unpressed_box() {
    for direct in [false, true] {
        let mut p = boot_source(
            r##"component App
  state n = 0
  action go
    n = n + 1
  view
    view width=400 height=400 background-color="#ffffff"
      view press=go position="absolute" left=170 top=160 transition="translate 120ms ease" translate="30px 40px" width=100 height=80 background-color="#00ff00" testId="slab"
        :active
          translate = "20% 14px"
"##,
        );
        p.agent_finger(direct);
        let base = rect(&mut p, "slab");
        let point = (base.0 + 2., base.1 + 2.);
        p.pointer_down(point.0, point.1, 0.).unwrap();
        p.clock(30.);
        let partial = rect(&mut p, "slab");
        assert!(partial.0 > base.0 && partial.0 < base.0 + 20.);
        p.clock(120.);
        assert_eq!(
            rect(&mut p, "slab"),
            (base.0 + 20., base.1 + 14., base.2, base.3)
        );
        assert_eq!(pixel(&mut p, point.0, point.1), [255, 255, 255]);
        assert_eq!(pixel(&mut p, base.0 + 22., base.1 + 16.), [0, 255, 0]);
        // The stationary finger is outside the translated paint, but still inside its tracking box.
        p.pointer_move(point.0, point.1, 120.).unwrap();
        p.clock(240.);
        assert_eq!(rect(&mut p, "slab").0, base.0 + 20.);
        p.pointer_up(point.0, point.1, 240.).unwrap();
        p.clock(360.);
        assert_eq!(rect(&mut p, "slab"), base);
        assert_eq!(pixel(&mut p, point.0, point.1), [0, 255, 0]);
        let state: serde_json::Value =
            serde_json::from_str(&p.host.agent(r#"{"op":"state"}"#)).unwrap();
        assert_eq!(state["slots"]["n"], 1, "the stationary lift activates once");
        p.pointer_down(point.0, point.1, 400.).unwrap();
        p.clock(520.);
        p.pointer_up(base.0 + base.2 + 2., point.1 + 14., 520.)
            .unwrap();
        p.clock(640.);
        let state: serde_json::Value =
            serde_json::from_str(&p.host.agent(r#"{"op":"state"}"#)).unwrap();
        assert_eq!(state["slots"]["n"], 1, "lifting outside cancels the press");
    }
}

#[test]
fn active_translate_release_remeasures_after_a_scroll() {
    for (direct, at_new_location) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut p = boot_source(
            r##"component App
  state n = 0
  action go
    n = n + 1
  view
    scroll testId="port" width=400 height=400
      view height=160
      view press=go width=100 height=80 background-color="#00ff00" testId="slab"
        :active
          translate = "4px 4px"
      view height=800
"##,
        );
        p.agent_finger(direct);
        let base = rect(&mut p, "slab");
        let port = p
            .host
            .kernel()
            .node_by_key(p.host.kernel().find_by_test_id("port")[0])
            .unwrap()
            .id;
        p.pointer_down(base.0 + 2., base.1 + 2., 0.).unwrap();
        p.clock(120.);
        p.frame();
        assert_eq!(p.scroll_to(port, (0., 100.)), Some((0., 100.)));
        assert_eq!(rect(&mut p, "slab").1, base.1 - 96.);
        let y = base.1 + 2. - if at_new_location { 100. } else { 0. };
        p.pointer_move(base.0 + 2., y, 120.).unwrap();
        p.clock(480.);
        assert_eq!(
            rect(&mut p, "slab").1,
            base.1 - 100. + if at_new_location { 4. } else { 0. }
        );
        p.pointer_up(base.0 + 2., y, 480.).unwrap();
        let state: serde_json::Value =
            serde_json::from_str(&p.host.agent(r#"{"op":"state"}"#)).unwrap();
        assert_eq!(state["slots"]["n"], u32::from(at_new_location));
    }
}

#[test]
fn active_translate_none_clears_both_rows_without_an_invalid_value_and_restores_pixels() {
    let mut p = boot_source(
        r##"component App
  state offset = "20% 14px"
  action clear
    offset = "none"
  action go
    offset = offset
  view
    view width=400 height=400 background-color="#ffffff"
      view press=go position="absolute" left=100 top=100 width=100 height=80 background-color="#00ff00" testId="slab"
        :active
          translate = offset
      button "Clear" press=clear testId="clear"
"##,
    );
    p.pointer_down(102., 102., 0.).unwrap();
    p.clock(120.);
    assert_eq!(pixel(&mut p, 102., 102.), [255, 255, 255]);
    assert_eq!(pixel(&mut p, 122., 116.), [0, 255, 0]);
    let clear = p
        .host
        .kernel()
        .node_by_key(p.host.kernel().find_by_test_id("clear")[0])
        .unwrap()
        .id;
    assert_eq!(p.host.dispatch_at(clear, Event::Press, 120.), None);
    assert_eq!(p.after_commit(), None);
    p.clock(240.);
    assert_eq!(pixel(&mut p, 102., 102.), [0, 255, 0]);
    assert_eq!(pixel(&mut p, 202., 182.), [255, 255, 255]);
    let node = p
        .host
        .kernel()
        .node_by_key(p.host.kernel().find_by_test_id("slab")[0])
        .unwrap();
    for row in [
        exact_kernel::StyleId::PressTranslate,
        exact_kernel::StyleId::PressTranslatePercent,
    ] {
        assert!(!node.style.mask.has(row));
    }
    let logs = p.host.agent(r#"{"op":"logs"}"#);
    assert!(!logs.contains("invalid"), "{logs}");
}

#[test]
fn hit_slop_uses_the_current_safe_area() {
    let mut p = boot_source(
        r##"component App
  view
    view width=400 height=400
      view position="absolute" left=100 top=100 width=100 height=80 background-color="#cc3300" -exact-hit-slop-left="env(safe-area-inset-left)" testId="slab"
"##,
    );
    let kernel = p.host.kernel();
    let id = kernel
        .node_by_key(kernel.find_by_test_id("slab")[0])
        .unwrap()
        .id;

    for left in [0., 10., 0.] {
        assert!(p.set_safe_area([0., 0., 0., left]).is_none());
        let (x, y, ..) = p.rect_of(id).unwrap();
        assert_eq!(p.hit(x + 5., y + 5.), Some(id));
        assert_eq!(p.hit(x - 5., y + 5.) == Some(id), left > 0.);
    }
}

#[test]
fn active_translate_preserves_hit_slop_on_release() {
    for direct in [false, true] {
        let mut p = boot_source(
            r##"component App
  state n = 0
  action go
    n = n + 1
  view
    view width=400 height=400
      view press=go position="absolute" left=100 top=100 width=100 height=80 -exact-hit-slop=10 testId="slab"
        :active
          translate = "20px 20px"
"##,
        );
        p.agent_finger(direct);
        p.pointer_down(95., 120., 0.).unwrap();
        p.clock(120.);
        p.pointer_move(95., 120., 120.).unwrap();
        p.clock(240.);
        assert_eq!(rect(&mut p, "slab").0, 120.);
        p.pointer_up(95., 120., 240.).unwrap();
        let state: serde_json::Value =
            serde_json::from_str(&p.host.agent(r#"{"op":"state"}"#)).unwrap();
        assert_eq!(state["slots"]["n"], 1);
    }
}

#[test]
fn active_translate_keeps_the_nested_button_release_ancestor_walk() {
    let mut p = boot_source(
        r##"component App
  state n = 0
  action outer
    n = n + 1
  action inner
    n = n + 10
  view
    view width=400 height=400
      view press=outer position="absolute" left=100 top=100 width=200 height=100 testId="outer"
        :active
          translate = "20px 20px"
        button "Inner" appearance="none" press=inner width=60 height=40 testId="inner"
          :active
            translate = "20px 20px"
"##,
    );
    p.agent_finger(false);
    p.pointer_down(102., 102., 0.).unwrap();
    p.clock(120.);
    p.pointer_move(250., 120., 120.).unwrap();
    p.pointer_up(250., 120., 120.).unwrap();
    let state: serde_json::Value =
        serde_json::from_str(&p.host.agent(r#"{"op":"state"}"#)).unwrap();
    assert_eq!(state["slots"]["n"], 1);
}

#[test]
fn active_translate_projective_hits_stay_at_the_base_geometry() {
    for direct in [false, true] {
        let mut p = boot_source(
            r##"component App
  state n = 0
  action go
    n = n + 1
  view
    view width=400 height=400 perspective=500
      view press=go position="absolute" left=100 top=100 translate="0px 0px 1px" width=100 height=80 testId="slab"
        :active
          translate = "20px 20px"
        view width=50 height=50 testId="child"
"##,
        );
        p.agent_finger(direct);
        let base = rect(&mut p, "slab");
        let point = (base.0 + 2., base.1 + 2.);
        let hit = p.hit(point.0, point.1);
        p.pointer_down(point.0, point.1, 0.).unwrap();
        p.clock(120.);
        assert!(rect(&mut p, "slab").0 > base.0 + 19.);
        assert_eq!(p.hit(point.0, point.1), hit);
        p.pointer_move(point.0, point.1, 120.).unwrap();
        p.clock(240.);
        assert!(rect(&mut p, "slab").0 > base.0 + 19.);
        p.pointer_up(point.0, point.1, 240.).unwrap();
        let state: serde_json::Value =
            serde_json::from_str(&p.host.agent(r#"{"op":"state"}"#)).unwrap();
        assert_eq!(state["slots"]["n"], 1);
    }
}

#[test]
fn active_translate_keeps_shape_clips_in_the_unshifted_hit_space() {
    for spatial in ["", "translate=\"0px 0px 1px\""] {
        let mut p = boot_source(&format!(
            r##"component App
  action go
    let value = 1
  view
    view width=400 height=400 perspective=500
      view press=go position="absolute" left=100 top=100 {spatial} width=100 height=80 clip-path="inset(0px 10px 0px 10px)" testId="slab"
        :active
          translate = "20px 20px"
        view width=100 height=80 testId="child"
"##
        ));
        let base = rect(&mut p, "slab");
        let inside = (base.0 + 12., base.1 + 12.);
        let outside = (base.0 + 2., base.1 + 12.);
        let hit = p.hit(inside.0, inside.1);
        let clipped = p.hit(outside.0, outside.1);
        assert_ne!(hit, clipped);
        p.pointer_down(inside.0, inside.1, 0.).unwrap();
        p.clock(120.);
        assert_eq!(p.hit(inside.0, inside.1), hit);
        assert_eq!(p.hit(outside.0, outside.1), clipped);
    }
}

#[test]
fn a_scaled_clipped_press_tracks_its_stationary_edge_and_current_ancestor_clip() {
    for shift in ["", "\n        :active\n          translate = \"4px 4px\""] {
        for move_first in [false, true] {
            let mut p = boot_source(&format!(
                r#"component App
  state n = 0
  state cut = false
  action go
    n = n + 1
  action clip
    cut = true
  view
    view width=400 height=400 clip-path=(cut ? "inset(0px 0px 0px 110px)" : "inset(0px)")
      view press=go position="absolute" left=100 top=100 width=100 height=80 clip-path="inset(0px)" -exact-press-scale=0.5 testId="slab"{shift}
      button "Clip" press=clip testId="clip"
"#
            ));
            p.set_pointer_kind(crate::presenter::PointerKind::Touch);
            p.pointer_down(102., 102., 0.).unwrap();
            p.clock(120.);
            p.frame();
            assert!(
                p.contact_press().is_some(),
                "the edge stays in the tracking clip"
            );
            if move_first {
                p.pointer_move(102., 102., 120.).unwrap();
                p.clock(240.);
                assert!(
                    rect(&mut p, "slab").2 < 51.,
                    "the stationary edge keeps its press"
                );
            }
            p.pointer_up(102., 102., 240.).unwrap();
            let state: serde_json::Value =
                serde_json::from_str(&p.host.agent(r#"{"op":"state"}"#)).unwrap();
            assert_eq!(state["slots"]["n"], 1, "the stationary edge activates");
            p.clock(360.);
            p.pointer_down(102., 102., 360.).unwrap();
            p.clock(480.);
            let clip = p
                .host
                .kernel()
                .node_by_key(p.host.kernel().find_by_test_id("clip")[0])
                .unwrap()
                .id;
            assert_eq!(p.host.dispatch_at(clip, Event::Press, 480.), None);
            assert_eq!(p.after_commit(), None);
            p.frame();
            p.pointer_up(102., 102., 480.).unwrap();
            let state: serde_json::Value =
                serde_json::from_str(&p.host.agent(r#"{"op":"state"}"#)).unwrap();
            assert_eq!(
                state["slots"]["n"], 1,
                "the current ancestor clip cancels activation"
            );
        }
    }
}

#[test]
fn active_translate_keeps_its_absolute_containing_block() {
    for offset in ["\"4px 4px\"", "offset"] {
        let mut p = boot_source(&format!(
            r##"component App
  state offset = "none"
  action go
    offset = (offset == "none" ? "4px 4px" : "none")
  view
    view position="relative" width=400 height=400 background-color="#ffffff"
      view height=40
      view press=go testId="slab" width=100 height=80 transition="translate 120ms linear"
        :active
          translate = {offset}
        view position="absolute" top=0 width=10 height=10 background-color="#ff0000" testId="child"
"##
        ));
        for time in [0., 500., 1000.] {
            assert_eq!(rect(&mut p, "slab").1, 40.);
            assert_eq!(rect(&mut p, "child").1, 40.);
            assert_eq!(pixel(&mut p, 2., 42.), [255, 0, 0]);
            assert!(p.pointer_down(50., 60., time).unwrap());
            p.clock(time + 120.);
            p.frame();
            assert_eq!(rect(&mut p, "child").1, rect(&mut p, "slab").1);
            let k = p.host().kernel();
            let child = k.node_by_key(k.find_by_test_id("child")[0]).unwrap();
            assert_eq!(child.frame.y, 40.);
            p.pointer_up(50., 60., time + 120.).unwrap();
            p.clock(time + 340.);
        }
    }
}

/// Issue #3306 on the painted presenter: `:active transition` times going in
/// and the node's own `transition` (else the platform's row) times release,
/// matching the web's `press-scale.test.mjs` numbers and pixel shifts.
#[test]
fn active_transition_times_press_in_reversals_and_quick_tap_like_the_web() {
    let source = r##"style Press
  transition = "translate 280ms cubic-bezier(0.34, 1.56, 0.64, 1)"
  :active
    translate = "0px 5px"
    transition = "translate 60ms ease-out"

component Repro
  state n = 0
  state fast = true
  state base_linear = false
  state enabled_active = false
  action hit
    n = n + 1
  action slow_down
    fast = false
  action switch_base_linear
    base_linear = true
  action toggle_active
    enabled_active = !enabled_active
  view
    main testId="root" position="relative" width=400 height=400 background-color="#ffffff" padding="20px 24px"
      button class=Press testId="press" press=hit width=100 height=40
        text "Press me"
      box class=Press testId="slab" press=hit position="absolute" left=24 top=100 width=100 height=40 background-color="#00ff00"
      box testId="spring-in" press=hit position="absolute" left=160 top=100 width=100 height=40 transition="translate 280ms linear"
        :active
          translate = "0px 5px"
          transition = "translate -exact-spring(300, 30, 1)"
      box testId="base-only-spring" press=hit pointerdown=switch_base_linear position="absolute" left=280 top=100 width=100 height=40 transition=(base_linear ? "translate 280ms linear" : "translate -exact-spring(300, 30, 1)")
        :active
          translate = "0px 5px"
      box testId="only" press=hit position="absolute" left=24 top=160 width=100 height=40 background-color="#00ff00"
        :active
          translate = "0px 5px"
          transition = "translate 60ms ease-out"
      box testId="partial" press=hit position="absolute" left=24 top=220 width=100 height=40 transition="translate 280ms linear, opacity 280ms linear"
        :active
          translate = "0px 5px"
          opacity = 0.5
          transition = "opacity 60ms linear"
      box testId="cleared" press=slow_down position="absolute" left=24 top=280 width=100 height=40 transition="translate 280ms linear"
        :active
          translate = "0px 5px"
          transition = (fast ? "translate 60ms ease-out" : none)
      box testId="step-end" press=hit position="absolute" left=160 top=280 width=100 height=40 transition="translate 300ms linear"
        :active
          translate = "0px 5px"
          transition = "translate 100ms steps(1)"
      box testId="linear-jump" press=hit position="absolute" left=280 top=280 width=100 height=40 transition="translate 200ms linear(0 0%, 0 50%, 1 50%, 1 100%)"
        :active
          translate = "0px 5px"
          transition = "translate 100ms linear"
      box testId="enabled" press=hit position="absolute" left=160 top=220 width=100 height=40 transition="translate -exact-spring(300, 30, 1)"
        :active
          translate = "0px 5px"
          transition = (enabled_active ? "translate 60ms linear" : none)
      box testId="enable-trigger" press=toggle_active position="absolute" left=280 top=220 width=20 height=20
      box testId="delayed-step" press=hit position="absolute" left=24 top=340 width=100 height=40 transition="translate 280ms steps(2, jump-start) 100ms"
        :active
          translate = "0px 5px"
          transition = "translate 60ms linear"
      box testId="delayed-linear" press=hit position="absolute" left=160 top=340 width=100 height=40 transition="translate 280ms linear"
        :active
          translate = "0px 5px"
          transition = "translate 60ms linear(0.5 0%, 1 100%) 100ms"
"##;
    let mut p = boot_source(source);
    p.frame();
    let id_of = |p: &Presenter<()>, test_id: &str| {
        let k = p.host().kernel();
        k.node_by_key(k.find_by_test_id(test_id)[0]).unwrap().id
    };
    let y_of = |p: &Presenter<()>, id| p.host().presented(id).press_translate[2];
    let target = |p: &mut Presenter<()>, test_id: &str| {
        let r = rect(p, test_id);
        (id_of(p, test_id), (r.0 + r.2 / 2., r.1 + r.3 / 2.))
    };
    let settle_ms = |p: &Presenter<()>| {
        let reply: serde_json::Value =
            serde_json::from_str(&p.host().agent(r#"{"op":"settle"}"#)).unwrap();
        reply["settle"].as_f64()
    };

    // 1. Issue #3306 `Press` style on a native button and a painted box:
    //    60 ms ease-out in, 280 ms cubic-bezier(0.34, 1.56, 0.64, 1) out.
    for (test_id, t0) in [("press", 0.), ("slab", 600.)] {
        let id = id_of(&p, test_id);
        let base = rect(&mut p, test_id);
        let pt = (base.0 + base.2 / 2., base.1 + base.3 / 2.);
        let base_top = (test_id == "slab").then(|| {
            assert_eq!(base.1, 100.);
            assert_eq!(pixel(&mut p, pt.0, 99.), [255, 255, 255]);
            assert_eq!(pixel(&mut p, pt.0, 100.), [0, 255, 0]);
            100u32
        });

        // At 30 ms into press-in, matches web's `yIn30` (3.423 px), top edge inside row +3.
        assert!(p.pointer_down(pt.0, pt.1, t0).unwrap());
        p.tick(t0 + 30.);
        p.frame();
        let y_in_30 = p.host().presented(id).press_translate[2];
        assert!(
            (y_in_30 - 3.423).abs() < 0.01,
            "{test_id} y at 30ms in: {y_in_30}"
        );
        assert!((rect(&mut p, test_id).1 - (base.1 + y_in_30)).abs() < 1e-4);
        if let Some(top) = base_top {
            assert_eq!(pixel(&mut p, pt.0, (top + 2) as f32), [255, 255, 255]);
            let edge = pixel(&mut p, pt.0, (top + 3) as f32);
            assert!(
                (64..=192).contains(&edge[0]) && edge[1] == 255 && edge[2] == edge[0],
                "top edge inside row +3: {edge:?}"
            );
            assert_eq!(pixel(&mut p, pt.0, (top + 4) as f32), [0, 255, 0]);
        }

        // Releasing at 30 ms reverses on the 280 ms release curve, shortened to ~191.7 ms
        // (matching web's `revTiming[0]`).
        p.pointer_up(pt.0, pt.1, t0 + 30.).unwrap();
        let settle = settle_ms(&p).unwrap();
        let rev_ms = settle - (t0 + 30.);
        assert!((rev_ms - 191.7).abs() < 0.5, "{test_id} rev_ms: {rev_ms}");

        // Re-pressing early in the release reverses onto the 60 ms going-in curve,
        // shortened by CSS Transitions 1 §3.1 (before the overshoot curve passes 1.0).
        let early = t0 + 50.;
        p.tick(early);
        let y_early = p.host().presented(id).press_translate[2];
        assert!(
            y_early > 0. && y_early < y_in_30,
            "{test_id} y_early: {y_early}"
        );
        assert!(p.pointer_down(pt.0, pt.1, early).unwrap());
        if test_id == "slab" {
            let re_in_ms = settle_ms(&p).unwrap() - early;
            assert!(
                re_in_ms > 20. && re_in_ms < 50.,
                "{test_id} shortened going-in reversal: {re_in_ms}"
            );
        }
        p.tick(early + 15.);
        let y_mid = p.host().presented(id).press_translate[2];
        assert!(y_mid > y_early && y_mid < 5., "{test_id} y_mid: {y_mid}");
        // Unshortened 60 ms ease-out at 40 ms is ~4.49 px; the shortened reversal has landed.
        p.tick(early + 40.);
        assert!((p.host().presented(id).press_translate[2] - 5.).abs() < 1e-4);

        // Full press (60 ms -> 5.0 px), then release on the full 280 ms overshoot curve:
        // at +140 ms matches web's `yOut140` (-0.437 px), top edge overshooting into row -1.
        p.tick(early + 100.);
        p.frame();
        assert!((p.host().presented(id).press_translate[2] - 5.).abs() < 1e-4);
        p.pointer_up(pt.0, pt.1, early + 100.).unwrap();
        p.tick(early + 240.);
        let y_out_140 = p.host().presented(id).press_translate[2];
        assert!(
            (y_out_140 - -0.437).abs() < 0.01,
            "{test_id} y at 140ms out: {y_out_140}"
        );
        assert!((rect(&mut p, test_id).1 - (base.1 + y_out_140)).abs() < 1e-4);
        if let Some(top) = base_top {
            assert_eq!(pixel(&mut p, pt.0, (top - 2) as f32), [255, 255, 255]);
            let above = pixel(&mut p, pt.0, (top - 1) as f32);
            assert!(
                (64..=192).contains(&above[0]) && above[1] == 255 && above[2] == above[0],
                "overshoot edge inside row -1: {above:?}"
            );
            assert_eq!(pixel(&mut p, pt.0, top as f32), [0, 255, 0]);
        }
        p.tick(early + 400.);
        assert_eq!(p.host().presented(id).press_translate[2], 0.);
        assert!(!p.host().motion());
    }

    // 1b. Spring press-in followed by a timed release shortens by the spring's sampled progress.
    let (spring_id, spring_pt) = target(&mut p, "spring-in");
    assert!(p.pointer_down(spring_pt.0, spring_pt.1, 1200.).unwrap());
    p.tick(1230.);
    p.frame();
    let y_spring_30 = y_of(&p, spring_id);
    assert!(
        (y_spring_30 - 0.500).abs() < 0.01,
        "spring-in y at 30ms: {y_spring_30}"
    );
    p.pointer_up(spring_pt.0, spring_pt.1, 1230.).unwrap();
    let spring_rev_ms = settle_ms(&p).unwrap() - 1230.;
    assert!(
        (spring_rev_ms - 28.0).abs() < 0.5,
        "spring-in shortened linear release: {spring_rev_ms}"
    );
    let spring_mid = 1230. + spring_rev_ms / 2.;
    p.tick(spring_mid);
    assert!(
        (y_of(&p, spring_id) - y_spring_30 / 2.).abs() < 0.01,
        "spring-in linear release midpoint"
    );
    // Re-pressing onto the spring and releasing again keeps shortening against rest.
    assert!(p
        .pointer_down(spring_pt.0, spring_pt.1, spring_mid)
        .unwrap());
    let spring_re = spring_mid + 40.;
    p.tick(spring_re);
    p.frame();
    let y_spring_re = p.host().presented(spring_id).press_translate[2];
    assert!(
        y_spring_re > 0.2 && y_spring_re < 5.,
        "y_spring_re: {y_spring_re}"
    );
    p.pointer_up(spring_pt.0, spring_pt.1, spring_re).unwrap();
    let spring_rev2_ms = settle_ms(&p).unwrap() - spring_re;
    assert!(
        (spring_rev2_ms - 280. * f64::from(y_spring_re / 5.)).abs() < 1.0,
        "spring-in second shortened release: {spring_rev2_ms} for y={y_spring_re}"
    );
    p.tick(spring_re + spring_rev2_ms + 10.);
    assert_eq!(p.host().presented(spring_id).press_translate[2], 0.);
    assert!(!p.host().motion());

    // 2. `:active` alone writes `transition`: in on 60 ms ease-out, back on the platform's row.
    let (only_id, only_pt) = target(&mut p, "only");
    assert!(p.pointer_down(only_pt.0, only_pt.1, 1500.).unwrap());
    p.tick(1530.);
    assert!((p.host().presented(only_id).press_translate[2] - 3.423).abs() < 0.01);
    p.tick(1560.);
    p.frame();
    p.pointer_up(only_pt.0, only_pt.1, 1560.).unwrap();
    if cfg!(target_os = "android") || crate::paint::look::material() {
        let settle = settle_ms(&p).unwrap();
        assert!(
            settle > 1600. && settle < 1700.,
            "Compose spring settle: {settle}"
        );
        p.tick(1600.);
        assert!((p.host().presented(only_id).press_translate[2] - 2.707).abs() < 0.05);
        p.tick(settle + 10.);
    } else if cfg!(windows) {
        assert!((settle_ms(&p).unwrap() - 1910.).abs() < 0.5);
        p.tick(1709.);
        assert_eq!(p.host().presented(only_id).press_translate[2], 5.);
        p.tick(1810.);
        assert!((p.host().presented(only_id).press_translate[2] - 5. * 0.3884).abs() < 0.02);
        p.tick(1920.);
    } else {
        assert!((settle_ms(&p).unwrap() - 1760.).abs() < 0.5);
        p.tick(1660.);
        assert!((p.host().presented(only_id).press_translate[2] - 5. * 0.2287).abs() < 0.02);
        p.tick(1770.);
    }
    assert_eq!(p.host().presented(only_id).press_translate[2], 0.);
    assert!(!p.host().motion());

    // 3. Partial `:active transition`: uncovered `translate` lands at once going in
    //    (never falls back to node's 280 ms list), covered `opacity` moves over 60 ms,
    //    and both release over 280 ms.
    let (partial_id, partial_pt) = target(&mut p, "partial");
    assert!(p.pointer_down(partial_pt.0, partial_pt.1, 2000.).unwrap());
    p.tick(2030.);
    let half_in = p.host().presented(partial_id);
    assert_eq!(half_in.press_translate[2], 5.);
    assert!((half_in.opacity - 0.75).abs() < 1e-4);
    p.tick(2060.);
    p.frame();
    p.pointer_up(partial_pt.0, partial_pt.1, 2060.).unwrap();
    p.tick(2200.);
    let half_out = p.host().presented(partial_id);
    assert!((half_out.press_translate[2] - 2.5).abs() < 1e-4);
    assert!((half_out.opacity - 0.75).abs() < 1e-4);
    p.tick(2350.);
    assert!(!p.host().motion());

    // 4. Clearing `:active transition` to `none` falls back to the node's 280 ms list going in.
    let (cleared_id, cleared_pt) = target(&mut p, "cleared");
    assert!(p.pointer_down(cleared_pt.0, cleared_pt.1, 3000.).unwrap());
    p.tick(3030.);
    p.frame();
    assert!((p.host().presented(cleared_id).press_translate[2] - 3.423).abs() < 0.01);
    p.pointer_up(cleared_pt.0, cleared_pt.1, 3030.).unwrap();
    p.tick(3400.);
    // `press=slow_down` ran on the lift and cleared `:active transition` to `none`.
    assert!(p.pointer_down(cleared_pt.0, cleared_pt.1, 3400.).unwrap());
    p.tick(3430.);
    p.frame();
    assert!((p.host().presented(cleared_id).press_translate[2] - 5. * (30. / 280.)).abs() < 0.01);
    p.pointer_up(cleared_pt.0, cleared_pt.1, 3430.).unwrap();
    p.tick(3800.);
    assert!(!p.host().motion());

    let (base_only_id, base_only_pt) = target(&mut p, "base-only-spring");
    assert!(p
        .pointer_down(base_only_pt.0, base_only_pt.1, 3900.)
        .unwrap());
    p.tick(3930.);
    p.frame();
    let spring_value = y_of(&p, base_only_id);
    assert!((spring_value - 0.500).abs() < 0.01);
    p.pointer_up(base_only_pt.0, base_only_pt.1, 3930.).unwrap();
    let base_only_end = settle_ms(&p).unwrap();
    assert!((base_only_end - 3930. - 280. * f64::from(spring_value / 5.)).abs() < 0.01);
    p.tick(base_only_end);
    assert_eq!(y_of(&p, base_only_id), 0.);
    assert!(!p.host().motion());

    // The incoming list can change while a base spring release is in flight.
    let (enabled_id, enabled_pt) = target(&mut p, "enabled");
    let enable_trigger_id = id_of(&p, "enable-trigger");
    assert!(p.pointer_down(enabled_pt.0, enabled_pt.1, 4000.).unwrap());
    let settled = settle_ms(&p).unwrap() + 10.;
    p.tick(settled);
    p.frame();
    assert!((p.host().presented(enabled_id).press_translate[2] - 5.).abs() < 1e-4);
    assert!(!p.host().motion());
    p.pointer_up(enabled_pt.0, enabled_pt.1, settled).unwrap();
    p.tick(settled + 10.);
    assert_eq!(
        p.host
            .dispatch_at(enable_trigger_id, exact_runner::Event::Press, settled + 10.),
        None
    );
    let re_press_t = settled + 30.;
    p.tick(re_press_t);
    p.frame();
    let y_rel_30 = y_of(&p, enabled_id);
    assert!((y_rel_30 - 4.500).abs() < 0.01, "y={y_rel_30}");
    assert!(p
        .pointer_down(enabled_pt.0, enabled_pt.1, re_press_t)
        .unwrap());
    let enabled_re_in_ms = settle_ms(&p).unwrap() - re_press_t;
    assert!(
        (enabled_re_in_ms - 6.0).abs() < 0.2,
        "ms={enabled_re_in_ms}"
    );
    p.tick(re_press_t + 10.);
    p.frame();
    assert!((y_of(&p, enabled_id) - 5.).abs() < 1e-4);
    p.pointer_up(enabled_pt.0, enabled_pt.1, re_press_t + 10.)
        .unwrap();
    let release_done = settle_ms(&p).unwrap() + 10.;
    p.tick(release_done);
    assert!(!p.host().motion());

    // Delayed step release across clock origins: before-delay (30 ms),
    //     deadline (45 ms) and 2nd step (0 px, 60 ms) match zero-start timing.
    let check_delayed_step =
        |p: &mut Presenter<()>, t: f64, re_at: f64, y_before: f32, want_ms: f64| {
            let (delay_id, delay_pt) = target(p, "delayed-step");
            assert!(p.pointer_down(delay_pt.0, delay_pt.1, t).unwrap());
            p.tick(t + 30.);
            p.frame();
            assert!((y_of(p, delay_id) - 2.5).abs() < 1e-4);
            p.pointer_up(delay_pt.0, delay_pt.1, t + 30.).unwrap();
            p.tick(t + re_at);
            p.frame();
            let y_re = y_of(p, delay_id);
            assert!(
                (y_re - y_before).abs() < 1e-4,
                "t={t} re_at={re_at}: y={y_re}"
            );
            assert!(p.pointer_down(delay_pt.0, delay_pt.1, t + re_at).unwrap());
            let re_in_ms = settle_ms(p).unwrap() - (t + re_at);
            assert!(
                (re_in_ms - want_ms).abs() < 0.2,
                "t={t} re_at={re_at}: {re_in_ms} ms"
            );
            p.tick(t + re_at + want_ms / 2.);
            assert!((y_of(p, delay_id) - (y_before + 5.) / 2.).abs() < 0.02);
            p.tick(t + re_at + want_ms + 1.);
            p.frame();
            assert!((y_of(p, delay_id) - 5.).abs() < 1e-4);
            p.pointer_up(delay_pt.0, delay_pt.1, t + re_at + want_ms + 1.)
                .unwrap();
            p.tick(t + re_at + want_ms + 400.);
            assert_eq!(y_of(p, delay_id), 0.);
            assert!(!p.host().motion());
        };
    for (t, re_at, y_before, want_ms) in [
        (16_000., 130., 1.25f32, 45.),
        (17_000., 200., 0.0f32, 60.),
        (18_000., 60., 2.5f32, 30.),
    ] {
        check_delayed_step(&mut p, t, re_at, y_before, want_ms);
    }

    // 4d. A delayed `linear(0.5 0%, 1 100%) 100ms` press-in paints 2.5 px during
    //     its delay and releasing at 30 ms returns from 2.5 px over 140 ms.
    let (lin_id, lin_pt) = target(&mut p, "delayed-linear");
    assert!(p.pointer_down(lin_pt.0, lin_pt.1, 19_000.).unwrap());
    p.tick(19_030.);
    p.frame();
    assert!((y_of(&p, lin_id) - 2.5).abs() < 1e-4);
    p.pointer_up(lin_pt.0, lin_pt.1, 19_030.).unwrap();
    let lin_rel_ms = settle_ms(&p).unwrap() - 19_030.;
    assert!((lin_rel_ms - 140.).abs() < 0.2, "got {lin_rel_ms} ms");
    p.tick(19_100.);
    assert!((y_of(&p, lin_id) - 1.25).abs() < 0.02);
    p.tick(19_180.);
    assert_eq!(y_of(&p, lin_id), 0.);
    assert!(!p.host().motion());

    // 5. Quick tap released before the first presented frame shows the pressed endpoint
    //    (5 px) for one frame, then releases on the 280 ms overshoot curve.
    let mut quick = boot_source(source);
    quick.presents_pictures(true);
    quick.set_live_clock(Some(std::rc::Rc::new(|| 0.)));
    let (slab_id, slab_pt) = target(&mut quick, "slab");
    assert_eq!(rect(&mut quick, "slab").1, 100.);
    let initial = quick.display_frame().unwrap();
    assert!(quick.display_complete(&initial));
    assert_eq!(quick.picture_presented(initial.carried(), 0.), None);

    assert!(quick.pointer_down(slab_pt.0, slab_pt.1, 0.).unwrap());
    quick.pointer_up(slab_pt.0, slab_pt.1, 5.).unwrap();
    let held_pic = quick.display_frame().unwrap();
    assert!(quick.display_complete(&held_pic));
    assert_eq!(quick.host().presented(slab_id).press_translate[2], 5.);
    let held_rgb = |y: u32| {
        let c = held_pic
            .as_ref()
            .pixel(slab_pt.0 as u32, y)
            .unwrap()
            .demultiply();
        [c.red(), c.green(), c.blue()]
    };
    assert_eq!(held_rgb(104), [255, 255, 255]);
    assert_eq!(held_rgb(105), [0, 255, 0]);

    assert_eq!(quick.picture_presented(held_pic.carried(), 16.), None);
    quick.tick(20.);
    let release_pic = quick.display_frame().unwrap();
    assert!(quick.display_complete(&release_pic));
    assert!((settle_ms(&quick).unwrap() - 300.).abs() < 0.5);
    quick.tick(160.);
    let y_quick_140 = quick.host().presented(slab_id).press_translate[2];
    assert!(
        (y_quick_140 - -0.437).abs() < 0.01,
        "quick tap release at +140ms: {y_quick_140}"
    );
    quick.tick(310.);
    assert_eq!(quick.host().presented(slab_id).press_translate[2], 0.);
    assert!(!quick.host().motion());
    // Paint and scheduling agree at the exact settle deadline, including on release.
    let mut at_end = boot_source(source);
    let (step_id, step_pt) = target(&mut at_end, "step-end");
    assert!(at_end.pointer_down(step_pt.0, step_pt.1, 41.).unwrap());
    let step_end = settle_ms(&at_end).unwrap();
    at_end.tick(step_end);
    at_end.frame();
    assert!(!at_end.host().motion());
    assert_eq!(y_of(&at_end, step_id), 5.);
    at_end.pointer_up(step_pt.0, step_pt.1, step_end).unwrap();
    assert!((settle_ms(&at_end).unwrap() - step_end - 300.).abs() < 1e-9);

    // Re-press at the repeated 50% stop of the shortened release.
    let mut at_stop = boot_source(source);
    let (jump_id, jump_pt) = target(&mut at_stop, "linear-jump");
    assert!(at_stop.pointer_down(jump_pt.0, jump_pt.1, 0.).unwrap());
    at_stop.tick(55.);
    at_stop.frame();
    at_stop.pointer_up(jump_pt.0, jump_pt.1, 55.).unwrap();
    at_stop.tick(109.999);
    assert_eq!(y_of(&at_stop, jump_id), 2.75);
    at_stop.tick(110.);
    assert_eq!(y_of(&at_stop, jump_id), 0.);
    assert!(at_stop.pointer_down(jump_pt.0, jump_pt.1, 110.).unwrap());
    assert_eq!(settle_ms(&at_stop), Some(210.));

    // Exact 1,000 ms -> 1,030 ms -> 1,200 ms re-press hits the 2nd step (0 px, 60 ms).
    quick.presents_pictures(false);
    quick.set_live_clock(None);
    check_delayed_step(&mut quick, 1_000., 200., 0.0, 60.);
}

#[path = "press_paint_rem_tests.rs"]
mod rem_tests;
