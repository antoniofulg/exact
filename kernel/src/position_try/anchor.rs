//! Viewport block insets that query a popover's implicit anchor (LLP 1021 D2).
use super::BlockTactic;
use crate::{
    AlignSelf, BlockAxis, BlockMeasure, Dimension, Env, HostBlock, PositionArea, StyleId,
    StyleProps, StyleValue,
};
use cssparser::{Parser, Token};

/// Diagnostic prefix for a bound inset that names the literal-only `anchor()` function.
pub const BOUND_ANCHOR: &str = "popover-anchor-inset: anchor() requires a literal inset";

/// Whether a CSS value contains an `anchor(...)` function token (ignoring comments,
/// strings, and dimensions while honoring CSS case-insensitivity and escapes).
pub fn names_anchor(mut text: &str) -> bool {
    let mut parser = Parser::new(text);
    // Bounded by text length: each block descent strictly advances `text`.
    while let Ok(token) = parser.next() {
        match token {
            Token::Function(name) if name.eq_ignore_ascii_case("anchor") => return true,
            Token::Function(_)
            | Token::ParenthesisBlock
            | Token::SquareBracketBlock
            | Token::CurlyBracketBlock => {
                let next = parser.position().byte_index();
                debug_assert!(next > 0 && next <= text.len());
                text = &text[next..];
                parser = Parser::new(text);
            }
            _ => {}
        }
    }
    false
}

/// Whether a plain inset row received an `anchor()` query reserved for literal anchor rows.
pub fn refuses_bound(row: StyleId, text: &str) -> bool {
    matches!(
        row,
        StyleId::Top | StyleId::Right | StyleId::Bottom | StyleId::Left
    ) && names_anchor(text)
}

/// Whether `value` is a single plain length, `auto`, or CSS clear accepted by `row`.
pub fn plain_inset(row: StyleId, value: &StyleValue<'_>) -> bool {
    debug_assert!(matches!(
        row,
        StyleId::Top | StyleId::Right | StyleId::Bottom | StyleId::Left
    ));
    let measured = crate::style::theme::measured(row, value);
    let value = measured.as_ref().unwrap_or(value);
    match value {
        StyleValue::Number(_) | StyleValue::Auto => {}
        StyleValue::Text(text) => {
            if value.unsets(row) || text.trim().eq_ignore_ascii_case("auto") {
                return true;
            }
            let mut parser = Parser::new(text);
            if !matches!(
                parser.next(),
                Ok(Token::Number { .. } | Token::Dimension { .. } | Token::Ident(_))
            ) || !parser.is_exhausted()
            {
                return false;
            }
        }
        _ => return false,
    }
    StyleProps::default().set_dynamic(row, value).is_ok()
}

/// A literal inset containing one physical block-axis anchor query.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnchorInset {
    /// `anchor(top)` — the anchor's top edge.
    #[default]
    Top,
    /// `anchor(center)` — halfway between the anchor's top and bottom edges.
    Center,
    /// `anchor(bottom)` — the anchor's bottom edge.
    Bottom,
}

impl AnchorInset {
    /// Parse a single CSS `anchor(top | center | bottom)` function token.
    /// Rejects unclosed delimiters, fallbacks, calculations, percentages, and
    /// inline or logical sides.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parser = Parser::new(text);
        let Token::Function(name) = parser.next().ok()? else {
            return None;
        };
        if !name.eq_ignore_ascii_case("anchor") {
            return None;
        }
        let mut inner_end = 0;
        let side = parser
            .parse_nested_block(|inner| -> Result<Self, cssparser::ParseError<()>> {
                let side = match inner.next()? {
                    Token::Ident(word) if word.eq_ignore_ascii_case("top") => Self::Top,
                    Token::Ident(word) if word.eq_ignore_ascii_case("center") => Self::Center,
                    Token::Ident(word) if word.eq_ignore_ascii_case("bottom") => Self::Bottom,
                    _ => return Err(inner.new_error_for_next_token()),
                };
                inner.expect_exhausted()?;
                inner.skip_whitespace();
                inner_end = inner.position().byte_index();
                Ok(side)
            })
            .ok()?;
        // CSS Syntax closes an unclosed function at EOF; require an explicit `)`
        // so serialized CSS cannot swallow following declarations.
        if text.as_bytes().get(inner_end) != Some(&b')') || !parser.is_exhausted() {
            return None;
        }
        Some(side)
    }

    /// Canonical CSS spelling for a browser with implicit-anchor support.
    pub fn css(&self) -> &'static str {
        match self {
            Self::Top => "anchor(top)",
            Self::Center => "anchor(center)",
            Self::Bottom => "anchor(bottom)",
        }
    }
}

/// Whether literal block anchor insets own a popover's placement.
pub fn uses_anchor(style: &StyleProps) -> bool {
    style.mask.has(StyleId::AnchorTop) || style.mask.has(StyleId::AnchorBottom)
}

/// Whether `style` is, at open, a painted block-`anchor()` card (LLP 1021 D2).
pub fn card_form(style: &StyleProps, env: &Env) -> bool {
    let s = style.env_resolved(env);
    s.position_area == PositionArea::None && uses_anchor(&s)
}

