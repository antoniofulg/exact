//! Optional app-supplied delivery composition (LLP 1030 D4).
//! The host owns sessions and assets; the higher adapter owns store policy.
use crate::image::AssetResolver;
use exact_runner::Delivery;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The running update's copier of its listed assets (`exact_update::AssetSet::copier`).
pub type CopyAsset = Arc<dyn Fn(&str, &Path) -> Result<Option<PathBuf>, String> + Send + Sync>;

/// A pinned plan with its complete asset resolver.
pub struct Selection {
    /// The selected entry, absent for the embedded plan.
    pub entry: Option<String>,
    /// The sequence belonging to this exact entry.
    pub seq: u64,
    /// Validated plan bytes.
    pub plan: Arc<[u8]>,
    /// Complete selected assets; missing names never fall through to embedded files.
    pub assets: AssetResolver,
    /// Every name the signed asset index lists.
    pub names: Vec<String>,
    /// The directory a reader opens files from (LLP 1030.006 D1), and its copier for a
    /// package's lookup (LLP 1067.001 D5). Absent where the resolver has no directory.
    pub dir: Option<(PathBuf, CopyAsset)>,
    /// Verify every file against its signed card before committing activation
    /// or exposing the directory to a reader. Inspection leaves assets lazy.
    pub verify_assets: Box<dyn Fn() -> Result<(), String> + Send + Sync>,
}

/// The running generation's asset directory, for a reader that opens sounds,
/// videos and pages by path, with its copier for a package's lookup: a selected
/// update's verified directory, or none for the embedded assets (LLP 1030.006 D1).
static READER_ROOT: std::sync::Mutex<Option<(PathBuf, CopyAsset)>> = std::sync::Mutex::new(None);

/// The reader's asset directory and copier are now `dir`'s (none: the embedded assets).
pub fn set_reader_root(dir: Option<(PathBuf, CopyAsset)>) {
    *READER_ROOT.lock().unwrap_or_else(|e| e.into_inner()) = dir;
}

/// The reader's asset directory and copier, when an update's is running.
pub fn reader_root() -> Option<(PathBuf, CopyAsset)> {
    READER_ROOT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// A package's asset (LLP 1067.001 D5): this process's checked copy, in its spool, of the file
/// the running update lists as `name` under `assets/`, made at the first lookup. `Ok(None)`
/// under entry zero, whose assets the host reads, and for a name the update omits.
pub fn package_asset(name: &str) -> Result<Option<PathBuf>, String> {
    let Some((_, copy)) = reader_root().filter(|_| name.starts_with("assets/")) else {
        return Ok(None);
    };
    let spool = crate::image::remote::spool_dir()?;
    let answer = copy(name, &spool);
    // Android may clear the cache during the copy, the spool with it: the copy is made once more,
    // in the spool made in its place.
    match crate::image::remote::spool_dir()? {
        next if next != spool => copy(name, &next),
        _ => answer,
    }
}

/// Operations the presenter needs from a linked delivery adapter.
/// A binary-only app supplies none and creates no store or check thread.
pub trait Store {
    /// Pin a candidate and its asset resolver for this boot.
    fn prepare_selected(&mut self) -> Option<Selection>;
    /// Count a selected boot.
    fn boot_started(&mut self);
    /// Refuse the selected plan.
    fn entry_refused(&mut self, entry: &str, why: &str);
    /// Refuse assets belonging to the last prepared selection.
    fn selection_corrupt(&mut self, why: &str);
    /// Mark the selected boot successful.
    fn boot_succeeded(&mut self);
    /// Take a boot diagnostic.
    fn take_note(&mut self) -> Option<String>;
    /// The completion wake in the display's poll set.
    #[cfg(unix)]
    fn fd(&self) -> std::os::unix::io::RawFd;
    /// Start a check. When its result is ready, signal the completion fd
    /// and call the window's wake. Return whether the check started.
    fn check(&self, wake: fn()) -> bool;
    /// Take the latest asynchronous outcome.
    fn take_line(&mut self) -> Option<String>;
    /// Prepare a complete staged generation without changing live state.
    fn prepare_activation(&self) -> Result<Option<Selection>, String>;
    /// Commit the exact entry and sequence accepted by the host.
    fn commit_activation(&mut self, entry: Option<String>, seq: u64) -> Result<(), String>;
    /// Record a live activation refusal (`deliveryActivate()` / `immediate`)
    /// without changing the running generation or staged entry (#2470).
    fn activation_refused(&mut self, _seq: u64, _why: &str) {}
    /// Candidate stream facts, before the live store changes.
    fn staged_stream_into(&self, delivery: &mut Delivery);
    /// Copy the latest delivery facts into the runner.
    fn status_into(&self, delivery: &mut Delivery);
}

/// Opens a binary's update store from its `compat.json`, baked plan, embedded
/// asset root and store base, as `exact_painted_update::open` does: what an
/// Android library at store `"A"` hands `canvas_jni!` (LLP 1030.006 D3).
pub type Opener = fn(
    compat: &str,
    plan: &[u8],
    assets: &std::path::Path,
    base: Option<&std::path::Path>,
) -> Result<Box<dyn Store>, String>;

/// The files a Rust pair's receipt may name.
const RUST_FILES: [&str; 5] = [
    "app.module.wasm",
    "app.module.dylib",
    "app.module.so",
    "app.module.dll",
    "app.module.bin",
];

/// One inseparable module replacement, already authenticated by the asset
/// resolver: a Rust pair or a TypeScript pair.
#[derive(Clone, Debug)]
pub struct Module {
    /// UTF-8 pairing receipt.
    pub receipt: String,
    /// Opaque wasm, native library or Hermes bytecode bytes; never executed
    /// during preparation.
    pub bytes: Vec<u8>,
}

/// A validated roster and receipt; executable bytes stay unread while requests run.
pub(crate) struct ModulePair {
    pub receipt: String,
    path: String,
}

impl ModulePair {
    pub(crate) fn read(self, assets: &AssetResolver) -> Result<Module, String> {
        let bytes = assets(&self.path)?.ok_or("missing module bytes")?;
        if bytes.len() > 32 << 20 {
            return Err("module exceeds 32 MiB".into());
        }
        Ok(Module {
            receipt: self.receipt,
            bytes: bytes.to_vec(),
        })
    }
}

/// Typed projection over `compat.json` so delivery policy reads skip
/// `inputs.keys` without deserializing it through `serde_json::Value` (which
/// misinterprets a literal `$serde_json::private::RawValue` key ID under
/// `serde_json/raw_value`).
#[derive(Default, serde::Deserialize)]
struct CompatDelivery {
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    inputs: Option<CompatInputs>,
}

const MAX_WIDGET_DECLARATIONS: usize = 256;
const MAX_WIDGETS_JSON_BYTES: usize = 1 << 20;
const MAX_WIDGET_PLAN_BYTES: usize = 64 << 20;

#[derive(Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct CompatInputs {
    #[serde(default)]
    executors: Option<Vec<String>>,
    #[serde(default)]
    rust_mode: Option<String>,
    #[serde(default)]
    linked: Option<Vec<String>>,
    #[serde(default)]
    android_linked: Option<AndroidLinked>,
    #[serde(default)]
    widgets: Option<Vec<WidgetDecl>>,
}

