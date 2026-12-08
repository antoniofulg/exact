//! Inline geometry follows the acknowledged paragraph and its identities.
use super::*;

fn baseline_of(p: &mut Presenter<Empty>, id: ViewId) -> Option<f64> {
    let reply: serde_json::Value = serde_json::from_str(&p.layout_json(Some(id), false)).unwrap();
    reply["node"]["space"]["baseline"].as_f64()
}

#[test]
fn text_baselines_follow_the_row_and_the_acknowledged_padding() {
    let source = r#"component App
  state inset = 2
  action grow
    inset = 30
  view
    column
      box press=grow testId="grow" height=20
      row align-items="baseline"
        text "Large" testId="large" font-size=32
        text "Small" testId="small" font-size=13
      text "Moving" testId="moving" padding-top=inset
"#;
    let (mut p, _, _) = boot_app(source);
    let first = submit(&mut p).unwrap();
    assert!(complete(&mut p, &first));
    let large = id(&p, "large");
    let small = id(&p, "small");
    let moving = id(&p, "moving");
    let grow = id(&p, "grow");
    let a = baseline_of(&mut p, large).unwrap();
    let b = baseline_of(&mut p, small).unwrap();
    assert!((a - b).abs() <= 0.5, "{a} vs {b}");
    assert!(p.rect_of(large).unwrap().1 < p.rect_of(small).unwrap().1);
    assert_eq!(baseline_of(&mut p, grow), None);
    let y = baseline_of(&mut p, moving).unwrap();
    viewport_action(&mut p, "grow");
    let next = submit(&mut p).unwrap();
    assert_eq!(baseline_of(&mut p, moving), Some(y));
    assert!(complete(&mut p, &next));
    assert!((baseline_of(&mut p, moving).unwrap() - y - 28.).abs() <= 0.01);
}

#[test]
fn inline_geometry_keeps_sibling_ownership_and_placement_until_successful_ack() {
    let source = format!(
        r#"component App
  state showing = true
  action hide
    showing = false
  view
    column
      box press=hide testId="hide" height=20
      scroll testId="port" width=200 height=100
        text font-size=16 line-height="20px" white-space="pre-wrap" padding=(showing ? 8 : 0)
          if showing
            text "{}"
          text "Tail" id="tail" testId="tail"
"#,
        "Line\\n".repeat(12)
    );
    let (mut p, _, fail) = boot_app(&source);
    let first = submit(&mut p).unwrap();
    assert!(complete(&mut p, &first));
    let tail = id(&p, "tail");
    let before = p.rect_of(tail).unwrap();
    let baseline = baseline_of(&mut p, tail).unwrap();
    assert!(baseline > f64::from(before.1) && baseline < f64::from(before.1 + before.3));
    assert!(before.1 > 200., "{before:?}");
    let key = p.host.kernel().node(tail).unwrap().key;
    let parent = p.host.kernel().node(tail).unwrap().parent;
    let pending = submit(&mut p).unwrap();
    viewport_action(&mut p, "hide");
    assert_eq!(p.host.kernel().node(tail).unwrap().key, key);
    assert_eq!(p.host.kernel().node(tail).unwrap().parent, parent);
    assert_eq!(p.rect_of(tail), Some(before), "pending sibling removal");
    assert!(complete(&mut p, &pending));
    assert_eq!(
        p.rect_of(tail),
        Some(before),
        "acknowledging older siblings"
    );
    fail.set(true);
    let failed = submit(&mut p).unwrap();
    assert!(!p.last_frame_succeeded);
    assert_eq!(p.rect_of(tail), Some(before));
    assert!(complete(&mut p, &failed));
    assert_eq!(p.rect_of(tail), Some(before), "failed replacement");
    assert_eq!(baseline_of(&mut p, tail), Some(baseline));
    p.scroll_element_into_view(&["tail".into(), "nearest".into()]);
    assert!(p.scroll_of(id(&p, "port")).1 > 100.);
    fail.set(false);
    let next = submit(&mut p).unwrap();
    assert_eq!(p.rect_of(tail), Some(before), "unacknowledged replacement");
    assert!(complete(&mut p, &next));
    let after = p.rect_of(tail).unwrap();
    assert!(after.0 < before.0 && after.1 < 40., "{after:?}");
}

