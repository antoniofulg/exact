//! Attached-display, nested, cyclic, and zoomed-scroll tests for popover
//! block `anchor()` placement (LLP 1021 D2, #3150).
use super::*;

fn commit_only(p: &mut Presenter<()>, action: &str, args: Vec<Value>) {
    let receipt = p.host.runner_mut().act(action, args).unwrap();
    let timed = exact_runner::Timed {
        at_ms: p.host.now(),
        receipt,
    };
    assert_eq!(p.host.commit(&[timed], None), None);
    assert_eq!(p.after_commit(), None);
    p.run_commands(|| ());
}

fn submit_dirty(p: &mut Presenter<()>) -> usize {
    let mut frames = 0;
    while p.dirty() {
        let frame = p.display_frame().unwrap();
        assert!(p.display_complete(&frame));
        frames += 1;
        assert!(frames <= 2, "display stayed dirty after {frames} frames");
    }
    frames
}

/// On an attached display, a card reads post-handler source geometry on its
/// first submitted frame: moving a source from near the bottom to the middle
/// in the open action does not remember a flip, revealing in the open action
/// anchors immediately, and hiding then re-showing the source re-anchors in
/// one frame.
#[test]
fn attached_display_reads_post_handler_source_geometry_in_one_frame() {
    let source = r#"
component App
  state y = 540
  state shown = false
  state toggleShown = true
  action moveAndOpen
    y = 260
    showPopover("moved", source="s-move")
  action revealAndOpen
    shown = true
    showPopover("revealed", source="s-reveal")
  action openToggle
    showPopover("toggled", source="s-toggle")
  action setToggle(v: bool)
    toggleShown = v
  view
    main height="100%"
      box id="s-move" position="absolute" left=100 top=y width=40 height=20
      box id="s-reveal" position="absolute" left=100 top=260 width=40 height=20 display=(shown ? "block" : "none")
      box id="s-toggle" position="absolute" left=100 top=270 width=40 height=20 display=(toggleShown ? "block" : "none")
      column id="moved" testId="moved" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" height=80 position-try-fallbacks="flip-block"
        text "Moved"
      column id="revealed" testId="revealed" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" height=80
        text "Revealed"
      column id="toggled" testId="toggled" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" margin-top=10 height=80
        text "Toggled"
"#;
    let mut p = boot(source, (400., 600.), true);
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));

    // Same-action move from y=540 to y=260 opens below (y=280), not flipped above (y=180).
    commit_only(&mut p, "moveAndOpen", vec![]);
    assert_eq!(submit_dirty(&mut p), 1);
    assert!(!p.dirty());
    let got = p.rect_of(id(&p, "moved"));
    assert!(close(got, [14., 280., 372., 80.], 0.01), "moved: {got:?}");

    // Same-action reveal (display="none" -> "block") anchors in one frame.
    commit_only(&mut p, "revealAndOpen", vec![]);
    assert_eq!(submit_dirty(&mut p), 1);
    assert!(!p.dirty());
    let got = p.rect_of(id(&p, "revealed"));
    assert!(
        close(got, [14., 280., 372., 80.], 0.01),
        "revealed: {got:?}"
    );

    // Hide then re-show while open: returns to y=300 in one frame.
    commit_only(&mut p, "openToggle", vec![]);
    assert_eq!(submit_dirty(&mut p), 1);
    assert!(close(
        p.rect_of(id(&p, "toggled")),
        [14., 300., 372., 80.],
        0.01
    ));
    commit_only(&mut p, "setToggle", vec![Value::Bool(false)]);
    assert_eq!(submit_dirty(&mut p), 1);
    assert!(close(
        p.rect_of(id(&p, "toggled")),
        [14., 10., 372., 80.],
        0.01
    ));
    commit_only(&mut p, "setToggle", vec![Value::Bool(true)]);
    assert_eq!(submit_dirty(&mut p), 1);
    assert!(!p.dirty());
    let got = p.rect_of(id(&p, "toggled"));
    assert!(close(got, [14., 300., 372., 80.], 0.01), "reshown: {got:?}");
}

