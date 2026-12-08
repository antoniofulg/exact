//! The part of a picture a box that clips it shows.
//!
//! `object-fit: cover` scales a picture until it covers its box and clips
//! what hangs over: a 16:9 photo in a 4:3 box shows three quarters of its
//! width. Decoded whole, the picture held is the cover's size; decoded as
//! the part that shows, it is the box's. The part is found here, in the
//! pixels of the whole decode, so it is cut from that decode and its pixels
//! are the whole's (`DecodePlan::part`); a painter draws them where the
//! whole's would be (`Bitmap::placed`).
use exact_kernel::ObjectFit;
use exact_raster::PixelSize;

/// The part of a picture of `natural` size, decoded whole at `full`, that a
/// box of `shown` (device pixels) shows under `fit`: where it starts in the
/// whole decode and its size. `None` for the whole picture: a fit that does
/// not clip to the box (`contain`, `fill`, `scale-down`) or that this does
/// not cut (`none`), a box with no size, and a part that saves less than an
/// eighth of the pixels.
pub(super) fn part(
    natural: (u32, u32),
    full: PixelSize,
    shown: (f32, f32),
    fit: ObjectFit,
) -> Option<(u32, u32, (u32, u32))> {
    let (nw, nh) = (natural.0 as f32, natural.1 as f32);
    let sized = |v: f32| v.is_finite() && v > 0.0;
    if fit != ObjectFit::Cover
        || !sized(shown.0)
        || !sized(shown.1)
        || natural.0 == 0
        || natural.1 == 0
    {
        return None;
    }
    // The picture as drawn (`paint::object_fit`): scaled to cover, centred.
    let scale = (shown.0 / nw).max(shown.1 / nh);
    let (dw, dh) = (nw * scale, nh * scale);
    // One axis: the share of the picture the box shows, as pixels of the
    // whole decode, widened to whole pixels and by the margin.
    let axis = |box_len: f32, drawn: f32, pixels: u32| {
        // Keep the bilinear crop origin: changing it shifts f32 sampling phase.
        // Only area filtering needs a full footprint plus its boundary pixel.
        let footprint = pixels as f32 / drawn;
        let margin = if footprint > 2. {
            (footprint.ceil() as u32).saturating_add(1)
        } else {
            2
        };
        let share = (box_len / drawn).min(1.0);
        let from = pixels as f32 * (1.0 - share) / 2.0;
        let to = pixels as f32 * (1.0 + share) / 2.0;
        let from = (from.floor() as u32).saturating_sub(margin);
        let to = (to.ceil() as u32).saturating_add(margin).min(pixels);
        (from.min(to), to - from.min(to))
    };
    let (x, w) = axis(shown.0, dw, full.width);
    let (y, h) = axis(shown.1, dh, full.height);
    let (part, whole) = (
        u64::from(w) * u64::from(h),
        u64::from(full.width) * u64::from(full.height),
    );
    (w > 0 && h > 0 && part * 8 <= whole * 7).then_some((x, y, (w, h)))
}

/// The shares `[from, to]` of a picture's width and of its height that show.
pub(super) type Spans = [[f64; 2]; 2];

/// What of a picture drawn at `drawn` in a box of `size` points, clipped to
/// its content box `content` (both in the box's points), shows where the
/// box's fractions `shown` (`[left, top, right, bottom]`,
/// `order::shown_part`) show; `None` when none of it does.
pub(super) fn shown_span(
    (bw, bh): (f32, f32),
    content: (f32, f32, f32, f32),
    drawn: (f32, f32, f32, f32),
    shown: [f32; 4],
) -> Option<Spans> {
    // One axis: the box's fractions `[a, b]` of `side` within the content
    // from `from` for `len`, as shares of the picture drawn from `at` for
    // `size`. Snap sub-thousandth-point f32 rounding (such as `nw * (w / nw)`)
    // to the picture's edges so an unclipped box yields `[0., 1.]`.
    let span = |[a, b]: [f32; 2], side: f32, (from, len): (f32, f32), (at, size): (f32, f32)| {
        let eps = 1e-4_f32.max(size * 1e-6);
        let f = |v: f32| {
            if v <= at + eps {
                0.
            } else if v >= at + size - eps {
                1.
            } else {
                f64::from(((v - at) / size).clamp(0., 1.))
            }
        };
        let [a, b] = [f((side * a).max(from)), f((side * b).min(from + len))];
        (size > 0. && b > a).then_some([a, b])
    };
    Some([
        span(
            [shown[0], shown[2]],
            bw,
            (content.0, content.2),
            (drawn.0, drawn.2),
        )?,
        span(
            [shown[1], shown[3]],
            bh,
            (content.1, content.3),
            (drawn.1, drawn.3),
        )?,
    ])
}

