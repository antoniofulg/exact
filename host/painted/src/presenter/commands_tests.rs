//! The commands Linux refuses say so in the journal, where an agent reads them.
use super::*;
use crate::presenter::{PainterChoice, PAGE};
use std::path::PathBuf;

const APP: &str = r#"component App
  action start
    startTrace_EXPERIMENTAL()
  action stop
    stopTrace_EXPERIMENTAL(7500)
  view
    column
      button press=start testId="start" height=30
        text "Start"
      button press=stop testId="stop" height=30
        text "Stop"
"#;

fn tap(p: &mut Presenter<()>, name: &str) {
    let kernel = p.host().kernel();
    let view = kernel
        .node_by_key(kernel.find_by_test_id(name)[0])
        .unwrap()
        .id;
    p.tap(view).unwrap();
    p.run_commands(|| ());
}

#[test]
fn a_trace_command_is_refused_in_the_journal() {
    let (mut p, error) = Presenter::boot_with(
        &crate::test_plan(APP),
        (),
        (400., 800.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    tap(&mut p, "start");
    tap(&mut p, "stop");
    let journal = crate::agent::handle(&mut p, r#"{"op":"logs"}"#);
    for name in ["startTrace_EXPERIMENTAL", "stopTrace_EXPERIMENTAL"] {
        assert!(
            journal.contains(&format!(
                "{name} refused: trace recording is on Apple hosts only"
            )),
            "{journal}"
        );
    }
}

#[test]
fn window_full_screen_reaches_the_owner_or_names_the_refusal() {
    let app = APP
        .replace("startTrace_EXPERIMENTAL()", "requestFullscreen()")
        .replace("stopTrace_EXPERIMENTAL(7500)", "exitFullscreen()");
    for (window, reason) in [
        (false, "this host has no window"),
        (true, "not built on this host yet"),
    ] {
        let (mut p, error) = Presenter::boot_with(
            &crate::test_plan(&app),
            (),
            (400., 800.),
            1.,
            PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        if window {
            p.refuse_window_fullscreen();
        }
        tap(&mut p, "start");
        tap(&mut p, "stop");
        let journal = crate::agent::handle(&mut p, r#"{"op":"logs"}"#);
        for name in ["requestFullscreen", "exitFullscreen"] {
            assert!(
                journal.contains(&format!("{name} refused: {reason}")),
                "{journal}"
            );
        }

        let commands = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = commands.clone();
        p.set_window_fullscreen(move |enter| {
            seen.borrow_mut().push(enter);
            Ok(())
        });
        tap(&mut p, "start");
        tap(&mut p, "stop");
        assert_eq!(*commands.borrow(), [true, false]);
    }
}

// `openURL(url, id)`: `change` at `id` hears whether the URL opened; the
// headless host opens nothing, so it hears `failed`.
#[test]
fn an_open_is_answered_at_the_named_element() {
    const OPEN: &str = r#"component App
  state heard = ""
  action open
    openURL("https://example.com/", "opened")
  action answered(value: string)
    heard = value
  view
    column
      button press=open testId="open" height=30
        text "Open"
      input id="opened" display="none" change=answered
      text heard testId="heard"
"#;
    let (mut p, error) = Presenter::boot_with(
        &crate::test_plan(OPEN),
        (),
        (400., 800.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    tap(&mut p, "open");
    let tree = crate::agent::handle(&mut p, r#"{"op":"tree"}"#);
    assert!(tree.contains("\"failed\""), "{tree}");
}

#[test]
fn scroll_by_moves_the_page_clamps_both_ends_and_leaves_child_scrollers_alone() {
    const TALL: &str = r#"component App
  state divisor = 0
  action down
    scrollBy(0, 200)
  action right
    scrollBy(50, 0)
  action nonFinite
    scrollBy(1 / divisor, 1 / divisor)
  action toEnd
    scrollBy(99999, 99999)
  action toStart
    scrollBy(-99999, -99999)
  action childDown
    scrollBy("child", 0, 80)
  action childEnd
    scrollBy("child", 0, 1 / divisor)
  view
    column width=600
      button "Down" press=down testId="down" height=30
      button "Right" press=right testId="right" height=30
      button "NonFinite" press=nonFinite testId="non-finite" height=30
      button "End" press=toEnd testId="end" height=30
      button "Start" press=toStart testId="start" height=30
      button "Child" press=childDown testId="child-down" height=30
      button "Child end" press=childEnd testId="child-end" height=30
      scroll id="child" testId="child" width=200 height=100
        column height=500
          text "inner"
      column height=1500
        text "spacer"
"#;
    let (mut p, error) = Presenter::boot_with(
        &crate::test_plan(TALL),
        (),
        (400., 600.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let _ = p.frame();
    let child = {
        let k = p.host().kernel();
        k.node_by_key(k.find_by_test_id("child")[0]).unwrap().id
    };
    tap(&mut p, "child-down");
    assert_eq!(p.scroll_of(child), (0., 80.));
    assert_eq!(p.page, (0., 0.));

    // Page moves by (x, y) while the scrollable child stays put; non-finite deltas read as zero.
    tap(&mut p, "down");
    assert_eq!(p.page, (0., 200.));
    assert_eq!(p.scroll_of(child), (0., 80.));
    tap(&mut p, "right");
    assert_eq!(p.page, (50., 200.));
    assert_eq!(p.scroll_of(child), (0., 80.));
    tap(&mut p, "non-finite");
    assert_eq!(p.page, (50., 200.));

    // Clamped at both ends.
    let doc = p.live_document();
    tap(&mut p, "end");
    assert_eq!(p.page, (doc.0 - 400., doc.1 - 600.));
    tap(&mut p, "start");
    assert_eq!(p.page, (0., 0.));
    assert_eq!(p.scroll_of(child), (0., 80.));
    tap(&mut p, "child-end");
    assert_eq!(p.scroll_of(child), (0., 400.));

    // Zero travel moves zero with no refusal.
    const SHORT: &str = r#"component App
  action down
    scrollBy(0, 200)
  view
    column
      button "Down" press=down testId="down" height=30
"#;
    let (mut s, error) = Presenter::boot_with(
        &crate::test_plan(SHORT),
        (),
        (400., 600.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let _ = s.frame();
    tap(&mut s, "down");
    assert_eq!(s.page, (0., 0.));
    let logs = crate::agent::handle(&mut s, r#"{"op":"logs"}"#);
    assert!(!logs.contains("refused"), "{logs}");
}

#[test]
fn scroll_by_on_a_displayed_page_updates_timelines_and_composes_with_later_scrolls() {
    let app = r#"keyframes progress
  from opacity=0.1
  to opacity=1

component App
  action down
    scrollBy(0, 200)
  action downThenTop
    scrollBy(0, 200)
    scrollIntoView("top", behavior="instant")
  action downThenVisible
    scrollBy(0, 200)
    scrollIntoView("mid", block="nearest")
  view
    column
      button "Down" id="top" press=down testId="down" height=30
      button "Then top" press=downThenTop testId="down-top" height=30
      button "Then visible" press=downThenVisible testId="down-visible" height=30
      box testId="bar" width=200 height=10 animation="progress 1s linear both" animation-timeline="scroll(root y)"
      box height=200
      box id="mid" height=40
      box height=1600
"#;
    let plan = crate::test_plan(app);
    for (input, expected) in [
        ("down", 200.),
        ("reveal-top", 0.),
        ("reveal-visible", 200.),
        ("absolute", 500.),
        ("wheel", 250.),
    ] {
        let (mut p, error) = Presenter::boot_with(
            &plan,
            (),
            (400., 600.),
            1.,
            PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert_eq!(error, None);
        let first = p.display_frame().unwrap();
        assert!(p.display_complete(&first));
        let bar = {
            let k = p.host().kernel();
            k.node_by_key(k.find_by_test_id("bar")[0]).unwrap().id
        };
        let at_top = p.host().presented(bar).opacity;
        match input {
            "down" => {
                tap(&mut p, "down");
                assert!(p.host().presented(bar).opacity > at_top);
            }
            "reveal-top" => tap(&mut p, "down-top"),
            "reveal-visible" => tap(&mut p, "down-visible"),
            "absolute" => {
                tap(&mut p, "down");
                assert_eq!(p.scroll_to(PAGE, (0., expected)), Some((0., expected)));
            }
            "wheel" => {
                tap(&mut p, "down");
                p.wheel_at(300., 200., 0., 50.);
            }
            _ => unreachable!(),
        }
        let next = p.display_frame().unwrap();
        assert!(p.display_complete(&next));
        assert_eq!((p.boxes_page.1, p.page.1), (expected, expected), "{input}");
    }
}

/// Refocusing an already-focused hosted field with a different `preventScroll`
/// flag must not queue a fresh `Request::Keyboard` (which would reopen a
/// dismissed Android IME); transferring focus to another hosted field carries
/// the flag on that request (expo/exact#2782).
#[test]
fn hosted_keyboard_request_deduplicates_on_editing_and_field_only() {
    struct Metrics;
    impl crate::fields::FieldMetrics for Metrics {
        fn measure(
            &self,
            face: &crate::fields::FieldFace,
            _: &str,
            width: Option<f32>,
        ) -> [f32; 3] {
            [width.unwrap_or(100.0), face.size * 1.25, face.size]
        }
    }
    let metrics: &'static Metrics = Box::leak(Box::new(Metrics));
    let _hosted = crate::fields::host_here(metrics, 1.0);
    const FIELDS: &str = r#"component App
  action focusA
    focus("a")
  action focusAQuiet
    focus("a", preventScroll=true)
  action focusBQuiet
    focus("b", preventScroll=true)
  action focusCQuietThenDefault
    focus("c", preventScroll=true)
    focus("c")
  action focusDDefaultThenQuiet
    focus("d")
    focus("d", preventScroll=true)
  view
    column width=300 height=400
      button "A" press=focusA testId="goA" height=30
      button "A quiet" press=focusAQuiet testId="goAQuiet" height=30
      button "B quiet" press=focusBQuiet testId="goBQuiet" height=30
      button "C" press=focusCQuietThenDefault testId="goC" height=30
      button "D" press=focusDDefaultThenQuiet testId="goD" height=30
      input id="a" testId="a" value="" width=200 height=30
      input id="b" testId="b" value="" width=200 height=30
      input id="c" testId="c" value="" width=200 height=30
      input id="d" testId="d" value="" width=200 height=30
"#;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(FIELDS),
        (),
        (300., 400.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.serve_requests();
    let view_id = |p: &Presenter<()>, name: &str| {
        let kernel = p.host().kernel();
        kernel
            .node_by_key(kernel.find_by_test_id(name)[0])
            .unwrap()
            .id
    };
    let (a, b, c, d) = (
        view_id(&p, "a"),
        view_id(&p, "b"),
        view_id(&p, "c"),
        view_id(&p, "d"),
    );
    let take_keyboard = |p: &mut Presenter<()>| {
        p.tell_shell();
        let reqs: Vec<_> = p
            .requests
            .queued
            .iter()
            .filter_map(|(_, r)| match r {
                Request::Keyboard(kind, field, prevent) => Some((*kind, *field, *prevent)),
                _ => None,
            })
            .collect();
        let _ = p.take_requests();
        reqs
    };
    let _ = take_keyboard(&mut p);

    tap(&mut p, "goA");
    assert_eq!(take_keyboard(&mut p), [(1, a, false)]);

    // Simulate dismissing the IME while `a` keeps focus; flipping preventScroll on `a`
    // must not queue another Keyboard request.
    tap(&mut p, "goAQuiet");
    assert_eq!(take_keyboard(&mut p), []);
    tap(&mut p, "goA");
    assert_eq!(take_keyboard(&mut p), []);

    // Transferring focus to `b` queues one Keyboard request carrying `preventScroll=true`.
    tap(&mut p, "goBQuiet");
    assert_eq!(take_keyboard(&mut p), [(1, b, true)]);

    // A same-turn no-op `focus(id)` after `focus(id, preventScroll=true)` preserves the
    // `preventScroll=true` from the call that moved focus; the reverse preserves `false`.
    tap(&mut p, "goC");
    assert_eq!(take_keyboard(&mut p), [(1, c, true)]);
    tap(&mut p, "goD");
    assert_eq!(take_keyboard(&mut p), [(1, d, false)]);
}