/// Two open manual cards where card1's source sits inside card2 converge in
/// one frame when card2 precedes card1 in top-layer order (`[card2, card1]`).
/// Reopening card2 puts it after card1 (`[card1, card2]`): per CSS Anchor
/// Positioning §3.3, an anchor in a later top-layer entry is unavailable, so
/// card1 stays at `y=0` (matching Chromium).
#[test]
fn nested_manual_cards_honor_top_layer_order_and_converge_in_one_frame() {
    let source = |place1: &str, place2: &str| {
        format!(
            r#"
component App
  state y = 200
  action open2
    showPopover("card2", source="page-src")
  action open1
    showPopover("card1", source="inner-src")
  action close2
    hidePopover("card2")
  action moveSrc(next: number)
    y = next
  view
    main height="100%"
      scroll testId="page" position="absolute" inset=0
        box height=1200
        box id="page-src" position="absolute" left=100 top=y width=40 height=20
        column id="card2" testId="card2" popover="manual" padding=0 border-width=0 {place2} width=120 height=60
          box id="inner-src" width=40 height=20
        column id="card1" testId="card1" popover="manual" padding=0 border-width=0 {place1} width=80 height=40
          text "Inner"
"#
        )
    };
    let cases = [
        (
            "position-area=\"bottom span-right\"",
            "position-area=\"bottom span-right\"",
            false,
            false,
        ),
        (
            "position-area=\"bottom span-right\"",
            "position-area=\"bottom span-right\"",
            true,
            false,
        ),
        (
            "left=14 top=\"anchor(bottom)\"",
            "left=14 top=\"anchor(bottom)\"",
            false,
            true,
        ),
        (
            "left=14 top=\"anchor(bottom)\"",
            "left=14 top=\"anchor(bottom)\"",
            true,
            true,
        ),
    ];
    for (p1, p2, attached, anchored) in cases {
        let mut p = boot(&source(p1, p2), (400., 600.), true);
        let paint = |p: &mut Presenter<()>| {
            if attached {
                let frame = p.display_frame().unwrap();
                assert!(p.display_complete(&frame));
            } else {
                p.frame();
            }
        };
        paint(&mut p);
        // Open card2 first, then card1 anchored to inner-src: order is [card2, card1].
        commit_only(&mut p, "open2", vec![]);
        paint(&mut p);
        commit_only(&mut p, "open1", vec![]);
        paint(&mut p);
        let c1 = id(&p, "card1");
        let c2 = id(&p, "card2");
        assert_eq!(p.alerts[0].key, p.host.kernel().node(c2).unwrap().key);
        assert_eq!(p.alerts[1].key, p.host.kernel().node(c1).unwrap().key);
        assert_eq!(p.rect_of(c2).map(|r| r.1), Some(220.), "{p1} {attached}");
        assert_eq!(p.rect_of(c1).map(|r| r.1), Some(240.), "{p1} {attached}");

        // Scroll page up by 50 px: both move by -50 px in one frame.
        let page = id(&p, "page");
        assert_eq!(p.scroll_to(page, (0., 50.)), Some((0., 50.)));
        paint(&mut p);
        assert!(!p.dirty(), "scroll {p1} {attached}");
        assert_eq!(
            p.rect_of(c2).map(|r| r.1),
            Some(170.),
            "scroll c2 {p1} {attached}"
        );
        assert_eq!(
            p.rect_of(c1).map(|r| r.1),
            Some(190.),
            "scroll c1 {p1} {attached}"
        );

        // Move card2's source directly: both move together in one frame.
        commit_only(&mut p, "moveSrc", vec![Value::Number(350.)]);
        paint(&mut p);
        assert!(!p.dirty(), "move {p1} {attached}");
        assert_eq!(
            p.rect_of(c2).map(|r| r.1),
            Some(320.),
            "move c2 {p1} {attached}"
        );
        assert_eq!(
            p.rect_of(c1).map(|r| r.1),
            Some(340.),
            "move c1 {p1} {attached}"
        );

        // Closing and reopening card2 moves it after card1 ([card1, card2]):
        // an anchor() card whose source is in a later top-layer entry sits at y=0.
        if anchored {
            assert_eq!(p.scroll_to(page, (0., 0.)), Some((0., 0.)));
            commit_only(&mut p, "moveSrc", vec![Value::Number(200.)]);
            paint(&mut p);
            commit_only(&mut p, "close2", vec![]);
            paint(&mut p);
            commit_only(&mut p, "open2", vec![]);
            paint(&mut p);
            assert_eq!(p.alerts[0].key, p.host.kernel().node(c1).unwrap().key);
            assert_eq!(p.alerts[1].key, p.host.kernel().node(c2).unwrap().key);
            assert_eq!(
                p.rect_of(c2).map(|r| r.1),
                Some(220.),
                "reopened c2 {attached}"
            );
            assert_eq!(
                p.rect_of(c1).map(|r| r.1),
                Some(0.),
                "acyclic later-layer c1 {attached}"
            );
        }
    }

    // Parent must resolve before child so an intermediate parent position never flips child.
    let flip_source = r#"
component App
  state pageY = 410
  state innerY = 20
  action open2
    showPopover("card2", source="page-src")
  action open1
    showPopover("card1", source="inner-src")
  action moveBoth
    pageY = 210
    innerY = 120
  view
    main height="100%"
      box id="page-src" position="absolute" left=100 top=pageY width=40 height=20
      column id="card2" testId="card2" popover="manual" padding=0 border-width=0 left=14 top="anchor(bottom)" width=120 height=160
        box id="inner-src" position="absolute" left=20 top=innerY width=40 height=20
      column id="card1" testId="card1" popover="manual" padding=0 border-width=0 left=14 top="anchor(bottom)" width=80 height=80 position-try-fallbacks="flip-block"
        text "Inner"
"#;
    for attached in [false, true] {
        let mut p = boot(flip_source, (400., 600.), true);
        let paint = |p: &mut Presenter<()>| {
            if attached {
                let frame = p.display_frame().unwrap();
                assert!(p.display_complete(&frame));
            } else {
                p.frame();
            }
        };
        paint(&mut p);
        commit_only(&mut p, "open2", vec![]);
        paint(&mut p);
        commit_only(&mut p, "open1", vec![]);
        paint(&mut p);
        let c1 = id(&p, "card1");
        let c2 = id(&p, "card2");
        assert_eq!(p.rect_of(c2).map(|r| r.1), Some(430.), "init c2 {attached}");
        assert_eq!(p.rect_of(c1).map(|r| r.1), Some(470.), "init c1 {attached}");

        commit_only(&mut p, "moveBoth", vec![]);
        paint(&mut p);
        assert!(!p.dirty(), "moveBoth {attached}");
        assert_eq!(p.rect_of(c2).map(|r| r.1), Some(230.), "c2 {attached}");
        assert_eq!(p.rect_of(c1).map(|r| r.1), Some(370.), "c1 {attached}");
    }
}

/// A card opened while its source has `display="none"` (directly or on an
/// ancestor) opens unanchored (`y=0`) and begins tracking once revealed; a
/// `clip-path="inset(100%)"` source still has a layout box and anchors on open
/// (box and inline run alike, matching Chromium); a source inside the card
/// itself stays unanchored (`v >= u`, CSS Anchor Positioning §3.3).
#[test]
fn card_opened_against_unrendered_source_tracks_when_revealed_while_self_stays_unanchored() {
    let source = r#"
component App
  state shown = false
  state wrapShown = false
  state clipped = true
  action openDirect
    showPopover("c-direct", source="s-direct")
  action openNested
    showPopover("c-nested", source="s-nested")
  action openClipped
    showPopover("c-clipped", source="s-clipped")
  action openClippedInline
    showPopover("c-clipped-word", source="s-clipped-word")
  action openSelf
    showPopover("c-self", source="s-self")
  action revealAll
    shown = true
    wrapShown = true
    clipped = false
  view
    main height="100%"
      box id="s-direct" position="absolute" left=100 top=260 width=40 height=20 display=(shown ? "block" : "none")
      box position="absolute" left=100 top=260 width=40 height=20 display=(wrapShown ? "block" : "none")
        box id="s-nested" width=40 height=20
      box position="absolute" left=100 top=260 width=40 height=20 clip-path=(clipped ? "inset(100%)" : "none")
        box id="s-clipped" width=40 height=20
      box position="absolute" left=100 top=260 width=200 height=40 clip-path=(clipped ? "inset(100%)" : "none")
        text font-size=20 line-height=1
          text "ClippedWord" id="s-clipped-word"
      column id="c-direct" testId="c-direct" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" height=80
        text "Direct"
      column id="c-nested" testId="c-nested" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" height=80
        text "Nested"
      column id="c-clipped" testId="c-clipped" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" height=80
        text "Clipped"
      column id="c-clipped-word" testId="c-clipped-word" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" height=80
        text "ClippedWord"
      column id="c-self" testId="c-self" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" height=80
        box id="s-self" margin-top=19 width=40 height=20
"#;
    for attached in [false, true] {
        let mut p = boot(source, (400., 600.), true);
        let paint = |p: &mut Presenter<()>| {
            if attached {
                let frame = p.display_frame().unwrap();
                assert!(p.display_complete(&frame));
            } else {
                p.frame();
            }
        };
        paint(&mut p);
        for action in [
            "openDirect",
            "openNested",
            "openClipped",
            "openClippedInline",
            "openSelf",
        ] {
            commit_only(&mut p, action, vec![]);
        }
        paint(&mut p);
        for (name, want) in [
            ("c-direct", [14., 0., 372., 80.]),
            ("c-nested", [14., 0., 372., 80.]),
            ("c-clipped", [14., 280., 372., 80.]),
            ("c-self", [14., 0., 372., 80.]),
        ] {
            let got = p.rect_of(id(&p, name));
            assert!(
                close(got, want, 0.01),
                "open {name} {attached}: got {got:?}, want {want:?}"
            );
        }
        let clipped_word_open = p.rect_of(id(&p, "c-clipped-word"));
        commit_only(&mut p, "revealAll", vec![]);
        paint(&mut p);
        paint(&mut p);
        for (name, want) in [
            ("c-direct", [14., 280., 372., 80.]),
            ("c-nested", [14., 280., 372., 80.]),
            ("c-clipped", [14., 280., 372., 80.]),
            ("c-self", [14., 0., 372., 80.]),
        ] {
            let got = p.rect_of(id(&p, name));
            assert!(
                close(got, want, 0.01),
                "after {name} {attached}: got {got:?}, want {want:?}"
            );
        }
        let word_after = p.rect_of(id(&p, "c-clipped-word"));
        assert!(
            word_after.is_some_and(|r| r.1 >= 280. && close(clipped_word_open, [r.0, r.1, r.2, r.3], 0.01)),
            "clipped inline word must match unclipped rect ({attached}): open {clipped_word_open:?}, after {word_after:?}"
        );
    }
    // Attached display: revealing before the first frame after open anchors on that frame.
    let mut p = boot(source, (400., 600.), true);
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));
    for action in ["openDirect", "openNested", "openClipped"] {
        commit_only(&mut p, action, vec![]);
    }
    commit_only(&mut p, "revealAll", vec![]);
    assert_eq!(submit_dirty(&mut p), 1);
    for name in ["c-direct", "c-nested", "c-clipped"] {
        let got = p.rect_of(id(&p, name));
        assert!(
            close(got, [14., 280., 372., 80.], 0.01),
            "early {name}: {got:?}"
        );
    }
}

