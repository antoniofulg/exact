//! The bake of a host crate over a linked Rust data source (LLP 1153.003 D2): what a generated host crate's build
//! script calls in one line, for an app (`scripts/app-shells.mjs`) and a game (`game/app`, `exact-game-app`) alike.
//! It compiles the app's Contract, bakes the first frame through the source, and writes the plan, the compatibility
//! id and the entry (`entry.rs`) the crate includes.
use contract::DataSource;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
};

/// What differs between the two generators' host crates.
pub struct Shape {
    /// Whether the entry takes the manifest's Rust replacement mode (an app). A game's generated hosts require it off.
    pub replacement: bool,
    /// Whether the desktop hosts compose the app's packages and Rust hatches from `packages.rs` and `hatches.rs`,
    /// as a TypeScript app's generated crates do (the crate's `main` is its own), and Android's links the update
    /// store. Otherwise the desktop entry carries `main`, with the packages and no hatches, as a game's does.
    pub composed: bool,
}

impl Shape {
    /// An app's host crate (LLP 1153.003 D2).
    pub const APP: Shape = Shape {
        replacement: true,
        composed: true,
    };
}

/// Take the generated Rust for an APK whose bake runs before Cargo.
/// `files` names extra Rust sources the app's entry includes.
pub fn take_android_linked(files: &[&str]) -> Result<bool, String> {
    let mut sources = vec![
        "baked.rs",
        "hatches.rs",
        "launch.rs",
        "transfers.rs",
        "widgets.rs",
    ];
    sources.extend_from_slice(files);
    crate::take_linked(&sources)
}

/// The entry and its pieces, before `entry.rs` is written: what a game's shared Apple shell compares.
pub struct Entry<'a> {
    /// The platform baked: `apple` resolved to `macos` or `ios`.
    pub platform: &'a str,
    /// The constructor the entry names.
    pub constructor: &'a str,
    /// The compatibility inputs.
    pub inputs: &'a serde_json::Value,
}

impl Entry<'_> {
    /// Whether `inputs["linked"]` matches `exact-game-apple`'s full capability set
    /// (`Uses::ALL`, allowing macOS to omit `Uses::MAC_CORE`).
    pub fn links_all_apple(&self) -> bool {
        let linked = contract::linked_uses(self.inputs);
        linked == exact_runner::Uses::ALL
            || (self.platform == "macos"
                && linked == exact_runner::Uses::ALL.beyond(exact_runner::Uses::MAC_CORE))
    }
}

#[derive(Default)]
pub(crate) struct ContractSources {
    pub app: BTreeSet<PathBuf>,
    pub app_names: BTreeMap<PathBuf, String>,
    pub watch: BTreeSet<PathBuf>,
    pub watch_names: BTreeMap<PathBuf, String>,
}

