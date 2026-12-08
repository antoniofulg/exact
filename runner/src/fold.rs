//! `foldAccents(text)`: one fixed accent fold for matching on native hosts.
//!
//! @ref LLP 1017.003 §Refused (expo/exact#2786) — Unicode canonical
//! decomposition (NFD, UAX #15) with every nonspacing mark
//! (General_Category Mn) removed and Hangul syllables (U+AC00..=U+D7A3) left
//! as written. No locale, no case change. Decomposition and marks both pin
//! `icu_normalizer` and `icu_properties` at `=2.3.0` (`runner/Cargo.toml`).

use icu_normalizer::DecomposingNormalizer;
use icu_properties::{props::GeneralCategory, CodePointMapData};
use std::borrow::Cow;

/// [`fold_accents_bounded`]'s signature.
pub type AccentFold = for<'a> fn(&'a str, usize) -> Option<Cow<'a, str>>;

/// `foldAccents(text)`: `text` in NFD with every nonspacing mark removed and
/// Hangul syllables left as written, or `None` when that would pass
/// `max_bytes` of UTF-8. Borrowed when nothing changes.
pub fn fold_accents_bounded(text: &str, max_bytes: usize) -> Option<Cow<'_, str>> {
    if text.is_ascii() {
        return (text.len() <= max_bytes).then_some(Cow::Borrowed(text));
    }
    // Through `Baked`'s provider so a binary shares one NFD table with parley
    // (vendor/parley patch 29). ICU4X's NFD sorts combining runs with stable
    // `slice::sort_by_key`, avoiding quadratic reordering on long mark runs.
    let nfd = DecomposingNormalizer::try_new_nfd_unstable(&icu_normalizer::provider::Baked)
        .expect("baked NFD data");
    let nfd = nfd.as_borrowed();
    let gc = const { CodePointMapData::<GeneralCategory>::new() };
    let hangul = |c: char| ('\u{AC00}'..='\u{D7A3}').contains(&c);
    let mut out = String::with_capacity(text.len().min(max_bytes));
    for piece in text.split_inclusive(hangul) {
        let tail = piece.chars().next_back().filter(|&c| hangul(c));
        let run = &piece[..piece.len() - tail.map_or(0, char::len_utf8)];
        for d in nfd
            .normalize_iter(run.chars())
            .filter(|&d| gc.get(d) != GeneralCategory::NonspacingMark)
            .chain(tail)
        {
            if out.len() + d.len_utf8() > max_bytes {
                return None;
            }
            out.push(d);
        }
    }
    debug_assert!(out.len() <= max_bytes);
    Some(if out == text {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use icu_normalizer::DecomposingNormalizerBorrowed;

    fn reference(text: &str) -> String {
        let nfd = DecomposingNormalizerBorrowed::new_nfd();
        let gc = CodePointMapData::<GeneralCategory>::new();
        let syllable = |c: char| ('\u{AC00}'..='\u{D7A3}').contains(&c);
        let mut out = String::new();
        for piece in text.split_inclusive(syllable) {
            let last = piece.chars().next_back().filter(|&c| syllable(c));
            let run = &piece[..piece.len() - last.map_or(0, char::len_utf8)];
            out.extend(
                nfd.normalize_iter(run.chars())
                    .filter(|&d| gc.get(d) != GeneralCategory::NonspacingMark),
            );
            out.extend(last);
        }
        out
    }

    #[test]
    fn folds_the_table_with_an_exact_bound() {
        for (input, want) in [
            ("\u{e9}", "e"),
            ("e\u{301}", "e"),
            ("Vi\u{1ec7}t", "Viet"),
            ("\u{3ac}", "\u{3b1}"),
            ("\u{451}", "\u{435}"),
            (
                "\u{645}\u{64e}\u{631}\u{652}\u{62d}\u{64e}\u{628}\u{64b}\u{627}",
                "\u{645}\u{631}\u{62d}\u{628}\u{627}",
            ),
            ("\u{d55c}\u{301}", "\u{d55c}"),
            ("\u{301}\u{d55c}", "\u{d55c}"),
            ("\u{9cb}", "\u{9c7}\u{9be}"),
            ("\u{301}", ""),
            // A removed starter (U+034F, class 0) still ends the run NFD orders.
            ("\u{302e}\u{34f}\u{1b44}", "\u{302e}\u{1b44}"),
            ("\u{302e}\u{301}\u{1b44}", "\u{1b44}\u{302e}"),
        ] {
            let folded = fold_accents_bounded(input, want.len());
            assert_eq!(folded.as_deref(), Some(want), "{input:?}");
            if !want.is_empty() {
                assert_eq!(
                    fold_accents_bounded(input, want.len() - 1),
                    None,
                    "{input:?}"
                );
            }
        }
        let key = fold_accents_bounded(&"CAL\u{c9}".to_lowercase(), 64)
            .unwrap()
            .into_owned();
        assert_eq!(key, "cale");
        assert!("calendar".contains(&key));
        for same in [
            "",
            "Calendar 123!",
            "\u{df}\u{f8}\u{142}\u{e6}\u{131}",
            "\u{fb01}\u{ff21}",
            "\u{d55c}\u{ac00}\u{d7a3}",
            "a\u{1734}",
            "a\u{1171e}",
        ] {
            let folded = fold_accents_bounded(same, same.len());
            assert!(
                matches!(folded, Some(Cow::Borrowed(s)) if s == same),
                "{same:?}: {folded:?}"
            );
        }
    }

    #[test]
    fn every_scalar_and_every_mark_matches_icu4x() {
        let mut buffer = [0u8; 4];
        for c in '\0'..=char::MAX {
            let text = c.encode_utf8(&mut buffer);
            assert_eq!(
                fold_accents_bounded(text, 16).as_deref(),
                Some(reference(text).as_str()),
                "U+{:04X}",
                c as u32
            );
        }
    }

    #[test]
    fn sequences_match_icu4x() {
        let pool = [
            'a',
            'A',
            '\u{e9}',
            '\u{1f82}',
            '\u{344}',
            '\u{f73}',
            '\u{1d160}',
            '\u{9cb}',
            '\u{300}',
            '\u{301}',
            '\u{315}',
            '\u{316}',
            '\u{334}',
            '\u{345}',
            '\u{34f}',
            '\u{941}',
            '\u{302e}',
            '\u{1b44}',
            '\u{1d165}',
            '\u{1d16e}',
            '\u{16ff0}',
            '\u{1734}',
            '\u{d55c}',
            '\u{1100}',
            '\u{1161}',
            '\u{11a8}',
            '\u{3099}',
        ];
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = |bound: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % bound as u64) as usize
        };
        for _ in 0..50_000 {
            let len = next(12);
            let text: String = (0..len).map(|_| pool[next(pool.len())]).collect();
            assert_eq!(
                fold_accents_bounded(&text, 256).as_deref(),
                Some(reference(&text).as_str()),
                "{text:?}"
            );
        }
        // Long runs stay fast: 16,384 marks of each of two classes.
        let removed = format!("{}{}", "\u{315}".repeat(16_384), "\u{300}".repeat(16_384));
        assert_eq!(fold_accents_bounded(&removed, 0).as_deref(), Some(""));
        let kept = format!("{}{}", "\u{302e}".repeat(16_384), "\u{1b44}".repeat(16_384));
        let want = format!("{}{}", "\u{1b44}".repeat(16_384), "\u{302e}".repeat(16_384));
        assert_eq!(
            fold_accents_bounded(&kept, want.len()).as_deref(),
            Some(want.as_str())
        );
    }
}
