//! The owner update (@ref LLP 1123 D2): what an owner's host reports beside
//! its block, one entry per owner, every field from the same native layout
//! pass, applied whole or refused whole. Its encoding is the hosts' shared
//! wire form, which the Apple host's `exact_host_covers` and `exact_view`
//! carry.

use super::provenance::{Contribution, Operation};
use super::{
    Kernel, Keyboard, KeyboardReport, OwnerMargins, PairedSearch, RegionKind, ReservedRegion,
    WindowCorners, WindowMap,
};
use crate::error::{KernelError, LayoutError};
use crate::id::IdMap;
use crate::style::env::{Rect, SegmentGrid};
use crate::style::targets::{ChainEntry, NativeTarget, NativeTargets, Relation};
use crate::wire::codec::{Reader, Writer};
use crate::ViewId;

/// What one owner's host reports beside its block (D2).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OwnerUpdate {
    /// The owner view's raw `safeAreaInsets`, top right bottom left, with
    /// Exact's contributions in them; `None` while unavailable (D3, D9).
    pub band: Option<[f32; 4]>,
    /// Exact's contributions to the band (D11).
    pub contributions: Vec<Contribution>,
    /// The owner's native chain and relational targets (D9).
    pub targets: NativeTargets,
    /// Its margins as UIKit gives them (D8), `None` where its host reports
    /// none.
    pub margins: Option<OwnerMargins>,
    /// Its keyboard in its block's space (D7), shown or dismissed, or nothing where the host
    /// does not know.
    pub keyboard: KeyboardReport,
    /// Its segments (D16), `None` where it lies on one.
    pub segments: Option<SegmentGrid>,
    /// UIKit's bar layout region on each edge of its view, top right bottom left (D12), `None`
    /// where its host has none.
    pub bar_regions: [Option<BarRegion>; 4],
    /// Its chrome (D6's `chrome`), `None` where its host reports none.
    pub chrome: Option<OwnerChrome>,
    /// Its view's map into its window (D6's `"window"` space), from the origin its block's space
    /// starts at; `None` out of a window or where its host reports none.
    pub window_map: Option<WindowMap>,
    /// Its configuration's identity: its bars, title display mode, size classes, orientation and
    /// window size, which the largest band an `observed-max` reader reads is kept for (D9);
    /// `None` where its host reports none.
    pub configuration: Option<u64>,
    /// The reserved regions of its view (D16), active and inactive, in its block's space; `None`
    /// where its host has none to report, as UIKit before iOS 27.1, and empty where it has.
    pub regions: Option<Vec<ReservedRegion>>,
    /// Where a paired search receives in the owner, what its host reports of it (LLP 1127.000 D2,
    /// [`PairedSearch`]); its band is then the ordinary band, sourced apart from UIKit's raw one.
    pub paired: Option<PairedSearch>,
    /// Whether the owner holds the keyboard's editor, the first responder lying in its view (D7): a
    /// toolbar placed on the keyboard rides the keys only in the owner that holds it.
    pub holds_editor: bool,
    /// The owner view's bounds `(width, height)` that `keyboard` was converted into, where its host
    /// reports them (D2, D7): the bounds a keyboard's occupancy and an at-most block's cap are
    /// measured on.
    pub bounds: Option<(f32, f32)>,
    /// UIKit's `UITrackingLayoutGuide` near/away edge state for this owner's keyboard (D6, D7).
    pub keyboard_tracking: Option<KeyboardTracking>,
    /// Native insets and guides of scrollers inside this owner, each in its scroller's native
    /// coordinates (D6, D14).
    pub scroll_facts: Vec<(ViewId, ScrollGeometry)>,
    /// Side safe-area depth consumed by native list layouts inside this owner (D9, D14, D15).
    pub consumed_bands: Vec<(ViewId, [f32; 4])>,
}

/// UIKit's `UITrackingLayoutGuide` near/away edge state for a keyboard (LLP 1123 D6, D7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyboardTracking {
    /// Whether the keyboard is near each edge, top right bottom left.
    pub near: [bool; 4],
    /// Whether the keyboard is away from each edge, top right bottom left.
    pub away: [bool; 4],
}

/// Native insets and guides of a scroller, in its native coordinates (LLP 1123 D6, D14).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrollGeometry {
    /// `UIScrollView.adjustedContentInset` (or equivalent), top right bottom left.
    pub adjusted_content_inset: [f32; 4],
    /// `UIScrollView.frameLayoutGuide.layoutFrame`, x y width height.
    pub frame_layout_guide: [f32; 4],
    /// `UIScrollView.contentLayoutGuide.layoutFrame`, x y width height.
    pub content_layout_guide: [f32; 4],
}

