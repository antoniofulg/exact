use super::*;

#[test]
fn adjacent_links_are_hit_in_an_accepted_region() {
    let _service = crate::content_region::test_service();
    let source = r#"component App
  view
    view id="owner" width=200 height=100 overflow="hidden"
      column id="content" width=200 height=100 padding-left=4
        text font-size=16 testId="inline"
          text "A" href="/first" testId="first"
          text "B" href="/second" testId="second"
        text "[A](/first)" markup="markdown" font-size=16 testId="markdown"
      text "pending" id="pending" position="absolute"
"#;
    let (mut p, error) = Presenter::boot_region_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (200., 100.),
        2.625,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
        ContentRegionRegistration {
            activate: None,
            owner: "owner",
            content: "content",
            pending: "pending",
        },
    )
    .unwrap();
    assert_eq!(error, None);
    p.frame();
    ready(&mut p);
    let frame = p.display_frame().unwrap();
    assert!(p.display_complete(&frame));
    assert!(p.host.content_region().unwrap().publication_painted());
    let glyph = |p: &mut Presenter<()>, name, index: usize| {
        let paragraph = id(p, name);
        let rect = p.rect_of(paragraph).unwrap();
        let text = p.paragraph(paragraph).unwrap();
        let line = text.layout_runs().next().unwrap();
        let glyph = &line.glyphs[index];
        let x = rect.0 + glyph.x;
        let y = rect.1 + text.baselines()[0] - 4.;
        (x, y, glyph.w)
    };
    let (x, y, _) = glyph(&mut p, "inline", 1);
    for (dx, target) in [(-0.25, "first"), (0.25, "second")] {
        let x = x + dx / 2.625;
        let hit = id(&p, target);
        assert_eq!(p.hit(x, y), Some(hit));
        assert_eq!(
            p.link_at(hit, Some((x, y))).and_then(|link| link.href),
            Some(format!("/{target}"))
        );
    }
    let (x, y, w) = glyph(&mut p, "markdown", 0);
    assert_eq!(
        p.link_at(id(&p, "markdown"), Some((x + w / 2., y)))
            .and_then(|link| link.href)
            .as_deref(),
        Some("/first")
    );
}