/// On an attached display, commits and non-submitting frames between display
/// submissions preserve an anchored card's last placement (`frame()` and paint)
/// without dirtying view-noop commits; ordinary `position-area` cards keep
/// `origin/main`'s acknowledged-box lookup.
#[test]
fn attached_display_preserves_placement_and_position_area_unchanged() {
    let source = r#"
component App
  state count = 0
  state rect = []
  state narrowRect = []
  state areaShown = false
  action openCards
    showPopover("card", source="src")
    showPopover("narrow", source="src")
  action noop
    let _ = 1
  action bump
    count = count + 1
  action measure
    rect = [frame("card").x, frame("card").y, frame("card").width, frame("card").height]
    narrowRect = [frame("narrow").x, frame("narrow").y, frame("narrow").width, frame("narrow").height]
  action revealArea
    areaShown = true
    showPopover("area-card", source="area-src")
  view
    main height="100%"
      text `${count}`
      box id="src" position="absolute" left=100 top=260 width=40 height=20
      box id="area-src" position="absolute" left=100 top=260 width=40 height=20 display=(areaShown ? "block" : "none")
      column id="card" testId="card" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" height=80
        text "Card"
      column id="narrow" testId="narrow" popover="manual" padding=0 border-width=0 width=80 top="anchor(bottom)" height=40
        text "Narrow"
      column id="area-card" testId="area-card" popover="manual" padding=0 border-width=0 position-area="bottom span-right" width=80 height=80
        text "Area"
"#;
    let mut p = boot(source, (400., 600.), true);
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));

    commit_only(&mut p, "openCards", vec![]);
    assert_eq!(submit_dirty(&mut p), 1);
    assert!(!p.dirty());
    let card_want = [14., 280., 372., 80.];
    let narrow_want = [0., 280., 80., 40.];
    assert!(close(p.rect_of(id(&p, "card")), card_want, 0.01));
    assert!(close(p.rect_of(id(&p, "narrow")), narrow_want, 0.01));

    // Two view-noop commits keep the presenter clean and preserve `frame()`.
    commit_only(&mut p, "noop", vec![]);
    commit_only(&mut p, "noop", vec![]);
    assert!(!p.dirty(), "view-noop commits must not dirty the presenter");

    // Two unrelated view commits plus a non-submitting `frame()` preserve placement.
    commit_only(&mut p, "bump", vec![]);
    commit_only(&mut p, "bump", vec![]);
    commit_only(&mut p, "measure", vec![]);
    let want_card = card_want.map(|v| Value::Number(f64::from(v))).to_vec();
    let want_narrow = narrow_want.map(|v| Value::Number(f64::from(v))).to_vec();
    assert_eq!(p.host.runner().slot("rect"), Some(&Value::list(want_card)));
    assert_eq!(
        p.host.runner().slot("narrowRect"),
        Some(&Value::list(want_narrow))
    );
    p.frame();
    assert!(close(p.rect_of(id(&p, "card")), card_want, 0.01));
    assert!(close(p.rect_of(id(&p, "narrow")), narrow_want, 0.01));
    let next = p.display_frame().unwrap();
    assert!(p.display_complete(&next));
    assert!(!p.dirty());
    assert!(close(p.rect_of(id(&p, "card")), card_want, 0.01));
    assert!(close(p.rect_of(id(&p, "narrow")), narrow_want, 0.01));

    // Ordinary `position-area` keeps `origin/main`'s `box_of` (acknowledged-witness) lookup.
    commit_only(&mut p, "revealArea", vec![]);
    let first = p.display_frame().unwrap();
    assert!(p.display_complete(&first));
    let area = p.rect_of(id(&p, "area-card"));
    assert!(
        close(area, [160., 260., 80., 80.], 0.01),
        "position-area first frame: {area:?}"
    );
}