impl ScrollGeometry {
    pub(super) fn refusal(&self) -> Option<&'static str> {
        let finite = self
            .adjusted_content_inset
            .iter()
            .chain(&self.frame_layout_guide)
            .chain(&self.content_layout_guide)
            .all(|v| v.is_finite());
        let sizes_ok = self.frame_layout_guide[2] >= 0.0
            && self.frame_layout_guide[3] >= 0.0
            && self.content_layout_guide[2] >= 0.0
            && self.content_layout_guide[3] >= 0.0;
        (!finite || !sizes_ok).then_some(
            "a scroller's geometry fact holds a nonfinite number or a negative guide size",
        )
    }
}

/// What an owner's host reports of its chrome (D6's `chrome`, D4, D15), which no layout reads:
/// each quantity `None` where the host does not have it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OwnerChrome {
    /// The edge UIKit prefers for the iPhone Duo's vertical bar, the owner view's
    /// `verticalBarEdge` trait (iOS 27.1), whether or not the bar shows.
    pub vertical_bar_edge: Option<VerticalBarEdge>,
    /// Whether the sidebar of the tab controller holding the owner is available
    /// (`UITabBarController.Sidebar.isAvailable`, iOS 27), which is not whether it shows.
    pub sidebar_available: Option<bool>,
    /// The unobscured area of the owner's screen to the top left of its camera housing
    /// (`NSScreen.auxiliaryTopLeftArea`), x y width height in the owner's space: an empty
    /// rectangle where the screen has none there, `None` where the host has no such quantity.
    pub auxiliary_top_left: Option<[f32; 4]>,
    /// The unobscured area of the owner's screen to the top right of its camera housing
    /// (`NSScreen.auxiliaryTopRightArea`), x y width height in the owner's space: an empty
    /// rectangle where the screen has none there, `None` where the host has no such quantity.
    pub auxiliary_top_right: Option<[f32; 4]>,
    /// The overscan compensation in effect on the owner's screen (`UIScreen.overscanCompensation`,
    /// tvOS), `None` where the host has no such quantity (D16).
    pub overscan: Option<Overscan>,
}

impl OwnerChrome {
    /// Why the chrome is refused, if it is: an auxiliary area with a nonfinite number or a
    /// negative size.
    pub(super) fn refusal(&self) -> Option<&'static str> {
        let bad = |r: &[f32; 4]| !r.iter().all(|v| v.is_finite()) || r[2] < 0.0 || r[3] < 0.0;
        let areas = [self.auxiliary_top_left, self.auxiliary_top_right];
        areas.iter().flatten().any(bad).then_some(
            "an auxiliary area with a nonfinite number or a negative size; report each as AppKit gives it, converted to the owner's space",
        )
    }
}

/// UIKit's `UIVerticalBarEdge`, by its raw value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalBarEdge {
    /// No vertical bar is placed here.
    Unspecified,
    /// The bar is on the leading edge.
    Leading,
    /// The bar is on the trailing edge.
    Trailing,
}

impl VerticalBarEdge {
    /// Every edge, by its raw value.
    pub const ALL: [VerticalBarEdge; 3] = [Self::Unspecified, Self::Leading, Self::Trailing];

    /// Its name in D6's `chrome.verticalBarEdge`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Unspecified => "unspecified",
            Self::Leading => "leading",
            Self::Trailing => "trailing",
        }
    }
}

/// UIKit's `UIScreen.OverscanCompensation`, by its raw value (D16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overscan {
    /// The screen scales the content into the overscan-safe area.
    Scale,
    /// The screen's bounds are inset by the overscan zone.
    InsetBounds,
    /// No compensation: the content fills the screen, and the safe area holds the zone.
    None,
}

impl Overscan {
    /// Every mode, by its raw value.
    pub const ALL: [Overscan; 3] = [Self::Scale, Self::InsetBounds, Self::None];

    /// Its name in D6's `chrome.overscan`, the word of the `overscan` attribute that asks for it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Scale => "scale",
            Self::InsetBounds => "inset-bounds",
            Self::None => "none",
        }
    }
}

/// UIKit's bar layout region on one edge of an owner's view (D12, "Region"): how far in from
/// that edge it begins, and how far in from the two edges beside it it runs, in their order
/// (left and right for the top or bottom, top and bottom for a side), all in points.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BarRegion {
    /// How far in from its edge it begins.
    pub distance: f32,
    /// How far in from the two edges beside it it runs, in their order.
    pub sides: [f32; 2],
}

impl Kernel {
    /// Apply the owner update of the owner whose root is `view` (LLP 1123
    /// D2), after its block: every field, or none where
    /// [`Kernel::check_owner_update`] refuses one. Returns whether a layout
    /// is owed.
    pub fn update_owner(&mut self, view: ViewId, update: OwnerUpdate) -> Result<bool, KernelError> {
        self.check_owner_update(view, &update)?;
        // A report that changes what a geometry fact reads (LLP 1123 D6)
        let kept = self
            .reports
            .owner_changes(view, &update)
            .then(|| update.clone());
        let owed = self.apply_owner_update(view, update)?;
        if let Some(kept) = kept {
            self.reports.owner(view, kept, owed);
        }
        Ok(owed)
    }

