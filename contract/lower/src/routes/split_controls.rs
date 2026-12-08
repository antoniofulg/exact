//! @ref LLP 1123 D15 — iOS/iPadOS split view and tab sidebar controls, read on the route that
//! projects the split or on the navigation root's tablist that projects the tab bar controller.
//! Each maps to one UIKit property of `UISplitViewController` or `UITabBarController.sidebar`.

use super::NavPlace;
use crate::error::err;
use crate::LowerError;
use contract_syntax::{Attr, Expr};

/// The split column width attributes (`<length> | <percentage> | auto`).
const SPLIT_WIDTHS: [&str; 3] = [
    "navigationPrimaryColumnWidth",
    "navigationSupplementaryColumnWidth",
    "navigationInspectorWidth",
];

/// The split column min/max width attributes (`<length> | auto`).
const SPLIT_LIMITS: [&str; 6] = [
    "navigationPrimaryColumnMinWidth",
    "navigationPrimaryColumnMaxWidth",
    "navigationSupplementaryColumnMinWidth",
    "navigationSupplementaryColumnMaxWidth",
    "navigationInspectorMinWidth",
    "navigationInspectorMaxWidth",
];

/// Split enumeration controls and their accepted words.
const SPLIT_WORDS: [(&str, &[&str], &str); 2] = [
    (
        "navigationSplitDisplayMode",
        &[
            "automatic",
            "secondary-only",
            "one-beside-secondary",
            "one-over-secondary",
            "two-beside-secondary",
            "two-over-secondary",
            "two-displace-secondary",
        ],
        "\"automatic\" (the default), \"secondary-only\", \"one-beside-secondary\", \"one-over-secondary\", \"two-beside-secondary\", \"two-over-secondary\" or \"two-displace-secondary\"",
    ),
    (
        "navigationSplitBehavior",
        &["automatic", "tile", "overlay", "displace"],
        "\"automatic\" (the default), \"tile\", \"overlay\" or \"displace\"",
    ),
];

/// Tab sidebar controls on the navigation root's tablist and their accepted words.
const SIDEBAR_WORDS: [(&str, &[&str], &str); 3] = [
    (
        "navigationSidebarHidden",
        &["true", "false"],
        "\"true\" (hide the sidebar) or \"false\" (show the sidebar); unset, UIKit decides and the person can change it",
    ),
    (
        "navigationSidebarPlacement",
        &["automatic", "sidebar", "tab-bar"],
        "\"automatic\" (the default), \"sidebar\" or \"tab-bar\"",
    ),
    (
        "navigationSidebarLayout",
        &["automatic", "overlap", "tile"],
        "\"automatic\" (the default), \"overlap\" or \"tile\"",
    ),
];

/// Whether `s` is a positive finite point/px length (`"280"`, `"280px"`, `"280.5px"`).
fn is_positive_length(s: &str) -> bool {
    let body = s.strip_suffix("px").unwrap_or(s);
    if body.is_empty()
        || body.bytes().any(|b| b.is_ascii_whitespace())
        || body.starts_with(['+', '-'])
    {
        return false;
    }
    body.parse::<f64>().is_ok_and(|v| v.is_finite() && v > 0.0)
}

/// Whether `s` is a positive finite percentage in `(0%, 100%]` (`"30%"`, `"33.3%"`).
fn is_positive_percentage(s: &str) -> bool {
    let Some(body) = s.strip_suffix('%') else {
        return false;
    };
    if body.is_empty()
        || body.bytes().any(|b| b.is_ascii_whitespace())
        || body.starts_with(['+', '-'])
    {
        return false;
    }
    body.parse::<f64>()
        .is_ok_and(|p| p.is_finite() && p > 0.0 && p <= 100.0)
}

/// Refuses split and sidebar controls on elements that never project them, and refuses malformed
/// literal values; `route`: whether the element is a route.
pub(crate) fn check(place: &NavPlace, attrs: &[Attr], route: bool) -> Result<(), LowerError> {
    let literal = |name: &str| match attrs
        .iter()
        .rev()
        .find(|a| a.name == name)
        .map(|a| &a.value)
    {
        Some(Expr::Str(s, _)) => Some(Some(s.as_str())),
        Some(_) => Some(None),
        None => None,
    };
    let in_root = !matches!(
        place,
        NavPlace::Outside | NavPlace::UnplacedRouteChild | NavPlace::UnplacedRouteRow
    );
    let in_route = matches!(
        place,
        NavPlace::RouteChild { .. } | NavPlace::RouteRow { .. } | NavPlace::InRoute
    );
    let root_tablist = !route && literal("role") == Some(Some("tablist")) && in_root && !in_route;

    for name in SPLIT_WIDTHS {
        let Some(a) = attrs.iter().rev().find(|a| a.name == name) else {
            continue;
        };
        if !route {
            return err(
                "lower-attr-value",
                format!(
                    "`{name}` is read only on a route (an element with a `navigationKey`), which projects a split column; elsewhere no host reads it"
                ),
                a.span,
            );
        }
        if let Expr::Str(s, _) = &a.value {
            if s != "auto" && !is_positive_length(s) && !is_positive_percentage(s) {
                return err(
                    "lower-attr-value",
                    format!(
                        "`{name}` takes \"auto\" (the default), a positive length in points/px (e.g. \"280\" or \"280px\"), or a percentage above 0% and at most 100% (e.g. \"30%\"); given \"{s}\""
                    ),
                    a.span,
                );
            }
        }
    }

    for name in SPLIT_LIMITS {
        let Some(a) = attrs.iter().rev().find(|a| a.name == name) else {
            continue;
        };
        if !route {
            return err(
                "lower-attr-value",
                format!(
                    "`{name}` is read only on a route (an element with a `navigationKey`), which projects a split column; elsewhere no host reads it"
                ),
                a.span,
            );
        }
        if let Expr::Str(s, _) = &a.value {
            if s != "auto" && !is_positive_length(s) {
                return err(
                    "lower-attr-value",
                    format!(
                        "`{name}` takes \"auto\" (the default) or a positive length in points/px (e.g. \"240\" or \"240px\"); given \"{s}\""
                    ),
                    a.span,
                );
            }
        }
    }

    for (name, words, takes) in SPLIT_WORDS {
        let Some(a) = attrs.iter().rev().find(|a| a.name == name) else {
            continue;
        };
        if !route {
            return err(
                "lower-attr-value",
                format!(
                    "`{name}` is read only on a route (an element with a `navigationKey`), which projects a split view; elsewhere no host reads it"
                ),
                a.span,
            );
        }
        if let Expr::Str(s, _) = &a.value {
            if !words.contains(&s.as_str()) {
                return err(
                    "lower-attr-value",
                    format!("`{name}` takes {takes}; given \"{s}\""),
                    a.span,
                );
            }
        }
    }

    for (name, words, takes) in SIDEBAR_WORDS {
        let Some(a) = attrs.iter().rev().find(|a| a.name == name) else {
            continue;
        };
        if !root_tablist {
            return err(
                "lower-attr-value",
                format!(
                    "`{name}` is read only on the navigation root's tablist (`role=\"tablist\"`), which projects the tab sidebar; elsewhere no host reads it"
                ),
                a.span,
            );
        }
        if let Expr::Str(s, _) = &a.value {
            if !words.contains(&s.as_str()) {
                return err(
                    "lower-attr-value",
                    format!("`{name}` takes {takes}; given \"{s}\""),
                    a.span,
                );
            }
        }
    }

    Ok(())
}
