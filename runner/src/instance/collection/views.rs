//! Wrapper/spacer views use the same kernel operations and styles as authored UI.
use super::*;
use crate::instance::document::ListChild;
use exact_kernel::{PropValue, StyleId, StyleValue};
pub(super) fn style(
    u: &mut Update<'_>,
    view: ViewId,
    rows: &[(&str, Value)],
) -> Result<(), InstanceError> {
    let patch = patch(u.env.plan, rows)?;
    u.ops.push(Op::SetStyle {
        id: view,
        patch: Box::new(patch),
    });
    Ok(())
}

/// `rows` as a style patch, through the bridge as authored rows go.
pub(super) fn patch(plan: &Plan, rows: &[(&str, Value)]) -> Result<StyleProps, InstanceError> {
    let mut patch = StyleProps::default();
    for (name, value) in rows {
        let id = StyleId::from_name(name).unwrap_or_else(|| panic!("unknown kernel style: {name}"));
        bridge::set_plan_style(&mut patch, id as u16, value, plan)
            .map_err(InstanceError::Bridge)?;
    }
    Ok(patch)
}

/// A row wrapper's rows. A flex formatting context encloses positive root
/// margins on all hosts; no collapsed CSS margin can escape the measured
/// wrapper border box. In a row list the wrapper is a flex item that neither
/// grows nor shrinks (`flex: none`, as an overflowing carousel's cards
/// are), stretched to the row's height by the list's own `align-items`
/// (LLP 1070 §3.1).
fn wrapper_rows(axis: ListAxis) -> Vec<(&'static str, Value)> {
    match axis {
        ListAxis::Vertical => vec![
            ("display", Value::str("flex")),
            ("flex_direction", Value::str("column")),
            ("flex_shrink", Value::Number(0.0)),
            ("min_width", Value::Number(0.0)),
            ("width", Value::str("100%")),
            ("box_sizing", Value::str("border-box")),
        ],
        ListAxis::Horizontal => vec![
            ("display", Value::str("flex")),
            ("flex_direction", Value::str("column")),
            ("flex_grow", Value::Number(0.0)),
            ("flex_shrink", Value::Number(0.0)),
            ("min_height", Value::Number(0.0)),
            ("box_sizing", Value::str("border-box")),
        ],
    }
}

/// The host translates/raises a reorderable list's wrapper during Arrange;
/// it must be the same containing block before, during and after the
/// gesture (1074 D1).
const REORDERABLE: (&str, &str) = ("position_type", "relative");

/// A row wrapper's style, as its ops leave it in a kernel: what a document
/// written without one gives it (LLP 1048.004).
fn wrapper_style(
    plan: &Plan,
    axis: ListAxis,
    reorderable: bool,
) -> Result<StyleProps, InstanceError> {
    let mut style = patch(plan, &wrapper_rows(axis))?;
    if reorderable {
        style.apply_patch(&patch(plan, &[(REORDERABLE.0, Value::str(REORDERABLE.1))])?);
    }
    Ok(style)
}

/// A spacer's style for `size`, as its ops leave it in a kernel.
fn spacer_style(plan: &Plan, axis: ListAxis, size: f64) -> Result<StyleProps, InstanceError> {
    patch(plan, &spacer_rows(axis, size))
}

/// A row's wrapper: its identity (`listItemKey`) and `listitem` role, so a
/// host can select and copy text across rows it has not mounted.
pub(super) fn row_wrapper(
    u: &mut Update<'_>,
    axis: ListAxis,
    children: Vec<ViewId>,
    key: &str,
    reorderable: bool,
) -> Result<ViewId, InstanceError> {
    let view = u.ids.fresh()?;
    u.ops.push(Op::CreateView {
        id: view,
        node_type: NodeType::View,
    });
    style(u, view, &wrapper_rows(axis))?;
    if reorderable {
        style(u, view, &[(REORDERABLE.0, Value::str(REORDERABLE.1))])?;
    }
    u.ops.push(Op::SetChildren { id: view, children });
    u.ops.push(Op::SetProp {
        id: view,
        prop: PropId::AccessibilityRole,
        value: PropValue::Str("listitem".into()),
    });
    u.ops.push(Op::SetProp {
        id: view,
        prop: PropId::ListItemKey,
        value: PropValue::Str(key.into()),
    });
    Ok(view)
}

