//! @ref LLP 1123, the bullet "A route in place of another" (the amendment of 2026-11-27, "a presented owner waits for
//! its block"), as expo/exact-llp#549 and #562 describe this build: a route a commit shows without a transition in
//! place of another in its native container waits for the block its host gives it once the platform has placed its
//! controller. The commit's layout leaves it out, and the block's layout lays it out once, with the band the platform
//! gave it. A route the same commit made under it waits too, until the platform shows it, as a pop does. The host says
//! which stacks show their detail in place (a split's, while it is expanded and not moving its columns). A telling that
//! comes late costs layouts: a stack told in place late leaves its route laid out as it was before this rule; one told
//! out of place late keeps its route waiting until the next telling or its block. A wait always ends: with the route's
//! block, its removal, a commit that takes it out of its stack's column, or its stack told out of place. A commit that
//! changes the stack and leaves the route in its column (a pop of the route above it, a push above it) keeps it
//! waiting, since the platform places it as it shows it; one that presents a route below it hands it to that
//! presentation, where it waits for its block as a presented owner does.
//!
//! A route its host presents with a block of its own (a sheet, a popover, a full-screen presentation) waits for that
//! block too, from the commit that makes it (LLP 1123, "a presented owner waits for its block"): it is laid out once, in
//! the block its host gives in the presentation's setup, and never in flow. A sheet sized to its content is laid out
//! as before, until a trial measures it.

use super::Kernel;
use crate::error::{KernelError, LayoutError};
use crate::generated::PropId;
use crate::id::{NodeKey, ViewId};

impl Kernel {
    /// Records whether the stack whose root route is `root` shows the route above it in place (`on`): a split's
    /// detail column while the split is expanded and not moving its columns, where a route that replaces the detail
    /// arrives with no transition. A host says so as that changes; the next commit reads it (`hold_in_place`). Said
    /// off, the stack's route that waits stops waiting and is laid out in flow, since its host could not place it.
    /// Returns whether a wait ended, which the next layout lays out.
    pub fn set_stack_in_place(&mut self, root: ViewId, on: bool) -> Result<bool, KernelError> {
        let slot = self
            .arena
            .slot_of(root)
            .ok_or(LayoutError::UnknownView(root))?;
        if on {
            self.arena.blocks.in_place.insert(slot);
            return Ok(false);
        }
        self.arena.blocks.in_place.remove(slot);
        let mut ended = false;
        for route in self.column(slot) {
            if self.arena.blocks.arriving.remove(route) {
                ended |= self.set_pending(self.arena.local_id(route), false)?;
            }
        }
        Ok(ended)
    }

    /// After a commit and before its layout: where the commit made (`created`) the route
    /// above the root of a stack shown in place, each route of the stack's column the commit made waits for its block
    /// (`set_pending`) unless it has one: the platform places the column's top without a transition, and a route under
    /// it only as it shows it. A route that waits from an earlier commit stops where this one took it out of every such
    /// column: laid out in flow, as a route its host never placed is, where its stack's root is gone, and waiting on as
    /// a presented owner does where a route presented below it put it in that presentation. The routes that now wait.
    pub fn hold_in_place(&mut self, created: &[NodeKey]) -> Vec<ViewId> {
        let stacks: Vec<u32> = self.arena.blocks.in_place.iter().collect();
        let columns: Vec<u32> = stacks.iter().flat_map(|&root| self.column(root)).collect();
        let waiting: Vec<u32> = self.arena.blocks.arriving.iter().collect();
        for slot in waiting {
            if self.arena.blocks.pending(slot) && columns.contains(&slot) {
                continue;
            }
            self.arena.blocks.arriving.remove(slot);
            // A route a presentation now holds waits on for its block, as a presented owner does
            if !self.presented_below(slot) {
                let _ = self.set_pending(self.arena.local_id(slot), false);
            }
        }
        let mut held = Vec::new();
        for root in stacks {
            let Some(&base) = self.column(root).first() else {
                continue;
            };
            if !created.contains(&self.arena.key(base)) {
                continue;
            }
            for route in self.hold_column(base, created) {
                self.arena.blocks.arriving.insert(route);
                held.push(self.arena.local_id(route));
            }
        }
        held
    }