#[test]
fn inline_geometry_keeps_canonical_run_indices_after_an_image() {
    let source = r#"component App
  view
    text font-size=16 line-height="20px"
      image width=32 height=16
      text "Tail" testId="tail"
"#;
    for display in [false, true] {
        let (mut p, _, _) = boot_app(source);
        if display {
            let frame = submit(&mut p).unwrap();
            assert!(complete(&mut p, &frame));
        }
        let tail = id(&p, "tail");
        let rect = p.rect_of(tail).expect("text after an image has geometry");
        assert!((rect.0 - 32.).abs() < 0.01 && rect.2 > 20., "{rect:?}");
    }
}

#[test]
fn inline_witness_and_scroll_geometry_survive_spatial_transforms() {
    for attrs in ["translate=\"0 0 10px\"", "rotate=\"x 30deg\""] {
        projected_inline(attrs);
    }
}

fn projected_inline(attrs: &str) {
    let source = format!(
        r#"component App
  view
    scroll testId="port" width=200 height=100
      column testId="container" width=200 height=300
        text testId="paragraph" font-size=16 line-height="20px" white-space="pre-wrap" {attrs} transform-origin="0 0"
          text "{}"
          text "Tail" id="tail" testId="tail"
"#,
        "Line\\n".repeat(12)
    );
    let (mut p, _, _) = boot_app(&source);
    let first = submit(&mut p).unwrap();
    assert!(complete(&mut p, &first));
    let tail = id(&p, "tail");
    assert!(p.box_of(id(&p, "paragraph")).unwrap().projected());
    let before = p.rect_of(tail).expect(attrs);
    assert!(before.1 > 150., "{attrs}: {before:?}");
    let pending = submit(&mut p).unwrap();
    p.scroll_element_into_view(&["tail".into(), "nearest".into()]);
    let offset = p.scroll_of(id(&p, "port"));
    assert!(offset.1 > 100., "{attrs}: {offset:?}");
    assert!(complete(&mut p, &pending));
    let scrolled = submit(&mut p).unwrap();
    assert!(complete(&mut p, &scrolled));
    let rect = p.rect_of(tail).unwrap();
    assert!(
        rect.1 >= 0. && rect.1 + rect.3 <= 100.01,
        "{attrs}: {rect:?}"
    );
    p.scroll_element_into_view(&["tail".into(), "nearest".into()]);
    assert_eq!(p.scroll_of(id(&p, "port")), offset, "{attrs}");
}

#[test]
fn inline_frame_failed_submission_keeps_the_acknowledged_paragraph() {
    let source = r#"component App
  state large = false
  state box = [0, 0, 0, 0, 0, 1]
  action change
    large = true
  action read
    let f = frame("run")
    box = [f.x, f.y, f.width, f.height, f.provisional ? 1 : 0, f.unavailable ? 1 : 0]
  view
    column
      button testId="change" press=change
        text "change"
      button testId="read" press=read
        text "read"
      text width=300
        text "Hi" id="run" testId="run" font-size=(large ? 32 : 16)
"#;
    let read_run = |p: &mut Presenter<Empty>| -> [f64; 6] {
        let btn = id(p, "read");
        assert!(p
            .host
            .dispatch_at(btn, Event::Press, p.host.now())
            .is_none());
        let exact_runner::Value::List(v) = p.host.runner().slot("box").unwrap() else {
            panic!()
        };
        std::array::from_fn(|i| match v[i] {
            exact_runner::Value::Number(n) => n,
            _ => panic!(),
        })
    };
    let (mut p, _, fail) = boot_app(source);
    let first = submit(&mut p).unwrap();
    assert!(complete(&mut p, &first));
    let run = id(&p, "run");
    let before = read_run(&mut p);
    assert_eq!(before[4], 0.0, "not provisional: {before:?}");
    assert_eq!(before[5], 0.0, "available: {before:?}");
    let rect = p.rect_of(run).unwrap();
    let change = id(&p, "change");
    assert!(p.host.dispatch_at(change, Event::Press, 1.).is_none());
    assert!(p.after_commit().is_none());
    fail.set(true);
    let failed = submit(&mut p).unwrap();
    assert!(!p.last_frame_succeeded);
    let during = read_run(&mut p);
    assert_eq!(during[..4], before[..4]);
    assert_eq!(during[4], 1.0, "layout moved ahead of acknowledged picture");
    assert_eq!(during[5], 0.0);
    assert!(complete(&mut p, &failed));
    let after_fail = read_run(&mut p);
    assert_eq!(after_fail[..4], before[..4]);
    assert_eq!(after_fail[4], 1.0);
    assert_eq!(after_fail[5], 0.0);
    assert_eq!(p.rect_of(run), Some(rect));
    fail.set(false);
    let next = submit(&mut p).unwrap();
    assert!(complete(&mut p, &next));
    let after = read_run(&mut p);
    assert_eq!(after[4], 0.0);
    assert_eq!(after[5], 0.0);
    assert!((after[3] - before[3] * 2.).abs() < 0.001);
    assert!((p.rect_of(run).unwrap().3 - rect.3 * 2.).abs() < 0.001);
}

