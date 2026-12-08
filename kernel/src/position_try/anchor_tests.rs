use super::*;
use crate::{StyleId, StyleProps, StyleValue, StyleValueError};

#[test]
fn parse_admits_block_keywords_and_rejects_unbuilt_or_unclosed_forms() {
    for (input, expected) in [
        ("anchor(top)", AnchorInset::Top),
        ("anchor(center)", AnchorInset::Center),
        ("anchor(bottom)", AnchorInset::Bottom),
        ("ANCHOR(BOTTOM)", AnchorInset::Bottom),
        ("  anchor(  top  ) ", AnchorInset::Top),
        ("anchor(/* note */ center)", AnchorInset::Center),
        ("anchor(top /* note */)", AnchorInset::Top),
        ("anchor(top) /* trailing */", AnchorInset::Top),
        ("\\61 nchor(bottom)", AnchorInset::Bottom),
    ] {
        assert_eq!(AnchorInset::parse(input), Some(expected), "{input}");
    }
    for rejected in [
        "",
        "top",
        "14px",
        "anchor()",
        "anchor(bottom",
        "anchor(top /* unclosed */",
        "anchor(top /* ) */",
        "anchor(left)",
        "anchor(right)",
        "anchor(start)",
        "anchor(end)",
        "anchor(inside)",
        "anchor(outside)",
        "anchor(50%)",
        "anchor(bottom, 12px)",
        "anchor(--a bottom)",
        "calc(anchor(bottom) + 8px)",
        "anchor(top) 0",
        "anchor(top))",
    ] {
        assert_eq!(AnchorInset::parse(rejected), None, "{rejected}");
    }
}

#[test]
fn names_anchor_uses_css_tokens_not_substrings() {
    for hit in [
        "anchor(top)",
        "ANCHOR(bottom)",
        "\\61 nchor(center)",
        "calc(10px + anchor(bottom))",
        "min(10px, calc(2px + ANCHOR(top)))",
        "anchor(bottom",
        "anchor(left)",
    ] {
        assert!(names_anchor(hit), "expected anchor token in {hit:?}");
    }
    for miss in [
        "14px",
        "calc(1px /* anchor(top) */ + 2px)",
        "calc(1anchor(bottom) + 2px)",
        "\"anchor(bottom)\"",
        "url(anchor(bottom))",
        "anchor-size(height)",
        "my-anchor(top)",
    ] {
        assert!(!names_anchor(miss), "unexpected anchor token in {miss:?}");
    }
}

#[test]
fn plain_inset_uses_existing_length_and_unset_grammar() {
    let t = |s: &'static str| StyleValue::Text(s.into());
    for ok in [
        StyleValue::Number(0.0),
        StyleValue::Number(14.0),
        StyleValue::Number(-8.0),
        t("1in"),
        t("0"),
        t("14px"),
        t("1.5rem"),
        t("10vw"),
        t("auto"),
        t("unset"),
        t("UNSET"),
        t("space.md"),
        t("space.xs"),
        t("radius.sm"),
        t("radius.full"),
    ] {
        assert!(
            plain_inset(StyleId::Left, &ok),
            "expected plain inset: {ok:?}"
        );
    }
    for bad in [
        StyleValue::Percent(10.0),
        t("10%"),
        t("calc(10px + 4px)"),
        t("calc(space.md * 2)"),
        t("env(safe-area-inset-left)"),
        t("anchor(bottom)"),
        t("10px 20px"),
        t("bogus"),
        t("bogus.token"),
    ] {
        assert!(
            !plain_inset(StyleId::Left, &bad),
            "expected non-plain inset: {bad:?}"
        );
    }
    // Bound design length tokens resolve before checking plain-length syntax.
    let table = crate::style::theme::kinded([
        (
            "card.inset",
            "14px",
            false,
            crate::style::theme::Kind::Length,
            false,
        ),
        (
            "card.alias",
            "space.md",
            false,
            crate::style::theme::Kind::Length,
            false,
        ),
        (
            "card.scaled",
            "calc(space.md * 2)",
            false,
            crate::style::theme::Kind::Length,
            false,
        ),
        (
            "card.pct",
            "10%",
            false,
            crate::style::theme::Kind::Length,
            false,
        ),
        (
            "card.calc",
            "calc(10px + 4px)",
            false,
            crate::style::theme::Kind::Length,
            false,
        ),
    ]);
    let _scope = crate::style::theme::bind(&table);
    for ok in [t("card.inset"), t("card.alias"), t("card.scaled")] {
        assert!(plain_inset(StyleId::Left, &ok), "expected token {ok:?}");
    }
    for bad in [t("card.pct"), t("card.calc")] {
        assert!(
            !plain_inset(StyleId::Left, &bad),
            "unexpected token {bad:?}"
        );
    }
}

#[test]
fn bound_anchor_queries_are_refused_on_all_four_inset_rows() {
    let t = |s: &'static str| StyleValue::Text(s.into());
    for row in [StyleId::Top, StyleId::Right, StyleId::Bottom, StyleId::Left] {
        for text in [
            "anchor(bottom)",
            "ANCHOR(top)",
            "\\61 nchor(center)",
            "calc(anchor(bottom) + 8px)",
        ] {
            let mut style = StyleProps::default();
            assert_eq!(
                style.set_dynamic(row, &t(text)),
                Err(StyleValueError::BadAnchorInset { style: row }),
                "{row:?} with {text:?}"
            );
        }
        // A comment mentioning anchor() inside calc() stays valid.
        let mut style = StyleProps::default();
        assert!(
            style
                .set_dynamic(row, &t("calc(1px /* anchor(top) */ + 2px)"))
                .is_ok(),
            "{row:?} comment calc"
        );
    }
    // AnchorTop / AnchorBottom accept literal queries and unset cleanly.
    let mut style = StyleProps::default();
    assert!(style
        .set_dynamic(StyleId::AnchorTop, &t("anchor(bottom)"))
        .is_ok());
    assert!(uses_anchor(&style));
    assert!(t("unset").unsets(StyleId::AnchorTop));
    assert!(t("unset").unsets(StyleId::AnchorBottom));
    assert_eq!(
        style.set_dynamic(StyleId::AnchorTop, &t("anchor(left)")),
        Err(StyleValueError::BadAnchorInset {
            style: StyleId::AnchorTop,
        })
    );
}

