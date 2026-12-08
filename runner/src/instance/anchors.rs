//! Where the JavaScript runtime keeps a region's anchors among its parent's
//! children (`host/web-js/mount.js` `range`, `each`): an empty comment before
//! and after the nodes of an `if`, `match` or `for`, around each `for`
//! row that is anything but one element, and around the window of a
//! virtualized list that has fixed children (`list.js` `vl`). A document
//! written for that runtime carries them, so adopting it makes none (LLP
//! 1048.000 D6). A `head` is no element: its place is a comment too, which
//! the document writes where the head is (`mount.js` `hd`).

use super::*;
use std::collections::HashMap;

/// A served document's region anchors and virtualized wrapper keys.
#[derive(Debug, Default)]
pub struct Anchors {
    before: HashMap<ViewId, u32>,
    after: HashMap<ViewId, u32>,
    row_keys: HashMap<ViewId, (Value, u32)>,
    control_keys: HashMap<ViewId, Vec<(Value, u32)>>,
    keys: Vec<(Value, u32)>,
}

impl Anchors {
    /// The anchors just before `view` among its siblings.
    pub fn before(&self, view: ViewId) -> u32 {
        self.before.get(&view).copied().unwrap_or(0)
    }

    /// The anchors after the last child of `parent`.
    pub fn after(&self, parent: ViewId) -> u32 {
        self.after.get(&parent).copied().unwrap_or(0)
    }

    /// The typed key and repeat of a virtualized row wrapper.
    pub fn row_key(&self, wrapper: ViewId) -> Option<(&Value, u32)> {
        self.row_keys.get(&wrapper).map(|(key, dup)| (key, *dup))
    }

    /// The enclosing rows of a control, from outermost to innermost.
    pub fn control_keys(&self, view: ViewId) -> Option<&[(Value, u32)]> {
        self.control_keys.get(&view).map(Vec::as_slice)
    }

    /// One parent's `children` after `pending` anchors no view has followed
    /// yet; those the next view, or the parent's end, takes.
    fn list(&mut self, plan: &Plan, children: &[Child], mut pending: u32) -> u32 {
        let head = |n: &NodeInst| plan.node(n.node).node_type == NodeType::Head as u8;
        for child in children {
            match child {
                Child::Node(n) => {
                    if pending > 0 {
                        self.before.insert(n.view, pending);
                        pending = 0;
                    }
                    self.node(plan, n);
                }
                Child::Region(r) => {
                    pending += 1;
                    match &r.active {
                        Active::Arm { roots, .. } => pending = self.list(plan, roots, pending),
                        Active::Rows { rows } => {
                            for row in rows {
                                let element =
                                    matches!(&row.roots[..], [Child::Node(n)] if !head(n));
                                let bracket = u32::from(!element);
                                self.keys.push((row.key.clone(), row.dup));
                                pending = self.list(plan, &row.roots, pending + bracket) + bracket;
                                self.keys.pop();
                            }
                        }
                    }
                    pending += 1;
                }
            }
        }
        pending
    }

    fn node(&mut self, plan: &Plan, n: &NodeInst) {
        if !self.keys.is_empty() && crate::rows::replay_control(plan, &plan.node(n.node)) {
            self.control_keys.insert(n.view, self.keys.clone());
        }
        let Some(list) = n.list() else {
            let pending = self.list(plan, &n.children, 0);
            if pending > 0 {
                self.after.insert(n.view, pending);
            }
            return;
        };
        // A virtualized list's children are its fixed ones, before and after a window of spacers and row
        // wrappers. A mounted row is one element in its wrapper. With fixed children the list keeps an anchor
        // at each end of the window (list.js `vl`).
        list.visit_rows(&mut |_, wrapper, row| {
            self.row_keys.insert(wrapper, (row.key.clone(), row.dup));
            self.keys.push((row.key.clone(), row.dup));
            self.below(plan, &row.roots);
            self.keys.pop();
        });
        let fixed = list.fixed_split();
        let (lead, trail) = n.children.split_at(fixed.unwrap_or(0));
        let end = u32::from(fixed.is_some());
        let mut pending = self.list(plan, lead, 0) + end;
        if let Some(first) = list.window_first().filter(|_| pending > 0) {
            self.before.insert(first, pending);
            pending = 0;
        }
        pending = self.list(plan, trail, pending + end);
        if pending > 0 {
            self.after.insert(n.view, pending);
        }
    }

    /// The nodes among `children`, whose own children have anchors.
    fn below(&mut self, plan: &Plan, children: &[Child]) {
        for child in children {
            match child {
                Child::Node(n) => self.node(plan, n),
                Child::Region(r) => match &r.active {
                    Active::Arm { roots, .. } => self.below(plan, roots),
                    Active::Rows { rows } => {
                        for row in rows {
                            self.keys.push((row.key.clone(), row.dup));
                            self.below(plan, &row.roots);
                            self.keys.pop();
                        }
                    }
                },
            }
        }
    }
}

impl Tree {
    /// The region anchors of the document this tree projects. A view's root is a node (LLP 1010 §1), so the
    /// document's own roots have none.
    pub(crate) fn anchors(&self, plan: &Plan) -> Anchors {
        let mut out = Anchors::default();
        out.below(plan, &self.children);
        out
    }
}