/// Cyclic and acyclic later-layer manual cards do not drift on repaint: any
/// edge into the same or a later top-layer card is unavailable (CSS Anchor
/// Positioning §3.3), matching Chromium (`(A.y, B.y) = (20, 0)` for cyclic
/// `[B, A]`, `(220, 0)` for acyclic `[B, A]`, `(40, 0, 20)` for `[B, C, A]`).
/// Reopening B after A restores `[A, B]` anchoring (`(220, 240)`).
#[test]
fn cyclic_manual_cards_do_not_drift_on_repaint() {
    let source = r#"
component App
  action openA(src: string)
    showPopover("card-a", source=src)
  action closeA
    hidePopover("card-a")
  action reopenAFromB
    hidePopover("card-a")
    showPopover("card-a", source="b-child")
  action openB
    showPopover("card-b", source="a-child")
  action closeB
    hidePopover("card-b")
  action openC
    showPopover("card-c", source="b-child")
  action closeC
    hidePopover("card-c")
  view
    main height="100%"
      box id="page-src" position="absolute" left=100 top=200 width=40 height=20
      column id="card-a" testId="card-a" popover="manual" padding=0 border-width=0 left=14 top="anchor(bottom)" width=120 height=60
        box id="a-child" width=40 height=20
      column id="card-b" testId="card-b" popover="manual" padding=0 border-width=0 left=14 top="anchor(bottom)" width=120 height=60
        box id="b-child" width=40 height=20
      column id="card-c" testId="card-c" popover="manual" padding=0 border-width=0 left=14 top="anchor(bottom)" width=120 height=60
        box id="c-child" width=40 height=20
"#;
    for attached in [false, true] {
        let mut p = boot(source, (400., 600.), true);
        let paint = |p: &mut Presenter<()>| {
            if attached {
                let frame = p.display_frame().unwrap();
                assert!(p.display_complete(&frame));
            } else {
                p.frame();
            }
        };
        paint(&mut p);
        let (a, b, c) = (id(&p, "card-a"), id(&p, "card-b"), id(&p, "card-c"));

        // 2-card cycle: open A from page, open B from a-child, close A, reopen A from b-child.
        commit_only(&mut p, "openA", vec![Value::str("page-src")]);
        paint(&mut p);
        commit_only(&mut p, "openB", vec![]);
        paint(&mut p);
        commit_only(&mut p, "closeA", vec![]);
        paint(&mut p);
        commit_only(&mut p, "openA", vec![Value::str("b-child")]);
        for step in 0..4 {
            paint(&mut p);
            assert!(!p.dirty(), "2-cycle step {step} {attached}");
            assert_eq!(
                (p.rect_of(a).map(|r| r.1), p.rect_of(b).map(|r| r.1)),
                (Some(20.), Some(0.)),
                "2-cycle step {step} {attached}"
            );
        }

        // Same-action close + reopen of A from b-child converges to (20, 0) without drifting.
        commit_only(&mut p, "closeA", vec![]);
        commit_only(&mut p, "closeB", vec![]);
        paint(&mut p);
        commit_only(&mut p, "openA", vec![Value::str("page-src")]);
        paint(&mut p);
        commit_only(&mut p, "openB", vec![]);
        paint(&mut p);
        commit_only(&mut p, "reopenAFromB", vec![]);
        for step in 0..3 {
            paint(&mut p);
            assert!(!p.dirty(), "same-action 2-cycle step {step} {attached}");
            assert_eq!(
                (p.rect_of(a).map(|r| r.1), p.rect_of(b).map(|r| r.1)),
                (Some(20.), Some(0.)),
                "same-action 2-cycle step {step} {attached}"
            );
        }

        // Acyclic `[B, A]`: reopening A from page-src leaves A after B, so B stays at y=0
        // (matching Chromium) until B is reopened after A (`[A, B]`).
        commit_only(&mut p, "closeA", vec![]);
        paint(&mut p);
        commit_only(&mut p, "openA", vec![Value::str("page-src")]);
        paint(&mut p);
        assert_eq!(
            (p.rect_of(a).map(|r| r.1), p.rect_of(b).map(|r| r.1)),
            (Some(220.), Some(0.)),
            "acyclic later-layer {attached}"
        );
        commit_only(&mut p, "closeB", vec![]);
        commit_only(&mut p, "openB", vec![]);
        paint(&mut p);
        assert_eq!(
            (p.rect_of(a).map(|r| r.1), p.rect_of(b).map(|r| r.1)),
            (Some(220.), Some(240.)),
            "reopened B after A {attached}"
        );

        // 3-card cycle: open A from page, B from a-child, C from b-child, close A, reopen A from c-child.
        commit_only(&mut p, "closeA", vec![]);
        commit_only(&mut p, "closeB", vec![]);
        paint(&mut p);
        commit_only(&mut p, "openA", vec![Value::str("page-src")]);
        paint(&mut p);
        commit_only(&mut p, "openB", vec![]);
        paint(&mut p);
        commit_only(&mut p, "openC", vec![]);
        paint(&mut p);
        commit_only(&mut p, "closeA", vec![]);
        paint(&mut p);
        commit_only(&mut p, "openA", vec![Value::str("c-child")]);
        for step in 0..4 {
            paint(&mut p);
            assert!(!p.dirty(), "3-cycle step {step} {attached}");
            assert_eq!(
                (
                    p.rect_of(a).map(|r| r.1),
                    p.rect_of(b).map(|r| r.1),
                    p.rect_of(c).map(|r| r.1),
                ),
                (Some(40.), Some(0.), Some(20.)),
                "3-cycle step {step} {attached}"
            );
        }
        commit_only(&mut p, "closeC", vec![]);
    }
}