/// A card's style from its rows' CSS texts.
fn card(rows: &[(StyleId, &str)]) -> StyleProps {
    let mut style = StyleProps::default();
    for (row, text) in rows {
        let value = match *text {
            "auto" => StyleValue::Auto,
            text => StyleValue::Text(text.into()),
        };
        style
            .set_dynamic(*row, &value)
            .unwrap_or_else(|e| panic!("{row:?}: {text}: {e:?}"));
    }
    style
}

/// `card` with `left: 14px; right: 14px`, `top` or `bottom` the anchor row
/// `inset`, `position-try-fallbacks` the given list, and `rows` after.
fn reader(inset: (StyleId, &str), fallbacks: &str, rows: &[(StyleId, &str)]) -> StyleProps {
    let mut all = vec![
        (StyleId::Left, "14px"),
        (StyleId::Right, "14px"),
        inset,
        (StyleId::PositionTryFallbacks, fallbacks),
    ];
    all.extend_from_slice(rows);
    card(&all)
}

const BELOW: (StyleId, &str) = (StyleId::AnchorTop, "anchor(bottom)");
const ABOVE: (StyleId, &str) = (StyleId::AnchorBottom, "anchor(top)");
const VIEWPORT: (f32, f32) = (400., 600.);

/// A named case: a card's extra rows and Chromium's `[x, y, width, height]` for it.
type SizedCase = (&'static str, Vec<(StyleId, StyleValue<'static>)>, [f32; 4]);
const SIZE: (f32, f32) = (372., 80.);

fn source_at(y: f32) -> Option<(f32, f32, f32, f32)> {
    Some((100., y, 40., 20.))
}

#[test]
fn card_form_admits_block_anchor_insets_without_position_area() {
    let env = crate::Env::default();
    let form = |rows: &[(StyleId, &str)]| card_form(&card(rows), &env);
    assert!(!form(&[]));
    assert!(!form(&[(StyleId::Top, "14px")]));
    assert!(form(&[BELOW]));
    assert!(form(&[ABOVE]));
    assert!(form(&[BELOW, (StyleId::Bottom, "auto")]));
    assert!(form(&[BELOW, (StyleId::Bottom, "14px")]));
    assert!(form(&[ABOVE, (StyleId::Top, "14px")]));
    assert!(form(&[BELOW, ABOVE]));
    assert!(!form(&[BELOW, (StyleId::PositionArea, "bottom")]));
    assert!(form(&[BELOW, (StyleId::Height, "80px")]));
    assert!(form(&[BELOW, (StyleId::Height, "5rem")]));
    assert!(form(&[BELOW, (StyleId::Height, "2.1rem")]));
    assert!(form(&[BELOW, (StyleId::Height, "2.1em")]));
    let mut hairline = card(&[BELOW, (StyleId::Height, "-exact-hairline")]);
    hairline.set_resolved(StyleId::Height, 0.5);
    assert!(card_form(&hairline, &env));
    assert!(form(&[BELOW, (StyleId::Height, "50%")]));
    assert!(form(&[BELOW, (StyleId::Height, "50vh")]));
    assert!(form(&[BELOW, (StyleId::Height, "60.5px")]));
    assert!(form(&[BELOW, (StyleId::Height, "80.01px")]));
}

#[test]
fn place_block_places_a_card_whatever_its_height_resolves_to_after_it_opens() {
    let env = crate::Env::default();
    // `50vh` of a 601 px viewport.
    let half = card(&[BELOW, (StyleId::Height, "50vh")]);
    assert_eq!(
        place_block(
            &half,
            &env,
            source_at(200.),
            (372., 300.5),
            (400., 601.),
            false
        ),
        Some((220., false))
    );
    let fractional = card(&[BELOW, (StyleId::Height, "80.01px")]);
    assert_eq!(
        place_block(
            &fractional,
            &env,
            source_at(200.),
            (372., 80.01),
            VIEWPORT,
            false
        ),
        Some((220., false))
    );
    // Paired block insets resolve into `BlockAxis::Inset`, reflect `align-self`,
    // and fall back to the plain inset when the anchor source is absent.
    let both = reader(BELOW, "flip-block", &[(StyleId::Bottom, "14px")]);
    let stretched = place(&both, &env, source_at(270.), VIEWPORT, false, |b| {
        let h = match b.height {
            BlockAxis::Inset(_, room) => room,
            _ => 0.,
        };
        Ok::<_, std::convert::Infallible>(BlockMeasure {
            border: (372., h),
            used: (372., h),
            ..Default::default()
        })
    })
    .unwrap()
    .unwrap();
    assert_eq!(stretched.y, 290.);
    assert!(!stretched.flipped);
    assert_eq!(stretched.block.height, BlockAxis::Inset(600., 296.));
    let align_start = reader(
        BELOW,
        "flip-block",
        &[
            (StyleId::Bottom, "14px"),
            (StyleId::Height, "80px"),
            (StyleId::AlignSelf, "start"),
        ],
    );
    assert_eq!(
        place_block(&align_start, &env, source_at(550.), SIZE, VIEWPORT, false),
        Some((470., true))
    );
    // Missing source resolves the anchor side as `auto`, keeping the plain `bottom=14`.
    assert_eq!(
        place_block(&align_start, &env, None, SIZE, VIEWPORT, false),
        Some((506., false))
    );
    // Adding `position-area` ends anchor-card placement.
    let area = card(&[BELOW, (StyleId::PositionArea, "bottom")]);
    assert_eq!(
        place_block(&area, &env, source_at(200.), SIZE, VIEWPORT, false),
        None
    );
}

