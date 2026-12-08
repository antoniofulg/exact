//! `style-undrawn` (LLP 1159.000 D4): for each target the app ships, each
//! style row the app sets that the target's host does not draw there, from
//! the schema's `hosts` column (`vocab::style_hosts`). A lint: the app runs
//! and the node draws as if the row were unset. A `best-effort` entry says
//! nothing here; `contract vocab` prints it.

use crate::control_roles::Rows;
use crate::{vocab, LowerError};
use contract_checking::View;
use contract_syntax::{Expr, Span, StyleDecl};
use exact_kernel::StyleId;

/// One row a declaration sets where a host does not draw it.
struct Found<'t> {
    /// The row and the scope its entry has, with why: one line each.
    row: StyleId,
    on: Option<&'static str>,
    why: &'static str,
    /// The attribute as first written and every distinct declaration span that sets it.
    name: String,
    spans: Vec<Span>,
    targets: Vec<&'t crate::icons::Target>,
}

/// The host whose column judges a target: tvOS runs iOS's presenter. A
/// target with no column (the web, which is the oracle; the terminal, which
/// has its own; watchOS, whose presenter the column was not read for) is
/// not judged.
fn column(target: &str) -> Option<&'static str> {
    Some(match target {
        "ios" | "tvos" => "ios",
        "macos" => "macos",
        "linux" => "linux",
        "windows" => "windows",
        "android" => "android",
        _ => return None,
    })
}

/// Whether a value may set the row: anything but a literal `none`, `normal`
/// or the row's default.
fn sets(row: StyleId, value: &Expr) -> bool {
    match value {
        Expr::None(_) => false,
        Expr::Str(v, _) => {
            let v = v.trim();
            !(v.eq_ignore_ascii_case("none")
                || v.eq_ignore_ascii_case("normal")
                || vocab::default(row).is_some_and(|d| d.eq_ignore_ascii_case(v)))
        }
        _ => true,
    }
}

/// Every undrawn row, once a row, scope and reason, naming each target.
pub(crate) fn undrawn(view: &View<'_>, styles: &[StyleDecl], out: &mut Vec<LowerError>) {
    let targets = crate::icons::shipped();
    if !targets.iter().any(|t| column(&t.name).is_some()) {
        return;
    }
    let mut found: Vec<Found> = Vec::new();
    for (node, in_svg) in view.walk_with(false, |node, in_svg| {
        match node.element().map(|(tag, _, _)| tag) {
            Some("svg") => true,
            Some("foreignObject") => false,
            _ => *in_svg,
        }
    }) {
        if let Some((tag, _, attrs)) = node.element() {
            // The `svg` element and `foreignObject` itself are SVG elements;
            // boxes inside `foreignObject` are boxes again.
            let here = in_svg || tag == "svg" || tag == "foreignObject";
            let scope = if here { "svg" } else { "box" };
            let node_rows = Rows::of(attrs, styles);
            for a in node_rows.all().filter(|a| a.written) {
                for row in crate::tags::rows(a)
                    .into_iter()
                    .filter(|row| sets(*row, &a.value))
                {
                    if matches!(row, StyleId::AnchorTop | StyleId::AnchorBottom)
                        && !crate::anchor_inset::is_winning_side(attrs, a)
                    {
                        continue;
                    }
                    if row == StyleId::Transform
                        && scope == "box"
                        && crate::box_transform::lowers_to_rows(tag, node_rows.all(), a)
                    {
                        continue;
                    }
                    for entry in vocab::style_hosts(row) {
                        if !entry.none || entry.on.is_some_and(|on| on != scope) {
                            continue;
                        }
                        for target in targets
                            .iter()
                            .filter(|t| column(&t.name) == Some(entry.host))
                        {
                            match found
                                .iter_mut()
                                .find(|f| f.row == row && f.on == entry.on && f.why == entry.why)
                            {
                                Some(f) => {
                                    if !f.targets.iter().any(|t| t.name == target.name) {
                                        f.targets.push(target);
                                    }
                                    if !f.spans.contains(&a.span) {
                                        f.spans.push(a.span);
                                    }
                                }
                                None => found.push(Found {
                                    row,
                                    on: entry.on,
                                    why: entry.why,
                                    name: a.name.clone(),
                                    spans: vec![a.span],
                                    targets: vec![target],
                                }),
                            }
                        }
                    }
                }
            }
        }
    }
    for f in found {
        let ships: Vec<String> = f.targets.iter().map(|t| t.described()).collect();
        let first = f.spans[0];
        let set = match f.spans.len() {
            1 => format!("set at line {}", first.line),
            n => format!("set {n} times, the first at line {}", first.line),
        };
        out.push(LowerError {
            id: "style-undrawn",
            message: format!(
                "`{}` is not drawn on {}: {}. The node draws there as if it were unset ({set}; LLP 1159.000). `contract vocab {}` says what each host does",
                f.name,
                ships.join(" and "),
                f.why,
                f.name
            ),
            span: first,
        });
    }
}

/// Targets that do not yet honour `:active transition`, and what a press does there.
/// Delete this row when the Apple hosts take `press_transition` (LLP 1061 D7, #3306).
const ACTIVE_TRANSITION_UNHONOURED: [(&[&str], &str); 1] = [(
    &["ios", "macos", "tvos", "watchos"],
    "an authored press takes 120 ms both ways there, whatever `transition` says, until the Apple hosts honour authored press timing (LLP 1061 D7)",
)];

/// Warn once per `:active transition` declaration when the app ships targets
/// that do not yet honour it (LLP 1061 D7, #3306).
pub(crate) fn active_transition(view: &View<'_>, styles: &[StyleDecl], out: &mut Vec<LowerError>) {
    let targets = crate::icons::shipped();
    let clauses: Vec<String> = ACTIVE_TRANSITION_UNHONOURED
        .iter()
        .filter_map(|(hosts, what)| {
            let matched: Vec<String> = targets
                .iter()
                .filter(|t| hosts.contains(&t.name.as_str()))
                .map(|t| t.described())
                .collect();
            (!matched.is_empty()).then(|| format!("on {}: {what}", matched.join(" and ")))
        })
        .collect();
    if clauses.is_empty() {
        return;
    }
    let style = |name: &str| {
        styles
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.attrs.as_slice())
    };
    let mut spans = std::collections::BTreeSet::new();
    for node in view.walk() {
        let Some((_, _, attrs)) = node.element() else {
            continue;
        };
        // An empty string writes an empty list and makes the press-in immediate.
        spans.extend(
            crate::class::state_row_sources(attrs, ":active transition", &style)
                .into_iter()
                .filter(|a| a.written && !matches!(&a.value, Expr::None(_)))
                .map(|a| a.span),
        );
    }
    let summary = clauses.join("; ");
    for span in spans {
        out.push(LowerError {
            id: "active-transition-host",
            message: format!(
                "`transition` in `:active` is not yet honoured everywhere this app ships: {summary}"
            ),
            span,
        });
    }
}
