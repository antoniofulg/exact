//! Locating a view's instance: its plan site and the lexical frames in force
//! there. The kernel's parent chain names every view between the root and
//! the target, so the search descends only along that path, comparing root
//! views among the siblings it meets — never walking the rest of the tree.

use super::*;

type Row = (RegionsId, usize);
type Seek<'a> = (Option<&'a mut Vec<Frame>>, usize, Option<Row>, bool);
type Guide<'a> = (&'a Plan, &'a dyn Fn(ViewId) -> Option<NodesId>);

fn encloses(plan: &Plan, site: NodesId, stop: Option<RegionsId>, target: RegionsId) -> bool {
    let n = plan.node(site);
    let mut arm = n.arm.filter(|_| n.parent.is_none());
    for _ in 0..plan.regions.len() {
        let Some(r) = arm.map(|a| plan.arm(a).region) else {
            break;
        };
        if Some(r) == stop || r == target {
            return r == target && Some(r) != stop;
        }
        let row = plan.region(r);
        arm = row.arm.filter(|_| row.parent.is_none());
    }
    false
}

fn push(seek: &mut Seek<'_>, frame: impl FnOnce() -> Frame) {
    if let Some(fs) = &mut seek.0 {
        fs.push(frame());
    }
}

/// Root `view == target`; pushes frames inner-to-outer, follows `guide` when given,
/// and restricts `seek.2`'s region to its requested row index.
pub(super) fn locate<'a>(
    children: &'a [Child],
    target: ViewId,
    seek: &mut Seek<'_>,
    guide: Option<(&Plan, NodesId, Option<RegionsId>)>,
) -> Option<&'a NodeInst> {
    if let Some(n) = children.iter().find_map(|c| match c {
        Child::Node(n) if n.view == target => Some(n),
        _ => None,
    }) {
        return Some(n);
    }
    children.iter().find_map(|c| match c {
        Child::Region(r) if guide.is_none_or(|(p, s, stop)| encloses(p, s, stop, r.region)) => {
            match &r.active {
                Active::Arm { roots, frame, .. } => {
                    locate(roots, target, seek, guide).inspect(|_| push(seek, || frame.scope()))
                }
                Active::Rows { rows } if seek.2.is_some_and(|x| x.0 == r.region) => {
                    locate(&rows.get(seek.2?.1)?.roots, target, seek, guide)
                        .inspect(|_| seek.3 = true)
                }
                Active::Rows { rows } => rows.iter().find_map(|row| {
                    seek.1 += 1;
                    locate(&row.roots, target, seek, guide)
                        .inspect(|_| push(seek, || row.frame.clone()))
                }),
            }
        }
        _ => None,
    })
}

impl NodeInst {
    /// Whether `view` is this node's or a descendant's (a pin in a row).
    pub(super) fn contains(&self, view: ViewId) -> bool {
        self.view == view
            || self.list().is_some_and(|c| c.contains(view))
            || contains(&self.children, view)
    }
}

/// Whether `view` belongs to any instance under `children`.
pub(super) fn contains(children: &[Child], view: ViewId) -> bool {
    children.iter().any(|c| match c {
        Child::Node(n) => n.contains(view),
        Child::Region(r) => match &r.active {
            Active::Arm { roots, .. } => contains(roots, view),
            Active::Rows { rows } => rows.iter().any(|row| contains(&row.roots, view)),
        },
    })
}

impl Tree {
    /// The site owning `view` and the frames in force there, following
    /// `parent` (the kernel's) from the root down; `scanned` counts the
    /// rows compared on the way.
    pub fn find(
        &self,
        view: ViewId,
        parent: impl Fn(ViewId) -> Option<ViewId>,
        scanned: &mut usize,
    ) -> Option<(NodesId, Vec<Frame>)> {
        let mut frames = Vec::new();
        let mut seek = (Some(&mut frames), 0, None, false);
        let found = self.find_instance(view, parent, &mut seek, None);
        *scanned += seek.1;
        Some((found?.node, frames))
    }