    /// Every field of `update`, checked, set for `view`'s owner; whether a layout is owed.
    pub(super) fn apply_owner_update(
        &mut self,
        view: ViewId,
        update: OwnerUpdate,
    ) -> Result<bool, KernelError> {
        let mut owed = self.set_owner_targets(view, update.targets)?;
        owed |= self.set_owner_margins(view, update.margins)?;
        owed |= self.set_owner_segments(view, update.segments)?;
        owed |= self.set_owner_band(view, update.band, &update.contributions)?;
        owed |= self.set_owner_keyboard_report(view, update.keyboard, update.bounds)?;
        owed |= self.set_owner_paired(view, update.paired)?;
        owed |= self.set_owner_holds_editor(view, update.holds_editor)?;
        owed |= self.set_owner_bar_regions(view, update.bar_regions)?;
        self.set_owner_chrome(view, update.chrome)?;
        let slot = self.arena.slot_of(view);
        if let Some(s) = slot {
            self.set_owner_tracking_and_scrollers(
                s,
                update.keyboard_tracking,
                update.scroll_facts,
                update.consumed_bands,
            );
        }
        let moved = slot.is_some_and(|s| {
            let obs = &self.arena.observations;
            let has_occlusion = |rs: Option<&[ReservedRegion]>| {
                rs.is_some_and(|list| {
                    list.iter()
                        .any(|r| r.active && r.kind == RegionKind::Occlusion)
                })
            };
            let corner_active = obs
                .margins
                .get(&s)
                .and_then(|m| m.corners)
                .is_some_and(|c| c.radii.iter().any(|&r| r > 0.0))
                || has_occlusion(obs.regions.get(&s).map(|r| &**r))
                || has_occlusion(update.regions.as_deref());
            corner_active
                && (obs.window_maps.get(&s) != update.window_map.as_ref()
                    || obs.regions.get(&s).map(|r| &**r) != update.regions.as_deref())
        });
        self.set_window_map(slot, update.window_map);
        owed |= slot.is_some_and(|s| self.track_band(Some(s), update.configuration));
        if let Some(s) = slot {
            self.set_regions(Some(s), update.regions);
            // A box's corner variants read where its owner lies in its window and the regions
            // that occlude it (D8), so a change to either moves only those readers
            if moved {
                let bits = super::observe::corners_bits();
                let observations = &mut self.arena.observations;
                owed |= observations
                    .forget_readings(&self.arena.readers.observed, bits, |o| o == Some(s));
            }
        }
        Ok(owed)
    }

    /// Why [`Kernel::update_owner`] would refuse `update` for `view`'s
    /// owner, as each field's setter refuses it, changing nothing. A host
    /// checks every update of a call with it before the call changes
    /// anything, since no block and no other owner's update changes what it
    /// checks. The host refuses two for one owner itself, as the first
    /// changes the generations the second is checked against.
    pub fn check_owner_update(
        &self,
        view: ViewId,
        update: &OwnerUpdate,
    ) -> Result<(), KernelError> {
        let slot = self
            .arena
            .slot_of(view)
            .ok_or(LayoutError::UnknownView(view))?;
        super::observe::check_band(update.band.as_ref(), &update.contributions)?;
        let none = IdMap::default();
        let seen = self.arena.observations.targets.seen(slot).unwrap_or(&none);
        if let Some(why) = update.targets.refusal(seen) {
            return Err(LayoutError::NativeTarget(why).into());
        }
        if let Some(m) = &update.margins {
            super::margins::check(m)?;
        }
        if let KeyboardReport::Shown(k) = &update.keyboard {
            super::keyboard::check(k)?;
        }
        if let Some((w, h)) = update.bounds {
            if !w.is_finite() || !h.is_finite() || w < 0.0 || h < 0.0 {
                return Err(LayoutError::Keyboard(
                    "the owner bounds are not finite or are negative; report the view's width and \
                     height in points",
                )
                .into());
            }
        }
        super::keyboard::check_paired(update.paired.as_ref())?;
        if let Some(why) = update.segments.as_ref().and_then(SegmentGrid::refusal) {
            return Err(LayoutError::OwnerSegments(why).into());
        }
        if let Some(why) = update.chrome.as_ref().and_then(OwnerChrome::refusal) {
            return Err(LayoutError::NativeTarget(why).into());
        }
        if let Some(why) = WindowMap::refusal(update.window_map.as_ref()) {
            return Err(LayoutError::NativeTarget(why).into());
        }
        if let Some(why) = super::regions::refusal(update.regions.as_deref()) {
            return Err(LayoutError::NativeTarget(why).into());
        }
        if let Some(why) = check_scroll_facts(&update.scroll_facts) {
            return Err(LayoutError::NativeTarget(why).into());
        }
        if let Some(why) = check_consumed_bands(&update.consumed_bands) {
            return Err(LayoutError::NativeTarget(why).into());
        }
        super::bar::check_regions(&update.bar_regions)
    }
}

