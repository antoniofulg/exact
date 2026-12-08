//! A navigation tab built when it is first selected, as the runner shows it
//! (LLP 1075.003 §9.14; the instance tree's half is `instance/tabs.rs`).

use super::*;
use crate::instance::tabs::CarriedPanels;

impl<D: DataSource> Runner<D> {
    /// The tab panels whose contents wait for their first selection: empty
    /// in the runner until their root selects them (LLP 1075.003 §3.7). The
    /// agent's `tree` marks each `unopened`.
    pub fn unopened_tabs(&self) -> &[ViewId] {
        self.ids.tabs.waiting()
    }

    /// Covered routes whose contents were deferred during `render=build` (LLP 1038).
    pub fn waiting_routes(&self) -> &[ViewId] {
        self.ids.tabs.waiting_routes()
    }

    /// Build every tab panel now and from now on, none waiting for its first
    /// selection (LLP 1075.003 §9.14): a page rendered ahead of its runtime
    /// holds every panel, which the JS target adopts at boot.
    pub fn build_every_tab(&mut self) -> Result<CommitReceipt, RunnerError> {
        self.prepare_tabs(None)
    }

    /// Build the waiting tab panels among `panels` now, selecting none (LLP
    /// 1075.003 §9.14): a host whose container lets a person pick a tab it
    /// cannot show unbuilt asks for that tab first (UIKit's More list does
    /// nothing for a row whose navigation controller is empty).
    pub fn build_tabs(&mut self, panels: &[ViewId]) -> Result<CommitReceipt, RunnerError> {
        self.prepare_tabs(Some(panels))
    }

    fn prepare_tabs(&mut self, panels: Option<&[ViewId]>) -> Result<CommitReceipt, RunnerError> {
        // A host can prepare tabs outside an action's transaction. Their
        // requests and tasks must roll back together if preparation refuses.
        let was_poisoned = self.poisoned;
        let checkpoint = self.checkpoint();
        let prev = std::mem::replace(&mut self.projecting_tabs, panels.is_none());
        let result = match panels {
            Some(panels) => self.update_tree(true, |tree, u| tree.open_panels(u, panels)),
            None => {
                self.ids.tabs.build_every_tab();
                self.update_tree(true, |tree, u| tree.open_every_tab(u))
            }
        };
        self.projecting_tabs = prev;
        self.conclude(checkpoint, &result, was_poisoned);
        result
    }

    /// Whether each tab panel in `panels` needs a navigation controller
    /// ([`crate::instance::tabs::sites_need_navigation`]); `true` where the
    /// plan cannot tell, for a view that is no panel site the plan names (a
    /// panel whose `role` is computed): a navigation controller can show any
    /// of its routes.
    pub fn panels_need_navigation(&self, panels: &[ViewId]) -> Vec<bool> {
        // Read from the plan once: a runner's plan is fixed, and a host asks at every batch's end
        let (sites, navigation) = self.panel_navigation.get_or_init(|| {
            let sites = crate::instance::tabs::panel_sites(&self.plan);
            let navigation = crate::instance::tabs::sites_need_navigation(
                &self.plan,
                &sites,
                self.platform.host,
            );
            (sites, navigation)
        });
        panels
            .iter()
            .map(|p| {
                self.plan_site_of(*p)
                    .and_then(|s| sites.binary_search(&s).ok())
                    .is_none_or(|i| navigation[i])
            })
            .collect()
    }

    /// Panels whose first route may request an iPad split, including panels
    /// whose contents wait for selection (LLP 1127 D19).
    pub fn possible_split_panels(&self, panels: &[ViewId]) -> Vec<ViewId> {
        let sites = self
            .split_panel_sites
            .get_or_init(|| crate::instance::tabs::split_panel_sites(&self.plan));
        panels
            .iter()
            .copied()
            .filter(|&panel| {
                !sites.is_empty()
                    && self
                        .plan_site_of(panel)
                        .is_some_and(|s| sites.binary_search(&s).is_ok())
            })
            .collect()
    }

    /// The tab panels' state a reload carries: each built panel's, and what
    /// the last reload carried for one not built since.
    pub(super) fn carry_panels(&self) -> CarriedPanels {
        let carried = &self.ids.tabs.carried;
        self.tree.as_ref().map_or_else(
            || carried.clone(),
            |tree| tree.carry_panels(&self.plan, &self.sites, carried),
        )
    }
}
