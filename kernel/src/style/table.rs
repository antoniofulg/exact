//! What HTML's UA sheet gives a table's and a description list's elements,
//! as layout, where the kernel lays them out (LLP 1153 D7.3): a native host.
//! The web's browser has the sheet itself, and the plan carries none of it.
//!
//! **The declared deviation (LLP 1153 D7.3).** A table here is a grid, not
//! CSS 2.1 §17.5's table. `layout/table.rs` places its cells where HTML's
//! table-forming algorithm puts them (HTML §4.9.12) and makes each column an
//! `auto` grid track; the table is as wide as its columns, as an auto-width
//! table is. What differs from §17.5.2.2's automatic table layout is how
//! width is shared among columns: a grid shares it equally among its `auto`
//! tracks, where the browser shares it in proportion to the columns' widths.
//! So a spanning cell wider than the columns it spans, over columns of
//! unequal widths, and a table narrower than its content, whose columns
//! fall between their least and their widest, have columns of other widths
//! than the browser's: on 2026-10-30, 55 and 35 px where Chrome's were 55.70
//! and 34.30, and 57 and 57 where Chrome's were 50 and 64 (conformance
//! fixture `table-widths`). Columns that fit their content, spans over
//! columns of equal widths, row spans, captions and rows are the browser's
//! to 0.5 px (fixture `table`).

use crate::arena::NodeArena;
use crate::generated::{Display, NodeType, PropId, StyleId, VerticalAlign};
use crate::style::sides::Pair;
use crate::style::{cells, Dimension};
use taffy::prelude::{auto, length, zero, Rect};

/// HTML's UA `border-spacing: 2px`: between neighbouring cells, and between
/// the outer cells and the table's padding edge (CSS 2.1 §17.6.1).
pub(crate) const SPACING: f32 = 2.0;

/// A table's `border-spacing`, its own else the UA sheet's, across and
/// down: under a terminal's space rule, whole columns and rows
/// ([`cells::gap`]), as every other gap is.
pub(crate) fn spacing(style: &crate::StyleProps, env: &crate::Env) -> (f32, f32) {
    let px = if style.mask.has(StyleId::BorderSpacing) {
        style.rare.border_spacing.max(0.0)
    } else {
        SPACING
    };
    (
        cells::gap(env, px, cells::COLUMN),
        cells::gap(env, px, cells::ROW),
    )
}

/// A column header in an authored header group.
pub(crate) fn column_header(arena: &NodeArena, slot: u32) -> bool {
    let props = arena.props(slot);
    props.str(PropId::SemanticTag) == Some("th")
        && props.str(PropId::Scope) != Some("row")
        && arena
            .parent(slot)
            .and_then(|row| arena.parent(row))
            .is_some_and(|group| arena.props(group).str(PropId::SemanticTag) == Some("thead"))
}

/// HTML's UA padding of a `th` and a `td`, on each side where none is said.
const CELL_PADDING: f32 = 1.0;

/// What a node is to its table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Table,
    Caption,
    /// `thead`, `tbody` or `tfoot`.
    Group,
    Row,
    /// `th` or `td`.
    Cell,
}

impl Part {
    pub(crate) fn of(arena: &NodeArena, slot: u32) -> Option<Part> {
        if arena.node_type(slot) != NodeType::View {
            return None;
        }
        Some(match arena.props(slot).str(PropId::SemanticTag)? {
            "table" => Part::Table,
            "caption" => Part::Caption,
            "thead" | "tbody" | "tfoot" => Part::Group,
            "tr" => Part::Row,
            "th" | "td" => Part::Cell,
            _ => return None,
        })
    }
}

/// Whether `table` lays out as a table: CSS's `display: table`, which a
/// node whose author said no `display` is. One that says `block`, `flex`
/// or `grid` is that box, as the browser makes it.
pub(crate) fn lays_out(arena: &NodeArena, table: u32) -> bool {
    !arena.style(table).mask.has(StyleId::Display)
}

/// The formatting context of a table, or of a row group or row that is
/// not a table part: a table with an authored `display`, an item of a flex
/// or grid one (blockified before anonymous tables are generated, CSS
/// Flexbox §4, Grid §6), or a part with its own non-`none` `display` in a
/// block one. Inside a table laid out as one, a part's `display` is not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Context {
    Table,
    Block,
    Items,
}