#[derive(Clone, Copy)]
enum SideInset {
    Auto,
    Plain(f32),
    Anchor(AnchorInset),
}

/// Block-axis placement for a [`card_form`] popover (CSS Anchor Positioning §5):
/// viewport `y`, chosen `flip-block` state, and the `HostBlock` to retain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockPlacement {
    /// Border-box viewport `y`.
    pub y: f32,
    /// Whether `flip-block` is active.
    pub flipped: bool,
    /// The card's block: `BlockAxis::Inset` down when both block insets
    /// resolve, otherwise `BlockAxis::Region` of the viewport, so an automatic
    /// height is its content's even past the viewport, as CSS sizes it.
    pub block: HostBlock,
}

/// Measure and place a [`card_form`] card on the block axis (CSS Anchor Positioning §5).
/// Resolves single or paired block insets before measuring so an opposite plain
/// inset (e.g. `top="anchor(bottom)" bottom=14`) sizes an automatic height,
/// reflects `align-self` on `flip-block`, and keeps percentage bases on `viewport.1`.
pub fn place<E>(
    style: &StyleProps,
    env: &Env,
    source: Option<(f32, f32, f32, f32)>,
    viewport: (f32, f32),
    flipped: bool,
    mut measure: impl FnMut(HostBlock) -> Result<BlockMeasure, E>,
) -> Result<Option<BlockPlacement>, E> {
    let s = &*style.env_resolved(env);
    if s.position_area != PositionArea::None || !uses_anchor(s) {
        return Ok(None);
    }
    let ok = |v: f32| v.is_finite() && v >= 0.0;
    debug_assert!(ok(viewport.0) && ok(viewport.1));
    debug_assert!(source.is_none_or(|r| r.1.is_finite() && ok(r.3)));
    let raw_top = if s.mask.has(StyleId::AnchorTop) {
        SideInset::Anchor(s.anchor_top)
    } else if s.top.resolve(env) != Dimension::Auto {
        SideInset::Plain(s.top.at_basis(env, viewport.1))
    } else {
        SideInset::Auto
    };
    let raw_bot = if s.mask.has(StyleId::AnchorBottom) {
        SideInset::Anchor(s.anchor_bottom)
    } else if s.bottom.resolve(env) != Dimension::Auto {
        SideInset::Plain(s.bottom.at_basis(env, viewport.1))
    } else {
        SideInset::Auto
    };
    let at = |d: &Dimension| d.at_basis(env, viewport.0);
    let len = |d: &Dimension| (d.resolve(env) != Dimension::Auto).then(|| at(d));
    let (mt_raw, mb_raw) = (at(&s.margin_top), at(&s.margin_bottom));
    let (mt_is_auto, mb_is_auto) = (
        s.margin_top.resolve(env) == Dimension::Auto,
        s.margin_bottom.resolve(env) == Dimension::Auto,
    );
    let (l, r) = (len(&s.left), len(&s.right));
    let (ml, mr) = (len(&s.margin_left), len(&s.margin_right));
    let flips = (s.position_try_fallbacks.0.iter()).any(|f| *f == ["flip-block"]);
    let flipped = flipped && flips;
    let fit =
        |a: f32, b: f32, sc: f32| a <= b + 4. * f32::EPSILON * sc.max(a.abs()).max(b.abs()).max(1.);
    let side = |inset: SideInset, on_bottom: bool, flip: bool| match inset {
        SideInset::Auto => None,
        SideInset::Plain(v) => Some(v),
        SideInset::Anchor(edge) => {
            let (_, sy, _, sh) = source?;
            let frac = [0., 0.5, 1.][edge as usize];
            let pos = sy + sh * if flip { 1. - frac } else { frac };
            Some(if on_bottom { viewport.1 - pos } else { pos })
        }
    };
    let mut eval = |flip: bool| -> Result<(BlockPlacement, bool, bool), E> {
        let (top_in, bot_in) = if flip {
            (side(raw_bot, false, true), side(raw_top, true, true))
        } else {
            (side(raw_top, false, false), side(raw_bot, true, false))
        };
        let tactic = if flip {
            BlockTactic::from_sides([2, 1, 0, 3]).expect("flip-block tactic")
        } else {
            BlockTactic::default()
        };
        let dual = top_in.zip(bot_in);
        let block = HostBlock {
            tactic,
            width: BlockAxis::Fit(viewport.0),
            height: match dual {
                Some((t, b)) => BlockAxis::Inset(viewport.1, (viewport.1 - t - b).max(0.0)),
                None => BlockAxis::Region(viewport.1),
            },
        };
        let size = measure(block)?.border;
        debug_assert!(ok(size.0) && ok(size.1));
        // Between two insets an `auto` margin takes the difference (CSS 2.1 §10.3.7).
        let room_x = viewport.0 - l.unwrap_or(0.) - r.unwrap_or(0.);
        let auto_mx = l.and(r).is_some() && ml.and(mr).is_none();
        let outer_x = (!auto_mx).then_some(ml.unwrap_or(0.) + size.0 + mr.unwrap_or(0.));
        let inline_fits = fit(outer_x.unwrap_or(0.), room_x, viewport.0);
        let (mt, mb) = if flip {
            (mb_raw, mt_raw)
        } else {
            (mt_raw, mb_raw)
        };
        let (mt_auto, mb_auto) = if flip {
            (mb_is_auto, mt_is_auto)
        } else {
            (mt_is_auto, mb_is_auto)
        };
        let (mt_u, mb_u) = (if mt_auto { 0. } else { mt }, if mb_auto { 0. } else { mb });
        let align = match (s.align_self, flip) {
            (AlignSelf::Start, true) => AlignSelf::End,
            (AlignSelf::End, true) => AlignSelf::Start,
            (AlignSelf::FlexStart, true) => AlignSelf::FlexEnd,
            (AlignSelf::FlexEnd, true) => AlignSelf::FlexStart,
            (AlignSelf::SelfStart, true) => AlignSelf::SelfEnd,
            (AlignSelf::SelfEnd, true) => AlignSelf::SelfStart,
            (other, _) => other,
        };
        let (y, block_fits) = match (top_in, bot_in) {
            (Some(t), Some(b)) => {
                let (imcb_top, imcb_bot_raw) = (t, viewport.1 - b);
                // CSS Position 3 §4.1: floor a negative IMCB height to 0 at
                // `imcb_top` for alignment and auto margins, while keeping
                // `imcb_bot_raw` for overflow fit.
                let imcb_bot = imcb_bot_raw.max(imcb_top);
                let imcb_h = imcb_bot - imcb_top;
                let y = if mt_auto && mb_auto {
                    imcb_top + (imcb_h - size.1) / 2.
                } else if mt_auto {
                    imcb_bot - mb_u - size.1
                } else if mb_auto {
                    imcb_top + mt_u
                } else {
                    match align {
                        AlignSelf::End | AlignSelf::FlexEnd | AlignSelf::SelfEnd => {
                            imcb_bot - mb_u - size.1
                        }
                        AlignSelf::Center => imcb_top + mt_u + (imcb_h - mt_u - mb_u - size.1) / 2.,
                        _ => imcb_top + mt_u,
                    }
                };
                // CSS 2.1 §10.6.4 & CSS Anchor Positioning §5: an `auto` margin
                // between two block insets absorbs any negative free space so
                // the margin box matches `[imcb_top, imcb_bot_raw]`.
                let fits = if mt_auto || mb_auto {
                    fit(imcb_top, imcb_bot_raw, viewport.1)
                } else {
                    fit(imcb_top, y - mt_u, viewport.1)
                        && fit(y + size.1 + mb_u, imcb_bot_raw, viewport.1)
                };
                // CSS Position 3 §4.4, default overflow alignment: a margin box
                // an authored `align-self` overflows its IMCB with shifts to
                // overflow the viewport no more than the IMCB does, its start
                // edge winning; `normal` and `auto` margins stay unshifted.
                let shifts = !(mt_auto || mb_auto) && align != AlignSelf::Auto;
                let y = match shifts {
                    true => (y.min(imcb_bot.max(viewport.1) - mb_u - size.1))
                        .max(imcb_top.min(0.) + mt_u),
                    false => y,
                };
                (y, fits)
            }
            (Some(t), None) => {
                let y = t + mt_u;
                (y, fit(y + size.1 + mb_u, viewport.1, viewport.1))
            }
            (None, Some(b)) => {
                let y = viewport.1 - b - mb_u - size.1;
                (y, fit(0., y - mt_u, viewport.1))
            }
            (None, None) => (mt_u, true),
        };
        debug_assert!(y.is_finite());
        Ok((
            BlockPlacement {
                y,
                flipped: flip,
                block,
            },
            inline_fits,
            block_fits,
        ))
    };
    let (cur, cur_inline, cur_block) = eval(flipped)?;
    if source.is_none() || !flips || (cur_inline && cur_block) {
        return Ok(Some(cur));
    }
    // Without both block insets the other side measures the same width, so
    // it cannot fit across either.
    if !cur_inline && !matches!(cur.block.height, BlockAxis::Inset(..)) {
        return Ok(Some(cur));
    }
    let (alt, alt_inline, alt_block) = eval(!flipped)?;
    Ok(Some(if alt_inline && alt_block { alt } else { cur }))
}

/// Viewport `y` and flip state of a [`card_form`] card at a fixed measured `size`.
pub fn place_block(
    style: &StyleProps,
    env: &Env,
    source: Option<(f32, f32, f32, f32)>,
    size: (f32, f32),
    viewport: (f32, f32),
    flipped: bool,
) -> Option<(f32, bool)> {
    place(style, env, source, viewport, flipped, |_| {
        Ok::<_, std::convert::Infallible>(BlockMeasure {
            border: size,
            used: size,
            ..Default::default()
        })
    })
    .unwrap()
    .map(|p| (p.y, p.flipped))
}

#[cfg(test)]
#[path = "anchor_tests.rs"]
mod tests;