#[test]
fn inline_witness_allows_geometry_and_scroll_into_view_after_acknowledgement() {
    let source = format!(
        r#"component App
  view
    scroll testId="port" width=200 height=100
      text font-size=16 line-height="20px" white-space="pre-wrap"
        text "{}"
        text testId="group" id="group"
          text "Tail" id="tail" testId="tail"
"#,
        "Line\\n".repeat(12)
    );
    for pending in [false, true] {
        let (mut p, _, _) = boot_app(&source);
        let first = submit(&mut p).unwrap();
        assert!(complete(&mut p, &first));
        let tail = id(&p, "tail");
        let group = id(&p, "group");
        assert!(p.inline_box(tail).is_some());
        assert!(p.boxes.iter().all(|b| b.id != tail && b.id != group));
        let next = pending.then(|| submit(&mut p).unwrap());
        assert!(p.rect_of(tail).is_some(), "the acknowledged inline leaf");
        assert!(p.rect_of(group).is_some(), "the inline ancestor");
        p.scroll_element_into_view(&["tail".into(), "nearest".into()]);
        let port = id(&p, "port");
        let offset = p.scroll_of(port);
        assert!(offset.1 > 100., "pending={pending}: {offset:?}");
        if let Some(next) = next {
            assert!(complete(&mut p, &next));
        }
        let scrolled = submit(&mut p).unwrap();
        assert!(complete(&mut p, &scrolled));
        let (_, y, _, height) = p.box_of(tail).unwrap().rect;
        assert!(y >= 0. && y + height <= 100.01, "{y}, {height}");
        p.scroll_element_into_view(&["group".into(), "nearest".into()]);
        assert_eq!(p.scroll_of(port), offset);
    }
}

const INLINE_APP: &str = r#"component App
  state showing = true
  action hide
    showing = false
  action show
    showing = true
  view
    column
      box press=hide testId="hide" height=20
      box press=show testId="show" height=20
      text testId="paragraph" font-size=16
        text "Before "
        if showing
          text testId="group"
            text "Tail" id="tail" testId="tail"
      text testId="other" font-size=16
        text "Other "
"#;

#[test]
fn inline_witness_failed_and_pending_frames_cannot_authorize_new_children() {
    let (mut p, _, fail) =
        boot_app(&INLINE_APP.replace("state showing = true", "state showing = false"));
    let first = submit(&mut p).unwrap();
    assert!(complete(&mut p, &first));
    viewport_action(&mut p, "show");
    let tail = id(&p, "tail");
    fail.set(true);
    let failed = submit(&mut p).unwrap();
    assert!(!p.last_frame_succeeded);
    assert_eq!(p.rect_of(tail), None);
    assert!(complete(&mut p, &failed));
    assert_eq!(p.rect_of(tail), None);
    fail.set(false);
    let next = submit(&mut p).unwrap();
    assert_eq!(p.rect_of(tail), None, "submission alone authorizes nothing");
    assert!(complete(&mut p, &next));
    assert!(p.rect_of(tail).is_some());
}

#[test]
fn inline_witness_obsolete_frames_cannot_authorize_replaced_children() {
    for reload in [false, true] {
        let (mut p, _, _) = boot_app(INLINE_APP);
        let first = submit(&mut p).unwrap();
        assert!(complete(&mut p, &first));
        let tail = id(&p, "tail");
        assert!(p.rect_of(tail).is_some());
        let key = p.host.kernel().node(tail).unwrap().key;
        let obsolete = submit(&mut p).unwrap();
        if reload {
            p.reload(&crate::test_plan(INLINE_APP), Empty).unwrap();
            assert_eq!(id(&p, "tail"), tail, "reload reuses the wire id");
            assert_eq!(p.host.kernel().node(tail).unwrap().key, key);
        } else {
            viewport_action(&mut p, "hide");
            viewport_action(&mut p, "show");
            let current = id(&p, "tail");
            assert_ne!(p.host.kernel().node(current).unwrap().key, key);
        }
        let current = id(&p, "tail");
        assert_eq!(p.rect_of(current), None);
        assert!(complete(&mut p, &obsolete));
        assert_eq!(p.rect_of(current), None);
        let next = submit(&mut p).unwrap();
        assert!(complete(&mut p, &next));
        assert!(p.rect_of(current).is_some());
    }
}