#[derive(serde::Deserialize)]
struct WidgetDecl {
    kind: String,
    #[serde(default)]
    families: Vec<String>,
}

#[derive(serde::Deserialize)]
struct AndroidLinked {
    #[serde(default)]
    uses: Option<Vec<String>>,
    #[serde(default)]
    extensions: Option<Vec<String>>,
    #[serde(default)]
    permissions: Option<Vec<String>>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModuleReceipt {
    #[serde(default)]
    android_permissions: Option<Vec<String>>,
}

impl Module {
    /// The generation's module pair, both halves read before either is
    /// admitted into a data source (LLP 1030.006 D4, the Apple loader's
    /// checks): a `rust/` pair or a `typescript/` pair, never both, each
    /// exactly its receipt and one module. A TypeScript pair needs a binary
    /// that runs Hermes, a Rust pair one whose Rust policy replaces its
    /// module (`compat`'s `executors` and `rustMode`).
    pub fn resolve(
        assets: &AssetResolver,
        names: &[String],
        compat: &str,
    ) -> Result<Option<Self>, String> {
        Self::prepare(assets, names, compat)?
            .map(|pair| pair.read(assets))
            .transpose()
    }

    /// Validate the signed pair and read its bounded receipt without loading code.
    pub(crate) fn prepare(
        assets: &AssetResolver,
        names: &[String],
        compat: &str,
    ) -> Result<Option<ModulePair>, String> {
        let Some(dir) = Self::directory(names, compat)? else {
            return Ok(None);
        };
        let receipt =
            assets(&format!("{dir}/app.module.json"))?.ok_or("missing module pairing receipt")?;
        if receipt.len() > 1 << 20 {
            return Err("module receipt exceeds 1 MiB".into());
        }
        let receipt = String::from_utf8(receipt.to_vec()).map_err(|e| e.to_string())?;
        let json: serde_json::Value = serde_json::from_str(&receipt).map_err(|e| e.to_string())?;
        let file = if dir == "typescript" {
            "app.hbc".to_string()
        } else {
            json["module"]["file"].as_str().unwrap_or("").to_string()
        };
        let path = format!("{dir}/{file}");
        if !names.contains(&path) || (dir == "rust" && !RUST_FILES.contains(&file.as_str())) {
            return Err(format!("invalid signed {dir} module pair"));
        }
        Ok(Some(ModulePair { receipt, path }))
    }

