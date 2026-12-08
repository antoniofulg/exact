//! `-exact-hit-slop` on inline runs where the paragraph has an action of its
//! own or sits inside one: what a press on a run or in its slop activates,
//! and which link a press follows when its target was chosen before the
//! release.
use super::hit_slop::{boot_src, click, count, id, inline_band};
use exact_painted::{presenter::PointerKind, Presenter};
use std::cell::RefCell;
use std::rc::Rc;

fn opened_urls(p: &mut Presenter<()>) -> Rc<RefCell<Vec<String>>> {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let log = opened.clone();
    p.set_url_opener(move |url| {
        log.borrow_mut().push(url.to_owned());
        Ok(())
    });
    opened
}

#[test]
fn a_disabled_run_keeps_its_paragraphs_link_and_press_from_its_slop_and_glyphs() {
    let src = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    column padding=24 gap=24 width=340 font-family="FixtureSans"
      text testId="linked" width=300 font-size=20 line-height=2 href="https://example.test/para"
        text "Blocked" testId="blocked" disabled=true -exact-hit-slop="16px"
        text " "
        text "Open" testId="open" -exact-hit-slop="16px"
      text testId="pressed" width=300 font-size=20 line-height=2 press=pick("para")
        text "Blocked" testId="pressBlocked" disabled=true -exact-hit-slop="16px"
      text picked testId="picked"
"#;
    let mut p = boot_src(src, (380., 300.));
    let opened = opened_urls(&mut p);
    let linked = id(&p, "linked");
    let linked_rect = p.rect_of(linked).unwrap();

    // The slop of an enabled plain run reaches its paragraph's link, past the paragraph's box.
    let open = id(&p, "open");
    let (ox0, _, ox1, oy1) = inline_band(&mut p, open);
    let below_open = ((ox0 + ox1) * 0.5, oy1 + 12.0);
    assert!(below_open.1 > linked_rect.1 + linked_rect.3);
    assert_eq!(p.hit(below_open.0, below_open.1), Some(linked));
    click(&mut p, below_open.0, below_open.1);
    assert_eq!(&*opened.borrow(), &["https://example.test/para"]);

    // A disabled run keeps the hit at its glyphs, inside the paragraph's box and past it, so
    // the link around it stays disabled.
    let blocked = id(&p, "blocked");
    let (bx0, by0, bx1, by1) = inline_band(&mut p, blocked);
    let bx = (bx0 + bx1) * 0.5;
    for y in [(by0 + by1) * 0.5, by1 + 6.0, by1 + 12.0] {
        assert_eq!(p.hit(bx, y), Some(blocked), "at y={y}");
        click(&mut p, bx, y);
        assert_eq!(opened.borrow().len(), 1, "at y={y}: {:?}", opened.borrow());
    }

    // So does a press: a disabled node on the way presses nothing.
    let press_blocked = id(&p, "pressBlocked");
    let (px0, py0, px1, py1) = inline_band(&mut p, press_blocked);
    let px = (px0 + px1) * 0.5;
    for y in [(py0 + py1) * 0.5, py1 + 12.0] {
        assert_eq!(p.hit(px, y), Some(press_blocked), "at y={y}");
        click(&mut p, px, y);
        assert_eq!(count(&p, "picked"), "none", "at y={y}");
    }
}

#[test]
fn a_siblings_slop_beats_a_plain_glyph_whose_press_reaches_an_enclosing_card() {
    let src = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    column padding=24 gap=24 width=340 font-family="FixtureSans"
      box testId="card" press=pick("card") padding=8
        text testId="cardPara" width=280 font-size=20 line-height=2
          text "Back" testId="back" press=pick("back") -exact-hit-slop="0px 80px 0px 0px"
          text " "
          text "Plain" testId="plain"
      link testId="linkCard" href="https://example.test/card" display="block" padding=8
        text testId="linkPara" width=280 font-size=20 line-height=2
          text "Back" testId="linkBack" press=pick("linkBack") -exact-hit-slop="0px 80px 0px 0px"
          text " "
          text "Plain" testId="linkPlain"
      text picked testId="picked"
"#;
    let mut p = boot_src(src, (380., 300.));
    let opened = opened_urls(&mut p);

    let (back, plain) = (id(&p, "back"), id(&p, "plain"));
    let (_, _, back_x1, _) = inline_band(&mut p, back);
    let (x0, y0, x1, y1) = inline_band(&mut p, plain);
    let (x, y) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    assert!(x - back_x1 < 80.0, "the tap lies in Back's slop");
    // Back's slop lies over Plain's glyphs, as its slop box does on the web.
    assert_eq!(p.hit(x, y), Some(back));
    click(&mut p, x, y);
    assert_eq!(count(&p, "picked"), "back");

    let (back, plain) = (id(&p, "linkBack"), id(&p, "linkPlain"));
    let (_, _, back_x1, _) = inline_band(&mut p, back);
    let (x0, y0, x1, y1) = inline_band(&mut p, plain);
    let (x, y) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    assert!(x - back_x1 < 80.0, "the tap lies in linkBack's slop");
    assert_eq!(p.hit(x, y), Some(back));
    click(&mut p, x, y);
    assert_eq!(count(&p, "picked"), "linkBack");
    // Back's press does not cancel the link around it, as in a browser.
    assert_eq!(&*opened.borrow(), &["https://example.test/card"]);
}