/// On an attached display, initial layout during `showPopover` resolves
/// `anchor::place_block` immediately so an `autofocus` `focus=` handler,
/// `frame()`, and a non-submitting `p.frame()` before `display_frame()` all
/// observe the anchored `y`, without remembering an unrendered flip if the
/// source moves before the first submission.
#[test]
fn attached_display_initial_layout_anchors_before_focus_and_frame() {
    let source = r#"
component App
  state focusedRect = []
  state topRect = []
  state flipY = 540
  state flipRect = []
  action openCard
    showPopover("card", source="src")
  action onCardFocus
    focusedRect = [frame("card").x, frame("card").y, frame("card").width, frame("card").height]
  action openAbove
    showPopover("above", source="src")
  action measureAbove
    topRect = [frame("above").x, frame("above").y, frame("above").width, frame("above").height]
  action openFlip
    showPopover("flip", source="s-flip")
  action measureFlip
    flipRect = [frame("flip").x, frame("flip").y, frame("flip").width, frame("flip").height]
  action moveFlip(y: number)
    flipY = y
  view
    main height="100%"
      box id="src" position="absolute" left=100 top=260 width=40 height=20
      box id="s-flip" position="absolute" left=100 top=flipY width=40 height=20
      column id="card" testId="card" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" height=80
        button "Inside" autofocus=true focus=onCardFocus
      column id="above" testId="above" popover="manual" padding=0 border-width=0 width=80 bottom="anchor(top)" height=80
        text "Above"
      column id="flip" testId="flip" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" height=80 position-try-fallbacks="flip-block"
        text "Flip"
"#;
    let mut p = boot(source, (400., 600.), true);
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));

    // Autofocus focus= handler reads the anchored y before any display_frame().
    commit_only(&mut p, "openCard", vec![]);
    let want = [14., 280., 372., 80.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("focusedRect"),
        Some(&Value::list(want)),
        "autofocus handler must read anchored y"
    );
    // A non-submitting p.frame() before display_frame() paints at y=280, not y=0.
    p.frame();
    let card_id = id(&p, "card");
    let painted = p.boxes.iter().find(|b| b.id == card_id).map(|b| b.rect);
    assert!(
        close(painted, [14., 280., 372., 80.], 0.01),
        "pre-submit frame: {painted:?}"
    );
    let submitted = p.display_frame().unwrap();
    assert!(p.display_complete(&submitted));
    assert!(close(p.rect_of(card_id), [14., 280., 372., 80.], 0.01));

    // A no-left bottom="anchor(top)" card gets y=180 (not area's y=280) before submit.
    commit_only(&mut p, "openAbove", vec![]);
    commit_only(&mut p, "measureAbove", vec![]);
    let want_above = [0., 180., 80., 80.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("topRect"),
        Some(&Value::list(want_above)),
        "bottom=anchor(top) initial frame()"
    );
    let submitted = p.display_frame().unwrap();
    assert!(p.display_complete(&submitted));
    assert!(close(
        p.rect_of(id(&p, "above")),
        [0., 180., 80., 80.],
        0.01
    ));

    // Opened near the bottom, initial layout flips to y=460 for reads, but moving
    // the source before display_frame() must not remember an unrendered flip.
    commit_only(&mut p, "openFlip", vec![]);
    commit_only(&mut p, "measureFlip", vec![]);
    let want_pre = [14., 460., 372., 80.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("flipRect"),
        Some(&Value::list(want_pre)),
        "initial pre-submit flipped frame()"
    );
    commit_only(&mut p, "moveFlip", vec![Value::Number(260.)]);
    assert_eq!(submit_dirty(&mut p), 1);
    let got_flip = p.rect_of(id(&p, "flip"));
    assert!(
        close(got_flip, [14., 280., 372., 80.], 0.01),
        "must not remember unrendered flip: {got_flip:?}"
    );
}

/// On an attached display, revealing a source in the opening action places an
/// omitted-inline-inset card at `x=0` (CSS 2.1 §10.3.7 viewport margin origin)
/// consistently across autofocus, first submit, and post-acknowledgement frames.
#[test]
fn attached_display_reveal_in_open_preserves_horizontal_placement() {
    let source = r#"
component App
  state shown = false
  state focusedRect = []
  action revealAndOpen
    shown = true
    showPopover("narrow", source="src")
  action onFocus
    focusedRect = [frame("narrow").x, frame("narrow").y, frame("narrow").width, frame("narrow").height]
  view
    main height="100%"
      box id="src" position="absolute" left=100 top=200 width=40 height=20 display=(shown ? "block" : "none")
      column id="narrow" testId="narrow" popover="manual" padding=0 border-width=0 width=80 top="anchor(bottom)" height=40
        button "Inside" autofocus=true focus=onFocus
"#;
    let mut p = boot(source, (400., 600.), true);
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));

    commit_only(&mut p, "revealAndOpen", vec![]);
    let want = [0., 220., 80., 40.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("focusedRect"),
        Some(&Value::list(want)),
        "omitted inline insets place card at x=0 while block inset anchors"
    );
    let first = p.display_frame().unwrap();
    assert!(p.display_complete(&first));
    assert!(!p.dirty());
    let got_first = p.rect_of(id(&p, "narrow"));
    assert!(
        close(got_first, [0., 220., 80., 40.], 0.01),
        "first submitted frame stays at x=0: {got_first:?}"
    );
    let second = p.display_frame().unwrap();
    assert!(p.display_complete(&second));
    let got_second = p.rect_of(id(&p, "narrow"));
    assert!(
        close(got_second, [0., 220., 80., 40.], 0.01),
        "post-acknowledgement frame stays at x=0: {got_second:?}"
    );
}

/// On an attached display, moving an enclosing card's source and opening an
/// inner card in the same action resolves the enclosing card's post-handler
/// offset in the opening geometry probe before dispatching autofocus, without
/// mutating the outer card's acknowledged placement before display submission.
#[test]
fn attached_display_moving_outer_card_resolves_inner_autofocus_y() {
    let source = r#"
component App
  state y = 200
  state innerFocus = []
  state outerBefore = []
  action openOuter
    showPopover("outer", source="page-src")
  action moveAndOpenInner
    y = 320
    showPopover("inner", source="inner-src")
  action onInnerFocus
    innerFocus = [frame("inner").x, frame("inner").y, frame("inner").width, frame("inner").height]
    outerBefore = [frame("outer").x, frame("outer").y, frame("outer").width, frame("outer").height]
  view
    main height="100%"
      box id="page-src" position="absolute" left=100 top=y width=40 height=20
      column id="outer" testId="outer" popover="manual" padding=0 border-width=0 left=14 top="anchor(bottom)" width=120 height=60
        box id="inner-src" width=40 height=20
      column id="inner" testId="inner" popover="manual" padding=0 border-width=0 left=14 top="anchor(bottom)" width=80 height=40
        button "Inside" autofocus=true focus=onInnerFocus
"#;
    let mut p = boot(source, (400., 600.), true);
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));

    commit_only(&mut p, "openOuter", vec![]);
    assert_eq!(submit_dirty(&mut p), 1);
    assert!(close(
        p.rect_of(id(&p, "outer")),
        [14., 220., 120., 60.],
        0.01
    ));

    commit_only(&mut p, "moveAndOpenInner", vec![]);
    let want_inner = [14., 360., 80., 40.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("innerFocus"),
        Some(&Value::list(want_inner)),
        "inner autofocus handler must read outer card's moved y + inner-src height = 360"
    );
    // Outer card kept its acknowledged y=220 until display_frame() submits it.
    let want_outer_ack = [14., 220., 120., 60.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("outerBefore"),
        Some(&Value::list(want_outer_ack))
    );

    assert_eq!(submit_dirty(&mut p), 1);
    assert!(close(
        p.rect_of(id(&p, "outer")),
        [14., 340., 120., 60.],
        0.01
    ));
    assert!(close(
        p.rect_of(id(&p, "inner")),
        [14., 360., 80., 40.],
        0.01
    ));
}

