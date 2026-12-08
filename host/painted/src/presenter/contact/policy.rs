//! CSS `touch-action` direction set and per-axis ancestor walk
//! (LLP 1057.001 §1 rule 2, §2).
use crate::paint::effective_overflow;
use exact_kernel::{Kernel, NodeKey, Overflow, TouchAction};

/// Four physical scroll directions permitted to platform panning (or kept from it).
///
/// Directions follow Pointer Events physical scroll semantics and do not mirror
/// in right-to-left layouts:
/// - `LEFT` (`pan-left`): finger moves right (`dx > 0`), `scrollLeft` decreases.
/// - `RIGHT` (`pan-right`): finger moves left (`dx < 0`), `scrollLeft` increases.
/// - `UP` (`pan-up`): finger moves down (`dy > 0`), `scrollTop` decreases.
/// - `DOWN` (`pan-down`): finger moves up (`dy < 0`), `scrollTop` increases.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanSet(u8);

impl PanSet {
    /// No directions.
    pub const NONE: Self = Self(0);
    /// `pan-left`.
    pub const LEFT: Self = Self(1 << 0);
    /// `pan-right`.
    pub const RIGHT: Self = Self(1 << 1);
    /// `pan-up`.
    pub const UP: Self = Self(1 << 2);
    /// `pan-down`.
    pub const DOWN: Self = Self(1 << 3);
    /// Both horizontal directions.
    pub const X: Self = Self(Self::LEFT.0 | Self::RIGHT.0);
    /// Both vertical directions.
    pub const Y: Self = Self(Self::UP.0 | Self::DOWN.0);
    /// Every direction.
    pub const ALL: Self = Self(Self::X.0 | Self::Y.0);

    /// Raw 4-bit mask (`LEFT=1, RIGHT=2, UP=4, DOWN=8`).
    pub const fn bits(self) -> u8 {
        debug_assert!(self.0 & !Self::ALL.0 == 0);
        self.0
    }

    pub(in crate::presenter) const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(in crate::presenter) const fn union(self, other: Self) -> Self {
        debug_assert!((self.0 | other.0) & !Self::ALL.0 == 0);
        Self(self.0 | other.0)
    }

    pub(in crate::presenter) const fn intersect(self, other: Self) -> Self {
        debug_assert!((self.0 | other.0) & !Self::ALL.0 == 0);
        Self(self.0 & other.0)
    }

    /// Directions in `self` that are not in `other`.
    pub const fn without(self, other: Self) -> Self {
        debug_assert!((self.0 | other.0) & !Self::ALL.0 == 0);
        Self(self.0 & !other.0)
    }

    /// Directions kept from platform panning (the complement within [`Self::ALL`]).
    pub const fn kept(self) -> Self {
        Self::ALL.without(self)
    }

    /// Whether every direction in `other` is set in `self`.
    pub const fn contains(self, other: Self) -> bool {
        debug_assert!((self.0 | other.0) & !Self::ALL.0 == 0);
        (self.0 & other.0) == other.0
    }

    /// Whether `self` and `other` share at least one direction.
    pub const fn intersects(self, other: Self) -> bool {
        debug_assert!((self.0 | other.0) & !Self::ALL.0 == 0);
        (self.0 & other.0) != 0
    }

    /// Physical scroll direction for a signed finger delta along `sideways` (true: X, false: Y).
    /// Returns [`Self::NONE`] when that axis delta has no sign.
    pub const fn from_delta(sideways: bool, dx: f64, dy: f64) -> Self {
        let (delta, positive, negative) = if sideways {
            (dx, Self::LEFT, Self::RIGHT)
        } else {
            (dy, Self::UP, Self::DOWN)
        };
        if delta > 0. {
            positive
        } else if delta < 0. {
            negative
        } else {
            Self::NONE
        }
    }
}