    /// Validate the signed roster and binary policy without reading module bytes.
    fn directory(names: &[String], compat: &str) -> Result<Option<&'static str>, String> {
        let in_dir = |dir: &str| names.iter().filter(|n| n.starts_with(dir)).count();
        let (rust, typescript) = (in_dir("rust/"), in_dir("typescript/"));
        let dir = match (rust, typescript) {
            (0, 0) => return Ok(None),
            (_, 0) => "rust",
            (0, _) => "typescript",
            _ => return Err("a generation carries one module pair, not two".into()),
        };
        let compat: CompatDelivery =
            serde_json::from_str(compat).map_err(|e| format!("the binary's compat.json: {e}"))?;
        let inputs = compat.inputs.unwrap_or_default();
        if dir == "typescript"
            && !inputs
                .executors
                .as_deref()
                .is_some_and(|e| e.iter().any(|e| e == "hermes"))
        {
            return Err("this binary runs no TypeScript module".into());
        }
        if dir == "rust"
            && !matches!(
                inputs.rust_mode.as_deref(),
                Some("wasm" | "native" | "tiered")
            )
        {
            return Err("Rust replacement is disabled in this binary".into());
        }
        if !names.contains(&format!("{dir}/app.module.json")) {
            return Err("missing module pairing receipt".into());
        }
        let has_module = if dir == "typescript" {
            names.contains(&"typescript/app.hbc".to_string())
        } else {
            RUST_FILES
                .iter()
                .any(|file| names.contains(&format!("rust/{file}")))
        };
        if rust + typescript != 2 || !has_module {
            return Err(format!("invalid signed {dir} module pair"));
        }
        Ok(Some(dir))
    }

    /// Read the producer's selected local development executor directory.
    pub fn local(plan: &std::path::Path, compat: &str) -> Result<Option<Self>, String> {
        let root = plan.parent().unwrap_or_else(|| std::path::Path::new("."));
        let rust = root.join("rust");
        if !rust.exists() {
            return Ok(None);
        }
        let compat: CompatDelivery = serde_json::from_str(compat).map_err(|e| e.to_string())?;
        let mode = compat
            .inputs
            .as_ref()
            .and_then(|inputs| inputs.rust_mode.as_deref())
            .unwrap_or("off");
        let prefix = match mode {
            "wasm" => "rust/wasm".to_string(),
            "native" | "tiered" => {
                format!("rust/{mode}/{}", compat.target.as_deref().unwrap_or(""))
            }
            _ => return Err("Rust replacement is disabled in this binary".into()),
        };
        let root = root.to_path_buf();
        let read: AssetResolver = Arc::new(move |name| {
            let path = root.join(name);
            match std::fs::metadata(&path) {
                Ok(metadata) if metadata.len() > 32 << 20 => {
                    return Err("Rust replacement exceeds 32 MiB".into())
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.to_string()),
                _ => {}
            }
            match std::fs::read(path) {
                Ok(bytes) if bytes.len() <= 32 << 20 => Ok(Some(bytes.into())),
                Ok(_) => Err("Rust replacement exceeds 32 MiB".into()),
                Err(e) => Err(e.to_string()),
            }
        });
        Self::resolve_at(&read, &prefix)?.map_or_else(
            || Err("no Rust replacement matching this binary's executor and target".into()),
            |module| Ok(Some(module)),
        )
    }

    fn resolve_at(assets: &AssetResolver, prefix: &str) -> Result<Option<Self>, String> {
        let Some(receipt) = assets(&format!("{prefix}/app.module.json"))? else {
            for file in RUST_FILES {
                if assets(&format!("{prefix}/{file}"))?.is_some() {
                    return Err("Rust replacement is missing its pairing receipt".into());
                }
            }
            return Ok(None);
        };
        if receipt.len() > 1 << 20 {
            return Err("Rust receipt exceeds 1 MiB".into());
        }
        let receipt = String::from_utf8(receipt.to_vec()).map_err(|e| e.to_string())?;
        let json: serde_json::Value = serde_json::from_str(&receipt).map_err(|e| e.to_string())?;
        let file = json["module"]["file"].as_str().unwrap_or("");
        if !RUST_FILES.contains(&file) {
            return Err("invalid Rust module filename".into());
        }
        let bytes =
            assets(&format!("{prefix}/{file}"))?.ok_or("Rust replacement is missing its module")?;
        if bytes.len() > 32 << 20 {
            return Err("Rust replacement exceeds 32 MiB".into());
        }
        Ok(Some(Self {
            receipt,
            bytes: bytes.to_vec(),
        }))
    }

    /// Pair against the candidate plan and this binary's baked authority.
    pub fn replacement<D: exact_runner::DataSource>(
        &self,
        plan: &[u8],
        admitted: &D,
    ) -> Result<D, String> {
        admitted
            .replacement(plan, &self.receipt, self.bytes.clone())
            .map_err(|e| format!("module replacement: {e:?}"))
    }
}