    /// After a commit and before its layout, where its host lays its presentations out itself
    /// (the painted hosts): each route the commit changed (`touched`) that its host now presents, and that holds the
    /// block its host gave it in the document's surface as a page's route, gives that block back and waits for the
    /// one its presentation gives, so it is never laid out as a presentation in the page's geometry (LLP 1123, "a
    /// presented owner waits for its block"). The routes that now wait.
    pub fn hold_newly_presented(&mut self, touched: &[NodeKey]) -> Vec<ViewId> {
        let mut held = Vec::new();
        for &key in touched {
            let Some(slot) = self.arena.resolve(key) else {
                continue;
            };
            let props = self.arena.props(slot);
            let paged = self.arena.blocks.space(slot) == Some(crate::BlockSpace::Document);
            if props.presentation().is_none()
                || props.str(PropId::NavigationKey).is_none()
                || !paged
            {
                continue;
            }
            // The route and each route its column holds above it but one in a container of its own: those the page
            // held, and one the same commit made, which the presentation shows
            for route in std::iter::once(slot).chain(self.column(slot)) {
                if route != slot && self.arena.blocks.space(route) == Some(crate::BlockSpace::Own) {
                    continue;
                }
                let view = self.arena.local_id(route);
                if self.set_host_block(view, None).is_ok()
                    && self.set_pending(view, true).unwrap_or(false)
                {
                    held.push(view);
                }
            }
        }
        held
    }

    /// After a commit and before its layout: each route the commit made that its host presents
    /// with a block of its own waits for that block (`set_pending`) unless it has one: a route `navigationPresentation`
    /// presents, and each route above it in its column, which the platform shows only as a pop does. The host gives the
    /// block in the presentation's setup. The wait ends with the block or the route's removal; a presentation the
    /// platform declines leaves its route waiting, never in flow. A sheet with a `fit-content` detent waits too where
    /// its host measures it in a trial (`trial_fits`, `solve_owner_fit`, LLP 1123 D7); elsewhere it is laid out as
    /// before, its host sizing it by its route's laid-out content. The routes that now wait.
    pub fn hold_presented(&mut self, created: &[NodeKey], trial_fits: bool) -> Vec<ViewId> {
        let mut held = Vec::new();
        for &key in created {
            let Some(slot) = self.arena.resolve(key) else {
                continue;
            };
            let props = self.arena.props(slot);
            let fits = props.str(PropId::NavigationSizing) == Some("fitted")
                || (props.str(PropId::NavigationDetent))
                    .is_some_and(|d| d.split_whitespace().any(|w| w == "fit-content"));
            if props.presentation().is_none()
                || props.str(PropId::NavigationKey).is_none()
                || (fits && !trial_fits)
            {
                continue;
            }
            let routes = self.hold_column(slot, created);
            held.extend(routes.into_iter().map(|route| self.arena.local_id(route)));
        }
        held
    }

    /// Makes each route of the column from `base` up that the commit made (`created`) wait for its block
    /// (`set_pending`) unless it has one: the platform places the column's top, and a route under it only as a pop
    /// shows it. The routes that now wait.
    fn hold_column(&mut self, base: u32, created: &[NodeKey]) -> Vec<u32> {
        let column: Vec<u32> = std::iter::once(base).chain(self.column(base)).collect();
        (column.into_iter())
            .filter(|&route| {
                created.contains(&self.arena.key(route))
                    && self
                        .set_pending(self.arena.local_id(route), true)
                        .unwrap_or(false)
            })
            .collect()
    }

    /// Whether a route presented over its stack lies below `route` in it, which puts `route` in that presentation's
    /// column.
    fn presented_below(&self, route: u32) -> bool {
        let Some(parent) = self.arena.parent(route) else {
            return false;
        };
        let props = |slot: u32| self.arena.props(slot);
        (self.arena.children(parent).iter().copied())
            .take_while(|s| *s != route)
            .any(|s| {
                props(s).str(PropId::NavigationKey).is_some() && props(s).presentation().is_some()
            })
    }

    /// The routes in the column above the stack's root `root`, base first: its following siblings that are routes, as
    /// the runner reads a stack (`pane_locations`), up to the first one presented over the column.
    fn column(&self, root: u32) -> Vec<u32> {
        let Some(parent) = self.arena.parent(root) else {
            return Vec::new();
        };
        let props = |slot: u32| self.arena.props(slot);
        (self.arena.children(parent).iter().copied())
            .skip_while(|s| *s != root)
            .skip(1)
            .filter(|s| props(*s).str(PropId::NavigationKey).is_some())
            .take_while(|s| props(*s).presentation().is_none())
            .collect()
    }

    /// Whether `view` lies in a subtree that waits for its block (`set_pending`): no layout reaches it until then, so a
    /// claim on it moves nothing.
    pub fn inside_pending(&self, view: ViewId) -> bool {
        let mut slot = self.arena.slot_of(view);
        while let Some(s) = slot {
            if self.arena.blocks.pending(s) {
                return true;
            }
            slot = self.arena.parent(s);
        }
        false
    }
}

#[cfg(test)]
#[path = "in_place_tests.rs"]
mod tests;
