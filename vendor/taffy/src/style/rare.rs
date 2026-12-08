//! EXACT PATCH 62: fields that ordinary block and flex boxes leave at their defaults.
use super::*;
#[cfg(all(feature = "alloc", not(feature = "std")))]
use alloc::sync::Arc;
use core::ops::{Deref, DerefMut};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
#[cfg(feature = "std")]
use std::sync::Arc;

/// An owner compares by identity, as its opaque calculation handle does.
#[cfg(all(feature = "calc", any(feature = "alloc", feature = "std")))]
#[derive(Clone)]
pub struct CalcOwner(Arc<dyn Send + Sync>);
#[cfg(all(feature = "calc", any(feature = "alloc", feature = "std")))]
impl PartialEq for CalcOwner {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
#[cfg(all(feature = "calc", any(feature = "alloc", feature = "std")))]
impl core::fmt::Debug for CalcOwner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "CalcOwner({:p})", Arc::as_ptr(&self.0))
    }
}

/// Fields stored apart from ordinary block and flex styles.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct RareStyle<S: CheapCloneStr = DefaultCheapStr> {
    /// EXACT PATCH 75 (LLP 1123 D3): native clearance inside this container's
    /// padding box, excluded from its absolutely positioned descendants' containing block.
    pub absolute_clearance: Rect<f32>,
    /// EXACT PATCH 80 (LLP 1123 D4): how far past the box its parent places this box lays its
    /// subtree out, on each edge.
    pub outset: Rect<f32>,
    /// EXACT PATCH 80: the padding the subtree of a box with an `outset` is laid out with; the
    /// box's own `padding`, which its parent sees, is this less what the outset fills.
    pub outset_padding: Rect<LengthPercentage>,
    /// EXACT PATCH 80: the box gives its parent no baseline, so that a parent aligning by
    /// baselines places it the same with or without an `outset`.
    pub no_baseline: bool,
    /// EXACT PATCH 80: how far the host moves the box and its subtree from where its layout
    /// places them, so that an absolutely positioned descendant its containing block holds
    /// outside the box is placed as though it did not move.
    pub shift: Point<f32>,
    /// EXACT PATCH 81 (LLP 1123 D12): the edge this box is a bar of its parent on, top 0, right
    /// 1, bottom 2, left 3, or `None`. A bar is laid out `position: absolute`, out of its
    /// parent's flow, and its parent places it.
    pub bar: Option<u8>,
    /// EXACT PATCH 81: whether some child of this box is a bar, which it measures before its
    /// algorithm lays out the others and places after.
    pub bars: bool,
    /// EXACT PATCH 81: how far in from this box's border its bars' slots begin on each edge: its
    /// unsafe area there, what it observes with what its own reservations add to its padding.
    pub bar_inset: Rect<f32>,
    /// EXACT PATCH 81: whether this box's bars lie on its scrollport, the host presenting it as a
    /// scroll view: they are its inset, not its content's, so they take none of its padding and
    /// their overflow none of its scrollable extent.
    pub bar_scrollport: bool,
    /// EXACT PATCH 81: where this box's region bars' slots lie on each edge, top right bottom left
    /// (LLP 1123 D12, "Region"): how far in from its border box's edge the slot begins, less than
    /// 0 where it lies past that edge, and how far in from the two edges beside it the slot runs,
    /// left and right for the top or bottom, top and bottom for a side. `None` lays a region bar
    /// out as any other.
    pub bar_regions: [Option<[f32; 3]>; 4],
    /// EXACT PATCH 81: whether this bar lies on its parent's region on its edge (`bar_regions`).
    pub bar_region: bool,
    /// EXACT PATCH 81: whether this bar has `position: relative` so `place_bars` applies its
    /// inset offsets visually without shifting its reserved slot.
    pub bar_relative: bool,
    /// EXACT PATCH 83 (LLP 1083.001): whether this node establishes a CSS containing block for
    /// `position: fixed` descendants (transform, filter, backdrop-filter, perspective).
    pub fixed_cb: bool,
    /// EXACT PATCH 83 (LLP 1083.001): on a content-fitting host block root, whether each axis
    /// sizes its `position: fixed` containing block to the laid-out border box (capped by the offer).
    pub fixed_viewport_fit: [bool; 2],
    /// Keeps the custom identifier type when grid layout is disabled.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub dummy: core::marker::PhantomData<S>,
    /// EXACT PATCH 71: owners of opaque calculation handles in this style, including its
    /// grid tracks.
    #[cfg(all(feature = "calc", any(feature = "alloc", feature = "std")))]
    #[cfg_attr(feature = "serde", serde(skip))]
    pub calc_owners: crate::sys::Vec<CalcOwner>,
    // Grid container properties
    /// Defines the track sizing functions (heights) of the grid rows
    #[cfg(feature = "grid")]
    pub grid_template_rows: GridTrackVec<GridTemplateComponent<S>>,
    /// Defines the track sizing functions (widths) of the grid columns
    #[cfg(feature = "grid")]
    pub grid_template_columns: GridTrackVec<GridTemplateComponent<S>>,
    /// Defines the size of implicitly created rows
    #[cfg(feature = "grid")]
    pub grid_auto_rows: GridTrackVec<TrackSizingFunction>,
    /// Defined the size of implicitly created columns
    #[cfg(feature = "grid")]
    pub grid_auto_columns: GridTrackVec<TrackSizingFunction>,

    // Grid container named properties
    /// Defines the rectangular grid areas
    #[cfg(feature = "grid")]
    pub grid_template_areas: Option<GridTemplateAreas<S>>,
    /// The named lines between the columns
    #[cfg(feature = "grid")]
    pub grid_template_column_names: GridTrackVec<GridTrackVec<S>>,
    /// The named lines between the rows
    #[cfg(feature = "grid")]
    pub grid_template_row_names: GridTrackVec<GridTrackVec<S>>,
    /// EXACT PATCH 70: the highest line, in OriginZero coordinates, that the grid places an item
    /// at, and the largest span of an item: 10,000 (Taffy's limit for an overlarge grid) unless
    /// raised, and at most `i16::MAX`. Above 22,767 it lowers the lowest line, so that the grid
    /// has at most `i16::MAX` tracks; at `i16::MAX` it places nothing before its explicit grid.
    #[cfg(feature = "grid")]
    pub grid_line_limit: u16,

    // Grid child properties
    /// Defines which row in the grid the item should start and end at
    #[cfg(feature = "grid")]
    pub grid_row: Line<GridPlacement<S>>,
    /// Defines which column in the grid the item should start and end at
    #[cfg(feature = "grid")]
    pub grid_column: Line<GridPlacement<S>>,
    /// EXACT PATCH 27: a multi-column container's columns
    #[cfg(feature = "block_layout")]
    pub multicol: Option<Multicol>,
    /// EXACT PATCH 97: the least the box's content box is on each axis, whatever its
    /// `box_sizing`, beside its `min_size`: the size of a control a host draws in the box in
    /// place of its children.
    pub content_min_size: Size<Option<f32>>,
}

