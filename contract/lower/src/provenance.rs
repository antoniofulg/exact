//! @ref LLP 1123 D5, "Provenance" — a reservation reads only incoming observations. A raw
//! one, a native target's safe area or the owner controller's system minimum, is read as the
//! host reports it, without the provenance that takes Exact's own contributions out of an
//! incoming band (D11), so a target's safe area counts what Exact reserves and a reservation
//! that read it would grow by what it reserves. Lowering refuses a raw name in a reservation's
//! value, directly, in a fallback, or through a custom property any of whose declarations
//! reads one, a property being checked by its name wherever it is declared. The kernel
//! resolves such a reservation as invalid, so the rule holds for a plan another compiler
//! wrote.

use crate::LowerError;
use contract_syntax::{Attr, Expr, Span, TemplatePart};
use contract_types::Checked;
use exact_kernel::style::calc::raw_read;
use exact_kernel::style::safe_area_properties::is_author_name;
use std::collections::{BTreeMap, BTreeSet};

/// The reservation properties (D11): what a box adds to the unsafe area inside it.
const RESERVATIONS: &[&str] = &["-exact-additional-safe-area", "-exact-safe-area-padding"];

/// Sizing and spacing properties that contribute to a D12 bar's reserved depth (D5, D12).
const BAR_DEPTH_PROPS: &[&str] = &[
    "width",
    "min-width",
    "max-width",
    "height",
    "min-height",
    "max-height",
    "padding",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "padding-block",
    "padding-block-start",
    "padding-block-end",
    "padding-inline",
    "padding-inline-start",
    "padding-inline-end",
    "margin",
    "margin-top",
    "margin-right",
    "margin-bottom",
    "margin-left",
    "margin-block",
    "margin-block-start",
    "margin-block-end",
    "margin-inline",
    "margin-inline-start",
    "margin-inline-end",
    "border-width",
    "border-top-width",
    "border-right-width",
    "border-bottom-width",
    "border-left-width",
];

fn base_prop(name: &str) -> &str {
    contract_syntax::media::media_of(name).map_or(name, |(_, p)| p)
}

/// The reservation property `name` writes (base or inside `@media`), if any.
fn reservation_name(name: &str) -> Option<&str> {
    let prop = base_prop(name);
    RESERVATIONS.contains(&prop).then_some(prop)
}

/// Whether `attrs` declares this box or style as a D12 bar on any edge.
fn is_bar(attrs: &[Attr]) -> bool {
    attrs.iter().any(|a| {
        base_prop(&a.name) == "-exact-safe-area-bar"
            && texts(&a.value).any(|t| {
                t.split_whitespace()
                    .any(|w| matches!(w, "top" | "right" | "bottom" | "left" | "start" | "end"))
            })
    })
}

/// A refusal for each reservation or D12 bar depth in `checked`'s expanded view and its styles
/// that reads a raw observation.
pub(crate) fn check(checked: &Checked<'_>) -> Vec<LowerError> {
    let checking = contract_checking::Checking::new(checked);
    let view = checking.expanded();
    let groups: Vec<&[Attr]> = view
        .walk()
        .filter_map(|v| v.element().map(|(_, _, attrs)| attrs))
        .chain(checked.file.styles.iter().map(|s| s.attrs.as_slice()))
        .collect();
    let has_target = groups
        .iter()
        .any(|group| is_bar(group) || group.iter().any(|a| reservation_name(&a.name).is_some()));
    if !has_target {
        return Vec::new();
    }
    let custom_attrs: Vec<&Attr> = groups
        .iter()
        .flat_map(|g| g.iter())
        .filter(|a| is_author_name(&a.name))
        .collect();
    // Each custom property one of whose declarations reads a raw observation, or another
    // such property, with that declaration, until a pass adds none
    let mut raw: BTreeMap<&str, Span> = BTreeMap::new();
    loop {
        let before = raw.len();
        for a in &custom_attrs {
            let reads = texts(&a.value).any(|t| raw_read(t, &|n| raw.contains_key(n)).is_some());
            if reads && !raw.contains_key(a.name.as_str()) {
                raw.insert(&a.name, a.span);
            }
        }
        if raw.len() == before {
            break;
        }
    }
    let mut seen = BTreeSet::new();
    let mut errors = Vec::new();
    for group in groups {
        let bar = is_bar(group);
        for a in group {
            let prop = reservation_name(&a.name).or_else(|| {
                let p = base_prop(&a.name);
                (bar && BAR_DEPTH_PROPS.contains(&p)).then_some(p)
            });
            let Some(prop) = prop else {
                continue;
            };
            let Some(read) = texts(&a.value).find_map(|t| raw_read(t, &|n| raw.contains_key(n)))
            else {
                continue;
            };
            let span = a.span;
            if seen.insert((span.source_id, span.line, span.col)) {
                errors.push(refusal(a, prop, &read, raw.get(read.as_str())));
            }
        }
    }
    errors
}

/// The refusal of `a`, which reads `read`, a raw observation, or a custom property `declared`
/// there declares from one.
fn refusal(a: &Attr, prop: &str, read: &str, declared: Option<&Span>) -> LowerError {
    let what = match declared {
        Some(at) => format!(", and a declaration of `{read}` on line {} reads a raw observation. Lowering checks a custom property by its name, wherever it is declared: if this reservation reads another declaration of `{read}`, give that one a name of its own", at.line),
        None => ", a raw observation".to_string(),
    };
    LowerError {
        id: "lower-reservation-reads-raw",
        message: format!(
            "`{prop}` reads `var({read})`{what}. A reservation reads only incoming observations (LLP 1123 D5): a native target's safe area counts what Exact reserves, so a reservation that read it would grow by what it reserves, and the system minimum is raw as well. Read the box's own `var(--exact-safe-area-inset-*)`, its keyboard's or its layout regions'",
        ),
        span: a.span,
    }
}

/// The literal texts of an attribute's value, in every arm of a choice.
fn texts(value: &Expr) -> impl Iterator<Item = &str> {
    value.walk().flat_map(|e| match e {
        Expr::Str(s, _) => vec![s.as_str()],
        Expr::Template(parts, _) => (parts.iter())
            .filter_map(|p| match p {
                TemplatePart::Text(t) => Some(t.as_str()),
                TemplatePart::Expr(_) => None,
            })
            .collect(),
        _ => Vec::new(),
    })
}
