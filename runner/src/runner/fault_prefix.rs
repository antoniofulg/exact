//! HTTP(S)/WS(S) prefix matching for driver faults (LLP 1103).

use exact_grants::split_canonical_net_url;

pub(in crate::runner) fn url_starts_with_prefix(url: &str, prefix: &str) -> bool {
    url.starts_with(prefix) || url_prefix_match_len(url, prefix).is_some()
}

/// Use the canonical spelling for a matching origin and the literal spelling
/// for raw matches such as a prefix ending inside an IPv4 address.
pub(super) fn url_prefix_match_len(url: &str, prefix: &str) -> Option<usize> {
    if let Some((url_origin, url_rest)) = split_canonical_net_url(url) {
        if let Some((prefix_origin, prefix_rest)) = split_canonical_net_url(prefix) {
            if url_origin == prefix_origin && url_rest.starts_with(prefix_rest) {
                // JavaScript measures the same strings in UTF-16 code units.
                return Some(prefix_origin.len() + prefix_rest.encode_utf16().count());
            }
        } else if let Some((scheme, _)) = url_origin.split_once("://") {
            if (scheme.len() + 1..=scheme.len() + 3).contains(&prefix.len())
                && url_origin.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
            {
                return Some(prefix.len());
            }
        }
    }
    url.starts_with(prefix)
        .then(|| prefix.encode_utf16().count())
}