pub(crate) fn context(arena: &NodeArena, slot: u32) -> Option<Context> {
    let own = || {
        if matches!(arena.style(slot).display, Display::Flex | Display::Grid) {
            Context::Items
        } else {
            Context::Block
        }
    };
    match Part::of(arena, slot)? {
        Part::Table if lays_out(arena, slot) => Some(Context::Table),
        Part::Table => Some(own()),
        Part::Group | Part::Row => match context(arena, arena.parent(slot)?)? {
            Context::Items => Some(own()),
            Context::Block
                if arena.style(slot).mask.has(StyleId::Display)
                    && arena.style(slot).display != Display::None =>
            {
                Some(own())
            }
            _ => None,
        },
        _ => None,
    }
}

/// Anonymous tables inherit the table's cell spacing, including inside a
/// blockified row group or row.
pub(crate) fn grid_spacing(arena: &NodeArena, slot: u32) -> (f32, f32) {
    let mut at = slot;
    while Part::of(arena, at) != Some(Part::Table)
        && !arena.style(at).mask.has(StyleId::BorderSpacing)
    {
        let Some(parent) = arena.parent(at) else {
            break;
        };
        at = parent;
    }
    spacing(arena.style(at), &arena.env_of(at))
}

/// The grid owner that lays `slot` out, when `slot` is a
/// part standing where HTML's content model puts it: a caption or row group
/// in the table, a row in it or in its row group, a cell in such a row. A
/// block table uses an anonymous table; a flex or grid table's blockified
/// row groups and rows each own their anonymous table (`layout/table.rs`).
pub(crate) fn table_of(arena: &NodeArena, slot: u32) -> Option<u32> {
    if context(arena, slot).is_some() {
        return None;
    }
    let parent = arena.parent(slot)?;
    let table = match (Part::of(arena, slot)?, Part::of(arena, parent)?) {
        (Part::Caption | Part::Group | Part::Row, Part::Table) => {
            (context(arena, parent) != Some(Context::Items)).then_some(parent)?
        }
        (Part::Row, Part::Group) if context(arena, parent) == Some(Context::Block) => parent,
        (Part::Row, Part::Group) if context(arena, parent) == Some(Context::Items) => return None,
        (Part::Row, Part::Group) => {
            let table = arena.parent(parent)?;
            (Part::of(arena, table) == Some(Part::Table)).then_some(table)?
        }
        (Part::Cell, Part::Row) if context(arena, parent) == Some(Context::Block) => parent,
        (Part::Cell, Part::Row) => return table_of(arena, parent),
        _ => return None,
    };
    Some(table)
}

/// Whether `slot` lays out in a non-scrollport table formatting context
/// (`table` without an authored `display`, or a row group, row or cell placed
/// by a table or anonymous table; `caption` and blockified parts are `false`).
pub(crate) fn is_table_box(arena: &NodeArena, slot: u32) -> bool {
    match Part::of(arena, slot) {
        Some(Part::Table) => lays_out(arena, slot),
        Some(Part::Group | Part::Row | Part::Cell) => table_of(arena, slot).is_some(),
        Some(Part::Caption) | None => false,
    }
}

