//! The bakes of an app with a Rust data source beside app.ts (LLP 1027.002): the two share the app's identity, each
//! keeps its own grants, and Rust answers the sources it owns.

use crate::{android, build_sources, library, BakeError};
use contract::DataSource;
use exact_js::Module;
use std::path::Path;

/// Whether a Rust source's type hands out host work (LLP 1047.001 D12), for
/// the mixed bakes' `host_work`.
pub use exact_runner::hands_out_work;

/// Pair a `DataSource` expression with its Rust type path so `app.json`'s `rust.data.type` may name a re-export or
/// type alias.
pub use exact_bake::named;

/// How a Cargo bake composes the TypeScript module with the app's Rust.
pub(super) struct Composer<'a> {
    pub(super) rust_sources: Vec<String>,
    pub(super) compose: Box<dyn Fn(Module) -> Box<dyn DataSource> + 'a>,
}

/// A mixed bake's Rust half: the source as the app's crate makes it, and how the bake composes it when it does.
pub(super) struct MixedSource<'a> {
    pub(super) rust: &'a dyn DataSource,
    pub(super) composer: Option<Composer<'a>>,
}

impl MixedSource<'_> {
    /// Refuse a Rust source that names another app than the module `app` (LLP 1030.008 D2; `base`: the selected
    /// variant's). The bake asks before it composes the two: a composer is given only a pair `Mixed` takes.
    pub(super) fn check_identity(&self, app: &str, base: Option<&str>) -> Result<(), String> {
        let named = self.rust.app_id();
        if exact_runner::names_app(named, app, base) {
            return Ok(());
        }
        let (variant, ids) = match base {
            Some(base) => (format!(" (a variant of {base:?})"), "either id"),
            None => (String::new(), "the same id"),
        };
        Err(format!(
            "the Rust data's app_id is {named:?}, but app.ts's is {app:?}{variant}: the two halves of a mixed app declare one identity, so return {ids} or an empty one"
        ))
    }
}

/// Bake a mixed app under its one identity, with each source's own grants. Metadata reads
/// never invoke or activate the Rust implementation; first-frame values bake
/// through TypeScript alone. `host_work`: the Rust source's
/// `exact_bake::hands_out_work!` (LLP 1047.001 D12).
pub fn build_mixed(
    app: &Path,
    platform: &str,
    rust: &dyn DataSource,
    host_work: bool,
) -> Result<(), BakeError> {
    library::link(app, platform, false).map_err(BakeError)?;
    exact_bake::link_windows_resources();
    build_sources(app, platform, Some((rust, host_work)), None, false).map_err(BakeError)
}

/// Bake a mixed app through its own composer (LLP 1027.002 §5 step 0): the
/// bake's TypeScript module is composed with the app's Rust source by
/// `compose`, so a resource only Rust owns bakes its first-frame value
/// through Rust, with no TypeScript placeholder. `rust_sources` names what
/// Rust owns, for the TypeScript provider types and the receipt the
/// development producer seeds from. `host_work`: the Rust source's
/// `exact_bake::hands_out_work!` (LLP 1047.001 D12).
///
/// The source's type is the one app.json's `rust.data` names, when it names one (LLP 1153.003 D2): the web build
/// runs that one.
pub fn build_mixed_with<S: exact_bake::host::SourceRef>(
    app: &Path,
    platform: &str,
    rust: &S,
    host_work: bool,
    rust_sources: &[&str],
    compose: impl Fn(Module) -> Box<dyn DataSource>,
) -> Result<(), BakeError> {
    let manifest = contract::Manifest::read(app).map_err(BakeError)?;
    let (rust, passed) = rust.as_source();
    if let Some(declared) = manifest.rust_data().map_err(BakeError)? {
        if passed != declared.ty {
            return Err(BakeError(format!(
                "app.json's rust.data names the source type `{}`, and this build passes a `{passed}`: pass the source the manifest names, which the web build also runs (wrap a re-exported or aliased type with `exact_js_bake::named!({}, …)`)",
                declared.ty, declared.ty
            )));
        }
    }
    library::link(app, platform, false).map_err(BakeError)?;
    exact_bake::link_windows_resources();
    let composer = Composer {
        rust_sources: rust_sources.iter().map(|s| s.to_string()).collect(),
        compose: Box::new(compose),
    };
    build_sources(
        app,
        platform,
        Some((rust, host_work)),
        Some(composer),
        false,
    )
    .map_err(BakeError)
}

/// A generated host crate's bake for an app with app.ts beside its Rust data crate (LLP 1153.003 D2): `rust`
/// answers `rust_sources` and app.ts the rest. `compose` is given the TypeScript module, the names of the sources
/// it answers and, under a selected variant, the base app's id, as the crate composes them at run time
/// (`TYPESCRIPT_SOURCES` and `APP_BASE`, which the bake writes into `module.rs`). `host_work`: `rust`'s
/// [`hands_out_work!`]. On `android`, the Canvas host's bake, as `build_android` makes it.
pub fn build_beside<S: exact_bake::host::SourceRef>(
    app: &Path,
    platform: &str,
    rust: &S,
    host_work: bool,
    rust_sources: &[&str],
    compose: impl Fn(Module, &[&str], Option<&str>) -> Box<dyn DataSource>,
) -> Result<(), BakeError> {
    let bake = |app: &Path, platform: &str| {
        let manifest = contract::Manifest::read(app).map_err(BakeError)?;
        let owned: Vec<String> = rust_sources.iter().map(|s| s.to_string()).collect();
        // A plan that does not compile is the bake's to report, with its excerpts.
        let typescript = contract::compile_path(&app.join("app.contract"))
            .map(|plan| contract::typescript_sources(&plan, &owned))
            .unwrap_or_default();
        let typescript: Vec<&str> = typescript.iter().map(String::as_str).collect();
        build_mixed_with(app, platform, rust, host_work, rust_sources, |javascript| {
            compose(javascript, &typescript, manifest.variant_base())
        })
    };
    if platform == "android" {
        return android::build_android_with(app, |app| bake(app, "linux"));
    }
    bake(app, platform)
}

/// Compile a bundled TypeScript entry script to Hermes bytecode for mixed
/// (`app.ts` + Rust) web-bake validation (expo/exact#3608).
pub(crate) fn compile_web_script(script_path: &Path) -> Result<Vec<u8>, String> {
    if !exact_js::ENGINE_LINKED {
        return Err("mixed web bake requires the lean Hermes executor on this producer".into());
    }
    let tools = crate::Tools::default();
    tools.check_engine()?;
    let stage = crate::Scratch::new(&std::env::temp_dir())?;
    std::fs::copy(script_path, stage.0.join("app.js"))
        .map_err(|e| format!("{}: {e}", script_path.display()))?;
    crate::compile_bytecode(&stage.0, &tools.hermesc)?;
    std::fs::read(stage.0.join("app.hbc")).map_err(|e| e.to_string())
}