/// Physical scroll directions an authored `touch-action` gives to platform panning.
///
/// Exhaustive over [`TouchAction`] so a newly added kernel value fails to compile
/// until placed here.
pub(in crate::presenter) const fn gives(action: TouchAction) -> PanSet {
    use TouchAction as T;
    match action {
        T::Auto | T::Manipulation | T::PanXPanY | T::PanXPanYPinchZoom => PanSet::ALL,
        T::None | T::PinchZoom => PanSet::NONE,
        T::PanX | T::PanXPinchZoom => PanSet::X,
        T::PanY | T::PanYPinchZoom => PanSet::Y,
        T::PanLeft | T::PanLeftPinchZoom => PanSet::LEFT,
        T::PanRight | T::PanRightPinchZoom => PanSet::RIGHT,
        T::PanUp | T::PanUpPinchZoom => PanSet::UP,
        T::PanDown | T::PanDownPinchZoom => PanSet::DOWN,
        T::PanLeftPanY | T::PanLeftPanYPinchZoom => PanSet::LEFT.union(PanSet::Y),
        T::PanRightPanY | T::PanRightPanYPinchZoom => PanSet::RIGHT.union(PanSet::Y),
        T::PanXPanUp | T::PanXPanUpPinchZoom => PanSet::X.union(PanSet::UP),
        T::PanXPanDown | T::PanXPanDownPinchZoom => PanSet::X.union(PanSet::DOWN),
        T::PanLeftPanUp | T::PanLeftPanUpPinchZoom => PanSet::LEFT.union(PanSet::UP),
        T::PanLeftPanDown | T::PanLeftPanDownPinchZoom => PanSet::LEFT.union(PanSet::DOWN),
        T::PanRightPanUp | T::PanRightPanUpPinchZoom => PanSet::RIGHT.union(PanSet::UP),
        T::PanRightPanDown | T::PanRightPanDownPinchZoom => PanSet::RIGHT.union(PanSet::DOWN),
    }
}

const fn scrolls(overflow: Overflow) -> bool {
    matches!(overflow, Overflow::Auto | Overflow::Scroll)
}

/// Physical scroll directions permitted to platform panning for a contact on
/// `hit` (LLP 1057.001 §1 rule 2).
///
/// Intersects each axis independently from `hit` up to and including the nearest
/// ancestor whose effective overflow on that axis is `auto` or `scroll`, whether
/// or not its content overflows; `hidden` and `clip` do not end the walk.
/// One-sided: if `hit` or an ancestor link is missing, or the walk reaches the
/// live-node bound, every still-open axis is kept for the page.
/// Returns the allowed directions and the last depth reached on each axis.
pub(in crate::presenter) fn walk(kernel: &Kernel, hit: NodeKey) -> (PanSet, [usize; 2]) {
    const OPEN: usize = usize::MAX;
    let mut ends = [OPEN; 2];
    let Some(mut node) = kernel.node_by_key(hit) else {
        return (PanSet::NONE, ends);
    };
    let mut allowed = PanSet::ALL;
    let bound = kernel.live_count();
    debug_assert!(bound > 0);
    for depth in 0..bound {
        let own = gives(node.style.touch_action);
        let (ox, oy) = effective_overflow(&node);
        for (axis, overflow, end) in [(PanSet::X, ox, 0), (PanSet::Y, oy, 1)] {
            if ends[end] == OPEN {
                allowed = allowed.without(axis.without(own));
                if scrolls(overflow) {
                    ends[end] = depth;
                }
            }
        }
        if !ends.contains(&OPEN) {
            return (allowed, ends);
        }
        let Some(parent_id) = node.parent else {
            return (allowed, ends);
        };
        let Some(parent) = kernel.node(parent_id) else {
            debug_assert!(
                false,
                "dangling parent {parent_id} during touch-action walk"
            );
            break;
        };
        node = parent;
    }
    debug_assert!(
        false,
        "touch-action walk did not reach a root within {bound} live nodes"
    );
    for (axis, end) in [(PanSet::X, ends[0]), (PanSet::Y, ends[1])] {
        if end == OPEN {
            allowed = allowed.without(axis);
        }
    }
    (allowed, ends)
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
