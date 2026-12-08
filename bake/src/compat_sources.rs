use super::{compatibility_id_inner, Compat};
use crate::host::ContractSources;
use crate::path_crates::host::TargetCfg;
use contract::Manifest;
use std::path::Path;

/// The compatibility id of the app at `app_dir` built for `platform`
/// (`ios`, `macos`, `linux`, `windows`, `web`) and `target` (the triple), with the
/// data crate's grants when the caller has a `DataSource` to ask (the bake
/// does; command-line callers can supply the declarations from its receipt),
/// and whether that source hands the executor work no grant names
/// ([`crate::hands_out_work!`], LLP 1047.001 D12).
pub fn compatibility_id(
    app_dir: &Path,
    platform: &str,
    target: &str,
    manifest: &Manifest,
    grants: Option<&str>,
    host_work: bool,
) -> Result<Compat, String> {
    compatibility_id_sources(app_dir, platform, target, manifest, grants, None, host_work)
}

/// Compatibility for separately owned language sources. With `rust_grants`,
/// `grants` describes JavaScript; the host admits their union and hashes each
/// child's exact grant declaration independently. Grants that do not parse
/// refuse the bake, whichever language declared them.
pub fn compatibility_id_sources(
    app_dir: &Path,
    platform: &str,
    target: &str,
    manifest: &Manifest,
    grants: Option<&str>,
    rust_grants: Option<&str>,
    host_work: bool,
) -> Result<Compat, String> {
    compatibility_id_sources_with_entries(
        app_dir,
        platform,
        target,
        manifest,
        grants,
        rust_grants,
        None,
        host_work,
    )
}

/// Reuse entry plans already compiled for source declarations and refresh checks.
/// With `None`, compatibility generation compiles the manifest's entries itself.
#[allow(clippy::too_many_arguments)]
pub fn compatibility_id_sources_with_entries(
    app_dir: &Path,
    platform: &str,
    target: &str,
    manifest: &Manifest,
    grants: Option<&str>,
    rust_grants: Option<&str>,
    entries: Option<&std::collections::BTreeMap<String, contract::snapshot::Entry>>,
    host_work: bool,
) -> Result<Compat, String> {
    compatibility_id_pinned(
        app_dir,
        platform,
        target,
        manifest,
        grants,
        rust_grants,
        entries,
        None,
        &serde_json::Value::Null,
        host_work,
    )
}

/// As [`compatibility_id_sources_with_entries`], with the TypeScript module's
/// receipt and environment. A receipt requires `module.sha256`; with a store,
/// it enters the cohort as `typescriptModule`. This helper does not admit
/// replacement module pairs: delivery checks runtime, identity, grants and
/// module policy. Android also records `hermesBytecode` in the cohort because
/// a device discovers a version mismatch only after download (LLP 1030.006 D4).
/// `host_work` is the Rust source's [`crate::hands_out_work!`]; the module's
/// is its receipt's `typescriptHostWork` (LLP 1047.001 D12).
#[allow(clippy::too_many_arguments)]
pub fn compatibility_id_pinned(
    app_dir: &Path,
    platform: &str,
    target: &str,
    manifest: &Manifest,
    grants: Option<&str>,
    rust_grants: Option<&str>,
    entries: Option<&std::collections::BTreeMap<String, contract::snapshot::Entry>>,
    module: Option<&serde_json::Value>,
    settings: &serde_json::Value,
    host_work: bool,
) -> Result<Compat, String> {
    compatibility_id_inner(
        app_dir,
        (platform, target),
        manifest,
        grants,
        rust_grants,
        host_work,
        Sources {
            entries,
            module,
            settings: Some(settings),
            ..Default::default()
        },
    )
}

/// Host-build selection passed to [`compatibility_id_with_host`] outside a
/// Cargo build script (`exact-bake compat` and `scripts/publisher.mjs`).
#[derive(Clone, Copy, Default)]
pub struct HostSpec<'a> {
    /// Host package name, manifest path, or directory (`--host`).
    pub crate_name: Option<&'a str>,
    /// Comma-separated host crate features (`--host-features`).
    pub features: Option<&'a str>,
    /// Build machine triple that compiled host units (`--build-host`).
    pub build_host: Option<&'a str>,
    /// Force the whole-lock digest and record `wholeLock: true` (`--whole-lock`).
    pub whole_lock: bool,
    /// Effective target cfg delta recorded on the cohort (`--target-cfg`).
    pub target_cfg: Option<&'a TargetCfg>,
    /// Replayed machine-local `[target.<triple>.<links>]` overrides
    /// (`--links-overrides`). `Some(&[])` disables reading this machine's
    /// local `$CARGO_HOME` and above-project configs while keeping project
    /// configs live.
    pub links_overrides: Option<&'a [(String, String)]>,
    /// This executable, when it answers as rustc for another build machine or
    /// replayed `target_cfg` (`exact-bake`'s own, under `EXACT_BAKE_RUSTC_HOST`
    /// / `EXACT_BAKE_RUSTC_CFG`). Without it, a foreign `build_host` or
    /// replayed `target_cfg` keeps the lock's digest.
    pub rustc_wrapper: Option<&'a Path>,
}

/// As [`compatibility_id_pinned`], naming the host crate (`--host`), optional
/// explicit host features (`--host-features`), build host (`--build-host`),
/// and whole-lock choice (`--whole-lock`) that scope `dataCrate` outside a
/// Cargo build script.
#[allow(clippy::too_many_arguments)]
pub fn compatibility_id_with_host(
    app_dir: &Path,
    platform: &str,
    target: &str,
    manifest: &Manifest,
    grants: Option<&str>,
    rust_grants: Option<&str>,
    entries: Option<&std::collections::BTreeMap<String, contract::snapshot::Entry>>,
    module: Option<&serde_json::Value>,
    settings: &serde_json::Value,
    host_work: bool,
    host: HostSpec<'_>,
) -> Result<Compat, String> {
    compatibility_id_inner(
        app_dir,
        (platform, target),
        manifest,
        grants,
        rust_grants,
        host_work,
        Sources {
            entries,
            module,
            settings: Some(settings),
            host,
            ..Default::default()
        },
    )
}

#[derive(Default)]
pub(crate) struct Sources<'a> {
    pub(super) entries: Option<&'a std::collections::BTreeMap<String, contract::snapshot::Entry>>,
    pub(super) module: Option<&'a serde_json::Value>,
    pub(super) settings: Option<&'a serde_json::Value>,
    pub(super) compiled: Option<Compiled<'a>>,
    pub(super) host: HostSpec<'a>,
}

pub(crate) struct Compiled<'a> {
    pub plan: &'a exact_plan::Plan,
    pub map: Option<&'a contract::SourceMap>,
    pub contract_sources: ContractSources,
}

impl<'a> Sources<'a> {
    pub(crate) fn compiled(
        plan: &'a exact_plan::Plan,
        map: Option<&'a contract::SourceMap>,
        contract_sources: ContractSources,
    ) -> Self {
        Self {
            compiled: Some(Compiled {
                plan,
                map,
                contract_sources,
            }),
            ..Self::default()
        }
    }
}