impl Kernel {
    /// Set the chrome of the owner whose root is `view` (D6's `chrome`), which a host reports
    /// with the owner's other fields through [`Kernel::update_owner`]. No layout reads it.
    pub fn set_owner_chrome(
        &mut self,
        view: ViewId,
        chrome: Option<OwnerChrome>,
    ) -> Result<(), KernelError> {
        let slot = (self.arena.slot_of(view)).ok_or(LayoutError::UnknownView(view))?;
        let store = &mut self.arena.observations.chrome;
        match chrome {
            Some(c) => store.insert(slot, c),
            None => store.remove(&slot),
        };
        Ok(())
    }

    /// The chrome of the owner holding the box `view` (D6's `chrome`), or the session's where the
    /// box lies outside every owner and the session host reported chrome (e.g. a single-column
    /// macOS window).
    pub fn owner_chrome(&self, view: ViewId) -> Option<OwnerChrome> {
        let slot = self.arena.slot_of(view)?;
        match super::area::holder(&self.arena, slot) {
            super::area::Holder::Owner(owner) => {
                self.arena.observations.chrome.get(&owner).copied()
            }
            super::area::Holder::Session => self.arena.observations.session_chrome,
            super::area::Holder::TopLayer(_) => None,
        }
    }

    /// The keyboard tracking state (`near`/`away` edges) of the owner holding `view`, or the
    /// session's outside every owner (D6, D7).
    pub fn keyboard_tracking(&self, view: ViewId) -> Option<KeyboardTracking> {
        let slot = self.arena.slot_of(view)?;
        match super::area::holder(&self.arena, slot) {
            super::area::Holder::Owner(owner) => self
                .arena
                .observations
                .keyboard_tracking
                .get(&owner)
                .copied(),
            super::area::Holder::Session => self.arena.observations.session_keyboard_tracking,
            super::area::Holder::TopLayer(_) => None,
        }
    }

    /// Native insets and guides last reported for scroller `view` (D6, D14).
    pub fn scroll_geometry(&self, view: ViewId) -> Option<ScrollGeometry> {
        let slot = self.arena.slot_of(view)?;
        match super::area::holder(&self.arena, slot) {
            super::area::Holder::Owner(owner) => self
                .arena
                .observations
                .owner_scroll_facts
                .get(&owner)
                .and_then(|m| m.get(&view))
                .copied(),
            super::area::Holder::Session => self
                .arena
                .observations
                .session_scroll_facts
                .get(&view)
                .copied(),
            super::area::Holder::TopLayer(_) => None,
        }
    }

    /// Safe-area depth last reported as consumed by native layout on `view` (D9, D14, D15).
    pub fn consumed_band(&self, view: ViewId) -> Option<[f32; 4]> {
        let slot = self.arena.slot_of(view)?;
        match super::area::holder(&self.arena, slot) {
            super::area::Holder::Owner(owner) => self
                .arena
                .observations
                .owner_consumed_bands
                .get(&owner)
                .and_then(|m| m.get(&view))
                .copied(),
            _ => None,
        }
    }

    fn set_owner_tracking_and_scrollers(
        &mut self,
        owner: u32,
        tracking: Option<KeyboardTracking>,
        scroll_facts: Vec<(ViewId, ScrollGeometry)>,
        consumed_bands: Vec<(ViewId, [f32; 4])>,
    ) {
        let obs = &mut self.arena.observations;
        match tracking {
            Some(t) => {
                obs.keyboard_tracking.insert(owner, t);
            }
            None => {
                obs.keyboard_tracking.remove(&owner);
            }
        }
        if scroll_facts.is_empty() {
            obs.owner_scroll_facts.remove(&owner);
        } else {
            obs.owner_scroll_facts
                .insert(owner, scroll_facts.into_iter().collect());
        }
        if consumed_bands.is_empty() {
            obs.owner_consumed_bands.remove(&owner);
        } else {
            obs.owner_consumed_bands
                .insert(owner, consumed_bands.into_iter().collect());
        }
    }
}

