//! Which containing block holds each out-of-flow box that is not its parent's
//! (LLP 1074 T1, LLP 1083.001 D3).
use super::{LayoutTree, MeasureContext};
use crate::arena::NodeArena;
use crate::id::{IdMap, ViewId};
use taffy::{NodeId, TaffyTree};

/// What determines one axis of a node's laid-out position: its parent's normal flow (including
/// block static position after earlier siblings), or a containing block's box (`Some(id)` for a
/// node, `None` for the viewport or an independent layout root).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutAnchor {
    /// Positioned by its parent's normal flow.
    Flow,
    /// Positioned against a containing block (`None` for the viewport or a host-block root).
    ContainingBlock(Option<ViewId>),
}

enum HoistTarget {
    /// `parent` itself contains `node` (not hoisted).
    Parent(NodeId),
    /// Hoisted to `owner` (a positioned or `fixed_cb` ancestor, or the layout root for `Absolute`).
    Owner(NodeId),
    /// `Fixed` hoisted past every `fixed_cb` ancestor to its layout root (viewport or host block).
    FixedRoot(NodeId),
}

fn is_static(taffy: &TaffyTree<MeasureContext>, node: NodeId) -> bool {
    taffy
        .style(node)
        .is_ok_and(|s| s.position == taffy::Position::Static)
}

fn is_fixed_cb(taffy: &TaffyTree<MeasureContext>, node: NodeId) -> bool {
    taffy.style(node).is_ok_and(|s| s.rare.fixed_cb)
}

/// Resolve the containing block Taffy uses for an out-of-flow `node` (`Absolute` or `Fixed`)
/// whose Taffy parent is `parent`, calling `on_path` on every intermediate static/non-CB ancestor.
fn resolve_hoist(
    taffy: &TaffyTree<MeasureContext>,
    parent: NodeId,
    pos: taffy::Position,
    mut on_path: impl FnMut(NodeId),
) -> HoistTarget {
    debug_assert!(matches!(
        pos,
        taffy::Position::Absolute | taffy::Position::Fixed
    ));
    if pos == taffy::Position::Fixed {
        if is_fixed_cb(taffy, parent) {
            return HoistTarget::Parent(parent);
        }
        let mut owner = parent;
        while let Some(above) = taffy.parent(owner) {
            on_path(owner);
            owner = above;
            if is_fixed_cb(taffy, owner) {
                return HoistTarget::Owner(owner);
            }
        }
        return HoistTarget::FixedRoot(owner);
    }
    if !is_static(taffy, parent) {
        return HoistTarget::Parent(parent);
    }
    let mut owner = parent;
    while let Some(above) = taffy.parent(owner) {
        on_path(owner);
        owner = above;
        if !is_static(taffy, owner) {
            break;
        }
    }
    HoistTarget::Owner(owner)
}

impl LayoutTree {
    // @ref LLP 1074 T1; LLP 1083.001 D3 — an `absolute` box's containing block
    // is its nearest ancestor that is not `static`, or the top of its tree. A
    // `fixed` box's containing block is its nearest `fixed_cb` ancestor, or the
    // viewport at the root of its tree (`set_hoisted_fixed`).
    pub(super) fn refresh_hoists(&mut self) {
        if !std::mem::take(&mut self.hoists_stale) {
            return;
        }
        let mut owners: IdMap<NodeId, Vec<NodeId>> = IdMap::default();
        let mut fixed_owners: IdMap<NodeId, Vec<NodeId>> = IdMap::default();
        let mut absolutes: Vec<NodeId> = self.absolutes.iter().copied().collect();
        absolutes.sort_unstable_by_key(|node| u64::from(*node));
        std::mem::swap(&mut self.hoist_paths, &mut self.hoist_paths_prior);
        self.hoist_paths.clear();
        for node in absolutes {
            let Some(parent) = self.taffy.parent(node) else {
                continue;
            };
            let Ok(style) = self.taffy.style(node) else {
                continue;
            };
            // A bar is its parent's, which places it in its slot (LLP 1123 D12)
            if style.rare.bar.is_some() {
                continue;
            }
            match resolve_hoist(&self.taffy, parent, style.position, |anc| {
                self.hoist_paths.insert(anc);
            }) {
                HoistTarget::Parent(_) => {}
                HoistTarget::Owner(owner) => owners.entry(owner).or_default().push(node),
                HoistTarget::FixedRoot(owner) => fixed_owners.entry(owner).or_default().push(node),
            }
        }
        self.taffy.set_hoisted_absolutes(owners);
        self.taffy.set_hoisted_fixed(fixed_owners);
    }