/// On an attached display, opening an anchored card against a source inside a
/// zoomed `scroll` container (`scrollZoom=2`) honours `painter.zoom` in the
/// opening geometry probe, so autofocus handlers, `frame()`, non-submitting
/// frames, and display submission all agree on `y=260`.
#[test]
fn attached_display_zoomed_scroll_anchors_before_submit() {
    let source = r#"
component App
  state focusedRect = []
  action openCard
    showPopover("card", source="src")
  action onFocus
    focusedRect = [frame("card").x, frame("card").y, frame("card").width, frame("card").height]
  view
    main height="100%"
      scroll testId="scroller" width=400 height=600 -exact-max-zoom=4 scrollZoom=2
        box width=400 height=600 position="relative"
          box id="src" position="absolute" left=100 top=260 width=40 height=20
      column id="card" testId="card" popover="manual" padding=0 border-width=0 left=14 width=372 top="anchor(bottom)" height=80
        button "Inside" autofocus=true focus=onFocus
"#;
    let mut p = boot(source, (400., 600.), true);
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));
    let scroller = id(&p, "scroller");
    assert_eq!(p.scroll_to(scroller, (200., 300.)), Some((200., 300.)));
    let scrolled = p.display_frame().unwrap();
    assert!(p.display_complete(&scrolled));

    // At zoom=2 and scroll=(200, 300), src=(100, 260, 40, 20) renders at (0, 220, 80, 40), bottom=260.
    commit_only(&mut p, "openCard", vec![]);
    let want = [14., 260., 372., 80.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("focusedRect"),
        Some(&Value::list(want)),
        "zoomed scroll autofocus handler must read y=260, not unzoomed -20"
    );
    p.frame();
    let card_id = id(&p, "card");
    let painted = p.boxes.iter().find(|b| b.id == card_id).map(|b| b.rect);
    assert!(
        close(painted, [14., 260., 372., 80.], 0.01),
        "zoomed pre-submit frame: {painted:?}"
    );
    let submitted = p.display_frame().unwrap();
    assert!(p.display_complete(&submitted));
    assert!(close(p.rect_of(card_id), [14., 260., 372., 80.], 0.01));
}

/// On an attached display, moving an enclosing `position-area` popover's
/// source and opening an inner anchored card in the same action resolves the
/// enclosing `position-area` popover's post-handler offset during the opening
/// probe before autofocus runs, without mutating its acknowledged placement.
#[test]
fn attached_display_moving_outer_position_area_resolves_inner_autofocus_y() {
    let source = r#"
component App
  state y = 200
  state innerFocus = []
  state outerBefore = []
  action openOuter
    showPopover("outer", source="page-src")
  action moveAndOpenInner
    y = 320
    showPopover("inner", source="inner-src")
  action onInnerFocus
    innerFocus = [frame("inner").x, frame("inner").y, frame("inner").width, frame("inner").height]
    outerBefore = [frame("outer").x, frame("outer").y, frame("outer").width, frame("outer").height]
  view
    main height="100%"
      box id="page-src" position="absolute" left=100 top=y width=40 height=20
      column id="outer" testId="outer" popover="manual" padding=0 border-width=0 position-area="bottom span-right" width=120 height=60
        box id="inner-src" width=40 height=20
      column id="inner" testId="inner" popover="manual" padding=0 border-width=0 left=14 top="anchor(bottom)" width=80 height=40
        button "Inside" autofocus=true focus=onInnerFocus
"#;
    let mut p = boot(source, (400., 600.), true);
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));

    commit_only(&mut p, "openOuter", vec![]);
    assert_eq!(submit_dirty(&mut p), 1);
    assert!(close(
        p.rect_of(id(&p, "outer")),
        [100., 220., 120., 60.],
        0.01
    ));

    commit_only(&mut p, "moveAndOpenInner", vec![]);
    let want_inner = [14., 360., 80., 40.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("innerFocus"),
        Some(&Value::list(want_inner)),
        "inner autofocus handler must read moved position-area outer y (340) + inner-src height (20) = 360"
    );
    let want_outer_ack = [100., 220., 120., 60.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("outerBefore"),
        Some(&Value::list(want_outer_ack)),
        "outer position-area card keeps acknowledged placement before submit"
    );

    assert_eq!(submit_dirty(&mut p), 1);
    assert!(close(
        p.rect_of(id(&p, "outer")),
        [100., 340., 120., 60.],
        0.01
    ));
    assert!(close(
        p.rect_of(id(&p, "inner")),
        [14., 360., 80., 40.],
        0.01
    ));
}

