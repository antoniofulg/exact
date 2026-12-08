//! The root's viewport: the page's `<meta name="viewport">`, and the root's
//! fit to the visual viewport.

use super::Em;
use exact_kernel::PropId;
use exact_plan::{BindingKind, NodesId, Plan};
use exact_web::host::template::Parts;
use std::fmt::Write as _;

/// Fits the root to the visual viewport from before the first layout under
/// `resizes-content`, which Safari before iOS 27.3 ignores (`fitViewport`,
/// document.js).
/// Emitted ahead of every statement that adds a `resize` listener, so a commit
/// that answers one finds the root fitted (`onVisualViewport`).
///
/// The fit writes the root's height, and `exactViewport`'s reading of the
/// layout after it would bring layout up to date with that write. Where the
/// plan reads the source, the reading is taken first (`viewportAhead`,
/// facts.js); the answer says whether it was, for the import.
pub(super) fn fit(em: &mut Em<'_>, root: usize, body: &mut String) -> bool {
    let widget = em.parts[root]
        .as_ref()
        .and_then(|p| p.props.get("interactiveWidget"));
    if !widget.is_some_and(|w| w == "resizes-content") {
        return false;
    }
    let plan = em.plan;
    let mut readers = plan
        .resources
        .iter()
        .filter(|r| plan.str(r.source) == "exactViewport")
        .peekable();
    let ahead = readers.peek().is_some();
    if ahead {
        // As facts.js `safeArea`: a reader of an inset has the probe's computed style read too.
        let insets = readers.any(|r| {
            let fields = plan.type_(r.ty).fields.iter();
            fields
                .map(|f| plan.str(plan.field(f).name))
                .any(|name| name.starts_with("safeArea"))
        });
        let _ = write!(body, "$viewportAhead({});", if insets { "1" } else { "" });
    }
    let _ = write!(body, "{}();", em.uses.rt("fitViewport"));
    ahead
}

/// The refusal of a viewport policy the first root, `root`, binds: the JS target writes the meta once, from the root's
/// literal values, in the page it builds and in a page a server renders, so a bound value would reach the browser from
/// one and not the other (LLP 1123 D17).
pub(super) fn bound(plan: &Plan, root: u32) -> Result<(), String> {
    let row = plan.node(NodesId(root));
    let policies = [
        (PropId::ViewportFit, "viewport-fit"),
        (PropId::InteractiveWidget, "interactive-widget"),
    ];
    (row.bindings.iter().map(|b| plan.binding(b)))
        .filter(|b| b.kind == BindingKind::Prop)
        .filter(|b| crate::style::literal(plan, plan.code(b.expr)).is_none())
        .filter_map(|b| policies.iter().find(|(p, _)| *p as u16 == b.id))
        .map(|(_, name)| Err(format!("`{name}` is bound on the first root: the JS target writes the viewport meta once, from the root's literal values, so a bound value never reaches the browser; write `{name}` as a literal")))
        .next()
        .unwrap_or(Ok(()))
}

/// The `<meta name="viewport">` content, where the root says any of it.
pub(super) fn meta(root: &Parts) -> Option<String> {
    let fit = root
        .props
        .get("viewportFit")
        .filter(|f| f.as_str() != "auto");
    let widget = root.props.get("interactiveWidget");
    (fit.is_some() || widget.is_some()).then(|| {
        let mut m = String::from("width=device-width, initial-scale=1");
        if let Some(f) = fit {
            let _ = write!(m, ", viewport-fit={f}");
        }
        if let Some(w) = widget {
            let _ = write!(m, ", interactive-widget={w}");
        }
        m
    })
}