    /// For every live node whose X or Y layout position comes from a containing block rather
    /// than its parent's normal flow (an out-of-flow box with a non-auto inset on that axis, a
    /// flex/grid static position, a bar placed in its parent's slot, or a non-root node laid out
    /// as its own block root), returns `(id, x_anchor, y_anchor)` in preorder.
    pub(crate) fn layout_anchors(
        &self,
        arena: &NodeArena,
    ) -> Vec<(ViewId, LayoutAnchor, LayoutAnchor)> {
        let slot_of = |node: NodeId| {
            self.slots
                .get(&node)
                .copied()
                .or_else(|| self.tables.holding(node))
        };
        let view_id = |node: NodeId| slot_of(node).map(|s| arena.local_id(s));
        let mut out = Vec::new();
        let mut stack: Vec<u32> = arena.roots().iter().copied().rev().collect();
        while let Some(slot) = stack.pop() {
            for &child in arena.children(slot).iter().rev() {
                stack.push(child);
            }
            let Some(node) = arena.taffy(slot) else {
                continue;
            };
            let Ok(style) = self.taffy.style(node) else {
                continue;
            };
            let Some(parent) = self.taffy.parent(node) else {
                // Non-root node with no Taffy parent: host-given block or top-layer box.
                if arena.parent(slot).is_some() {
                    let independent = LayoutAnchor::ContainingBlock(None);
                    out.push((arena.local_id(slot), independent, independent));
                }
                continue;
            };
            if !matches!(
                style.position,
                taffy::Position::Absolute | taffy::Position::Fixed
            ) {
                continue;
            }
            let parent_box = LayoutAnchor::ContainingBlock(view_id(parent));
            if style.rare.bar.is_some() {
                out.push((arena.local_id(slot), parent_box, parent_box));
                continue;
            }
            let cb_anchor = match resolve_hoist(&self.taffy, parent, style.position, |_| {}) {
                HoistTarget::Parent(cb) | HoistTarget::Owner(cb) => {
                    let id = view_id(cb);
                    debug_assert!(id.is_some(), "containing block must map to a live view");
                    LayoutAnchor::ContainingBlock(id)
                }
                HoistTarget::FixedRoot(root) => {
                    let id = slot_of(root)
                        .filter(|&s| arena.blocks.holds(s))
                        .map(|s| arena.local_id(s));
                    LayoutAnchor::ContainingBlock(id)
                }
            };
            let parent_is_block = self.taffy.style(parent).is_ok_and(|s| {
                matches!(s.display, taffy::Display::Block | taffy::Display::FlowRoot)
            });
            let x = if !style.inset.left.is_auto() || !style.inset.right.is_auto() {
                cb_anchor
            } else {
                // Static inline position in block, flex, and grid starts from the parent's own box.
                parent_box
            };
            let y = if !style.inset.top.is_auto() || !style.inset.bottom.is_auto() {
                cb_anchor
            } else if parent_is_block {
                // Block static position sits after earlier in-flow block siblings.
                LayoutAnchor::Flow
            } else {
                // Flex and grid static position aligns in the parent's content box / grid area.
                parent_box
            };
            if x != LayoutAnchor::Flow || y != LayoutAnchor::Flow {
                out.push((arena.local_id(slot), x, y));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::LayoutAnchor;
    use crate::{
        AxisOffer, BlockAxis, HostBlock, Kernel, NodeType, Offer, Op, PropId, PropValue, StyleId,
        StyleProps, StyleValue, ViewId,
    };

    fn style_op(id: ViewId, rows: &[(StyleId, StyleValue)]) -> Op {
        let mut patch = StyleProps::default();
        for (row, value) in rows {
            patch.set_dynamic(*row, value).unwrap();
        }
        Op::SetStyle {
            id,
            patch: Box::new(patch),
        }
    }

    fn text(s: &str) -> StyleValue<'_> {
        StyleValue::Text(s.into())
    }

    /// Predict how `target`'s origin shifts along `(x, y)` when `spacer` grows by `(sx, sy)`
    /// under `spacer_parent`, using the exact same containing-block anchor rule as
    /// `scripts/agent-rebuild.mjs`.
    fn predicted_shift(
        kernel: &Kernel,
        spacer: ViewId,
        spacer_parent: ViewId,
        sx: f32,
        sy: f32,
        target: ViewId,
    ) -> (f32, f32) {
        use std::collections::HashMap;
        let anchors: HashMap<ViewId, (LayoutAnchor, LayoutAnchor)> = kernel
            .layout_anchors()
            .into_iter()
            .map(|(id, x, y)| (id, (x, y)))
            .collect();
        let mut own: HashMap<ViewId, (f32, f32)> = HashMap::new();
        let mut flow_after: HashMap<ViewId, (f32, f32)> = HashMap::new();
        for row in kernel.rows(None).unwrap() {
            let id = row.id;
            let parent_flow = row.parent.map_or((0.0, 0.0), |p| {
                let (ox, oy) = own.get(&p).copied().unwrap_or((0.0, 0.0));
                let (fx, fy) = flow_after.get(&p).copied().unwrap_or((0.0, 0.0));
                (ox + fx, oy + fy)
            });
            let (ax, ay) = anchors
                .get(&id)
                .copied()
                .unwrap_or((LayoutAnchor::Flow, LayoutAnchor::Flow));
            let resolve = |a: LayoutAnchor| match a {
                LayoutAnchor::Flow => parent_flow,
                LayoutAnchor::ContainingBlock(None) => (0.0, 0.0),
                LayoutAnchor::ContainingBlock(Some(cb)) => {
                    own.get(&cb).copied().unwrap_or((0.0, 0.0))
                }
            };
            let shift = (resolve(ax).0, resolve(ay).1);
            own.insert(id, shift);
            if id == spacer {
                let entry = flow_after.entry(spacer_parent).or_insert((0.0, 0.0));
                entry.0 += sx;
                entry.1 += sy;
            }
        }
        own.get(&target).copied().unwrap_or((0.0, 0.0))
    }

    #[test]
    fn anchors_predict_actual_taffy_displacement_for_vertical_and_horizontal_spacers() {
        let offer_v = Offer {
            width: AxisOffer::Definite(320.0),
            height: AxisOffer::Definite(740.0),
        };
        let build = |spacer_h: f64, list_display: &str| {
            let mut k = Kernel::with_monospace();
            let mut ops = Vec::new();
            // 1: root (relative fallback), 2: list (relative, 320x740), 3: spacer,
            // 4: static footer, 5: abs badge (top:10 -> list), 6: abs badge child,
            // 7: abs badge (right:10, auto top/bottom -> static pos in footer),
            // 8: relative footer, 9: abs badge (top:10 -> rel footer),
            // 10: direct abs child of list (top:10), 11: direct abs child of list (auto insets),
            // 12: transformed footer (fixed_cb), 13: fixed child (top:10 -> transformed footer),
            // 14: fixed child inside static footer (top:10 -> viewport).
            for (id, node_type) in [
                (1, NodeType::View),
                (2, NodeType::List),
                (3, NodeType::View),
                (4, NodeType::View),
                (5, NodeType::View),
                (6, NodeType::View),
                (7, NodeType::View),
                (8, NodeType::View),
                (9, NodeType::View),
                (10, NodeType::View),
                (11, NodeType::View),
                (12, NodeType::View),
                (13, NodeType::View),
                (14, NodeType::View),
            ] {
                ops.push(Op::CreateView { id, node_type });
            }
            ops.push(Op::AttachRoot { id: 1 });
            ops.push(Op::SetChildren {
                id: 1,
                children: vec![2],
            });
            ops.push(Op::SetChildren {
                id: 2,
                children: vec![3, 4, 8, 10, 11, 12],
            });
            ops.push(Op::SetChildren {
                id: 4,
                children: vec![5, 7, 14],
            });
            ops.push(Op::SetChildren {
                id: 5,
                children: vec![6],
            });
            ops.push(Op::SetChildren {
                id: 8,
                children: vec![9],
            });
            ops.push(Op::SetChildren {
                id: 12,
                children: vec![13],
            });

            ops.push(style_op(
                1,
                &[
                    (StyleId::Width, StyleValue::Number(320.0)),
                    (StyleId::Height, StyleValue::Number(740.0)),
                ],
            ));
            let mut list_style = vec![
                (
                    StyleId::Display,
                    text(if list_display == "flow-root" {
                        "block"
                    } else {
                        list_display
                    }),
                ),
                (StyleId::PositionType, text("relative")),
                (StyleId::Width, StyleValue::Number(320.0)),
                (StyleId::Height, StyleValue::Number(740.0)),
            ];
            if list_display == "flex" {
                list_style.push((StyleId::FlexDirection, text("column")));
            }
            if list_display == "flow-root" {
                list_style.push((StyleId::SafeAreaIgnore, text("container")));
            }
            ops.push(style_op(2, &list_style));
            ops.push(style_op(
                3,
                &[
                    (StyleId::Height, StyleValue::Number(spacer_h)),
                    (StyleId::FlexShrink, StyleValue::Number(0.0)),
                    (StyleId::Width, StyleValue::Number(320.0)),
                ],
            ));
            ops.push(style_op(
                4,
                &[
                    (StyleId::Display, text("block")),
                    (StyleId::Height, StyleValue::Number(100.0)),
                    (StyleId::FlexShrink, StyleValue::Number(0.0)),
                ],
            ));
            ops.push(style_op(
                5,
                &[
                    (StyleId::PositionType, text("absolute")),
                    (StyleId::Top, StyleValue::Number(10.0)),
                    (StyleId::Left, StyleValue::Number(10.0)),
                    (StyleId::Width, StyleValue::Number(20.0)),
                    (StyleId::Height, StyleValue::Number(20.0)),
                ],
            ));
            ops.push(style_op(
                6,
                &[
                    (StyleId::Width, StyleValue::Number(10.0)),
                    (StyleId::Height, StyleValue::Number(10.0)),
                ],
            ));
            ops.push(style_op(
                7,
                &[
                    (StyleId::PositionType, text("absolute")),
                    (StyleId::Right, StyleValue::Number(10.0)),
                    (StyleId::Width, StyleValue::Number(20.0)),
                    (StyleId::Height, StyleValue::Number(20.0)),
                ],
            ));
            ops.push(style_op(
                8,
                &[
                    (StyleId::PositionType, text("relative")),
                    (StyleId::Height, StyleValue::Number(80.0)),
                    (StyleId::FlexShrink, StyleValue::Number(0.0)),
                ],
            ));
            ops.push(style_op(
                9,
                &[
                    (StyleId::PositionType, text("absolute")),
                    (StyleId::Top, StyleValue::Number(10.0)),
                    (StyleId::Width, StyleValue::Number(20.0)),
                    (StyleId::Height, StyleValue::Number(20.0)),
                ],
            ));
            ops.push(style_op(
                10,
                &[
                    (StyleId::PositionType, text("absolute")),
                    (StyleId::Top, StyleValue::Number(12.0)),
                    (StyleId::Width, StyleValue::Number(20.0)),
                    (StyleId::Height, StyleValue::Number(20.0)),
                ],
            ));
            ops.push(style_op(
                11,
                &[
                    (StyleId::PositionType, text("absolute")),
                    (StyleId::Width, StyleValue::Number(20.0)),
                    (StyleId::Height, StyleValue::Number(20.0)),
                ],
            ));
            ops.push(style_op(
                12,
                &[
                    (StyleId::Translate, text("0px 0px")),
                    (StyleId::Height, StyleValue::Number(60.0)),
                    (StyleId::FlexShrink, StyleValue::Number(0.0)),
                ],
            ));
            ops.push(style_op(
                13,
                &[
                    (StyleId::PositionType, text("fixed")),
                    (StyleId::Top, StyleValue::Number(8.0)),
                    (StyleId::Width, StyleValue::Number(20.0)),
                    (StyleId::Height, StyleValue::Number(20.0)),
                ],
            ));
            ops.push(style_op(
                14,
                &[
                    (StyleId::PositionType, text("fixed")),
                    (StyleId::Top, StyleValue::Number(15.0)),
                    (StyleId::Width, StyleValue::Number(20.0)),
                    (StyleId::Height, StyleValue::Number(20.0)),
                ],
            ));
            k.apply(0, 1, &ops).unwrap();
            k.compute_layout(1, offer_v).unwrap();
            k
        };

        for list_display in ["flex", "block", "flow-root"] {
            let before = build(155.0, list_display);
            let fresh = build(112.0, list_display);
            if list_display == "flow-root" {
                let slot = before.arena().slot_of(2).unwrap();
                let taffy_node = before.arena().taffy(slot).unwrap();
                assert_eq!(
                    before.tree().taffy.style(taffy_node).unwrap().display,
                    taffy::Display::FlowRoot
                );
            }
            for id in 1..=14 {
                let b = before.node(id).unwrap().frame;
                let a = fresh.node(id).unwrap().frame;
                let actual = (b.x - a.x, b.y - a.y);
                let pred = predicted_shift(&before, 3, 2, 0.0, 43.0, id);
                assert!(
                    (actual.0 - pred.0).abs() < 0.01 && (actual.1 - pred.1).abs() < 0.01,
                    "list_display={list_display} node #{id}: actual shift {actual:?} != predicted {pred:?}"
                );
            }
            assert_eq!(predicted_shift(&before, 3, 2, 0.0, 43.0, 5), (0.0, 0.0));
            assert_eq!(predicted_shift(&before, 3, 2, 0.0, 43.0, 6), (0.0, 0.0));
            assert_eq!(predicted_shift(&before, 3, 2, 0.0, 43.0, 7), (0.0, 43.0));
            assert_eq!(predicted_shift(&before, 3, 2, 0.0, 43.0, 9), (0.0, 43.0));
            assert_eq!(predicted_shift(&before, 3, 2, 0.0, 43.0, 10), (0.0, 0.0));
            assert_eq!(
                predicted_shift(&before, 3, 2, 0.0, 43.0, 11),
                (0.0, if list_display == "flex" { 0.0 } else { 43.0 })
            );
            assert_eq!(predicted_shift(&before, 3, 2, 0.0, 43.0, 13), (0.0, 43.0));
            assert_eq!(predicted_shift(&before, 3, 2, 0.0, 43.0, 14), (0.0, 0.0));
        }

        // Static nested scroller inside a trailing footer holding an absolute child anchored to
        // the outer list (`top: 200`), plus a sticky child inside the trailing footer: verify
        // both local relative displacement (`-43`) and pinned sticky presented displacement (`0`).
        let build_nested_and_sticky = |spacer_h: f64| {
            let mut k = Kernel::with_monospace();
            let mut ops = Vec::new();
            for (id, node_type) in [
                (1, NodeType::View),
                (2, NodeType::List),
                (3, NodeType::View),
                (4, NodeType::View),
                (5, NodeType::View),
                (6, NodeType::View),
                (7, NodeType::View),
            ] {
                ops.push(Op::CreateView { id, node_type });
            }
            ops.push(Op::AttachRoot { id: 1 });
            ops.push(Op::SetChildren {
                id: 1,
                children: vec![2],
            });
            ops.push(Op::SetChildren {
                id: 2,
                children: vec![3, 4],
            });
            ops.push(Op::SetChildren {
                id: 4,
                children: vec![5, 7],
            });
            ops.push(Op::SetChildren {
                id: 5,
                children: vec![6],
            });
            ops.push(style_op(
                1,
                &[
                    (StyleId::Width, StyleValue::Number(320.0)),
                    (StyleId::Height, StyleValue::Number(400.0)),
                ],
            ));
            ops.push(style_op(
                2,
                &[
                    (StyleId::Display, text("block")),
                    (StyleId::PositionType, text("relative")),
                    (StyleId::OverflowY, text("scroll")),
                    (StyleId::Width, StyleValue::Number(320.0)),
                    (StyleId::Height, StyleValue::Number(400.0)),
                ],
            ));
            ops.push(style_op(
                3,
                &[
                    (StyleId::Height, StyleValue::Number(spacer_h)),
                    (StyleId::Width, StyleValue::Number(320.0)),
                ],
            ));
            ops.push(style_op(
                4,
                &[
                    (StyleId::Display, text("block")),
                    (StyleId::Height, StyleValue::Number(400.0)),
                    (StyleId::Width, StyleValue::Number(320.0)),
                ],
            ));
            // 5: static nested scroller at top of trailing footer; 6: absolute child anchored to list 2 at top:200
            ops.push(style_op(
                5,
                &[
                    (StyleId::OverflowY, text("scroll")),
                    (StyleId::Height, StyleValue::Number(80.0)),
                    (StyleId::Width, StyleValue::Number(320.0)),
                ],
            ));
            ops.push(style_op(
                6,
                &[
                    (StyleId::PositionType, text("absolute")),
                    (StyleId::Top, StyleValue::Number(200.0)),
                    (StyleId::Left, StyleValue::Number(10.0)),
                    (StyleId::Width, StyleValue::Number(20.0)),
                    (StyleId::Height, StyleValue::Number(20.0)),
                ],
            ));
            // 7: position: sticky; top: 30 inside trailing footer 4
            ops.push(style_op(
                7,
                &[
                    (StyleId::PositionType, text("sticky")),
                    (StyleId::Top, StyleValue::Number(30.0)),
                    (StyleId::Height, StyleValue::Number(40.0)),
                    (StyleId::Width, StyleValue::Number(320.0)),
                ],
            ));
            k.apply(0, 1, &ops).unwrap();
            k.compute_layout(
                1,
                Offer {
                    width: AxisOffer::Definite(320.0),
                    height: AxisOffer::Definite(400.0),
                },
            )
            .unwrap();
            k
        };
        let nb = build_nested_and_sticky(155.0);
        let na = build_nested_and_sticky(112.0);
        // Node 6's frame relative to its static nested scroller 5 is y=45 after steps, y=88 fresh (-43).
        let local_b = nb.node(6).unwrap().frame.y - nb.node(5).unwrap().frame.y;
        let local_a = na.node(6).unwrap().frame.y - na.node(5).unwrap().frame.y;
        assert!((local_b - 45.0).abs() < 0.01 && (local_a - 88.0).abs() < 0.01);
        let pred_abs = predicted_shift(&nb, 3, 2, 0.0, 43.0, 6);
        let pred_scroller = predicted_shift(&nb, 3, 2, 0.0, 43.0, 5);
        assert_eq!((pred_abs.1 - pred_scroller.1), -43.0);
        // Sticky node 7 pinned at scrollY=250 stays at presented y=280 in both builds.
        let sb = nb
            .sticky_constraint(nb.arena().key(nb.arena().slot_of(7).unwrap()))
            .unwrap();
        let sa = na
            .sticky_constraint(na.arena().key(na.arena().slot_of(7).unwrap()))
            .unwrap();
        let presented_b = nb.node(7).unwrap().frame.y + sb.offset((0.0, 250.0)).1;
        let presented_a = na.node(7).unwrap().frame.y + sa.offset((0.0, 250.0)).1;
        assert!((presented_b - 280.0).abs() < 0.01 && (presented_a - 280.0).abs() < 0.01);

        // Horizontal flex list: spacer delta on X; abs badge with left:10 stays put, abs badge
        // with only top:10 (auto x) moves with static card.
        let offer_h = Offer {
            width: AxisOffer::Definite(320.0),
            height: AxisOffer::Definite(120.0),
        };
        let build_h = |spacer_w: f64| {
            let mut k = Kernel::with_monospace();
            let mut ops = Vec::new();
            for id in 1..=6 {
                ops.push(Op::CreateView {
                    id,
                    node_type: if id == 2 {
                        NodeType::List
                    } else {
                        NodeType::View
                    },
                });
            }
            ops.push(Op::AttachRoot { id: 1 });
            ops.push(Op::SetChildren {
                id: 1,
                children: vec![2],
            });
            ops.push(Op::SetChildren {
                id: 2,
                children: vec![3, 4],
            });
            ops.push(Op::SetChildren {
                id: 4,
                children: vec![5, 6],
            });
            ops.push(style_op(
                1,
                &[
                    (StyleId::Width, StyleValue::Number(320.0)),
                    (StyleId::Height, StyleValue::Number(120.0)),
                ],
            ));
            ops.push(style_op(
                2,
                &[
                    (StyleId::Display, text("flex")),
                    (StyleId::FlexDirection, text("row")),
                    (StyleId::PositionType, text("relative")),
                    (StyleId::Width, StyleValue::Number(320.0)),
                    (StyleId::Height, StyleValue::Number(120.0)),
                ],
            ));
            ops.push(style_op(
                3,
                &[
                    (StyleId::Width, StyleValue::Number(spacer_w)),
                    (StyleId::FlexShrink, StyleValue::Number(0.0)),
                    (StyleId::Height, StyleValue::Number(120.0)),
                ],
            ));
            ops.push(style_op(
                4,
                &[
                    (StyleId::Width, StyleValue::Number(100.0)),
                    (StyleId::FlexShrink, StyleValue::Number(0.0)),
                    (StyleId::Height, StyleValue::Number(120.0)),
                ],
            ));
            ops.push(style_op(
                5,
                &[
                    (StyleId::PositionType, text("absolute")),
                    (StyleId::Left, StyleValue::Number(10.0)),
                    (StyleId::Top, StyleValue::Number(10.0)),
                    (StyleId::Width, StyleValue::Number(20.0)),
                    (StyleId::Height, StyleValue::Number(20.0)),
                ],
            ));
            ops.push(style_op(
                6,
                &[
                    (StyleId::PositionType, text("absolute")),
                    (StyleId::Top, StyleValue::Number(10.0)),
                    (StyleId::Width, StyleValue::Number(20.0)),
                    (StyleId::Height, StyleValue::Number(20.0)),
                ],
            ));
            k.apply(0, 1, &ops).unwrap();
            k.compute_layout(1, offer_h).unwrap();
            k
        };
        let hb = build_h(400.0);
        let ha = build_h(300.0);
        for id in 1..=6 {
            let b = hb.node(id).unwrap().frame;
            let a = ha.node(id).unwrap().frame;
            let actual = (b.x - a.x, b.y - a.y);
            let pred = predicted_shift(&hb, 3, 2, 100.0, 0.0, id);
            assert!(
                (actual.0 - pred.0).abs() < 0.01 && (actual.1 - pred.1).abs() < 0.01,
                "horizontal node #{id}: actual shift {actual:?} != predicted {pred:?}"
            );
        }
        assert_eq!(predicted_shift(&hb, 3, 2, 100.0, 0.0, 5), (0.0, 0.0));
        assert_eq!(predicted_shift(&hb, 3, 2, 100.0, 0.0, 6), (100.0, 0.0));

        // Host-given block (independent layout root under a DOM parent) reports ContainingBlock(None).
        let mut kb = Kernel::with_monospace();
        kb.apply(
            0,
            1,
            &[
                Op::CreateView {
                    id: 1,
                    node_type: NodeType::View,
                },
                Op::CreateView {
                    id: 2,
                    node_type: NodeType::View,
                },
                Op::AttachRoot { id: 1 },
                Op::SetChildren {
                    id: 1,
                    children: vec![2],
                },
                Op::SetProp {
                    id: 2,
                    prop: PropId::TestId,
                    value: PropValue::Str("pane".into()),
                },
            ],
        )
        .unwrap();
        kb.set_host_block(
            2,
            Some(HostBlock {
                tactic: Default::default(),
                width: BlockAxis::Is(200.0),
                height: BlockAxis::Is(300.0),
            }),
        )
        .unwrap();
        kb.compute_layout(1, offer_v).unwrap();
        assert_eq!(
            kb.layout_anchors(),
            vec![(
                2,
                LayoutAnchor::ContainingBlock(None),
                LayoutAnchor::ContainingBlock(None)
            )]
        );
    }
}