/// The UA sheet's layout for `slot`, over its authored rows in `s`; the
/// grid placement is `layout/table.rs`'s, which only the table's tree knows.
pub(crate) fn apply(arena: &NodeArena, slot: u32, s: &mut taffy::style::Style) {
    let style = arena.style(slot);
    let Some(part) = Part::of(arena, slot) else {
        return;
    };
    let table = match part {
        Part::Table => lays_out(arena, slot).then_some(slot),
        _ => table_of(arena, slot),
    };
    let env = &*arena.env_of(slot);
    // Its sides as its direction places them (`StyleProps::physical`), as
    // this pass sets them after layout's own placement of the pairs.
    let direction = |slot| arena.computed_source(slot, StyleId::Direction).direction;
    let sides = style.physical_rows(Pair::Padding, direction(slot));
    let Some(table) = table else {
        // The UA sheet's `td, th` padding has no context: a cell that is a
        // block or an item keeps it (Chrome).
        if part == Part::Cell {
            cell_padding(style, sides, env, s);
        }
        return;
    };
    match part {
        Part::Table => {
            s.display = taffy::style::Display::Grid;
            // Shrink-to-fit in block flow, as an auto-width table is.
            s.item_is_table = true;
            // HTML's UA sheet: `box-sizing: border-box`, so a width holds
            // the spacing at the table's edges.
            if !style.mask.has(StyleId::BoxSizing) {
                s.box_sizing = taffy::style::BoxSizing::BorderBox;
            }
            // Under a terminal's space rule each in whole cells on its
            // axis, as `StyleProps::lower` takes every padding and gap.
            let (across, down) = spacing(style, env);
            let padding =
                |side: &Dimension, cell, added| side.spaced(env, cell).floor_lp(env, added);
            let [left, right] = style.physical(Pair::Padding, direction(slot));
            s.padding = Rect {
                left: padding(left, cells::COLUMN, across),
                right: padding(right, cells::COLUMN, across),
                top: padding(&style.padding_top, cells::ROW, down),
                bottom: padding(&style.padding_bottom, cells::ROW, down),
            };
            s.gap = taffy::geometry::Size {
                width: length(across),
                height: length(down),
            };
            // A height is the table's least: its rows grow to fill it, and
            // content taller than it makes it taller (CSS 2.2 §17.5.3).
            if let Some(floor) = floor(style, env, StyleId::Height, StyleId::MinHeight) {
                s.min_size.height = floor.into();
                s.size.height = auto();
            }
        }
        Part::Caption => {
            // Above the rows, from the table's padding box: outside its
            // spacing and padding, as CSS's caption is outside the table box,
            // but inside a border the table has, where CSS's is outside it
            // too. An authored margin is from that box's edge, as CSS's is
            // from the table's.
            let t = arena.style(table);
            let padded = lays_out(arena, table);
            // The table's lengths in the table's environment, the caption's
            // margins in its own (LLP 1123 D9)
            let table_env = &*arena.env_of(table);
            let (spacing, _) = spacing(t, table_env);
            let inset = |d: Dimension| match d.spaced(table_env, cells::COLUMN).resolve(table_env) {
                Dimension::Points(v) if padded => v.max(0.0) + spacing,
                _ => spacing,
            };
            let [left, right] = t.physical(Pair::Padding, direction(table));
            let (left, right) = (inset(left.clone()), inset(right.clone()));
            // A margin as a percentage and points. CSS takes the percentage
            // of the table's width, the engine of the grid area, `left +
            // right` narrower, so `from` adds the difference and takes off
            // the inset. Unsaid, it is 0; one no such pair holds (a
            // comparison, `env()`) stays as written.
            let said = |side: StyleId, d: Dimension| match d.resolve(env) {
                _ if !style.mask.has(side) => Some((0.0, 0.0)),
                Dimension::Points(v) => Some((0.0, v)),
                Dimension::Percent(p) => Some((p, 0.0)),
                Dimension::Calc(p, v) => Some((p, v)),
                _ => None,
            };
            let from = |(p, v): (f32, f32), at: f32| {
                Dimension::Calc(p, v + p / 100.0 * (left + right) - at).to_lpa(env)
            };
            let [on_left, on_right] = style.physical_rows(Pair::Margin, direction(slot));
            let [margin_left, margin_right] = style.physical(Pair::Margin, direction(slot));
            let start = said(on_left, margin_left.spaced(env, cells::COLUMN));
            let end = said(on_right, margin_right.spaced(env, cells::COLUMN));
            let above = said(StyleId::MarginTop, style.margin_top.spaced(env, cells::ROW));
            let below = said(
                StyleId::MarginBottom,
                style.margin_bottom.spaced(env, cells::ROW),
            );
            if let Some(m) = start {
                s.margin.left = from(m, left);
            }
            if let Some(m) = end {
                s.margin.right = from(m, right);
            }
            if let Some(m) = above {
                s.margin.top = from(m, inset(t.padding_top.clone()));
            }
            if let Some(m) = below {
                s.margin.bottom = from(m, 0.0);
            }
            // Unsized, it is as wide as that box less its margins and asks the
            // columns for none of its width, so a long caption wraps where
            // CSS's does.
            let sized = [StyleId::Width, StyleId::MinWidth, StyleId::MaxWidth];
            if !sized.iter().any(|id| style.mask.has(*id)) {
                let (sp, sv) = start.unwrap_or_default();
                let (ep, ev) = end.unwrap_or_default();
                let share = 100.0 - sp - ep;
                let wider = (left + right) * share / 100.0 - sv - ev;
                s.size.width = length(0.0);
                s.min_size.width = Dimension::Calc(share, wider).floor_taffy(env);
            }
        }
        Part::Group | Part::Row => {
            // No padding, margin or border (CSS 2.1 §17.5.3, §17.6.1), no
            // overflow of its own; a height is the row's least.
            s.padding = zero();
            s.margin = zero();
            s.border = zero();
            s.overflow.x = taffy::style::Overflow::Visible;
            s.overflow.y = taffy::style::Overflow::Visible;
            least(style, env, s);
        }
        Part::Cell => {
            s.margin = zero();
            cell_padding(style, sides, env, s);
            least(style, env, s);
            if let Some((width, height)) =
                arena.intrinsic(slot).filter(|_| column_header(arena, slot))
            {
                // AppKit measured the entire header cell, including its text insets.
                // A drag can make it narrower; the native header truncates the title.
                if !style.mask.has(StyleId::Width)
                    && !style.mask.has(StyleId::MinWidth)
                    && !arena.table_column_widths.contains_key(&slot)
                {
                    s.min_size.width = length(width);
                }
                if !style.mask.has(StyleId::Height) && !style.mask.has(StyleId::MinHeight) {
                    s.min_size.height = length(height);
                }
                for (id, edge) in [
                    (sides[0], &mut s.padding.left),
                    (sides[1], &mut s.padding.right),
                    (StyleId::PaddingTop, &mut s.padding.top),
                    (StyleId::PaddingBottom, &mut s.padding.bottom),
                ] {
                    if !style.mask.has(id) {
                        *edge = zero();
                    }
                }
            }
            // `vertical-align: middle`, the UA's for a cell; any other
            // keyword aligns a cell at its baseline (CSS 2.1 §17.5.4), its
            // first line's at the top of the cell's content.
            if s.display == taffy::style::Display::Block {
                use taffy::style::AlignContent;
                let said = style.mask.has(StyleId::VerticalAlign);
                s.align_content = match style.rare.vertical_align {
                    VerticalAlign::Middle => AlignContent::SAFE_CENTER,
                    _ if said => AlignContent::START,
                    _ => AlignContent::SAFE_CENTER,
                };
            }
        }
    }
}

