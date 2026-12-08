//! `-exact-hit-slop` (Charlie, 2026-11-10): a press just past a small
//! button's box presses it, layout unmoved; a button painted over the slop
//! keeps its own presses.
use exact_kernel::PropId;
use exact_painted::{
    presenter::{top::SurfacePainter, PainterChoice, PointerKind},
    Presenter,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

fn app(slop: &str) -> String {
    format!(
        r#"component App
  state small = 0
  state next = 0
  action pressSmall
    small = small + 1
  action pressNext
    next = next + 1
  view
    box testId="page" position="relative" width=400 height=400
      button testId="small" appearance="none" position="absolute" left=100 top=100 width=24 height=24 padding=0 border-width=0 press=pressSmall{slop}
      button testId="next" appearance="none" position="absolute" left=130 top=100 width=40 height=24 padding=0 border-width=0 press=pressNext
      text `${{small}}` testId="smallCount" position="absolute" top=300
      text `${{next}}` testId="nextCount" position="absolute" top=330
"#
    )
}

fn boot(slop: &str) -> Presenter<()> {
    let (p, error) = Presenter::boot_with(
        &contract::compile(&app(slop)).unwrap().encode(),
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

pub(super) fn id(p: &Presenter<()>, name: &str) -> u32 {
    let key = p.host().kernel().find_by_test_id(name)[0];
    p.host().kernel().node_by_key(key).unwrap().id
}

pub(super) fn count(p: &Presenter<()>, name: &str) -> String {
    let node = p.host().kernel().node(id(p, name)).unwrap();
    node.props.str(PropId::Text).unwrap().to_string()
}

pub(super) fn click(p: &mut Presenter<()>, x: f32, y: f32) {
    let now = p.host().now();
    p.pointer_down(x, y, now).unwrap();
    p.pointer_up(x, y, now + 16.).unwrap();
}

#[test]
fn a_press_in_the_slop_presses_the_button_and_layout_is_unmoved() {
    let mut plain = boot("");
    let mut p = boot(r#" -exact-hit-slop="10px""#);
    let frame = |p: &Presenter<()>| p.host().kernel().node(id(p, "small")).unwrap().frame;
    assert_eq!(frame(&p), frame(&plain), "layout never sees the slop");
    let (small, next) = (id(&p, "small"), id(&p, "next"));
    assert_eq!(p.hit(95., 112.), Some(small));
    assert_eq!(p.hit(112., 92.), Some(small));
    assert_eq!(p.hit(127., 112.), Some(small));
    assert_ne!(p.hit(88., 112.), Some(small));
    assert_eq!(
        p.hit(132., 112.),
        Some(next),
        "the front button keeps its box"
    );
    assert_ne!(plain.hit(95., 112.), Some(id(&plain, "small")));
    click(&mut p, 95., 112.);
    assert_eq!(count(&p, "smallCount"), "1");
    click(&mut p, 132., 112.);
    assert_eq!(count(&p, "nextCount"), "1");
    click(&mut plain, 95., 112.);
    assert_eq!(count(&plain, "smallCount"), "0");
}

pub(super) fn boot_src(src: &str, viewport: (f32, f32)) -> Presenter<()> {
    let assets = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/fixtures/fonts"
    ));
    let mut builder = exact_plan::builder::PlanBuilder::from_plan(contract::compile(src).unwrap());
    let id = builder.font_family(
        "FixtureSansFace",
        &[exact_plan::builder::Face {
            source: "assets/DejaVuSans.ttf",
            weight: [400, 400],
            stretch: [1000, 1000],
            italic: false,
        }],
    );
    let mut plan = builder.finish().unwrap();
    let faces = plan.familie(id).faces;
    if let Some(i) = plan
        .families
        .iter()
        .position(|f| plan.str(f.name) == "FixtureSans")
    {
        plan.families[i].faces = faces;
    }
    let (mut p, error) =
        Presenter::boot_with(&plan.encode(), (), viewport, 1., assets, PainterChoice::Cpu).unwrap();
    assert!(error.is_none(), "{error:?}");
    p.frame();
    p
}

pub(super) fn inline_band(p: &mut Presenter<()>, inline_id: u32) -> (f32, f32, f32, f32) {
    let r = p.rect_of(inline_id).expect("inline rect");
    assert!(r.2 > 0.0 && r.3 > 0.0, "empty inline rect: {r:?}");
    (r.0, r.1, r.0 + r.2, r.1 + r.3)
}

#[test]
fn inline_run_hit_slop_closes_inter_line_gap_issue_3147() {
    let make = |slop: &str| {
        format!(
            r#"component App
  state picked = "none"
  action pick(word: string)
    picked = word
  view
    main viewport-fit="cover" width="100%" height="100%" font-family="FixtureSans"
      column padding="80px 24px" gap=20
        text picked testId="picked"
        text testId="words" width=300 font-size=20 line-height=2
          for w, n in ["Slowing", "down", "can", "feel", "almost", "rebellious", "in", "a", "world", "that", "rewards", "speed"] key=w
            if n > 0
              text " "
            text w press=pick(w){slop}
"#
        )
    };
    let mut slopped = boot_src(&make(r#" -exact-hit-slop="8px 0px""#), (400., 600.));
    let mut plain = boot_src(&make(""), (400., 600.));
    let words = id(&slopped, "words");
    let plain_words = id(&plain, "words");
    assert_eq!(
        slopped.host().kernel().node(words).unwrap().frame,
        plain.host().kernel().node(plain_words).unwrap().frame,
        "inline hit slop must not change layout"
    );

    // Exact hit inside the first word hits on both slopped and unslopped paragraphs,
    // including the lower glyph hit band at y=33 (which ends near y=33.92 at font-size=20).
    slopped.tap_at(words, Some((30., 20.))).unwrap();
    assert_eq!(count(&slopped, "picked"), "Slowing");
    plain.tap_at(plain_words, Some((30., 20.))).unwrap();
    assert_eq!(count(&plain, "picked"), "Slowing");

    let mut plain_lower = boot_src(&make(""), (400., 600.));
    let plain_lower_words = id(&plain_lower, "words");
    plain_lower
        .tap_at(plain_lower_words, Some((30., 33.)))
        .unwrap();
    assert_eq!(
        count(&plain_lower, "picked"),
        "Slowing",
        "unslopped glyph hit band at y=33 must stay clickable"
    );

    let mut plain_band = boot_src(&make(" -exact-press-opacity=0.5"), (400., 600.));
    let plain_band_words = id(&plain_band, "words");
    let pw_r = plain_band.rect_of(plain_band_words).unwrap();
    plain_band.set_pointer_kind(PointerKind::Touch);
    plain_band
        .pointer_down(pw_r.0 + 30., pw_r.1 + 33., 0.)
        .unwrap();
    plain_band
        .pointer_up(pw_r.0 + 30., pw_r.1 + 33., 16.)
        .unwrap();
    assert_eq!(
        count(&plain_band, "picked"),
        "Slowing",
        "unslopped glyph hit band at y=33 must stay clickable and commit touch release"
    );

    // Tap 3px below the word in the inter-line gap: hits with 8px slop, misses without.
    let mut slopped = boot_src(&make(r#" -exact-hit-slop="8px 0px""#), (400., 600.));
    let mut plain = boot_src(&make(""), (400., 600.));
    let (words, plain_words) = (id(&slopped, "words"), id(&plain, "words"));
    slopped.tap_at(words, Some((30., 35.))).unwrap();
    assert_eq!(count(&slopped, "picked"), "Slowing");
    plain.tap_at(plain_words, Some((30., 35.))).unwrap();
    assert_eq!(count(&plain, "picked"), "none");
}

#[test]
fn inline_runs_with_slop_stack_in_front_in_tree_order_and_nested_slops_compose() {
    let src = r#"component App
  state picked = "none"
  action pick(word: string)
    picked = word
  view
    column padding=40 gap=24 width=220 font-family="FixtureSans"
      text testId="exact" width=180 font-size=20 line-height=2
        text "Alpha" testId="alpha" press=pick("alpha") -exact-hit-slop="24px"
        text " "
        text "Beta" testId="beta" press=pick("beta")
      text testId="gap" width=100 font-size=20 line-height=2
        text "TopLine" testId="top" press=pick("top") -exact-hit-slop="16px 0px"
        text " "
        text "BotLine" testId="bot" press=pick("bot") -exact-hit-slop="16px 0px"
      text testId="nested" width=200 padding-bottom=20 font-size=20 line-height=2
        text testId="outer" press=pick("outer") -exact-hit-slop="12px 0px"
          text "Inner" testId="inner" press=pick("inner") -exact-hit-slop="4px 0px"
      text testId="ignored" width=200 font-size=20 line-height=2
        text "Ghost" testId="ghost" press=pick("ghost") pointer-events="none" -exact-hit-slop="20px"
        text " "
        text "Live" testId="live" press=pick("live") -exact-hit-slop="20px"
      text testId="nonInteractive" width=200 font-size=20 line-height=2
        text "first" testId="plainFirst" -exact-hit-slop="8px"
        text " "
        text "Word" testId="pressWord" press=pick("Word") -exact-hit-slop="12px"
      text picked testId="picked"
"#;
    let mut p = boot_src(src, (400., 700.));

    // Alpha's 24px slop lies over Beta, which has none, as on the web.
    let (alpha, beta) = (id(&p, "alpha"), id(&p, "beta"));
    let (_, _, ax1, _) = inline_band(&mut p, alpha);
    let (bx0, by0, _, by1) = inline_band(&mut p, beta);
    let overlap_x = bx0 + 4.0;
    assert!(
        overlap_x < ax1 + 24.0,
        "probe x={overlap_x} must lie inside Alpha's 24px slop (ax1={ax1})"
    );
    assert_eq!(p.hit(overlap_x, (by0 + by1) * 0.5), Some(alpha));
    assert_eq!(p.hit(bx0 + 30.0, (by0 + by1) * 0.5), Some(beta));

    // Where two lines' slop overlaps, the later run is in front, however
    // near the earlier one (LLP 1061 D8).
    let (top_id, bot_id) = (id(&p, "top"), id(&p, "bot"));
    let (tx0, ty0, tx1, ty1) = inline_band(&mut p, top_id);
    let (_, by0, _, _) = inline_band(&mut p, bot_id);
    assert!(
        by0 > ty1 + 4.0 && by0 - 16.0 < ty1 + 2.0,
        "the slops must overlap across the gap: {ty1}..{by0}"
    );
    let mid_x = (tx0 + tx1) * 0.5;
    assert_eq!(p.hit(mid_x, (ty0 + ty1) * 0.5), Some(top_id));
    for y in [ty1 + 2.0, (ty1 + by0) * 0.5, by0 - 2.0] {
        assert_eq!(p.hit(mid_x, y), Some(bot_id), "at y={y}");
    }

    // Nested inline spans: within inner's 4px slop hits inner; between 4px and 12px hits outer.
    let nested_p = id(&p, "nested");
    let (outer_id, inner_id) = (id(&p, "outer"), id(&p, "inner"));
    let (nx0, _, nx1, ny1) = inline_band(&mut p, inner_id);
    let nx = (nx0 + nx1) * 0.5;
    assert_eq!(p.hit(nx, ny1 + 2.0), Some(inner_id));
    assert_eq!(p.hit(nx, ny1 + 8.0), Some(outer_id));
    assert_eq!(p.hit(nx, ny1 + 14.0), Some(nested_p));

    // pointer-events="none" slopped run never steals a hit from a live slopped neighbor.
    let (ghost_id, live_id) = (id(&p, "ghost"), id(&p, "live"));
    let (gx0, _, gx1, gy1) = inline_band(&mut p, ghost_id);
    let (lx0, _, _, ly1) = inline_band(&mut p, live_id);
    assert_eq!(
        p.hit((gx1 + lx0) * 0.5, ly1 + 6.0),
        Some(live_id),
        "live neighbor slop hits even closer to pointer-events:none run"
    );
    assert_ne!(p.hit((gx0 + gx1) * 0.5, gy1 + 6.0), Some(ghost_id));

    // A closer non-interactive slopped run must not discard a neighboring actionable slop match.
    let (plain_first, press_word) = (id(&p, "plainFirst"), id(&p, "pressWord"));
    let (_, _, pf_x1, _) = inline_band(&mut p, plain_first);
    let (pw_x0, _, _, pw_y1) = inline_band(&mut p, press_word);
    let probe_x = pf_x1 + 1.0;
    let probe_y = pw_y1 + 4.0;
    assert!(
        probe_x - pf_x1 < pw_x0 - probe_x && pw_x0 - probe_x < 12.0,
        "probe x={probe_x} must be closer to plainFirst ({pf_x1}) yet inside pressWord's 12px slop ({pw_x0})"
    );
    assert_eq!(
        p.hit(probe_x, probe_y),
        Some(press_word),
        "non-interactive run's slop must not shadow actionable neighbor's slop"
    );
}

#[test]
fn inline_run_slop_reaches_past_paragraph_edges_and_obeys_clips() {
    let src = r#"component App
  state picked = "none"
  action pick(what: string)
    picked = what
  view
    box position="relative" width=400 height=500 font-family="FixtureSans"
      button testId="behind" appearance="none" position="absolute" left=0 top=10 width=360 height=40 press=pick("behind")
      text testId="open" position="absolute" left=20 top=40 width=300 font-size=20 line-height=1.2
        text "First" testId="first" press=pick("first") -exact-hit-slop="8px 0px"
      box testId="ancestorClip" position="absolute" left=20 top=120 width=300 overflow="hidden"
        text testId="clippedWords" width=300 font-size=20 line-height=1.2
          text "Clipped" testId="clipped" press=pick("clipped") -exact-hit-slop="8px 0px"
      text testId="selfClip" position="absolute" left=20 top=220 width=100 font-size=20 line-height=2 overflow="hidden"
        text "OneLine" testId="one" press=pick("one") -exact-hit-slop="10px 0px"
        text " "
        text "TwoLine" testId="two" press=pick("two") -exact-hit-slop="10px 0px"
      text picked testId="picked" position="absolute" left=20 top=440
"#;
    let mut p = boot_src(src, (400., 500.));

    // Unclipped paragraph: 3px above top edge and 3px below bottom edge reach the inline run.
    let (open, first, behind) = (id(&p, "open"), id(&p, "first"), id(&p, "behind"));
    let open_r = p.rect_of(open).unwrap();
    let (fx0, _, fx1, _) = inline_band(&mut p, first);
    let fx = (fx0 + fx1) * 0.5;
    assert_eq!(
        p.hit(fx, open_r.1 - 3.0),
        Some(first),
        "3px above paragraph"
    );
    assert_eq!(
        p.hit(fx, open_r.1 + open_r.3 + 3.0),
        Some(first),
        "3px below paragraph"
    );
    // Above the paragraph's empty right half (far from any slopped glyph): falls through to behind.
    assert_eq!(
        p.hit(open_r.0 + 250.0, open_r.1 - 3.0),
        Some(behind),
        "empty space above paragraph must not steal hits from boxes behind it"
    );
    click(&mut p, fx, open_r.1 - 3.0);
    assert_eq!(count(&p, "picked"), "first");

    // Ancestor overflow="hidden" clips inline slop outside the ancestor's top and bottom edges.
    let clipped = id(&p, "clipped");
    let clip_r = p.rect_of(id(&p, "ancestorClip")).unwrap();
    let (cx0, _, cx1, _) = inline_band(&mut p, clipped);
    let cx = (cx0 + cx1) * 0.5;
    assert_ne!(p.hit(cx, clip_r.1 - 3.0), Some(clipped));
    assert_ne!(p.hit(cx, clip_r.1 + clip_r.3 + 3.0), Some(clipped));

    // Paragraph's own overflow="hidden" clips past its outer edge, but preserves inter-line slop inside.
    let (self_clip, one) = (id(&p, "selfClip"), id(&p, "one"));
    let self_r = p.rect_of(self_clip).unwrap();
    let (ox0, _, ox1, oy1) = inline_band(&mut p, one);
    let ox = (ox0 + ox1) * 0.5;
    assert_ne!(p.hit(ox, self_r.1 - 3.0), Some(one), "clipped past own top");
    assert_eq!(
        p.hit(ox, oy1 + 3.0),
        Some(one),
        "inter-line slop inside own overflow=hidden box still hits"
    );
}

#[test]
fn inline_run_slop_contact_commits_inside_slop_and_cancels_outside() {
    for (kind, feedback_style) in [
        (PointerKind::Touch, ""),
        (PointerKind::Touch, " -exact-press-opacity=0.5"),
        (PointerKind::Mouse, ""),
        (PointerKind::Mouse, " -exact-press-opacity=0.5"),
    ] {
        let src = format!(
            r#"component App
  state taps = 0
  action hit
    taps = taps + 1
  view
    column padding=40 width=300 font-family="FixtureSans"
      text testId="p" width=240 font-size=20 line-height=2
        text "PressMe" testId="word" press=hit -exact-hit-slop="8px 0px"{feedback_style}
      text `${{taps}}` testId="taps"
"#
        );
        let mut p = boot_src(&src, (340., 260.));
        p.set_pointer_kind(kind);
        let word = id(&p, "word");
        let (x0, _, x1, y1) = inline_band(&mut p, word);
        let x = (x0 + x1) * 0.5;

        // Down inside slop + lift inside slop commits press.
        p.pointer_down(x, y1 + 3.0, 0.).unwrap();
        p.pointer_move(x, y1 + 5.0, 10.).unwrap();
        p.pointer_up(x, y1 + 5.0, 20.).unwrap();
        assert_eq!(count(&p, "taps"), "1", "{kind:?} {feedback_style}");

        // Down inside slop + move outside slop + lift cancels press.
        p.pointer_down(x, y1 + 3.0, 40.).unwrap();
        p.pointer_move(x, y1 + 14.0, 50.).unwrap();
        p.pointer_up(x, y1 + 14.0, 60.).unwrap();
        assert_eq!(
            count(&p, "taps"),
            "1",
            "move outside slop must cancel ({kind:?} {feedback_style})"
        );
    }
}

#[test]
fn inline_href_hover_and_long_press_honor_hit_slop() {
    struct NoopSurface;
    impl SurfacePainter for NoopSurface {
        fn record(
            &mut self,
            _: (f32, f32),
            _: f32,
            _: &mut dyn FnMut(&mut dyn exact_painted::paint::Backend),
        ) -> Vec<u32> {
            Vec::new()
        }
    }

    let src = r#"component App
  state hovered = "no"
  state held = "no"
  action onHover(over: bool)
    hovered = over ? "yes" : "no"
  action onHold
    held = "yes"
  view
    column padding=40 width=300 font-family="FixtureSans"
      text testId="links" width=240 font-size=20 line-height=2
        text "Docs" testId="link" href="https://example.com/slop" hover=onHover contextmenu=onHold -exact-hit-slop="8px 0px"
      text hovered testId="hovered"
      text held testId="held"
"#;
    let mut p = boot_src(src, (340., 260.));
    p.serve_windows(Box::new(NoopSurface));
    p.frame();
    let opened = Rc::new(RefCell::new(Vec::new()));
    let seen = opened.clone();
    p.set_url_opener(move |url| {
        seen.borrow_mut().push(url.to_owned());
        Ok(())
    });

    let link = id(&p, "link");
    let (x0, _, x1, y1) = inline_band(&mut p, link);
    let (x, y) = ((x0 + x1) * 0.5, y1 + 4.0);
    assert_eq!(p.hit(x, y), Some(link));

    // Hover in slop enters; move out of slop leaves.
    p.set_pointer_kind(PointerKind::Mouse);
    p.pointer_move(x, y, 10.).unwrap();
    assert_eq!(count(&p, "hovered"), "yes");
    p.pointer_move(x, y1 + 14.0, 20.).unwrap();
    assert_eq!(count(&p, "hovered"), "no");

    // Tap in slop follows inline href.
    click(&mut p, x, y);
    assert_eq!(&*opened.borrow(), &["https://example.com/slop"]);

    // Long press in slop dispatches contextmenu.
    assert!(p.long_press(x, y, 60.));
    assert_eq!(count(&p, "held"), "yes");
}

#[test]
fn inline_run_padding_slop_and_touch_release_honor_inline_rects() {
    // Inline horizontal padding extends the inline border box; hit slop grows from that border
    // box, and press release stays active inside padding.
    let src = r#"component App
  state picked = "none"
  state taps = 0
  action pick(what: string)
    picked = what
  action bump
    taps = taps + 1
  view
    column padding=20 gap=16 width=300 font-family="FixtureSans"
      text testId="paddedSlop" width=240 font-size=20 line-height=2
        text "A" testId="aSlop" padding="0px 30px" -exact-hit-slop="8px" press=pick("A")
      text testId="paddedPlain" width=240 font-size=20 line-height=2
        text "A" testId="aPlain" padding="0px 30px" -exact-press-opacity=0.5 press=bump
      text picked testId="picked"
      text `${taps}` testId="taps"
"#;
    let mut p = boot_src(src, (340., 300.));
    let a_slop = id(&p, "aSlop");
    let slop_rect = p.rect_of(a_slop).unwrap();
    let slop_y = slop_rect.1 + slop_rect.3 * 0.5;
    // 4px past A's right padding edge, inside its 8px slop.
    assert_eq!(
        p.hit(slop_rect.0 + slop_rect.2 + 4.0, slop_y),
        Some(a_slop),
        "slop must grow from padded inline rect {slop_rect:?}"
    );
    click(&mut p, slop_rect.0 + slop_rect.2 + 4.0, slop_y);
    assert_eq!(count(&p, "picked"), "A");

    // Touch down on glyph A (center of symmetric padding), lift inside right padding (no slop).
    p.set_pointer_kind(PointerKind::Touch);
    let a_plain = id(&p, "aPlain");
    let (px0, py0, px1, py1) = inline_band(&mut p, a_plain);
    let y = (py0 + py1) * 0.5;
    let glyph_x = (px0 + px1) * 0.5;
    let pad_x = px1 - 10.0;
    assert!(pad_x > glyph_x + 10.0);
    p.pointer_down(glyph_x, y, 40.).unwrap();
    p.pointer_move(pad_x, y, 50.).unwrap();
    p.pointer_up(pad_x, y, 60.).unwrap();
    assert_eq!(
        count(&p, "taps"),
        "1",
        "touch release inside inline padding must commit"
    );
}

#[test]
fn inline_run_visible_overflow_ineligible_glyphs_and_horizontal_slop() {
    // Beta's glyphs in visible overflow take a hit inside Alpha's 120px slop,
    // since Beta's own slop puts it in front.
    let overflow_src = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    column padding=20 width=300 font-family="FixtureSans"
      text testId="ov" width=20 white-space="nowrap" font-size=20 line-height=2
        text "Alpha" testId="alpha" press=pick("alpha") -exact-hit-slop="120px"
        text " "
        text "Beta" testId="beta" press=pick("beta") -exact-hit-slop="1px"
      text picked testId="picked"
"#;
    let mut p = boot_src(overflow_src, (340., 220.));
    let (ov, beta) = (id(&p, "ov"), id(&p, "beta"));
    let ov_r = p.rect_of(ov).unwrap();
    let (bx0, by0, bx1, by1) = inline_band(&mut p, beta);
    assert!(bx0 > ov_r.0 + ov_r.2, "Beta must overflow the 20px box");
    let (bx, by) = ((bx0 + bx1) * 0.5, (by0 + by1) * 0.5);
    assert_eq!(
        p.hit(bx, by),
        Some(beta),
        "Beta in visible overflow is in front of Alpha's slop"
    );
    assert_eq!(
        p.hit(ov_r.0 + 80.0, ov_r.1 + 33.0),
        Some(beta),
        "Beta's glyph band in visible overflow at (80, 33) is in front of Alpha's slop"
    );
    click(&mut p, bx, by);
    assert_eq!(count(&p, "picked"), "beta");

    // pointer-events:none / visibility:hidden runs and non-interactive space runs do not block
    // a neighbor's horizontal hit slop.
    let horiz_src = r#"component App
  state picked = "none"
  state held = "none"
  action pick(w: string)
    picked = w
  action hold(w: string)
    held = w
  view
    column padding=20 gap=16 width=340 font-family="FixtureSans"
      text testId="words" width=300 font-size=20 line-height=2
        text "Slowing" testId="slowing" press=pick("Slowing") -exact-hit-slop="8px 4px" -exact-press-opacity=0.5
        text " "
        text "down" testId="down" press=pick("down") -exact-hit-slop="8px 4px"
      text testId="wrapped" width=300 font-size=20 line-height=2 contextmenu=hold("s1")
        text "Alpha" testId="wAlpha" press=pick("Alpha") -exact-hit-slop="8px 4px"
        text " "
        text "Beta" testId="wBeta" press=pick("Beta") -exact-hit-slop="8px 4px"
      text testId="links" width=300 font-size=20 line-height=2
        text "Docs" testId="docLink" href="https://example.com/h" -exact-hit-slop="8px"
        text " "
        text "more" testId="more"
      text testId="peNone" width=300 font-size=20 line-height=2
        text "Ghost" testId="ghost" press=pick("ghost") pointer-events="none"
        text "Live" testId="live1" press=pick("live1") -exact-hit-slop="16px"
      text testId="visHidden" width=300 font-size=20 line-height=2
        text "Hidden" testId="hidden" press=pick("hidden") visibility="hidden"
        text "Live" testId="live2" press=pick("live2") -exact-hit-slop="16px"
      text picked testId="picked"
"#;
    let mut p = boot_src(horiz_src, (380., 500.));

    // Each word's 4px horizontal slop reaches over the plain " " between
    // them; the space is 6.4px wide, so its quarters lie in one slop each.
    let (slowing, down) = (id(&p, "slowing"), id(&p, "down"));
    let (sx0, sy0, sx1, sy1) = inline_band(&mut p, slowing);
    let (dx0, _, _, _) = inline_band(&mut p, down);
    let space_x = sx1 + (dx0 - sx1) * 0.25;
    let mid_y = (sy0 + sy1) * 0.5;
    assert_eq!(p.hit(space_x, mid_y), Some(slowing));
    assert_eq!(p.hit(sx1 + (dx0 - sx1) * 0.75, mid_y), Some(down));
    // Dragging held press onto " " inside Slowing's horizontal slop commits.
    p.set_pointer_kind(PointerKind::Touch);
    p.pointer_down((sx0 + sx1) * 0.5, mid_y, 10.).unwrap();
    p.pointer_move(space_x, mid_y, 20.).unwrap();
    p.pointer_up(space_x, mid_y, 30.).unwrap();
    assert_eq!(count(&p, "picked"), "Slowing");

    // Paragraph with contextmenu wrapping slopped press words + " ": tap on " " hits word.
    let (w_alpha, w_beta) = (id(&p, "wAlpha"), id(&p, "wBeta"));
    let (_, ay0, ax1, ay1) = inline_band(&mut p, w_alpha);
    let (bx0, _, _, _) = inline_band(&mut p, w_beta);
    assert_eq!(
        p.hit(ax1 + (bx0 - ax1) * 0.25, (ay0 + ay1) * 0.5),
        Some(w_alpha),
        "slopped child word must beat paragraph contextmenu on space glyph"
    );

    // Inline href link beside " ": tapping on " " inside 8px slop follows href.
    let (doc_link, more) = (id(&p, "docLink"), id(&p, "more"));
    let (_, ly0, lx1, ly1) = inline_band(&mut p, doc_link);
    let (mx0, _, _, _) = inline_band(&mut p, more);
    let link_space_x = lx1 + (mx0 - lx1) * 0.5;
    let link_y = (ly0 + ly1) * 0.5;
    assert_eq!(p.hit(link_space_x, link_y), Some(doc_link));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let seen = opened.clone();
    p.set_url_opener(move |u| {
        seen.borrow_mut().push(u.to_owned());
        Ok(())
    });
    click(&mut p, link_space_x, link_y);
    assert_eq!(&*opened.borrow(), &["https://example.com/h"]);

    // Tapping 8px inside pointer-events="none" Ghost hits Live's 16px left slop.
    let (ghost, live1) = (id(&p, "ghost"), id(&p, "live1"));
    let (_, gy0, gx1, gy1) = inline_band(&mut p, ghost);
    assert_eq!(
        p.hit(gx1 - 8.0, (gy0 + gy1) * 0.5),
        Some(live1),
        "pointer-events:none glyph must not block Live's left slop"
    );

    // Tapping 8px inside visibility="hidden" Hidden hits Live's 16px left slop.
    let live2 = id(&p, "live2");
    let live2_r = inline_band(&mut p, live2);
    assert_eq!(
        p.hit(live2_r.0 - 8.0, (live2_r.1 + live2_r.3) * 0.5),
        Some(live2),
        "visibility:hidden glyph must not block Live's left slop"
    );
}

#[test]
fn inline_run_slop_obeys_rounded_overflow_clip_and_multicol_fragments() {
    // overflow="hidden" with border-radius=20 clips inline slop at the rounded padding-box corner.
    let round_src = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    box position="relative" width=300 height=200 font-family="FixtureSans"
      text testId="rounded" position="absolute" left=20 top=20 width=100 height=40 overflow="hidden" border-radius=20 font-size=20 line-height=1.2
        text "Corner" testId="corner" press=pick("corner") -exact-hit-slop="12px"
"#;
    let mut p = boot_src(round_src, (300., 200.));
    let (rounded, corner) = (id(&p, "rounded"), id(&p, "corner"));
    let r = p.rect_of(rounded).unwrap();
    // (1, 1) inside the 100x40 bounding box is outside the 20px rounded corner.
    assert_ne!(
        p.hit(r.0 + 1.0, r.1 + 1.0),
        Some(corner),
        "slop must not leak through a rounded overflow:hidden corner"
    );
    // Inside the rounded padding box, below the glyphs in the 12px slop, still hits.
    let corner_r = p.rect_of(corner).unwrap();
    assert_eq!(
        p.hit(r.0 + 40.0, corner_r.1 + corner_r.3 + 4.0),
        Some(corner)
    );

    // Multi-column fragmented paragraphs allow outer inline slop above and below fragments.
    let multi_src = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    box position="relative" padding=40 width=360 height=240 font-family="FixtureSans"
      box width=260 column-count=2 column-gap=20
        text testId="multi" font-size=20 line-height=1.2
          for w, i in ["One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight"] key=i
            if i > 0
              text " "
            text w testId=`w${i}` press=pick(w) -exact-hit-slop="8px 0px"
"#;
    let mut p = boot_src(multi_src, (360., 240.));
    let multi = id(&p, "multi");
    let multi_key = p.host().kernel().node(multi).unwrap().key;
    assert!(
        p.host()
            .kernel()
            .fragments(multi_key)
            .is_some_and(|f| f.len() >= 2),
        "expected fragmented multi-column paragraph"
    );
    let (w0, w7) = (id(&p, "w0"), id(&p, "w7"));
    let w0_r = p.rect_of(w0).unwrap();
    assert_eq!(
        p.hit(w0_r.0 + w0_r.2 * 0.5, w0_r.1 - 3.0),
        Some(w0),
        "3px above first column fragment must hit w0's top slop"
    );
    let w7_r = p.rect_of(w7).unwrap();
    assert_eq!(
        p.hit(w7_r.0 + w7_r.2 * 0.5, w7_r.1 + w7_r.3 + 3.0),
        Some(w7),
        "3px below last column fragment must hit w7's bottom slop"
    );

    // Vertical-only slop must not expose clipped multi-column overflow in the column gutter
    // (neither for initial hit nor for touch press release tracking).
    let gutter_src = r#"component App
  state taps = 0
  action bump
    taps = taps + 1
  view
    box position="relative" padding=20 width=320 height=200 font-family="FixtureSans"
      box testId="cols" width=260 column-count=2 column-gap=20
        text testId="colPara" font-size=20 line-height=1.2
          text "Supercalifragilistic" testId="longWord" press=bump -exact-hit-slop="1px 0px" -exact-press-opacity=0.5
          text " "
          text "NextCol" testId="nextCol"
      text `${taps}` testId="taps"
"#;
    let mut gp = boot_src(gutter_src, (320., 200.));
    let (cols, long_word) = (id(&gp, "cols"), id(&gp, "longWord"));
    let cols_r = gp.rect_of(cols).unwrap();
    let lw_r = gp.rect_of(long_word).unwrap();
    let mid_y = lw_r.1 + lw_r.3 * 0.5;
    let gutter_x = cols_r.0 + 130.0; // halfway across the 20px gap between 120px columns
    assert!(
        lw_r.0 + lw_r.2 > gutter_x,
        "long word must overflow column 1 into the gutter: lw_r={lw_r:?}, gutter_x={gutter_x}"
    );
    assert_ne!(
        gp.hit(gutter_x, mid_y),
        Some(long_word),
        "vertical-only slop must not make clipped column-1 text clickable in the gutter"
    );
    gp.set_pointer_kind(PointerKind::Touch);
    gp.pointer_down(cols_r.0 + 40.0, mid_y, 0.).unwrap();
    gp.pointer_move(gutter_x, mid_y, 10.).unwrap();
    gp.pointer_up(gutter_x, mid_y, 20.).unwrap();
    assert_eq!(
        count(&gp, "taps"),
        "0",
        "touch release dragged into clipped column gutter must cancel"
    );
}

#[test]
fn inline_run_slop_owner_and_ancestor_press_feedback_commits() {
    // When a paragraph (or ancestor) owns press + press-opacity and an inline descendant owns
    // slop, a stationary touch in the outer slop commits and moving outside cancels.
    let src = r#"component App
  state paraTaps = 0
  state cardTaps = 0
  action onPara
    paraTaps = paraTaps + 1
  action onCard
    cardTaps = cardTaps + 1
  view
    column padding=40 gap=40 width=320 font-family="FixtureSans"
      text testId="para" width=240 font-size=20 line-height=1.2 press=onPara -exact-press-opacity=0.5
        text "First" testId="first" -exact-hit-slop="8px 0px"
      column testId="card" width=240 press=onCard -exact-press-opacity=0.5
        text testId="cardPara" width=240 font-size=20 line-height=1.2
          text "Second" testId="second" -exact-hit-slop="8px 0px"
      text `${paraTaps}` testId="paraTaps"
      text `${cardTaps}` testId="cardTaps"
"#;
    let mut p = boot_src(src, (360., 360.));
    p.set_pointer_kind(PointerKind::Touch);

    let (para, first) = (id(&p, "para"), id(&p, "first"));
    let para_r = p.rect_of(para).unwrap();
    let first_r = p.rect_of(first).unwrap();
    let fx = first_r.0 + first_r.2 * 0.5;
    let fy = para_r.1 - 3.0;
    assert_eq!(p.hit(fx, fy), Some(para));
    p.pointer_down(fx, fy, 0.).unwrap();
    p.pointer_up(fx, fy, 16.).unwrap();
    assert_eq!(
        count(&p, "paraTaps"),
        "1",
        "paragraph-owned press with press-opacity must commit in child's outer slop"
    );
    // Moving outside child's slop cancels.
    p.pointer_down(fx, fy, 40.).unwrap();
    p.pointer_move(fx, para_r.1 - 14.0, 50.).unwrap();
    p.pointer_up(fx, para_r.1 - 14.0, 60.).unwrap();
    assert_eq!(count(&p, "paraTaps"), "1");

    // Ancestor column-owned press with press-opacity and grandchild inline slop.
    let (card_para, second) = (id(&p, "cardPara"), id(&p, "second"));
    let cp_r = p.rect_of(card_para).unwrap();
    let second_r = p.rect_of(second).unwrap();
    let sx = second_r.0 + second_r.2 * 0.5;
    let sy = cp_r.1 - 3.0;
    p.pointer_down(sx, sy, 80.).unwrap();
    p.pointer_up(sx, sy, 96.).unwrap();
    assert_eq!(
        count(&p, "cardTaps"),
        "1",
        "ancestor-owned press with press-opacity must commit in grandchild's outer slop"
    );
    // Starting inside card and lifting 3px above card inside Second's 8px slop must also commit.
    p.pointer_down(sx, cp_r.1 + 1.0, 110.).unwrap();
    p.pointer_move(sx, sy, 120.).unwrap();
    p.pointer_up(sx, sy, 130.).unwrap();
    assert_eq!(
        count(&p, "cardTaps"),
        "2",
        "moving from inside card into grandchild's valid outer slop must commit"
    );
    p.pointer_down(sx, cp_r.1 + 1.0, 150.).unwrap();
    p.pointer_move(sx, cp_r.1 - 14.0, 160.).unwrap();
    p.pointer_up(sx, cp_r.1 - 14.0, 170.).unwrap();
    assert_eq!(count(&p, "cardTaps"), "2");
}

#[test]
fn inline_run_slop_bounds_cover_negative_letter_spacing_and_narrow_nowrap() {
    // Cached outer slop bounds must scan every glyph on a line, not only first/last.
    let src = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    column padding=24 gap=24 width=340 font-family="FixtureSans"
      text testId="wide" width=300 font-size=20 line-height=1.5
        text "Slowing" testId="wideSlowing" press=pick("wide") -exact-hit-slop="8px"
        text "vvvvvv" letter-spacing="-30px"
      text testId="narrow" width=20 white-space="nowrap" font-size=20 line-height=1.5
        text "Slowing" testId="narrowSlowing" press=pick("narrow") -exact-hit-slop="8px"
        text "vvvvvv" letter-spacing="-30px"
      text testId="backward" width=300 font-size=16 line-height=1.5 letter-spacing="-8px"
        text "WWWW iiiiiiiiiiii" testId="backRun" press=pick("back") -exact-hit-slop="8px"
      text picked testId="picked"
"#;
    let mut p = boot_src(src, (380., 360.));

    // Interior tap and 4px right-of-Slowing tap must not trip slop_bounds debug_assert or miss.
    let ws = id(&p, "wideSlowing");
    let wsr = p.rect_of(ws).unwrap();
    assert_eq!(p.hit(wsr.0 + 10.0, wsr.1 + wsr.3 * 0.5), Some(ws));
    assert_eq!(
        p.hit(wsr.0 + wsr.2 + 4.0, wsr.1 + wsr.3 * 0.5),
        Some(ws),
        "4px right of wide Slowing must hit its 8px slop"
    );

    let ns = id(&p, "narrowSlowing");
    let nsr = p.rect_of(ns).unwrap();
    assert_eq!(
        p.hit(nsr.0 + nsr.2 + 4.0, nsr.1 + nsr.3 * 0.5),
        Some(ns),
        "4px beyond Slowing in narrow nowrap box must hit its 8px slop"
    );

    let br = id(&p, "backRun");
    let brr = p.rect_of(br).unwrap();
    assert_eq!(
        p.hit(brr.0 + brr.2 + 4.0, brr.1 + brr.3 * 0.5),
        Some(br),
        "4px right of backward-running negative letter-spacing run must hit its 8px slop"
    );
}

#[test]
fn a_siblings_slop_lies_over_plain_glyphs_and_the_later_slop_is_in_front() {
    let src = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    column padding=24 gap=24 width=340 font-family="FixtureSans"
      text testId="pressSpanPara" width=300 font-size=20 line-height=2
        text testId="pressSpan" press=pick("span")
          text "Left" testId="pLeft"
          text " "
          text "Right" testId="pRight" press=pick("right") -exact-hit-slop="0px 0px 0px 50px"
      text testId="linkSpanPara" width=300 font-size=20 line-height=2
        text testId="linkSpan" href="https://example.test/outer"
          text "Left" testId="lLeft"
          text " "
          text "Right" testId="lRight" href="https://example.test/right" -exact-hit-slop="0px 0px 0px 50px"
      text testId="siblingSlopPara" width=300 font-size=20 line-height=2
        text testId="outerSlop" press=pick("outer")
          text "Left" testId="sLeft" press=pick("left") -exact-hit-slop="16px"
          text " "
          text "Right" testId="sRight" -exact-hit-slop="16px"
      text testId="disLinkPara" width=300 font-size=20 line-height=2
        text href="https://example.test/disabled-child"
          text "Blocked" testId="disChild" disabled=true -exact-hit-slop="12px"
      text picked testId="picked"
"#;
    let mut p = boot_src(src, (380., 420.));
    let opened = Rc::new(RefCell::new(Vec::<String>::new()));
    let log = opened.clone();
    p.set_url_opener(move |u| {
        log.borrow_mut().push(u.to_owned());
        Ok(())
    });

    // Right's 50px left slop lies over Left, which has none, though pressSpan
    // around Left takes a press, as Right's slop box does on the web.
    let (p_right, p_left) = (id(&p, "pRight"), id(&p, "pLeft"));
    let (lx0, ly0, lx1, ly1) = inline_band(&mut p, p_left);
    let (lcx, lcy) = ((lx0 + lx1) * 0.5, (ly0 + ly1) * 0.5);
    assert_eq!(p.hit(lcx, lcy), Some(p_right));
    click(&mut p, lcx, lcy);
    assert_eq!(count(&p, "picked"), "right");

    // So does a link's: tapping Left follows Right's href, not linkSpan's.
    let (l_right, l_left) = (id(&p, "lRight"), id(&p, "lLeft"));
    let (llx0, lly0, llx1, lly1) = inline_band(&mut p, l_left);
    let (llcx, llcy) = ((llx0 + llx1) * 0.5, (lly0 + lly1) * 0.5);
    assert_eq!(p.hit(llcx, llcy), Some(l_right));
    click(&mut p, llcx, llcy);
    assert_eq!(&*opened.borrow(), &["https://example.test/right"]);

    // Where two siblings' slop overlaps, the later one is in front: below
    // Right and 14px from Left, Right (whose press is outerSlop's) takes it.
    let (outer_slop, s_left, s_right) = (id(&p, "outerSlop"), id(&p, "sLeft"), id(&p, "sRight"));
    let (_, _, slx1, _) = inline_band(&mut p, s_left);
    let (srx0, _, srx1, sry1) = inline_band(&mut p, s_right);
    let gap_x = (slx1 + 14.0).min(srx1 - 1.0).max(srx0 + 1.0);
    assert!(gap_x - slx1 < 16.0 && gap_x > srx0);
    let gap_y = sry1 + 1.0;
    assert_eq!(p.hit(gap_x, gap_y), Some(outer_slop));
    click(&mut p, gap_x, gap_y);
    assert_eq!(count(&p, "picked"), "outer");

    // Disabled child's slop inside an inline href must not open the link in ordinary content either.
    let dis_child = id(&p, "disChild");
    let (dx0, _, dx1, dy1) = inline_band(&mut p, dis_child);
    let (dcx, dsy) = ((dx0 + dx1) * 0.5, dy1 + 6.0);
    assert_eq!(p.hit(dcx, dsy), Some(dis_child));
    click(&mut p, dcx, dsy);
    assert_eq!(opened.borrow().len(), 1);
}

#[test]
fn inline_run_pointer_events_auto_inside_none_order_and_feedback_bounds() {
    let src = r#"component App
  state picked = "none"
  state boxTaps = 0
  state behindTaps = 0
  state paraTaps = 0
  state padTaps = 0
  action pick(w: string)
    picked = w
  action onBox
    boxTaps = boxTaps + 1
  action onBehind
    behindTaps = behindTaps + 1
  action onPara
    paraTaps = paraTaps + 1
  action onPad
    padTaps = padTaps + 1
  view
    column padding=20 gap=16 width=340 font-family="FixtureSans"
      text testId="tight" width=79 font-size=20 line-height=1
        text "Hello" testId="h1" press=pick("h1")
        text " "
        text "Hello" testId="h2" press=pick("h2")
      box testId="narrow" width=80 height=40 overflow="visible" press=onBox -exact-press-opacity=0.5
        box testId="wideChild" width=220 height=40
      box position="relative" width=260 height=70
        button testId="behind" position="absolute" left=0 top=0 width=260 height=70 press=onBehind
          text "behind"
        text testId="nonePara" position="absolute" left=16 top=16 width=220 font-size=20 line-height=1.2 press=onPara pointer-events="none"
          text "Word" testId="autoWord" pointer-events="auto" -exact-hit-slop="8px"
      text testId="padPara" width=260 font-size=20 line-height=1.4
        text testId="padOuter" press=onPad -exact-press-opacity=0.5
          text "Alpha" testId="padInner" padding="0px 20px"
      text picked testId="picked"
      text `${boxTaps}` testId="boxTaps"
      text `${behindTaps}` testId="behindTaps"
      text `${paraTaps}` testId="paraTaps"
      text `${padTaps}` testId="padTaps"
"#;
    let mut p = boot_src(src, (380., 500.));
    p.set_pointer_kind(PointerKind::Touch);

    // Overlapping unslopped glyph bands preserve first qualifying glyph in layout order.
    let (tight, h1) = (id(&p, "tight"), id(&p, "h1"));
    let tr = p.rect_of(tight).unwrap();
    assert_eq!(
        p.hit(tr.0 + 4.0, tr.1 + 20.0),
        Some(h1),
        "overlapping unslopped lines must keep first qualifying glyph in layout order"
    );

    // Ordinary pressable box with an overflowing unslopped child cancels when leaving the owner.
    let narrow = id(&p, "narrow");
    let nr = p.rect_of(narrow).unwrap();
    p.pointer_down(nr.0 + 79.0, nr.1 + 20.0, 0.).unwrap();
    p.pointer_move(nr.0 + 84.0, nr.1 + 20.0, 10.).unwrap();
    p.pointer_up(nr.0 + 84.0, nr.1 + 20.0, 20.).unwrap();
    assert_eq!(
        count(&p, "boxTaps"),
        "0",
        "leaving an ordinary pressable box onto an overflowing unslopped child must cancel"
    );
    p.pointer_down(nr.0 + 79.0, nr.1 + 20.0, 30.).unwrap();
    p.pointer_up(nr.0 + 79.0, nr.1 + 20.0, 40.).unwrap();
    assert_eq!(count(&p, "boxTaps"), "1");

    // Pressable pointer-events="none" paragraph with pointer-events="auto" slopped child:
    // tapping 4px below Word hits autoWord and bubbles to nonePara, not the behind button.
    let (behind, auto_word) = (id(&p, "behind"), id(&p, "autoWord"));
    let (wx0, wy0, wx1, wy1) = inline_band(&mut p, auto_word);
    let wx = (wx0 + wx1) * 0.5;
    let below_y = wy1 + 4.0;
    assert_eq!(p.hit(wx, below_y), Some(auto_word));
    click(&mut p, wx, below_y);
    assert_eq!(count(&p, "paraTaps"), "1");
    assert_eq!(count(&p, "behindTaps"), "0");
    // Tapping directly on Word also hits autoWord and bubbles to nonePara.
    assert_eq!(p.hit(wx, (wy0 + wy1) * 0.5), Some(auto_word));
    click(&mut p, wx, (wy0 + wy1) * 0.5);
    assert_eq!(count(&p, "paraTaps"), "2");
    assert_eq!(count(&p, "behindTaps"), "0");
    // Tapping outside Word and its 8px slop reaches the behind button.
    assert_eq!(p.hit(wx1 + 40.0, (wy0 + wy1) * 0.5), Some(behind));
    click(&mut p, wx1 + 40.0, (wy0 + wy1) * 0.5);
    assert_eq!(count(&p, "behindTaps"), "1");

    // Stationary touch inside an unslopped padded inline child's right padding commits outer press.
    let (pad_outer, pad_inner) = (id(&p, "padOuter"), id(&p, "padInner"));
    let (px0, py0, px1, py1) = inline_band(&mut p, pad_inner);
    let pad_x = px1 - 4.0;
    let pad_y = (py0 + py1) * 0.5;
    assert!(pad_x > px0);
    assert_eq!(p.hit(pad_x, pad_y), Some(pad_outer));
    p.pointer_down(pad_x, pad_y, 100.).unwrap();
    p.pointer_up(pad_x, pad_y, 116.).unwrap();
    assert_eq!(
        count(&p, "padTaps"),
        "1",
        "stationary touch inside padded inline child must commit outer press-opacity owner"
    );
}

#[test]
fn inline_run_exact_first_glyph_routes_to_paragraph_before_later_run() {
    let src = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    column padding=20 gap=20 width=200 font-family="FixtureSans"
      text testId="plain" width=79 font-size=20 line-height=1 press=pick("para")
        text "Hello" testId="h1"
        text " "
        text "Hello" testId="h2" press=pick("second")
      text testId="padded" width=79 font-size=20 line-height=1 press=pick("paddedPara")
        text "Hello" testId="ph1"
        text " "
        text "Hello" testId="ph2" padding="0px 4px" press=pick("paddedSecond")
      text testId="steal" width=200 font-size=20 line-height=2 press=pick("stealPara")
        text "Plain" testId="plainWord"
        text " "
        text "Next" testId="slopNext" press=pick("next") -exact-hit-slop="0px 0px 0px 60px"
      text picked testId="picked"
"#;
    let mut p = boot_src(src, (240., 300.));
    for (para_name, expected) in [("plain", "para"), ("padded", "paddedPara")] {
        let para = id(&p, para_name);
        let pr = p.rect_of(para).unwrap();
        assert_eq!(
            p.hit(pr.0 + 4.0, pr.1 + 20.0),
            Some(para),
            "first eligible glyph on {para_name} must route to paragraph, not second run"
        );
        click(&mut p, pr.0 + 4.0, pr.1 + 20.0);
        assert_eq!(count(&p, "picked"), expected);
    }
    // Next's 60px left slop takes Plain's glyphs from the paragraph's press, as
    // Next's slop box lies over them on the web.
    let (next, plain_word) = (id(&p, "slopNext"), id(&p, "plainWord"));
    let (px0, py0, px1, py1) = inline_band(&mut p, plain_word);
    let (pcx, pcy) = ((px0 + px1) * 0.5, (py0 + py1) * 0.5);
    assert_eq!(p.hit(pcx, pcy), Some(next));
    click(&mut p, pcx, pcy);
    assert_eq!(count(&p, "picked"), "next");
}

#[test]
fn inline_run_ineligible_ancestor_bubbles_link_press_and_hidden_feedback() {
    let src = r#"component App
  state peTaps = 0
  state visTaps = 0
  action onPe
    peTaps = peTaps + 1
  action onVis
    visTaps = visTaps + 1
  view
    column padding=20 gap=20 width=340 font-family="FixtureSans"
      text testId="peLinkPara" width=300 font-size=20 line-height=2
        text testId="peLnk" href="https://example.test/pe" pointer-events="none"
          text "Open" testId="peOpen" pointer-events="auto" -exact-hit-slop="8px"
      text testId="visLinkPara" width=300 font-size=20 line-height=2
        text testId="visLnk" href="https://example.test/vis" visibility="hidden"
          text "Open" testId="visOpen" visibility="visible" -exact-hit-slop="8px"
      text testId="peSpanPara" width=300 font-size=20 line-height=2
        text testId="peSpan" press=onPe -exact-press-opacity=0.5 pointer-events="none"
          text "Tap" testId="peChild" pointer-events="auto" -exact-hit-slop="8px"
          text " "
          text "NoneSib" testId="noneSib"
      text testId="visSpanPara" width=300 font-size=20 line-height=2
        text testId="visSpan" press=onVis -exact-press-opacity=0.5 visibility="hidden"
          text "Vis" testId="visChild" visibility="visible" -exact-hit-slop="8px"
          text " "
          text "HidSib" testId="hidSib"
      text `${peTaps}` testId="peTaps"
      text `${visTaps}` testId="visTaps"
"#;
    let mut p = boot_src(src, (380., 460.));
    let opened = Rc::new(RefCell::new(Vec::<String>::new()));
    let log = opened.clone();
    p.set_url_opener(move |u| {
        log.borrow_mut().push(u.to_owned());
        Ok(())
    });

    for (child_name, expected_url) in [
        ("peOpen", "https://example.test/pe"),
        ("visOpen", "https://example.test/vis"),
    ] {
        let child = id(&p, child_name);
        let (x0, y0, x1, y1) = inline_band(&mut p, child);
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let slop_y = y1 + 4.0;
        assert_eq!(p.hit(cx, cy), Some(child), "{child_name} exact hit");
        assert_eq!(p.hit(cx, slop_y), Some(child), "{child_name} slop hit");
        click(&mut p, cx, cy);
        click(&mut p, cx, slop_y);
        assert_eq!(
            &opened.borrow()[opened.borrow().len() - 2..],
            &[expected_url, expected_url],
            "{child_name} must follow ancestor href on exact and slop taps"
        );
    }

    let pe_child = id(&p, "peChild");
    let (px0, py0, px1, py1) = inline_band(&mut p, pe_child);
    let px = (px0 + px1) * 0.5;
    let py = (py0 + py1) * 0.5;
    assert_eq!(p.hit(px, py), Some(pe_child));
    assert_eq!(p.hit(px, py1 + 4.0), Some(pe_child));
    click(&mut p, px, py);
    click(&mut p, px, py1 + 4.0);
    assert_eq!(count(&p, "peTaps"), "2");
    // Touching pointer-events:auto child of a pointer-events:none press-opacity
    // span and moving onto an inherited-none sibling beyond the child's slop must cancel.
    p.set_pointer_kind(PointerKind::Touch);
    p.pointer_down(px, py, 50.).unwrap();
    p.pointer_move(px1 + 20.0, py, 60.).unwrap();
    p.pointer_up(px1 + 20.0, py, 70.).unwrap();
    assert_eq!(
        count(&p, "peTaps"),
        "2",
        "releasing on inherited pointer-events:none sibling must cancel pointer-events:none span"
    );

    // Touch feedback on visibility="hidden" inline owner tracks visible child (exact & slop)
    // and cancels when dragged onto a hidden sibling.
    p.set_pointer_kind(PointerKind::Touch);
    let vis_child = id(&p, "visChild");
    let (vx0, vy0, vx1, vy1) = inline_band(&mut p, vis_child);
    let (vx, vy) = ((vx0 + vx1) * 0.5, (vy0 + vy1) * 0.5);
    p.pointer_down(vx, vy, 100.).unwrap();
    p.pointer_up(vx, vy, 116.).unwrap();
    assert_eq!(count(&p, "visTaps"), "1", "exact touch on visible child");
    p.pointer_down(vx, vy1 + 4.0, 140.).unwrap();
    p.pointer_up(vx, vy1 + 4.0, 156.).unwrap();
    assert_eq!(count(&p, "visTaps"), "2", "slop touch on visible child");
    p.pointer_down(vx, vy, 180.).unwrap();
    p.pointer_move(vx1 + 35.0, vy, 190.).unwrap();
    p.pointer_up(vx1 + 35.0, vy, 200.).unwrap();
    assert_eq!(
        count(&p, "visTaps"),
        "2",
        "dragging off visible child onto hidden sibling must cancel"
    );
}

#[test]
fn inline_run_negative_margin_zero_width_empty_slop_and_large_siblings() {
    let src = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    column padding=60 gap=24 width=360 font-family="FixtureSans"
      text testId="negPara" width=220 font-size=20 line-height=1.5
        text "" testId="negEmpty" padding="0px 10px" margin-left="-30px" press=pick("negEmpty") -exact-hit-slop="8px"
        text "Hello" testId="hello"
      box width=240 height=60 position="relative"
        box position="absolute" left=0 top=0 width=20 height=20 wrap-flow="both" shape-outside="inset(0)"
        text testId="flowPara" width=220 font-size=20 line-height=1.5
          text "Word" testId="flowWord" padding="0px 10px" margin-right="-20px" press=pick("flowWord") -exact-hit-slop="8px"
          text "Next"
      text testId="zeroPara" width=240 font-size=20 line-height=1.5
        text "Left" testId="leftWord"
        text "" testId="zeroEmpty" press=pick("zeroEmpty") -exact-hit-slop="8px" -exact-press-opacity=0.5
      box testId="cols" width=240 column-count=2 column-gap=20
        text testId="colPara" font-size=20 line-height=1.2
          text "Supercalifragilistic"
          text "" testId="colEmpty" press=pick("colEmpty") -exact-hit-slop="8px"
          text " NextCol"
      box testId="edgeCols" width=220 column-count=2 column-gap=20
        text testId="edgeColPara" text-indent=100 font-size=20 line-height=1.2
          text "" testId="edgeEmpty" press=pick("edgeEmpty") -exact-hit-slop="8px"
          text "Hello"
          text " NextCol"
      text picked testId="picked"
"#;
    let mut p = boot_src(src, (420., 520.));

    // Negative margin empty padded run extends left to -38..-2: must hit without debug_assert panic.
    let (neg_para, neg_empty) = (id(&p, "negPara"), id(&p, "negEmpty"));
    let npr = p.rect_of(neg_para).unwrap();
    let ney = npr.1 + npr.3 * 0.5;
    assert_eq!(
        p.hit(npr.0 - 34.0, ney),
        Some(neg_empty),
        "overhanging negative-margin empty run must hit in -38..-28 band"
    );
    click(&mut p, npr.0 - 34.0, ney);
    assert_eq!(count(&p, "picked"), "negEmpty");

    // Flowed paragraph with negative margin-right must not understate slop_bounds or panic.
    let flow_word = id(&p, "flowWord");
    let fwr = p.rect_of(flow_word).unwrap();
    assert_eq!(
        p.hit(fwr.0 + fwr.2 + 4.0, fwr.1 + fwr.3 * 0.5),
        Some(flow_word),
        "flowed negative-margin run must hit in overhanging right slop band"
    );

    // Zero-width empty pressable inline after Left hits 3px to its right and commits touch release.
    let (left_word, zero_empty) = (id(&p, "leftWord"), id(&p, "zeroEmpty"));
    let (_, ly0, lx1, ly1) = inline_band(&mut p, left_word);
    let (zx, zy) = (lx1 + 3.0, (ly0 + ly1) * 0.5);
    assert_eq!(
        p.hit(zx, zy),
        Some(zero_empty),
        "zero-width insertion rect must survive until after slop growth"
    );
    p.set_pointer_kind(PointerKind::Touch);
    let now = p.host().now();
    p.pointer_down(zx, zy, now + 10.).unwrap();
    p.pointer_up(zx, zy, now + 26.).unwrap();
    assert_eq!(
        count(&p, "picked"),
        "zeroEmpty",
        "touch release tracking must preserve zero-width insertion rect slop"
    );

    // Out-of-clip zero-width empty run past column 1 must not hit in the column gutter.
    let (cols, col_empty) = (id(&p, "cols"), id(&p, "colEmpty"));
    let cols_r = p.rect_of(cols).unwrap();
    let gutter_x = cols_r.0 + 120.0; // halfway across 20px gap between 110px columns
    assert_ne!(
        p.hit(gutter_x, cols_r.1 + 12.0),
        Some(col_empty),
        "out-of-column-clip zero-width insertion rect must not leak into gutter"
    );

    // Multi-column line touching column 1's right clip edge (x=100) with leading
    // zero-width empty run must keep slop_bounds a superset of clipped_for_slop without panic.
    let (edge_cols, edge_empty) = (id(&p, "edgeCols"), id(&p, "edgeEmpty"));
    let ecr = p.rect_of(edge_cols).unwrap();
    assert_eq!(
        p.hit(ecr.0 + 96.0, ecr.1 + 12.0),
        Some(edge_empty),
        "empty run on column 1's right clip boundary must hit inside its 8px left slop"
    );

    // 1,024 sibling slopped runs overlapping one point resolve cleanly (linear complexity
    // is verified deterministically by `inline_frame::tests::mark_shadowed_is_linear_*`).
    let mut big = String::from(
        r#"component App
  state picked = -1
  action pick(i: number)
    picked = i
  view
    column padding=20 width=320 font-family="FixtureSans"
      text testId="big" width=280 font-size=12 line-height=1.2
"#,
    );
    for i in 0..1024 {
        big.push_str(&format!(
            "        text \"a\" testId=\"r{i}\" press=pick({i}) -exact-hit-slop=\"500px\"\n"
        ));
    }
    let mut bp = boot_src(&big, (360., 360.));
    let big_id = id(&bp, "big");
    let br = bp.rect_of(big_id).unwrap();
    let hit = bp.hit(br.0 + 140.0, br.1 - 10.0);
    assert!(hit.is_some() && hit != Some(big_id));
}
