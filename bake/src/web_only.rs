//! Plan features only the web honours, refused by name on every other
//! target.
use exact_plan::EventKind::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Refuses by name, on a target that cannot honour them, composition
/// handlers and written ARIA positions and counts (LLP 1166.001 D3); returns
/// whether the plans bind a position or count.
pub(crate) fn check<'a>(
    app: &Path,
    platform: Option<&str>,
    target: &str,
    plans: impl IntoIterator<Item = &'a exact_plan::Plan>,
) -> Result<bool, String> {
    let comp_p = platform.map(|p| [p, "android"][usize::from(target.contains("android"))]);
    let (do_comp, do_numbers) = (
        comp_p.is_some_and(|p| !matches!(p, "web" | "linux" | "windows" | "android")),
        platform != Some("web"),
    );
    let (mut comp, mut numbers) = (BTreeSet::new(), BTreeMap::<_, BTreeSet<_>>::new());
    for p in plans {
        let hs = p.handlers.iter().filter(|_| do_comp);
        let c = hs.filter(|h| matches!(h.event, Compositionend | Compositionstart));
        comp.extend(c.map(|h| h.event.name()));
        for (why, names) in exact_runner::uses::aria_numbers(p) {
            numbers.entry(why).or_default().extend(names);
        }
    }
    let has_numbers = !numbers.is_empty();
    let join = |s: &BTreeSet<&str>| s.iter().copied().collect::<Vec<_>>().join(", ");
    let (app, mut errs) = (app.display(), Vec::new());
    if let (false, Some(p)) = (comp.is_empty(), comp_p) {
        errs.push(format!("{app}: {p} does not support {}", join(&comp)));
    }
    if do_numbers && has_numbers {
        let hosts = [
            "tvos", "watchos", "android", "ios", "macos", "darwin", "windows", "linux",
        ];
        let known = || hosts.into_iter().find(|p| target.contains(p));
        let who = (target.matches('-').count() >= 2)
            .then(known)
            .flatten()
            .or(platform.filter(|p| !p.is_empty()))
            .or_else(known)
            .map(|p| if p == "darwin" { "macos" } else { p })
            .or_else(|| (!target.is_empty()).then_some(target))
            .unwrap_or("non-web target");
        for (why, names) in &numbers {
            errs.push(format!(
                "{app}: {who} does not support {}: {why}",
                join(names)
            ));
        }
    }
    errs.is_empty()
        .then_some(has_numbers)
        .ok_or_else(|| errs.join("\n"))
}