fn portable_rel(rel: &Path) -> String {
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn app_roots(app: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let entry_dir = app
        .join("app.contract")
        .canonicalize()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    for candidate in [entry_dir, app.canonicalize().ok(), Some(app.to_path_buf())]
        .into_iter()
        .flatten()
    {
        if !roots.contains(&candidate) {
            roots.push(candidate);
        }
    }
    roots
}

fn rel_has_node_modules(rel: &Path) -> bool {
    let mut has_node_modules = false;
    for component in rel.components() {
        match component {
            std::path::Component::Normal(seg) => {
                if seg == "node_modules" {
                    has_node_modules = true;
                }
            }
            _ => return false,
        }
    }
    has_node_modules
}

fn node_modules_rel(roots: &[PathBuf], path: &Path) -> Option<String> {
    roots
        .iter()
        .filter_map(|base| {
            let rel = path.strip_prefix(base).ok()?;
            rel_has_node_modules(rel).then(|| portable_rel(rel))
        })
        .min_by_key(|rel| rel.len())
}

fn node_modules_pkg_name(dir: &Path) -> Option<String> {
    let name = dir.file_name()?.to_str()?;
    let parent = dir.parent()?;
    if parent.file_name().is_some_and(|n| n == "node_modules") {
        return Some(name.to_owned());
    }
    let scope = parent.file_name()?.to_str()?;
    if scope.starts_with('@')
        && parent
            .parent()
            .and_then(|gp| gp.file_name())
            .is_some_and(|n| n == "node_modules")
    {
        return Some(format!("{scope}/{name}"));
    }
    None
}

fn record_shorter<K: Ord>(map: &mut BTreeMap<K, String>, key: K, candidate: String) -> bool {
    match map.get(&key) {
        Some(existing)
            if existing.len() < candidate.len()
                || (existing.len() == candidate.len() && existing <= &candidate) =>
        {
            false
        }
        _ => {
            map.insert(key, candidate);
            true
        }
    }
}

struct LogicalPackageDirs {
    by_name: BTreeMap<(PathBuf, String), String>,
    by_root: BTreeMap<PathBuf, String>,
}

/// Map each canonical package root (and `(root, name)` pair for aliased links) to its app-relative
/// `.../node_modules/...` installation path, carrying a parent package's logical installation path
/// through nested resolution.
fn logical_package_dirs(
    roots: &[PathBuf],
    sources: &[contract::Source],
    consulted: &[PathBuf],
) -> LogicalPackageDirs {
    struct Entry {
        pkg_dir: PathBuf,
        pkg_name: String,
        canonical_root: PathBuf,
    }
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    let mut known_roots = BTreeSet::new();
    for source in sources {
        if let contract::Origin::Package { root, .. } = &source.origin {
            known_roots.insert(root.clone());
        }
    }
    let mut prev_symlink_manifest: Option<PathBuf> = None;
    for candidate in consulted {
        if candidate.file_name().is_none_or(|f| f != "package.json") {
            prev_symlink_manifest = None;
            continue;
        }
        // `resolve::package` pushes `found/package.json` followed immediately by its canonicalized
        // target; skip the canonical target echo so a builder path cannot outcompete the symlink.
        if prev_symlink_manifest.take().as_deref() == Some(candidate.as_path()) {
            continue;
        }
        let Some(pkg_dir) = candidate.parent() else {
            continue;
        };
        let Some(pkg_name) = node_modules_pkg_name(pkg_dir) else {
            continue;
        };
        let Ok(canonical_manifest) = candidate.canonicalize() else {
            continue;
        };
        if canonical_manifest != *candidate {
            prev_symlink_manifest = Some(canonical_manifest.clone());
        }
        let Some(canonical_root) = canonical_manifest.parent().map(Path::to_path_buf) else {
            continue;
        };
        if !seen.insert((pkg_dir.to_path_buf(), canonical_root.clone())) {
            continue;
        }
        known_roots.insert(canonical_root.clone());
        entries.push(Entry {
            pkg_dir: pkg_dir.to_path_buf(),
            pkg_name,
            canonical_root,
        });
    }

    let parent_links: Vec<Option<(PathBuf, String)>> = entries
        .iter()
        .map(|entry| {
            known_roots
                .iter()
                .filter_map(|parent_root| {
                    if entry.pkg_dir == *parent_root {
                        return None;
                    }
                    let rel = entry.pkg_dir.strip_prefix(parent_root).ok()?;
                    rel_has_node_modules(rel).then(|| (parent_root.clone(), portable_rel(rel)))
                })
                .max_by_key(|(parent_root, _)| parent_root.as_os_str().len())
        })
        .collect();

    let mut dirs = LogicalPackageDirs {
        by_name: BTreeMap::new(),
        by_root: BTreeMap::new(),
    };
    let record = |dirs: &mut LogicalPackageDirs, entry: &Entry, logical: String| -> bool {
        let a = record_shorter(
            &mut dirs.by_name,
            (entry.canonical_root.clone(), entry.pkg_name.clone()),
            logical.clone(),
        );
        let b = record_shorter(&mut dirs.by_root, entry.canonical_root.clone(), logical);
        a || b
    };
    // Packages installed directly under an app root (not nested inside another package).
    for (entry, parent) in entries.iter().zip(&parent_links) {
        if parent.is_none() {
            if let Some(logical) = node_modules_rel(roots, &entry.pkg_dir) {
                record(&mut dirs, entry, logical);
            }
        }
    }
    let propagate = |dirs: &mut LogicalPackageDirs| {
        for _ in 0..=entries.len() {
            let mut changed = false;
            for (entry, parent) in entries.iter().zip(&parent_links) {
                if let Some((parent_root, rel)) = parent {
                    if let Some(parent_logical) = dirs.by_root.get(parent_root).cloned() {
                        let logical = format!("{parent_logical}/{rel}");
                        if record(dirs, entry, logical) {
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
    };
    propagate(&mut dirs);

    // Top-level packages hoisted outside app roots (e.g. monorepo node_modules) still propagate
    // their logical name to nested dependencies instead of exposing builder directories.
    let mut seeded = false;
    for (entry, parent) in entries.iter().zip(&parent_links) {
        if parent.is_none()
            && !dirs
                .by_name
                .contains_key(&(entry.canonical_root.clone(), entry.pkg_name.clone()))
        {
            record(&mut dirs, entry, format!("node_modules/{}", entry.pkg_name));
            seeded = true;
        }
    }
    if seeded {
        propagate(&mut dirs);
    }

    dirs
}

/// App-relative `.../node_modules/...` path for a package-origin Contract source so installed,
/// subdirectory-installed, and symlinked packages stay distinct from in-app files and each other.
fn package_source_name(
    roots: &[PathBuf],
    pkg_dirs: &LogicalPackageDirs,
    path: &Path,
    name: &str,
    root: &Path,
) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let rel_str = portable_rel(rel);
    if let Some(logical_dir) = pkg_dirs
        .by_name
        .get(&(root.to_path_buf(), name.to_owned()))
        .or_else(|| pkg_dirs.by_root.get(root))
    {
        return Some(format!("{logical_dir}/{rel_str}"));
    }
    if let Some(in_app) = node_modules_rel(roots, path) {
        return Some(in_app);
    }
    Some(format!("node_modules/{name}/{rel_str}"))
}

/// Watch the app's Contract entries for Cargo and keep each entry's source paths.
pub(crate) fn watch_app<T>(
    app: &Path,
    manifest: &contract::Manifest,
    main: Option<&Path>,
    parallel: bool,
    compile_main: impl FnOnce(contract::NativeWatch<'_>) -> T,
) -> Result<(ContractSources, Option<T>), String> {
    let roots = app_roots(app);
    let watch = manifest.watch()?.map(|entry| app.join(entry.source));
    let mut sources = ContractSources::default();
    // Widgets and live activities select components from app.contract.
    let entries = [
        (
            main,
            &mut sources.app,
            &mut sources.app_names,
            Some(compile_main),
        ),
        (
            watch.as_deref(),
            &mut sources.watch,
            &mut sources.watch_names,
            None,
        ),
    ];
    let mut compiled_main = None;
    for (path, sources, names, compile) in entries {
        let Some(path) = path else { continue };
        let (graph, compiled) =
            contract::watch_native_build(path, parallel && compile.is_some(), |watch| {
                compile.map(|compile| compile(watch))
            });
        let pkg_dirs = logical_package_dirs(&roots, &graph.sources, &graph.consulted);
        for source in graph.sources {
            if !source.path.is_absolute()
                || !source.path.extension().is_some_and(|e| e == "contract")
            {
                continue;
            }
            if let contract::Origin::Package { name, root, .. } = &source.origin {
                if let Some(logical) =
                    package_source_name(&roots, &pkg_dirs, &source.path, name, root)
                {
                    names.entry(source.path.clone()).or_insert(logical);
                }
            }
            sources.insert(source.path);
        }
        if let Some(compiled) = compiled {
            debug_assert!(compiled_main.is_none());
            compiled_main = Some(compiled);
        }
    }
    Ok((sources, compiled_main))
}

/// Bake the app at `app_dir` (relative to the crate) for `platform` (`web`, `apple`, `linux`, `android`, `windows`)
/// through `data`, the source the entry constructs as `constructor` (a Rust expression of type `data_type`).
/// `replace` may return an entry that takes the generated one's place (a game's shared Apple shell). `host_work`:
/// whether `data`'s type hands out host work ([`crate::hands_out_work!`], LLP 1047.001 D12). Panics with the
/// bake's error, as a build script reports it.
#[allow(clippy::too_many_arguments)]
pub fn bake<D: DataSource>(
    platform: &str,
    app_dir: &str,
    shape: &Shape,
    data: D,
    host_work: bool,
    data_type: &str,
    constructor: &str,
    replace: impl FnOnce(&Entry) -> Option<String>,
) {
    if platform == "windows" {
        crate::link_windows_resources();
    }
    let platform = if platform == "apple" {
        if matches!(
            env::var("CARGO_CFG_TARGET_OS").as_deref(),
            Ok("ios" | "tvos" | "watchos")
        ) {
            "ios"
        } else {
            "macos"
        }
    } else {
        platform
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // The Android shell is a cdylib only on Android (`exact_painted::canvas_jni!`); off it the library is empty.
    if platform == "android" && env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("android") {
        fs::write(out.join("entry.rs"), "").unwrap();
        return;
    }
    if platform == "android"
        && take_android_linked(&["entry.rs"]).unwrap_or_else(|e| panic!("Android bake: {e}"))
    {
        return;
    }
    let app = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join(app_dir);
    println!("cargo:rerun-if-env-changed=EXACT_ASSET_ROOTS");
    // The manifest is a game's resolved `.shells/app.json` where it has one (`Manifest::read`).
    for path in [
        "app.json",
        ".shells/app.json",
        "assets",
        "deck",
        "gpu/shaders",
    ]
    .iter()
    .map(|path| app.join(path))
    {
        // A nonexistent watch path makes Cargo rebuild every invocation.
        if path.exists() {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    let source = app.join("app.contract");
    let manifest = contract::Manifest::read(&app).unwrap_or_else(|e| panic!("app.json: {e}"));
    let parallel = cfg!(windows)
        && platform == "windows"
        && env::var_os("CARGO").is_some()
        && env::var("NUM_JOBS").as_deref() != Ok("1");
    let (sources, compiled) = watch_app(&app, &manifest, Some(&source), parallel, |watch| {
        let development = matches!(
            env::var("EXACT_UPDATE_TRUST").as_deref(),
            Ok("development") | Err(env::VarError::NotPresent)
        );
        // Use the map's canonical filename only if it still names the same entry
        // in the same app. A symlinked entry can point into another app.
        let canonical = if development {
            source.canonicalize().ok().filter(|path| {
                path.file_name() == source.file_name()
                    && app.canonicalize().ok().as_deref() == path.parent()
            })
        } else {
            None
        };
        let path = canonical.as_deref().unwrap_or(&source);
        let mapped = canonical.is_some();
        let bake_target = contract::bake_target(
            platform,
            env::var("CARGO_CFG_TARGET_OS").ok().as_deref(),
            env::var("TARGET").ok().as_deref(),
        );
        let project_swift = matches!(platform, "ios" | "macos") && {
            println!("cargo:rerun-if-env-changed=EXACT_FORMA_SWIFT");
            env::var("EXACT_FORMA_SWIFT").as_deref() == Ok("1")
        };
        if project_swift {
            contract::forma_gen::compile_path_swift_for_target(path, Some(bake_target), mapped)
        } else {
            let (compiled, warned) = watch.compile_for_target(path, Some(bake_target), mapped);
            (compiled.map(|(plan, map)| (plan, map, None)), warned)
        }
    })
    .unwrap_or_else(|e| panic!("app.json: {e}"));
    let (compiled, warned) = compiled.expect("the main entry was supplied");
    // A build prints the compiler's warnings, not only `contract build` (LLP 1116.004 D7).
    for warning in &warned {
        println!("cargo:warning={}", warning.to_string().replace('\n', " "));
    }
    let (plan, map, swift) =
        compiled.unwrap_or_else(|errors| panic!("app.contract: {}", errors[0]));
    crate::compat::check_listed_input(platform, [("app.contract", &plan)])
        .unwrap_or_else(|e| panic!("{e}"));
    // Compatibility reads the source declarations before the bake adds boot answers.
    let mut boot_plan = plan.clone();
    if boot_plan.app_id.is_empty() {
        boot_plan.app_id = manifest.id.clone();
    }
    let grants = data.grants().to_string();
    let baked = contract::bake(boot_plan, data).unwrap_or_else(|e| panic!("bake: {e}"));
    let bytes = baked.encode();
    if let Some(names) = swift {
        let file = out.join("forma.swift");
        if fs::read(&file).ok().as_deref() != Some(names.as_bytes()) {
            fs::write(file, &names).unwrap();
        }
        // Cargo preserves stdout for the selected run even when OUT_DIR has
        // files from earlier runs. Bind the projection to both exact byte sets.
        println!(
            "cargo:metadata=exact-forma-swift={}:{}",
            contract::plan_digest(&bytes),
            contract::plan_digest(names.as_bytes())
        );
    }
    fs::write(out.join("app.plan"), bytes).unwrap();
    let target = env::var("TARGET").unwrap();
    // Android's Canvas host is the Linux host's presenter under Android's own Canvas, so its
    // cohort is Linux's for this target (as apps/caltrain/android/build.rs computes it).
    let cohort = if platform == "android" {
        "linux"
    } else {
        platform
    };
    let compat = crate::compat::compatibility_id_inner(
        &app,
        (cohort, &target),
        &manifest,
        Some(&grants),
        None,
        host_work,
        crate::compat::Sources::compiled(&plan, map.as_ref(), sources),
    )
    .unwrap_or_else(|e| panic!("compatibility id: {e}"));
    drop((plan, map));
    let mode = compat.inputs["rustMode"].as_str().unwrap_or("off");
    assert!(
        shape.replacement || mode == "off",
        "generated game hosts require app.json rust: false"
    );
    fs::write(out.join("compat.json"), compat.to_json()).unwrap();
    // What the APK's build reads beside the plan: its capabilities and derived permissions, and the hatches' install
    // (`hatches.rs`), as a TypeScript app's Android crate writes it.
    if platform == "android" {
        contract::native::android_entry(&app, &manifest, &baked, &out)
            .unwrap_or_else(|e| panic!("android: {e}"));
    }
    let entry = Entry {
        platform,
        constructor,
        inputs: &compat.inputs,
    };
    if let Some(replaced) = replace(&entry) {
        fs::write(out.join("entry.rs"), replaced).unwrap();
        return;
    }
    let mode = match platform {
        // The web links no Rust executor without a module to swap in (LLP 1047 D3).
        "web" => contract::web_rust_mode(&compat.inputs),
        _ => mode,
    };
    let split = contract::native::android_payload() && compat.embedded["trust"] == "production";
    let source = runtime_entry_named(
        data_type,
        constructor,
        mode,
        &compat.inputs,
        split.then_some(ANDROID_MANIFEST_APP),
    )
    .unwrap();
    let linked = if platform == "web" {
        contract::web_linked(&baked, &compat.inputs)
    } else {
        String::new()
    };
    let host = host(
        platform, shape, &app, &baked, &target, &compat, &manifest, &out,
    );
    let embedded = if platform == "android" {
        ""
    } else {
        r#"const PLAN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.plan"));
const COMPAT: &str = include_str!(concat!(env!("OUT_DIR"), "/compat.json"));"#
    };
    let entry_path = out.join("entry.rs");
    let entry = format!("\n{embedded}\n{source}\n{linked}\n{host}\n");
    if fs::read(&entry_path).ok().as_deref() != Some(entry.as_bytes()) {
        fs::write(entry_path, entry).unwrap();
    }
}

/// A `DataSource` value paired with the Rust type path that resolved to it (constructed by [`crate::named!`]), so
/// `app.json`'s `rust.data.type` may name a `pub use` re-export or type alias rather than only the defining path.
pub struct Named<D> {
    path: &'static str,
    data: D,
}

impl<D> Named<D> {
    /// Pair `data` with its compile-time checked type path. Construct through [`crate::named!`].
    #[doc(hidden)]
    pub fn new(path: &'static str, data: D) -> Self {
        Self { path, data }
    }
}

impl<D: exact_runner::host_work::HostWork> exact_runner::host_work::HostWork for Named<D> {
    const LOCAL: bool = D::LOCAL;
}

/// A `DataSource` passed to [`app`]: either a bare source (checked against `std::any::type_name`) or a [`Named`]
/// source from [`crate::named!`] (checked against the compile-time verified authored path).
pub trait SourceSpec {
    /// The underlying `DataSource` type.
    type Data: DataSource;
    /// Unwrap the source and its type path.
    fn into_source(self) -> (Self::Data, &'static str);
}

impl<D: DataSource> SourceSpec for D {
    type Data = D;
    fn into_source(self) -> (D, &'static str) {
        (self, std::any::type_name::<D>())
    }
}

impl<D: DataSource> SourceSpec for Named<D> {
    type Data = D;
    fn into_source(self) -> (D, &'static str) {
        (self.data, self.path)
    }
}

/// Borrowed form of [`SourceSpec`], for mixed bakes (`exact_js_bake::build_mixed_with`, `build_beside`).
pub trait SourceRef {
    /// Borrow the underlying `DataSource` and its type path.
    fn as_source(&self) -> (&dyn DataSource, &'static str);
}

impl<D: DataSource> SourceRef for D {
    fn as_source(&self) -> (&dyn DataSource, &'static str) {
        (self, std::any::type_name::<D>())
    }
}

impl<D: DataSource> SourceRef for Named<D> {
    fn as_source(&self) -> (&dyn DataSource, &'static str) {
        (&self.data, self.path)
    }
}

/// A generated host crate's bake (LLP 1153.003 D2), its build script's one line: the app one level up from
/// `.exact/shells/<kind>` at `app_dir`, baked for `platform` through `data`, the source app.json's `rust.data` names,
/// which the entry holds in host storage, and whether its type hands out host work ([`crate::hands_out_work!`]).
pub fn app<S: SourceSpec>(platform: &str, app_dir: &str, data: S, host_work: bool) {
    let app = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join(app_dir);
    let declared = contract::Manifest::read(&app)
        .and_then(|manifest| manifest.rust_data())
        .unwrap_or_else(|e| panic!("app.json: {e}"))
        .unwrap_or_else(|| panic!("app.json names no rust.data"));
    let (data, passed) = data.into_source();
    assert_eq!(
        passed, declared.ty,
        "the source is the one app.json's rust.data names (wrap a re-exported or aliased type with `exact_bake::named!({}, …)`)",
        declared.ty
    );
    let data_type = format!("exact_data_host::Storage<{}>", declared.ty);
    let constructor = format!("exact_data_host::Storage::new({})", declared.source);
    bake(
        platform,
        app_dir,
        &Shape::APP,
        data,
        host_work,
        &data_type,
        &constructor,
        |_| None,
    );
}

/// The entry's host: its exports over `AppData`, and the desktop hosts' `main` with the packages they compose.
#[allow(clippy::too_many_arguments)]
fn host(
    platform: &str,
    shape: &Shape,
    app: &Path,
    baked: &exact_plan::Plan,
    target: &str,
    compat: &crate::Compat,
    manifest: &contract::Manifest,
    out: &Path,
) -> String {
    let composed = if shape.composed {
        // The packages' Linux or Windows implementations (`exact_packages()`) and the app's Rust hatches
        // (`exact_hatches()`, from modules/<platform>), as a TypeScript app's crates compose them.
        contract::native::write_desktop_packages(platform, app, &baked.encode(), target, out)
            .and_then(|()| contract::native::write_desktop_hatches(platform, app, target, out))
            .unwrap_or_else(|e| panic!("packages: {e}"));
        "exact_painted::Composed { packages: exact_packages(), hatches: exact_hatches() }"
    } else {
        "exact_painted::Composed { packages: exact_packages(), ..Default::default() }"
    };
    let packages = if !matches!(platform, "linux" | "windows") {
        String::new()
    } else if shape.composed {
        r#"include!(concat!(env!("OUT_DIR"), "/packages.rs"));
include!(concat!(env!("OUT_DIR"), "/hatches.rs"));"#
            .to_string()
    } else {
        // The packages' Linux or Windows implementations (LLP 1133.022 D10 item 5).
        contract::native::plan_packages(app, baked, target)
            .unwrap_or_else(|e| panic!("packages: {e}"))
    };
    let main = match platform {
        "linux" => compat.linux_main(composed),
        "windows" => format!(
            "{}fn main() {{ std::process::exit(exact_windows::run_baked::<AppData, ADMIT_AGENT>({:?}, window(), PLAN, COMPAT, {composed}, SERVICES)); }}",
            compat
                .windows_shell(baked, manifest)
                .unwrap_or_else(|e| panic!("app.json: {e}")),
            manifest.name,
        ),
        "web" => "exact_web::host!(AppData, PLAN, COMPAT, app_data);".into(),
        "macos" | "ios" => {
            let host = if compat.inputs["store"]["L"] == "0" {
                "exact_apple"
            } else {
                "exact_apple_update"
            };
            // What the archive links, as its compatibility inputs name it (LLP 1047.001 D2).
            format!(
                "{}{host}::host!(AppData, PLAN, COMPAT; linked = EXACT_LINKED);",
                crate::apple_link(compat, host)
            )
        }
        "android" => android_host(shape.composed && compat.inputs["store"]["L"] != "0"),
        _ => panic!("unsupported host platform: {platform}"),
    };
    format!("{packages}\n{main}")
}

/// The Canvas host's exports over `AppData`, with the hatches `android_entry` wrote, an app's and a game's alike (LLP
/// 1115.001.000 D4, D5); `updates`, the update store's opener, which an app's crate links at deploy.store.android "A"
/// (LLP 1030.006 D3).
fn android_host(updates: bool) -> String {
    let updates = if updates {
        ", updates = exact_painted_update::open"
    } else {
        ""
    };
    format!("include!(concat!(env!(\"OUT_DIR\"), \"/hatches.rs\"));\nexact_painted::canvas_jni!(crate::AppData, hatches = crate::exact_hatches(){updates});")
}

/// The Apple host's exports over `AppData`, with the plan and compat.json named by the Rust expressions `plan` and
/// `compat`, linking every capability into the host without an update store.
pub fn apple_host(plan: &str, compat: &str) -> String {
    format!("exact_apple::host!(AppData, {plan}, {compat}, None, std::ptr::null(), app_data);")
}

/// The entry over `data_type`, constructed as `constructor`; a source of `()` is the empty one, named by the app's id.
pub fn runtime_entry(
    data_type: &str,
    constructor: &str,
    mode: &str,
    inputs: &serde_json::Value,
) -> Result<String, String> {
    runtime_entry_named(data_type, constructor, mode, inputs, None)
}

/// The Rust expression that names a data source from the separate Android image.
pub const ANDROID_MANIFEST_APP: &str =
    r#"::exact_painted::android::baked_app(::exact_painted::android_baked!("exact_compat_json"))"#;

fn runtime_entry_named(
    data_type: &str,
    constructor: &str,
    mode: &str,
    inputs: &serde_json::Value,
    app: Option<&str>,
) -> Result<String, String> {
    let manifest = inputs["app"].as_str().map(|app| format!("{app:?}"));
    let app = app.or(manifest.as_deref());
    if data_type != "()" {
        return contract::rust_entry_naming(data_type, constructor, mode, inputs, app);
    }
    // Native storage asks the source's identity before the runner binds the plan.
    empty_entry(
        constructor,
        inputs,
        app.ok_or("game runtime needs an app id")?,
    )
}

/// The entry over an empty data source, which names the app by `app`, a Rust expression of type `&str`.
pub fn empty_entry(
    constructor: &str,
    inputs: &serde_json::Value,
    app: &str,
) -> Result<String, String> {
    // An empty source has nothing to place: the shared Apple game shell's entry is the same for every placement.
    let entry =
        contract::rust_entry_composed("ExactEmptyData", constructor, "off", inputs, Some(app))?;
    Ok(format!(
        r#"#[derive(Default)]
struct ExactEmptyData;
impl exact_runner::DataSource for ExactEmptyData {{
    fn app_id(&self) -> &str {{ {app} }}
    fn query(&mut self, source: &str, args: &[exact_runner::Value])
        -> Result<exact_runner::Value, exact_runner::DataError>
    {{
        exact_runner::DataSource::query(&mut (), source, args)
    }}
}}
{entry}"#
    ))
}

#[cfg(test)]
mod tests {
    /// A game's Android entry connects the hatches as an app's does (expo/exact#1468).
    #[test]
    fn the_canvas_host_is_handed_the_hatches_with_or_without_an_update_store() {
        for updates in [false, true] {
            let entry = super::android_host(updates);
            assert!(entry.starts_with("include!(concat!(env!(\"OUT_DIR\"), \"/hatches.rs\"));"));
            assert!(
                entry.contains("hatches = crate::exact_hatches()"),
                "{entry}"
            );
            assert_eq!(
                entry.contains("exact_painted_update::open"),
                updates,
                "{entry}"
            );
        }
    }

    #[test]
    fn split_android_sources_take_their_name_from_the_signed_receipt() {
        for source in ["()", "Data"] {
            let entry = |app| {
                let inputs = serde_json::json!({"app": app, "linked": []});
                super::runtime_entry_named(
                    source,
                    "Default::default()",
                    "off",
                    &inputs,
                    Some(super::ANDROID_MANIFEST_APP),
                )
                .unwrap()
            };
            let first = entry("com.example.one");
            assert_eq!(first, entry("com.example.two"));
            assert!(first.contains(&format!(".named({})", super::ANDROID_MANIFEST_APP)));
            if source == "()" {
                assert!(first.contains(&format!(
                    "fn app_id(&self) -> &str {{ {} }}",
                    super::ANDROID_MANIFEST_APP
                )));
            }
        }
    }

    #[test]
    fn named_source_carries_the_authored_path_for_both_owned_and_borrowed_traits() {
        use super::{Named, SourceRef, SourceSpec};

        #[derive(Default)]
        struct LocalSource;
        impl contract::DataSource for LocalSource {
            fn query(
                &mut self,
                source: &str,
                _args: &[exact_runner::Value],
            ) -> Result<exact_runner::Value, exact_runner::DataError> {
                Err(exact_runner::DataError::UnknownSource(source.into()))
            }
        }

        let bare = LocalSource;
        let (_, bare_ref_path) = SourceRef::as_source(&bare);
        let (_, bare_path) = SourceSpec::into_source(bare);
        assert_eq!(bare_ref_path, std::any::type_name::<LocalSource>());
        assert_eq!(bare_path, std::any::type_name::<LocalSource>());

        #[derive(Default)]
        struct WorkSource;
        impl contract::DataSource for WorkSource {
            fn query(
                &mut self,
                source: &str,
                _args: &[exact_runner::Value],
            ) -> Result<exact_runner::Value, exact_runner::DataError> {
                Err(exact_runner::DataError::UnknownSource(source.into()))
            }
        }
        impl exact_runner::host_work::HostWork for WorkSource {
            const LOCAL: bool = true;
        }

        let named = Named::new("koma_data::Koma", LocalSource);
        assert!(!crate::hands_out_work!(named));
        assert_eq!(SourceRef::as_source(&named).1, "koma_data::Koma");
        assert_eq!(SourceSpec::into_source(named).1, "koma_data::Koma");

        let work = Named::new("koma_data::Work", WorkSource);
        assert!(crate::hands_out_work!(work));
        assert!(crate::hands_out_work!(&work));
        const { assert!(<Named<WorkSource> as exact_runner::host_work::HostWork>::LOCAL) };
    }

    #[test]
    fn watch_app_keeps_installed_and_symlinked_packages_under_node_modules() {
        let root = crate::TempDir(
            std::env::temp_dir().join(format!("exact-bake-pkg-paths-{}", std::process::id())),
        );
        let app = root.join("app");
        let put = |path: std::path::PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        put(
            app.join("app.json"),
            r#"{"app":{"id":"com.example.cards","name":"Cards"}}"#,
        );
        put(
            app.join("cards/index.contract"),
            "component LocalCard\n  view\n    text \"local\"\n",
        );
        put(
            app.join("node_modules/cards/package.json"),
            r#"{"name":"cards","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            app.join("node_modules/cards/index.contract"),
            "component InstalledCard\n  view\n    text \"installed\"\n",
        );
        let external = root.join("packages/linked");
        put(
            external.join("package.json"),
            r#"{"name":"linked","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            external.join("index.contract"),
            "component LinkedCard\n  view\n    text \"linked\"\n",
        );
        let vendored = app.join("vendor/internal");
        put(
            vendored.join("package.json"),
            r#"{"name":"vendored","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            vendored.join("index.contract"),
            "component VendoredCard\n  view\n    text \"vendored\"\n",
        );
        put(
            app.join("node_modules/inner/package.json"),
            r#"{"name":"inner","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            app.join("node_modules/inner/index.contract"),
            "component TopInner\n  view\n    text \"top\"\n",
        );
        put(
            app.join("node_modules/outer/package.json"),
            r#"{"name":"outer","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            app.join("node_modules/outer/index.contract"),
            "use NestedInner from \"inner\"\ncomponent Outer\n  view\n    NestedInner()\n",
        );
        let nested_target = root.join("packages/nested-inner");
        put(
            nested_target.join("package.json"),
            r#"{"name":"inner","version":"2.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            nested_target.join("index.contract"),
            "component NestedInner\n  view\n    text \"nested\"\n",
        );
        put(
            app.join("feature/node_modules/cards/package.json"),
            r#"{"name":"cards","version":"2.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            app.join("feature/node_modules/cards/index.contract"),
            "component FeatureCard\n  view\n    text \"feature\"\n",
        );
        let feature_external = root.join("packages/feature-linked");
        put(
            feature_external.join("package.json"),
            r#"{"name":"linked-sub","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            feature_external.join("index.contract"),
            "component FeatureLinkedCard\n  view\n    text \"feature-linked\"\n",
        );
        put(
            app.join("feature/panel.contract"),
            concat!(
                "use FeatureCard from \"cards\"\n",
                "use FeatureLinkedCard from \"linked-sub\"\n",
                "component FeaturePanel\n  view\n    column\n      FeatureCard()\n      FeatureLinkedCard()\n",
            ),
        );
        std::fs::create_dir_all(app.join("node_modules/outer/node_modules")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&external, app.join("node_modules/linked")).unwrap();
            std::os::unix::fs::symlink(&vendored, app.join("node_modules/vendored")).unwrap();
            std::os::unix::fs::symlink(
                &nested_target,
                app.join("node_modules/outer/node_modules/inner"),
            )
            .unwrap();
            std::os::unix::fs::symlink(
                &feature_external,
                app.join("feature/node_modules/linked-sub"),
            )
            .unwrap();
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_dir(&external, app.join("node_modules/linked")).unwrap();
            std::os::windows::fs::symlink_dir(&vendored, app.join("node_modules/vendored"))
                .unwrap();
            std::os::windows::fs::symlink_dir(
                &nested_target,
                app.join("node_modules/outer/node_modules/inner"),
            )
            .unwrap();
            std::os::windows::fs::symlink_dir(
                &feature_external,
                app.join("feature/node_modules/linked-sub"),
            )
            .unwrap();
        }
        let main = app.join("app.contract");
        put(
            main.clone(),
            concat!(
                "use LocalCard from \"./cards/index.contract\"\n",
                "use InstalledCard from \"cards\"\n",
                "use FeaturePanel from \"./feature/panel.contract\"\n",
                "use LinkedCard from \"linked\"\n",
                "use VendoredCard from \"vendored\"\n",
                "use TopInner from \"inner\"\n",
                "use Outer from \"outer\"\n",
                "component App\n  view\n    column\n      LocalCard()\n      InstalledCard()\n      FeaturePanel()\n      LinkedCard()\n      VendoredCard()\n      TopInner()\n      Outer()\n",
            ),
        );
        let manifest = contract::Manifest::read(&app).unwrap();
        let (sources, _) = super::watch_app(&app, &manifest, Some(&main), false, |_| ()).unwrap();
        let local_card = app.join("cards/index.contract").canonicalize().unwrap();
        let installed_card = app
            .join("node_modules/cards/index.contract")
            .canonicalize()
            .unwrap();
        let feature_card = app
            .join("feature/node_modules/cards/index.contract")
            .canonicalize()
            .unwrap();
        let feature_linked = feature_external
            .join("index.contract")
            .canonicalize()
            .unwrap();
        let linked_card = external.join("index.contract").canonicalize().unwrap();
        let vendored_card = vendored.join("index.contract").canonicalize().unwrap();
        let top_inner = app
            .join("node_modules/inner/index.contract")
            .canonicalize()
            .unwrap();
        let outer = app
            .join("node_modules/outer/index.contract")
            .canonicalize()
            .unwrap();
        let nested_inner = nested_target.join("index.contract").canonicalize().unwrap();
        assert!(!sources.app_names.contains_key(&local_card));
        assert_eq!(
            sources.app_names.get(&installed_card).map(String::as_str),
            Some("node_modules/cards/index.contract")
        );
        assert_eq!(
            sources.app_names.get(&feature_card).map(String::as_str),
            Some("feature/node_modules/cards/index.contract")
        );
        assert_eq!(
            sources.app_names.get(&feature_linked).map(String::as_str),
            Some("feature/node_modules/linked-sub/index.contract")
        );
        assert_eq!(
            sources.app_names.get(&linked_card).map(String::as_str),
            Some("node_modules/linked/index.contract")
        );
        assert_eq!(
            sources.app_names.get(&vendored_card).map(String::as_str),
            Some("node_modules/vendored/index.contract")
        );
        assert_eq!(
            sources.app_names.get(&top_inner).map(String::as_str),
            Some("node_modules/inner/index.contract")
        );
        assert_eq!(
            sources.app_names.get(&outer).map(String::as_str),
            Some("node_modules/outer/index.contract")
        );
        assert_eq!(
            sources.app_names.get(&nested_inner).map(String::as_str),
            Some("node_modules/outer/node_modules/inner/index.contract")
        );
    }

    #[test]
    fn watch_app_carries_linked_package_logical_path_through_nested_dependencies() {
        let root = crate::TempDir(
            std::env::temp_dir().join(format!("exact-bake-nested-linked-{}", std::process::id())),
        );
        let stage = root.join("stage");
        let put = |path: std::path::PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let link = |src: &std::path::Path, dst: &std::path::Path| {
            std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(src, dst).unwrap();
            #[cfg(windows)]
            std::os::windows::fs::symlink_dir(src, dst).unwrap();
        };

        put(
            stage.join("app.json"),
            r#"{"app":{"id":"com.example.nested","name":"Nested"}}"#,
        );

        // Linked outer inside stage/CI_BUILDER with a real nested inner and a linked mid -> scoped leaf.
        let outer_target = stage.join("CI_BUILDER/packages/outer");
        let mid_target = stage.join("CI_BUILDER/packages/mid");
        put(
            outer_target.join("package.json"),
            r#"{"name":"outer","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            outer_target.join("index.contract"),
            concat!(
                "use Inner from \"inner\"\n",
                "use Mid from \"mid\"\n",
                "component Outer\n  view\n    column\n      Inner()\n      Mid()\n",
            ),
        );
        put(
            outer_target.join("node_modules/inner/package.json"),
            r#"{"name":"inner","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            outer_target.join("node_modules/inner/index.contract"),
            "component Inner\n  view\n    text \"inner\"\n",
        );
        put(
            mid_target.join("package.json"),
            r#"{"name":"mid","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            mid_target.join("index.contract"),
            "use Leaf from \"@acme/leaf\"\ncomponent Mid\n  view\n    Leaf()\n",
        );
        put(
            mid_target.join("node_modules/@acme/leaf/package.json"),
            r#"{"name":"@acme/leaf","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            mid_target.join("node_modules/@acme/leaf/index.contract"),
            "component Leaf\n  view\n    text \"leaf\"\n",
        );
        link(&mid_target, &outer_target.join("node_modules/mid"));
        link(&outer_target, &stage.join("node_modules/outer"));

        // External linked outer outside stage with its own nested inner.
        let ext_outer = root.join("CI_BUILDER/ext-outer");
        put(
            ext_outer.join("package.json"),
            r#"{"name":"ext-outer","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            ext_outer.join("index.contract"),
            "use ExtInner from \"inner\"\ncomponent ExtOuter\n  view\n    ExtInner()\n",
        );
        put(
            ext_outer.join("node_modules/inner/package.json"),
            r#"{"name":"inner","version":"2.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            ext_outer.join("node_modules/inner/index.contract"),
            "component ExtInner\n  view\n    text \"ext-inner\"\n",
        );
        link(&ext_outer, &stage.join("node_modules/ext-outer"));

        // Subdirectory linked outer inside feature/node_modules.
        let sub_outer = stage.join("CI_BUILDER/packages/sub-outer");
        put(
            sub_outer.join("package.json"),
            r#"{"name":"sub-outer","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            sub_outer.join("index.contract"),
            "use SubInner from \"inner\"\ncomponent SubOuter\n  view\n    SubInner()\n",
        );
        put(
            sub_outer.join("node_modules/inner/package.json"),
            r#"{"name":"inner","version":"3.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            sub_outer.join("node_modules/inner/index.contract"),
            "component SubInner\n  view\n    text \"sub-inner\"\n",
        );
        link(&sub_outer, &stage.join("feature/node_modules/sub-outer"));
        put(
            stage.join("feature/panel.contract"),
            "use SubOuter from \"sub-outer\"\ncomponent FeaturePanel\n  view\n    SubOuter()\n",
        );

        // Linked outer whose canonical target also sits under a builder node_modules directory.
        let nm_outer = stage.join("CI_BUILDER/workspace/node_modules/nm-outer");
        put(
            nm_outer.join("package.json"),
            r#"{"name":"nm-outer","version":"1.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            nm_outer.join("index.contract"),
            "use NmInner from \"inner\"\ncomponent NmOuter\n  view\n    NmInner()\n",
        );
        put(
            nm_outer.join("node_modules/inner/package.json"),
            r#"{"name":"inner","version":"4.0.0","exports":{".":"./index.contract"}}"#,
        );
        put(
            nm_outer.join("node_modules/inner/index.contract"),
            "component NmInner\n  view\n    text \"nm-inner\"\n",
        );
        link(&nm_outer, &stage.join("node_modules/nm-outer"));

        let main = stage.join("app.contract");
        put(
            main.clone(),
            concat!(
                "use Outer from \"outer\"\n",
                "use ExtOuter from \"ext-outer\"\n",
                "use FeaturePanel from \"./feature/panel.contract\"\n",
                "use NmOuter from \"nm-outer\"\n",
                "component App\n  view\n    column\n      Outer()\n      ExtOuter()\n      FeaturePanel()\n      NmOuter()\n",
            ),
        );

        let manifest = contract::Manifest::read(&stage).unwrap();
        let (sources, _) = super::watch_app(&stage, &manifest, Some(&main), false, |_| ()).unwrap();
        let canon = |p: std::path::PathBuf| p.canonicalize().unwrap();

        assert_eq!(
            sources
                .app_names
                .get(&canon(outer_target.join("index.contract")))
                .map(String::as_str),
            Some("node_modules/outer/index.contract")
        );
        assert_eq!(
            sources
                .app_names
                .get(&canon(
                    outer_target.join("node_modules/inner/index.contract")
                ))
                .map(String::as_str),
            Some("node_modules/outer/node_modules/inner/index.contract")
        );
        assert_eq!(
            sources
                .app_names
                .get(&canon(mid_target.join("index.contract")))
                .map(String::as_str),
            Some("node_modules/outer/node_modules/mid/index.contract")
        );
        assert_eq!(
            sources
                .app_names
                .get(&canon(
                    mid_target.join("node_modules/@acme/leaf/index.contract")
                ))
                .map(String::as_str),
            Some("node_modules/outer/node_modules/mid/node_modules/@acme/leaf/index.contract")
        );
        assert_eq!(
            sources
                .app_names
                .get(&canon(ext_outer.join("node_modules/inner/index.contract")))
                .map(String::as_str),
            Some("node_modules/ext-outer/node_modules/inner/index.contract")
        );
        assert_eq!(
            sources
                .app_names
                .get(&canon(sub_outer.join("node_modules/inner/index.contract")))
                .map(String::as_str),
            Some("feature/node_modules/sub-outer/node_modules/inner/index.contract")
        );
        assert_eq!(
            sources
                .app_names
                .get(&canon(nm_outer.join("index.contract")))
                .map(String::as_str),
            Some("node_modules/nm-outer/index.contract")
        );
        assert_eq!(
            sources
                .app_names
                .get(&canon(nm_outer.join("node_modules/inner/index.contract")))
                .map(String::as_str),
            Some("node_modules/nm-outer/node_modules/inner/index.contract")
        );
        for name in sources.app_names.values() {
            assert!(
                !name.contains("CI_BUILDER"),
                "builder path leaked into logical source name: {name}"
            );
        }
    }

    #[test]
    fn game_apple_host_links_from_baked_set_and_shared_entry_requires_all_capabilities() {
        let game = super::Shape {
            replacement: false,
            composed: false,
        };
        let plan = contract::compile("component App\n  view\n    text \"hi\"\n").unwrap();
        let manifest = contract::Manifest {
            json: serde_json::json!({}),
            id: "dev.exact.kept-game".into(),
            name: "Game".into(),
            declared: true,
        };
        let make_compat = |platform: &str, linked: Vec<&str>| crate::Compat {
            inputs: serde_json::json!({
                "platform": platform,
                "store": { "L": "0" },
                "linked": linked,
            }),
            ..Default::default()
        };
        for platform in ["ios", "macos"] {
            let without = make_compat(platform, vec!["surfaces", "sqlite"]);
            let entry = super::host(
                platform,
                &game,
                std::path::Path::new("."),
                &plan,
                "",
                &without,
                &manifest,
                std::path::Path::new("."),
            );
            assert!(
                entry.contains("exact_apple::host!(AppData, PLAN, COMPAT; linked = EXACT_LINKED);"),
                "{platform}: {entry}"
            );
            assert!(
                !entry.contains("Capability::FoldAccents"),
                "{platform}: {entry}"
            );
            assert!(
                entry.contains("Capability::Surfaces"),
                "{platform}: {entry}"
            );

            let with = make_compat(platform, vec!["surfaces", "fold_accents"]);
            let entry = super::host(
                platform,
                &game,
                std::path::Path::new("."),
                &plan,
                "",
                &with,
                &manifest,
                std::path::Path::new("."),
            );
            assert!(
                entry.contains("Capability::FoldAccents"),
                "{platform}: {entry}"
            );
        }

        let all_ios: Vec<&str> = exact_runner::Capability::ALL
            .iter()
            .map(|c| c.name())
            .collect();
        let all_macos: Vec<&str> = exact_runner::Capability::ALL
            .into_iter()
            .filter(|c| !exact_runner::Uses::MAC_CORE.has(*c))
            .map(exact_runner::Capability::name)
            .collect();
        let without_fold: Vec<&str> = exact_runner::Capability::ALL
            .into_iter()
            .filter(|&c| c != exact_runner::Capability::FoldAccents)
            .map(exact_runner::Capability::name)
            .collect();
        let check = |platform: &str, inputs: serde_json::Value| {
            super::Entry {
                platform,
                constructor: "Default::default()",
                inputs: &inputs,
            }
            .links_all_apple()
        };
        assert!(check("ios", serde_json::json!({"linked": all_ios})));
        assert!(check("ios", serde_json::json!({})));
        assert!(!check("ios", serde_json::json!({"linked": all_macos})));
        assert!(!check("ios", serde_json::json!({"linked": without_fold})));
        assert!(check("macos", serde_json::json!({"linked": all_macos})));
        assert!(check("macos", serde_json::json!({"linked": all_ios})));
        assert!(!check("macos", serde_json::json!({"linked": without_fold})));
        assert!(!check("macos", serde_json::json!({"linked": ["sqlite"]})));
    }

    #[test]
    fn apple_host_bake_counts_tvos_target_in_safe_area_warnings() {
        const MODE: &str = "EXACT_TEST_HOST_TVOS_WARN";
        if std::env::var_os(MODE).is_some() {
            super::bake(
                "apple",
                "",
                &super::Shape::APP,
                (),
                false,
                "()",
                "()",
                |_| Some(String::new()),
            );
            return;
        }
        let app = crate::TempDir(
            std::env::temp_dir().join(format!("exact-host-tvos-warn-{}", std::process::id())),
        );
        let out = crate::TempDir(
            std::env::temp_dir().join(format!("exact-host-tvos-out-{}", std::process::id())),
        );
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(
            app.join("app.json"),
            r#"{"app":{"id":"dev.test.tvos","name":"Tvos"},"rust":false,"host":{"web":{},"ios":{}}}"#,
        )
        .unwrap();
        std::fs::write(
            app.join("app.contract"),
            concat!(
                "shape Page\n  platform: string\n",
                "component App\n",
                "  resource page = exactPage() as shape Page\n",
                "  derive ios = page.platform == \"ios\"\n",
                "  view\n",
                "    main\n",
                "      scroll id=\"page\" flex=1\n",
                "        if page.platform == \"tvos\"\n",
                "          view margin-top=\"var(--exact-safe-area-inset-top)\" height=10\n",
                "        view margin-top=(ios ? \"0px\" : \"calc(-56px - var(--exact-safe-area-inset-top))\") height=10\n",
                "        text \"Content\"\n",
            ),
        )
        .unwrap();
        for (target_os, triple, expected) in [
            ("tvos", "aarch64-apple-tvos-sim", 2usize),
            ("ios", "aarch64-apple-ios-sim", 0usize),
        ] {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "host::tests::apple_host_bake_counts_tvos_target_in_safe_area_warnings",
                    "--nocapture",
                ])
                .env(MODE, "1")
                .env("CARGO_MANIFEST_DIR", &app.0)
                .env("OUT_DIR", &out.0)
                .env("CARGO_CFG_TARGET_OS", target_os)
                .env("TARGET", triple)
                .env_remove("EXACT_UPDATE_TRUST")
                .env_remove("EXACT_FORMA_SWIFT")
                .output()
                .unwrap();
            let stdout = String::from_utf8(result.stdout).unwrap();
            assert!(
                result.status.success(),
                "{target_os}: {stdout}\n{}",
                String::from_utf8_lossy(&result.stderr)
            );
            let warned: Vec<_> = stdout
                .lines()
                .filter_map(|line| line.strip_prefix("cargo:warning="))
                .filter(|line| line.contains("[lower-value-moves-reader]"))
                .collect();
            assert_eq!(warned.len(), expected, "{target_os}: {warned:?}");
        }
    }
}