/// HTML's UA padding of a `th` or `td`, on each side its author left unsaid;
/// `[left, right]` are the rows that pad its left and right.
fn cell_padding(
    style: &crate::StyleProps,
    [left, right]: [StyleId; 2],
    env: &crate::style::Env,
    s: &mut taffy::style::Style,
) {
    for (id, side, cell) in [
        (left, &mut s.padding.left, cells::COLUMN),
        (right, &mut s.padding.right, cells::COLUMN),
        (StyleId::PaddingTop, &mut s.padding.top, cells::ROW),
        (StyleId::PaddingBottom, &mut s.padding.bottom, cells::ROW),
    ] {
        if !style.mask.has(id) {
            *side = length(cells::gap(env, CELL_PADDING, cell));
        }
    }
}

/// A row's or a cell's width and height are its least (CSS 2.1 §17.5.2.2,
/// §17.5.3): the box fills its grid area, as a cell fills its slot.
fn least(style: &crate::StyleProps, env: &crate::style::Env, s: &mut taffy::style::Style) {
    if let Some(floor) = floor(style, env, StyleId::Width, StyleId::MinWidth) {
        s.min_size.width = floor.into();
        s.size.width = auto();
    } else if matches!(style.min_width, Dimension::Keyword(_)) {
        s.min_size.width = auto();
    }
    if let Some(floor) = floor(style, env, StyleId::Height, StyleId::MinHeight) {
        s.min_size.height = floor.into();
        s.size.height = auto();
    } else if matches!(style.min_height, Dimension::Keyword(_)) {
        s.min_size.height = auto();
    }
    s.align_self = None;
    s.justify_self = None;
}

/// The greater of a size and its minimum, as the minimum the box takes;
/// `None` where the size is unsaid and the minimum stands as it is.
fn floor(
    style: &crate::StyleProps,
    env: &crate::style::Env,
    size: StyleId,
    least: StyleId,
) -> Option<taffy::style::LengthPercentageAuto> {
    // A keyword is `auto` here (LLP 1001.001 D3, "Tables").
    let dimension = |id| {
        match id {
            StyleId::Width => style.width.clone(),
            StyleId::Height => style.height.clone(),
            StyleId::MinWidth => style.min_width.clone(),
            _ => style.min_height.clone(),
        }
        .unless_keyword()
    };
    let (said, least_said) = (dimension(size), dimension(least));
    let greater = match (said.resolve(env), least_said.resolve(env)) {
        (Dimension::Auto, _) => return None,
        (_, Dimension::Auto) => said,
        (Dimension::Points(a), Dimension::Points(b)) => Dimension::Points(a.max(b)),
        // CSS's `max()` of the two as written, which the engine resolves
        // against the box's grid area.
        (a, b) => match (css(a), css(b)) {
            (Some(a), Some(b)) => Dimension::parse_calc(&format!("max({a}, {b})")).unwrap_or(said),
            _ => said,
        },
    };
    Some(greater.floor_lpa(env))
}

/// A length's CSS, where it is one `max()` takes.
fn css(d: Dimension) -> Option<String> {
    Some(match d {
        Dimension::Points(v) => format!("{v}px"),
        Dimension::Percent(p) => format!("{p}%"),
        Dimension::Calc(p, v) => format!("calc({p}% + {v}px)"),
        Dimension::Compare(c) => {
            let mut text = String::new();
            c.css(&mut text);
            text
        }
        _ => return None,
    })
}
