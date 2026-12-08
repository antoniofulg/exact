//! A bound `appearance` says `none` as element.rs marks a written one
//! (`data-exact-said~="appearance"`, LLP 1075.003 §9.10): the bar's rules
//! (neutral.css, index.html) and navigation.js, which projects after every
//! commit, read it, so a header bound to `none` is no bar while it is.

use super::Em;
use exact_kernel::PropId;
use exact_plan::{BindingKind::Prop, BindingsRow, Plan};
use exact_runner::bridge::BridgeError;
use std::fmt::Write as _;

pub(crate) fn deferred_prop_refusal(error: &BridgeError) -> bool {
    crate::svg_lengths::refused(error)
        || matches!(error, BridgeError::PropKind { prop, .. } if prop.aria_number().is_some())
}

/// The ARIA positions and counts a plan binds anywhere, by name.
pub(super) fn plan_aria_numbers(plan: &Plan) -> Vec<(PropId, Option<String>)> {
    let bound = plan.bindings.iter().filter(|b| b.kind == Prop);
    let props: std::collections::BTreeSet<_> = bound
        .filter_map(|b| PropId::from_wire(b.id))
        .filter(|p| p.aria_number().is_some())
        .collect();
    props
        .into_iter()
        .map(|p| (p, p.aria_number().map(|(name, _)| name.into())))
        .collect()
}

impl Em<'_> {
    /// The node's said words (`said`, the element's static ones) with
    /// `appearance` while binding `f` reads `none`.
    pub(super) fn said_appearance(&mut self, e: &str, f: &str, said: Option<&String>) {
        let words: Vec<&str> = said
            .map(|s| {
                s.split(' ')
                    .filter(|w| !w.is_empty() && *w != "appearance")
                    .collect()
            })
            .unwrap_or_default();
        let words = serde_json::to_string(&words).unwrap();
        let p = self.uses.rt("P");
        let _ = write!(
            self.out,
            "{p}({e},\"data-exact-said\",()=>{{const v=({f})(),w={words};if(/^\\s*none\\s*$/i.test(v??\"\"))w.push(\"appearance\");return w.length?w.join(\" \"):null}});"
        );
    }

    pub(super) fn set_number_guard(&mut self, b: &BindingsRow, f: String) -> String {
        let prop = (b.kind == Prop).then_some(b.id).and_then(PropId::from_wire);
        let Some((name, min)) = prop.and_then(PropId::aria_number) else {
            return f;
        };
        let (say, max) = (self.uses.rt("say"), i32::MAX);
        let m = self.uses.share('m', format!(r#"(v)=>Number.isInteger(v)&&v>={min}&&v<={max}?v:({say}(`invalid {name} value ${{JSON.stringify(v)}}; unset`),null)"#));
        format!("()=>{m}(({f})())")
    }
}
