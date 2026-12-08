//! What hosts' reports change of the geometry facts' inputs (LLP 1123 D6). A report that changes
//! only what a fact reads as the host gave it, a window map, reserved regions or chrome, is
//! compared at the layout count it finds; one that changes what a layout measures (a band, its
//! contributions, margins, a keyboard, targets, segments, bar regions, a configuration) is compared
//! only once a layout stands after it, whether or not a style owes one, so no fact reads the
//! report's inputs against the frames of the layout before it.

use super::owner_update::OwnerUpdate;
use super::session_update::SessionUpdate;
use super::Kernel;
use crate::arena::NodeArena;
use crate::id::{IdMap, ViewId};

/// The last report of each owner's host and of the session's, and what they changed.
#[derive(Default, Clone)]
pub(super) struct Reports {
    /// Advanced by each accepted report that changes one of the facts' inputs.
    revision: u64,
    /// An accepted report owes a layout that has not yet stood.
    awaiting: bool,
    owners: IdMap<ViewId, OwnerUpdate>,
    session: Option<SessionUpdate>,
}

impl Reports {
    /// A layout stood: the reports before it are laid out, and an owner that is gone is forgotten.
    pub(super) fn laid_out(&mut self, arena: &NodeArena) {
        self.awaiting = false;
        self.owners.retain(|&view, _| arena.slot_of(view).is_some());
    }

    /// Whether `update` differs from the last report of `view`'s owner.
    pub(super) fn owner_changes(&self, view: ViewId, update: &OwnerUpdate) -> bool {
        self.owners.get(&view) != Some(update)
    }

    /// `update`, which changed the last report of `view`'s owner, accepted; `owed`: whether it
    /// owes a layout.
    pub(super) fn owner(&mut self, view: ViewId, update: OwnerUpdate, owed: bool) {
        let measured = self
            .owners
            .get(&view)
            .is_none_or(|last| !owner_measured_eq(last, &update));
        self.owners.insert(view, update);
        self.changed(owed || measured);
    }

    /// Whether `update` differs from the session's last report.
    pub(super) fn session_changes(&self, update: &SessionUpdate) -> bool {
        self.session.as_ref() != Some(update)
    }

    /// `update`, which changed the session's last report, accepted.
    pub(super) fn session(&mut self, update: SessionUpdate, owed: bool) {
        let measured = self
            .session
            .as_ref()
            .is_none_or(|last| !session_measured_eq(last, &update));
        self.session = Some(update);
        self.changed(owed || measured);
    }

    /// A report that changed what a fact reads, accepted; `laid`: whether the facts wait for a
    /// layout after it.
    pub(super) fn changed(&mut self, laid: bool) {
        self.revision += 1;
        self.awaiting |= laid;
    }
}

impl Kernel {
    /// How many accepted reports have changed what a geometry fact reads (LLP 1123 D6). A runner
    /// compares the facts again when it moves, as when the layout count does.
    pub fn facts_revision(&self) -> u64 {
        self.reports.revision
    }

    /// Whether an accepted report changed what a layout measures and no layout has stood since:
    /// the facts wait for one, and a host lays out for it, though no style owes it, while a
    /// geometry resource is awake to read them (`Runner::facts_owe_layout`).
    pub fn facts_await_layout(&self) -> bool {
        self.reports.awaiting
    }
}

/// Whether `a` and `b` agree on every field that a layout measures (all fields except `window_map`,
/// `regions`, and `chrome`), compared directly without cloning either update.
fn owner_measured_eq(a: &OwnerUpdate, b: &OwnerUpdate) -> bool {
    a.band == b.band
        && a.contributions == b.contributions
        && a.targets == b.targets
        && a.margins == b.margins
        && a.keyboard == b.keyboard
        && a.segments == b.segments
        && a.bar_regions == b.bar_regions
        && a.configuration == b.configuration
        && a.paired == b.paired
        && a.holds_editor == b.holds_editor
        && a.bounds == b.bounds
}

/// Whether `a` and `b` agree on every field that a layout measures (all fields except `window_map`,
/// `regions`, `chrome`, `keyboard_tracking`, and `scroll_facts`), compared directly without cloning
/// either update.
fn session_measured_eq(a: &SessionUpdate, b: &SessionUpdate) -> bool {
    a.band == b.band
        && a.targets == b.targets
        && a.keyboard == b.keyboard
        && a.keyboard_policy == b.keyboard_policy
        && a.configuration == b.configuration
        && a.margins == b.margins
        && a.owner_margins == b.owner_margins
}