impl<S: CheapCloneStr> RareStyle<S> {
    /// EXACT PATCH 71: keep an opaque calculation alive for this style and every clone of it.
    #[cfg(all(feature = "calc", any(feature = "alloc", feature = "std")))]
    pub fn keep_calc<T: Send + Sync + 'static>(&mut self, owner: Arc<T>) {
        self.calc_owners.push(CalcOwner(owner));
    }

    /// Initial values, without allocating.
    pub const DEFAULT: Self = Self {
        absolute_clearance: Rect::ZERO,
        outset: Rect::ZERO,
        outset_padding: Rect::zero(),
        no_baseline: false,
        shift: Point::ZERO,
        bar: None,
        bars: false,
        bar_inset: Rect::ZERO,
        bar_scrollport: false,
        bar_regions: [None; 4],
        bar_region: false,
        bar_relative: false,
        fixed_cb: false,
        fixed_viewport_fit: [false; 2],
        dummy: core::marker::PhantomData,
        #[cfg(all(feature = "calc", any(feature = "alloc", feature = "std")))]
        calc_owners: crate::sys::Vec::new(),
        // Grid
        #[cfg(feature = "grid")]
        grid_template_rows: GridTrackVec::new(),
        #[cfg(feature = "grid")]
        grid_template_columns: GridTrackVec::new(),
        #[cfg(feature = "grid")]
        grid_template_areas: None,
        #[cfg(feature = "grid")]
        grid_template_column_names: GridTrackVec::new(),
        #[cfg(feature = "grid")]
        grid_template_row_names: GridTrackVec::new(),
        #[cfg(feature = "grid")]
        grid_line_limit: crate::compute::grid::MAX_GRID_TRACKS,
        #[cfg(feature = "grid")]
        grid_auto_rows: GridTrackVec::new(),
        #[cfg(feature = "grid")]
        grid_auto_columns: GridTrackVec::new(),
        #[cfg(feature = "grid")]
        grid_row: Line {
            start: GridPlacement::<S>::Auto,
            end: GridPlacement::<S>::Auto,
        },
        #[cfg(feature = "grid")]
        grid_column: Line {
            start: GridPlacement::<S>::Auto,
            end: GridPlacement::<S>::Auto,
        },
        #[cfg(feature = "block_layout")]
        multicol: None,
        content_min_size: Size::NONE,
    };

    #[cfg(any(feature = "alloc", feature = "std"))]
    const INITIAL: &'static Self = &Self::DEFAULT;
}