#[test]
fn place_block_takes_each_side_of_the_source() {
    let env = crate::Env::default();
    let mid = source_at(260.);
    for (inset, y) in [
        ((StyleId::AnchorTop, "anchor(top)"), 260.),
        ((StyleId::AnchorTop, "anchor(center)"), 270.),
        ((StyleId::AnchorTop, "anchor(bottom)"), 280.),
        ((StyleId::AnchorBottom, "anchor(top)"), 180.),
        ((StyleId::AnchorBottom, "anchor(center)"), 190.),
        ((StyleId::AnchorBottom, "anchor(bottom)"), 200.),
    ] {
        let style = reader(inset, "none", &[]);
        assert_eq!(
            place_block(&style, &env, mid, SIZE, VIEWPORT, false),
            Some((y, false)),
            "{inset:?}"
        );
    }
    // The centre of an odd source is Chromium's half pixel.
    let center = reader((StyleId::AnchorTop, "anchor(center)"), "flip-block", &[]);
    let odd = Some((100., 260., 40., 21.));
    assert_eq!(
        place_block(&center, &env, odd, SIZE, VIEWPORT, false),
        Some((270.5, false))
    );
    assert_eq!(
        place_block(&center, &env, odd, SIZE, (400., 350.), false),
        Some((190.5, true))
    );
    assert_eq!(
        place_block(&center, &env, odd, (372., 79.), (400., 350.), false),
        Some((270.5, false))
    );
}

#[test]
fn place_block_flips_where_only_the_mirror_fits() {
    let env = crate::Env::default();
    let place =
        |style: &StyleProps, y: f32| place_block(style, &env, source_at(y), SIZE, VIEWPORT, false);
    let flip = reader(BELOW, "flip-block", &[]);
    assert_eq!(place(&flip, 540.), Some((460., true)));
    assert_eq!(
        place(&reader(BELOW, "none", &[]), 540.),
        Some((560., false))
    );
    assert_eq!(
        place(&reader(ABOVE, "flip-block", &[]), 40.),
        Some((60., true))
    );
    // flip-block swaps the block margins: the gap goes below the card.
    let gap = reader(
        BELOW,
        "flip-block",
        &[(StyleId::MarginTop, "10px"), (StyleId::MarginBottom, "5px")],
    );
    assert_eq!(place(&gap, 515.), Some((425., true)));
    // Neither side fits: the written side stays.
    let tall = (372., 350.);
    assert_eq!(
        place_block(&flip, &env, source_at(280.), tall, VIEWPORT, false),
        Some((300., false))
    );
    // A source off the viewport: only the far edge of each side can overflow.
    let above = reader(ABOVE, "flip-block", &[]);
    let top_top = reader((StyleId::AnchorTop, "anchor(top)"), "flip-block", &[]);
    let pulled = |m: &str| reader(BELOW, "flip-block", &[(StyleId::MarginTop, m)]);
    for (style, source, want) in [
        (&flip, source_at(620.), (540., true)),
        (&flip, source_at(680.), (600., true)),
        (&above, source_at(-40.), (-20., true)),
        (&top_top, Some((100., -10., 40., 120.)), (-10., false)),
        (&flip, source_at(-100.), (-80., false)),
        (&pulled("-100px"), source_at(620.), (640., true)),
        (&pulled("-150px"), source_at(620.), (490., false)),
    ] {
        assert_eq!(
            place_block(style, &env, source, SIZE, VIEWPORT, false),
            Some(want),
            "{source:?}"
        );
    }
}