/// On an attached display, a desktop modal sheet (`top=40 left=20`) with a
/// pushed route inside it offsets that route via `desktop_stage` during
/// `probe_scene`, so opening an `anchor()` card against a source in the pushed
/// route reports the sheet-offset `y` in its autofocus handler and pre-submit
/// `frame()` matching the first submitted frame.
#[test]
fn attached_display_desktop_modal_sheet_pushed_route_anchors_autofocus_y() {
    let source = r#"
routes nav
  home "/"
    sheet "/sheet"
      detail "/detail"

component App
  state focusedRect = []
  action openSheet
    nav = go(nav, "/sheet")
  action pushDetail
    nav = go(nav, "/detail")
  action openCard
    showPopover("card", source="detail-src")
  action onFocus
    focusedRect = [frame("card").x, frame("card").y, frame("card").width, frame("card").height]
  view
    main height="100%" navigationKey=`${top(nav).id}` navigationBack="back"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}`
            text "Home"
        if e.name == "sheet"
          column navigationKey=`${e.id}` navigationPresentation="modal" position="absolute" left=20 top=40 width=320 height=480
            text "Sheet"
        if e.name == "detail"
          column navigationKey=`${e.id}` position="relative" width=320 height=480
            box id="detail-src" position="absolute" left=10 top=100 width=40 height=20
      column id="card" testId="card" popover="manual" padding=0 border-width=0 left=14 right=14 top="anchor(bottom)" height=80
        button "Inside" autofocus=true focus=onFocus
"#;
    let mut p = boot(source, (400., 600.), true);
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));

    commit_only(&mut p, "openSheet", vec![]);
    assert_eq!(submit_dirty(&mut p), 1);
    commit_only(&mut p, "pushDetail", vec![]);
    assert_eq!(submit_dirty(&mut p), 1);

    // Sheet sits at (20, 40); pushed detail route has detail-src at local y=100..120 -> viewport y=140..160.
    commit_only(&mut p, "openCard", vec![]);
    let want = [14., 160., 372., 80.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("focusedRect"),
        Some(&Value::list(want)),
        "autofocus handler must include desktop modal sheet offset (+40 -> y=160)"
    );
    let submitted = p.display_frame().unwrap();
    assert!(p.display_complete(&submitted));
    assert!(close(
        p.rect_of(id(&p, "card")),
        [14., 160., 372., 80.],
        0.01
    ));
}

/// On an attached display, moving a dual-inset enclosing card's source down
/// 120 px shrinks the card's block while keeping its bottom-aligned child at
/// y=586. Opening an inner autofocus card in the same action must re-lay out
/// the enclosing card at its new block in the probe so the autofocus handler
/// and the first submitted frame agree on y=586, without mutating the outer
/// card's acknowledged layout before submit.
#[test]
fn attached_display_dual_inset_outer_relayouts_child_for_inner_autofocus_y() {
    let source = r#"
component App
  state y = 100
  state innerFocus = []
  state outerBefore = []
  action openOuter
    showPopover("outer", source="page-src")
  action moveAndOpenInner
    y = 220
    showPopover("inner", source="inner-src")
  action onInnerFocus
    innerFocus = [frame("inner").x, frame("inner").y, frame("inner").width, frame("inner").height]
    outerBefore = [frame("outer").x, frame("outer").y, frame("outer").width, frame("outer").height]
  view
    main height="100%"
      box id="page-src" position="absolute" left=100 top=y width=40 height=20
      column id="outer" testId="outer" popover="manual" padding=0 border-width=0 left=14 right=14 top="anchor(bottom)" bottom=14 justify-content="flex-end"
        box id="inner-src" width=40 height=20
      column id="inner" testId="inner" popover="manual" padding=0 border-width=0 left=14 top="anchor(bottom)" width=80 height=40
        button "Inside" autofocus=true focus=onInnerFocus
"#;
    let mut p = boot(source, (400., 600.), true);
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));

    commit_only(&mut p, "openOuter", vec![]);
    assert_eq!(submit_dirty(&mut p), 1);
    assert!(close(
        p.rect_of(id(&p, "outer")),
        [14., 120., 372., 466.],
        0.01
    ));

    commit_only(&mut p, "moveAndOpenInner", vec![]);
    let want_inner = [14., 586., 80., 40.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("innerFocus"),
        Some(&Value::list(want_inner)),
        "inner autofocus handler must read bottom-aligned inner-src at y=586, not stale 706"
    );
    let want_outer_ack = [14., 120., 372., 466.].map(Value::Number).to_vec();
    assert_eq!(
        p.host.runner().slot("outerBefore"),
        Some(&Value::list(want_outer_ack)),
        "outer card keeps acknowledged block before submit"
    );

    assert_eq!(submit_dirty(&mut p), 1);
    assert!(close(
        p.rect_of(id(&p, "outer")),
        [14., 240., 372., 346.],
        0.01
    ));
    assert!(close(
        p.rect_of(id(&p, "inner")),
        [14., 586., 80., 40.],
        0.01
    ));
}

/// On an attached display, moving the paragraph holding an inline-run source
/// of an enclosing `position-area` popover and opening an inner anchored card
/// in the same action resolves the inline run through `anchor_rect_in` so the
/// autofocus handler reads the moved `y`.
#[test]
fn attached_display_moving_outer_position_area_inline_source_resolves_inner_autofocus_y() {
    let source = r#"
component App
  state y = 200
  state innerFocus = []
  action openOuter
    showPopover("outer", source="word")
  action moveAndOpenInner
    y = 320
    showPopover("inner", source="inner-src")
  action onInnerFocus
    innerFocus = [frame("inner").x, frame("inner").y, frame("inner").width, frame("inner").height]
  view
    main height="100%"
      text position="absolute" left=100 top=y width=200 font-size=20 line-height=1
        text "Word" id="word"
      column id="outer" testId="outer" popover="manual" padding=0 border-width=0 position-area="bottom span-right" width=120 height=60
        box id="inner-src" width=40 height=20
      column id="inner" testId="inner" popover="manual" padding=0 border-width=0 left=14 top="anchor(bottom)" width=80 height=40
        button "Inside" autofocus=true focus=onInnerFocus
"#;
    let mut p = boot(source, (400., 600.), true);
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));

    commit_only(&mut p, "openOuter", vec![]);
    assert_eq!(submit_dirty(&mut p), 1);
    let outer_before = p.rect_of(id(&p, "outer")).unwrap();

    commit_only(&mut p, "moveAndOpenInner", vec![]);
    let focused = p.host.runner().slot("innerFocus").cloned();
    assert_eq!(submit_dirty(&mut p), 1);
    let outer_after = p.rect_of(id(&p, "outer")).unwrap();
    let inner_after = p.rect_of(id(&p, "inner")).unwrap();
    assert!(
        (outer_after.1 - (outer_before.1 + 120.)).abs() <= 1.0,
        "outer moved +120: {outer_before:?} -> {outer_after:?}"
    );
    let want_inner = [inner_after.0, inner_after.1, inner_after.2, inner_after.3]
        .map(|v| Value::Number(f64::from(v)))
        .to_vec();
    assert_eq!(
        focused,
        Some(Value::list(want_inner)),
        "autofocus handler must match submitted inner y after outer position-area moved with inline source"
    );
}

/// On a shell that presents its own stage (Android's windows and bars), a
/// source in a medium-detent sheet lies where the stage places the sheet. An
/// attached display's opening probe and its fallback for a `clip-path`-culled
/// source walk that stage too, so the autofocus handler, the first submitted
/// frame and the frames after it agree on the card's `y`.
#[test]
fn attached_display_android_sheet_source_anchors_through_its_stage() {
    use crate::presenter::stage::tests::{after, phone_source};
    let source = r##"
routes nav
  home "/"
    sheet "/sheet"

component App
  state focusedY = -1
  action follow(url: string)
    nav = go(nav, url)
  action back
    nav = back(nav)
  action openCard(src: string)
    showPopover("card", source=src)
  action closeCard
    hidePopover("card")
  action onFocus
    focusedY = frame("card").y
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` position="absolute" inset=0
            text "Home"
        if e.name == "sheet"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent="medium" position="absolute" inset=0 padding=16
            box id="word" testId="word" width=40 height=20
            box clip-path="inset(100%)"
              box id="clipped" width=40 height=20
      column id="card" testId="card" popover="manual" padding=0 border-width=0 left=14 right=14 top="anchor(bottom)" height=60 background-color="#ccddee"
        button "Inside" autofocus=true focus=onFocus
"##;
    let mut p = phone_source(source);
    act(&mut p, "follow", vec![Value::str("/sheet")]);
    after(&mut p, 1000.);
    let word = p
        .rect_of(id(&p, "word"))
        .expect("word painted in its sheet");
    assert!(word.1 > 300., "the medium sheet lies low: {word:?}");
    let init = p.display_frame().unwrap();
    assert!(p.display_complete(&init));
    // `clipped` lies under `word` in the sheet's column, as laid out.
    for (src, want) in [("word", word.1 + 20.), ("clipped", word.1 + 40.)] {
        commit_only(&mut p, "openCard", vec![Value::str(src)]);
        assert_eq!(
            p.host.runner().slot("focusedY"),
            Some(&Value::Number(want.into())),
            "{src}: autofocus reads the staged source"
        );
        for _ in 0..2 {
            let submitted = p.display_frame().unwrap();
            assert!(p.display_complete(&submitted));
            let got = p.rect_of(id(&p, "card"));
            assert!(close(got, [14., want, 384., 60.], 0.01), "{src}: {got:?}");
        }
        commit_only(&mut p, "closeCard", vec![]);
        submit_dirty(&mut p);
    }
}