impl<S: CheapCloneStr> Default for RareStyle<S> {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Shared rare fields. Absence is the canonical initial representation;
/// mutable access may also leave an allocated group holding only defaults.
#[derive(Clone, Debug)]
pub struct Rare<S: CheapCloneStr = DefaultCheapStr>(
    #[cfg(any(feature = "alloc", feature = "std"))] Option<Arc<RareStyle<S>>>,
    #[cfg(not(any(feature = "alloc", feature = "std")))] RareStyle<S>,
);

impl<S: CheapCloneStr> Rare<S> {
    /// Initial fields without an allocation.
    #[cfg(any(feature = "alloc", feature = "std"))]
    pub const DEFAULT: Self = Self(None);
    /// Inline initial fields on hosts without an allocator.
    #[cfg(not(any(feature = "alloc", feature = "std")))]
    pub const DEFAULT: Self = Self(RareStyle::DEFAULT);

    /// Whether this style owns no rare-field allocation.
    #[cfg(any(feature = "alloc", feature = "std"))]
    pub fn is_initial(&self) -> bool {
        self.0.is_none()
    }
}

impl<S: CheapCloneStr> Default for Rare<S> {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl<S: CheapCloneStr> From<RareStyle<S>> for Rare<S> {
    fn from(fields: RareStyle<S>) -> Self {
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            Self((fields != RareStyle::DEFAULT).then(|| Arc::new(fields)))
        }
        #[cfg(not(any(feature = "alloc", feature = "std")))]
        {
            Self(fields)
        }
    }
}

impl<S: CheapCloneStr> Deref for Rare<S> {
    type Target = RareStyle<S>;
    fn deref(&self) -> &Self::Target {
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            self.0.as_deref().unwrap_or(RareStyle::INITIAL)
        }
        #[cfg(not(any(feature = "alloc", feature = "std")))]
        {
            &self.0
        }
    }
}

impl<S: CheapCloneStr> DerefMut for Rare<S> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            Arc::make_mut(self.0.get_or_insert_with(|| Arc::new(RareStyle::DEFAULT)))
        }
        #[cfg(not(any(feature = "alloc", feature = "std")))]
        {
            &mut self.0
        }
    }
}

