//! What an APK is composed from, as its compatibility inputs record it
//! (LLP 1030.006 D4a).

use contract::native::widgets::on_android;
use contract::snapshot::{Declaration, Entry};
use exact_runner::{Capability, Uses};
use std::{collections::BTreeMap, path::Path};

/// Whether `entry` is an Android home-screen widget (`system*` family).
pub(crate) fn is_android_widget(entry: &Entry) -> bool {
    matches!(&entry.declaration, Declaration::Widget(w) if on_android(&w.families))
}

/// Entry plans that ship on `platform` (on Android, only home-screen widgets).
pub(crate) fn entry_plans<'a>(
    platform: &str,
    entries: &'a BTreeMap<String, Entry>,
) -> impl Iterator<Item = &'a exact_plan::Plan> {
    let android = platform == "android";
    entries
        .values()
        .filter(move |e| !android || is_android_widget(e))
        .map(|e| &e.plan)
}

/// What an APK is composed from beyond the compatibility inputs' other
/// fields (LLP 1030.006 D4a): the capabilities it links, the plan's
/// (`uses.txt`, which decides what the reader links), `fold_accents` when an
/// Android home-screen widget uses it or `app.json` `link` declares it ahead
/// of use, and those every APK ships (`Uses::ANDROID_CORE`), in the roster's
/// order, so one set records one way; the Android permissions its module
/// names, bound package manifest fragments and `host.android.permissions`
/// declare (replaced by Gradle's merged manifest inventory when
/// `EXACT_ANDROID_MANIFEST_PERMISSIONS` is set); and the package extensions it
/// binds a Kotlin implementation for. A generation that needs more than this
/// is a new APK; the hatch words are `hatches`.
pub(crate) fn android_linked(
    app_dir: &Path,
    plan: &exact_plan::Plan,
    manifest: &contract::Manifest,
    entries: &BTreeMap<String, Entry>,
    ceiling: Option<&str>,
) -> Result<serde_json::Value, String> {
    let mut uses = android_uses(plan);
    let mut extra = Uses::ANDROID_CORE;
    if entry_plans("android", entries).any(|p| exact_runner::uses(p).has(Capability::FoldAccents))
        || crate::link::ahead(manifest)?.contains(&Capability::FoldAccents)
    {
        extra = extra.with(Capability::FoldAccents);
    }
    let extra = extra.beyond(exact_runner::uses(plan));
    uses.extend(extra.iter().map(Capability::name));
    uses.sort_by_key(|u| Capability::ALL.iter().position(|c| c.name() == *u));
    let (permissions, _) = contract::native::android_required_permissions(app_dir, plan, ceiling)?;
    Ok(serde_json::json!({
        "uses": uses,
        "permissions": permissions,
        "extensions": plan_extensions(plan),
    }))
}

/// What the APK links for the plan, by name, as its build reads it
/// (`contract::native::android_reach`).
pub(crate) use contract::native::android_uses;

/// The package extensions the plan's modules, views and events name, sorted.
pub(crate) fn plan_extensions(plan: &exact_plan::Plan) -> Vec<String> {
    plan.package_extensions()
        .into_keys()
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
#[path = "compat_android_tests.rs"]
mod tests;