/// What shows on one axis of `n` pixels, widened by `margin` of it each side
/// and by the two pixels bilinear sampling reads past it, unrounded.
fn reach([a, b]: [f64; 2], n: u32, margin: f64) -> (f64, f64) {
    let (pad, n) = ((b - a) * margin, f64::from(n));
    ((n * (a - pad) - 2.).max(0.), (n * (b + pad) + 2.).min(n))
}

/// The pixels of a decode at `full` that `spans` reach with `margin`: where
/// they start and their size; `None` when that is the whole decode.
pub(super) fn shown_in(
    [sx, sy]: Spans,
    full: PixelSize,
    margin: f64,
) -> Option<(u32, u32, (u32, u32))> {
    let axis = |s, n| {
        let (a, b) = reach(s, n, margin);
        (a.floor() as u32, (b.ceil() - a.floor()) as u32)
    };
    let ((x, w), (y, h)) = (axis(sx, full.width), axis(sy, full.height));
    (w > 0 && h > 0 && (w, h) != (full.width, full.height)).then_some((x, y, (w, h)))
}

/// The stored pixel an EXIF `orientation` (1 to 8) turns into pixel (`x`,
/// `y`) of the upright picture, `w` by `h` (TIFF 6.0, `Orientation`).
#[cfg(any(not(any(target_os = "android", target_os = "macos")), test))]
#[inline]
pub(super) fn map_oriented(orientation: u8, x: u32, y: u32, w: u32, h: u32) -> (u32, u32) {
    match orientation {
        2 => (w - 1 - x, y),
        3 => (w - 1 - x, h - 1 - y),
        4 => (x, h - 1 - y),
        5 => (y, x),
        6 => (y, w - 1 - x),
        7 => (h - 1 - y, w - 1 - x),
        8 => (h - 1 - y, x),
        _ => (x, y),
    }
}