    /// `view`'s site in row `pos` of `each` and rows scanned along the way.
    pub(crate) fn in_row(
        &self,
        view: ViewId,
        each: RegionsId,
        pos: usize,
        parent: impl Fn(ViewId) -> Option<ViewId>,
        guide: (&Plan, impl Fn(ViewId) -> Option<NodesId>),
    ) -> (Option<NodesId>, usize) {
        let mut seek = (None, 0, Some((each, pos)), false);
        let n = self.find_instance(view, parent, &mut seek, Some((guide.0, &guide.1)));
        (n.filter(|_| seek.3).map(|n| n.node), seek.1)
    }

    fn find_instance(
        &self,
        view: ViewId,
        parent: impl Fn(ViewId) -> Option<ViewId>,
        seek: &mut Seek<'_>,
        guide: Option<Guide<'_>>,
    ) -> Option<&NodeInst> {
        let mut buf = [view; exact_kernel::MAX_DEPTH as usize + 2];
        let (mut len, mut spill, mut at) = (1, Vec::new(), view);
        // A moved view's path runs through its declaration (LLP 1013.002 D1).
        while let Some(next) = self.declared_parent(at).or_else(|| parent(at)) {
            if len < buf.len() {
                (buf[len], len) = (next, len + 1);
            } else {
                if spill.is_empty() {
                    spill.extend_from_slice(&buf);
                }
                spill.push(next);
            }
            at = next;
        }
        let chain = if spill.is_empty() {
            &buf[..len]
        } else {
            &spill
        };
        let (mut i, mut here, mut stop) = (chain.len(), &self.children[..], None);
        while i > 0 {
            i -= 1;
            let v = chain[i];
            let step = guide.map_or(Some(None), |(p, f)| f(v).map(|s| Some((p, s, stop))))?;
            let mark = seek.0.as_deref().map_or(0, Vec::len);
            let n = locate(here, v, seek, step)?;
            if let Some(fs) = &mut seek.0 {
                fs[mark..].reverse();
            }
            if v == view {
                return Some(n);
            }
            debug_assert!(i > 0);
            (here, stop) = (&n.children[..], None);
            if let Some(list) = n.list() {
                if let Some(row) = seek.2.and_then(|(e, p)| list.row_at(e, p)) {
                    here = row.filter(|(w, _)| *w == chain[i - 1])?.1;
                    (i, stop, seek.3) = (i - 1, seek.2.map(|x| x.0), true);
                } else if let Some((reg, frame, roots)) = list.row_by_wrapper(chain[i - 1]) {
                    push(seek, || frame.clone());
                    (i, stop, here) = (i - 1, Some(reg), roots);
                }
            }
        }
        None
    }
}

impl Tree {
    /// Only regions inside the card identify its rows. An outer region may
    /// repeat the whole section while the card itself holds static rows.
    pub(crate) fn keyed_children(
        &self,
        card: ViewId,
        parent: impl Fn(ViewId) -> Option<ViewId>,
    ) -> Vec<(ViewId, &str)> {
        fn visit<'a>(
            children: &'a [Child],
            key: Option<&'a str>,
            out: &mut Vec<(ViewId, &'a str)>,
        ) {
            for child in children {
                match child {
                    Child::Node(node) => {
                        if let Some(key) = key {
                            out.push((node.view, key));
                        }
                    }
                    Child::Region(region) => match &region.active {
                        Active::Arm { roots, .. } => visit(roots, key, out),
                        Active::Rows { rows } => {
                            for row in rows {
                                visit(&row.roots, row.key.as_str(), out);
                            }
                        }
                    },
                }
            }
        }
        let mut out = Vec::new();
        if let Some(node) = self.find_instance(card, parent, &mut Default::default(), None) {
            visit(&node.children, None, &mut out);
        }
        out
    }
}