#[test]
fn place_block_does_not_flip_a_card_that_overflows_its_inline_insets() {
    crate::style::env::link();
    let env = crate::Env::default();
    let at_bottom = |rows: &[(StyleId, &str)], width: f32| {
        place_block(
            &card(rows),
            &env,
            source_at(540.),
            (width, 80.),
            VIEWPORT,
            false,
        )
    };
    let flip = [BELOW, (StyleId::PositionTryFallbacks, "flip-block")];
    let with = |rows: &[(StyleId, &'static str)]| [&flip[..], rows].concat();
    let (l14, r14) = ((StyleId::Left, "14px"), (StyleId::Right, "14px"));
    for (rows, width, want) in [
        (with(&[l14, r14]), 372., (460., true)),
        (with(&[l14, r14]), 380., (560., false)),
        (with(&[l14, (StyleId::Right, "50px")]), 336., (460., true)),
        (with(&[l14, (StyleId::Right, "50px")]), 360., (560., false)),
        (with(&[(StyleId::Left, "380px")]), 80., (560., false)),
        (with(&[(StyleId::Right, "14px")]), 386., (460., true)),
        (with(&[(StyleId::Right, "14px")]), 390., (560., false)),
        (with(&[]), 400., (460., true)),
        (with(&[]), 450., (560., false)),
        (with(&[(StyleId::Left, "-10px"), r14]), 396., (460., true)),
        (
            with(&[l14, r14, (StyleId::MarginLeft, "-20px")]),
            392.,
            (460., true),
        ),
        (
            with(&[l14, r14, (StyleId::MarginRight, "20px")]),
            360.,
            (560., false),
        ),
        // An `auto` margin between two insets takes the difference, even below zero.
        (
            with(&[
                l14,
                r14,
                (StyleId::MarginLeft, "auto"),
                (StyleId::MarginRight, "auto"),
            ]),
            380.,
            (460., true),
        ),
        (
            with(&[l14, r14, (StyleId::MarginLeft, "auto")]),
            380.,
            (460., true),
        ),
        (
            with(&[l14, r14, (StyleId::MarginRight, "auto")]),
            380.,
            (460., true),
        ),
        (
            with(&[
                (StyleId::Left, "300px"),
                (StyleId::Right, "200px"),
                (StyleId::MarginLeft, "auto"),
                (StyleId::MarginRight, "auto"),
            ]),
            100.,
            (560., false),
        ),
        // A segment length the environment does not define takes its row's
        // initial value (CSS-ENV-1 §2.3): a margin of zero, not `auto`.
        (
            with(&[
                l14,
                r14,
                (StyleId::MarginLeft, "env(viewport-segment-left 1 0)"),
            ]),
            380.,
            (560., false),
        ),
        // f32 rounding of fractional lengths is no overflow; a hundredth of a pixel is.
        (
            with(&[
                l14,
                r14,
                (StyleId::MarginLeft, "0.2rem"),
                (StyleId::MarginRight, "0.2rem"),
            ]),
            365.6,
            (460., true),
        ),
        (
            with(&[
                l14,
                r14,
                (StyleId::MarginLeft, "0.2rem"),
                (StyleId::MarginRight, "0.2rem"),
            ]),
            365.61,
            (560., false),
        ),
        (
            with(&[l14, (StyleId::MarginLeft, "0.3rem")]),
            381.2,
            (460., true),
        ),
    ] {
        assert_eq!(at_bottom(&rows, width), Some(want), "{rows:?} {width}");
    }
}

#[test]
fn place_block_takes_f32_rounding_of_block_lengths_as_a_fit() {
    let env = crate::Env::default();
    let rows = [
        (StyleId::MarginTop, "0.1rem"),
        (StyleId::MarginBottom, "0.7rem"),
    ];
    let gap = reader(BELOW, "flip-block", &rows);
    // 487.2 + 20 + 1.6 + 80 + 11.2 is 600, and 600.00006 in f32.
    let source = Some((100., 487.2, 40., 20.));
    let (y, flipped) = place_block(&gap, &env, source, SIZE, VIEWPORT, false).unwrap();
    assert!(!flipped && (y - 508.8).abs() < 1e-3, "{y}");
    let over = Some((100., 487.21, 40., 20.));
    assert_eq!(
        place_block(&gap, &env, over, SIZE, VIEWPORT, false).map(|p| p.1),
        Some(true)
    );
}

#[test]
fn place_block_keeps_the_side_it_last_fit_on() {
    let env = crate::Env::default();
    let flip = reader(BELOW, "flip-block", &[]);
    let mid = source_at(340.);
    let mut side = false;
    for (viewport_height, source, want) in [
        (600., mid, (360., false)),
        (400., mid, (260., true)),
        (600., mid, (260., true)),
        (200., mid, (260., true)),
        (600., source_at(40.), (60., false)),
    ] {
        let placed = place_block(&flip, &env, source, SIZE, (400., viewport_height), side);
        assert_eq!(placed, Some(want), "{viewport_height} {source:?}");
        side = placed.unwrap().1;
    }
    // Without flip-block the written side is the only one.
    let none = reader(BELOW, "none", &[]);
    assert_eq!(
        place_block(&none, &env, mid, SIZE, VIEWPORT, true),
        Some((360., false))
    );
}

#[test]
fn place_block_without_a_source_box_leaves_the_inset_auto() {
    let env = crate::Env::default();
    let rows = [(StyleId::MarginTop, "10px"), (StyleId::MarginBottom, "4px")];
    let gap = reader(BELOW, "flip-block", &rows);
    // The static position is the viewport's top; flip-block keeps the
    // margins it swapped.
    for (flipped, want) in [(false, (10., false)), (true, (4., true))] {
        assert_eq!(
            place_block(&gap, &env, None, SIZE, VIEWPORT, flipped),
            Some(want)
        );
    }
    let plain = reader(BELOW, "none", &rows);
    assert_eq!(
        place_block(&plain, &env, None, SIZE, VIEWPORT, true),
        Some((10., false))
    );
}

#[test]
fn dual_inset_auto_margins_clamped_height_negative_imcb_and_fit() {
    let env = crate::Env::default();
    let dual = |try_val: &str, extra: &[(StyleId, &str)]| {
        let mut rows = vec![(StyleId::Bottom, "14px")];
        rows.extend_from_slice(extra);
        reader(BELOW, try_val, &rows)
    };
    let at = |s: &StyleProps, src_y: f32, h: f32| {
        place_block(s, &env, source_at(src_y), (372., h), VIEWPORT, false)
    };

    // 1. Auto vertical margins absorb negative free space inside a positive IMCB
    // ([570, 586], h=16) without flipping; they flip when the raw IMCB is negative
    // (source at y=580 -> [600, 586]).
    for (extra, stay_y, flip_y) in [
        (
            vec![
                (StyleId::Height, "80px"),
                (StyleId::MarginTop, "auto"),
                (StyleId::MarginBottom, "auto"),
            ],
            538.,
            257.,
        ),
        (
            vec![
                (StyleId::Height, "80px"),
                (StyleId::MarginTop, "auto"),
                (StyleId::MarginBottom, "0px"),
            ],
            506.,
            14.,
        ),
        (
            vec![
                (StyleId::Height, "80px"),
                (StyleId::MarginTop, "0px"),
                (StyleId::MarginBottom, "auto"),
            ],
            570.,
            500.,
        ),
        (
            vec![
                (StyleId::Height, "80px"),
                (StyleId::MarginTop, "auto"),
                (StyleId::MarginBottom, "20px"),
            ],
            486.,
            34.,
        ),
    ] {
        let s = dual("flip-block", &extra);
        assert_eq!(at(&s, 550., 80.), Some((stay_y, false)), "{extra:?} stay");
        assert_eq!(at(&s, 580., 80.), Some((flip_y, true)), "{extra:?} flip");
    }

    // 2. Auto-height dual-inset cards clamped by max-height or min-height still
    // distribute remaining space to auto vertical margins (Chromium: 260, 388, 486, 238).
    let max80 = reader(
        BELOW,
        "none",
        &[
            (StyleId::Bottom, "100px"),
            (StyleId::MaxHeight, "80px"),
            (StyleId::MarginTop, "auto"),
            (StyleId::MarginBottom, "auto"),
        ],
    );
    assert_eq!(at(&max80, 80., 80.), Some((260., false)));
    let max100_both = dual(
        "none",
        &[
            (StyleId::MaxHeight, "100px"),
            (StyleId::MarginTop, "auto"),
            (StyleId::MarginBottom, "auto"),
        ],
    );
    assert_eq!(at(&max100_both, 270., 100.), Some((388., false)));
    let max100_top = dual(
        "none",
        &[
            (StyleId::MaxHeight, "100px"),
            (StyleId::MarginTop, "auto"),
            (StyleId::MarginBottom, "0px"),
        ],
    );
    assert_eq!(at(&max100_top, 270., 100.), Some((486., false)));
    let min400_both = dual(
        "none",
        &[
            (StyleId::MinHeight, "400px"),
            (StyleId::MarginTop, "auto"),
            (StyleId::MarginBottom, "auto"),
        ],
    );
    assert_eq!(at(&min400_both, 270., 400.), Some((238., false)));

    // 3. Crossing block edges floor the IMCB height to 0 at imcb_top (CSS Position 3 §4.1).
    for (bottom, src_y, h, extra, want_y) in [
        (
            "100px",
            560.,
            20.,
            vec![(StyleId::Height, "20px"), (StyleId::AlignSelf, "end")],
            560.,
        ),
        (
            "100px",
            560.,
            20.,
            vec![(StyleId::Height, "20px"), (StyleId::AlignSelf, "center")],
            570.,
        ),
        (
            "100px",
            560.,
            20.,
            vec![(StyleId::Height, "20px"), (StyleId::AlignSelf, "start")],
            580.,
        ),
        (
            "100px",
            560.,
            20.,
            vec![
                (StyleId::Height, "20px"),
                (StyleId::MarginTop, "auto"),
                (StyleId::MarginBottom, "auto"),
            ],
            570.,
        ),
        (
            "300px",
            300.,
            80.,
            vec![(StyleId::Height, "80px"), (StyleId::AlignSelf, "end")],
            240.,
        ),
        (
            "300px",
            300.,
            80.,
            vec![(StyleId::Height, "80px"), (StyleId::AlignSelf, "center")],
            280.,
        ),
        (
            "300px",
            300.,
            80.,
            vec![
                (StyleId::Height, "80px"),
                (StyleId::MarginTop, "auto"),
                (StyleId::MarginBottom, "auto"),
            ],
            280.,
        ),
        (
            "300px",
            300.,
            80.,
            vec![
                (StyleId::Height, "80px"),
                (StyleId::MarginTop, "auto"),
                (StyleId::MarginBottom, "0px"),
            ],
            240.,
        ),
    ] {
        let mut rows = vec![(StyleId::Bottom, bottom)];
        rows.extend_from_slice(&extra);
        let s = reader(BELOW, "none", &rows);
        assert_eq!(at(&s, src_y, h), Some((want_y, false)), "{rows:?}");
    }
}

/// CSS Position 3 §4.4's default overflow alignment, as Chromium 159 places a
/// fixed card over a page that does not scroll: a margin box an authored
/// `align-self` overflows its IMCB with shifts to overflow the 600 px viewport
/// no more than the IMCB does, its start edge winning; `normal` (`auto`) and
/// `auto` margins never shift it.
#[test]
fn dual_inset_overflow_shifts_an_aligned_card_into_the_viewport() {
    let env = crate::Env::default();
    let at = |bottom: &str, rows: &[(StyleId, &str)], src_y: f32, h: f32| {
        let mut all = vec![(StyleId::Bottom, bottom)];
        all.extend_from_slice(rows);
        let s = reader(BELOW, "none", &all);
        place_block(&s, &env, source_at(src_y), (372., h), VIEWPORT, false).map(|p| p.0)
    };
    let align = |a: &'static str| (StyleId::AlignSelf, a);
    // IMCB [220, 586] and a 400 px card: start-like values shift up to 200,
    // end-like ones already fit at 186, and `auto` (unwritten) stays at 220.
    for (a, want) in [
        ("start", 200.),
        ("flex-start", 200.),
        ("self-start", 200.),
        ("baseline", 200.),
        ("stretch", 200.),
        ("center", 200.),
        ("end", 186.),
        ("flex-end", 186.),
        ("self-end", 186.),
    ] {
        assert_eq!(at("14px", &[align(a)], 200., 400.), Some(want), "{a}");
    }
    assert_eq!(at("14px", &[], 200., 400.), Some(220.));
    // Margins shift with the margin box: [220, 586] with 10/20 px margins.
    let margins = [
        (StyleId::MarginTop, "10px"),
        (StyleId::MarginBottom, "20px"),
    ];
    let start_margins = [margins[0], margins[1], align("start")];
    assert_eq!(at("14px", &start_margins, 200., 400.), Some(180.));
    // IMCB [100, 300]: an end-aligned 400 px card stops at the viewport's top.
    assert_eq!(at("300px", &[align("end")], 80., 400.), Some(0.));
    let end_margins = [
        (StyleId::MarginTop, "10px"),
        (StyleId::MarginBottom, "10px"),
        align("end"),
    ];
    assert_eq!(at("300px", &end_margins, 80., 400.), Some(10.));
    // A crossing IMCB floored to [220, 220] does the same.
    assert_eq!(at("450px", &[align("end")], 200., 300.), Some(0.));
    // An IMCB below the viewport ([670, 670]) bounds the overflow at 670.
    assert_eq!(at("14px", &[align("start")], 650., 80.), Some(590.));
    // A card taller than the viewport keeps its start edge at the top.
    for a in ["start", "center", "end"] {
        assert_eq!(at("14px", &[align(a)], 200., 700.), Some(0.), "{a}");
    }
    assert_eq!(at("14px", &[], 200., 700.), Some(220.));
    // `auto` margins take the overflow themselves.
    let auto_top = [(StyleId::MarginTop, "auto"), align("end")];
    assert_eq!(at("300px", &auto_top, 80., 400.), Some(-100.));
    let auto_both = [
        (StyleId::MarginTop, "auto"),
        (StyleId::MarginBottom, "auto"),
        align("start"),
    ];
    assert_eq!(at("14px", &auto_both, 200., 400.), Some(203.));
}

/// One block inset measures the card in the viewport's `Region` down, so an
/// automatic height is its content's even past the viewport, with the
/// viewport as the percentage basis (Chromium 159: a 1,000 px child makes a
/// 1,000 px card under a word ending at 100).
#[test]
fn one_block_inset_measures_an_automatic_height_as_its_content() {
    let env = crate::Env::default();
    for (style, src) in [
        (reader(BELOW, "flip-block", &[]), source_at(80.)),
        (reader(ABOVE, "none", &[]), source_at(80.)),
        (reader(BELOW, "flip-block", &[]), None),
    ] {
        let mut blocks = Vec::new();
        let placed = place(&style, &env, src, VIEWPORT, false, |b| {
            blocks.push(b);
            Ok::<_, std::convert::Infallible>(BlockMeasure {
                border: (372., 1000.),
                used: (372., 1000.),
                ..Default::default()
            })
        })
        .unwrap()
        .unwrap();
        assert_eq!(placed.block.width, BlockAxis::Fit(400.));
        assert_eq!(placed.block.height, BlockAxis::Region(600.));
        assert!(blocks.iter().all(|b| b.height == BlockAxis::Region(600.)));
    }
}

/// Lay out a top-layer `anchor()` card in a 400 × 600 kernel viewport and
/// return `(placed, border_frame, viewport_x)`.
fn place_in_kernel(
    doc_dir: crate::Direction,
    root_rows: &[(StyleId, StyleValue<'_>)],
    card_rows: &[(StyleId, StyleValue<'_>)],
    child_type: crate::NodeType,
    child_rows: &[(StyleId, StyleValue<'_>)],
    child_text: Option<&str>,
    source: Option<(f32, f32, f32, f32)>,
) -> (BlockPlacement, crate::Frame, f32) {
    use crate::{Kernel, NodeType, Offer, Op, PropId};
    let patch = |id, rows: &[(StyleId, StyleValue<'_>)]| {
        let mut p = StyleProps::default();
        for (row, value) in rows {
            p.set_dynamic(*row, value).unwrap();
            p.written.set(*row);
        }
        Op::SetStyle {
            id,
            patch: Box::new(p),
        }
    };
    let mut k = Kernel::with_monospace();
    let mut ops = vec![
        Op::CreateView {
            id: 1,
            node_type: NodeType::View,
        },
        Op::CreateView {
            id: 2,
            node_type: NodeType::View,
        },
        Op::CreateView {
            id: 3,
            node_type: child_type,
        },
        patch(1, root_rows),
        patch(2, card_rows),
        Op::SetProp {
            id: 2,
            prop: PropId::Popover,
            value: "manual".into(),
        },
        patch(3, child_rows),
    ];
    if let Some(text) = child_text {
        ops.push(Op::SetProp {
            id: 3,
            prop: PropId::Text,
            value: text.into(),
        });
    }
    ops.extend([
        Op::SetChildren {
            id: 2,
            children: vec![3],
        },
        Op::SetChildren {
            id: 1,
            children: vec![2],
        },
        Op::AttachRoot { id: 1 },
    ]);
    let lang = if doc_dir == crate::Direction::Rtl {
        "ar"
    } else {
        "en"
    };
    k.apply_document(0, 1, &ops, Some((lang, doc_dir))).unwrap();
    let offer = Offer::definite(VIEWPORT.0, VIEWPORT.1);
    k.measure_dialog(2, true);
    k.compute_layout(1, offer).unwrap();
    let style = k.node(2).unwrap().style.clone();
    let env = k.env_of(2);
    let placed = place(&style, &env, source, VIEWPORT, false, |block| {
        k.measure_block(2, block)
    })
    .unwrap()
    .unwrap();
    k.set_host_block(2, Some(placed.block)).unwrap();
    k.compute_layout(1, offer).unwrap();
    let frame = k.node(2).unwrap().frame;
    let x = k.viewport_origin(2, VIEWPORT).unwrap().0;
    (placed, frame, x)
}

/// An uninset auto-width `anchor()` card is not clamped to the viewport width:
/// a 450 px child keeps the card 450 px wide, preventing `flip-block` when
/// neither side fits horizontally. Static inline start follows the document
/// direction (`<html dir>`), not an authored `direction="rtl"` on `main`
/// (Chromium: `[0, 560, 450, 80]` on LTR document even with RTL `main`,
/// `[-50, 560, 450, 80]` on RTL document, and `[0, 220, 450, 80]` at `y = 200`).
#[test]
fn uninset_auto_width_anchor_card_is_not_clamped_to_viewport_width() {
    use crate::Direction;
    let t = |s: &'static str| StyleValue::Text(s.into());
    let n = StyleValue::Number;
    let card_rows = [
        (StyleId::Display, t("flex")),
        (StyleId::FlexDirection, t("column")),
        (StyleId::AnchorTop, t("anchor(bottom)")),
        (StyleId::Height, n(80.)),
        (StyleId::PositionTryFallbacks, t("flip-block")),
    ];
    let child_rows = [
        (StyleId::Width, n(450.)),
        (StyleId::Height, n(10.)),
        (StyleId::FlexShrink, n(0.)),
    ];
    for (label, doc_dir, root_dir, want_x) in [
        ("ltr-doc", Direction::Ltr, "ltr", 0.),
        ("ltr-doc-rtl-main", Direction::Ltr, "rtl", 0.),
        ("rtl-doc", Direction::Rtl, "rtl", -50.),
        ("rtl-doc-ltr-main", Direction::Rtl, "ltr", -50.),
    ] {
        let root_rows = [(StyleId::Direction, t(root_dir))];
        let (placed, frame, x) = place_in_kernel(
            doc_dir,
            &root_rows,
            &card_rows,
            crate::NodeType::View,
            &child_rows,
            None,
            source_at(540.),
        );
        assert_eq!(
            (x, placed.y, frame.width, frame.height),
            (want_x, 560., 450., 80.),
            "{label} y=540"
        );
        assert!(!placed.flipped, "{label} y=540 must not flip");
    }
    let (placed, frame, x) = place_in_kernel(
        Direction::Ltr,
        &[],
        &card_rows,
        crate::NodeType::View,
        &child_rows,
        None,
        source_at(200.),
    );
    assert_eq!(
        (x, placed.y, frame.width, frame.height),
        (0., 220., 450., 80.)
    );
    assert!(!placed.flipped);
}

/// A `width="fit-content"` `anchor()` card preserves its inline insets so
/// Taffy resolves `fit-content` inside the inset-modified width and
/// `flip-block` flips it when it fits (Chromium: `[14, 460, 372, 80]` for
/// `left=14 right=14` and `[100, 460, 300, 80]` for `left=100`).
#[test]
fn fit_content_anchor_card_preserves_inline_insets_and_flips() {
    let t = |s: &'static str| StyleValue::Text(s.into());
    let n = StyleValue::Number;
    let prose = "word ".repeat(30);
    for (insets, want_x, want_w) in [
        (
            vec![(StyleId::Left, n(14.)), (StyleId::Right, n(14.))],
            14.,
            372.,
        ),
        (vec![(StyleId::Left, n(100.))], 100., 300.),
    ] {
        let mut card_rows = vec![
            (StyleId::Display, t("flex")),
            (StyleId::FlexDirection, t("column")),
            (StyleId::Width, t("fit-content")),
            (StyleId::AnchorTop, t("anchor(bottom)")),
            (StyleId::Height, n(80.)),
            (StyleId::PositionTryFallbacks, t("flip-block")),
        ];
        card_rows.extend(insets);
        let (placed, frame, x) = place_in_kernel(
            crate::Direction::Ltr,
            &[],
            &card_rows,
            crate::NodeType::Text,
            &[],
            Some(&prose),
            source_at(540.),
        );
        assert_eq!(
            (x, placed.y, frame.width, frame.height),
            (want_x, 460., want_w, 80.),
            "left={want_x}"
        );
        assert!(placed.flipped, "left={want_x} must flip above");
    }
}

/// With both block insets (`top="anchor(bottom)" bottom=14`), automatic height
/// stretches to the block room and transfers through `aspect-ratio` whenever
/// the inline axis is unconstrained (not definite and not stretched between
/// both inline insets). Checked against Chromium 159.
#[test]
fn dual_block_insets_transfer_height_through_aspect_ratio_when_width_is_unconstrained() {
    let t = |s: &'static str| StyleValue::Text(s.into());
    let n = StyleValue::Number;
    let child_rows = [
        (StyleId::Width, n(40.)),
        (StyleId::Height, n(20.)),
        (StyleId::FlexShrink, n(0.)),
    ];
    let base = || {
        vec![
            (StyleId::Display, t("flex")),
            (StyleId::FlexDirection, t("column")),
            (StyleId::Left, n(14.)),
            (StyleId::AnchorTop, t("anchor(bottom)")),
            (StyleId::Bottom, n(14.)),
            (StyleId::AspectRatio, t("2")),
        ]
    };
    let cases: [SizedCase; 7] = [
        ("auto-width", vec![], [14., 290., 592., 296.]),
        (
            "content-box-padding",
            vec![
                (StyleId::PaddingTop, n(10.)),
                (StyleId::PaddingRight, n(10.)),
                (StyleId::PaddingBottom, n(10.)),
                (StyleId::PaddingLeft, n(10.)),
            ],
            [14., 290., 572., 296.],
        ),
        (
            "border-box-padding",
            vec![
                (StyleId::BoxSizing, t("border-box")),
                (StyleId::PaddingTop, n(10.)),
                (StyleId::PaddingRight, n(10.)),
                (StyleId::PaddingBottom, n(10.)),
                (StyleId::PaddingLeft, n(10.)),
            ],
            [14., 290., 592., 296.],
        ),
        (
            "fit-content-width",
            vec![(StyleId::Width, t("fit-content"))],
            [14., 290., 592., 296.],
        ),
        (
            "both-inline-insets-win",
            vec![(StyleId::Right, n(14.))],
            [14., 290., 372., 186.],
        ),
        (
            "definite-width-wins",
            vec![(StyleId::Width, n(100.))],
            [14., 290., 100., 50.],
        ),
        (
            "align-self-start-does-not-stretch",
            vec![(StyleId::AlignSelf, t("start"))],
            [14., 290., 40., 20.],
        ),
    ];
    for (label, extra, want) in cases {
        let mut card_rows = base();
        card_rows.extend(extra);
        let (placed, frame, x) = place_in_kernel(
            crate::Direction::Ltr,
            &[],
            &card_rows,
            crate::NodeType::View,
            &child_rows,
            None,
            source_at(270.),
        );
        assert_eq!(
            [x, placed.y, frame.width, frame.height],
            want,
            "case {label}"
        );
    }
}

/// With both block insets and default alignment, inline `min-width` / `max-width`
/// constraints (including border-box padding floors) transfer through the
/// preferred `aspect-ratio` when resolving automatic height; authored
/// `align-self="stretch"` keeps the full block room. Checked against Chromium 159.
#[test]
fn dual_block_insets_transfer_inline_min_max_through_aspect_ratio() {
    let t = |s: &'static str| StyleValue::Text(s.into());
    let n = StyleValue::Number;
    let base = || {
        vec![
            (StyleId::Display, t("flex")),
            (StyleId::FlexDirection, t("column")),
            (StyleId::Left, n(14.)),
            (StyleId::AnchorTop, t("anchor(bottom)")),
            (StyleId::Bottom, n(14.)),
            (StyleId::AspectRatio, t("2")),
        ]
    };
    let cases: [SizedCase; 11] = [
        (
            "max-width-100",
            vec![(StyleId::MaxWidth, n(100.))],
            [14., 290., 100., 50.],
        ),
        (
            "min-width-800",
            vec![(StyleId::MinWidth, n(800.))],
            [14., 290., 800., 400.],
        ),
        (
            "min-beats-max-width",
            vec![(StyleId::MinWidth, n(200.)), (StyleId::MaxWidth, n(100.))],
            [14., 290., 200., 100.],
        ),
        (
            "own-min-height-beats-transferred-max",
            vec![(StyleId::MaxWidth, n(100.)), (StyleId::MinHeight, n(80.))],
            [14., 290., 100., 80.],
        ),
        (
            "own-max-height-caps-transferred-min",
            vec![(StyleId::MinWidth, n(800.)), (StyleId::MaxHeight, n(200.))],
            [14., 290., 800., 200.],
        ),
        (
            "border-box-padding-max-width",
            vec![
                (StyleId::MaxWidth, n(100.)),
                (StyleId::BoxSizing, t("border-box")),
                (StyleId::PaddingTop, n(10.)),
                (StyleId::PaddingRight, n(10.)),
                (StyleId::PaddingBottom, n(10.)),
                (StyleId::PaddingLeft, n(10.)),
            ],
            [14., 290., 100., 50.],
        ),
        (
            "content-box-padding-max-width",
            vec![
                (StyleId::MaxWidth, n(100.)),
                (StyleId::PaddingTop, n(10.)),
                (StyleId::PaddingRight, n(10.)),
                (StyleId::PaddingBottom, n(10.)),
                (StyleId::PaddingLeft, n(10.)),
            ],
            [14., 290., 120., 70.],
        ),
        (
            "auto-fallback-content-ratio-asym-padding",
            vec![
                (StyleId::AspectRatio, t("auto 2")),
                (StyleId::MaxWidth, n(100.)),
                (StyleId::BoxSizing, t("border-box")),
                (StyleId::PaddingTop, n(20.)),
                (StyleId::PaddingRight, n(10.)),
                (StyleId::PaddingBottom, n(20.)),
                (StyleId::PaddingLeft, n(10.)),
            ],
            [14., 290., 100., 80.],
        ),
        (
            "border-box-padding-floors-max-width-transfer",
            vec![
                (StyleId::MaxWidth, n(30.)),
                (StyleId::BoxSizing, t("border-box")),
                (StyleId::PaddingLeft, n(20.)),
                (StyleId::PaddingRight, n(20.)),
            ],
            [14., 290., 40., 20.],
        ),
        (
            "align-self-stretch-ignores-transferred-max-width",
            vec![
                (StyleId::MaxWidth, n(100.)),
                (StyleId::AlignSelf, t("stretch")),
            ],
            [14., 290., 100., 296.],
        ),
        (
            "min-content-min-width-transfers-the-stretched-height",
            vec![
                (StyleId::Width, n(100.)),
                (StyleId::MinWidth, t("min-content")),
            ],
            [14., 290., 592., 296.],
        ),
    ];
    for (label, extra, want) in cases {
        let mut card_rows = base();
        card_rows.extend(extra);
        let (placed, frame, x) = place_in_kernel(
            crate::Direction::Ltr,
            &[],
            &card_rows,
            crate::NodeType::View,
            &[],
            None,
            source_at(270.),
        );
        assert_eq!(
            [x, placed.y, frame.width, frame.height],
            want,
            "case {label}"
        );
    }
}

/// Between two block insets (`top="anchor(bottom)" bottom=14`), a replaced
/// element popover (`image`) preserves its intrinsic size under default
/// alignment (`align-self: normal`) and stretches only under authored
/// `align-self="stretch"`. Checked against Chromium 159.
#[test]
fn replaced_popover_keeps_intrinsic_size_unless_align_self_stretch() {
    use crate::{Kernel, NodeType, Offer, Op, PropId};
    let t = |s: &'static str| StyleValue::Text(s.into());
    let n = StyleValue::Number;
    let cases: [SizedCase; 7] = [
        ("default", vec![], [14., 290., 120., 60.]),
        (
            "dual-inline-default",
            vec![(StyleId::Right, n(14.))],
            [14., 290., 120., 60.],
        ),
        (
            "align-self-stretch",
            vec![(StyleId::AlignSelf, t("stretch"))],
            [14., 290., 592., 296.],
        ),
        (
            "stretch-with-max-width",
            vec![
                (StyleId::AlignSelf, t("stretch")),
                (StyleId::MaxWidth, n(100.)),
            ],
            [14., 290., 100., 296.],
        ),
        (
            "stretch-with-definite-width",
            vec![
                (StyleId::AlignSelf, t("stretch")),
                (StyleId::Width, n(200.)),
            ],
            [14., 290., 200., 296.],
        ),
        (
            "definite-width-default",
            vec![(StyleId::Width, n(200.))],
            [14., 290., 200., 100.],
        ),
        (
            "max-height-default",
            vec![(StyleId::MaxHeight, n(40.))],
            [14., 290., 80., 40.],
        ),
    ];
    for (label, extra, want) in cases {
        let mut p = StyleProps::default();
        for (row, value) in [
            (StyleId::Left, n(14.)),
            (StyleId::AnchorTop, t("anchor(bottom)")),
            (StyleId::Bottom, n(14.)),
        ]
        .into_iter()
        .chain(extra)
        {
            p.set_dynamic(row, &value).unwrap();
            p.written.set(row);
        }
        let mut k = Kernel::with_monospace();
        let ops = [
            Op::CreateView {
                id: 1,
                node_type: NodeType::View,
            },
            Op::CreateView {
                id: 2,
                node_type: NodeType::Image,
            },
            Op::SetStyle {
                id: 2,
                patch: Box::new(p),
            },
            Op::SetProp {
                id: 2,
                prop: PropId::Popover,
                value: "manual".into(),
            },
            Op::SetChildren {
                id: 1,
                children: vec![2],
            },
            Op::AttachRoot { id: 1 },
        ];
        k.apply_document(0, 1, &ops, Some(("en", crate::Direction::Ltr)))
            .unwrap();
        k.set_intrinsic_size(2, Some((120., 60.))).unwrap();
        let offer = Offer::definite(VIEWPORT.0, VIEWPORT.1);
        k.measure_dialog(2, true);
        k.compute_layout(1, offer).unwrap();
        let style = k.node(2).unwrap().style.clone();
        let env = k.env_of(2);
        let placed = place(&style, &env, source_at(270.), VIEWPORT, false, |block| {
            k.measure_block(2, block)
        })
        .unwrap()
        .unwrap();
        k.set_host_block(2, Some(placed.block)).unwrap();
        k.compute_layout(1, offer).unwrap();
        let frame = k.node(2).unwrap().frame;
        let x = k.viewport_origin(2, VIEWPORT).unwrap().0;
        assert_eq!(
            [x, placed.y, frame.width, frame.height],
            want,
            "image case {label}"
        );
    }
}

/// A card's content keyword height is the one its ratio gives the width its
/// inline insets leave, and `flip-block` weighs that height (Chromium 159:
/// `[14, 354, 372, 186]`, above a source at `y = 540`, not its 40 × 20 child).
#[test]
fn keyword_height_takes_the_ratio_of_the_inset_width_and_flips() {
    let t = |s: &'static str| StyleValue::Text(s.into());
    let n = StyleValue::Number;
    let card_rows = [
        (StyleId::Display, t("flex")),
        (StyleId::FlexDirection, t("column")),
        (StyleId::Left, n(14.)),
        (StyleId::Right, n(14.)),
        (StyleId::AnchorTop, t("anchor(bottom)")),
        (StyleId::Height, t("fit-content")),
        (StyleId::AspectRatio, t("2")),
        (StyleId::PositionTryFallbacks, t("flip-block")),
    ];
    let child_rows = [
        (StyleId::Width, n(40.)),
        (StyleId::Height, n(20.)),
        (StyleId::FlexShrink, n(0.)),
    ];
    let (placed, frame, x) = place_in_kernel(
        crate::Direction::Ltr,
        &[],
        &card_rows,
        crate::NodeType::View,
        &child_rows,
        None,
        source_at(540.),
    );
    assert_eq!(
        [x, placed.y, frame.width, frame.height],
        [14., 354., 372., 186.]
    );
    assert!(placed.flipped, "a 186 px card has no room below the source");
}

#[path = "anchor_room_tests.rs"]
mod room;
