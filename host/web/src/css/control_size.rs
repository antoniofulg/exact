//! `-exact-control-size` (LLP 1069.011.001 D8).
use exact_kernel::control::neutral_font_rem;
use exact_kernel::ControlSize;
use exact_num::push_text;

/// Registered `<length>` property (`host/web/index.html`) used to resolve authored CSS math
/// functions (`calc()`, `min()`, `max()`, `clamp()`) before clamping to `--exact-control-floor`,
/// so any runtime `NaN` resolves to `0px` instead of poisoning `max()`.
pub const AUTHORED_FONT_SIZE: &str = "--exact-control-authored-font-size";

/// The title's size. UIKit titles a mini or small button in the
/// subheadline text style and a medium or large one in the body. Each is
/// that style's size at CSS's `medium`, in `rem`, so it follows the root as
/// a text style does. Large's title is the body × 18/16, the ratio
/// browsers give CSS's `large`, standing in for UIKit's taller box.
pub fn font_size(size: &str) -> String {
    let rem = neutral_font_rem(match size {
        "mini" => ControlSize::Mini,
        "small" => ControlSize::Small,
        "large" => ControlSize::Large,
        _ => ControlSize::Medium,
    });
    format!("{rem}rem")
}

/// What a size writes over neutral.css's 44 px touch floor: `0px` for a mini
/// or small control, which keeps no touch floor, only the floor it has under
/// a mouse, as UIKit draws one at its own height on a phone.
pub fn touch_floor(size: &str) -> Option<&'static str> {
    matches!(size, "mini" | "small").then_some("0px")
}

pub(super) fn push(out: &mut String, size: &str) {
    push_text!(out, "--exact-control-font-size:{};", font_size(size));
    if let Some(floor) = touch_floor(size) {
        push_text!(out, "--exact-touch-floor:{};", floor);
    }
}

/// Whether `node` declares `StyleId::ControlSize` in its own bindings or `@media` rules.
/// Shared by `host/web` (SSR) and `host/web-js` so static classes and server-rendered
/// elements emit identical `font-size` rules even when `-exact-control-size` is deferred
/// to `@media` or an initially inactive conditional class.
pub fn has_control_size(plan: &exact_plan::Plan, node: exact_plan::NodesId) -> bool {
    let row = plan.node(node);
    let has = |bindings: exact_plan::BindingsRange| {
        bindings.iter().map(|b| plan.binding(b)).any(|b| {
            b.kind == exact_plan::BindingKind::Style
                && b.id == exact_kernel::StyleId::ControlSize as u16
        })
    };
    has(row.bindings) || plan.media_for(node).iter().any(|m| has(m.bindings))
}

/// Clamp authored `font-size` declarations in `css` to `--exact-control-floor`
/// (16 px on coarse pointers when `-exact-control-size` is active; 0 px otherwise),
/// clamping inherited values (`inherit`/`unset`) via `1em`, resolving CSS math functions
/// through [`AUTHORED_FONT_SIZE`] so runtime `NaN` cannot poison `max()`, and preserving
/// larger authored values and other CSS-wide keywords. Idempotent.
pub fn clamp_font_size(css: &str) -> String {
    control_font_size(css, true)
}

/// Project `font-size` declarations in `css` for a `ControlSize`-bearing `select`/`input`:
/// - `written = true` (authored): clamp to `--exact-control-floor` so authored sizes beat
///   `-exact-control-size` on fine pointers while keeping the 16 px coarse-pointer floor.
/// - `written = false` (implied, e.g. grouped-list row body font): yield to
///   `--exact-control-size-used` while `-exact-control-size` is active and fall back to the
///   implied value otherwise.
///
/// Idempotent.
pub fn control_font_size(css: &str, written: bool) -> String {
    if !css.contains("font-size:") {
        return css.to_string();
    }
    let mut out = String::with_capacity(css.len() + 64);
    let bytes = css.as_bytes();
    let mut start = 0;
    let mut depth = 0u32;
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i <= bytes.len() {
        let end = i == bytes.len();
        let b = if end { b';' } else { bytes[i] };
        if !end {
            match quote {
                Some(q) => {
                    if b == b'\\' && i + 1 < bytes.len() {
                        i += 2;
                        continue;
                    }
                    if b == q {
                        quote = None;
                    }
                    i += 1;
                    continue;
                }
                None => match b {
                    b'"' | b'\'' => {
                        quote = Some(b);
                        i += 1;
                        continue;
                    }
                    b'(' => {
                        depth += 1;
                        i += 1;
                        continue;
                    }
                    b')' => {
                        depth = depth.saturating_sub(1);
                        i += 1;
                        continue;
                    }
                    b';' if depth == 0 => {}
                    _ => {
                        i += 1;
                        continue;
                    }
                },
            }
        }
        let decl = &css[start..i];
        if let Some(raw) = decl.trim_start().strip_prefix("font-size:") {
            let val = raw.trim();
            if val.is_empty()
                || val.contains("--exact-control-floor")
                || val.contains("--exact-control-size-used")
            {
                out.push_str(decl);
            } else if !written {
                out.push_str("font-size:var(--exact-control-size-used,");
                out.push_str(val);
                out.push(')');
            } else if val.eq_ignore_ascii_case("inherit") || val.eq_ignore_ascii_case("unset") {
                out.push_str("font-size:max(var(--exact-control-floor,0px),1em)");
            } else if is_math_function(val) {
                out.push_str(AUTHORED_FONT_SIZE);
                out.push(':');
                out.push_str(val);
                out.push_str(";font-size:max(var(--exact-control-floor,0px),var(");
                out.push_str(AUTHORED_FONT_SIZE);
                out.push_str("))");
            } else if !val.eq_ignore_ascii_case("initial")
                && !val.eq_ignore_ascii_case("revert")
                && !val.eq_ignore_ascii_case("revert-layer")
            {
                let val = if val == "0" { "0px" } else { val };
                out.push_str("font-size:max(var(--exact-control-floor,0px),");
                out.push_str(val);
                out.push(')');
            } else {
                out.push_str(decl);
            }
        } else {
            out.push_str(decl);
        }
        if !end {
            out.push(';');
        }
        i += 1;
        start = i;
    }
    out
}