#[test]
fn a_press_released_on_a_sibling_link_follows_only_a_link_its_target_shares() {
    let src = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    column padding=24 gap=24 width=340 font-family="FixtureSans"
      text testId="para" width=300 font-size=20 line-height=2 press=pick("para") -exact-press-opacity=0.5
        text "Btn" testId="btn" press=pick("btn")
        text " "
        text "Docs" testId="docs" href="https://example.test/docs" -exact-hit-slop="12px"
        text " "
        text "Text" testId="text"
      text picked testId="picked"
"#;
    let center = |p: &mut Presenter<()>, name: &str| {
        let run = id(p, name);
        let (x0, y0, x1, y1) = inline_band(p, run);
        ((x0 + x1) * 0.5, (y0 + y1) * 0.5)
    };
    let below_docs = |p: &mut Presenter<()>| {
        let docs = id(p, "docs");
        let (x0, _, x1, y1) = inline_band(p, docs);
        ((x0 + x1) * 0.5, y1 + 5.0)
    };
    // A mouse click's target is the node its down and up share: the paragraph, whose press
    // it runs, whether the up lands on Docs' glyphs or in its slop.
    for slop in [false, true] {
        let mut p = boot_src(src, (380., 300.));
        let opened = opened_urls(&mut p);
        let down = center(&mut p, "btn");
        let up = if slop {
            below_docs(&mut p)
        } else {
            center(&mut p, "docs")
        };
        assert_eq!(p.hit(up.0, up.1), Some(id(&p, "docs")));
        p.pointer_down(down.0, down.1, 0.).unwrap();
        p.pointer_up(up.0, up.1, 16.).unwrap();
        assert_eq!(count(&p, "picked"), "para", "slop={slop}");
        assert!(
            opened.borrow().is_empty(),
            "slop={slop}: {:?}",
            opened.borrow()
        );
        // Down and up on Docs follow it.
        click(&mut p, up.0, up.1);
        assert_eq!(&*opened.borrow(), &["https://example.test/docs"]);
    }
    // A finger's press belongs to what it touched first: lifting in Docs' slop, still inside
    // the paragraph's pressed feedback, presses the paragraph.
    let mut p = boot_src(src, (380., 300.));
    let opened = opened_urls(&mut p);
    p.set_pointer_kind(PointerKind::Touch);
    let down = center(&mut p, "text");
    let up = below_docs(&mut p);
    assert_eq!(p.hit(down.0, down.1), Some(id(&p, "para")));
    p.pointer_down(down.0, down.1, 0.).unwrap();
    p.pointer_up(up.0, up.1, 16.).unwrap();
    assert!(opened.borrow().is_empty(), "{:?}", opened.borrow());
    assert_eq!(count(&p, "picked"), "para");
}

#[test]
fn a_later_disabled_run_is_in_front_of_an_earlier_runs_slop() {
    let src = r#"component App
  state picked = "none"
  action pick(w: string)
    picked = w
  view
    column padding=24 width=340 font-family="FixtureSans"
      text testId="para" width=300 font-size=20 line-height=2
        text "Back" testId="back" press=pick("back") -exact-hit-slop="0px 120px 0px 0px"
        text " "
        text "Blocked" testId="blocked" disabled=true -exact-hit-slop="4px"
      text picked testId="picked"
"#;
    let mut p = boot_src(src, (380., 200.));
    let (back, blocked) = (id(&p, "back"), id(&p, "blocked"));
    let (_, _, back_x1, _) = inline_band(&mut p, back);
    let (x0, y0, x1, y1) = inline_band(&mut p, blocked);
    let (x, y) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    assert!(x < back_x1 + 120.0, "the tap lies in Back's slop");
    assert_eq!(p.hit(x, y), Some(blocked));
    click(&mut p, x, y);
    assert_eq!(count(&p, "picked"), "none");
    // Back's slop still takes the plain space before Blocked.
    let space = (back_x1 + 2.0, y);
    assert_eq!(p.hit(space.0, space.1), Some(back));
    click(&mut p, space.0, space.1);
    assert_eq!(count(&p, "picked"), "back");
}