impl OwnerUpdate {
    /// The update `bytes` encode ([`OwnerUpdate::encode`]); why they are
    /// refused, where they are.
    pub fn decode(bytes: &[u8]) -> Result<OwnerUpdate, &'static str> {
        let mut r = Reader::new(bytes);
        let update = read(&mut r).ok_or(
            "an owner update is truncated, holds a presence byte other than 0 or 1, or names \
             an unknown relation, operation, keyboard state or vertical bar edge; encode it as \
             `OwnerUpdate::encode` does",
        )?;
        match r.is_empty() {
            true => Ok(update),
            false => Err("an owner update has bytes past its end; send one update per record"),
        }
    }

    /// The update as the hosts' wire form: each field in order, an optional
    /// one after a presence byte, a list after its `u32` count, numbers
    /// little-endian. Insets are four `f32`s, top, right, bottom, left, and
    /// a keyboard's frame and a rect four `f32`s, x, y, width, height. A
    /// contribution is its node (`u32`), its operation's index in
    /// [`Operation::ALL`] (`u8`) and its effect (insets); a target its id
    /// (`u64`), its generation (`u64`), its optional insets and its optional
    /// frame in its window (a rect); a chain entry
    /// a target and its kinds' bits (`u8`, `Kind::bit`); a relation its
    /// index in [`Relation::ALL`] (`u8`) and a target; the margins their
    /// root and plain insets, then the optional minimum insets, the
    /// optional readable width (`f32`) and the optional window corners
    /// (width, height and four radii, six `f32`s); the
    /// keyboard a byte, 0 unreported, 1 dismissed or 2 shown, a shown one's
    /// frame and a docked byte, 0 or 1, after it; segments their columns
    /// and rows (`u8` each) and the `cols × rows` rects, row-major; then each edge's bar region,
    /// top right bottom left, its distance and its two sides (`f32` each); then the chrome, its
    /// vertical bar edge's raw value (`u8`), its sidebar's availability (a byte, 0 or 1) and its
    /// auxiliary areas, top left then top right (a rect each), each optional; then the window map after a presence byte, its six terms `f32` each, the
    /// configuration's identity after one, a `u64`, the reserved regions after one, as
    /// `regions_out` writes them, the paired search after one, its field after another (a rect),
    /// and whether the owner holds the keyboard's editor, a byte, 0 or 1, and finally the owner
    /// view's bounds after a presence byte, width and height (`f32` each). The host and runtime
    /// encode and decode this payload in lockstep, so every trailing presence byte is required.
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new();
        optional(&mut w, self.band.as_ref(), |w, b| floats(w, b));
        w.u32(self.contributions.len() as u32);
        for c in &self.contributions {
            w.u32(c.node);
            w.u8(c.operation as u8);
            floats(&mut w, &c.effect);
        }
        targets_out(&mut w, &self.targets);
        margins_out(&mut w, self.margins.as_ref());
        keyboard_out(&mut w, &self.keyboard);
        optional(&mut w, self.segments.as_ref(), |w, g| {
            w.u8(g.cols);
            w.u8(g.rows);
            for r in &g.rects {
                floats(w, &[r.x, r.y, r.width, r.height]);
            }
        });
        for region in &self.bar_regions {
            optional(&mut w, region.as_ref(), |w, r| {
                w.f32(r.distance);
                w.f32(r.sides[0]);
                w.f32(r.sides[1]);
            });
        }
        optional(&mut w, self.chrome.as_ref(), |w, c| {
            optional(w, c.vertical_bar_edge.as_ref(), |w, e| w.u8(*e as u8));
            optional(w, c.sidebar_available.as_ref(), |w, a| w.u8(u8::from(*a)));
            optional(w, c.auxiliary_top_left.as_ref(), |w, r| floats(w, r));
            optional(w, c.auxiliary_top_right.as_ref(), |w, r| floats(w, r));
            optional(w, c.overscan.as_ref(), |w, o| w.u8(*o as u8));
        });
        window_map_out(&mut w, self.window_map.as_ref());
        optional(&mut w, self.configuration.as_ref(), |w, c| w.u64(*c));
        regions_out(&mut w, self.regions.as_deref());
        optional(&mut w, self.paired.as_ref(), |w, p| {
            optional(w, p.field.as_ref(), |w, f| floats(w, f));
        });
        w.u8(u8::from(self.holds_editor));
        optional(&mut w, self.bounds.as_ref(), |w, (bw, bh)| {
            w.f32(*bw);
            w.f32(*bh);
        });
        if self.keyboard_tracking.is_some()
            || !self.scroll_facts.is_empty()
            || !self.consumed_bands.is_empty()
        {
            keyboard_tracking_out(&mut w, self.keyboard_tracking.as_ref());
            scroll_facts_out(&mut w, &self.scroll_facts);
            consumed_bands_out(&mut w, &self.consumed_bands);
        }
        w.into_vec()
    }
}

/// A registered target (D9, "Registration") as the hosts' wire form
/// carries it: its name's length (`u8`) and its bytes, then the target after
/// a presence byte, none where the registration is disposed of. Why `bytes`
/// are refused, where they are.
pub fn decode_registration(bytes: &[u8]) -> Result<(String, Option<NativeTarget>), &'static str> {
    let mut r = Reader::new(bytes);
    let read = |r: &mut Reader<'_>| {
        let len = usize::from(r.u8().ok()?);
        let name = (0..len).map(|_| r.u8().ok()).collect::<Option<Vec<u8>>>()?;
        let name = String::from_utf8(name).ok()?;
        let target = match present(r)? {
            true => Some(target_in(r)?),
            false => None,
        };
        Some((name, target))
    };
    match (read(&mut r), r.is_empty()) {
        (Some(registration), true) => Ok(registration),
        _ => Err("a registered target is truncated, malformed or followed by bytes; encode it as `encode_registration` does"),
    }
}

