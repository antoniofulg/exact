//! Painted caret extent (including textarea padding) and shape-clip (`clip-path`
//! / rounded overflow) regressions for keyboard-inset reveals (#3514).
use super::*;

fn red_caret_pixels(pixels: &tiny_skia::Pixmap) -> (u32, Option<(u32, u32)>) {
    let mut count = 0_u32;
    let mut range: Option<(u32, u32)> = None;
    for y in 0..pixels.height() {
        for x in 0..pixels.width() {
            let p = pixels.pixel(x, y).unwrap();
            if p.red().saturating_sub(p.green()) >= 64 && p.red().saturating_sub(p.blue()) >= 64 {
                count += 1;
                range = Some(match range {
                    Some((l, r)) => (l.min(x), r.max(x)),
                    None => (x, x),
                });
            }
        }
    }
    (count, range)
}

#[test]
fn painted_caret_and_shape_clips_match_main() {
    if !crate::presenter::control::material_tests::material_process() {
        return;
    }
    let mut failures = Vec::new();
    let resting = plain_window((400., 800.), 0.);
    let typing = plain_window((400., 800.), 300.);

    // 1. Round 7 Reviewer A #1: right-aligned bare textarea draws its 1-pt
    // caret into its right padding (300..301). Keyboard inset must scroll like
    // main (16 pt) instead of hiding the caret, including empty, below the
    // keyboard, and on the pixel grid.
    for (label, spacer, left, type_one, use_grid, scale, expect_scroll) in [
        ("typed at top", 0_u32, 16_i32, true, false, 1.0_f32, true),
        ("empty at top", 0, 16, false, false, 1.0, true),
        ("typed below keyboard", 520, 16, true, false, 1.0, true),
        ("pixel grid scale 1", 0, 16, true, true, 1.0, true),
        ("pixel grid scale 2.6", 0, 16, true, true, 2.6, true),
        ("caret fits inside 0..300", 0, 15, true, false, 1.0, false),
    ] {
        let lead = if spacer > 0 {
            format!("          box height={spacer}\n")
        } else {
            String::new()
        };
        let source = format!(
            r##"component App
  state text = ""
  action edit(v: string)
    text = v
  view
    column width="100%" height="100%" viewport-fit="cover"
      scroll testId="sc" width=300 height=200
        column width=340
{lead}          box position="relative" width=340 height=80
            textarea id="ed" testId="ed" value=text input=edit appearance="none" border-width=0 padding="8px 16px" text-align="right" font-size=16 line-height="20px" caret-color="#ff0000" position="absolute" left={left} top=8 width=268 height=40
"##
        );
        let mut actual = boot_at(&source, (400., 800.), scale);
        let mut baseline = boot_at(&source, (400., 800.), scale);
        if use_grid {
            actual.brush.enable_test_pixel_grid();
            baseline.brush.enable_test_pixel_grid();
        }
        for p in [&mut actual, &mut baseline] {
            assert_eq!(p.set_window(resting), None);
            p.frame();
        }
        let (sc, ed) = (node_id(&actual, "sc"), node_id(&actual, "ed"));
        let (b_sc, b_ed) = (node_id(&baseline, "sc"), node_id(&baseline, "ed"));

        assert_eq!(actual.set_focus(Some(ed), 0.), None);
        if type_one {
            actual.type_text(ed, "1").unwrap();
        }
        actual.frame();
        assert_eq!(actual.set_window(typing), None);
        let actual_px = actual.frame();

        assert_eq!(baseline.set_window(typing), None);
        assert_eq!(baseline.set_focus(Some(b_ed), 0.), None);
        if type_one {
            baseline.type_text(b_ed, "1").unwrap();
        }
        baseline.frame();
        baseline.scroll_into(b_ed, false, false, nearest);
        let base_px = baseline.frame();

        let (a_cnt, a_x) = red_caret_pixels(&actual_px);
        let (b_cnt, b_x) = red_caret_pixels(&base_px);
        assert!(
            b_cnt > 0 && baseline.scroll_of(b_sc).0 > 0.0,
            "{label}: baseline setup must scroll and paint caret (scroll={:?}, cnt={b_cnt})",
            baseline.scroll_of(b_sc)
        );
        let want_x = if expect_scroll {
            baseline.scroll_of(b_sc).0
        } else {
            0.0
        };
        if actual.scroll_of(sc).0 != want_x
            || actual.scroll_of(sc).1 != baseline.scroll_of(b_sc).1
            || a_cnt == 0
            || actual.caret_frame().is_none()
        {
            failures.push(format!(
                "R7 #1 textarea ({label}): actual scroll={:?} caret={:?} px=({a_cnt}, {a_x:?}), baseline scroll={:?} caret={:?} px=({b_cnt}, {b_x:?})",
                actual.scroll_of(sc),
                actual.caret_frame(),
                baseline.scroll_of(b_sc),
                baseline.caret_frame(),
            ));
        }
    }

    // 1b. Pending-ACK edit on a painted textarea: submitted frame had a caret
    // inside 0..300 (`left=16` with `"1"` not yet painted while `text-align`
    // or live value changed); typing before ACK must fall back to main.
    {
        let source = r##"component App
  state text = ""
  action edit(v: string)
    text = v
  view
    column width="100%" height="100%" viewport-fit="cover"
      scroll testId="sc" width=300 height=200
        box position="relative" width=340 height=80
          textarea id="ed" testId="ed" value=text input=edit appearance="none" border-width=0 padding="8px 16px" white-space="pre" font-size=16 line-height="20px" caret-color="#ff0000" position="absolute" left=16 top=8 width=268 height=40
"##;
        let mut actual = boot_at(source, (400., 800.), 1.0);
        let mut baseline = boot_at(source, (400., 800.), 1.0);
        for p in [&mut actual, &mut baseline] {
            assert_eq!(p.set_window(resting), None);
            ack(p);
        }
        let (sc, ed) = (node_id(&actual, "sc"), node_id(&actual, "ed"));
        let (b_sc, b_ed) = (node_id(&baseline, "sc"), node_id(&baseline, "ed"));
        assert_eq!(actual.set_focus(Some(ed), 0.), None);
        assert_eq!(actual.set_window(typing), None);
        let pending = actual.display_frame().unwrap();
        actual.type_text(ed, "x").unwrap();
        assert!(actual.display_complete(&pending));

        assert_eq!(baseline.set_window(typing), None);
        assert_eq!(baseline.set_focus(Some(b_ed), 0.), None);
        let b_pending = baseline.display_frame().unwrap();
        baseline.type_text(b_ed, "x").unwrap();
        assert!(baseline.display_complete(&b_pending));
        baseline.scroll_into(b_ed, false, false, nearest);

        assert_eq!(baseline.scroll_of(b_sc).0, 16.0);
        if actual.scroll_of(sc) != baseline.scroll_of(b_sc) {
            failures.push(format!(
                "R7 #1b pending-ACK textarea edit: actual={:?} baseline={:?}",
                actual.scroll_of(sc),
                baseline.scroll_of(b_sc),
            ));
        }
    }

    // 1c. Caret drawn into left padding (`text-indent=-2px` while scroll.x=32
    // places editing at 0..268 and caret at -2..-1) must scroll back like main.
    {
        let source = r##"component App
  view
    column width="100%" height="100%" viewport-fit="cover"
      scroll testId="sc" width=300 height=200
        box position="relative" width=360 height=80
          textarea id="ed" testId="ed" value="" appearance="none" border-width=0 padding="8px 16px" text-indent="-2px" font-size=16 line-height="20px" caret-color="#ff0000" position="absolute" left=16 top=8 width=268 height=40
"##;
        let mut actual = boot_at(source, (400., 800.), 1.0);
        let mut baseline = boot_at(source, (400., 800.), 1.0);
        for p in [&mut actual, &mut baseline] {
            assert_eq!(p.set_window(resting), None);
            p.frame();
        }
        let (sc, ed) = (node_id(&actual, "sc"), node_id(&actual, "ed"));
        let (b_sc, b_ed) = (node_id(&baseline, "sc"), node_id(&baseline, "ed"));
        actual.scroll_to(sc, (32.0, 0.0));
        assert_eq!(actual.set_focus(Some(ed), 0.), None);
        actual.frame();
        assert_eq!(actual.set_window(typing), None);
        let actual_px = actual.frame();

        assert_eq!(baseline.set_window(typing), None);
        baseline.scroll_to(b_sc, (32.0, 0.0));
        assert_eq!(baseline.set_focus(Some(b_ed), 0.), None);
        baseline.frame();
        baseline.scroll_into(b_ed, false, false, nearest);
        let base_px = baseline.frame();

        let (a_cnt, a_x) = red_caret_pixels(&actual_px);
        let (b_cnt, b_x) = red_caret_pixels(&base_px);
        assert!(b_cnt > 0 && baseline.scroll_of(b_sc).0 == 16.0);
        if actual.scroll_of(sc) != baseline.scroll_of(b_sc)
            || a_cnt == 0
            || actual.caret_frame().is_none()
        {
            failures.push(format!(
                "R7 #1c left-padding textarea caret: actual scroll={:?} caret={:?} px=({a_cnt}, {a_x:?}), baseline scroll={:?} caret={:?} px=({b_cnt}, {b_x:?})",
                actual.scroll_of(sc),
                actual.caret_frame(),
                baseline.scroll_of(b_sc),
                baseline.caret_frame(),
            ));
        }
    }

    // 2. Round 7 Reviewer A #2: `clip-path` and rounded overflow shape clips on
    // the scroller, an ancestor, or the field itself must fall back to main's
    // `nearest` reveal so a caret clipped by the shape is revealed.
    {
        let clip_cases = [
            (
                "scroller inset clip-path",
                "",
                r#"clip-path="inset(0 10px 0 0)""#,
                "",
                10_u32,
                true,
            ),
            (
                "ancestor inset clip-path",
                r#"clip-path="inset(0 10px 0 0)""#,
                "",
                "",
                10,
                true,
            ),
            (
                "scroller polygon clip-path",
                "",
                r#"clip-path="polygon(0 0, 290px 0, 290px 100%, 0 100%)""#,
                "",
                10,
                true,
            ),
            (
                "field inset clip-path",
                "",
                "",
                r#"clip-path="inset(0 26px 0 0)""#,
                10,
                false,
            ),
            (
                "scroller rounded overflow corner",
                "",
                r#"border-radius=40"#,
                "",
                2,
                true,
            ),
        ];
        for (label, outer_attr, scroll_attr, field_attr, top, expect_caret_px) in clip_cases {
            for hosted in [false, true] {
                let _hosted = hosted.then(|| host_stub_fields(1.0));
                let source = format!(
                    r##"component App
  view
    column width="100%" height="100%" viewport-fit="cover"
      box width=300 height=200 {outer_attr}
        scroll testId="sc" width=300 height=200 {scroll_attr}
          box position="relative" width=340 height=200
            input id="code" testId="code" direction="rtl" text-align="right" value="1" caret-color="#ff0000" position="absolute" left=16 top={top} width=268 height=48 {field_attr}
"##
                );
                let mut actual = boot_at(&source, (400., 800.), 1.0);
                let mut baseline = boot_at(&source, (400., 800.), 1.0);
                for p in [&mut actual, &mut baseline] {
                    assert_eq!(p.set_window(resting), None);
                    p.frame();
                }
                let (sc, code) = (node_id(&actual, "sc"), node_id(&actual, "code"));
                let (b_sc, b_code) = (node_id(&baseline, "sc"), node_id(&baseline, "code"));

                assert_eq!(actual.set_focus(Some(code), 0.), None);
                actual.frame();
                assert_eq!(actual.set_window(typing), None);
                let actual_px = actual.frame();

                assert_eq!(baseline.set_window(typing), None);
                assert_eq!(baseline.set_focus(Some(b_code), 0.), None);
                baseline.frame();
                baseline.scroll_into(b_code, false, false, nearest);
                let base_px = baseline.frame();

                assert_eq!(baseline.scroll_of(b_sc).0, 16.0, "{label} hosted={hosted}");
                if actual.scroll_of(sc) != baseline.scroll_of(b_sc) {
                    failures.push(format!(
                        "R7 #2 ({label}, hosted={hosted}): actual scroll={:?}, baseline scroll={:?}",
                        actual.scroll_of(sc),
                        baseline.scroll_of(b_sc),
                    ));
                }
                if !hosted && expect_caret_px {
                    let (a_cnt, a_x) = red_caret_pixels(&actual_px);
                    let (b_cnt, b_x) = red_caret_pixels(&base_px);
                    assert!(b_cnt > 0, "{label}: baseline painted 0 caret pixels");
                    if a_cnt == 0 {
                        failures.push(format!(
                            "R7 #2 ({label}, painted): 0 caret pixels (baseline={b_cnt} at {b_x:?}, actual={a_cnt} at {a_x:?})"
                        ));
                    }
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "Round 7 Reviewer A findings failed:\n{}",
        failures.join("\n")
    );
}

#[test]
fn pending_ack_layout_and_ancestor_mask_match_main() {
    if !crate::presenter::control::material_tests::material_process() {
        return;
    }
    let mut failures = Vec::new();
    let resting = plain_window((400., 800.), 0.);
    let typing = plain_window((400., 800.), 300.);

    // 1. Round 8 Reviewer A #1: a pending edit (or any live commit) between
    // keyboard-frame submission and ACK can change a hosted or painted field's
    // `(left, width)` from fitting `(16, 268)` to off-port `(288, 8)`. Must
    // fall back to main's reveal (`scroll.x = 16`, editor at `288..296`) rather
    // than keeping `scroll.x = 0` and leaving the editor offscreen at `304..312`.
    for (label, hosted, via_reader) in [
        ("hosted via reader_field_edited", true, true),
        ("hosted via type_text", true, false),
        ("painted via unrelated commit", false, false),
    ] {
        let _hosted = hosted.then(|| host_stub_fields(1.0));
        let source = r##"component App
  state moved = false
  state text = ""
  action edit(v: string)
    text = v
    moved = true
  action shift
    moved = true
  view
    column width="100%" height="100%" viewport-fit="cover"
      button "Shift" testId="shift" press=shift height=24
      scroll testId="sc" width=300 height=200
        box position="relative" width=340 height=200
          input id="f" testId="f" value=text input=edit position="absolute" top=8 height=48 left=(moved ? 288 : 16) width=(moved ? 8 : 268)
"##;
        let mut actual = boot_at(source, (400., 800.), 1.0);
        let mut baseline = boot_at(source, (400., 800.), 1.0);
        for p in [&mut actual, &mut baseline] {
            assert_eq!(p.set_window(resting), None);
            ack(p);
            if hosted {
                let _ = p.reader_fields(1.0);
            }
        }
        let (sc, f, shift_btn) = (
            node_id(&actual, "sc"),
            node_id(&actual, "f"),
            node_id(&actual, "shift"),
        );
        let (b_sc, b_f, b_shift) = (
            node_id(&baseline, "sc"),
            node_id(&baseline, "f"),
            node_id(&baseline, "shift"),
        );
        let mutate = |p: &mut Presenter<()>, f: ViewId, btn: ViewId| {
            if !hosted {
                p.tap(btn).unwrap();
            } else if via_reader {
                p.reader_field_edited(f, (0, 1), "a", (1, 1), false, 1.0);
            } else {
                p.type_text(f, "a").unwrap();
            }
        };

        assert_eq!(actual.set_focus(Some(f), 0.), None);
        assert_eq!(actual.set_window(typing), None);
        let pending = actual.display_frame().unwrap();
        mutate(&mut actual, f, shift_btn);
        assert!(actual.display_complete(&pending));

        assert_eq!(baseline.set_window(typing), None);
        assert_eq!(baseline.set_focus(Some(b_f), 0.), None);
        let b_pending = baseline.display_frame().unwrap();
        mutate(&mut baseline, b_f, b_shift);
        assert!(baseline.display_complete(&b_pending));
        baseline.scroll_into(b_f, false, false, nearest);

        assert_eq!(baseline.scroll_of(b_sc).0, 16.0, "{label}");
        let scroll_at_ack = actual.scroll_of(sc);
        ack(&mut actual);
        ack(&mut baseline);
        let editor_x = if hosted {
            let (field_px, _) = reader_field_geometry(&mut actual, f, 1.0);
            (field_px[0], field_px[0] + field_px[2])
        } else {
            let b = actual.box_of(f).unwrap();
            let e = b
                .scroll_bounds_of(&b.scroll_mapping().unwrap(), b.editing.unwrap())
                .unwrap();
            (e.0, e.0 + e.2)
        };
        if scroll_at_ack != baseline.scroll_of(b_sc)
            || actual.scroll_of(sc) != baseline.scroll_of(b_sc)
            || (editor_x.0 - 288.0).abs() > 1e-3
            || (editor_x.1 - 296.0).abs() > 1e-3
        {
            failures.push(format!(
                "R8 #1 ({label}): actual scroll_at_ack={scroll_at_ack:?} final={:?} editor_x={editor_x:?}, baseline={:?}",
                actual.scroll_of(sc),
                baseline.scroll_of(b_sc),
            ));
        }
    }

    // 2. Round 8 Reviewer A #2: an ancestor's `mask-image` can fade out the
    // caret even when the editing box fits every rectangular clip. Preserve
    // main's `nearest` reveal when any mask applies to the field.
    let mask_attr = r#"mask-image="linear-gradient(to right, black 94%, transparent 95%)""#;
    for (label, outer_attr, scroll_attr, field_attr, expect_scroll) in [
        ("scroller mask-image", "", mask_attr, "", true),
        ("ancestor mask-image", mask_attr, "", "", true),
        ("field mask-image", "", "", mask_attr, true),
        ("no mask control", "", "", "", false),
    ] {
        for hosted in [false, true] {
            let _hosted = hosted.then(|| host_stub_fields(1.0));
            let source = format!(
                r##"component App
  view
    column width="100%" height="100%" viewport-fit="cover"
      box width=300 height=200 {outer_attr}
        scroll testId="sc" width=300 height=200 {scroll_attr}
          box position="relative" width=340 height=200
            input id="code" testId="code" direction="rtl" text-align="right" value="1" caret-color="#ff0000" position="absolute" left=16 top=10 width=268 height=48 {field_attr}
"##
            );
            let mut actual = boot_at(&source, (400., 800.), 1.0);
            let mut baseline = boot_at(&source, (400., 800.), 1.0);
            for p in [&mut actual, &mut baseline] {
                assert_eq!(p.set_window(resting), None);
                p.frame();
            }
            let (sc, code) = (node_id(&actual, "sc"), node_id(&actual, "code"));
            let (b_sc, b_code) = (node_id(&baseline, "sc"), node_id(&baseline, "code"));

            assert_eq!(actual.set_focus(Some(code), 0.), None);
            actual.frame();
            assert_eq!(actual.set_window(typing), None);
            let actual_px = actual.frame();

            assert_eq!(baseline.set_window(typing), None);
            assert_eq!(baseline.set_focus(Some(b_code), 0.), None);
            baseline.frame();
            baseline.scroll_into(b_code, false, false, nearest);
            let base_px = baseline.frame();

            assert_eq!(baseline.scroll_of(b_sc).0, 16.0, "{label} hosted={hosted}");
            let want_x = if expect_scroll { 16.0 } else { 0.0 };
            if actual.scroll_of(sc).0 != want_x
                || actual.scroll_of(sc).1 != baseline.scroll_of(b_sc).1
            {
                failures.push(format!(
                    "R8 #2 ({label}, hosted={hosted}): actual scroll={:?}, want_x={want_x}, baseline={:?}",
                    actual.scroll_of(sc),
                    baseline.scroll_of(b_sc),
                ));
            }
            if !hosted && field_attr.is_empty() {
                let (a_cnt, a_x) = red_caret_pixels(&actual_px);
                let (b_cnt, b_x) = red_caret_pixels(&base_px);
                assert!(b_cnt > 0, "{label}: baseline painted 0 caret pixels");
                if a_cnt == 0 {
                    failures.push(format!(
                        "R8 #2 ({label}, painted): 0 caret pixels (baseline={b_cnt} at {b_x:?}, actual={a_cnt} at {a_x:?})"
                    ));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "Round 8 Reviewer A findings failed:\n{}",
        failures.join("\n")
    );
}