/// A rebound row's wrapper takes its new item's key (LLP 1078).
pub(super) fn rekey(u: &mut Update<'_>, wrapper: ViewId, key: &str) {
    u.ops.push(Op::SetProp {
        id: wrapper,
        prop: PropId::ListItemKey,
        value: PropValue::Str(key.into()),
    });
}

/// A row whose item left the data, before the list detaches and destroys its
/// wrapper: an empty `listItemKey` tells the kernel it leaves (and plays its
/// root's `-exact-exit-animation`, LLP 1063), where a row that scrolled away simply
/// goes.
pub(crate) fn item_left(u: &mut Update<'_>, wrapper: ViewId) {
    u.ops.push(Op::SetProp {
        id: wrapper,
        prop: PropId::ListItemKey,
        value: PropValue::Str("".into()),
    });
}

/// A mounted row's place in the whole list, which moves as rows come and go.
pub(super) fn publish_position(u: &mut Update<'_>, wrapper: ViewId, position: usize, count: usize) {
    u.ops.push(Op::SetProp {
        id: wrapper,
        prop: PropId::AccessibilityPosInSet,
        value: PropValue::Int(position as i64 + 1),
    });
    u.ops.push(Op::SetProp {
        id: wrapper,
        prop: PropId::AccessibilitySetSize,
        value: PropValue::Int(count as i64),
    });
}
/// The main-axis extent of rows not mounted: a spacer's height in a
/// vertical list, its width in a row list, stretched across the other.
fn main_size(axis: ListAxis) -> &'static str {
    match axis {
        ListAxis::Vertical => "height",
        ListAxis::Horizontal => "width",
    }
}