impl<S: CheapCloneStr + PartialEq> PartialEq for Rare<S> {
    fn eq(&self, other: &Self) -> bool {
        #[cfg(any(feature = "alloc", feature = "std"))]
        if self.0.is_none() && other.0.is_none() {
            return true;
        }
        // Compare values even for a shared allocation: floats may contain NaN.
        **self == **other
    }
}

#[cfg(feature = "serde")]
impl<S: CheapCloneStr + Serialize> Serialize for Rare<S> {
    fn serialize<T: serde::Serializer>(&self, serializer: T) -> Result<T::Ok, T::Error> {
        (**self).serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de, S: CheapCloneStr + Deserialize<'de>> Deserialize<'de> for Rare<S> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        RareStyle::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(all(test, feature = "grid", feature = "block_layout"))]
mod tests {
    use super::*;
    use crate::style_helpers::{length, line};

    #[test]
    fn rare_defaults_and_clone_mutation_preserve_style_values() {
        let initial: Style = Style::DEFAULT;
        assert!(initial.rare.is_initial());
        assert!(Style::<DefaultCheapStr>::default().rare.is_initial());
        assert!(Rare::<DefaultCheapStr>::from(RareStyle::DEFAULT).is_initial());
        assert_eq!(*initial.rare, RareStyle::DEFAULT);
        assert_eq!(
            GridContainerStyle::grid_template_rows(&initial)
                .unwrap()
                .count(),
            0
        );
        assert_eq!(GridContainerStyle::grid_auto_columns(&initial).count(), 0);
        assert_eq!(GridItemStyle::grid_row(&initial), Line::auto());
        assert_eq!(BlockContainerStyle::multicol(&initial), None);

        let mut changed = initial.clone();
        changed.rare.grid_template_columns.push(length(80.0));
        changed.rare.grid_column.start = line(2);
        changed.rare.multicol = Some(Multicol {
            count: Some(2),
            width: None,
            gap: 12.0,
            used_height: Some(100.0),
            overflow: None,
        });
        let mut copy = changed.clone();
        assert!(Arc::ptr_eq(
            changed.rare.0.as_ref().unwrap(),
            copy.rare.0.as_ref().unwrap()
        ));
        copy.rare.grid_template_columns[0] = length(40.0);
        copy.rare.grid_column.start = line(3);
        copy.rare.multicol.as_mut().unwrap().count = Some(3);
        assert_eq!(
            BlockContainerStyle::multicol(&changed).unwrap().count,
            Some(2)
        );
        assert_eq!(changed.rare.grid_template_columns, vec![length(80.0)]);
        assert_eq!(GridItemStyle::grid_column(&changed).start, line(2));
        assert_ne!(changed, copy);
        assert_eq!(*initial.rare, RareStyle::DEFAULT);

        *copy.rare = RareStyle::DEFAULT;
        assert!(!copy.rare.is_initial());
        assert_eq!(initial, copy);
        assert_eq!(copy, initial);
        assert_eq!(copy.clone(), initial);
        assert!(Rare::from((*copy.rare).clone()).is_initial());
    }

    #[test]
    fn sharing_does_not_make_nan_fields_equal() {
        let mut style: Style = Style::DEFAULT;
        style.rare.multicol = Some(Multicol {
            count: Some(2),
            width: None,
            gap: f32::NAN,
            used_height: None,
            overflow: None,
        });
        assert_ne!(style, style.clone());
    }

    #[test]
    #[cfg(feature = "serde")]
    fn serde_keeps_flat_fields_and_canonicalizes_defaults() {
        let mut style: Style = Style::DEFAULT;
        style.rare.grid_column.start = line(2);
        let json = serde_json::to_value(&style).unwrap();
        assert!(json.get("rare").is_none());
        assert!(json.get("grid_column").is_some());
        assert_eq!(style, serde_json::from_value(json).unwrap());
        *style.rare = RareStyle::DEFAULT;
        let decoded: Style = serde_json::from_value(serde_json::to_value(&style).unwrap()).unwrap();
        assert_eq!(decoded, style);
        assert!(decoded.rare.is_initial());
    }
}