/// The rectangle of the stored pixels `orientation` turns into the part
/// (`x`, `y`, `pixels`) of an upright picture of `full` size: where it
/// starts and its size. Each orientation maps a rectangle onto one, so its
/// opposite corners bound it.
#[cfg(any(windows, test))]
pub(super) fn stored_part(
    orientation: u8,
    (x, y, (w, h)): (u32, u32, (u32, u32)),
    full: PixelSize,
) -> (u32, u32, (u32, u32)) {
    assert!(w > 0 && h > 0 && x + w <= full.width && y + h <= full.height);
    let at = |x, y| map_oriented(orientation, x, y, full.width, full.height);
    let (a, b) = (at(x, y), at(x + w - 1, y + h - 1));
    let size = (a.0.abs_diff(b.0) + 1, a.1.abs_diff(b.1) + 1);
    (a.0.min(b.0), a.1.min(b.1), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: u32, height: u32) -> PixelSize {
        PixelSize { width, height }
    }

    /// A 16:9 photo in a 4:3 box: its height whole, the middle three
    /// quarters of its width, and the margin.
    #[test]
    fn cover_keeps_the_part_the_box_shows() {
        // 1600×900 decoded at 1344×756 for a 1002×752 box (756 high covers).
        let (x, y, (w, h)) = part(
            (1600, 900),
            size(1344, 756),
            (1002.0, 752.0),
            ObjectFit::Cover,
        )
        .unwrap();
        // Drawn 1336.9 wide: the box shows 1002/1336.9 of 1344 pixels = 1007.3,
        // from 168.3 to 1175.7: 168..1176, and two more each side.
        assert_eq!((x, w), (166, 1012));
        // Height: the box shows 752/752 of it: all 756 rows.
        assert_eq!((y, h), (0, 756));
        // A portrait photo in a landscape box is cut along the other axis.
        let (x, y, (w, h)) = part(
            (1200, 1600),
            size(900, 1200),
            (900.0, 500.0),
            ObjectFit::Cover,
        )
        .unwrap();
        assert_eq!((x, w), (0, 900));
        assert_eq!((y, h), (348, 504));
    }

    #[test]
    fn a_shrinking_cover_keeps_the_destination_pixels_footprint() {
        // 1024×256 decoded at 128×32, drawn at 32×8: the box shows 48..80.
        // Each destination pixel reads 128/32 = 4 decoded pixels; keep 4+1 each side.
        assert_eq!(
            part((1024, 256), size(128, 32), (8., 8.), ObjectFit::Cover),
            Some((43, 0, (42, 32)))
        );
        assert_eq!(
            part((256, 1024), size(32, 128), (8., 8.), ObjectFit::Cover),
            Some((0, 43, (32, 42)))
        );
    }

    /// The other fits draw the whole picture (or are not cut here).
    #[test]
    fn only_cover_is_cut() {
        for fit in [
            ObjectFit::Contain,
            ObjectFit::Fill,
            ObjectFit::ScaleDown,
            ObjectFit::None,
        ] {
            assert_eq!(
                part((1600, 900), size(1344, 756), (1002.0, 752.0), fit),
                None,
                "{fit:?}"
            );
        }
    }

    /// A box of the picture's own shape shows all of it, and one that shows
    /// nearly all of it is not worth a second kind of decode.
    #[test]
    fn a_part_that_saves_little_is_the_whole() {
        assert_eq!(
            part(
                (1600, 900),
                size(800, 450),
                (800.0, 450.0),
                ObjectFit::Cover
            ),
            None
        );
        assert_eq!(
            part(
                (1600, 900),
                size(800, 450),
                (760.0, 450.0),
                ObjectFit::Cover
            ),
            None,
            "95% of it"
        );
        assert!(
            part(
                (1600, 900),
                size(800, 450),
                (600.0, 450.0),
                ObjectFit::Cover
            )
            .is_some(),
            "three quarters"
        );
    }

    /// The part never leaves the decode: at the edges the margin is cut
    /// short, and a part is whole pixels that contain what shows.
    #[test]
    fn the_part_is_whole_pixels_inside_the_decode() {
        for (natural, full, shown) in [
            ((1600u32, 900u32), size(1600, 900), (333.3f32, 899.9f32)),
            ((1600, 900), size(801, 451), (10.0, 451.0)),
            ((900, 1600), size(450, 800), (450.0, 3.0)),
            ((7, 5), size(7, 5), (2.0, 5.0)),
            ((4000, 3000), size(1000, 750), (999.5, 100.25)),
        ] {
            let Some((x, y, (w, h))) = part(natural, full, shown, ObjectFit::Cover) else {
                continue;
            };
            assert!(
                x + w <= full.width && y + h <= full.height,
                "{natural:?} {full:?} {shown:?}"
            );
            // What shows, in the whole decode's pixels, is inside the part.
            let scale = (shown.0 / natural.0 as f32).max(shown.1 / natural.1 as f32);
            let (dw, dh) = (natural.0 as f32 * scale, natural.1 as f32 * scale);
            let (left, right) = (
                full.width as f32 * (1.0 - shown.0 / dw) / 2.0,
                full.width as f32 * (1.0 + shown.0 / dw) / 2.0,
            );
            let (top, bottom) = (
                full.height as f32 * (1.0 - shown.1 / dh) / 2.0,
                full.height as f32 * (1.0 + shown.1 / dh) / 2.0,
            );
            assert!(x as f32 <= left.max(0.0) && (x + w) as f32 >= right.min(full.width as f32));
            assert!(y as f32 <= top.max(0.0) && (y + h) as f32 >= bottom.min(full.height as f32));
        }
    }

    /// A box larger than the picture is a picture drawn larger: the same
    /// shares of it show. A box with no size, or a picture with none, has no
    /// part.
    #[test]
    fn a_larger_box_and_an_empty_one() {
        let small = part(
            (400, 300),
            size(400, 300),
            (1000.0, 400.0),
            ObjectFit::Cover,
        );
        let same = part((400, 300), size(400, 300), (500.0, 200.0), ObjectFit::Cover);
        assert_eq!(small, same);
        assert!(small.is_some_and(|(x, y, (w, h))| x == 0 && w == 400 && y > 0 && y + h < 300));
        for shown in [
            (0.0, 10.0),
            (10.0, 0.0),
            (f32::NAN, 10.0),
            (f32::INFINITY, 10.0),
            (-4.0, 10.0),
        ] {
            assert_eq!(
                part((400, 300), size(400, 300), shown, ObjectFit::Cover),
                None,
                "{shown:?}"
            );
        }
        assert_eq!(
            part((0, 300), size(400, 300), (10.0, 10.0), ObjectFit::Cover),
            None
        );
    }

    #[test]
    fn shown_keeps_the_part_of_the_picture_that_shows() {
        // A picture contained in a box that is all content.
        let at = |n: (u32, u32), (w, h): (f32, f32), p, m| {
            let (nw, nh) = (n.0 as f32, n.1 as f32);
            let s = (w / nw).min(h / nh);
            let drawn = ((w - nw * s) / 2., (h - nh * s) / 2., nw * s, nh * s);
            shown_in(
                shown_span((w, h), (0., 0., w, h), drawn, p)?,
                size(n.0, n.1),
                m,
            )
        };
        let (a, b, c, d) = ((2600, 1600), (5200., 3200.), (1000, 1000), (2000., 1000.));
        let shows = |x, y, w, h| Some((x, y, (w, h)));
        assert!(at(a, b, [0.25, 0.25, 0.75, 0.75], 0.25) == shows(323, 198, 1954, 1204));
        assert!(at(a, b, [0., 0., 0.5, 0.5], 0.25) == shows(0, 0, 1627, 1002));
        assert!(at(a, b, [0.1, 0.1, 0.9, 0.9], 0.25).is_none());
        assert!(at(a, b, [0.1, 0.1, 0.9, 0.9], 0.) == shows(258, 158, 2084, 1284));
        assert!(at(c, d, [0.25, 0., 0.5, 0.5], 0.) == shows(0, 0, 502, 502));
        assert_eq!(at(c, d, [0., 0., 0.2, 1.], 0.25), None);
    }

    #[test]
    fn a_turned_pictures_part_is_cut_from_the_stored_pixels_it_is_turned_from() {
        // A 7 by 5 upright picture, stored 5 by 7 when it turns a quarter.
        let full = size(7, 5);
        for orientation in 1..=8u8 {
            let stored = if orientation >= 5 { (5, 7) } else { (7, 5) };
            for part in [
                (0, 0, (7, 5)),
                (2, 1, (3, 2)),
                (6, 4, (1, 1)),
                (0, 3, (4, 2)),
            ] {
                let (sx, sy, (sw, sh)) = stored_part(orientation, part, full);
                assert!(sx + sw <= stored.0 && sy + sh <= stored.1, "{orientation}");
                // The part's pixels are the stored rectangle's, one for one.
                let (x, y, (w, h)) = part;
                assert_eq!(sw * sh, w * h, "{orientation} {part:?}");
                for (px, py) in (y..y + h).flat_map(|py| (x..x + w).map(move |px| (px, py))) {
                    let (qx, qy) = map_oriented(orientation, px, py, 7, 5);
                    assert!((sx..sx + sw).contains(&qx) && (sy..sy + sh).contains(&qy));
                }
            }
        }
        assert_eq!(stored_part(6, (2, 1, (3, 2)), full), (1, 2, (2, 3)));
    }
}
