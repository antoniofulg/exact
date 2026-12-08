//! Retained lengths on incoming style patches. Exports still carry computed pixels.

use super::{LengthSpec, Relative, TranslateLength, Unit};
use crate::wire::codec::{Reader, Writer};
use crate::{DecodeError, StyleId, StyleProps, StyleValue};

pub(crate) fn encode(relative: &Relative, w: &mut Writer) {
    w.u16(relative.0.len() as u16);
    let mut bytes = Vec::new();
    relative.encode(&mut bytes);
    w.bytes(&bytes);
}

pub(crate) fn decode(style: &mut StyleProps, r: &mut Reader<'_>) -> Result<(), DecodeError> {
    let count = usize::from(r.u16()?);
    if count > style.mask.iter().count() {
        return Err(DecodeError::InvalidRelativeLength);
    }
    let mut previous = None;
    for _ in 0..count {
        let row = r.u32()?;
        let id = StyleId::from_bit(row).ok_or(DecodeError::InvalidRelativeLength)?;
        if !style.mask.has(id) || previous.is_some_and(|p| row <= p) {
            return Err(DecodeError::InvalidRelativeLength);
        }
        previous = Some(row);
        let tag = r.u8()?;
        if tag == 7 {
            if !super::admits_math(id) {
                return Err(DecodeError::InvalidRelativeLength);
            }
            let c = crate::style::calc::Comparison::decode(r, id)
                .map_err(|_| DecodeError::InvalidRelativeLength)?;
            if !c.is_line_height_math() {
                return Err(DecodeError::InvalidRelativeLength);
            }
            style.relative.put(id, Some(LengthSpec::Math(c)));
            continue;
        }
        if tag == 8 {
            if !matches!(id, StyleId::Translate | StyleId::PressTranslate) {
                return Err(DecodeError::InvalidRelativeLength);
            }
            let mut axes = [TranslateLength::Points(0.0); 2];
            for axis in &mut axes {
                *axis = match r.u8()? {
                    0 => {
                        let px = r.f32()?;
                        if !px.is_finite() {
                            return Err(DecodeError::InvalidRelativeLength);
                        }
                        TranslateLength::Points(px)
                    }
                    1 => {
                        let unit = *crate::ViewportUnit::ALL
                            .get(usize::from(r.u8()?))
                            .filter(|u| !u.is_container())
                            .ok_or(DecodeError::InvalidRelativeLength)?;
                        let n = r.f32()?;
                        if !n.is_finite() {
                            return Err(DecodeError::InvalidRelativeLength);
                        }
                        TranslateLength::Viewport(unit, n)
                    }
                    2 => decode_rem_axis(r)?,
                    _ => return Err(DecodeError::InvalidRelativeLength),
                };
            }
            if !axes.iter().any(|a| a.is_relative()) {
                return Err(DecodeError::InvalidRelativeLength);
            }
            style.relative.put(id, Some(LengthSpec::Translate(axes)));
            continue;
        }
        if tag == 9 {
            if id != StyleId::TranslateZ {
                return Err(DecodeError::InvalidRelativeLength);
            }
            let z = decode_rem_axis(r)?;
            style.relative.put(id, Some(LengthSpec::TranslateZ(z)));
            continue;
        }
        let unit = match tag {
            0 => Unit::Rem,
            1 => Unit::Em,
            2 => Unit::TextStyle(r.u8()?),
            3 => Unit::Hairline,
            4 => Unit::Ramp(r.u8()?),
            5 => Unit::TextStyleAtMost(r.u8()?),
            6 => Unit::Viewport(
                *crate::ViewportUnit::ALL
                    .get(usize::from(r.u8()?))
                    .ok_or(DecodeError::InvalidRelativeLength)?,
            ),
            _ => return Err(DecodeError::InvalidRelativeLength),
        };
        let n = r.f32()?;
        let num = exact_num::Shortest(f64::from(n));
        let text = match unit {
            Unit::Rem => format!("{num}rem"),
            Unit::Em => format!("{num}em"),
            Unit::Viewport(u) => format!("{num}{}", u.name()),
            Unit::Hairline if n == 1.0 => "-exact-hairline".into(),
            Unit::TextStyle(i) | Unit::TextStyleAtMost(i) => {
                let name = crate::TEXT_STYLES
                    .get(usize::from(i))
                    .ok_or(DecodeError::InvalidRelativeLength)?
                    .name;
                if matches!(unit, Unit::TextStyleAtMost(_)) {
                    format!("min(-exact-{name}, {num}px)")
                } else {
                    format!("-exact-{name}")
                }
            }
            Unit::Ramp(i) if n == 1.0 => format!(
                "-exact-{}",
                crate::LENGTH_RAMPS
                    .get(usize::from(i))
                    .ok_or(DecodeError::InvalidRelativeLength)?
                    .0
            ),
            _ => return Err(DecodeError::InvalidRelativeLength),
        };
        if super::of(id, &StyleValue::Text(text.into())).ok().flatten() != Some((unit, n)) {
            return Err(DecodeError::InvalidRelativeLength);
        }
        style.relative.put(id, Some(LengthSpec::Scaled(unit, n)));
    }
    Ok(())
}