/// `name`'s registration of `target`, or its disposal (`None`), in the form
/// [`decode_registration`] reads.
pub fn encode_registration(name: &str, target: Option<&NativeTarget>) -> Vec<u8> {
    let mut w = Writer::new();
    w.u8(name.len().min(255) as u8);
    name.bytes().take(255).for_each(|b| w.u8(b));
    optional(&mut w, target, target_out);
    w.into_vec()
}

fn read(r: &mut Reader<'_>) -> Option<OwnerUpdate> {
    let band = optional_four(r)?;
    let mut contributions = Vec::new();
    for _ in 0..r.u32().ok()? {
        let node = r.u32().ok()?;
        let operation = *Operation::ALL.get(usize::from(r.u8().ok()?))?;
        contributions.push(Contribution {
            node,
            operation,
            effect: four(r)?,
        });
    }
    let targets = targets_in(r)?;
    let margins = margins_in(r)?;
    let keyboard = keyboard_in(r)?;
    let segments = match present(r)? {
        true => {
            let (cols, rows) = (r.u8().ok()?, r.u8().ok()?);
            let mut rects = Vec::new();
            for _ in 0..usize::from(cols) * usize::from(rows) {
                let [x, y, width, height] = four(r)?;
                rects.push(Rect {
                    x,
                    y,
                    width,
                    height,
                });
            }
            Some(SegmentGrid { cols, rows, rects })
        }
        false => None,
    };
    let mut bar_regions = [None; 4];
    for region in &mut bar_regions {
        if present(r)? {
            let [distance, a, b] = [r.f32().ok()?, r.f32().ok()?, r.f32().ok()?];
            *region = Some(BarRegion {
                distance,
                sides: [a, b],
            });
        }
    }
    let chrome = match present(r)? {
        true => Some(OwnerChrome {
            vertical_bar_edge: match present(r)? {
                true => Some(*VerticalBarEdge::ALL.get(usize::from(r.u8().ok()?))?),
                false => None,
            },
            sidebar_available: match present(r)? {
                true => Some(present(r)?),
                false => None,
            },
            auxiliary_top_left: optional_four(r)?,
            auxiliary_top_right: optional_four(r)?,
            // A raw value past UIKit's three is a mode this kernel does not know: none
            overscan: match present(r)? {
                true => Overscan::ALL.get(usize::from(r.u8().ok()?)).copied(),
                false => None,
            },
        }),
        false => None,
    };
    let window_map = window_map_in(r)?;
    let configuration = configuration_in(r)?;
    let regions = regions_in(r)?;
    let paired = match present(r)? {
        true => Some(PairedSearch {
            field: optional_four(r)?,
        }),
        false => None,
    };
    let holds_editor = present(r)?;
    let bounds = match present(r)? {
        true => Some((r.f32().ok()?, r.f32().ok()?)),
        false => None,
    };
    let (keyboard_tracking, scroll_facts, consumed_bands) = if r.is_empty() {
        (None, Vec::new(), Vec::new())
    } else {
        (
            keyboard_tracking_in(r)?,
            scroll_facts_in(r)?,
            consumed_bands_in(r)?,
        )
    };
    Some(OwnerUpdate {
        band,
        contributions,
        targets,
        margins,
        keyboard,
        segments,
        bar_regions,
        chrome,
        window_map,
        configuration,
        regions,
        paired,
        holds_editor,
        bounds,
        keyboard_tracking,
        scroll_facts,
        consumed_bands,
    })
}

pub(super) fn check_scroll_facts(facts: &[(ViewId, ScrollGeometry)]) -> Option<&'static str> {
    facts.iter().find_map(|(_, g)| g.refusal())
}

fn check_consumed_bands(bands: &[(ViewId, [f32; 4])]) -> Option<&'static str> {
    let ok = bands
        .iter()
        .all(|(_, b)| b.iter().all(|v| v.is_finite() && *v >= 0.0));
    (!ok).then_some("a consumed band holds a nonfinite or negative length")
}

pub(super) fn chrome_out(w: &mut Writer, chrome: Option<&OwnerChrome>) {
    optional(w, chrome, |w, c| {
        optional(w, c.vertical_bar_edge.as_ref(), |w, e| w.u8(*e as u8));
        optional(w, c.sidebar_available.as_ref(), |w, a| w.u8(u8::from(*a)));
        optional(w, c.auxiliary_top_left.as_ref(), |w, r| floats(w, r));
        optional(w, c.auxiliary_top_right.as_ref(), |w, r| floats(w, r));
        optional(w, c.overscan.as_ref(), |w, o| w.u8(*o as u8));
    });
}

pub(super) fn chrome_in(r: &mut Reader<'_>) -> Option<Option<OwnerChrome>> {
    Some(match present(r)? {
        true => Some(OwnerChrome {
            vertical_bar_edge: match present(r)? {
                true => Some(*VerticalBarEdge::ALL.get(usize::from(r.u8().ok()?))?),
                false => None,
            },
            sidebar_available: match present(r)? {
                true => Some(present(r)?),
                false => None,
            },
            auxiliary_top_left: optional_four(r)?,
            auxiliary_top_right: optional_four(r)?,
            overscan: match present(r)? {
                true => Overscan::ALL.get(usize::from(r.u8().ok()?)).copied(),
                false => None,
            },
        }),
        false => None,
    })
}