#[test]
fn retained_inline_opacity_uses_the_accepted_source() {
    let _service = crate::content_region::test_service();
    let draw = |opacity: f32, paint: &str| {
        crate::content_region::test_wait_idle();
        let source = format!(
            "component App\n  state changed = false\n  action replace\n    changed = true\n  view\n    view id=\"owner\" width=400 height=200 overflow-x=\"hidden\" overflow-y=\"hidden\"\n      view id=\"content\" width=400 height=200\n        text font-size=32 color=\"#000000\" opacity=0.5 {paint} testId=\"paragraph\" press=replace\n          text opacity=0.5\n            text (changed ? \"new paragraph\" : \"HHHH\") opacity=(changed ? 1 : {opacity})\n      text \"pending\" id=\"pending\" position=\"absolute\"\n"
        );
        let (mut p, error) = Presenter::boot_region_with_fixture_fonts(
            &crate::test_plan(&source),
            (),
            (400., 200.),
            1.,
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
            PainterChoice::Cpu,
            ContentRegionRegistration {
                activate: None,
                owner: "owner",
                content: "content",
                pending: "pending",
            },
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        p.frame();
        ready(&mut p);
        let original = p.frame().clone();
        let (mut live, error) = Presenter::boot_with_fixture_fonts(
            &crate::test_plan(&source),
            (),
            (400., 200.),
            1.,
            PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        assert!(
            original.data() == live.frame().data(),
            "retained paint differs for {paint}"
        );
        let gate = crate::content_region::test_hooks::next_text();
        assert!(p
            .host
            .dispatch_at(id(&p, "paragraph"), Event::Press, 1.)
            .is_none());
        assert!(p.after_commit().is_none());
        gate.entered();
        assert_eq!(
            p.frame().data(),
            original.data(),
            "pending opacity must not change accepted ink"
        );
        drop(gate);
        ready(&mut p);
        original
    };
    for paint in [
        "",
        "text-decoration-line=\"underline\"",
        "text-shadow=\"0px 40px 0px red\"",
    ] {
        let full = draw(1., paint);
        assert!(full
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| *p != [255; 4]));
        for opacity in [0., 0.5] {
            let actual = draw(opacity, paint);
            for (a, s) in actual.data().iter().zip(full.data()) {
                let expected = (255. - f32::from(255 - s) * opacity).round() as u8;
                assert!(
                    a.abs_diff(expected) <= 2,
                    "opacity {opacity}: {a} instead of {expected}"
                );
            }
        }
    }
}

#[test]
fn retained_inline_opacity_is_the_presented_opacity() {
    let _service = crate::content_region::test_service();
    crate::content_region::test_wait_idle();
    // At 0 ms the fill holds the run at opacity 0; its style says 1.
    let source = "keyframes appear\n  from opacity=0\n  to opacity=1\ncomponent App\n  view\n    view id=\"owner\" width=400 height=200 overflow-x=\"hidden\" overflow-y=\"hidden\"\n      view id=\"content\" width=400 height=200\n        text font-size=32 color=\"#000000\"\n          text opacity=0.5\n            text \"HHHH\" animation=\"appear 1s linear both\"\n      text \"pending\" id=\"pending\" position=\"absolute\"\n";
    let (mut p, error) = Presenter::boot_region_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (400., 200.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
        ContentRegionRegistration {
            activate: None,
            owner: "owner",
            content: "content",
            pending: "pending",
        },
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.frame();
    ready(&mut p);
    let retained = p.frame().clone();
    let (mut live, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (400., 200.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let live = live.frame().clone();
    assert!(
        live.data()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [255; 4]),
        "the live painter shows the run at its presented opacity, 0"
    );
    assert!(
        retained.data() == live.data(),
        "the retained paragraph takes the presented opacity"
    );
}

#[test]
fn retained_basic_clip_hits_use_the_published_ancestor_shape() {
    let _service = crate::content_region::test_service();
    let source = r#"component App
  state changed = false
  action replace
    changed = true
  view
    view id="owner" width=200 height=200 overflow="hidden"
      view id="content" width=200 height=200
        view width=100 height=100 clip-path=(changed ? "none" : "inset(25%)")
          view width=100 height=100 testId="hit" press=replace
      text "pending" id="pending" position="absolute"
"#;
    let (mut p, error) = Presenter::boot_region_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (200., 200.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
        ContentRegionRegistration {
            activate: None,
            owner: "owner",
            content: "content",
            pending: "pending",
        },
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.frame();
    ready(&mut p);
    let first = p.display_frame().unwrap();
    assert!(p.display_complete(&first));
    let target = id(&p, "hit");
    assert_ne!(p.hit(5., 5.), Some(target));
    assert_eq!(p.hit(50., 50.), Some(target));
    p.pointer_down(5., 5., 0.).unwrap();
    p.pointer_up(5., 5., 1.).unwrap();
    assert_ne!(p.hit(5., 5.), Some(target));
    p.pointer_down(50., 50., 2.).unwrap();
    p.pointer_up(50., 50., 3.).unwrap();
    ready(&mut p);
    let second = p.display_frame().unwrap();
    assert_ne!(
        p.hit(5., 5.),
        Some(target),
        "unacknowledged scene keeps its clip"
    );
    assert!(p.display_complete(&second));
    assert_eq!(
        p.hit(5., 5.),
        Some(target),
        "published replacement has no clip"
    );
}

#[test]
fn retained_inline_slop_outer_respects_acknowledged_pointer_eligibility() {
    // A retained paragraph with pointer-events="none" in picture A keeps its acknowledged
    // ineligibility in outer inline slop until commit B is acknowledged.
    let _service = crate::content_region::test_service();
    crate::content_region::test_wait_idle();
    let source = r#"component App
  state live = false
  state taps = 0
  action flip
    live = true
  action go
    taps = taps + 1
  view
    column width=300 height=200
      button testId="flip" height=24 press=flip
        text "flip"
      view id="owner" width=300 height=160 overflow="hidden"
        column id="content" width=300 height=160 padding=30
          text testId="para" width=240 font-size=20 line-height=1.2 pointer-events=(live ? "auto" : "none")
            text "Word" testId="word" press=go pointer-events=(live ? "auto" : "none") -exact-hit-slop="8px 0px"
        text "pending" id="pending" position="absolute"
"#;
    let (mut p, error) = Presenter::boot_region_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (300., 200.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
        ContentRegionRegistration {
            activate: None,
            owner: "owner",
            content: "content",
            pending: "pending",
        },
    )
    .unwrap();
    assert_eq!(error, None);
    p.frame();
    ready(&mut p);
    let frame_a = p.display_frame().unwrap();
    assert!(p.display_complete(&frame_a));

    let para = id(&p, "para");
    let word = id(&p, "word");
    let pr = p.rect_of(para).unwrap();
    let wr = p.rect_of(word).unwrap();
    let outer = (wr.0 + wr.2 * 0.5, pr.1 - 3.0);
    let inner = (wr.0 + wr.2 * 0.5, wr.1 + wr.3 * 0.5);
    assert_ne!(p.hit(inner.0, inner.1), Some(word));
    assert_ne!(p.hit(outer.0, outer.1), Some(word));

    // Commit B flips both paragraph and inline word to pointer-events="auto", not yet acknowledged.
    let flip = id(&p, "flip");
    assert!(p.host.dispatch_at(flip, Event::Press, 1.).is_none());
    assert!(p.after_commit().is_none());
    ready(&mut p);
    let frame_b = p.display_frame().unwrap();
    assert!(p.last_frame_succeeded);
    assert!(p.brush.region_blocks_action(para));
    assert_ne!(
        p.hit(inner.0, inner.1),
        Some(word),
        "unacknowledged B must not change A's inner hit"
    );
    assert_ne!(
        p.hit(outer.0, outer.1),
        Some(word),
        "unacknowledged B must not expose inline_outer hit before acknowledgement"
    );

    assert!(p.display_complete(&frame_b));
    assert_eq!(
        p.hit(outer.0, outer.1),
        Some(word),
        "acknowledged B takes outer inline slop hit"
    );
}

#[test]
fn retained_inline_slop_press_validates_captured_binding_and_auto_inside_none() {
    let _service = crate::content_region::test_service();
    crate::content_region::test_wait_idle();
    // Unacknowledged binding changes on a retained inline run must not dispatch
    // the new frame's arguments when tapped in exact bounds or outer slop.
    let source = r#"component App
  state label = "A"
  state picked = "none"
  action flip
    label = "B"
  action pick(what: string)
    picked = what
  view
    column width=300 height=220
      button testId="flip" height=24 press=flip
        text "flip"
      view id="owner" width=300 height=180 overflow="hidden"
        column id="content" width=300 height=180 padding=30
          text testId="para" width=240 font-size=20 line-height=1.2
            text "Word" testId="word" press=pick(label) -exact-hit-slop="8px 0px"
          text label testId="shownLabel"
        text "pending" id="pending" position="absolute"
      text picked testId="picked"
"#;
    let (mut p, error) = Presenter::boot_region_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (300., 220.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
        ContentRegionRegistration {
            activate: None,
            owner: "owner",
            content: "content",
            pending: "pending",
        },
    )
    .unwrap();
    assert_eq!(error, None);
    p.frame();
    ready(&mut p);
    let frame_a = p.display_frame().unwrap();
    assert!(p.display_complete(&frame_a));

    let picked_text = |p: &Presenter<()>| {
        p.host
            .kernel()
            .node(id(p, "picked"))
            .unwrap()
            .props
            .str(PropId::Text)
            .unwrap()
            .to_string()
    };
    let para = id(&p, "para");
    let word = id(&p, "word");
    let pr = p.rect_of(para).unwrap();
    let wr = p.rect_of(word).unwrap();
    let outer = (wr.0 + wr.2 * 0.5, pr.1 - 3.0);
    let inner = (wr.0 + wr.2 * 0.5, wr.1 + wr.3 * 0.5);

    // Tapping outer slop in acknowledged Frame A dispatches "A".
    p.pointer_down(outer.0, outer.1, 1.).unwrap();
    p.pointer_up(outer.0, outer.1, 2.).unwrap();
    assert_eq!(picked_text(&p), "A");

    // Flip label from "A" to "B" without acknowledging Frame B.
    let flip = id(&p, "flip");
    assert!(p.host.dispatch_at(flip, Event::Press, 3.).is_none());
    assert!(p.after_commit().is_none());
    ready(&mut p);
    let frame_b = p.display_frame().unwrap();
    assert!(p.last_frame_succeeded);

    // Tapping in outer slop or interior before acknowledgement must not dispatch "B".
    p.pointer_down(outer.0, outer.1, 10.).unwrap();
    p.pointer_up(outer.0, outer.1, 20.).unwrap();
    assert_eq!(
        picked_text(&p),
        "A",
        "unacknowledged inline binding must not execute B's argument via outer slop"
    );
    p.pointer_down(inner.0, inner.1, 30.).unwrap();
    p.pointer_up(inner.0, inner.1, 40.).unwrap();
    assert_eq!(
        picked_text(&p),
        "A",
        "unacknowledged inline binding must not execute B's argument via interior hit"
    );

    // Once Frame B is acknowledged, tapping outer slop dispatches "B".
    assert!(p.display_complete(&frame_b));
    p.pointer_down(outer.0, outer.1, 50.).unwrap();
    p.pointer_up(outer.0, outer.1, 60.).unwrap();
    assert_eq!(picked_text(&p), "B");
    drop(p);

    // A pointer-events="none" paragraph in Picture A still hits its
    // pointer-events="auto" inline child (interior and outer slop) even while commit B is pending.
    crate::content_region::test_wait_idle();
    let auto_in_none = r#"component App
  state count = 0
  state picked = "no"
  action bump
    count = count + 1
  action go
    picked = "yes"
  view
    column width=300 height=220
      button testId="bump" height=24 press=bump
        text `${count}`
      view id="owner" width=300 height=180 overflow="hidden"
        column id="content" width=300 height=180 padding=30
          text testId="para" width=240 font-size=20 line-height=1.2 pointer-events="none"
            text "Word" testId="word" press=go pointer-events="auto" -exact-hit-slop="8px 0px"
        text "pending" id="pending" position="absolute"
      text picked testId="picked"
"#;
    let (mut p2, error) = Presenter::boot_region_with_fixture_fonts(
        &crate::test_plan(auto_in_none),
        (),
        (300., 220.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
        ContentRegionRegistration {
            activate: None,
            owner: "owner",
            content: "content",
            pending: "pending",
        },
    )
    .unwrap();
    assert_eq!(error, None);
    p2.frame();
    ready(&mut p2);
    let a2 = p2.display_frame().unwrap();
    assert!(p2.display_complete(&a2));
    let para2 = id(&p2, "para");
    let word2 = id(&p2, "word");
    let pr2 = p2.rect_of(para2).unwrap();
    let wr2 = p2.rect_of(word2).unwrap();
    let inner2 = (wr2.0 + wr2.2 * 0.5, wr2.1 + wr2.3 * 0.5);
    let outer2 = (wr2.0 + wr2.2 * 0.5, pr2.1 - 3.0);
    assert_eq!(p2.hit(inner2.0, inner2.1), Some(word2));
    assert_eq!(p2.hit(outer2.0, outer2.1), Some(word2));

    // Unrelated commit B pending acknowledgement must not drop Picture A's auto inline child.
    let bump = id(&p2, "bump");
    assert!(p2.host.dispatch_at(bump, Event::Press, 1.).is_none());
    assert!(p2.after_commit().is_none());
    ready(&mut p2);
    let _b2 = p2.display_frame().unwrap();
    assert!(p2.brush.region_blocks_action(para2));
    assert_eq!(
        p2.hit(inner2.0, inner2.1),
        Some(word2),
        "auto inline child inside pointer-events:none paragraph must stay hit while B is pending"
    );
    assert_eq!(
        p2.hit(outer2.0, outer2.1),
        Some(word2),
        "auto inline child outer slop must stay hit while B is pending"
    );
    p2.pointer_down(outer2.0, outer2.1, 10.).unwrap();
    p2.pointer_up(outer2.0, outer2.1, 20.).unwrap();
    assert_eq!(
        p2.host
            .kernel()
            .node(id(&p2, "picked"))
            .unwrap()
            .props
            .str(PropId::Text),
        Some("yes"),
        "unchanged retained inline binding must dispatch even while unrelated B is pending"
    );
}

#[test]
fn retained_inline_link_follows_captured_destination_and_rejects_unacknowledged_change() {
    let _service = crate::content_region::test_service();
    crate::content_region::test_wait_idle();
    let source = r#"component App
  state url = "https://example.test/first"
  action flip
    url = "https://example.test/second"
  view
    column width=300 height=220
      button testId="flip" height=24 press=flip
        text "flip"
      view id="owner" width=300 height=180 overflow="hidden"
        column id="content" width=300 height=180 padding=30
          text testId="para" width=240 font-size=20 line-height=1.2
            text "Website" testId="site" href=url -exact-hit-slop="8px 0px"
        text "pending" id="pending" position="absolute"
"#;
    let (mut p, error) = Presenter::boot_region_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (300., 220.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
        ContentRegionRegistration {
            activate: None,
            owner: "owner",
            content: "content",
            pending: "pending",
        },
    )
    .unwrap();
    assert_eq!(error, None);
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let log = opened.clone();
    p.set_url_opener(move |u| {
        log.borrow_mut().push(u.to_owned());
        Ok(())
    });
    p.frame();
    ready(&mut p);
    let frame_a = p.display_frame().unwrap();
    assert!(p.display_complete(&frame_a));

    let para = id(&p, "para");
    let site = id(&p, "site");
    let pr = p.rect_of(para).unwrap();
    let sr = p.rect_of(site).unwrap();
    let center = (sr.0 + sr.2 * 0.5, sr.1 + sr.3 * 0.5);
    let outer = (sr.0 + sr.2 * 0.5, pr.1 - 3.0);

    assert_eq!(p.hit(center.0, center.1), Some(site));
    assert_eq!(p.press_at(center.0, center.1, 1.), Some(site));
    assert_eq!(&*opened.borrow(), &["https://example.test/first"]);

    // Pointer down + up in outer slop opens the captured link on release.
    p.pointer_down(outer.0, outer.1, 2.).unwrap();
    p.pointer_up(outer.0, outer.1, 3.).unwrap();
    assert_eq!(
        &*opened.borrow(),
        &["https://example.test/first", "https://example.test/first"]
    );

    // Mutate href without acknowledging Frame B: neither old nor new destination may open.
    let flip = id(&p, "flip");
    assert!(p.host.dispatch_at(flip, Event::Press, 4.).is_none());
    assert!(p.after_commit().is_none());
    ready(&mut p);
    let frame_b = p.display_frame().unwrap();
    assert!(p.last_frame_succeeded);
    assert_eq!(p.press_at(center.0, center.1, 10.), None);
    p.pointer_down(outer.0, outer.1, 20.).unwrap();
    p.pointer_up(outer.0, outer.1, 30.).unwrap();
    assert_eq!(
        opened.borrow().len(),
        2,
        "unacknowledged href mutation must not follow stale or new URL"
    );

    // Acknowledge Frame B: pressing now opens the new destination.
    assert!(p.display_complete(&frame_b));
    assert_eq!(p.press_at(center.0, center.1, 40.), Some(site));
    assert_eq!(
        opened.borrow().last().map(String::as_str),
        Some("https://example.test/second")
    );
}

#[test]
fn retained_route_link_blurs_before_navigate_preserving_destination_autofocus() {
    let _service = crate::content_region::test_service();
    let source = r#"routes nav
  home "/"
  detail "/detail"
  notfound

component App
  derive current = top(nav)
  state detailBlurs = 0
  state shellBlurs = 0
  action follow(url: string)
    nav = go(nav, url)
  action onDetailBlur
    detailBlurs = detailBlurs + 1
  action onShellBlur
    shellBlurs = shellBlurs + 1
  view
    main navigationKey=`${current.id}` navigationBack="back" navigate=follow width="100%" height="100%" testId="root"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=`${e.id}` position="absolute" inset=0 padding=16 gap=12
            input testId="shellInput" value="hi" width=200 height=32 blur=onShellBlur
            view id="owner" width=240 height=120 overflow="hidden"
              column id="content" width=240 height=120 padding=20
                text testId="para" width=200 font-size=20 line-height=1.2
                  text "Detail" testId="detailLink" href="/detail" -exact-hit-slop="8px 0px"
              text "pending" id="pending" position="absolute"
        else
          column navigationKey=`${e.id}` testId="routeDetail" position="absolute" inset=0 padding=16 blur=onDetailBlur
            input testId="detailInput" value="" autofocus=true width=200 height=32 blur=onDetailBlur
"#;
    for (attached_display, focus_shell_first) in
        [(false, false), (false, true), (true, false), (true, true)]
    {
        crate::content_region::test_wait_idle();
        let (mut p, error) = Presenter::boot_region_with_fixture_fonts(
            &crate::test_plan(source),
            (),
            (300., 240.),
            1.,
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
            PainterChoice::Cpu,
            ContentRegionRegistration {
                activate: None,
                owner: "owner",
                content: "content",
                pending: "pending",
            },
        )
        .unwrap();
        assert_eq!(error, None);
        p.frame();
        ready(&mut p);
        if attached_display {
            let frame_a = p.display_frame().unwrap();
            assert!(p.display_complete(&frame_a));
        } else {
            p.frame();
        }

        let link = id(&p, "detailLink");
        assert!(p.brush.region_blocks_action(link));
        if focus_shell_first {
            let shell = id(&p, "shellInput");
            assert_eq!(p.set_focus(Some(shell), 1.), None);
            assert_eq!(p.focus, Some(shell));
        } else {
            assert_eq!(p.focus, None);
        }

        let lr = p.rect_of(link).unwrap();
        let pt = (lr.0 + lr.2 * 0.5, lr.1 + lr.3 * 0.5);
        p.pointer_down(pt.0, pt.1, 10.).unwrap();
        p.pointer_up(pt.0, pt.1, 20.).unwrap();

        let expected = id(&p, "detailInput");
        assert_eq!(
            p.focus,
            Some(expected),
            "destination autofocus input must stay focused (attached={attached_display}, shell={focus_shell_first})"
        );
        assert_eq!(
            p.host.runner().slot("detailBlurs"),
            Some(&exact_plan::Value::Number(0.0)),
            "destination focus target must not receive blur after navigate (attached={attached_display}, shell={focus_shell_first})"
        );
        if focus_shell_first {
            assert_eq!(
                p.host.runner().slot("shellBlurs"),
                Some(&exact_plan::Value::Number(1.0)),
                "previously focused shell input must blur once before navigate"
            );
        }
    }
}

#[test]
fn retained_inline_slop_removal_disabled_child_and_enclosing_link() {
    let _service = crate::content_region::test_service();
    crate::content_region::test_wait_idle();
    let source = r#"component App
  state showFirst = true
  state encUrl = "https://example.test/enclosing"
  state picked = "none"
  action removeFirst
    showFirst = false
  action mutateEnc
    encUrl = "https://example.test/enclosing-v2"
  action pick(w: string)
    picked = w
  view
    column width=360 height=380
      row height=24
        button testId="rmBtn" height=24 press=removeFirst
          text "rm"
        button testId="mutBtn" height=24 press=mutateEnc
          text "mut"
      view id="owner" width=360 height=320 overflow="hidden"
        column id="content" width=360 height=320 padding=20 gap=18
          text testId="rmPara" width=300 font-size=20 line-height=1.6
            text "Next" testId="next" press=pick("next") -exact-hit-slop="80px"
            text " "
            if showFirst
              text "First" testId="first" press=pick("first") -exact-hit-slop="8px"
          text testId="disPara" width=300 font-size=20 line-height=1.6
            text testId="disLink" href="https://example.test/disabled-child"
              text "Blocked" testId="blockedChild" disabled=true -exact-hit-slop="12px"
          text testId="heldPara" width=300 font-size=20 line-height=1.6 href="https://example.test/held"
            text "Held" testId="heldRun" disabled=true -exact-hit-slop="12px"
          text testId="encPara" width=300 font-size=20 line-height=1.6
            text testId="encLink" href=encUrl
              text "Child" testId="encChild" press=pick("child") -exact-hit-slop="8px"
          text testId="selfPara" width=300 font-size=20 line-height=1.6
            text "Self" testId="selfBoth" href="https://example.test/self" press=pick("self") -exact-hit-slop="8px"
          text testId="outerBothPara" width=300 font-size=20 line-height=1.6
            text testId="outerBoth" href="https://example.test/outer-both" press=pick("outer")
              text "Inner" testId="innerChild" press=pick("inner") -exact-hit-slop="8px"
        text "pending" id="pending" position="absolute"
      text picked testId="picked"
"#;
    let (mut p, error) = Presenter::boot_region_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (360., 380.),
        1.,
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
        PainterChoice::Cpu,
        ContentRegionRegistration {
            activate: None,
            owner: "owner",
            content: "content",
            pending: "pending",
        },
    )
    .unwrap();
    assert_eq!(error, None);
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let log = opened.clone();
    p.set_url_opener(move |u| {
        log.borrow_mut().push(u.to_owned());
        Ok(())
    });
    p.frame();
    ready(&mut p);
    let frame_a = p.display_frame().unwrap();
    assert!(p.display_complete(&frame_a));

    let picked_text = |p: &Presenter<()>| {
        p.host
            .kernel()
            .node(id(p, "picked"))
            .unwrap()
            .props
            .str(PropId::Text)
            .unwrap()
            .to_owned()
    };

    // Disabled child's slop inside inline href must not open the link.
    let blocked = id(&p, "blockedChild");
    let br = p.rect_of(blocked).unwrap();
    let (bx, by) = (br.0 + br.2 * 0.5, br.1 + br.3 + 6.0);
    p.pointer_down(bx, by, 1.).unwrap();
    p.pointer_up(bx, by, 2.).unwrap();
    assert!(
        opened.borrow().is_empty(),
        "disabled child's slop must not open retained enclosing link: {:?}",
        opened.borrow()
    );
    assert_eq!(p.press_at(bx, by, 3.), None);
    assert!(opened.borrow().is_empty());

    // Nor the paragraph's own link, from the disabled run's glyphs or its slop.
    let held = id(&p, "heldRun");
    let hr = p.rect_of(held).unwrap();
    for (hx, hy) in [
        (hr.0 + hr.2 * 0.5, hr.1 + hr.3 * 0.5),
        (hr.0 + hr.2 * 0.5, hr.1 + hr.3 + 6.0),
    ] {
        assert_eq!(p.hit(hx, hy), Some(held));
        p.pointer_down(hx, hy, 3.).unwrap();
        p.pointer_up(hx, hy, 3.).unwrap();
        assert!(opened.borrow().is_empty(), "{:?}", opened.borrow());
    }

    // Child press + slop inside enclosing inline href runs child press AND opens URL.
    let enc_child = id(&p, "encChild");
    let er = p.rect_of(enc_child).unwrap();
    let (ex, ey) = (er.0 + er.2 * 0.5, er.1 + er.3 + 4.0);
    p.pointer_down(ex, ey, 4.).unwrap();
    p.pointer_up(ex, ey, 5.).unwrap();
    assert_eq!(picked_text(&p), "child");
    assert_eq!(
        &*opened.borrow(),
        &["https://example.test/enclosing"],
        "retained child press inside enclosing href must also follow the enclosing link"
    );

    // Link's own press overrides its own href (selfBoth), and enclosing link with own press
    // does not follow its href when inner child runs press (outerBoth).
    let self_both = id(&p, "selfBoth");
    let sr = p.rect_of(self_both).unwrap();
    p.pointer_down(sr.0 + sr.2 * 0.5, sr.1 + sr.3 + 4.0, 6.)
        .unwrap();
    p.pointer_up(sr.0 + sr.2 * 0.5, sr.1 + sr.3 + 4.0, 7.)
        .unwrap();
    assert_eq!(picked_text(&p), "self");
    assert_eq!(opened.borrow().len(), 1);

    let inner_child = id(&p, "innerChild");
    let ir = p.rect_of(inner_child).unwrap();
    p.pointer_down(ir.0 + ir.2 * 0.5, ir.1 + ir.3 + 4.0, 8.)
        .unwrap();
    p.pointer_up(ir.0 + ir.2 * 0.5, ir.1 + ir.3 + 4.0, 9.)
        .unwrap();
    assert_eq!(picked_text(&p), "inner");
    assert_eq!(opened.borrow().len(), 1);

    // Capture displayed First coordinates before removing First without acknowledging Frame B.
    let first = id(&p, "first");
    let fr = p.rect_of(first).unwrap();
    let (fx, fy) = (fr.0 + fr.2 * 0.5, fr.1 + fr.3 * 0.5);
    let f_slop = (fr.0 + fr.2 * 0.5, fr.1 + fr.3 + 3.0);

    let rm_btn = id(&p, "rmBtn");
    assert!(p.host.dispatch_at(rm_btn, Event::Press, 10.).is_none());
    assert!(p.after_commit().is_none());
    let mut_btn = id(&p, "mutBtn");
    assert!(p.host.dispatch_at(mut_btn, Event::Press, 11.).is_none());
    assert!(p.after_commit().is_none());

    // First, after Next, is in front of Next's 80px slop at its glyphs and in
    // its own slop: tapping it as displayed, removed, must not activate Next.
    assert_eq!(
        p.hit(fx, fy),
        None,
        "exact hit on displayed removed First must cancel rather than retarget to Next"
    );
    p.pointer_down(fx, fy, 12.).unwrap();
    p.pointer_up(fx, fy, 13.).unwrap();
    assert_eq!(
        picked_text(&p),
        "inner",
        "tapping displayed removed First must not run Next"
    );
    assert_eq!(
        p.hit(f_slop.0, f_slop.1),
        None,
        "a hit in displayed removed First's slop must cancel rather than retarget to Next"
    );
    p.pointer_down(f_slop.0, f_slop.1, 14.).unwrap();
    p.pointer_up(f_slop.0, f_slop.1, 15.).unwrap();
    assert_eq!(picked_text(&p), "inner");

    // Unacknowledged enclosing href mutation cancels retained child+enclosing link dispatch.
    p.pointer_down(ex, ey, 16.).unwrap();
    p.pointer_up(ex, ey, 17.).unwrap();
    assert_eq!(picked_text(&p), "inner");
    assert_eq!(opened.borrow().len(), 1);

    // Also confirm while unacknowledged Frame B is queued for display: displayed First stays cancelled.
    ready(&mut p);
    let _frame_b = p.display_frame().unwrap();
    assert_eq!(p.hit(fx, fy), None);
    p.pointer_down(fx, fy, 18.).unwrap();
    p.pointer_up(fx, fy, 19.).unwrap();
    assert_eq!(picked_text(&p), "inner");
}

#[test]
fn a_retained_mouse_release_on_a_front_sibling_presses_neither_box() {
    let _service = crate::content_region::test_service();
    crate::content_region::test_wait_idle();
    let source = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    column width=300 height=240
      view id="owner" width=300 height=200 overflow="hidden"
        column id="content" width=300 height=200
          box testId="back" position="absolute" left=20 top=20 width=120 height=60 press=pick("back")
          box testId="front" position="absolute" left=120 top=20 width=100 height=60 press=pick("front")
        text "pending" id="pending" position="absolute"
      text picked testId="picked"
"#;
    let mut p = super::region_from(source);
    p.frame();
    ready(&mut p);
    let frame = p.display_frame().unwrap();
    assert!(p.display_complete(&frame));
    let (back, front) = (id(&p, "back"), id(&p, "front"));
    assert!(p.brush.region_blocks_action(back));
    let (br, fr) = (p.rect_of(back).unwrap(), p.rect_of(front).unwrap());
    let y = br.1 + br.3 * 0.5;
    let (down, up) = ((fr.0 - 1.0, y), (fr.0 + 1.0, y));
    assert_eq!(
        (p.hit(down.0, down.1), p.hit(up.0, up.1)),
        (Some(back), Some(front))
    );
    // A click goes to what its down and up share, as on the web: neither box.
    p.pointer_down(down.0, down.1, 10.).unwrap();
    p.pointer_up(up.0, up.1, 20.).unwrap();
    let picked = p.host.runner().slot("picked").cloned();
    assert_eq!(picked, Some(Value::str("none")));
    // A finger lifted still inside the box it went down on presses that box.
    p.set_pointer_kind(crate::presenter::PointerKind::Touch);
    p.pointer_down(down.0, down.1, 100.).unwrap();
    p.pointer_up(up.0, up.1, 110.).unwrap();
    let picked = p.host.runner().slot("picked").cloned();
    assert_eq!(picked, Some(Value::str("back")));
}

#[test]
fn a_retained_child_press_follows_its_enclosing_link_only_while_it_stays_enabled() {
    let _service = crate::content_region::test_service();
    crate::content_region::test_wait_idle();
    const URL: &str = "https://example.test/enclosing";
    let mut actual = Vec::new();
    let mut expected = Vec::new();
    // What the child's press and the field's blur do, and what is opened.
    for (press, blur, opened) in [
        ("picked = w", "off = true", &[][..]),
        (
            "picked = w\n    shown = false\n    off = true",
            "left = true",
            &[][..],
        ),
        ("picked = w\n    shown = false", "left = true", &[URL][..]),
    ] {
        let source = format!(
            r#"component App
  state off = false
  state shown = true
  state left = false
  state picked = "none"
  action pick(w: string)
    {press}
  action leave
    {blur}
  view
    column width=360 height=300
      input testId="field" value="hi" width=200 height=32 blur=leave
      view id="owner" width=360 height=200 overflow="hidden"
        column id="content" width=360 height=200 padding=20
          text width=300 font-size=20 line-height=1.6
            text testId="link" href="{URL}" disabled=off
              if shown
                text "Child" testId="child" press=pick("child")
        text "pending" id="pending" position="absolute"
"#
        );
        let mut p = super::region_from(&source);
        let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let sink = log.clone();
        p.set_url_opener(move |u| {
            sink.borrow_mut().push(u.to_owned());
            Ok(())
        });
        p.frame();
        ready(&mut p);
        let frame = p.display_frame().unwrap();
        assert!(p.display_complete(&frame));
        let child = id(&p, "child");
        assert!(p.brush.region_blocks_action(child));
        let field = id(&p, "field");
        assert_eq!(p.set_focus(Some(field), 1.), None);
        let r = p.rect_of(child).unwrap();
        let at = (r.0 + r.2 * 0.5, r.1 + r.3 * 0.5);
        p.pointer_down(at.0, at.1, 10.).unwrap();
        p.pointer_up(at.0, at.1, 20.).unwrap();
        let label = format!("press={press:?} blur={blur:?}");
        let picked = p.host.runner().slot("picked").cloned();
        actual.push((label.clone(), picked, log.borrow().clone()));
        let opened: Vec<String> = opened.iter().map(|u| u.to_string()).collect();
        expected.push((label, Some(Value::str("child")), opened));
    }
    assert_eq!(actual, expected);
}