/// Refuse a plan whose declared `source` fetch origins exceed the binary's
/// baked `grantCeiling` in a production build.
pub fn within_ceiling(plan: &exact_plan::Plan, compat: &str) -> Result<(), String> {
    if !exact_runner::delivery::production(compat) {
        return Ok(());
    }
    exact_runner::grants::check_plan_against_ceiling(
        plan,
        exact_runner::delivery::grant_ceiling(compat).as_deref(),
    )
}

/// Refuse a delivered generation that needs more than the binary was
/// composed from (LLP 1030.006 D4a): an Android binary's `androidLinked`
/// names the capabilities, package extensions and permissions its APK
/// links; the plan's own are recomputed from it, declared Android (`system*`)
/// widget plans are checked through `assets`, and the permissions only
/// the module's source shows are in its signed receipt. A binary that
/// records no composition refuses nothing here.
pub fn within_linked(
    plan: &[u8],
    receipt: Option<&str>,
    assets: Option<(&AssetResolver, &[String])>,
    compat: &str,
) -> Result<(), String> {
    if compat.trim().is_empty() {
        return Ok(());
    }
    let compat: CompatDelivery =
        serde_json::from_str(compat).map_err(|e| format!("the binary's compat.json: {e}"))?;
    let Some(inputs) = compat.inputs else {
        return Ok(());
    };
    let missing = |m: &str| format!("the generation needs {m}, which this binary does not link");
    if inputs.android_linked.is_none() && links_fold(&inputs) {
        return Ok(());
    }
    let plan = exact_plan::Plan::decode(plan).map_err(|e| format!("{e}"))?;
    let Some(linked) = inputs.android_linked else {
        return if exact_runner::uses(&plan).has(exact_runner::Capability::FoldAccents) {
            Err(missing("fold_accents"))
        } else {
            Ok(())
        };
    };
    let uses: Vec<String> = exact_runner::uses(&plan)
        .iter()
        .map(|c| c.name().to_string())
        .collect();
    let extensions: Vec<String> = plan
        .modules
        .iter()
        .map(|m| m.extension)
        .chain(plan.views.iter().map(|v| v.extension))
        .chain(plan.module_events.iter().map(|e| e.extension))
        .map(|name| plan.str(name).to_string())
        .collect();
    let permissions: Vec<String> = match receipt {
        Some(r) => serde_json::from_str::<ModuleReceipt>(r)
            .map_err(|e| format!("module pairing receipt: {e}"))?
            .android_permissions
            .unwrap_or_default(),
        None => Vec::new(),
    };
    for (have, needs) in [
        (linked.uses.as_deref(), uses),
        (linked.extensions.as_deref(), extensions),
        (linked.permissions.as_deref(), permissions),
    ] {
        if let Some(need) = needs
            .iter()
            .find(|need| !have.is_some_and(|have| have.iter().any(|h| h == need.as_str())))
        {
            return Err(missing(need));
        }
    }
    check_android_widgets(
        inputs.widgets.as_deref(),
        linked.uses.as_deref(),
        assets,
        &missing,
    )
}

fn check_android_widgets(
    compat_widgets: Option<&[WidgetDecl]>,
    linked_uses: Option<&[String]>,
    assets: Option<(&AssetResolver, &[String])>,
    missing: &impl Fn(&str) -> String,
) -> Result<(), String> {
    let mut kinds = std::collections::BTreeSet::new();
    let mut collect = |widgets: &[WidgetDecl]| -> Result<(), String> {
        if widgets.len() > MAX_WIDGET_DECLARATIONS {
            return Err("widget registry exceeds 256 entries".into());
        }
        for widget in widgets {
            if !widget.families.iter().any(|f| f.starts_with("system")) {
                continue;
            }
            if !exact_plan::entry_identifier(&widget.kind) {
                return Err(format!("invalid widget kind `{}`", widget.kind));
            }
            kinds.insert(widget.kind.clone());
            if kinds.len() > MAX_WIDGET_DECLARATIONS {
                return Err("widget registry exceeds 256 entries".into());
            }
        }
        Ok(())
    };
    if let Some(widgets) = compat_widgets {
        collect(widgets)?;
    }
    if let Some((assets, names)) = assets {
        if names.iter().any(|name| name == "plans/widgets.json") {
            let bytes = assets("plans/widgets.json")?
                .ok_or_else(|| "missing plans/widgets.json".to_string())?;
            if bytes.len() > MAX_WIDGETS_JSON_BYTES {
                return Err("plans/widgets.json exceeds 1 MiB".into());
            }
            let declared: Vec<WidgetDecl> =
                serde_json::from_slice(&bytes).map_err(|e| format!("plans/widgets.json: {e}"))?;
            collect(&declared)?;
        }
    }
    if kinds.is_empty() {
        return Ok(());
    }
    let Some((assets, _)) = assets else {
        return Err("missing asset resolver for declared Android widgets".into());
    };
    let has_fold = linked_uses.is_some_and(|have| have.iter().any(|h| h == "fold_accents"));
    for kind in &kinds {
        let path = format!("plans/{kind}.plan");
        let bytes = assets(&path)?.ok_or_else(|| format!("missing widget plan `{path}`"))?;
        if bytes.len() > MAX_WIDGET_PLAN_BYTES {
            return Err(format!("widget plan `{path}` exceeds 64 MiB"));
        }
        let widget_plan = exact_plan::Plan::decode_snapshot(&bytes, kind)
            .map_err(|e| format!("widget `{kind}`: {e:?}"))?;
        if !has_fold && exact_runner::uses(&widget_plan).has(exact_runner::Capability::FoldAccents)
        {
            return Err(missing("fold_accents"));
        }
    }
    Ok(())
}