#[test]
fn inline_witness_reparented_ancestors_require_a_new_acknowledgement() {
    use exact_kernel::Op;
    let (mut p, _, _) = boot_app(INLINE_APP);
    let first = submit(&mut p).unwrap();
    assert!(complete(&mut p, &first));
    let tail = id(&p, "tail");
    let group = id(&p, "group");
    assert!(p.rect_of(tail).is_some());
    let key = p.host.kernel().node(tail).unwrap().key;
    let parent = p.host.kernel().node(tail).unwrap().parent;
    let obsolete = submit(&mut p).unwrap();
    let paragraph = id(&p, "paragraph");
    let other = id(&p, "other");
    let from = p
        .host
        .kernel()
        .node(paragraph)
        .unwrap()
        .children()
        .into_iter()
        .filter(|id| *id != group)
        .collect();
    let mut to = p.host.kernel().node(other).unwrap().children();
    to.push(group);
    let receipt = p
        .host
        .runner_mut()
        .kernel_mut()
        .apply(
            0,
            0,
            &[
                Op::SetChildren {
                    id: paragraph,
                    children: from,
                },
                Op::SetChildren {
                    id: other,
                    children: to,
                },
            ],
        )
        .unwrap();
    let now = p.host.now();
    p.host.row_dirty.commit(&receipt, now);
    p.host.layout().unwrap();
    p.dirty = true;
    assert_eq!(p.host.kernel().node(tail).unwrap().key, key);
    assert_eq!(p.host.kernel().node(tail).unwrap().parent, parent);
    assert_eq!(p.rect_of(group), None);
    assert_eq!(
        p.rect_of(tail),
        None,
        "its ancestor moved to another paragraph"
    );
    assert!(complete(&mut p, &obsolete));
    assert_eq!(p.rect_of(tail), None);
    let next = submit(&mut p).unwrap();
    assert!(complete(&mut p, &next));
    assert!(p.rect_of(group).is_some());
    assert!(p.rect_of(tail).is_some());
}

fn boot_inline_slop(source: &str) -> Presenter<Empty> {
    let (p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(source),
        Empty,
        (340., 240.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p
}

fn inline_band(p: &mut Presenter<Empty>, inline_id: ViewId) -> (f32, f32, f32, f32) {
    let r = p.rect_of(inline_id).expect("inline rect");
    assert!(r.2 > 0.0 && r.3 > 0.0, "empty inline rect: {r:?}");
    (r.0, r.1, r.0 + r.2, r.1 + r.3)
}

fn text_of<'a>(p: &'a Presenter<Empty>, name: &str) -> &'a str {
    p.host
        .kernel()
        .node(id(p, name))
        .unwrap()
        .props
        .str(PropId::Text)
        .unwrap()
}

