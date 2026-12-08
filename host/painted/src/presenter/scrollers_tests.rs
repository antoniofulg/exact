//! The boundary with a shell that scrolls by itself (LLP 1115.001 D7.3):
//! which scrollers are under a point, what the shell is told of each, a
//! touch a scroll won pressing nothing, and the app's own scroll moving a
//! scroller's revision on so the shell's fling ends.
use super::*;
use exact_runner::Value;

fn boot(source: &str) -> Presenter<()> {
    let (mut p, error) = Presenter::boot_with(
        &crate::test_plan(source),
        (),
        (400., 400.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    settle(&mut p);
    p
}

fn settle(p: &mut Presenter<()>) {
    for _ in 0..8 {
        assert!(p.pump(p.host.now()).is_none());
        if p.dirty() {
            let _ = p.frame();
        }
    }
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

/// A page that scrolls, 1,400 tall in a 400 viewport: a pressable row, a
/// strip that scrolls sideways, a scroller of its own nested in the page,
/// and a button that scrolls the page to 300.
const PAGE_OF_SCROLLERS: &str = r#"component App
  state pressed = 0
  state top = 0
  action press
    pressed = pressed + 1
  action jump
    top = top + 300
  view
    column width=400 height=400
      scroll testId="page" width=400 height=380 scrollTop=top
        button press=press appearance="none" testId="row" width=400 height=100
          text "A row"
        scroll testId="strip" width=400 height=80 overflow-x="scroll" overflow-y="hidden"
          box width=1000 height=80
        scroll testId="inner" width=400 height=120
          box width=400 height=420
        button press=jump appearance="none" testId="jump" width=400 height=100
          text "Jump"
        box width=400 height=1000
      text `${pressed}` testId="log" height=20
"#;

/// What a statement says of scroller `id`: its flags, its revision, where
/// it is, where its rows were painted, and its farthest offset.
fn told(words: &[i32], id: ViewId) -> (i32, i32, [f32; 6]) {
    let s = statements(words)
        .find(|s| s[0] == id as i32)
        .unwrap_or_else(|| panic!("scroller {id} is not in {words:?}"));
    (
        s[1] & !PORT,
        s[2],
        std::array::from_fn(|i| f32::from_bits(s[3 + i] as u32)),
    )
}

#[test]
fn the_scrollers_under_a_point_are_told_innermost_first() {
    let mut p = boot(PAGE_OF_SCROLLERS);
    let (page, strip, inner) = (id(&p, "page"), id(&p, "strip"), id(&p, "inner"));
    assert_ne!(page, PAGE, "no node is the page's id");
    // Over the row: the page's scroller alone, up and down, 1,400 in 380.
    let under = p.scrollers_at(200., 50.);
    assert_eq!(under.claims, PanSet::NONE);
    assert_eq!(
        under.chain,
        vec![Scroller {
            id: page,
            axes: (false, true),
            min: (0., 0.),
            max: (0., 1020.),
            offset: (0., 0.),
            from_right: false,
            port: [0., 0., 400., 380.],
            node: false,
        }]
    );
    // Over the strip: it first, sideways, then the page.
    let under = p.scrollers_at(200., 140.);
    let ids: Vec<_> = under.chain.iter().map(|s| (s.id, s.axes)).collect();
    assert_eq!(ids, [(strip, (true, false)), (page, (false, true))]);
    assert_eq!(under.chain[0].max, (600., 0.));
    assert_eq!(under.chain[0].port, [0., 100., 400., 80.]);
    // Over the nested scroller: it, then the page it hands off to.
    let under = p.scrollers_at(200., 240.);
    let ids: Vec<_> = under.chain.iter().map(|s| (s.id, s.axes)).collect();
    assert_eq!(ids, [(inner, (false, true)), (page, (false, true))]);
    assert_eq!(under.chain[0].max, (0., 300.));
    assert_eq!(under.chain[0].port, [0., 180., 400., 120.]);
    // Outside every scroller, and outside the viewport: none.
    assert!(p.scrollers_at(200., 390.).chain.is_empty());
    assert!(p.scrollers_at(200., 900.).chain.is_empty());
    // A scroller's port follows the page: where it shows now, clipped.
    assert_eq!(p.scroll_to(page, (0., 150.)), Some((0., 150.)));
    let under = p.scrollers_at(200., 60.);
    assert_eq!(under.chain[0].id, inner);
    assert_eq!(under.chain[0].port, [0., 30., 400., 120.]);
    assert_eq!(under.chain[1].offset, (0., 150.));
}

#[test]
fn a_contained_scroller_ends_the_chain_on_its_axis() {
    let source = PAGE_OF_SCROLLERS.replace(
        r#"testId="inner" width=400"#,
        r#"testId="inner" overscroll-behavior="contain" width=400"#,
    );
    let mut p = boot(&source);
    let under = p.scrollers_at(200., 240.);
    let ids: Vec<_> = under.chain.iter().map(|s| s.id).collect();
    assert_eq!(ids, [id(&p, "inner")], "nothing past it takes the drag");
}

#[test]
fn scrollbar_policy_reaches_both_reader_messages_and_live_updates() {
    for name in ["inner", "page", "strip"] {
        let source = PAGE_OF_SCROLLERS.replace(
            &format!(r#"testId="{name}""#),
            &format!(r#"testId="{name}" scrollbar-width="none""#),
        );
        let mut p = boot(&source);
        let target = id(&p, name);
        let y = if name == "strip" { 140. } else { 240. };
        let words = p.reader_under(200., y, 1.);
        for entry in words[3..].as_chunks::<11>().0 {
            assert_eq!(entry[1] & 8, if entry[0] == target as i32 { 8 } else { 0 });
        }
        let words = p.reader_scrollers(&[], 1.).unwrap();
        assert_eq!(told(&words, target).0 & 8, 8);
        let patch = exact_kernel::StyleProps {
            mask: exact_kernel::StyleMask::of(exact_kernel::StyleId::ScrollbarWidth),
            ..Default::default()
        };
        p.host
            .runner_mut()
            .kernel_mut()
            .apply(
                0,
                0,
                &[exact_kernel::Op::SetStyle {
                    id: target,
                    patch: Box::new(patch),
                }],
            )
            .unwrap();
        let words = p
            .reader_scrollers(&[], 1.)
            .expect("a style change must publish");
        assert_eq!(told(&words, target).0 & 8, 0);
    }
}

#[test]
fn a_scrollers_keyboard_dismissal_is_its_authored_mode_and_unsaid_nothing() {
    for (said, bits) in [
        ("", 0),
        (r#" keyboardDismissMode="none""#, 0),
        (r#" keyboardDismissMode="on-drag""#, 64),
        (r#" keyboardDismissMode="interactive""#, 128),
        (r#" keyboardDismissMode="on-drag-with-accessory""#, 64),
        (r#" keyboardDismissMode="interactive-with-accessory""#, 128),
    ] {
        let source = PAGE_OF_SCROLLERS.replace(
            r#"testId="inner" width=400"#,
            &format!(r#"testId="inner"{said} width=400"#),
        );
        let mut p = boot(&source);
        let (inner, page) = (id(&p, "inner"), id(&p, "page"));
        let words = p.reader_under(200., 240., 1.);
        let flags = |id: ViewId| {
            words[3..]
                .as_chunks::<11>()
                .0
                .iter()
                .find(|e| e[0] == id as i32)
                .unwrap()[1]
        };
        assert_eq!(flags(inner) & 192, bits, "{said}");
        assert_eq!(flags(page) & 192, 0, "the page around it says nothing");
        let words = p.reader_scrollers(&[], 1.).unwrap();
        assert_eq!(told(&words, inner).0 & 192, bits, "{said}");
    }
}

#[test]
fn the_page_indicator_follows_the_root_scrollbar_policy() {
    for (width, child_width, flag) in [("none", "auto", 8), ("auto", "none", 0)] {
        let mut p = boot(&format!(
            r#"component App
  view
    column testId="root" width=400 scrollbar-width="{width}"
      box width=400 height=900 scrollbar-width="{child_width}"
"#
        ));
        // `view` introduces the component's section; the column is its root node.
        assert_eq!(p.host.roots(), &[id(&p, "root")]);
        let words = p.reader_under(200., 200., 1.);
        assert_eq!(words[3], PAGE as i32);
        assert_eq!(words[4] & 8, flag);
        let words = p.reader_scrollers(&[], 1.).unwrap();
        assert_eq!(told(&words, PAGE).0 & 8, flag);
    }
}

#[test]
fn a_page_taller_than_the_viewport_is_the_last_scroller() {
    let mut p = boot(
        r#"component App
  view
    column width=400
      box width=400 height=900 testId="tall"
"#,
    );
    let under = p.scrollers_at(200., 200.);
    assert_eq!(under.chain.len(), 1);
    let page = under.chain[0];
    assert_eq!(
        (page.id, page.axes, page.max),
        (PAGE, (false, true), (0., 500.))
    );
    assert_eq!(p.scroll_to(PAGE, (0., 9000.)), Some((0., 500.)));
    assert_eq!(p.scrollers_at(200., 200.).chain[0].offset, (0., 500.));
}

#[test]
fn the_reader_moves_a_scroller_and_is_told_where_it_is() {
    let mut p = boot(PAGE_OF_SCROLLERS);
    let (page, inner) = (id(&p, "page"), id(&p, "inner"));
    // () is told before a touch asks.
    assert_eq!(p.reader_scrollers(&[], 2.), None);
    assert_eq!(p.reader_scrolled(page, (0., 10.), 0), None, "never told");
    assert_eq!(p.person_scrolls, 0, "a dropped sample is no scroll");
    // The touch's answer, in the reader's pixels (two a point).
    let words = p.reader_under(400., 480., 2.);
    assert_eq!(
        &words[..3],
        &[0, 2, 0],
        "no claims, two scrollers, no hosted field"
    );
    let first = &words[3..14];
    assert_eq!(
        &first[..3],
        &[inner as i32, 2, 0],
        "up and down, revision 0"
    );
    let px: Vec<f32> = first[3..]
        .iter()
        .map(|w| f32::from_bits(*w as u32))
        .collect();
    assert_eq!(px, [0., 0., 0., 600., 0., 360., 800., 240.]);
    assert_eq!(words[14], page as i32);
    let drawn = [(page, (0., 0.))];
    // The first statement is whole: both scrollers, where they are.
    let all = p.reader_scrollers(&drawn, 2.).unwrap();
    assert_eq!(told(&all, page), (2 | 4, 0, [0., 0., 0., 0., 0., 1020.]));
    assert_eq!(told(&all, inner), (2, 0, [0., 0., 0., 0., 0., 300.]));
    assert_eq!(p.reader_scrollers(&drawn, 2.), None, "nothing new");
    // The reader moves the nested one: clamped at its end, the rest is the page's.
    assert_eq!(p.reader_scrolled(inner, (0., 250.), 0), Some((0., 250.)));
    assert_eq!(p.reader_scrolled(inner, (0., 250.), 0), Some((0., 50.)));
    assert_eq!(p.reader_scrolled(page, (0., 200.), 0), Some((0., 200.)));
    assert_eq!(
        p.reader_scrolled(page, (30., 0.), 0),
        Some((0., 0.)),
        "not its axis"
    );
    // Told back with the same revisions: these were the reader's own moves.
    // The page's rows were painted at 0 and are 400 px from there now, and
    // scrolling the page carried `inner`'s port up to the top of the viewport.
    let all = p.reader_scrollers(&drawn, 2.).unwrap();
    assert_eq!(told(&all, inner), (2, 0, [0., 300., 0., 600., 0., 300.]));
    let inner_stmt = statements(&all).find(|s| s[0] == inner as i32).unwrap();
    assert_ne!(
        inner_stmt[1] & PORT,
        0,
        "moved unclaimed scroller emits PORT"
    );
    let moved_port: [f32; 4] = std::array::from_fn(|i| f32::from_bits(inner_stmt[11 + i] as u32));
    assert_eq!(moved_port, [0., 0., 800., 200.]);
    assert_eq!(told(&all, page), (2 | 4, 0, [0., 200., 0., 0., 0., 1020.]));
    assert_eq!(
        p.reader_scrollers(&drawn, 2.),
        None,
        "one-shot PORT does not re-emit"
    );
}

#[test]
fn a_touch_a_scroll_won_presses_nothing_and_a_tap_after_it_still_does() {
    let mut p = boot(PAGE_OF_SCROLLERS);
    p.set_pointer_kind(PointerKind::Touch);
    let page = id(&p, "page");
    // A finger lands on the row, and the reader asks what is under it.
    p.pointer_down(200., 50., 1.).unwrap();
    assert!(p.contact_position().is_some());
    p.reader_under(200., 50., 1.);
    p.pointer_move(200., 47., 2.).unwrap();
    // The drag passes the system's slop in the reader, on an axis the page
    // scrolls along: the scroll wins the touch, which is cancelled here.
    p.pointer_cancel(3.).unwrap();
    assert!(p.contact_position().is_none());
    assert_eq!(p.reader_scrolled(page, (0., 40.), 0), Some((0., 40.)));
    settle(&mut p);
    assert_eq!(log(&p), "0", "no press for a drag that became a scroll");
    // The lift is the reader's too: nothing reaches the presenter for it.
    // A tap on the row where it now shows presses it.
    p.pointer_down(200., 30., 10.).unwrap();
    p.pointer_up(200., 30., 11.).unwrap();
    settle(&mut p);
    assert_eq!(log(&p), "1");
}

#[test]
fn the_readers_moves_stand_until_the_app_moves_a_scroller_it_is_not_yet_told_of() {
    let mut p = boot(PAGE_OF_SCROLLERS);
    let page = id(&p, "page");
    p.reader_under(200., 50., 1.);
    assert_eq!(p.reader_scrolled(page, (0., 120.), 0), Some((0., 120.)));
    assert!(p.reader_moves_stand());
    p.tap(id(&p, "jump")).unwrap();
    settle(&mut p);
    assert!(!p.reader_moves_stand());
    p.reader_scrollers(&[], 1.).unwrap();
    assert!(p.reader_moves_stand());
}

#[test]
fn a_move_that_does_not_land_as_sent_leaves_the_reader_to_be_told() {
    let mut p = boot(PAGE_OF_SCROLLERS);
    let page = id(&p, "page");
    p.reader_under(200., 50., 1.);
    // Sent before the reader knew the app moved the page: dropped.
    p.tap(id(&p, "jump")).unwrap();
    settle(&mut p);
    assert_eq!(p.reader_scrolled(page, (0., 20.), 0), None);
    assert!(!p.reader_moves_stand());
    p.reader_scrollers(&[], 1.).unwrap();
    assert!(p.reader_moves_stand());
    assert_eq!(p.reader_scrolled(page, (0., 20.), 1), Some((0., 20.)));
    assert!(p.reader_moves_stand());
    // Past the end (1,020), where the reader drew all of it.
    assert_eq!(p.reader_scrolled(page, (0., 800.), 1), Some((0., 700.)));
    assert!(!p.reader_moves_stand());
}

#[test]
fn a_move_fully_clamped_at_the_end_repeats_the_statement() {
    let mut p = boot(PAGE_OF_SCROLLERS);
    let page = id(&p, "page");
    p.reader_under(200., 50., 1.);
    assert_eq!(p.reader_scrolled(page, (0., 1020.), 0), Some((0., 1020.)));
    p.frame();
    let at_end = p.reader_scrollers(&[], 1.).unwrap();
    assert!(!p.dirty());

    assert_eq!(p.reader_scrolled(page, (0., 10.), 0), Some((0., 0.)));
    assert!(!p.dirty());
    assert!(!p.reader_moves_stand());
    assert_eq!(p.reader_scrollers(&[], 1.), Some(at_end));
    assert!(p.reader_moves_stand());
    assert_eq!(p.reader_scrollers(&[], 1.), None);

    p.reader_forgets(page);
    assert_eq!(p.reader_scrollers(&[], 1.), Some(vec![]));
    assert_eq!(p.reader_scrolled(page, (0., 10.), 0), None);
    assert_eq!(p.reader_scrollers(&[], 1.), Some(vec![]));
    assert_eq!(p.reader_scrollers(&[], 1.), None);
}

#[test]
fn a_scroller_a_driver_moves_is_stated_where_its_scroll_stopped_and_how_far_it_goes() {
    let mut p = boot(PAGE_OF_SCROLLERS);
    let inner = id(&p, "inner");
    let stated = |words: [i32; 6]| {
        (
            words[0],
            words.map(|w| f32::from_bits(w as u32))[1..].to_vec(),
        )
    };
    // At its top, its rows in no group the last paint drew: where it is, at 2 pixels a point.
    assert_eq!(
        p.reader_driven(inner, &[], 2.).map(stated),
        Some((inner as i32, vec![0., 0., 0., 300., 0.]))
    );
    // Where a scroll left it; one past its end stops there, and the next moves nothing.
    assert!(p.scroll_by(inner, 250.25));
    assert_eq!(
        p.reader_driven(inner, &[], 2.).map(stated),
        Some((inner as i32, vec![250.25, 500.5, 0., 300., 0.]))
    );
    assert!(p.scroll_by(inner, 100.));
    assert!(!p.scroll_by(inner, 10.));
    // Its rows where the last paint drew its group, on the painter's pixel.
    assert_eq!(
        p.reader_driven(inner, &[(inner, (0., 299.9))], 2.)
            .map(stated),
        Some((inner as i32, vec![300., 600., 0., 300., 0.]))
    );
    // With a safe-area claim (20 top reach, 50 top inset -> -30 displacement), the logical offset stays 0 while the
    // painted pixel and claim displacement carry -30 so the reader computes 0 translation and samples at logical 0.
    assert!(p.scroll_by(inner, -300.));
    assert!(p.set_scroll_claim(inner, Some(([20., 0., 0., 0.], [50., 0., 0., 0.]))));
    p.frame();
    assert_eq!(
        p.reader_driven(inner, &[(inner, (0., -30.))], 1.)
            .map(stated),
        Some((inner as i32, vec![0., -30., 0., 330., -30.]))
    );
    assert_eq!(
        p.reader_driven(inner, &[], 1.).map(stated),
        Some((inner as i32, vec![0., -30., 0., 330., -30.]))
    );
    // Neither the page nor a scroller the reader is told of.
    assert_eq!(p.reader_driven(PAGE, &[], 2.), None);
    p.reader_under(200., 240., 1.);
    assert!(p.reader_knows(inner));
    assert_eq!(p.reader_driven(inner, &[], 2.), None);
}

#[test]
fn claimed_scroll_displacement_matches_reader_addition_order_at_3x() {
    let claim = crate::safe_area::ScrollClaim {
        reach: [20., 0., 0., 0.],
        insets: [50., 0., 0., 0.],
        pinned_depth: 0.0,
    };
    let offset = 1004.164_f32;
    let scale = 3.0_f32;
    let claim_y = claim.displacement((0., 0.)).1;
    let painted_px = crate::paint::grid::device_pixel(claim.displacement((0., offset)).1, scale);
    let reader_px = crate::paint::grid::device_pixel(offset + claim_y, scale);
    assert_eq!(
        painted_px, reader_px,
        "painter and reader must evaluate the same floating-point claim displacement"
    );
}

#[test]
fn a_scroll_the_app_makes_moves_the_revision_on_and_drops_a_stale_move() {
    let mut p = boot(PAGE_OF_SCROLLERS);
    let page = id(&p, "page");
    p.reader_under(200., 50., 1.);
    assert_eq!(p.reader_scrolled(page, (0., 120.), 0), Some((0., 120.)));
    let all = p.reader_scrollers(&[], 1.).unwrap();
    assert_eq!(told(&all, page).1, 0);
    // The app scrolls the page while the reader's fling runs.
    p.tap(id(&p, "jump")).unwrap();
    settle(&mut p);
    assert_eq!(p.scroll_of(page), (0., 300.));
    // A move the reader sent before it knew is dropped: the app's offset
    // stands, and the person did not scroll (a fragment scroll still runs).
    let scrolls = p.person_scrolls;
    assert_eq!(p.reader_scrolled(page, (0., 60.), 0), None);
    assert_eq!(p.scroll_of(page), (0., 300.));
    assert_eq!(p.person_scrolls, scrolls);
    // The reader is told the offset under a new revision, and goes on from it.
    let all = p.reader_scrollers(&[], 1.).unwrap();
    let (_, rev, at) = told(&all, page);
    assert_eq!((rev, at[1]), (1, 300.));
    assert_eq!(p.reader_scrolled(page, (0., 60.), 1), Some((0., 60.)));
    assert_eq!(p.person_scrolls, scrolls + 1);
    assert_eq!(told(&p.reader_scrollers(&[], 1.).unwrap(), page).1, 1);
    // A list's own correction of its offset is no such move: the content
    // stays where it shows, and the revision with it.
    p.scroll.insert(page, (0., 400.));
    p.reader.rebased(page, (0., 360.), (0., 400.));
    let (_, rev, at) = told(&p.reader_scrollers(&[], 1.).unwrap(), page);
    assert_eq!((rev, at[1]), (1, 400.));
    // A driver from outside takes a scroller over: nothing more is told of it.
    // The reader is told so once, by a statement the scroller is not in.
    p.reader_forgets(page);
    assert_eq!(p.reader_scrolled(page, (0., 10.), 1), None);
    assert_eq!(p.reader_scrollers(&[], 1.), Some(Vec::new()));
    assert_eq!(p.reader_scrollers(&[], 1.), None);
}

#[test]
fn the_presenters_own_gestures_claim_their_axes() {
    let claims = |row: &str, x: f32, y: f32| {
        let source = format!(
            r#"component App
  state n = 0
  action hear
    n = n + 1
  action drag(dx: number, dy: number)
    n = n + 1
  view
    scroll width=400 height=400
      {row}
      box width=400 height=1000
"#
        );
        boot(&source).scrollers_at(x, y).claims
    };
    // A swipe row takes a sideways drag; up and down is the scroller's.
    let swipe = r#"box swipe=hear swipe-follow="right" touch-action="pan-y" width=400 height=100"#;
    assert_eq!(claims(swipe, 200., 50.), PanSet::X);
    assert_eq!(claims(swipe, 200., 150.), PanSet::NONE, "below the row");
    // A `pan` hears what its `touch-action` keeps from scrolling.
    let pan =
        |action: &str| format!(r#"box pan=drag touch-action="{action}" width=400 height=100"#);
    assert_eq!(claims(&pan("none"), 200., 50.), PanSet::ALL);
    assert_eq!(claims(&pan("pan-y"), 200., 50.), PanSet::X);
    assert_eq!(claims(&pan("pan-x"), 200., 50.), PanSet::Y);
    assert_eq!(claims(&pan("pan-right pan-y"), 200., 50.), PanSet::LEFT);
    assert_eq!(claims(&pan("pan-x pan-up"), 200., 50.), PanSet::DOWN);
    assert_eq!(claims(&pan("auto"), 200., 50.), PanSet::NONE);
    // Any node's `touch-action` keeps its directions, from the one hit up to and
    // including the nearest ancestor whose effective overflow on that axis is
    // `auto` or `scroll` (LLP 1057.001 §1 rule 2), not past it.
    let kept = |action: &str| format!(r#"box touch-action="{action}" width=400 height=100"#);
    assert_eq!(claims(&kept("none"), 200., 50.), PanSet::ALL);
    assert_eq!(claims(&kept("pan-y"), 200., 50.), PanSet::X);
    let inside = r#"box touch-action="none" width=400 height=100
        box width=400 height=100"#;
    assert_eq!(claims(inside, 200., 50.), PanSet::ALL, "an ancestor's");
    let beyond = r#"box touch-action="none" width=400 height=100
        scroll width=400 height=100
          box width=400 height=300"#;
    assert_eq!(claims(beyond, 200., 50.), PanSet::NONE, "past a scroller");
}

/// A finger dragged on a node whose `touch-action` keeps the axis stays the
/// page's past the slop: its moves and its lift reach the node, as a
/// browser pans none of it. Where the axis is the platform's, the finger
/// leaves the page for the platform's pan.
#[test]
fn a_finger_on_a_node_that_keeps_its_axis_stays_the_pages() {
    for (action, stays) in [
        ("none", true),
        ("pan-x", true),
        ("auto", false),
        ("pan-y", false),
    ] {
        let mut p = boot(&format!(
            r#"component App
  state moves = 0
  state ups = 0
  action down(e: PointerEvent)
    moves = 0
  action move(e: PointerEvent)
    moves = moves + 1
  action up(e: PointerEvent)
    ups = ups + 1
  view
    column width=400 height=400
      box pointerdown=down pointermove=move pointerup=up touch-action="{action}" width=200 height=300
      text `${{moves}} ${{ups}}` testId="log" height=20
"#
        ));
        p.set_pointer_kind(PointerKind::Touch);
        p.pointer_down(100., 50., 1.).unwrap();
        p.pointer_move(100., 150., 2.).unwrap();
        assert_eq!(p.contact_position().is_some(), stays, "{action}");
        if stays {
            // A turn sideways keeps what the first move past the slop
            // decided, as the reader keeps whose the drag is: pan-x's too.
            p.pointer_move(195., 70., 3.).unwrap();
            assert!(p.contact_position().is_some(), "{action} turned");
            p.pointer_up(195., 70., 4.).unwrap();
            settle(&mut p);
            assert_eq!(log(&p), "2 1", "{action}");
        }
    }
}

/// The `touch-action` a finger lands on is the one it keeps: a pointerdown
/// that gives the axis to the platform afterwards leaves the finger the page's.
#[test]
fn a_finger_keeps_the_touch_action_it_landed_on() {
    let mut p = boot(
        r#"component App
  state free = false
  state ups = 0
  action down(e: PointerEvent)
    free = true
  action up(e: PointerEvent)
    ups = ups + 1
  view
    column width=400 height=400
      box pointerdown=down pointerup=up touch-action=(free ? "auto" : "none") width=200 height=300
      text `${ups}` testId="log" height=20
"#,
    );
    p.set_pointer_kind(PointerKind::Touch);
    p.pointer_down(100., 50., 1.).unwrap();
    settle(&mut p);
    p.pointer_move(100., 150., 2.).unwrap();
    assert!(p.contact_position().is_some());
    p.pointer_up(100., 150., 3.).unwrap();
    settle(&mut p);
    assert_eq!(log(&p), "1");
}

/// The fixture a phone is driven with (`apps/unsaid`, its page to scroll):
/// what the reader is told there is what the page was written to show.
#[test]
fn the_fixtures_list_its_strip_and_its_nested_scroller_are_told() {
    let mut p = boot(include_str!("../../../../apps/unsaid/app.contract"));
    p.tap(id(&p, "open-rows")).unwrap();
    settle(&mut p);
    let (rows, strip, nested) = (id(&p, "rows"), id(&p, "strip"), id(&p, "nested"));
    let middle = |p: &mut Presenter<()>, id: ViewId| {
        let b = p.box_of(id).unwrap();
        (b.rect.0 + b.rect.2 / 2., b.rect.1 + b.rect.3 / 2.)
    };
    // The strip scrolls sideways and the list it is a row of up and down.
    let (x, y) = middle(&mut p, strip);
    let under = p.scrollers_at(x, y);
    let chain: Vec<_> = under.chain.iter().map(|s| (s.id, s.axes)).collect();
    assert_eq!(chain, [(strip, (true, false)), (rows, (false, true))]);
    // 20 cards of 140 and 19 gaps of 8, in a list 368 wide whose row is
    // inset 16 at each end (a cells list's row, LLP 1138): 336.
    assert_eq!(under.chain[0].max.0, 20. * 140. + 19. * 8. - 336.);
    // The nested scroller hands off to the list.
    let (x, y) = middle(&mut p, nested);
    let under = p.scrollers_at(x, y);
    let chain: Vec<_> = under.chain.iter().map(|s| (s.id, s.axes)).collect();
    assert_eq!(chain, [(nested, (false, true)), (rows, (false, true))]);
    // 240 rows: the strip, the nested scroller, and 238 of 56.
    let list = under.chain[1];
    let port = p.box_of(rows).unwrap().rect.3;
    assert_eq!(list.max.1, 120. + 200. + 238. * 56. - port);
    // The button scrolls the list to row 150, and a row pressed there says so.
    p.reader_under(x, y, 1.);
    p.tap(id(&p, "jump")).unwrap();
    settle(&mut p);
    assert_eq!(p.scroll_of(rows), (0., 320. + 148. * 56.));
    let all = p.reader_scrollers(&[], 1.).unwrap();
    assert_eq!(told(&all, rows).1, 1, "the app moved it");
    p.tap(id(&p, "row-150")).unwrap();
    settle(&mut p);
    let k = p.host().kernel();
    let picked = k.node_by_key(k.find_by_test_id("picked")[0]).unwrap();
    assert_eq!(picked.props.str(PropId::Text), Some("Pressed row 150"));
}

#[test]
fn native_intersect_mount_and_scroll_without_a_scroll_handler() {
    let mut p = boot(include_str!(
        "../../../../scripts/fixtures/intersect.contract"
    ));
    let facts = |p: &Presenter<()>| {
        p.host
            .runner()
            .slot("count")
            .and_then(Value::as_number)
            .unwrap()
    };
    let root = id(&p, "port");
    assert_eq!(facts(&p), 1.0, "initial offscreen entry");
    assert_eq!(
        p.host.runner().slot("stickyCount"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        p.host.runner().slot("stickyInside"),
        Some(&Value::Bool(true))
    );
    assert_eq!(
        p.host.runner().slot("stickyRatio"),
        Some(&Value::Number(1.0))
    );
    let sticky = id(&p, "sticky-port");
    p.scroll_to(sticky, (0.0, 201.0));
    settle(&mut p);
    assert_eq!(
        p.host.runner().slot("stickyCount"),
        Some(&Value::Number(2.0))
    );
    assert_eq!(
        p.host.runner().slot("stickyInside"),
        Some(&Value::Bool(false))
    );
    p.scroll_to(sticky, (0.0, 60.0));
    settle(&mut p);
    assert_eq!(
        p.host.runner().slot("stickyCount"),
        Some(&Value::Number(3.0))
    );
    assert_eq!(
        p.host.runner().slot("stickyInside"),
        Some(&Value::Bool(true))
    );
    assert_eq!(p.host.runner().slot("inside"), Some(&Value::Bool(false)));
    assert_eq!(p.scroll_to(root, (0.0, 60.0)), Some((0.0, 60.0)));
    settle(&mut p);
    assert_eq!(facts(&p), 2.0);
    assert_eq!(p.host.runner().slot("inside"), Some(&Value::Bool(true)));
    assert_eq!(
        p.host.runner().slot("ratio").and_then(Value::as_number),
        Some(0.6)
    );
    p.scroll_to(root, (0.0, 100.0));
    settle(&mut p);
    assert_eq!(facts(&p), 2.0, "ratio-only changes are silent");
    p.scroll_to(root, (0.0, 211.0));
    settle(&mut p);
    assert_eq!(facts(&p), 3.0);
    assert_eq!(p.host.runner().slot("inside"), Some(&Value::Bool(false)));
}

#[test]
fn a_resize_handler_can_remove_the_next_observer_without_losing_its_siblings_resize() {
    let mut p = boot(
        r#"component App
  state requested = false
  state narrow = false
  state mounted = true
  state childCalls = 0
  state siblingWidth = 0
  action request
    requested = true
  task resizeLater when requested
    after(1, shrink)
  action shrink
    narrow = true
  action parentResized(width: number, height: number)
    if narrow
      mounted = false
  action childResized(width: number, height: number)
    childCalls = childCalls + 1
  action siblingResized(width: number, height: number)
    siblingWidth = width
  view
    column
      button "Shrink" press=request testId="shrink"
      column width=(narrow ? 180 : 300) height=100 resize=parentResized
        if mounted
          box width="100%" height=20 resize=childResized
        box width="100%" height=20 resize=siblingResized
"#,
    );
    assert_eq!(
        p.host.runner().slot("siblingWidth"),
        Some(&Value::Number(300.0))
    );
    p.tap(id(&p, "shrink")).unwrap();
    let (_, error) = p.clock(p.host.now() + 20.0);
    assert_eq!(error, None);
    assert_eq!(p.host.runner().slot("mounted"), Some(&Value::Bool(false)));
    assert_eq!(
        p.host.runner().slot("childCalls"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        p.host.runner().slot("siblingWidth"),
        Some(&Value::Number(180.0))
    );
}

#[test]
fn native_intersect_samples_after_resize_handlers() {
    let p = boot(
        r#"component App
  state gap = 80
  state count = 0
  state ratio = 0
  action resized(width: number, height: number)
    gap = 0
  action seen(e: IntersectionObserverEntry)
    count = count + 1
    ratio = e.intersectionRatio
  view
    column width=200 height=100 overflow="hidden"
      box height=gap flex-shrink=0 resize=resized
      box width=100 height=50 flex-shrink=0 intersect=seen
"#,
    );
    assert_eq!(p.host.runner().slot("count"), Some(&Value::Number(1.0)));
    assert_eq!(p.host.runner().slot("ratio"), Some(&Value::Number(1.0)));
}

/// The agent's tap and a sticky box (theme2's 14:49 ruling): a row whose middle the scroller's sticky dock or header
/// covers is scrolled into the band the box leaves before the tap, and pressed; one in the clear moves nothing; a dock
/// taller than the band it would leave scrolls nothing, and the tap refuses as before.
#[test]
fn a_tap_scrolls_its_target_clear_of_a_sticky_box_of_its_own_scroller() {
    let rows = (1..=20)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let mut p = boot(&format!(
        r#"component App
  state pressed = ""
  action press(name: string)
    pressed = name
  view
    column testId="root" width=320
      scroll testId="port" height=400
        column testId="header" position="sticky" top=0 height=60 z-index=2
          text "Header"
        for i in [{rows}] key=i
          button testId=`row-${{i}}` press=press(`row-${{i}}`) height=50 width="100%"
            text `Row ${{i}}`
        column testId="dock" position="sticky" bottom=0 height=100 z-index=2
          text "Dock"
"#
    ));
    let pressed = |p: &Presenter<()>| {
        p.host
            .runner()
            .slot("pressed")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let port = id(&p, "port");
    // Row 7's middle (60 + 6 * 50 + 25 = 385) lies under the dock (300..400): scrolled clear, then pressed.
    let row = id(&p, "row-7");
    let revealed = p.reveal(row).unwrap();
    assert!(revealed.contains("\"scrolled\":true"), "{revealed}");
    settle(&mut p);
    p.tap(row).unwrap();
    settle(&mut p);
    assert_eq!(pressed(&p), "row-7");
    // A row in the clear (its middle between the header and the dock): nothing moves.
    let ids: Vec<ViewId> = (1..=20).map(|i| id(&p, &format!("row-{i}"))).collect();
    let clear = ids
        .into_iter()
        .find(|&r| {
            p.box_of(r)
                .is_some_and(|b| (80.0..280.0).contains(&(b.rect.1 + b.rect.3 / 2.0)))
        })
        .expect("a row in the clear");
    let at = p.scroll_of(port);
    let revealed = p.reveal(clear).unwrap();
    assert!(revealed.contains("\"scrolled\":false"), "{revealed}");
    assert_eq!(p.scroll_of(port), at);
    // Under the header, the port scrolled down a way first: scrolled clear the other way.
    p.scroll_to(port, (0.0, 300.0));
    settle(&mut p);
    let ids: Vec<ViewId> = (1..=20).map(|i| id(&p, &format!("row-{i}"))).collect();
    let under = ids
        .into_iter()
        .find(|&r| {
            p.box_of(r)
                .is_some_and(|b| (0.0..60.0).contains(&(b.rect.1 + b.rect.3 / 2.0)))
        })
        .expect("a row under the header");
    let before = p.scroll_of(port).1;
    assert!(p.reveal(under).unwrap().contains("\"scrolled\":true"));
    settle(&mut p);
    assert!(p.scroll_of(port).1 < before);
    p.tap(under).unwrap();
    settle(&mut p);
    assert_ne!(pressed(&p), "row-7");
}

/// The same through a row's own box (a target wrapped in a column that clips, as a card does) and under a dock taller
/// than half the port, a header across from it: the target is scrolled into the band between them, never under the
/// header (Astra's rounds 1 and 2).
#[test]
fn a_tap_scrolls_a_wrapped_target_above_a_tall_sticky_dock() {
    let rows = (1..=20)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let mut p = boot(&format!(
        r#"component App
  state pressed = ""
  action press(name: string)
    pressed = name
  view
    column testId="root" width=320
      scroll testId="port" height=400
        column testId="header" position="sticky" top=0 height=100 z-index=2
          text "Header"
        for i in [{rows}] key=i
          column testId=`card-${{i}}` overflow="hidden" border-radius=8
            button testId=`row-${{i}}` press=press(`row-${{i}}`) height=50 width="100%"
              text `Row ${{i}}`
        column testId="dock" position="sticky" bottom=0 height=240 z-index=2
          text "Dock"
"#
    ));
    let pressed = |p: &Presenter<()>| {
        p.host
            .runner()
            .slot("pressed")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    // Row 5's middle (100 + 4 * 50 + 25 = 325) lies under the dock (160..400): scrolled into the band between the header
    // and the dock (100..160), then pressed.
    let row = id(&p, "row-5");
    let revealed = p.reveal(row).unwrap();
    assert!(revealed.contains("\"scrolled\":true"), "{revealed}");
    settle(&mut p);
    let mid = p.box_of(row).map(|b| b.rect.1 + b.rect.3 / 2.0).unwrap();
    assert!((100.0..160.0).contains(&mid), "{mid}");
    p.tap(row).unwrap();
    settle(&mut p);
    assert_eq!(pressed(&p), "row-5");
}

/// A sticky box of the page itself (no scroll element: its constraint scroller is the root): a row under it is
/// scrolled clear by the page (Grok's round 2).
#[test]
fn a_tap_scrolls_the_page_clear_of_its_own_sticky_header() {
    let rows = (1..=20)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let mut p = boot(&format!(
        r#"component App
  state pressed = ""
  action press(name: string)
    pressed = name
  view
    column testId="root" width=320
      column testId="header" position="sticky" top=0 height=60 z-index=2
        text "Header"
      for i in [{rows}] key=i
        button testId=`row-${{i}}` press=press(`row-${{i}}`) height=50 width="100%"
          text `Row ${{i}}`
"#
    ));
    // The page scrolled down to row 15, then the row whose middle the header covers.
    p.reveal(id(&p, "row-15")).unwrap();
    settle(&mut p);
    let ids: Vec<ViewId> = (1..=20).map(|i| id(&p, &format!("row-{i}"))).collect();
    let under = ids
        .into_iter()
        .find(|&r| {
            p.box_of(r)
                .is_some_and(|b| (0.0..60.0).contains(&(b.rect.1 + b.rect.3 / 2.0)))
        })
        .expect("a row under the page's header");
    let revealed = p.reveal(under).unwrap();
    assert!(revealed.contains("\"scrolled\":true"), "{revealed}");
    settle(&mut p);
    let mid = p.box_of(under).map(|b| b.rect.1 + b.rect.3 / 2.0).unwrap();
    assert!(mid >= 60.0, "{mid}");
    p.tap(under).unwrap();
}

#[test]
fn the_reader_is_offered_a_frame_under_the_finger_as_a_module_view() {
    let mut p = boot(
        "component App\n  view\n    column\n      iframe testId=\"frame\" src=\"https://example.com/\" width=200 height=100\n      box testId=\"after\" width=200 height=100\n",
    );
    p.frame();
    let id = {
        let k = p.host().kernel();
        k.node_by_key(k.find_by_test_id("frame")[0]).unwrap().id
    };
    assert_eq!(p.reader_module(20., 20., 1.)[0], id as i32);
    assert_eq!(p.reader_module(20., 150., 1.)[0], 0);
}

#[test]
fn reader_taps_offer_a_hosted_allocation_only_where_the_addressed_point_hits_it() {
    let mut p = boot("component App\n  view\n    column\n      box height=24\n      test-view testId=\"pad\" width=240 height=160\n      button \"Ordinary\" testId=\"button\"\n");
    let pad = id(&p, "pad");
    let button = id(&p, "button");
    let tap = |p: &mut Presenter<()>, request| p.reader_agent_tap(&request, 2.);
    for (args, at) in [
        (serde_json::json!({"op":"tap", "id":pad}), [120., 104.]),
        (
            serde_json::json!({"op":"tap", "id":pad, "at":[30,20]}),
            [30., 44.],
        ),
        (
            serde_json::json!({"op":"tap", "id":pad, "phase":"down", "x":12,"y":40}),
            [12., 40.],
        ),
    ] {
        let handoff = tap(&mut p, args).unwrap().unwrap();
        assert_eq!(handoff["at"], serde_json::json!(at));
        assert_eq!(handoff["moduleContact"]["id"], pad);
        assert!(handoff.get("tapped").is_none());
    }
    assert!(tap(
        &mut p,
        serde_json::json!({"op":"tap","id":pad,"at":[240,10]})
    )
    .unwrap()
    .is_err());
    assert!(tap(&mut p, serde_json::json!({"op":"tap","id":button})).is_none());
}

#[test]
fn reader_under_distinguishes_ancestor_pan_and_touch_action_from_exclusive_gestures() {
    // Ancestor horizontal drawer `pan` (`touch-action="pan-y"`) around a vertical `scroll`
    // containing a hosted `test-view` scrubber: both horizontal directions are yieldable.
    let mut drawer = boot(
        r#"component App
  state dx = 0
  action drag(x: number, y: number)
    dx = dx + x
  view
    column pan=drag touch-action="pan-y" width=400 height=400
      scroll testId="feed" width=400 height=400 overflow-x="hidden"
        test-view testId="chart" width=400 height=160
        box testId="outside" width=400 height=600
"#,
    );
    let wire = |claims: PanSet, yields: PanSet| {
        i32::from(claims.bits()) | (i32::from(yields.bits()) << UNDER_YIELD_SHIFT)
    };
    let under = drawer.scrollers_at(200., 80.);
    assert_eq!(under.claims, PanSet::X);
    assert_eq!(under.hard_claims, PanSet::NONE);
    assert_eq!(
        drawer.reader_under(200., 80., 1.)[0],
        wire(PanSet::X, PanSet::X)
    );

    // `touch-action="pan-y"` directly on the hosted view or on a wrapper inside the scroll
    // stays yieldable (not an exclusive Exact gesture), with or without an ancestor `pan`.
    let mut wrapped = boot(
        r#"component App
  state dx = 0
  action drag(x: number, y: number)
    dx = dx + x
  view
    column pan=drag touch-action="pan-y" width=400 height=400
      scroll width=400 height=400
        column touch-action="pan-y" width=400 height=160
          test-view touch-action="pan-y" width=400 height=160
        box width=400 height=600
"#,
    );
    let under = wrapped.scrollers_at(200., 80.);
    assert_eq!(under.claims, PanSet::X);
    assert_eq!(under.hard_claims, PanSet::NONE);
    assert_eq!(
        wrapped.reader_under(200., 80., 1.)[0],
        wire(PanSet::X, PanSet::X)
    );

    let mut css_only = boot(
        r#"component App
  view
    scroll width=400 height=400
      test-view touch-action="pan-y" width=400 height=160
      box width=400 height=600
"#,
    );
    assert_eq!(
        css_only.reader_under(200., 80., 1.)[0],
        wire(PanSet::X, PanSet::X)
    );

    // Direct `pan` attached to the hit node itself is exclusive (yield bits clear).
    let mut self_pan = boot(
        r#"component App
  state dx = 0
  action drag(x: number, y: number)
    dx = dx + x
  view
    box pan=drag touch-action="pan-y" width=400 height=160
"#,
    );
    let under = self_pan.scrollers_at(200., 80.);
    assert_eq!(under.claims, PanSet::X);
    assert_eq!(under.hard_claims, PanSet::X);
    assert_eq!(
        self_pan.reader_under(200., 80., 1.)[0],
        wire(PanSet::X, PanSet::NONE)
    );

    // An exclusive horizontal `swipeleft` row keeps yield bits clear even under an ancestor drawer `pan`.
    let mut swipe = boot(
        r#"component App
  state dx = 0
  action drag(x: number, y: number)
    dx = dx + x
  action archive
    dx = 1
  view
    column pan=drag touch-action="pan-y" width=400 height=400
      column swipe=archive swipe-follow="left" touch-action="pan-y" width=400 height=160
        test-view width=400 height=160
"#,
    );
    let under = swipe.scrollers_at(200., 80.);
    assert_eq!(under.claims, PanSet::X);
    assert_eq!(under.hard_claims, PanSet::X);
    assert_eq!(
        swipe.reader_under(200., 80., 1.)[0],
        wire(PanSet::X, PanSet::NONE)
    );

    // Vertical ancestor `pan` (`touch-action="pan-x"`) sets vertical yield bits.
    let mut vertical_pan = boot(
        r#"component App
  state dy = 0
  action drag(x: number, y: number)
    dy = dy + y
  view
    column pan=drag touch-action="pan-x" width=400 height=400
      test-view width=400 height=160
"#,
    );
    let under = vertical_pan.scrollers_at(200., 80.);
    assert_eq!(under.claims, PanSet::Y);
    assert_eq!(under.hard_claims, PanSet::NONE);
    assert_eq!(
        vertical_pan.reader_under(200., 80., 1.)[0],
        wire(PanSet::Y, PanSet::Y)
    );

    // Mixed hard horizontal (`swipe`) and yieldable vertical (ancestor `pan` with `pan-x`):
    // X yield bits stay clear while Y yield bits are set.
    let mut mixed = boot(
        r#"component App
  state dy = 0
  action drag(x: number, y: number)
    dy = dy + y
  action archive
    dy = 1
  view
    column pan=drag touch-action="pan-x" width=400 height=400
      column swipe=archive swipe-follow="left" touch-action="pan-y" width=400 height=160
        test-view width=400 height=160
"#,
    );
    let under = mixed.scrollers_at(200., 80.);
    assert_eq!(under.claims, PanSet::ALL);
    assert_eq!(under.hard_claims, PanSet::X);
    assert_eq!(
        mixed.reader_under(200., 80., 1.)[0],
        wire(PanSet::ALL, PanSet::Y)
    );

    // Exclusive vertical `heightDragFor` and exclusive 2D `transformDragFor` keep yield bits clear.
    let mut height_drag = boot(
        r#"component App
  action release(h: number, v: number)
    let _ = h + v
  view
    column id="panel" width=400 height=200 box-sizing="border-box"
      box heightDragFor="panel" heightrelease=release width=400 height=160
        test-view width=400 height=160
"#,
    );
    let under = height_drag.scrollers_at(200., 80.);
    assert_eq!(under.claims, PanSet::Y);
    assert_eq!(under.hard_claims, PanSet::Y);
    assert_eq!(
        height_drag.reader_under(200., 80., 1.)[0],
        wire(PanSet::Y, PanSet::NONE)
    );

    let mut transform_drag = boot(
        r#"component App
  state n = 0
  action geom(w: number, h: number, pw: number, ph: number)
    n = n
  action release(x: number, y: number, s: number, vx: number, vy: number, vs: number)
    n = n
  view
    box width=400 height=200 overflow="hidden" box-sizing="border-box"
      box id="photo" width="100%" height="100%" box-sizing="border-box" translate="0px 0px" scale=1
        box transformDragFor="photo" transformgeometry=geom transformrelease=release touch-action="pan-x" width=400 height=160
          test-view width=400 height=160
"#,
    );
    let under = transform_drag.scrollers_at(200., 80.);
    assert_eq!(under.claims, PanSet::Y);
    assert_eq!(under.hard_claims, PanSet::Y);
    assert_eq!(
        transform_drag.reader_under(200., 80., 1.)[0],
        UNDER_PINCHES | wire(PanSet::Y, PanSet::NONE)
    );
}

#[test]
fn disabled_hosted_view_does_not_block_enabled_ancestor_pan_and_never_activates() {
    let mut p = boot(
        r#"component App
  state dx = 0
  state taps = 0
  action drag(x: number, y: number)
    dx = dx + x
  action tap
    taps = taps + 1
  view
    column pan=drag touch-action="pan-y" width=400 height=400
      scroll width=400 height=380 overflow-x="hidden"
        box press=tap width=400 height=160
          test-view testId="chart" disabled=true width=400 height=160
        box width=400 height=600
      text `${dx} ${taps}` testId="log" height=20
"#,
    );
    // Ancestor horizontal pan claim is still reported for Android hit-testing.
    let under = p.scrollers_at(200., 80.);
    assert_eq!(under.claims, PanSet::X);
    assert_eq!(under.hard_claims, PanSet::NONE);
    assert_eq!(
        p.reader_under(200., 80., 1.)[0],
        i32::from(PanSet::X.bits()) | (i32::from(PanSet::X.bits()) << UNDER_YIELD_SHIFT)
    );

    // Tapping the disabled chart must not fire the enclosing press handler.
    assert!(p.pointer_down(200., 80., 10.).unwrap());
    p.pointer_up(200., 80., 20.).unwrap();
    assert_eq!(log(&p), "0 0");

    // Dragging horizontally across the disabled chart pans the enabled ancestor drawer.
    assert!(p.pointer_down(200., 80., 30.).unwrap());
    assert!(p.pointer_move(250., 80., 40.).unwrap());
    p.pointer_up(250., 80., 50.).unwrap();
    assert_eq!(log(&p), "50 0");

    // A disabled drawer or an inert subtree around the chart stays dead.
    let mut dead_drawer = boot(
        r#"component App
  state dx = 0
  action drag(x: number, y: number)
    dx = dx + x
  view
    column pan=drag disabled=true touch-action="pan-y" width=400 height=400
      test-view disabled=true width=400 height=160
      text `${dx}` testId="log" height=20
"#,
    );
    assert_eq!(dead_drawer.scrollers_at(200., 80.).claims, PanSet::NONE);
    assert!(!dead_drawer.pointer_down(200., 80., 10.).unwrap());

    let mut inert_tree = boot(
        r#"component App
  state dx = 0
  action drag(x: number, y: number)
    dx = dx + x
  view
    column inert=true width=400 height=400
      column pan=drag touch-action="pan-y" width=400 height=400
        test-view disabled=true width=400 height=160
      text `${dx}` testId="log" height=20
"#,
    );
    assert_eq!(inert_tree.scrollers_at(200., 80.).claims, PanSet::NONE);
    assert!(!inert_tree.pointer_down(200., 80., 10.).unwrap());
}

#[test]
fn rtl_overflow_x_scrolls_into_negative_offsets_while_ltr_stays_clamped_at_zero() {
    const RTL_AND_LTR: &str = r#"component App
  view
    column width=400 height=400
      row testId="rtl" direction="rtl" overflow-x="auto" width=200 height=60
        box width=150 height=60 flex-shrink=0
        box width=150 height=60 flex-shrink=0
        box width=150 height=60 flex-shrink=0
      box testId="ltr" direction="ltr" overflow-x="auto" width=200 height=60
        box position="absolute" left=-180 width=150 height=60
"#;
    let mut p = boot(RTL_AND_LTR);
    let (rtl, ltr) = (id(&p, "rtl"), id(&p, "ltr"));
    let under_rtl = p.scrollers_at(100., 30.);
    let s_rtl = under_rtl
        .chain
        .iter()
        .find(|s| s.id == rtl)
        .expect("rtl is scrollable");
    assert!(s_rtl.axes.0, "rtl horizontal overflow is scrollable");
    assert!(
        s_rtl.min.0 < -200.0,
        "rtl min_x is negative: {:?}",
        s_rtl.min
    );
    assert_eq!(s_rtl.max.0, 0.0);

    // Reader statement carries min_x at slot 9 and min_y at slot 10 of the 11-word record.
    p.reader_under(100., 30., 1.);
    let words = p.reader_scrollers(&[], 1.).unwrap();
    let rec = words
        .as_chunks::<11>()
        .0
        .iter()
        .find(|c| c[0] == rtl as i32)
        .unwrap();
    let wire_min_x = f32::from_bits(rec[9] as u32);
    assert!(wire_min_x < -200.0, "wire min_x: {wire_min_x}");
    assert_eq!(p.reader_scrolled(rtl, (-100., 0.), 0), Some((-100., 0.)));
    assert_eq!(p.scroll_of(rtl), (-100., 0.));

    // LTR off-canvas negative child must NOT become horizontally scrollable (CSS Overflow 3).
    let limits = p.collection_scroll_limits();
    let s_ltr = p.scroller(ltr, &limits).expect("ltr scroller");
    assert_eq!(s_ltr.min.0, 0.0);
    assert!(!s_ltr.axes.0);
}

#[test]
fn column_reverse_scrolls_into_negative_offsets_and_stops_at_zero() {
    const COLUMN_REVERSE: &str = r#"component App
  view
    box testId="feed" display="flex" flex-direction="column-reverse" overflow-y="auto" width=240 height=120
      box testId="newest" height=60 flex-shrink=0
      box testId="middle" height=60 flex-shrink=0
      box testId="older" height=60 flex-shrink=0
      box testId="oldest" height=60 flex-shrink=0
"#;
    let mut p = boot(COLUMN_REVERSE);
    let feed = id(&p, "feed");
    let under = p.scrollers_at(100., 60.);
    let s = under
        .chain
        .iter()
        .find(|s| s.id == feed)
        .expect("column-reverse feed is scrollable");
    assert!(s.axes.1, "column-reverse vertical overflow is scrollable");
    assert_eq!(s.min.1, -120.0);
    assert_eq!(s.max.1, 0.0);
    assert_eq!(p.scroll_of(feed), (0.0, 0.0));

    p.reader_under(100., 60., 1.);
    let words = p.reader_scrollers(&[], 1.).unwrap();
    let rec = words
        .as_chunks::<11>()
        .0
        .iter()
        .find(|c| c[0] == feed as i32)
        .unwrap();
    assert_eq!(f32::from_bits(rec[8] as u32), 0.0, "wire max_y");
    assert_eq!(f32::from_bits(rec[10] as u32), -120.0, "wire min_y");
    assert_eq!(p.reader_scrolled(feed, (0., 40.), 0), Some((0., 0.)));
    assert_eq!(p.reader_scrolled(feed, (0., -80.), 0), Some((0., -80.)));
    assert_eq!(p.scroll_of(feed), (0.0, -80.0));
    assert_eq!(p.reader_scrolled(feed, (0., -200.), 0), Some((0., -40.)));
    assert_eq!(p.scroll_of(feed), (0.0, -120.0));
}

#[test]
fn a_transform_handle_above_an_overflow_boundary_has_no_claim_on_that_axis() {
    let source = r#"component App
  action geometry(w: number, h: number, pw: number, ph: number)
    let _ = w
  action release(x: number, y: number, s: number, vx: number, vy: number, vs: number)
    let _ = x
  view
    box width=400 height=300 overflow="hidden" box-sizing="border-box"
      box id="photo" width="100%" height="100%" box-sizing="border-box" translate="0px 0px" scale=1
        box transformDragFor="photo" transformgeometry=geometry transformrelease=release touch-action="auto" width=400 height=300
          scroll width=400 height=300
            box testId="content" width=400 height=600
"#;
    for action in ["auto", "manipulation", "none"] {
        let mut p = boot(&source.replace(
            "touch-action=\"auto\"",
            &format!("touch-action=\"{action}\""),
        ));
        let hit = p.host.kernel().find_by_test_id("content")[0];
        assert!(p.transform_candidate(hit).is_some());
        let under = p.scrollers_at(200., 80.);
        assert_eq!(under.claims, PanSet::NONE, "{action}");
        assert_eq!(under.hard_claims, PanSet::NONE, "{action}");
    }
}

#[test]
fn a_local_transform_and_the_reader_claim_the_same_physical_direction() {
    let source = r#"component App
  action geometry(w: number, h: number, pw: number, ph: number)
    let _ = w
  action release(x: number, y: number, s: number, vx: number, vy: number, vs: number)
    let _ = x
  view
    scroll width=400 height=300 overflow-x="scroll" overflow-y="hidden"
      box width=800 height=240 overflow="hidden" box-sizing="border-box"
        box id="photo" width="100%" height="100%" box-sizing="border-box" translate="0px 0px" scale=1 transformDragAxis="x"
          box transformDragFor="photo" transformgeometry=geometry transformrelease=release touch-action="pan-right pan-y" width="100%" height="100%"
"#;
    for (end, held) in [(140., false), (260., true)] {
        let mut p = boot(source);
        p.set_pointer_kind(crate::presenter::PointerKind::Touch);
        let under = p.scrollers_at(200., 80.);
        assert!(under.chain.iter().any(|s| s.axes.0));
        assert_eq!(under.hard_claims, PanSet::LEFT);
        p.pointer_down(200., 80., 0.).unwrap();
        p.pointer_move(end, 80., 16.).unwrap();
        assert_eq!(p.contact_has_gesture(), held);
        p.pointer_move(400. - end, 80., 32.).unwrap();
        assert_eq!(p.contact_has_gesture(), held);
    }
}

#[test]
fn interactive_keyboard_dismiss_padding_encodes_quarter_points_in_reader_flags() {
    for (mode, padding, expected_qpt) in [
        ("interactive", "44.25px", 177),
        ("interactive-with-accessory", "20px", 80),
        ("on-drag", "44px", 0),
        ("none", "44px", 0),
    ] {
        let source = format!(
            r#"component App
  view
    scroll testId="sc" width=300 height=200 keyboardDismissMode="{mode}" -exact-keyboard-dismiss-padding="{padding}"
      box width=300 height=600
"#
        );
        let mut p = boot(&source);
        let sc = id(&p, "sc");
        let under = p.reader_under(150., 100., 1.);
        assert_eq!(under[3], sc as i32);
        assert_eq!(
            (under[4] >> 16) & 0x7FFF,
            expected_qpt,
            "reader_under {mode}"
        );
        let all = p.reader_scrollers(&[], 1.).unwrap();
        assert_eq!(
            (told(&all, sc).0 >> 16) & 0x7FFF,
            expected_qpt,
            "reader_scrollers {mode}"
        );
    }
}

#[path = "scrollers_direction_tests.rs"]
mod scrollers_direction_tests;