fn spacer_extent(size: f64) -> Result<f64, InstanceError> {
    if (0.0..=f64::from(f32::MAX)).contains(&size) {
        Ok(size)
    } else {
        Err(index_error(index::IndexError::ExtentOverflow))
    }
}
/// A spacer's rows for `size`.
fn spacer_rows(axis: ListAxis, size: f64) -> Vec<(&'static str, Value)> {
    match axis {
        ListAxis::Vertical => vec![
            ("height", Value::Number(size)),
            ("flex_shrink", Value::Number(0.0)),
            ("width", Value::str("100%")),
        ],
        ListAxis::Horizontal => vec![
            ("width", Value::Number(size)),
            ("flex_grow", Value::Number(0.0)),
            ("flex_shrink", Value::Number(0.0)),
            ("align_self", Value::str("stretch")),
        ],
    }
}
fn spacer(u: &mut Update<'_>, axis: ListAxis, size: f64) -> Result<ViewId, InstanceError> {
    spacer_with(u, axis, size, r#"{"exact-list-spacer":""}"#)
}
fn spacer_with(
    u: &mut Update<'_>,
    axis: ListAxis,
    size: f64,
    dataset: &str,
) -> Result<ViewId, InstanceError> {
    let view = u.ids.fresh()?;
    u.ops.push(Op::CreateView {
        id: view,
        node_type: NodeType::View,
    });
    u.ops.push(Op::SetProp {
        id: view,
        prop: PropId::AccessibilityElementsHidden,
        value: PropValue::Bool(true),
    });
    u.ops.push(Op::SetProp {
        id: view,
        prop: PropId::Dataset,
        value: PropValue::Str(dataset.into()),
    });
    style(u, view, &spacer_rows(axis, size))?;
    Ok(view)
}
impl Collection {
    pub(super) fn set_align_end(&mut self, align_end: bool) -> bool {
        let next = self.axis == ListAxis::Vertical && align_end;
        if self.align_end == next {
            return false;
        }
        self.align_end = next;
        true
    }
    /// Leading safe-end underflow slack in the last report's port changed by
    /// `moved`, kept outside [`SizeIndex`] so scroll extent, anchoring,
    /// end-follow and edge detection stay loop-free.
    pub(super) fn underflow_slack(&self, moved: f64) -> f64 {
        if !self.align_end
            || self.axis != ListAxis::Vertical
            || (self.index.len() == 0 && self.fixed.is_none())
        {
            return 0.0;
        }
        let Some(g) = &self.geometry else {
            return 0.0;
        };
        let inner = g.port_main + moved - g.padding[0] - g.padding[1];
        let slack = (inner - self.index.total_height()).max(0.0);
        if slack > 0.01 {
            slack
        } else {
            0.0
        }
    }
    /// Reconcile `self.slack_spacer` with [`Self::underflow_slack`]`(moved)`,
    /// and, with `emit_parent`, the list's children with a spacer that came or
    /// went. Whether anything changed.
    pub(super) fn sync_slack_spacer(
        &mut self,
        u: &mut Update<'_>,
        moved: f64,
        emit_parent: bool,
    ) -> Result<bool, InstanceError> {
        let slack = spacer_extent(self.underflow_slack(moved))?;
        match self.slack_spacer {
            None if slack == 0.0 => return Ok(false),
            Some((_, old)) if slack > 0.0 && (old - slack).abs() <= 0.01 => return Ok(false),
            Some((view, _)) if slack > 0.0 => {
                style(u, view, &[(main_size(self.axis), Value::Number(slack))])?;
                self.slack_spacer = Some((view, slack));
                return Ok(true);
            }
            Some((view, _)) => {
                u.ops.push(Op::DestroyView { id: view });
                self.slack_spacer = None;
                if emit_parent {
                    debug_assert_eq!(self.children.first(), Some(&view), "the spacer leads");
                    self.children.remove(0);
                }
            }
            None => {
                let view =
                    spacer_with(u, self.axis, slack, exact_kernel::rows::LIST_SLACK_DATASET)?;
                self.slack_spacer = Some((view, slack));
                if emit_parent {
                    self.children.insert(0, view);
                }
            }
        }
        if emit_parent {
            u.ops.push(Op::SetChildren {
                id: self.view,
                children: self.children.clone(),
            });
        }
        Ok(true)
    }

    pub(super) fn emit_children(&mut self, u: &mut Update<'_>) -> Result<(), InstanceError> {
        self.sync_undisplayed(u)?;
        self.fixed_accessibility(u);
        let mut children = Vec::with_capacity(self.mounted.len() + 5);
        self.sync_slack_spacer(u, 0.0, false)?;
        children.extend(self.slack_spacer.map(|(v, _)| v));
        if let Some(fixed) = &self.fixed {
            children.extend_from_slice(&fixed.roots[0]);
        }
        let mut cursor = 0;
        let mut spacer_count = 0;
        for i in 0..=self.mounted.len() {
            let position = self.mounted.get(i).map_or(self.index.len(), |r| r.position);
            let skipped = self.index.prefix(position).unwrap() - self.index.prefix(cursor).unwrap();
            if skipped > 0.0 {
                // The rows' extents count a gap after each; the list lays
                // its own out after the spacer (`sizing.rs`).
                let gap = spacer_extent((skipped - self.sizing.gap).max(0.0))?;
                if let Some((view, old)) = self.spacers.get_mut(spacer_count) {
                    if *old != gap {
                        style(u, *view, &[(main_size(self.axis), Value::Number(gap))])?;
                        *old = gap;
                    }
                    children.push(*view);
                } else {
                    let view = spacer(u, self.axis, gap)?;
                    self.spacers.push((view, gap));
                    children.push(view);
                }
                spacer_count += 1;
            }
            if let Some(row) = self.mounted.get(i) {
                children.push(row.wrapper);
                cursor = position + 1;
            }
        }
        for (view, _) in self.spacers.drain(spacer_count..) {
            u.ops.push(Op::DestroyView { id: view });
        }
        if let Some(fixed) = &self.fixed {
            children.extend_from_slice(&fixed.roots[1]);
        }
        if children != self.children {
            u.ops.push(Op::SetChildren {
                id: self.view,
                children: children.clone(),
            });
            self.children = children;
        }
        Ok(())
    }
}
impl Collection {
    /// The list view's children, in order, with what their ops left in a
    /// kernel: each spacer's rows at its size, each wrapper's rows and its
    /// role, key and published place.
    pub(super) fn document_children(
        &self,
        plan: &Plan,
    ) -> Result<Vec<ListChild<'_>>, InstanceError> {
        let mut out = Vec::with_capacity(self.children.len());
        for view in &self.children {
            if self
                .fixed
                .as_ref()
                .is_some_and(|f| f.roots.iter().any(|roots| roots.contains(view)))
            {
                let hidden = self
                    .fixed
                    .as_ref()
                    .is_some_and(|f| f.trail_hidden && f.roots[1].contains(view));
                out.push(ListChild::Fixed(*view, hidden));
                continue;
            }
            if let Some((v, size)) = self.slack_spacer.filter(|(v, _)| v == view) {
                out.push(ListChild::SlackSpacer(
                    v,
                    spacer_style(plan, self.axis, size)?,
                ));
                continue;
            }
            if let Some((_, size)) = self.spacers.iter().find(|(v, _)| v == view) {
                out.push(ListChild::Spacer(
                    *view,
                    spacer_style(plan, self.axis, *size)?,
                ));
                continue;
            }
            let Some(row) = self.mounted.iter().find(|m| m.wrapper == *view) else {
                return Err(invalid("a list child is neither a spacer nor a row"));
            };
            let key = super::super::ident(&row.row.key, row.row.dup)
                .ok_or_else(|| invalid("a row's key has no text"))?;
            let mut props = exact_kernel::PropList::new();
            props.set(PropId::AccessibilityRole, PropValue::Str("listitem".into()));
            props.set(PropId::ListItemKey, PropValue::Str(key.into()));
            if row.published != (usize::MAX, usize::MAX) {
                let (position, count) = row.published;
                props.set(
                    PropId::AccessibilityPosInSet,
                    PropValue::Int(position as i64 + 1),
                );
                props.set(PropId::AccessibilitySetSize, PropValue::Int(count as i64));
            }
            let mut style = wrapper_style(plan, self.axis, self.reorderable)?;
            if row.undisplayed {
                style.apply_patch(&patch(plan, &[("display", Value::str("none"))])?);
            }
            out.push(ListChild::Row(*view, style, props, &row.row.roots));
        }
        Ok(out)
    }
}
pub(super) fn validate_row(
    plan: &Plan,
    sites: &SiteIndex,
    roots: &[Child],
) -> Result<(), InstanceError> {
    let [Child::Node(root)] = roots else {
        return Err(invalid("collection requires one flow root"));
    };
    let descriptor = plan.node(root.node);
    for (i, binding) in descriptor
        .bindings
        .iter()
        .map(|id| plan.binding(id))
        .enumerate()
    {
        if binding.kind != BindingKind::Style {
            continue;
        }
        let Some(style) = StyleId::from_bit(binding.id as u32) else {
            continue;
        };
        let Some(value) = root.emitted(plan, sites, i) else {
            continue;
        };
        let value = &value;
        // A transform or a relative offset moves the row's box where it
        // paints and leaves its flow, and so its wrapper's measure, as CSS
        // does: a lifted row being dragged is `translate` and `z-index`
        // (files F14: "0px 0px" was refused and the list drew nothing).
        let allowed = match style.name() {
            "position_type" => value == &Value::str("relative") || value == &Value::str("static"),
            "margin_top" | "margin_bottom" => {
                let margin = match value {
                    Value::Number(n) => StyleValue::Number(*n),
                    _ => StyleValue::Text(
                        value
                            .as_str()
                            .ok_or_else(|| invalid("a collection row margin must be a length"))?
                            .into(),
                    ),
                };
                let _theme = (!plan.theme.is_empty() && matches!(margin, StyleValue::Text(_)))
                    .then(|| {
                        exact_kernel::style::theme::bind(&bridge::theme_table_at(plan, root.tuple))
                    });
                exact_kernel::style::window_margin(&margin).map_err(|why| {
                    invalid(&format!(
                        "collection row {} value {value:?} {why}",
                        style.name()
                    ))
                })?;
                true
            }
            _ => true,
        };
        if !allowed {
            return Err(invalid(
                "collection row must remain in nonoverlapping normal flow",
            ));
        }
    }
    Ok(())
}