fn links_fold(inputs: &CompatInputs) -> bool {
    let has = |names: &[String]| names.iter().any(|n| n == "fold_accents");
    match &inputs.android_linked {
        Some(l) => l.uses.as_deref().is_some_and(has),
        None => inputs.linked.as_deref().is_none_or(has),
    }
}

/// Whether `compat.json` links `fold_accents`: checks `inputs.androidLinked.uses`
/// before `inputs.linked`, defaulting to true when neither is present.
pub(crate) fn compat_links_fold_accents(compat: &str) -> bool {
    let parsed: Option<CompatDelivery> = serde_json::from_str(compat).ok();
    parsed.and_then(|c| c.inputs).is_none_or(|i| links_fold(&i))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPESCRIPT: &str = r#"{"inputs":{"executors":["hermes","native"],"rustMode":"off"}}"#;
    const RUST: &str = r#"{"inputs":{"executors":["native","wasmi"],"rustMode":"wasm"}}"#;

    fn roster(files: &[(&str, &[u8])]) -> (AssetResolver, Vec<String>) {
        let files: std::collections::BTreeMap<String, Arc<[u8]>> = files
            .iter()
            .map(|(name, bytes)| (name.to_string(), Arc::from(*bytes)))
            .collect();
        let names = files.keys().cloned().collect();
        (Arc::new(move |name| Ok(files.get(name).cloned())), names)
    }

    fn resolve(files: &[(&str, &[u8])], compat: &str) -> Result<Option<Module>, String> {
        let (assets, names) = roster(files);
        Module::resolve(&assets, &names, compat)
    }

    #[test]
    fn either_pair_resolves_whole_and_none_is_no_module() {
        let typescript = resolve(
            &[
                ("typescript/app.module.json", b"{\"appId\":\"a\"}"),
                ("typescript/app.hbc", b"bytecode"),
                ("assets/mark.png", b"png"),
            ],
            TYPESCRIPT,
        )
        .unwrap()
        .unwrap();
        assert_eq!(typescript.receipt, "{\"appId\":\"a\"}");
        assert_eq!(typescript.bytes, b"bytecode");
        let rust = resolve(
            &[
                (
                    "rust/app.module.json",
                    br#"{"module":{"file":"app.module.wasm"}}"#,
                ),
                ("rust/app.module.wasm", b"wasm"),
            ],
            RUST,
        )
        .unwrap()
        .unwrap();
        assert_eq!(rust.bytes, b"wasm");
        assert!(resolve(&[("assets/mark.png", b"png")], "")
            .unwrap()
            .is_none());
    }

    #[test]
    fn a_pair_is_refused_beside_another_beyond_its_two_names_or_missing_a_half() {
        let both = resolve(
            &[
                ("typescript/app.module.json", b"{}"),
                ("typescript/app.hbc", b"bytecode"),
                (
                    "rust/app.module.json",
                    br#"{"module":{"file":"app.module.wasm"}}"#,
                ),
                ("rust/app.module.wasm", b"wasm"),
            ],
            r#"{"inputs":{"executors":["hermes","native"],"rustMode":"wasm"}}"#,
        );
        assert_eq!(
            both.unwrap_err(),
            "a generation carries one module pair, not two"
        );
        let third = resolve(
            &[
                ("typescript/app.module.json", b"{}"),
                ("typescript/app.hbc", b"bytecode"),
                ("typescript/app.js", b"source"),
            ],
            TYPESCRIPT,
        );
        assert_eq!(third.unwrap_err(), "invalid signed typescript module pair");
        let receipt_only = resolve(&[("typescript/app.module.json", b"{}")], TYPESCRIPT);
        assert_eq!(
            receipt_only.unwrap_err(),
            "invalid signed typescript module pair"
        );
        let module_only = resolve(&[("typescript/app.hbc", b"bytecode")], TYPESCRIPT);
        assert_eq!(module_only.unwrap_err(), "missing module pairing receipt");
        let renamed = resolve(
            &[
                ("rust/app.module.json", br#"{"module":{"file":"../x.so"}}"#),
                ("rust/app.module.wasm", b"wasm"),
            ],
            RUST,
        );
        assert_eq!(renamed.unwrap_err(), "invalid signed rust module pair");
    }

    #[test]
    fn sizes_are_bounded() {
        let big_receipt = vec![b' '; (1 << 20) + 1];
        let refused = resolve(
            &[
                ("typescript/app.module.json", &big_receipt),
                ("typescript/app.hbc", b"bytecode"),
            ],
            TYPESCRIPT,
        );
        assert_eq!(refused.unwrap_err(), "module receipt exceeds 1 MiB");
        let big_module = vec![0u8; (32 << 20) + 1];
        let refused = resolve(
            &[
                ("typescript/app.module.json", b"{}"),
                ("typescript/app.hbc", &big_module),
            ],
            TYPESCRIPT,
        );
        assert_eq!(refused.unwrap_err(), "module exceeds 32 MiB");
    }

    /// A Rust binary refuses a TypeScript pair, and a binary that replaces no
    /// Rust refuses a Rust pair, before reading either.
    #[test]
    fn a_pair_needs_its_executor_in_the_binary() {
        let typescript = [
            ("typescript/app.module.json", b"{}".as_slice()),
            ("typescript/app.hbc", b"bytecode".as_slice()),
        ];
        assert_eq!(
            resolve(&typescript, RUST).unwrap_err(),
            "this binary runs no TypeScript module"
        );
        let rust = [
            (
                "rust/app.module.json",
                br#"{"module":{"file":"app.module.wasm"}}"#.as_slice(),
            ),
            ("rust/app.module.wasm", b"wasm".as_slice()),
        ];
        assert_eq!(
            resolve(&rust, TYPESCRIPT).unwrap_err(),
            "Rust replacement is disabled in this binary"
        );
    }

    /// A generation needing a capability, an extension or a permission beyond
    /// what the APK linked is refused; one needing less is not.
    #[test]
    fn a_generation_beyond_the_linked_composition_is_refused() {
        let plan = crate::test_plan(
            "component App\n  state day = \"2026-09-14\"\n  action setDay(value: string)\n    day = value\n  view\n    column gap=8\n      input type=\"date\" value=day change=setDay testId=\"day\"\n",
        );
        let decoded = exact_plan::Plan::decode(&plan).unwrap();
        let uses: Vec<&str> = exact_runner::uses(&decoded)
            .iter()
            .map(|c| c.name())
            .collect();
        assert!(!uses.is_empty(), "the fixture uses a capability");
        let compat = |uses: &[&str], permissions: &[&str]| {
            serde_json::json!({"inputs": {"androidLinked": {
                "uses": uses, "extensions": [], "permissions": permissions
            }}})
            .to_string()
        };
        let module = |permissions: &[&str]| Module {
            receipt: serde_json::json!({"androidPermissions": permissions}).to_string(),
            bytes: Vec::new(),
        };
        let calendar = "android.permission.WRITE_CALENDAR";
        assert_eq!(
            within_linked(&plan, None, None, &compat(&uses, &[])),
            Ok(())
        );
        assert_eq!(
            within_linked(
                &plan,
                Some(&module(&[calendar]).receipt),
                None,
                &compat(&uses, &[calendar])
            ),
            Ok(())
        );
        let error = within_linked(&plan, None, None, &compat(&uses[1..], &[])).unwrap_err();
        assert!(error.contains(uses[0]), "{error}");
        let error = within_linked(
            &plan,
            Some(&module(&[calendar]).receipt),
            None,
            &compat(&uses, &[]),
        )
        .unwrap_err();
        assert!(error.contains("WRITE_CALENDAR"), "{error}");
        // A binary that records no composition refuses nothing here.
        assert_eq!(
            within_linked(&plan, Some(&module(&[calendar]).receipt), None, "{}"),
            Ok(())
        );
        // A literal `$serde_json::private::RawValue` key ID must not disable `androidLinked`
        // or break module resolution, and corrupt compat/receipt JSON must be refused.
        let raw_id = "$serde_json::private::RawValue";
        let composite = format!("MLDSA65-Ed25519-SHA512:{}", "A".repeat(2644));
        let raw_key_compat = serde_json::json!({
            "inputs": {
                "executors": ["hermes", "native"],
                "rustMode": "off",
                "keys": { raw_id: &composite },
                "androidLinked": { "uses": [], "extensions": [], "permissions": [] }
            }
        })
        .to_string();
        let error = within_linked(&plan, None, None, &raw_key_compat).unwrap_err();
        assert!(error.contains(uses[0]), "{error}");
        let ts = resolve(
            &[
                ("typescript/app.module.json", b"{\"appId\":\"a\"}"),
                ("typescript/app.hbc", b"bytecode"),
            ],
            &raw_key_compat,
        )
        .unwrap()
        .unwrap();
        assert_eq!(ts.bytes, b"bytecode");
        assert!(within_linked(&plan, None, None, "{not json").is_err());
        assert!(within_linked(&plan, Some("{not json"), None, &compat(&uses, &[])).is_err());
    }

    #[test]
    fn production_ceiling_refuses_undeclared_plan_origin() {
        let mut builder = exact_plan::builder::PlanBuilder::new(0, 0);
        builder.fetch(
            exact_plan::SourcesId(0),
            "GET",
            "https://api.example.com/items",
            "https://api.example.com",
            &[],
            &[],
            "",
            "",
            "",
        );
        let plan = builder.plan();
        let prod_allowed = r#"{"embedded":{"trust":"production"},"inputs":{"grantCeiling":"net.fetch https://api.example.com"}}"#;
        let prod_denied = r#"{"embedded":{"trust":"production"},"inputs":{"grantCeiling":"net.fetch https://other.example.com"}}"#;
        let dev_denied = r#"{"embedded":{"trust":"development"},"inputs":{"grantCeiling":"net.fetch https://other.example.com"}}"#;
        assert_eq!(within_ceiling(plan, prod_allowed), Ok(()));
        assert!(within_ceiling(plan, prod_denied).is_err());
        assert_eq!(within_ceiling(plan, dev_denied), Ok(()));
    }

    #[test]
    fn within_linked_enforces_fold_accents_on_desktop_and_android() {
        let fold = contract::compile("component App\n  view\n    text foldAccents(\"CALÉ\")\n")
            .unwrap()
            .encode();
        let plain = contract::compile("component App\n  view\n    text \"plain\"\n")
            .unwrap()
            .encode();
        let desktop_without = r#"{"inputs":{"platform":"linux","linked":["format"]}}"#;
        let desktop_with = r#"{"inputs":{"platform":"linux","linked":["format","fold_accents"]}}"#;
        let err = within_linked(&fold, None, None, desktop_without).unwrap_err();
        assert!(err.contains("fold_accents"), "{err}");
        assert_eq!(within_linked(&plain, None, None, desktop_without), Ok(()));
        assert_eq!(within_linked(&fold, None, None, desktop_with), Ok(()));

        let android_without =
            r#"{"inputs":{"androidLinked":{"uses":["format"],"extensions":[],"permissions":[]}}}"#;
        let android_with = r#"{"inputs":{"androidLinked":{"uses":["format","fold_accents"],"extensions":[],"permissions":[]}}}"#;
        let android_dev_without = r#"{"inputs":{"platform":"android","linked":["format","fold_accents"],"androidLinked":{"uses":["format"],"extensions":[],"permissions":[]}}}"#;
        let err = within_linked(&fold, None, None, android_without).unwrap_err();
        assert!(err.contains("fold_accents"), "{err}");
        assert_eq!(within_linked(&fold, None, None, android_with), Ok(()));
        assert!(!compat_links_fold_accents(desktop_without));
        assert!(compat_links_fold_accents(desktop_with));
        assert!(!compat_links_fold_accents(android_without));
        assert!(!compat_links_fold_accents(android_dev_without));
        assert!(compat_links_fold_accents(android_with));
    }

    #[test]
    fn within_linked_checks_declared_android_widget_plans() {
        let plain = contract::compile("component App\n  view\n    text \"plain\"\n")
            .unwrap()
            .encode();
        let compile_widget = |kind: &str, family: &str, expr: &str| {
            let manifest = contract::Manifest {
                json: serde_json::json!({
                    "widgets": [{
                        "kind": kind,
                        "component": "W",
                        "props": "WProps",
                        "refresh": "refreshW",
                        "families": [family],
                        "title": kind,
                        "description": kind,
                        "preview": { "label": "CALÉ" }
                    }]
                }),
                id: "test.delivery.widget".into(),
                name: "Widget".into(),
                declared: true,
            };
            let decl = manifest.widgets().unwrap().remove(0);
            let src = format!(
                "shape WProps\n  label: string\n\ncomponent W\n  props\n    label: string\n  view\n    text {expr}\n"
            );
            contract::snapshot::compile(&src, &decl).unwrap().encode()
        };
        let home_fold = compile_widget("home", "systemSmall", "foldAccents(label.toLowerCase())");
        let summary_lower = compile_widget("summary", "systemSmall", "label.toLowerCase()");
        let accessory_fold = compile_widget("accessory", "accessoryCircular", "foldAccents(label)");
        let reg = |kind: &str, family: &str| {
            serde_json::json!([{ "kind": kind, "families": [family] }])
                .to_string()
                .into_bytes()
        };
        let compat = |uses: &[&str], widgets: Option<serde_json::Value>| {
            let mut inputs = serde_json::json!({
                "androidLinked": { "uses": uses, "extensions": [], "permissions": [] }
            });
            if let Some(widgets) = widgets {
                inputs["widgets"] = widgets;
            }
            serde_json::json!({ "inputs": inputs }).to_string()
        };
        let home_reg = reg("home", "systemSmall");
        let summary_reg = reg("summary", "systemSmall");
        let accessory_reg = reg("accessory", "accessoryCircular");
        let home_decl = serde_json::json!([{ "kind": "home", "families": ["systemSmall"] }]);

        // Refused without fold_accents whether declared in compat, plans/widgets.json, or both.
        for (files, compat_json) in [
            (
                vec![
                    ("plans/widgets.json", home_reg.as_slice()),
                    ("plans/home.plan", home_fold.as_slice()),
                ],
                compat(&["documents"], Some(home_decl.clone())),
            ),
            (
                vec![("plans/home.plan", home_fold.as_slice())],
                compat(&["documents"], Some(home_decl.clone())),
            ),
            (
                vec![
                    ("plans/widgets.json", home_reg.as_slice()),
                    ("plans/home.plan", home_fold.as_slice()),
                ],
                compat(&["documents"], None),
            ),
        ] {
            let (assets, names) = roster(&files);
            let err =
                within_linked(&plain, None, Some((&assets, &names)), &compat_json).unwrap_err();
            assert!(err.contains("fold_accents"), "{err}");
        }

        // Admitted when fold_accents is linked.
        let (assets, names) = roster(&[
            ("plans/widgets.json", home_reg.as_slice()),
            ("plans/home.plan", home_fold.as_slice()),
        ]);
        assert_eq!(
            within_linked(
                &plain,
                None,
                Some((&assets, &names)),
                &compat(&["documents", "fold_accents"], Some(home_decl.clone()))
            ),
            Ok(())
        );

        // Non-folding systemSmall widget using text_transform is admitted without text_transform.
        let (assets, names) = roster(&[
            ("plans/widgets.json", summary_reg.as_slice()),
            ("plans/summary.plan", summary_lower.as_slice()),
        ]);
        assert_eq!(
            within_linked(
                &plain,
                None,
                Some((&assets, &names)),
                &compat(
                    &["documents"],
                    Some(serde_json::json!([{ "kind": "summary", "families": ["systemSmall"] }]))
                )
            ),
            Ok(())
        );

        // iOS-only accessory widget calling foldAccents is admitted on Android.
        let (assets, names) = roster(&[
            ("plans/widgets.json", accessory_reg.as_slice()),
            ("plans/accessory.plan", accessory_fold.as_slice()),
        ]);
        assert_eq!(
            within_linked(
                &plain,
                None,
                Some((&assets, &names)),
                &compat(
                    &["documents"],
                    Some(
                        serde_json::json!([{ "kind": "accessory", "families": ["accessoryCircular"] }])
                    )
                )
            ),
            Ok(())
        );

        // Desktop cohorts ignore Android widget plans.
        let (assets, names) = roster(&[
            ("plans/widgets.json", home_reg.as_slice()),
            ("plans/home.plan", home_fold.as_slice()),
        ]);
        assert_eq!(
            within_linked(
                &plain,
                None,
                Some((&assets, &names)),
                r#"{"inputs":{"platform":"linux","linked":["format"]}}"#
            ),
            Ok(())
        );

        // Missing, wrong-entry, corrupt, invalid-kind, and missing-resolver cases are refused.
        let (empty_assets, empty_names) = roster(&[]);
        assert!(within_linked(
            &plain,
            None,
            Some((&empty_assets, &empty_names)),
            &compat(&["documents"], Some(home_decl.clone()))
        )
        .unwrap_err()
        .contains("plans/home.plan"));
        assert!(within_linked(
            &plain,
            None,
            None,
            &compat(&["documents"], Some(home_decl.clone()))
        )
        .is_err());
        let (wrong_assets, wrong_names) = roster(&[("plans/home.plan", plain.as_slice())]);
        assert!(within_linked(
            &plain,
            None,
            Some((&wrong_assets, &wrong_names)),
            &compat(&["documents", "fold_accents"], Some(home_decl))
        )
        .is_err());
        let (corrupt_reg, corrupt_names) = roster(&[("plans/widgets.json", b"{not json")]);
        assert!(within_linked(
            &plain,
            None,
            Some((&corrupt_reg, &corrupt_names)),
            &compat(&["documents"], None)
        )
        .is_err());
        let bad_kind = serde_json::json!([{ "kind": "../home", "families": ["systemSmall"] }]);
        assert!(within_linked(
            &plain,
            None,
            Some((&empty_assets, &empty_names)),
            &compat(&["documents"], Some(bad_kind))
        )
        .unwrap_err()
        .contains("invalid widget kind"));
    }
}
