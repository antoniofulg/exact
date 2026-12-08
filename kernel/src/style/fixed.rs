//! `position: fixed` containing blocks (LLP 1083.001).
use crate::arena::NodeArena;
use crate::kernel::BlockAxis;
use crate::layout::LayoutMirror;
use crate::{HostBlock, PositionType, PropId, StyleId, StyleMask, ViewId};

impl PositionType {
    /// Whether this position takes the box out of normal flow (`absolute` or `fixed`).
    pub const fn is_out_of_flow(self) -> bool {
        matches!(self, Self::Absolute | Self::Fixed)
    }
}

/// The containing block of a `position: fixed` node (LLP 1083.001 D2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixedContainingBlock {
    /// The window viewport (initial containing block).
    Viewport,
    /// A host-given containing block (presented sheet, split pane, or route; LLP 1115.002 D8.2).
    Block(ViewId),
    /// A CSS fixed-containing-block ancestor (transform, filter, backdrop-filter, perspective).
    Ancestor(ViewId),
}

/// Whether `slot` establishes a CSS containing block for `position: fixed` descendants
/// (CSS Transforms 1 §2, Filter Effects 1 §3, Backdrop Filter 2).
pub(crate) fn establishes_cb(arena: &NodeArena, slot: u32) -> bool {
    let s = arena.effective_style(slot);
    let m = &s.mask;
    m.has(StyleId::Translate)
        || m.has(StyleId::Scale)
        || m.has(StyleId::Rotate)
        || (m.has(StyleId::Transform) && !s.transform.0.is_empty())
        || (m.has(StyleId::Perspective) && s.perspective > 0.0)
        || (m.has(StyleId::Filter) && !s.filter.is_none())
        || (m.has(StyleId::BackdropFilter) && !s.backdrop_filter.is_none())
        || arena.props(slot).str(PropId::BackgroundMaterial).is_some()
}

/// The containing block of `slot` when it lays out `position: fixed` and is not itself
/// a root or a host-given block.
pub(crate) fn containing_block(arena: &NodeArena, slot: u32) -> Option<FixedContainingBlock> {
    if crate::style::top_layer::layout_position(arena, slot) != PositionType::Fixed
        || arena.is_root(slot)
        || arena.blocks.holds(slot)
    {
        return None;
    }
    let mut at = arena.parent(slot);
    while let Some(ancestor) = at {
        if establishes_cb(arena, ancestor) {
            return Some(FixedContainingBlock::Ancestor(arena.local_id(ancestor)));
        }
        if arena.blocks.holds(ancestor) {
            return Some(FixedContainingBlock::Block(arena.local_id(ancestor)));
        }
        at = arena.parent(ancestor);
    }
    Some(FixedContainingBlock::Viewport)
}

/// Apply fixed-containing-block markers to `s` without allocating `RareStyle` on ordinary boxes.
pub(crate) fn apply(
    arena: &NodeArena,
    slot: u32,
    block: Option<HostBlock>,
    s: &mut taffy::style::Style,
) {
    if establishes_cb(arena, slot) {
        s.rare.fixed_cb = true;
    }
    if let Some(block) = block {
        let fits = |axis: BlockAxis| {
            matches!(
                axis,
                BlockAxis::AtMost(_)
                    | BlockAxis::Fit(_)
                    | BlockAxis::Region(_)
                    | BlockAxis::Content(_)
                    | BlockAxis::Inset(..)
            )
        };
        let fit = [fits(block.width), fits(block.height)];
        if fit[0] || fit[1] {
            s.rare.fixed_viewport_fit = fit;
        }
    }
}

/// Restyle `slot` only when a non-layout paint property flips `establishes_cb`.
pub(crate) fn style_changed(
    arena: &mut NodeArena,
    layout: &mut dyn LayoutMirror,
    slot: u32,
    mask: &StyleMask,
) -> bool {
    let touches = mask.has(StyleId::Translate)
        || mask.has(StyleId::Scale)
        || mask.has(StyleId::Rotate)
        || mask.has(StyleId::Transform)
        || mask.has(StyleId::Perspective)
        || mask.has(StyleId::Filter)
        || mask.has(StyleId::BackdropFilter);
    if !touches {
        return false;
    }
    sync_cb(arena, layout, slot)
}

/// Restyle `slot` when `backgroundMaterial` flips `establishes_cb`.
pub(crate) fn sync_cb(arena: &mut NodeArena, layout: &mut dyn LayoutMirror, slot: u32) -> bool {
    let Some(node) = arena.taffy(slot) else {
        return false;
    };
    let want = establishes_cb(arena, slot);
    let differs = layout
        .tree_ref()
        .is_some_and(|tree| tree.fixed_cb(node) != want);
    if !differs {
        return false;
    }
    layout.restyle(arena, slot, node);
    true
}