#[test]
fn inline_run_mouse_release_uses_live_hit_slop_after_pointerdown() {
    let shrink_src = r#"component App
  state shrunk = false
  state taps = 0
  action onDown
    shrunk = true
  action onPress
    taps = taps + 1
  view
    column padding=40 gap=24 width=300
      text testId="p" width=240 font-size=20 line-height=1.2
        text "ShrinkMe" testId="word" pointerdown=onDown press=onPress -exact-hit-slop=(shrunk ? "0px" : "8px 0px")
      text `${taps}` testId="taps"
"#;
    let mut p = boot_inline_slop(shrink_src);
    p.set_pointer_kind(PointerKind::Mouse);
    let f1 = submit(&mut p).unwrap();
    assert!(complete(&mut p, &f1));

    let word = id(&p, "word");
    let (x0, _, x1, y1) = inline_band(&mut p, word);
    let (x, y) = ((x0 + x1) * 0.5, y1 + 4.0);
    assert_eq!(p.hit(x, y), Some(word));
    p.pointer_down(x, y, 0.).unwrap();
    p.pointer_up(x, y, 16.).unwrap();
    assert_eq!(
        text_of(&p, "taps"),
        "0",
        "mouse release must cancel when pointerdown shrank inline slop to zero"
    );

    let grow_src = r#"component App
  state grown = false
  state taps = 0
  action onDown
    grown = true
  action onPress
    taps = taps + 1
  view
    column padding=40 gap=24 width=300
      text testId="p" width=240 font-size=20 line-height=1.2
        text "GrowMe" testId="word" pointerdown=onDown press=onPress -exact-hit-slop=(grown ? "10px 0px" : "0px")
      text `${taps}` testId="taps"
"#;
    let mut gp = boot_inline_slop(grow_src);
    gp.set_pointer_kind(PointerKind::Mouse);
    let g1 = submit(&mut gp).unwrap();
    assert!(complete(&mut gp, &g1));

    let gword = id(&gp, "word");
    let (gx0, gy0, gx1, gy1) = inline_band(&mut gp, gword);
    let gx = (gx0 + gx1) * 0.5;
    gp.pointer_down(gx, (gy0 + gy1) * 0.5, 0.).unwrap();
    gp.pointer_up(gx, gy1 + 6.0, 16.).unwrap();
    assert_eq!(
        text_of(&gp, "taps"),
        "1",
        "mouse release must commit when pointerdown grew inline slop before acknowledgement"
    );
}

#[test]
fn inline_run_touch_and_published_hits_use_acknowledged_hit_slop() {
    for feedback_style in ["", " -exact-press-opacity=0.5"] {
        let src = format!(
            r#"component App
  state shrunk = false
  state taps = 0
  action onDown
    shrunk = true
  action onPress
    taps = taps + 1
  view
    column padding=40 gap=20 width=300
      text testId="p" width=240 font-size=20 line-height=1.2
        text "HoldMe" testId="word" pointerdown=onDown press=onPress -exact-hit-slop=(shrunk ? "0px" : "8px 0px"){feedback_style}
      text `${{taps}}` testId="taps"
"#
        );
        let mut p = boot_inline_slop(&src);
        p.set_pointer_kind(PointerKind::Touch);
        let f1 = submit(&mut p).unwrap();
        assert!(complete(&mut p, &f1));

        let word = id(&p, "word");
        let (x0, _, x1, y1) = inline_band(&mut p, word);
        let (x, y) = ((x0 + x1) * 0.5, y1 + 4.0);
        p.pointer_down(x, y, 0.).unwrap();
        assert!(p.set_safe_area([1., 0., 0., 0.]).is_none());
        assert_eq!(
            p.hit(x, y),
            Some(word),
            "published hit must keep acknowledged slop after unrelated safe-area change ({feedback_style})"
        );
        p.pointer_up(x, y, 16.).unwrap();
        assert_eq!(
            text_of(&p, "taps"),
            "1",
            "touch release before frame ACK must use acknowledged slop ({feedback_style})"
        );
    }

    let env_src = r#"component App
  state shrunk = false
  state taps = 0
  action shrink
    shrunk = true
  action onPress
    taps = taps + 1
  view
    column padding=40 gap=20 width=300
      button testId="shrink" height=24 press=shrink
        text "shrink"
      text testId="p" width=240 font-size=20 line-height=1.2
        text "EnvWord" testId="word" press=onPress -exact-hit-slop-left=(shrunk ? "0px" : "env(safe-area-inset-left)")
      text `${taps}` testId="taps"
"#;
    let mut ep = boot_inline_slop(env_src);
    assert!(ep.set_safe_area([0., 0., 0., 10.]).is_none());
    let ef1 = submit(&mut ep).unwrap();
    assert!(complete(&mut ep, &ef1));
    let sr = ep.rect_of(id(&ep, "shrink")).unwrap();
    let now = ep.host.now();
    ep.pointer_down(sr.0 + 10.0, sr.1 + 10.0, now).unwrap();
    ep.pointer_up(sr.0 + 10.0, sr.1 + 10.0, now + 16.).unwrap();
    assert!(ep.set_safe_area([0., 0., 0., 14.]).is_none());
    let eword = id(&ep, "word");
    let (ex0, ey0, _, ey1) = inline_band(&mut ep, eword);
    assert_eq!(
        ep.hit(ex0 - 12.0, (ey0 + ey1) * 0.5),
        Some(eword),
        "published hit must reevaluate acknowledged env() slop without reading unacknowledged live style"
    );
}