fn decode_rem_axis(r: &mut Reader<'_>) -> Result<TranslateLength, DecodeError> {
    let px = r.f64()?;
    let rem = r.f64()?;
    if !px.is_finite()
        || (px == 0.0 && px.is_sign_negative())
        || (rem == 0.0 && rem.is_sign_negative())
    {
        return Err(DecodeError::InvalidRelativeLength);
    }
    match TranslateLength::rem(px, rem) {
        Some(axis @ TranslateLength::Rem { .. }) => Ok(axis),
        _ => Err(DecodeError::InvalidRelativeLength),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incoming_patches_keep_all_retained_units() {
        for text in [
            "1.25rem",
            "2em",
            "-exact-title1",
            "min(-exact-body, 20px)",
            "3vmin",
        ] {
            let mut style = StyleProps::default();
            style
                .set_dynamic(StyleId::FontSize, &StyleValue::Text(text.into()))
                .unwrap();
            round_trip(style);
        }
        for text in ["-exact-hairline", "-exact-accessory-checkmark-width"] {
            let mut style = StyleProps::default();
            style
                .set_dynamic(StyleId::BorderWidthTop, &StyleValue::Text(text.into()))
                .unwrap();
            round_trip(style);
        }
        for text in [
            "clamp(20px, 4vw, 32px)",
            "calc(1rem + 4px)",
            "min(2rem, 40px)",
            "max(16px, 3cqw)",
            "calc(infinity * 1vw)",
            "calc(-infinity * 1vw)",
        ] {
            let mut style = StyleProps::default();
            style
                .set_dynamic(StyleId::LineHeight, &StyleValue::Text(text.into()))
                .unwrap();
            assert!(matches!(
                style.relative.get_spec(StyleId::LineHeight),
                Some(LengthSpec::Math(_))
            ));
            round_trip(style);
        }
        for (row, text) in [
            (StyleId::FontSize, "clamp(16px, 4vw, 32px)"),
            (
                StyleId::BorderWidthLeft,
                "clamp(0px, (100vw - 900px) * 1000, 1px)",
            ),
            (StyleId::LetterSpacing, "calc(-0.02rem + 1px)"),
        ] {
            let mut style = StyleProps::default();
            style
                .set_dynamic(row, &StyleValue::Text(text.into()))
                .unwrap();
            assert!(matches!(
                style.relative.get_spec(row),
                Some(LengthSpec::Math(_))
            ));
            round_trip(style);
        }
    }

    fn round_trip(style: StyleProps) {
        let op = crate::Op::SetStyle {
            id: 1,
            patch: Box::new(style),
        };
        let frame = crate::wire::encode(1, 0, std::slice::from_ref(&op));
        assert_eq!(crate::wire::decode(&frame).unwrap().ops, [op]);
    }

    #[test]
    fn malformed_retained_lengths_are_refused() {
        for (row, tag, unit, n) in [
            (StyleId::FontSize, 6, 255, 1.0),
            (StyleId::FontSize, 6, 0, -1.0),
            (StyleId::FontSize, 6, 0, f32::INFINITY),
            (StyleId::FontSize, 2, 255, 1.0),
            (StyleId::FontSize, 5, 0, 0.0),
            (StyleId::FontSize, 3, 0, 1.0),
            (StyleId::Width, 6, 0, 1.0),
            (StyleId::Opacity, 6, 0, 1.0),
        ] {
            let mut style = StyleProps::default();
            style.mask.set(row);
            let mut w = Writer::new();
            w.u16(1);
            w.u32(row.bit());
            w.u8(tag);
            if matches!(tag, 2 | 4 | 5 | 6) {
                w.u8(unit);
            }
            w.f32(n);
            assert_eq!(
                decode(&mut style, &mut Reader::new(w.as_slice())),
                Err(DecodeError::InvalidRelativeLength)
            );
        }
        // Tag 7 (LengthSpec::Math): refused on non-math rows (`Opacity`, `Width`),
        // when truncated, or when carrying disallowed %, env(), var(), or compactable expressions.
        let mut valid_math = StyleProps::default();
        valid_math
            .set_dynamic(
                StyleId::LineHeight,
                &StyleValue::Text("calc(1rem + 4px)".into()),
            )
            .unwrap();
        let Some(LengthSpec::Math(good_cmp)) =
            valid_math.relative.get_spec(StyleId::LineHeight).cloned()
        else {
            panic!("expected Math");
        };
        for bad_row in [StyleId::Opacity, StyleId::Width] {
            let mut style = StyleProps::default();
            style.mask.set(bad_row);
            let mut w = Writer::new();
            w.u16(1);
            w.u32(bad_row.bit());
            w.u8(7);
            good_cmp.encode(&mut w);
            assert_eq!(
                decode(&mut style, &mut Reader::new(w.as_slice())),
                Err(DecodeError::InvalidRelativeLength)
            );
        }
        {
            let mut style = StyleProps::default();
            style.mask.set(StyleId::LineHeight);
            let mut w = Writer::new();
            w.u16(1);
            w.u32(StyleId::LineHeight.bit());
            w.u8(7);
            assert!(decode(&mut style, &mut Reader::new(w.as_slice())).is_err());
        }
        for bad_expr in [
            "min(10px, 50%)",
            "max(10px, env(safe-area-inset-top))",
            "calc(10px + var(--x))",
        ] {
            let crate::Dimension::Compare(bad_cmp) =
                crate::Dimension::parse_calc(bad_expr).expect(bad_expr)
            else {
                panic!("expected Compare for {bad_expr}");
            };
            let mut style = StyleProps::default();
            style.mask.set(StyleId::LineHeight);
            let mut w = Writer::new();
            w.u16(1);
            w.u32(StyleId::LineHeight.bit());
            w.u8(7);
            bad_cmp.encode(&mut w);
            assert_eq!(
                decode(&mut style, &mut Reader::new(w.as_slice())),
                Err(DecodeError::InvalidRelativeLength),
                "{bad_expr}"
            );
        }
    }

    #[test]
    fn wire_tag_8_translate_round_trips_and_refuses_malformed() {
        use crate::ViewportUnit::{self, Cqw, Dvh, Vh, Vw};
        use TranslateLength::{Points, Viewport};
        for id in [StyleId::Translate, StyleId::PressTranslate] {
            for unit in ViewportUnit::ALL.into_iter().filter(|u| !u.is_container()) {
                let axes = [Points(12.5), Viewport(unit, -50.0)];
                let mut style = StyleProps::default();
                style.set_viewport_translate(id, axes).unwrap();
                assert_eq!(
                    style.relative.get_spec(id),
                    Some(&LengthSpec::Translate(axes))
                );
                round_trip(style);
            }
            let mut both = StyleProps::default();
            both.set_viewport_translate(id, [Viewport(Vw, 25.0), Viewport(Dvh, 75.0)])
                .unwrap();
            round_trip(both);
        }
        let decode_tag8 = |row: StyleId, write_axes: &dyn Fn(&mut Writer)| {
            let mut style = StyleProps::default();
            style.mask.set(row);
            let mut w = Writer::new();
            w.u16(1);
            w.u32(row.bit());
            w.u8(8);
            write_axes(&mut w);
            decode(&mut style, &mut Reader::new(w.as_slice()))
        };
        let decode_axes = |row: StyleId, axes: [(u8, Option<u8>, f32); 2]| {
            decode_tag8(row, &|w| {
                for (kind, unit, n) in axes {
                    w.u8(kind);
                    if let Some(u) = unit {
                        w.u8(u);
                    }
                    w.f32(n);
                }
            })
        };
        let vh = Some(Vh as u8);
        for bad_row in [
            StyleId::Opacity,
            StyleId::Width,
            StyleId::TranslatePercent,
            StyleId::TranslateZ,
            StyleId::PressTranslatePercent,
        ] {
            let err = decode_axes(bad_row, [(0, None, 0.0), (1, vh, 50.0)]);
            assert_eq!(err, Err(DecodeError::InvalidRelativeLength));
        }
        for bad in [
            [(0, None, 10.0), (0, None, 20.0)],
            [(1, Some(Cqw as u8), 50.0), (0, None, 0.0)],
            [(1, Some(255), 50.0), (0, None, 0.0)],
            [(0, None, f32::NAN), (1, vh, 50.0)],
            [(0, None, 0.0), (1, vh, f32::INFINITY)],
            [(3, None, 0.0), (1, vh, 50.0)],
        ] {
            assert_eq!(
                decode_axes(StyleId::Translate, bad),
                Err(DecodeError::InvalidRelativeLength)
            );
        }
        assert!(decode_tag8(StyleId::Translate, &|w| w.u8(1)).is_err());

        // Tag 8 axis kind 2 (Rem) and Tag 9 (TranslateZ Rem) round-trip and refuse malformed.
        for id in [StyleId::Translate, StyleId::PressTranslate] {
            let mut style = StyleProps::default();
            style
                .set_dynamic(
                    id,
                    &StyleValue::Text("calc(1048576rem - 16777217px) 0.5rem".into()),
                )
                .unwrap();
            round_trip(style);
        }
        let mut z_style = StyleProps::default();
        z_style
            .set_dynamic(
                StyleId::TranslateZ,
                &StyleValue::Text("0 0 calc(2rem - 6px)".into()),
            )
            .unwrap();
        round_trip(z_style);

        for (px, rem) in [
            (0.0, 0.0),
            (-0.0, 1.0),
            (0.0, -0.0),
            (f64::NAN, 1.0),
            (f64::INFINITY, 1.0),
            (0.0, f64::INFINITY),
            (0.0, 1e38),
        ] {
            let err = decode_tag8(StyleId::Translate, &|w| {
                w.u8(2);
                w.f64(px);
                w.f64(rem);
                w.u8(0);
                w.f32(0.0);
            });
            assert_eq!(err, Err(DecodeError::InvalidRelativeLength));

            let mut z = StyleProps::default();
            z.mask.set(StyleId::TranslateZ);
            let mut w = Writer::new();
            w.u16(1);
            w.u32(StyleId::TranslateZ.bit());
            w.u8(9);
            w.f64(px);
            w.f64(rem);
            assert_eq!(
                decode(&mut z, &mut Reader::new(w.as_slice())),
                Err(DecodeError::InvalidRelativeLength)
            );
        }
        // Tag 9 on non-TranslateZ rows is refused.
        for bad_row in [StyleId::Translate, StyleId::PressTranslate, StyleId::Width] {
            let mut s = StyleProps::default();
            s.mask.set(bad_row);
            let mut w = Writer::new();
            w.u16(1);
            w.u32(bad_row.bit());
            w.u8(9);
            w.f64(-4.0);
            w.f64(1.0);
            assert_eq!(
                decode(&mut s, &mut Reader::new(w.as_slice())),
                Err(DecodeError::InvalidRelativeLength)
            );
        }
    }
}
