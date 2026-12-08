use super::*;

#[test]
fn reader_under_marks_a_touch_a_second_finger_may_pair_on_a_transform() {
    // The claims are the drag's own; what a pair does is exact2's to decide (`note_pair`).
    for (touch_action, claims) in [
        ("pan-y", PanSet::X),
        ("pan-x pan-y", PanSet::NONE),
        ("pan-right pan-y", PanSet::LEFT),
        ("none", PanSet::ALL),
    ] {
        let src = format!(
            r#"component App
  state n = 0
  action geom(w: number, h: number, pw: number, ph: number)
    n = n
  action release(x: number, y: number, s: number, vx: number, vy: number, vs: number)
    n = n
  view
    scroll width=400 height=400
      box width=400 height=240 overflow="hidden" box-sizing="border-box"
        box id="card" width="100%" height="100%" box-sizing="border-box" translate="0px 0px" scale=1
          box transformDragFor="card" transformgeometry=geom transformrelease=release touch-action="{touch_action}" width=400 height=240
      box height=600
"#
        );
        let mut p = boot(&src);
        let w = p.reader_under(400., 240., 2.);
        assert_eq!(
            w[0],
            UNDER_PINCHES | i32::from(claims.bits()),
            "touch-action={touch_action}"
        );
        // Nothing follows the one scroller's words.
        assert_eq!(w.len(), 3 + 11, "touch-action={touch_action}");
    }

    let mut swipe = boot(
        r#"component App
  state n = 0
  action archive
    n = n + 1
  view
    scroll width=400 height=400
      box swipe=archive swipe-follow="left" width=400 height=120
      box height=600
"#,
    );
    let w = swipe.reader_under(200., 60., 1.);
    assert_eq!(w[0] & UNDER_PINCHES, 0);
}

#[test]
fn swipe_candidate_yields_horizontal_claim_inside_gesture_edge() {
    // Sub-case A: directional touch-action ("pan-left pan-y") keeps only RIGHT (finger left)
    // and leaves LEFT (finger right) free; Candidate::Swipe holds RIGHT hard outside the edge
    // and drops its exclusive claim inside the edge, leaving CSS touch_kept yieldable.
    let mut directional = boot(
        r#"component App
  state count = 0
  action archive
    count = count + 1
  view
    column width=400 height=400
      box testId="row" swipe=archive swipe-follow="left" touch-action="pan-left pan-y" width=400 height=80
"#,
    );
    assert!(directional
        .set_window(Window {
            size: (400., 400.),
            gestures: [0., 12., 0., 12.],
            ..Window::default()
        })
        .is_none());
    settle(&mut directional);
    let center = directional.scrollers_at(200., 40.);
    assert_eq!(center.claims, PanSet::RIGHT);
    assert_eq!(center.hard_claims, PanSet::RIGHT);
    assert_eq!(
        directional.reader_under(400., 80., 2.)[0],
        i32::from(PanSet::RIGHT.bits())
    );
    // Exact boundary check: at < gestures[3] (12) or at >= size.0 - gestures[1] (388) yields.
    for claimed_x in [12., 387.9] {
        let inside = directional.scrollers_at(claimed_x, 40.);
        assert_eq!(inside.claims, PanSet::RIGHT, "claimed x={claimed_x}");
        assert_eq!(inside.hard_claims, PanSet::RIGHT, "claimed x={claimed_x}");
    }
    for edge_x in [5., 11.9, 388., 392.] {
        let edge = directional.scrollers_at(edge_x, 40.);
        assert_eq!(edge.claims, PanSet::RIGHT, "directional edge x={edge_x}");
        assert_eq!(
            edge.hard_claims,
            PanSet::NONE,
            "directional edge x={edge_x}"
        );
        assert_eq!(
            directional.reader_under(edge_x * 2., 80., 2.)[0],
            i32::from(PanSet::RIGHT.bits())
                | (i32::from(PanSet::RIGHT.bits()) << UNDER_YIELD_SHIFT),
            "directional wire flags at scale=2 x={edge_x}"
        );
    }

    // Sub-case B: touch-action="pan-y" keeps both X directions as soft CSS touch_kept claims,
    // while Candidate::Swipe yields its exclusive (hard) claim inside the system gesture edges.
    let mut pan_y = boot(
        r#"component App
  state count = 0
  action archive
    count = count + 1
  view
    column width=400 height=400
      box testId="row" swipe=archive swipe-follow="left" touch-action="pan-y" width=400 height=80
"#,
    );
    assert!(pan_y
        .set_window(Window {
            size: (400., 400.),
            gestures: [0., 12., 0., 12.],
            ..Window::default()
        })
        .is_none());
    settle(&mut pan_y);
    let center = pan_y.scrollers_at(200., 40.);
    assert_eq!(center.claims, PanSet::X);
    assert_eq!(center.hard_claims, PanSet::X);
    assert_eq!(
        pan_y.reader_under(400., 80., 2.)[0],
        i32::from(PanSet::X.bits())
    );
    for edge_x in [5., 11.9, 388., 392.] {
        let edge = pan_y.scrollers_at(edge_x, 40.);
        assert_eq!(edge.claims, PanSet::X, "pan-y edge x={edge_x}");
        assert_eq!(edge.hard_claims, PanSet::NONE, "pan-y edge x={edge_x}");
        assert_eq!(
            pan_y.reader_under(edge_x * 2., 80., 2.)[0],
            i32::from(PanSet::X.bits()) | (i32::from(PanSet::X.bits()) << UNDER_YIELD_SHIFT),
            "pan-y wire flags at scale=2 x={edge_x}"
        );
    }
}

#[test]
fn ancestor_pan_cannot_claim_past_the_scroll_boundary() {
    let source = r#"component App
  state seen = 0
  action drag(x: number, y: number)
    seen = seen + 1
  view
    column pan=drag touch-action="pan-left pan-up" width=400 height=400
      scroll width=400 height=300
        box width=400 height=600
"#;
    for (overflow, claims) in [
        ("", PanSet::NONE),
        (" overflow-x=\"hidden\"", PanSet::RIGHT),
    ] {
        let mut p =
            boot(&source.replace("scroll width=400", &format!("scroll{overflow} width=400")));
        let under = p.scrollers_at(100., 100.);
        assert!(under.chain.iter().any(|s| s.axes.1 && !s.axes.0));
        assert_eq!(under.claims, claims);
    }
}