#[test]
fn a_touch_lifted_inside_what_it_touched_presses_it_whatever_is_in_front() {
    let src = r#"component App
  state picked = "none"
  state cardTaps = 0
  action pick(w: string)
    picked = w
  action onCard
    cardTaps = cardTaps + 1
  view
    column padding=40 gap=40 width=340 font-family="FixtureSans"
      text testId="lines" width=100 font-size=20 line-height=2
        text "Upper" testId="upper" press=pick("upper") -exact-hit-slop="16px 0px"
        text " "
        text "Lower" testId="lower" press=pick("lower") -exact-hit-slop="16px 0px"
      box testId="card" padding=4 width=200 press=onCard{look}
        text width=192 font-size=20 line-height=1.2
          text "Word" testId="word" -exact-hit-slop="12px 0px"
      text picked testId="picked"
      text `${cardTaps}` testId="cardTaps"
"#;
    for look in ["", " -exact-press-opacity=0.5"] {
        let mut p = boot_src(&src.replace("{look}", look), (380., 400.));
        p.set_pointer_kind(PointerKind::Touch);
        // Between the lines the later word's slop is in front; a finger that
        // went down on Upper and drifts 2px into it still presses Upper.
        let (upper, lower) = (id(&p, "upper"), id(&p, "lower"));
        let (ux0, _, ux1, uy1) = inline_band(&mut p, upper);
        let (_, ly0, _, _) = inline_band(&mut p, lower);
        let ux = (ux0 + ux1) * 0.5;
        assert!(ly0 > uy1, "Lower wraps below Upper");
        assert_eq!(p.hit(ux, uy1 - 1.0), Some(upper));
        assert_eq!(p.hit(ux, uy1 + 1.0), Some(lower));
        p.pointer_down(ux, uy1 - 1.0, 0.).unwrap();
        p.pointer_move(ux, uy1 + 1.0, 8.).unwrap();
        p.pointer_up(ux, uy1 + 1.0, 16.).unwrap();
        assert_eq!(count(&p, "picked"), "upper", "look={look:?}");

        // A finger down on the card's padding, lifted 2px out of the card
        // into its word's slop, presses the card.
        let card = id(&p, "card");
        let cr = p.rect_of(card).unwrap();
        let word = id(&p, "word");
        let (wx0, _, _, _) = inline_band(&mut p, word);
        let (down, up) = ((wx0 - 1.0, cr.1 + 1.0), (wx0 + 1.0, cr.1 - 1.0));
        assert_eq!(p.hit(down.0, down.1), Some(card));
        p.pointer_down(down.0, down.1, 100.).unwrap();
        p.pointer_move(up.0, up.1, 108.).unwrap();
        p.pointer_up(up.0, up.1, 116.).unwrap();
        assert_eq!(count(&p, "cardTaps"), "1", "look={look:?}");
    }
}

#[test]
fn a_touch_lifted_on_a_link_run_follows_only_a_link_around_what_it_touched() {
    let src = r#"component App
  state cardTaps = 0
  action onCard
    cardTaps = cardTaps + 1
  view
    column padding=40 gap=40 width=340 font-family="FixtureSans"
      box testId="card" padding=4 width=300 press=onCard{look}
        text testId="para" width=292 font-size=20 line-height=2
          text "Read the "
          text "guide" testId="guide" href="https://example.test/guide" -exact-hit-slop="12px 0px"
      text `${cardTaps}` testId="cardTaps"
"#;
    for look in ["", " -exact-press-opacity=0.5"] {
        let mut p = boot_src(&src.replace("{look}", look), (380., 300.));
        p.set_pointer_kind(PointerKind::Touch);
        let opened = opened_urls(&mut p);
        let (para, guide) = (id(&p, "para"), id(&p, "guide"));
        let (gx0, gy0, _, gy1) = inline_band(&mut p, guide);
        // A finger down on the plain space before the link drifts 2px onto
        // its glyphs, or into its slop below them.
        for (n, y) in [(gy0 + gy1) * 0.5, gy1 + 6.0].into_iter().enumerate() {
            let (down, up) = ((gx0 - 1.0, y), (gx0 + 1.0, y));
            assert_eq!(
                p.hit(down.0, down.1),
                Some(para),
                "look={look:?}, at {down:?}"
            );
            assert_eq!(p.hit(up.0, up.1), Some(guide), "look={look:?}, at {up:?}");
            let t = n as f64 * 100.0;
            p.pointer_down(down.0, down.1, t).unwrap();
            p.pointer_move(up.0, up.1, t + 8.).unwrap();
            p.pointer_up(up.0, up.1, t + 16.).unwrap();
            assert!(
                opened.borrow().is_empty(),
                "look={look:?}: {:?}",
                opened.borrow()
            );
            assert_eq!(count(&p, "cardTaps"), (n + 1).to_string(), "look={look:?}");
        }
    }
}