/// Whether `val` is a CSS math function (`calc()`, `min()`, `max()`, `clamp()`).
/// Kernel-admitted `font-size` math uses only absolute, `rem`, viewport, and container
/// units (never `em`), so resolving it through [`AUTHORED_FONT_SIZE`] never cycles.
fn is_math_function(val: &str) -> bool {
    let Some(open) = val.find('(') else {
        return false;
    };
    let name = val[..open].trim();
    name.eq_ignore_ascii_case("calc")
        || name.eq_ignore_ascii_case("min")
        || name.eq_ignore_ascii_case("max")
        || name.eq_ignore_ascii_case("clamp")
}

#[cfg(test)]
mod tests {
    use super::{clamp_font_size, control_font_size};

    #[test]
    fn clamp_font_size_wraps_lengths_routes_math_and_preserves_keywords_and_idempotency() {
        let wrapped =
            clamp_font_size("color:red;font-size:12px;--exact-control-font-size:0.875rem;");
        assert_eq!(
            wrapped,
            "color:red;font-size:max(var(--exact-control-floor,0px),12px);--exact-control-font-size:0.875rem;"
        );
        assert_eq!(clamp_font_size(&wrapped), wrapped);
        assert_eq!(
            clamp_font_size("font-size:0;"),
            "font-size:max(var(--exact-control-floor,0px),0px);"
        );
        for math in [
            "calc((NaN * 1px) + 1rem)",
            "calc((infinity * 1px) - (infinity * 1rem))",
            "min(24px, infinity * (-16px + max(1rem, 16px)))",
            "min(24px, (infinity * 1rem))",
            "clamp(10px, 2vw, 20px)",
        ] {
            let clamped = clamp_font_size(&format!("font-size:{math};"));
            assert_eq!(
                clamped,
                format!(
                    "--exact-control-authored-font-size:{math};font-size:max(var(--exact-control-floor,0px),var(--exact-control-authored-font-size));"
                ),
                "{math}"
            );
            assert_eq!(clamp_font_size(&clamped), clamped, "idempotent: {math}");
        }
        assert_eq!(
            clamp_font_size("font-size:var(--x-size-caption);"),
            "font-size:max(var(--exact-control-floor,0px),var(--x-size-caption));"
        );
        assert_eq!(
            clamp_font_size("font-size:unset;"),
            "font-size:max(var(--exact-control-floor,0px),1em);"
        );
        assert_eq!(
            clamp_font_size("font-size:inherit;"),
            "font-size:max(var(--exact-control-floor,0px),1em);"
        );
        assert_eq!(clamp_font_size("font-size:initial;"), "font-size:initial;");
        assert_eq!(
            clamp_font_size("background-image:url(\"data:image/svg+xml;font-size:12px\");font-size:0.75rem;"),
            "background-image:url(\"data:image/svg+xml;font-size:12px\");font-size:max(var(--exact-control-floor,0px),0.75rem);"
        );
        let implied = control_font_size("color:red;font-size:1rem;", false);
        assert_eq!(
            implied,
            "color:red;font-size:var(--exact-control-size-used,1rem);"
        );
        assert_eq!(control_font_size(&implied, false), implied);
        assert_eq!(control_font_size(&implied, true), implied);
    }
}
