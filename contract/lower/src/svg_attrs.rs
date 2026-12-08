//! SVG element attribute admission and named refusals (LLP 1055.000 D17).

use crate::{err, svg, tags, LowerError};
use contract_syntax::Attr;
use std::borrow::Cow;

const DEFS: &str =
    "defs linearGradient radialGradient stop symbol clipPath marker mask pattern filter";

/// Decide an attribute on an SVG element (`tag`) that `svg::owners` does not
/// claim: admit it, or refuse it with its named diagnostic (`lower-svg-attr`).
pub(crate) fn check(tag: &str, a: &Attr) -> Result<(), LowerError> {
    debug_assert!(svg::is_element(tag) || matches!(tag, "svg" | "text"));
    debug_assert!(svg::owners(&a.name).is_none());
    let fe = svg::FE.contains(&tag);
    // @ref LLP 1055.000 D17 — rendering elements handle `press` and `hover`.
    let ptr = matches!(
        tags::attr(&a.name),
        Some(tags::AttrTarget::Handler("press" | "hover"))
    );
    let sized =
        matches!(
            tag,
            "rect" | "svg" | "use" | "mask" | "pattern" | "foreignObject" | "filter"
        ) || (fe && !tag.starts_with("feFunc") && !tag.ends_with("Light") && tag != "feMergeNode");
    let admitted = svg::shared(&a.name)
        || (ptr && !fe && tag != "tspan" && !DEFS.split(' ').any(|d| d == tag))
        || (sized && matches!(a.name.as_str(), "width" | "height"))
        || (matches!(tag, "use" | "linearGradient" | "radialGradient" | "pattern")
            && a.name == "href")
        || (tag == "svg" && matches!(a.name.as_str(), "overflow" | "overflow-x" | "overflow-y"))
        || (fe && (svg::is_length_prop(&a.name) || a.name == "type"));
    if admitted {
        return Ok(());
    }
    let why: Cow<'static, str> = match a.name.as_str() {
        _ if ptr && tag == "tspan" => format!(
            "a `tspan` is a text run inside `text` and handles no events of its own (LLP 1055.000 D17). Put `{}` on its parent `text` or the `svg`",
            a.name
        )
        .into(),
        _ if ptr => "a definition handles no events: it renders only where it is referenced (LLP 1055.000 D17)".into(),
        "focus" | "blur" | "tabindex" => "a shape takes no focus yet. That stage (a per-shape accessibility element, a visible ring, the keyboard's press) is owed to LLP 1055.000 D17. Today, give a box beside the drawing, such as a legend row, the same action".into(),
        n if n == "role" || n.starts_with("aria-") => "a shape is not an accessibility element yet (owed to LLP 1055.000 D17). Today, name the drawing on its `svg` and give each part a row outside it".into(),
        _ if matches!(tags::attr_valued(&a.name, &a.value), Some(tags::AttrTarget::Handler(_))) => {
            handler_refusal(&a.name)
        }
        n if contract_syntax::state::state_of(n).is_some() => "a state block on an SVG element is a later stage (LLP 1055.000 D17). Today, `hover=` sets a state that `fill` or `opacity` reads".into(),
        _ => "it does not apply to an SVG element".into(),
    };
    err(
        "lower-svg-attr",
        format!("`{}` on `{tag}`: {why}", a.name),
        a.span,
    )
}

/// Refusal for a handler other than `press`, `hover`, `focus`, `blur`: suggest
/// the outer `svg` only when `svg` accepts that handler.
fn handler_refusal(event: &str) -> Cow<'static, str> {
    const LATER: &str = "an SVG element takes `press` and `hover`; its other handlers are a later stage (LLP 1055.000 D17)";
    match event {
        "pointerdown" | "pointerup" | "pointercancel" | "pointermove" | "dblclick"
        | "contextmenu" | "wheel" | "focusin" | "focusout" | "key" | "keycapture" | "keyup"
        | "copy" | "cut" | "paste" | "drop" | "dragenter" | "dragover" | "dragleave" | "pan"
        | "panrelease" | "pinch" | "pinchrelease" | "heightrelease" | "intersect" | "resize"
        | "beforeunload" | "scroll" | "scrollend" | "scrolldragstart" | "scrolldragend"
        | "midimessage" => format!("{LATER}. Today, put `{event}` on the `svg`").into(),
        "swipe" => {
            format!("{LATER}. Today, put `swipe` with `swipe-flick` or `swipe-follow` on the `svg`")
                .into()
        }
        "transformgeometry" | "transformrelease" => LATER.into(),
        "beforeinput" | "compositionstart" | "compositionend" => {
            "it requires a plain text `input` or `textarea`".into()
        }
        "selectionchange" => "it belongs to `text`, a plain text `input` or `textarea`".into(),
        "input" | "change" => "it belongs to `input`, `textarea` or `select`".into(),
        "select" => "it belongs to `input` or `textarea`".into(),
        "submit" => "it belongs to `input`".into(),
        _ => "it does not apply to an SVG element".into(),
    }
}
