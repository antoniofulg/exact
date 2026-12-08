//! Which sources an app's data module answers (LLP 1027 D2): not the runner's own, nor the
//! geometry facts (LLP 1123 D6), which the runner answers through their own delivery and budget.

use crate::runner_owned_source;

/// The geometry facts, `exactGeometry`, `exactNativeChain` and `exactSafeAreaUnsettled`.
const GEOMETRY: [&str; 3] = [
    "exactGeometry",
    "exactNativeChain",
    "exactSafeAreaUnsettled",
];

/// Whether `name` is one of the runner's geometry facts (LLP 1123 D6).
pub fn is_geometry_source(name: &str) -> bool {
    GEOMETRY.contains(&name)
}

/// Whether an app's data module answers `name`, where no native module or fetch does.
pub fn data_module_source(name: &str) -> bool {
    !runner_owned_source(name) && !is_geometry_source(name)
}