/// On an Android medium-detent sheet, touches inside an open painted `anchor()`
/// card never start sheet scrim, bar, or drag gestures—even where the card
/// rises above `sheet.top` or overlaps the sheet's header bar and body—and a
/// scrim tap outside an `auto` card light-dismisses it even over a
/// `closedby="none"` sheet.
#[test]
fn android_medium_sheet_routes_touches_through_an_open_painted_card() {
    use crate::presenter::stage::tests::{after, phone_source};
    let source = r##"
routes nav
  home "/"
    sheet "/sheet"
    stuck "/stuck"

component App
  state picks = 0
  state barClicks = 0
  action follow(url: string)
    nav = go(nav, url)
  action back
    nav = back(nav)
  action openCard(src: string)
    showPopover("card", source=src)
  action pick
    picks = picks + 1
  action barAct
    barClicks = barClicks + 1
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` position="absolute" inset=0
            text "Home"
        if e.name == "sheet"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent="medium large" position="absolute" inset=0 padding=16
            header
              h1 "Sheet"
              button "Act" press=barAct
            box id="word" testId="word" width=40 height=20
        if e.name == "stuck"
          column navigationKey=`${e.id}` navigationPresentation="modal" navigationDetent="medium" closedby="none" position="absolute" inset=0 padding=16
            box id="stuck-word" testId="stuck-word" width=40 height=20
      column id="card" testId="card" popover="auto" padding=0 border-width=0 left=14 right=14 bottom="anchor(bottom)" height=220 background-color="#ccddee" justify-content="space-between"
        row
          button "Pick" testId="card-btn" press=pick width=120 height=44
        text "Definition"
        box testId="card-lower" width="100%" height=40
"##;
    let mut p = phone_source(source);
    let tap_at = |p: &mut Presenter<()>, x: f32, y: f32| {
        let now = p.host.now();
        p.pointer_down(x, y, now).unwrap();
        p.pointer_up(x, y, now + 16.).unwrap();
        p.run_commands(|| ());
        after(p, 0.);
    };

    // 1. Dismissible medium sheet with a card straddling `sheet.top`:
    // its top button lies over the scrim (`y < sheet.top`), and its body
    // covers the sheet's bar and top rows (`y >= sheet.top`).
    act(&mut p, "follow", vec![Value::str("/sheet")]);
    after(&mut p, 1000.);
    let sheet_top = p.top_sheet().expect("sheet open").1 .1;
    act(&mut p, "openCard", vec![Value::str("word")]);
    after(&mut p, 0.);
    let card = p.rect_of(id(&p, "card")).expect("card painted");
    let btn = p.rect_of(id(&p, "card-btn")).expect("card button painted");
    assert!(
        btn.1 + btn.3 < sheet_top,
        "card button must lie above sheet.top ({sheet_top}): {btn:?}"
    );
    assert!(
        card.1 + card.3 > sheet_top + 40.,
        "card must also overlap the sheet below sheet.top ({sheet_top}): {card:?}"
    );

    // Tapping the button above `sheet.top` activates it without dismissing the sheet.
    tap_at(&mut p, btn.0 + btn.2 / 2., btn.1 + btn.3 / 2.);
    assert_eq!(p.host.runner().slot("picks"), Some(&Value::Number(1.)));
    assert!(p.top_sheet().is_some(), "sheet must stay open");
    assert!(!p.alerts.is_empty(), "card must stay open");

    // Tapping inside the card directly over the sheet's projected header bar
    // button does not trigger `Gesture::Bar` on the sheet behind it.
    let (bx, by) = (0..48)
        .flat_map(|ix| {
            (0..24).map(move |iy| (card.0 + 4. + ix as f32 * 8., sheet_top + iy as f32 * 6.))
        })
        .find(|&(x, y)| {
            x < card.0 + card.2 && y < card.1 + card.3 && p.sheet_bar_target_at(x, y).is_some()
        })
        .expect("sheet bar button target must lie inside card");
    tap_at(&mut p, bx, by);
    assert_eq!(p.host.runner().slot("barClicks"), Some(&Value::Number(0.)));
    assert!(!p.alerts.is_empty(), "card must stay open");

    // Dragging vertically inside the card where it overlaps the sheet does not
    // start a sheet drag or move the sheet.
    let lower = p.rect_of(id(&p, "card-lower")).expect("card lower painted");
    let (dx, dy) = (lower.0 + lower.2 / 2., lower.1 + lower.3 / 2.);
    assert!(dy >= sheet_top, "lower box must overlap sheet: {lower:?}");
    let t = p.host.now();
    p.pointer_down(dx, dy, t).unwrap();
    assert!(
        !p.stage_drag_pending(),
        "touch inside open card must not arm a sheet drag"
    );
    for (k, step) in [4., 12., 40.].iter().enumerate() {
        p.pointer_move(dx, dy + step, t + 16. * (k + 1) as f64)
            .unwrap();
    }
    p.pointer_up(dx, dy + 40., t + 80.).unwrap();
    p.run_commands(|| ());
    after(&mut p, 0.);
    assert_eq!(p.top_sheet().expect("sheet still open").1 .1, sheet_top);
    assert_eq!(p.host.runner().slot("barClicks"), Some(&Value::Number(0.)));

    // 2. `closedby="none"` medium sheet: a scrim tap above the sheet and
    // outside the `auto` card light-dismisses the card while keeping the sheet.
    act(&mut p, "back", vec![]);
    after(&mut p, 1000.);
    act(&mut p, "follow", vec![Value::str("/stuck")]);
    after(&mut p, 1000.);
    let stuck_top = p.top_sheet().expect("stuck sheet open").1 .1;
    act(&mut p, "openCard", vec![Value::str("stuck-word")]);
    after(&mut p, 0.);
    let stuck_card = p.rect_of(id(&p, "card")).expect("stuck card painted");
    let scrim_y = (stuck_card.1 / 2.).min(stuck_top - 40.);
    assert!(
        scrim_y > 60. && scrim_y < stuck_card.1 && scrim_y < stuck_top,
        "scrim probe must lie above both card ({stuck_card:?}) and sheet ({stuck_top})"
    );
    tap_at(&mut p, 206., scrim_y);
    assert!(
        p.alerts.is_empty(),
        "scrim tap outside auto card must light-dismiss it"
    );
    assert!(
        p.top_sheet().is_some(),
        "closedby=none sheet must remain open"
    );
}
