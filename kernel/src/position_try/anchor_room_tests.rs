//! A card's room between its insets past the viewport and around crossed
//! insets, and the content minimum a fallback weighs (Chromium 159).
use super::*;

fn t(text: &'static str) -> StyleValue<'static> {
    StyleValue::Text(text.into())
}

fn frame_of(
    card_rows: &[(StyleId, StyleValue<'_>)],
    child_rows: &[(StyleId, StyleValue<'_>)],
    source: Option<(f32, f32, f32, f32)>,
) -> (BlockPlacement, [f32; 4]) {
    let (placed, frame, x) = place_in_kernel(
        crate::Direction::Ltr,
        &[],
        card_rows,
        crate::NodeType::View,
        child_rows,
        None,
        source,
    );
    (placed, [x, placed.y, frame.width, frame.height])
}

/// Block insets that leave more room than the viewport, as when the source
/// scrolls past an edge, stretch an automatic height across all of it, and a
/// ratio takes the width from that height (Chromium 159).
#[test]
fn room_past_the_viewport_stretches_the_card_past_it() {
    let n = StyleValue::Number;
    let cases: [(&str, Vec<(StyleId, StyleValue<'_>)>, f32, [f32; 4]); 3] = [
        (
            "source scrolled above the viewport",
            vec![
                (StyleId::Left, n(14.)),
                (StyleId::Right, n(14.)),
                (StyleId::AnchorTop, t("anchor(bottom)")),
                (StyleId::Bottom, n(14.)),
            ],
            -50.,
            [14., -30., 372., 616.],
        ),
        (
            "source scrolled below the viewport",
            vec![
                (StyleId::Left, n(14.)),
                (StyleId::Right, n(14.)),
                (StyleId::Top, n(14.)),
                (StyleId::AnchorBottom, t("anchor(top)")),
            ],
            650.,
            [14., 14., 372., 636.],
        ),
        (
            "a ratio takes its width from the room",
            vec![
                (StyleId::Left, n(14.)),
                (StyleId::AnchorTop, t("anchor(bottom)")),
                (StyleId::Bottom, n(14.)),
                (StyleId::AspectRatio, t("2")),
            ],
            -50.,
            [14., -30., 1232., 616.],
        ),
    ];
    for (name, rows, y, want) in cases {
        let (placed, got) = frame_of(&rows, &[], source_at(y));
        assert_eq!(got, want, "{name}");
        assert!(
            matches!(placed.block.height, BlockAxis::Inset(600., room) if room > 600.),
            "{name}: {:?}",
            placed.block
        );
    }
}

/// Between block insets a ratio card's width comes from the room and its
/// height from that width, which content passes as an automatic height's
/// does, so `flip-block` sees that the 40 × 80 content does not fit the
/// 10 px below the source and opens the card above it (Chromium 159: 20 × 10
/// with a scroll container's content, which does not pass it).
#[test]
fn flip_block_weighs_a_ratio_cards_content_between_block_insets() {
    let n = StyleValue::Number;
    let card_rows = [
        (StyleId::Display, t("flex")),
        (StyleId::FlexDirection, t("column")),
        (StyleId::Left, n(14.)),
        (StyleId::AnchorTop, t("anchor(bottom)")),
        (StyleId::Bottom, n(220.)),
        (StyleId::AspectRatio, t("2")),
        (StyleId::PositionTryFallbacks, t("flip-block")),
    ];
    let child_rows = [
        (StyleId::Width, n(40.)),
        (StyleId::Height, n(80.)),
        (StyleId::FlexShrink, n(0.)),
    ];
    let (placed, got) = frame_of(&card_rows, &child_rows, source_at(350.));
    assert_eq!(got, [14., 220., 260., 130.]);
    assert!(placed.flipped, "40 × 80 content overflows the room below");

    let scrolls = [&card_rows[..], &[(StyleId::OverflowY, t("auto"))]].concat();
    let (placed, got) = frame_of(&scrolls, &child_rows, source_at(350.));
    assert_eq!(got, [14., 370., 20., 10.]);
    assert!(!placed.flipped, "a scroll container fits the room below");
}

/// Inline insets that cross leave an empty block at the start inset, which a
/// negative margin widens: the 60 px card overflows the insets on either side,
/// so `flip-block` keeps the first try (Chromium 159: `[150, 560, 60, 80]`).
#[test]
fn crossed_inline_insets_widen_by_a_negative_margin_and_keep_the_first_try() {
    let n = StyleValue::Number;
    let card_rows = [
        (StyleId::Left, n(150.)),
        (StyleId::Right, n(300.)),
        (StyleId::MarginRight, n(-60.)),
        (StyleId::Height, n(80.)),
        (StyleId::AnchorTop, t("anchor(bottom)")),
        (StyleId::PositionTryFallbacks, t("flip-block")),
    ];
    let (placed, got) = frame_of(&card_rows, &[], source_at(540.));
    assert_eq!(got, [150., 560., 60., 80.]);
    assert!(!placed.flipped);
}

/// A ratio card's content keyword minimum or maximum height is the ratio's
/// height from its width, which bounds a definite or stretched height before
/// a fallback weighs it (Chromium 159: `max-height: max-content` caps a
/// 120 px height at 50, which fits below a source 60 px above the bottom;
/// `align-self: stretch` with `max-height: min-content` is 50 px tall; with
/// `min-height: min-content` in 20 px of room it is 50 px and shifts back into
/// the viewport).
#[test]
fn keyword_height_limits_bound_a_ratio_cards_height_by_its_width() {
    let n = StyleValue::Number;
    let base = |rows: &[(StyleId, StyleValue<'static>)]| {
        let mut all = vec![
            (StyleId::Left, n(14.)),
            (StyleId::AnchorTop, t("anchor(bottom)")),
            (StyleId::Width, n(100.)),
            (StyleId::AspectRatio, t("2")),
        ];
        all.extend_from_slice(rows);
        all
    };
    let cases = [
        (
            "max-content caps a definite height",
            base(&[
                (StyleId::Height, n(120.)),
                (StyleId::MaxHeight, t("max-content")),
                (StyleId::PositionTryFallbacks, t("flip-block")),
            ]),
            520.,
            [14., 540., 100., 50.],
        ),
        (
            "min-content caps a stretched height",
            base(&[
                (StyleId::Bottom, n(14.)),
                (StyleId::AlignSelf, t("stretch")),
                (StyleId::MaxHeight, t("min-content")),
            ]),
            270.,
            [14., 290., 100., 50.],
        ),
        (
            "min-content raises a stretched height",
            base(&[
                (StyleId::Bottom, n(14.)),
                (StyleId::AlignSelf, t("stretch")),
                (StyleId::MinHeight, t("min-content")),
            ]),
            546.,
            [14., 550., 100., 50.],
        ),
    ];
    for (name, rows, y, want) in cases {
        let (placed, got) = frame_of(&rows, &[], source_at(y));
        assert_eq!(got, want, "{name}");
        assert!(!placed.flipped, "{name}");
    }
}