pub(super) fn margins_out(w: &mut Writer, margins: Option<&OwnerMargins>) {
    optional(w, margins, |w, m| {
        floats(w, &m.root);
        floats(w, &m.plain);
        optional(w, m.minimum.as_ref(), |w, minimum| floats(w, minimum));
        optional(w, m.readable_width.as_ref(), |w, width| w.f32(*width));
        match &m.corners {
            None => w.u8(0),
            Some(c) if c.origin == [0.0, 0.0] => {
                w.u8(1);
                floats(w, &c.size);
                floats(w, &c.radii);
            }
            Some(c) => {
                w.u8(2);
                floats(w, &c.origin);
                floats(w, &c.size);
                floats(w, &c.radii);
            }
        }
    });
}

pub(super) fn margins_in(r: &mut Reader<'_>) -> Option<Option<OwnerMargins>> {
    Some(match present(r)? {
        true => Some(OwnerMargins {
            root: four(r)?,
            plain: four(r)?,
            minimum: optional_four(r)?,
            readable_width: match present(r)? {
                true => Some(r.f32().ok()?),
                false => None,
            },
            corners: match r.u8().ok()? {
                0 => None,
                1 => Some(WindowCorners {
                    origin: [0.0, 0.0],
                    size: [r.f32().ok()?, r.f32().ok()?],
                    radii: four(r)?,
                }),
                2 => Some(WindowCorners {
                    origin: [r.f32().ok()?, r.f32().ok()?],
                    size: [r.f32().ok()?, r.f32().ok()?],
                    radii: four(r)?,
                }),
                _ => return None,
            },
        }),
        false => None,
    })
}

pub(super) fn keyboard_tracking_out(w: &mut Writer, tracking: Option<&KeyboardTracking>) {
    optional(w, tracking, |w, t| {
        for b in t.near {
            w.u8(u8::from(b));
        }
        for b in t.away {
            w.u8(u8::from(b));
        }
    });
}

pub(super) fn keyboard_tracking_in(r: &mut Reader<'_>) -> Option<Option<KeyboardTracking>> {
    Some(match present(r)? {
        true => Some(KeyboardTracking {
            near: [present(r)?, present(r)?, present(r)?, present(r)?],
            away: [present(r)?, present(r)?, present(r)?, present(r)?],
        }),
        false => None,
    })
}

pub(super) fn scroll_facts_out(w: &mut Writer, facts: &[(ViewId, ScrollGeometry)]) {
    w.u32(facts.len() as u32);
    for (view, g) in facts {
        w.u32(*view);
        floats(w, &g.adjusted_content_inset);
        floats(w, &g.frame_layout_guide);
        floats(w, &g.content_layout_guide);
    }
}

pub(super) fn scroll_facts_in(r: &mut Reader<'_>) -> Option<Vec<(ViewId, ScrollGeometry)>> {
    let count = r.u32().ok()?;
    let mut facts = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let view = r.u32().ok()?;
        let adjusted_content_inset = four(r)?;
        let frame_layout_guide = four(r)?;
        let content_layout_guide = four(r)?;
        facts.push((
            view,
            ScrollGeometry {
                adjusted_content_inset,
                frame_layout_guide,
                content_layout_guide,
            },
        ));
    }
    Some(facts)
}

fn consumed_bands_out(w: &mut Writer, bands: &[(ViewId, [f32; 4])]) {
    w.u32(bands.len() as u32);
    for (view, band) in bands {
        w.u32(*view);
        floats(w, band);
    }
}

fn consumed_bands_in(r: &mut Reader<'_>) -> Option<Vec<(ViewId, [f32; 4])>> {
    let count = r.u32().ok()?;
    let mut bands = Vec::with_capacity(count as usize);
    for _ in 0..count {
        bands.push((r.u32().ok()?, four(r)?));
    }
    Some(bands)
}

/// An owner's or the session's native targets: the chain after its count, each entry a target
/// and its kinds, then the relations after theirs, each its index and a target.
pub(super) fn targets_out(w: &mut Writer, targets: &NativeTargets) {
    w.u32(targets.chain.len() as u32);
    for e in &targets.chain {
        target_out(w, &e.target);
        w.u8(e.kinds);
    }
    w.u32(targets.relations.len() as u32);
    for (relation, target) in &targets.relations {
        w.u8(*relation as u8);
        target_out(w, target);
    }
}

pub(super) fn targets_in(r: &mut Reader<'_>) -> Option<NativeTargets> {
    let mut targets = NativeTargets::default();
    for _ in 0..r.u32().ok()? {
        let target = target_in(r)?;
        let kinds = r.u8().ok()?;
        targets.chain.push(ChainEntry { target, kinds });
    }
    for _ in 0..r.u32().ok()? {
        let relation = *Relation::ALL.get(usize::from(r.u8().ok()?))?;
        targets.relations.push((relation, target_in(r)?));
    }
    Some(targets)
}

/// A keyboard report: a byte, 0 unreported, 1 dismissed or 2 shown, a shown keyboard's frame and
/// docked byte after it.
pub(super) fn keyboard_out(w: &mut Writer, keyboard: &KeyboardReport) {
    match keyboard {
        KeyboardReport::Unreported => w.u8(0),
        KeyboardReport::Dismissed => w.u8(1),
        KeyboardReport::Shown(k) => {
            w.u8(2);
            floats(w, &k.frame);
            w.u8(u8::from(k.docked));
        }
    }
}

pub(super) fn keyboard_in(r: &mut Reader<'_>) -> Option<KeyboardReport> {
    Some(match r.u8().ok()? {
        0 => KeyboardReport::Unreported,
        1 => KeyboardReport::Dismissed,
        2 => KeyboardReport::Shown(Keyboard {
            frame: four(r)?,
            docked: present(r)?,
        }),
        _ => return None,
    })
}

/// A window map after a presence byte, its six terms `f32` each.
pub(super) fn window_map_out(w: &mut Writer, map: Option<&WindowMap>) {
    optional(w, map, |w, m| floats(w, &m.0));
}

pub(super) fn window_map_in(r: &mut Reader<'_>) -> Option<Option<WindowMap>> {
    Some(match present(r)? {
        true => {
            let terms: Option<Vec<f32>> = (0..6).map(|_| r.f32().ok()).collect();
            Some(WindowMap(terms?.try_into().ok()?))
        }
        false => None,
    })
}

/// Reserved regions after a presence byte, their count (`u32`) and each region's identity
/// (`u64`), its kind's index in [`RegionKind::ALL`] (`u8`), its frame and its margins (four `f32`s
/// each) and an active byte, 0 or 1.
pub(super) fn regions_out(w: &mut Writer, regions: Option<&[ReservedRegion]>) {
    w.u8(u8::from(regions.is_some()));
    let Some(regions) = regions else {
        return;
    };
    w.u32(regions.len() as u32);
    for r in regions {
        w.u64(r.id);
        w.u8(r.kind as u8);
        floats(w, &r.frame);
        floats(w, &r.margins);
        w.u8(u8::from(r.active));
    }
}

pub(super) fn regions_in(r: &mut Reader<'_>) -> Option<Option<Vec<ReservedRegion>>> {
    if !present(r)? {
        return Some(None);
    }
    let mut regions = Vec::new();
    for _ in 0..r.u32().ok()? {
        regions.push(ReservedRegion {
            id: r.u64().ok()?,
            kind: *RegionKind::ALL.get(usize::from(r.u8().ok()?))?,
            frame: four(r)?,
            margins: four(r)?,
            active: present(r)?,
        });
    }
    Some(Some(regions))
}

/// A configuration's identity after a presence byte, a `u64`.
pub(super) fn configuration_in(r: &mut Reader<'_>) -> Option<Option<u64>> {
    Some(match present(r)? {
        true => Some(r.u64().ok()?),
        false => None,
    })
}

/// A presence byte: 0 or 1, else malformed.
pub(super) fn present(r: &mut Reader<'_>) -> Option<bool> {
    match r.u8().ok()? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

pub(super) fn four(r: &mut Reader<'_>) -> Option<[f32; 4]> {
    Some([r.f32().ok()?, r.f32().ok()?, r.f32().ok()?, r.f32().ok()?])
}

/// Four `f32`s after a presence byte: `None` where the bytes are malformed or
/// truncated, `Some(None)` where they are absent.
fn optional_four(r: &mut Reader<'_>) -> Option<Option<[f32; 4]>> {
    Some(match present(r)? {
        true => Some(four(r)?),
        false => None,
    })
}

fn target_in(r: &mut Reader<'_>) -> Option<NativeTarget> {
    let (id, generation) = (r.u64().ok()?, r.u64().ok()?);
    let insets = optional_four(r)?;
    let frame = optional_four(r)?;
    Some(NativeTarget {
        id,
        generation,
        insets,
        frame,
    })
}

pub(super) fn optional<T>(w: &mut Writer, value: Option<&T>, each: impl FnOnce(&mut Writer, &T)) {
    w.u8(u8::from(value.is_some()));
    if let Some(v) = value {
        each(w, v);
    }
}

pub(super) fn floats(w: &mut Writer, values: &[f32]) {
    values.iter().for_each(|&v| w.f32(v));
}

fn target_out(w: &mut Writer, t: &NativeTarget) {
    w.u64(t.id);
    w.u64(t.generation);
    optional(w, t.insets.as_ref(), |w, i| floats(w, i));
    optional(w, t.frame.as_ref(), |w, f| floats(w, f));
}
