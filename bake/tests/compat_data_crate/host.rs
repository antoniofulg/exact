use super::{current_host, edit, ok, sha256, Fixture, CRATES_IO, LINUX, UNSUMMED};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::process::Command;

/// Host `--features` / `--no-default-features` read via `CARGO_FEATURE_*` in
/// `build.rs` and replayed via `--host-features`; a build with or without
/// `--target`; rustflags that change `cfg` keeping the lock's digest, as
/// `EXACT_BAKE_WHOLE_LOCK=1` does; and the publisher's own rustflags and
/// directory changing nothing.
#[cfg(unix)]
#[test]
fn host_features_and_rustflags_drive_the_closure() {
    const NAME: &str = "host::host_features_and_rustflags_drive_the_closure";
    if let Some(app) = std::env::var_os("EXACT_TEST_APP") {
        let (app, out) = (Path::new(&app), std::env::var_os("OUT_DIR").unwrap());
        let plan = contract::compile("component App\n  view\n    text \"x\"\n").unwrap();
        let plan = contract::bake(plan, ()).unwrap().encode();
        fs::write(Path::new(&out).join("app.plan"), plan).unwrap();
        let manifest = contract::Manifest::read(app).unwrap();
        println!();
        let target = std::env::var("TARGET").unwrap();
        let compat = exact_bake::compatibility_id(app, "linux", &target, &manifest, None, false);
        let compat = compat.unwrap().to_json();
        fs::write(Path::new(&out).join("compat.json"), compat).unwrap();
        return;
    }
    let f = Fixture::new("host-features");
    f.write(
        "app/app.contract",
        "component App\n  view\n    text \"x\"\n",
    );
    f.vendor("itoa", "1.0.18", '1', "");
    f.vendor("cfgdep", "0.1.0", '2', "");
    f.vendor("cfgbld", "0.1.0", '6', "");
    f.vendor("basedep", "0.1.0", '3', "");
    f.vendor("unsummed", "0.1.0", '5', "");
    f.write("vendor/unsummed-0.1.0/.cargo-checksum.json", UNSUMMED);
    f.write(
        "app/Cargo.toml",
        "[workspace]\nmembers = [\"data\", \"linux\"]\nresolver = \"2\"\n",
    );
    f.krate(
        "app/data",
        "app-data",
        "0.1.0",
        "[features]\nbase = [\"dep:basedep\"]\nextra = [\"dep:itoa\"]\nunsum = [\"dep:unsummed\"]\n\
         [dependencies]\nbasedep = { version = \"*\", optional = true }\n\
         itoa = { version = \"*\", optional = true }\n\
         unsummed = { version = \"*\", optional = true }\n\
         [target.'cfg(with_codec)'.dependencies]\ncfgdep = \"*\"\n\
         [target.'cfg(with_codec)'.build-dependencies]\ncfgbld = \"*\"\n",
    );
    f.write("app/data/build.rs", "fn main() {}\n");
    let app = f.0.join("app");
    let exe = std::env::current_exe().unwrap();
    let test = format!("--exact {NAME} --nocapture");
    let run = format!("std::process::Command::new({exe:?}).args({test:?}.split(' '))");
    let bake = format!("{run}.env(\"EXACT_TEST_APP\", {app:?}).status().unwrap()");
    let script = format!("fn main() {{\n    assert!({bake}.success());\n}}\n");
    let host = app.join("linux");
    f.krate(
        "app/linux",
        "app-linux",
        "0.1.0",
        "[features]\ndefault = [\"base\"]\nbase = [\"app-data/base\"]\nextra = [\"app-data/extra\"]\nunsum = [\"app-data/unsum\"]\n\
         app-data = [\"app-data/extra\"]\n\
         [dependencies]\napp-data = { path = \"../data\" }\n",
    );
    fs::write(host.join("build.rs"), script).unwrap();
    f.cargo("app", &["generate-lockfile"]);
    let lock = app.join("Cargo.lock");
    let host_canon = host.canonicalize().unwrap();
    let host_triple = current_host();
    let cli = [
        "--platform",
        "linux",
        "--target",
        host_triple.as_str(),
        "--host",
        "app-linux",
    ];
    // The publisher's directory and rustflags do not reach the closure.
    let from_app = f.bake_in(&app, &cli, &[]);
    let from_parent = f.bake_in(&f.0, &cli, &[]);
    let from_tmp = f.bake_in(&std::env::temp_dir(), &cli, &[]);
    let flagged = [("RUSTFLAGS", Path::new("--cfg with_codec"))];
    assert_eq!(from_app, from_parent);
    assert_eq!(from_app, from_tmp);
    assert_eq!(from_app, f.bake_in(&app, &cli, &flagged));
    assert_eq!(
        from_app.1["dependencies"],
        json!([format!("basedep 0.1.0 {CRATES_IO}")])
    );
    assert!(from_app.1.get("hostFeatures").is_none());

    let build_host = |managed: bool,
                      explicit_target: bool,
                      extra_env: &[(&str, &str)],
                      cargo_args: &[&str]| {
        let mut cargo = Command::new(env!("CARGO"));
        cargo.current_dir(&app).args([
            "build",
            "--offline",
            "-p",
            "app-linux",
            "--message-format=json",
        ]);
        if explicit_target {
            cargo.args(["--target", host_triple.as_str()]);
        }
        cargo.args(cargo_args);
        for name in [
            "CARGO_TARGET_DIR",
            "CARGO_RESOLVER_LOCKFILE_PATH",
            "EXACT_BAKE_PACKAGE_DIR",
            "EXACT_BAKE_WHOLE_LOCK",
        ] {
            cargo.env_remove(name);
        }
        if managed {
            cargo.env("EXACT_BAKE_PACKAGE_DIR", &host_canon);
        }
        cargo.env("EXACT_APP_LOCK", &lock);
        cargo.env("EXACT_ASSET_ROOTS", "");
        cargo.env("EXACT_BACKEND_SELECTION", "absent");
        for &(k, v) in extra_env {
            cargo.env(k, v);
        }
        let messages = ok(&mut cargo);
        let ran =
            |line: &&str| line.contains("\"build-script-executed\"") && line.contains("app-linux");
        let line: Value = serde_json::from_str(messages.lines().find(ran).unwrap()).unwrap();
        let out = Path::new(line["out_dir"].as_str().unwrap());
        let compat: Value =
            serde_json::from_str(&fs::read_to_string(out.join("compat.json")).unwrap()).unwrap();
        (
            compat["id"].as_str().unwrap().to_string(),
            compat["inputs"]["dataCrate"].clone(),
        )
    };
    let built_default = build_host(true, true, &[], &[]);
    assert_eq!(built_default.1, from_app.1);

    // Without `--target` (as non-GPU `build-linux.mjs` builds) Cargo builds the
    // same graph: rustflags, which then reach host units too, are none here.
    assert_eq!(build_host(true, false, &[], &[]), built_default);
    // Rustflags that leave `cfg` alone, or that change `cfg` without altering
    // Cargo's resolved tree (Apple deployment targets, Windows static CRT),
    // keep the closure; ones that alter the resolved tree (target or host
    // `[build-dependencies]`) keep the whole lock and say so.
    let config = app.join(".cargo/config.toml");
    f.write(
        "app/.cargo/config.toml",
        "[build]\nrustflags = [\"-C\", \"debuginfo=1\"]\n",
    );
    assert_eq!(build_host(true, true, &[], &[]), built_default);
    for benign in [
        "--cfg=exact_apple_deployment_targets=\"15.0:18.0::\"",
        "-Ctarget-feature=+crt-static",
    ] {
        fs::write(&config, format!("[build]\nrustflags = [{benign:?}]\n")).unwrap();
        for explicit_target in [true, false] {
            assert_eq!(
                build_host(true, explicit_target, &[], &[]),
                built_default,
                "benign flag {benign} (explicit_target={explicit_target}) should keep closure"
            );
        }
    }
    fs::write(
        &config,
        "[build]\nrustflags = [\"--cfg\", \"with_codec\"]\n",
    )
    .unwrap();
    let cli_whole = [
        "--platform",
        "linux",
        "--target",
        host_triple.as_str(),
        "--host",
        "app-linux",
        "--whole-lock",
    ];
    let replayed_whole = f.bake_in(&std::env::temp_dir(), &cli_whole, &[]).1;
    assert_eq!(replayed_whole["lockfile"], sha256(&lock));
    for explicit_target in [true, false] {
        assert_eq!(
            build_host(true, explicit_target, &[], &[]).1,
            replayed_whole
        );
    }
    let rustflags = [("RUSTFLAGS", "--cfg with_codec")];
    fs::remove_file(&config).unwrap();
    assert_eq!(build_host(true, true, &rustflags, &[]).1, replayed_whole);
    assert_eq!(build_host(true, true, &[], &[]), built_default);

    // `EXACT_BAKE_WHOLE_LOCK=1` (used when a compiled unit's dep-info reads `Cargo.lock`)
    // forces `lockfile` + `wholeLock: true` on a managed build and matches `--whole-lock`.
    let forced_whole = build_host(true, true, &[("EXACT_BAKE_WHOLE_LOCK", "1")], &[]);
    assert_eq!(forced_whole.1["lockfile"], sha256(&lock));
    assert_eq!(forced_whole.1["wholeLock"], json!(true));
    assert!(forced_whole.1.get("resolve").is_none());

    // Required dep `app-data` sharing a name with feature `app-data = ["app-data/extra"]`:
    // `--no-default-features --features base` (`base = ["app-data/base"]`) must NOT
    // activate `app-data` or pull in `itoa`.
    let built_base_only = build_host(
        true,
        true,
        &[],
        &["--no-default-features", "--features", "base"],
    );
    assert_eq!(built_base_only.1["hostFeatures"], json!(["base"]));
    assert_eq!(
        built_base_only.1["dependencies"],
        from_app.1["dependencies"]
    );
    let cli_base = [
        "--platform",
        "linux",
        "--target",
        host_triple.as_str(),
        "--host",
        "app-linux",
        "--host-features",
        "base",
    ];
    assert_eq!(
        f.bake_in(&std::env::temp_dir(), &cli_base, &[]).1,
        built_base_only.1
    );

    let built_extra = build_host(true, true, &[], &["--features", "extra"]);
    assert_ne!(built_extra.0, built_default.0);
    assert_eq!(
        built_extra.1["hostFeatures"],
        json!(["base", "default", "extra"])
    );
    assert_eq!(
        built_extra.1["dependencies"],
        json!([
            format!("basedep 0.1.0 {CRATES_IO}"),
            format!("itoa 1.0.18 {CRATES_IO}"),
        ])
    );
    let cli_extra = [
        "--platform",
        "linux",
        "--target",
        host_triple.as_str(),
        "--host",
        "app-linux",
        "--host-features",
        "base,default,extra",
    ];
    assert_eq!(
        f.bake_in(&std::env::temp_dir(), &cli_extra, &[]).1,
        built_extra.1
    );

    // Fallback receipt preserves `hostFeatures` so publisher replay reproduces
    // `lockfile` rather than replaying defaults and computing `resolve`.
    let built_unsum = build_host(true, true, &[], &["--features", "unsum"]);
    assert_eq!(built_unsum.1["lockfile"], sha256(&lock));
    assert!(built_unsum.1.get("resolve").is_none());
    assert!(built_unsum.1.get("wholeLock").is_none());
    assert_eq!(built_unsum.1["buildHost"], host_triple);
    assert_eq!(
        built_unsum.1["hostFeatures"],
        json!(["base", "default", "unsum"])
    );
    let cli_unsum = [
        "--platform",
        "linux",
        "--target",
        host_triple.as_str(),
        "--host",
        "app-linux",
        "--host-features",
        "base,default,unsum",
    ];
    assert_eq!(
        f.bake_in(&std::env::temp_dir(), &cli_unsum, &[]).1,
        built_unsum.1
    );
    // Plain unmanaged `cargo build -p app-linux` records `wholeLock: true` and
    // matches `exact-bake compat --whole-lock` without changing any file.
    let direct_default = build_host(false, true, &[], &[]);
    assert_eq!(direct_default.1["lockfile"], sha256(&lock));
    assert_eq!(direct_default.1["wholeLock"], json!(true));
    assert!(direct_default.1.get("buildHost").is_none());
    assert_eq!(replayed_whole, direct_default.1);
    assert_eq!(forced_whole.1, direct_default.1);
    let direct_unsum = build_host(false, true, &[], &["--features", "unsum"]);
    assert_eq!(direct_unsum.1["wholeLock"], json!(true));
    assert_eq!(
        f.bake_in(
            &std::env::temp_dir(),
            &[
                "--platform",
                "linux",
                "--target",
                host_triple.as_str(),
                "--host",
                "app-linux",
                "--host-features",
                "base,default,unsum",
                "--whole-lock",
            ],
            &[]
        )
        .1,
        direct_unsum.1
    );

    let built_no_default = build_host(true, true, &[], &["--no-default-features"]);
    assert_ne!(built_no_default.0, built_default.0);
    assert_eq!(built_no_default.1["hostFeatures"], json!([]));
    assert_eq!(built_no_default.1["dependencies"], json!([]));
    let cli_none = [
        "--platform",
        "linux",
        "--target",
        host_triple.as_str(),
        "--host",
        "app-linux",
        "--host-features",
        "",
    ];
    assert_eq!(
        f.bake_in(&std::env::temp_dir(), &cli_none, &[]).1,
        built_no_default.1
    );

    // Direct `cargo build -p app-linux --features app-data/extra` enables a
    // dependency feature Cargo does not expose via `CARGO_FEATURE_*`; it falls
    // back to `lockfile` so upgrading `itoa` moves the binary's ID.
    let dep_feat_before = build_host(false, true, &[], &["--features", "app-data/extra"]);
    assert_eq!(dep_feat_before.1["lockfile"], sha256(&lock));
    assert!(dep_feat_before.1.get("resolve").is_none());

    // Updating `itoa` moves the `--features extra` managed build, its
    // `--host-features` recomputation, and the direct `--features app-data/extra`
    // build, while leaving the default managed build untouched.
    f.vendor("itoa", "1.0.19", '4', "");
    f.cargo("app", &["update", "-p", "itoa"]);
    assert_eq!(build_host(true, true, &[], &[]), built_default);
    let updated_extra = build_host(true, true, &[], &["--features", "extra"]);
    assert_ne!(updated_extra.0, built_extra.0);
    assert!(updated_extra.1["dependencies"]
        .to_string()
        .contains("itoa 1.0.19"));
    assert_eq!(
        f.bake_in(&std::env::temp_dir(), &cli_extra, &[]).1,
        updated_extra.1
    );
    let dep_feat_after = build_host(false, true, &[], &["--features", "app-data/extra"]);
    assert_eq!(dep_feat_after.1["lockfile"], sha256(&lock));
    assert_eq!(dep_feat_after.1["wholeLock"], json!(true));
    assert_ne!(dep_feat_after.0, dep_feat_before.0);
}

/// Captured `app/Cargo.lock` matching `.exact/shells/Cargo.lock` uses the
/// resolved closure (ignoring unused workspace members), while diverged locks
/// and `CARGO_RESOLVER_LOCKFILE_PATH` still keep `[patch]` path crates with
/// `--locked`.
#[test]
fn captured_lock_and_override_keep_patched_path_crates() {
    let f = Fixture::new("captured-patch");
    f.vendor("helper", "0.1.0", '1', "");
    f.vendor("tool", "0.1.0", '4', "");
    f.krate("patched-helper", "helper", "0.1.0", "");
    f.write("patched-helper/src/lib.rs", "pub fn val() -> u32 { 1 }\n");
    f.write(
        "app/.exact/shells/Cargo.toml",
        "[workspace]\nmembers = [\"linux\", \"unused\", \"../../data\"]\nresolver = \"2\"\n\
         [patch.crates-io]\nhelper = { path = \"../../../patched-helper\" }\n",
    );
    f.krate(
        "app/.exact/shells/unused",
        "unused",
        "0.1.0",
        "[dependencies]\ntool = \"*\"\n",
    );
    f.krate(
        "app/data",
        "app-data",
        "0.1.0",
        "workspace = \"../.exact/shells\"\n[dependencies]\nhelper = \"0.1.0\"\n",
    );
    f.krate(
        "app/.exact/shells/linux",
        "app-linux",
        "0.1.0",
        "[dependencies]\napp-data = { path = \"../../../data\" }\n",
    );
    f.cargo("app/.exact/shells", &["generate-lockfile"]);
    let shells_lock = f.0.join("app/.exact/shells/Cargo.lock");
    let captured_lock = f.0.join("app/Cargo.lock");
    fs::copy(&shells_lock, &captured_lock).unwrap();
    let args = [
        "--platform",
        "linux",
        "--target",
        LINUX,
        "--build-host",
        LINUX,
        "--host",
        "app-linux",
    ];
    let (id1, dc1) = f.bake_args(&args, &[]);
    assert!(dc1["resolve"].is_string() && dc1.get("lockfile").is_none());
    assert!(dc1["crates"]["helper"].is_string());
    // Updating an unused workspace tool in both locks keeps the id unchanged.
    f.vendor("tool", "0.2.0", '5', "");
    f.cargo("app/.exact/shells", &["update", "-p", "tool"]);
    fs::copy(&shells_lock, &captured_lock).unwrap();
    assert_eq!(f.bake_args(&args, &[]), (id1.clone(), dc1.clone()));
    // Pointing `CARGO_RESOLVER_LOCKFILE_PATH` at that same lock matches unset.
    assert_eq!(
        f.bake_args(
            &args,
            &[("CARGO_RESOLVER_LOCKFILE_PATH", shells_lock.as_path())]
        ),
        (id1.clone(), dc1.clone())
    );
    f.write("patched-helper/src/lib.rs", "pub fn val() -> u32 { 2 }\n");
    let (id2, dc2) = f.bake_args(&args, &[]);
    assert_ne!(id2, id1);
    assert_ne!(dc2["crates"]["helper"], dc1["crates"]["helper"]);
    // Diverging `app/Cargo.lock` from `.exact/shells/Cargo.lock` falls back while keeping `crates`.
    edit(&captured_lock, "# This", "# Diverged.\n# This");
    let (_, div_dc) = f.bake_args(&args, &[]);
    assert_eq!(div_dc["lockfile"], sha256(&captured_lock));
    assert!(div_dc["crates"]["helper"].is_string());

    // With `app/Cargo.lock` and `.exact/shells/Cargo.lock` absent and
    // `CARGO_RESOLVER_LOCKFILE_PATH` pointing to an existing lockfile, `[patch]`
    // path crates still resolve with `--locked`.
    let ext_lock = f.0.join("override/Cargo.lock");
    fs::create_dir_all(ext_lock.parent().unwrap()).unwrap();
    fs::copy(&shells_lock, &ext_lock).unwrap();
    fs::remove_file(&captured_lock).unwrap();
    fs::remove_file(&shells_lock).unwrap();
    let env = [("CARGO_RESOLVER_LOCKFILE_PATH", ext_lock.as_path())];
    let (ov1, ov_dc1) = f.bake_args(&args, &env);
    assert!(ov_dc1["crates"]["helper"].is_string());
    f.write("patched-helper/src/lib.rs", "pub fn val() -> u32 { 3 }\n");
    let (ov2, _) = f.bake_args(&args, &env);
    assert_ne!(ov2, ov1);
    assert!(!shells_lock.exists());
}

/// Excluded data crates keep `[patch.crates-io]` path crates via the host
/// workspace's locked resolve without touching the excluded crate's own lock,
/// and `lhs/sub` never over-activates required or inactive target-gated deps.
#[test]
fn excluded_patch_and_cross_host_lhs_sub_feature_rules() {
    // 1. Excluded data crate + shared `.cargo/config.toml` patch.
    let f = Fixture::new("excluded-patch");
    f.vendor("helper", "0.1.0", '1', "");
    f.krate("patched-helper", "helper", "0.1.0", "");
    f.write("patched-helper/src/lib.rs", "pub fn val() -> u32 { 1 }\n");
    let cfg = format!(
        "{}[patch.crates-io]\nhelper = {{ path = {:?} }}\n",
        fs::read_to_string(f.0.join(".cargo/config.toml")).unwrap(),
        f.0.join("patched-helper")
    );
    f.write(".cargo/config.toml", &cfg);
    f.write(
        "app/Cargo.toml",
        "[workspace]\nmembers = [\"linux\"]\nexclude = [\"data\"]\nresolver = \"2\"\n",
    );
    f.krate(
        "app/data",
        "app-data",
        "0.1.0",
        "[workspace]\n[dependencies]\nhelper = \"0.1.0\"\n",
    );
    f.krate(
        "app/linux",
        "app-linux",
        "0.1.0",
        "[dependencies]\napp-data = { path = \"../data\" }\n",
    );
    f.cargo("app", &["generate-lockfile"]);
    let own_lock = f.0.join("app/data/Cargo.lock");
    fs::write(&own_lock, "version = 4\n").unwrap();
    let (id1, dc1) = f.bake(&[]);
    assert!(dc1["crates"]["helper"].is_string());
    assert_eq!(fs::read_to_string(&own_lock).unwrap(), "version = 4\n");
    f.write("patched-helper/src/lib.rs", "pub fn val() -> u32 { 2 }\n");
    let (id2, dc2) = f.bake(&[]);
    assert_ne!(id2, id1);
    assert_ne!(dc2["crates"]["helper"], dc1["crates"]["helper"]);

    // 2. Cross-host `lhs/sub` rules: target-gated optional dep inactive on buildHost,
    // required dep sharing name with feature on host dep and on target `app-data`.
    let g = Fixture::new("lhs-sub");
    g.vendor("win-opt", "0.1.0", '1', "[features]\nf = []\n");
    g.vendor("foo", "0.1.0", '2', "[features]\nbar = []\n");
    g.vendor("extra-dep", "0.1.0", '3', "");
    g.vendor(
        "bhost-target-opt",
        "0.1.0",
        '4',
        "[target.'cfg(windows)'.dependencies]\nwin-opt = { version = \"0.1.0\", optional = true }\n\
         [features]\ndefault = [\"net\"]\nnet = [\"win-opt/f\"]\n",
    );
    g.vendor(
        "bhost-nonopt",
        "0.1.0",
        '5',
        "[dependencies]\nfoo = \"0.1.0\"\nextra-dep = { version = \"0.1.0\", optional = true }\n\
         [features]\ndefault = [\"a\"]\na = [\"foo/bar\"]\nfoo = [\"dep:extra-dep\"]\n",
    );
    g.write(
        "app/Cargo.toml",
        "[workspace]\nmembers = [\"data\", \"linux\"]\nresolver = \"2\"\n",
    );
    g.krate(
        "app/data",
        "app-data",
        "0.1.0",
        "[dependencies]\nfoo = \"0.1.0\"\n\
         [build-dependencies]\nbhost-target-opt = \"0.1.0\"\nbhost-nonopt = \"0.1.0\"\nwin-opt = \"0.1.0\"\n\
         [features]\ndefault = [\"a\"]\na = [\"foo/bar\"]\nfoo = [\"win-opt/f\"]\n",
    );
    g.write("app/data/build.rs", "fn main() {}\n");
    g.krate(
        "app/linux",
        "app-linux",
        "0.1.0",
        "[dependencies]\napp-data = { path = \"../data\" }\n",
    );
    g.cargo("app", &["generate-lockfile"]);
    let (lin_id, lin_dc) = g.bake(&[]);
    let (mac_id, mac_dc) = g.bake_args(
        &[
            "--platform",
            "linux",
            "--target",
            LINUX,
            "--build-host",
            "aarch64-apple-darwin",
        ],
        &[],
    );
    assert!(lin_dc["resolve"].is_string() && mac_dc["resolve"].is_string());
    assert_eq!(mac_dc["dependencies"], lin_dc["dependencies"]);
    assert_eq!(mac_dc["resolve"], lin_dc["resolve"]);
    assert_ne!(mac_id, lin_id); // `buildHost` differs, while `resolve` is identical.
    assert!(!lin_dc["dependencies"].to_string().contains("extra-dep"));
    // On a Windows build host, `bhost-target-opt`'s `win-opt/f` DOES activate `win-opt`.
    let (_, win_dc) = g.bake_args(
        &[
            "--platform",
            "linux",
            "--target",
            LINUX,
            "--build-host",
            "x86_64-pc-windows-msvc",
        ],
        &[],
    );
    assert!(win_dc["resolve"].is_string());
    assert_ne!(win_dc["resolve"], lin_dc["resolve"]);
}

/// A build-dependency shared with a target crate whose target-side cfg enables
/// extra features stays on the closure across build hosts (no fallback).
#[test]
fn shared_build_dep_deduped_under_target_keeps_the_closure() {
    let f = Fixture::new("shared-dedup");
    f.write(
        "app/Cargo.toml",
        "[workspace]\nmembers = [\"data\", \"linux\"]\nresolver = \"2\"\n",
    );
    f.vendor("leaf", "0.1.0", '1', "[features]\nextra = []\n");
    f.vendor("mid", "0.1.0", '2', "[dependencies]\nleaf = \"0.1.0\"\n");
    f.vendor(
        "a-target",
        "0.1.0",
        '3',
        "[dependencies]\nmid = \"0.1.0\"\n\
         [target.'cfg(windows)'.dependencies]\nleaf = { version = \"0.1.0\", features = [\"extra\"] }\n",
    );
    f.krate(
        "app/data",
        "app-data",
        "0.1.0",
        "[build-dependencies]\nmid = \"0.1.0\"\n",
    );
    f.write("app/data/build.rs", "fn main() {}\n");
    f.krate(
        "app/linux",
        "app-linux",
        "0.1.0",
        "[dependencies]\na-target = \"0.1.0\"\napp-data = { path = \"../data\" }\n",
    );
    f.cargo("app", &["generate-lockfile"]);
    for build_host in [LINUX, "aarch64-apple-darwin", "x86_64-pc-windows-msvc"] {
        let (_, dc) = f.bake_args(
            &[
                "--platform",
                "linux",
                "--target",
                LINUX,
                "--host",
                "app-linux",
                "--build-host",
                build_host,
            ],
            &[],
        );
        assert!(dc["resolve"].is_string(), "{build_host}: {dc}");
        assert!(dc.get("lockfile").is_none(), "{build_host}: {dc}");
        assert_eq!(dc["buildHost"], build_host);
        assert_eq!(
            dc["dependencies"],
            json!([
                format!("leaf 0.1.0 {CRATES_IO}"),
                format!("mid 0.1.0 {CRATES_IO}"),
            ])
        );
    }
}

/// An optional build-dependency only the build machine has can turn on a
/// target dependency: `opt/f` enables feature `opt` only where Cargo builds
/// `opt`, and `opt` enables `extra`. Another machine resolves it as the build
/// machine's Cargo does.
#[test]
fn a_build_machines_optional_build_dependency_can_reach_the_target() {
    let f = Fixture::new("host-gated");
    f.write(
        "app/Cargo.toml",
        "[workspace]\nmembers = [\"data\", \"linux\"]\nresolver = \"2\"\n",
    );
    f.vendor("opt", "0.1.0", '1', "[features]\nf = []\n");
    f.vendor("extra", "0.1.0", '2', "");
    f.krate(
        "app/data",
        "app-data",
        "0.1.0",
        "[dependencies]\nextra = { version = \"0.1.0\", optional = true }\n\
         [target.'cfg(target_os = \"macos\")'.build-dependencies]\n\
         opt = { version = \"0.1.0\", optional = true }\n\
         [features]\ndefault = [\"opt/f\"]\nopt = [\"dep:opt\", \"dep:extra\"]\n",
    );
    f.write("app/data/build.rs", "fn main() {}\n");
    f.krate(
        "app/linux",
        "app-linux",
        "0.1.0",
        "[dependencies]\napp-data = { path = \"../data\" }\n",
    );
    f.cargo("app", &["generate-lockfile"]);
    let built_on = |build_host| {
        let args = ["--platform", "linux", "--target", LINUX];
        f.bake_args(&[&args[..], &["--build-host", build_host]].concat(), &[])
            .1
    };
    assert_eq!(built_on(LINUX)["dependencies"], json!([]));
    let on_mac = built_on("aarch64-apple-darwin");
    assert_eq!(
        on_mac["dependencies"],
        json!([
            format!("extra 0.1.0 {CRATES_IO}"),
            format!("opt 0.1.0 {CRATES_IO}"),
        ])
    );
    assert_eq!(on_mac["buildHost"], "aarch64-apple-darwin");
}

/// Cross-host resolution disables `CARGO_BUILD_RUSTC_WRAPPER` and `[build]
/// rustc-wrapper` (e.g. `sccache`) via `RUSTC_WRAPPER=""`, and a cfg flag
/// affecting only `[build-dependencies]` still falls back when `target == host`.
#[cfg(unix)]
#[test]
fn cross_host_disables_rustc_wrapper_and_build_dep_cfg_flag_falls_back() {
    use std::os::unix::fs::PermissionsExt;

    let f = Fixture::new("wrapper-and-cfg");
    f.write(
        "app/Cargo.toml",
        "[workspace]\nmembers = [\"data\", \"linux\"]\nresolver = \"2\"\n",
    );
    f.vendor("opt", "0.1.0", '1', "[features]\nf = []\n");
    f.vendor("cfgbld", "0.1.0", '2', "");
    f.krate(
        "app/data",
        "app-data",
        "0.1.0",
        "[target.'cfg(target_os = \"macos\")'.build-dependencies]\nopt = \"0.1.0\"\n\
         [target.'cfg(only_build_cfg)'.build-dependencies]\ncfgbld = \"0.1.0\"\n",
    );
    f.write("app/data/build.rs", "fn main() {}\n");
    f.krate(
        "app/linux",
        "app-linux",
        "0.1.0",
        "[dependencies]\napp-data = { path = \"../data\" }\n",
    );
    f.cargo("app", &["generate-lockfile"]);

    let bad_wrapper = f.0.join("rustc-only-wrapper.sh");
    fs::write(
        &bad_wrapper,
        "#!/bin/sh\ncase \"$1\" in\n  *rustc) exec \"$@\" ;;\n  *) echo \"wrapper only accepts rustc, got $1\" >&2; exit 99 ;;\nesac\n",
    )
    .unwrap();
    let mut perms = fs::metadata(&bad_wrapper).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&bad_wrapper, perms).unwrap();

    // `CARGO_BUILD_RUSTC_WRAPPER` must not intercept `--build-host` wrapper calls.
    let (_, mac_dc) = f.bake_args(
        &[
            "--platform",
            "linux",
            "--target",
            LINUX,
            "--host",
            "app-linux",
            "--build-host",
            "aarch64-apple-darwin",
        ],
        &[("CARGO_BUILD_RUSTC_WRAPPER", bad_wrapper.as_path())],
    );
    assert!(mac_dc["resolve"].is_string(), "{mac_dc}");
    assert_eq!(
        mac_dc["dependencies"],
        json!([format!("opt 0.1.0 {CRATES_IO}")])
    );

    // `[build] rustc-wrapper` in config must also be disabled for cross-host calls.
    f.write(
        "app/.cargo/config.toml",
        &format!(
            "[build]\nrustc-wrapper = {:?}\n",
            bad_wrapper.display().to_string()
        ),
    );
    let (_, mac_cfg_dc) = f.bake_args(
        &[
            "--platform",
            "linux",
            "--target",
            LINUX,
            "--host",
            "app-linux",
            "--build-host",
            "aarch64-apple-darwin",
        ],
        &[],
    );
    assert_eq!(mac_cfg_dc, mac_dc);
    fs::remove_file(f.0.join("app/.cargo/config.toml")).unwrap();

    // Inside a managed build where `target == build_host`, a cfg flag that
    // alters ONLY `[build-dependencies]` still falls back to `wholeLock: true`,
    // while a benign cfg flag keeps the closure.
    let out = f.0.join("fake-out");
    fs::create_dir_all(&out).unwrap();
    let plan = contract::compile("component App\n  view\n    text \"x\"\n").unwrap();
    fs::write(
        out.join("app.plan"),
        contract::bake(plan, ()).unwrap().encode(),
    )
    .unwrap();
    let host_dir = f.0.join("app/linux").canonicalize().unwrap();
    let host_triple = current_host();
    let run_managed = |encoded_flags: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_exact-bake"));
        cmd.arg("compat")
            .arg(f.0.join("app"))
            .args([
                "--platform",
                "linux",
                "--target",
                host_triple.as_str(),
                "--host",
                "app-linux",
                "--json",
            ])
            .current_dir(f.0.join("app"))
            .env_remove("CARGO_RESOLVER_LOCKFILE_PATH")
            .env("OUT_DIR", &out)
            .env("CARGO_MANIFEST_DIR", &host_dir)
            .env("EXACT_BAKE_PACKAGE_DIR", &host_dir)
            .env("HOST", &host_triple)
            .env("CARGO_ENCODED_RUSTFLAGS", encoded_flags);
        let text = ok(&mut cmd);
        let parsed: Value = serde_json::from_str(&text[text.find('{').unwrap()..]).unwrap();
        parsed["inputs"]["dataCrate"].clone()
    };
    let benign = run_managed("--cfg=exact_apple_deployment_targets=\"15.0:18.0::\"");
    assert!(benign["resolve"].is_string() && benign.get("wholeLock").is_none());
    let bdep_cfg = run_managed("--cfg\x1fonly_build_cfg");
    assert_eq!(bdep_cfg["wholeLock"], json!(true));
    assert!(bdep_cfg["lockfile"].is_string() && bdep_cfg.get("resolve").is_none());
}

/// `[target.<triple>.<links>]` disables a build script and omits its
/// `[build-dependencies]` from `dataCrate`, and a data closure with no host
/// units omits `buildHost` from the hashed identity while keeping it as
/// top-level replay metadata.
#[test]
fn links_override_skips_disabled_build_deps_and_hostless_omits_hashed_build_host() {
    let f = Fixture::new("links-and-hostless");
    f.write(
        "app/Cargo.toml",
        "[workspace]\nmembers = [\"data\", \"linux\"]\nresolver = \"2\"\n",
    );
    f.vendor("gen", "1.0.0", '1', "");
    f.krate(
        "app/data",
        "app-data",
        "0.1.0",
        "links = \"custom-native\"\n[build-dependencies]\ngen = \"*\"\n",
    );
    f.write("app/data/build.rs", "fn main() {}\n");
    f.krate(
        "app/linux",
        "app-linux",
        "0.1.0",
        "[dependencies]\napp-data = { path = \"../data\" }\n",
    );
    f.cargo("app", &["generate-lockfile"]);

    let compat_json = |build_host: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_exact-bake"));
        cmd.arg("compat")
            .arg(f.0.join("app"))
            .args([
                "--platform",
                "linux",
                "--target",
                LINUX,
                "--host",
                "app-linux",
                "--build-host",
                build_host,
                "--json",
            ])
            .current_dir(f.0.join("app"))
            .env_remove("CARGO_RESOLVER_LOCKFILE_PATH");
        let text = ok(&mut cmd);
        serde_json::from_str::<Value>(&text).unwrap()
    };

    // Without override: `gen` is in dependencies and `buildHost` is hashed.
    let active_lin = compat_json(LINUX);
    let active_win = compat_json("x86_64-pc-windows-msvc");
    assert_eq!(
        active_lin["inputs"]["dataCrate"]["dependencies"],
        json!([format!("gen 1.0.0 {CRATES_IO}")])
    );
    assert_eq!(active_lin["inputs"]["dataCrate"]["buildHost"], LINUX);
    assert_eq!(active_lin["buildHost"], LINUX);
    assert_ne!(active_lin["id"], active_win["id"]);

    // With `[target.<triple>.custom-native]` override: `gen` is excluded,
    // updating `gen` leaves the id unchanged, and with no remaining host units
    // Linux and Windows build hosts produce the exact same id while keeping
    // top-level `buildHost` as replay metadata.
    f.write(
        "app/.cargo/config.toml",
        &format!("[target.{LINUX}.custom-native]\nrustc-link-lib = [\"custom\"]\n"),
    );
    let ov_lin = compat_json(LINUX);
    let ov_win = compat_json("x86_64-pc-windows-msvc");
    assert_eq!(ov_lin["inputs"]["dataCrate"]["dependencies"], json!([]));
    assert!(ov_lin["inputs"]["dataCrate"].get("buildHost").is_none());
    assert!(ov_win["inputs"]["dataCrate"].get("buildHost").is_none());
    assert_eq!(ov_lin["buildHost"], LINUX);
    assert_eq!(ov_win["buildHost"], "x86_64-pc-windows-msvc");
    assert_eq!(ov_lin["id"], ov_win["id"]);
    assert_ne!(ov_lin["id"], active_lin["id"]);

    // Updating `gen` from 1.0.0 to 1.1.0 must not move the id while overridden.
    f.vendor("gen", "1.1.0", '2', "");
    f.cargo("app", &["update", "-p", "gen"]);
    assert_eq!(compat_json(LINUX)["id"], ov_lin["id"]);

    // Removing the override restores `gen` and moves the id.
    fs::remove_file(f.0.join("app/.cargo/config.toml")).unwrap();
    let restored = compat_json(LINUX);
    assert_eq!(
        restored["inputs"]["dataCrate"]["dependencies"],
        json!([format!("gen 1.1.0 {CRATES_IO}")])
    );
    assert_ne!(restored["id"], ov_lin["id"]);
    assert_ne!(restored["id"], active_lin["id"]);

    // Plain constant-only data crate with no build script or dependencies:
    // Linux and Windows build hosts share one compatibility id and keep
    // `buildHost` only as top-level replay metadata.
    fs::remove_file(f.0.join("app/data/build.rs")).unwrap();
    f.krate("app/data", "app-data", "0.1.0", "");
    f.write("app/data/src/lib.rs", "pub const N: u32 = 42;\n");
    f.cargo("app", &["generate-lockfile"]);
    let plain_lin = compat_json(LINUX);
    let plain_win = compat_json("x86_64-pc-windows-msvc");
    assert!(plain_lin["inputs"]["dataCrate"]["resolve"].is_string());
    assert!(plain_lin["inputs"]["dataCrate"].get("buildHost").is_none());
    assert_eq!(plain_lin["buildHost"], LINUX);
    assert_eq!(plain_win["buildHost"], "x86_64-pc-windows-msvc");
    assert_eq!(plain_lin["id"], plain_win["id"]);
}

/// Recording and replaying `targetCfg` catches lock-only upgrades that make a
/// host dependency select on build-time target cfgs (`--cfg=with_codec`,
/// `-Cpanic=abort`), and a `cfg(not(…))`-gated host optional dependency under
/// `default` still records `wholeLock: true` when `selected_tree` returns `None`.
#[test]
fn target_cfg_replay_and_cfg_disabled_host_feature_fallback() {
    let f = Fixture::new("target-cfg-replay");
    f.write(
        "app/Cargo.toml",
        "[workspace]\nmembers = [\"data\", \"linux\"]\nresolver = \"2\"\n",
    );
    f.vendor("codec", "0.1.0", '1', "[features]\nfast = []\n");
    f.vendor("helper", "0.1.0", '2', "");
    f.vendor("opt", "0.1.0", '3', "[features]\nf = []\n");
    f.krate(
        "app/data",
        "app-data",
        "0.1.0",
        "[dependencies]\ncodec = \"*\"\n",
    );
    f.krate(
        "app/linux",
        "app-linux",
        "0.1.0",
        "[dependencies]\napp-data = { path = \"../data\" }\nhelper = \"*\"\n",
    );
    f.cargo("app", &["generate-lockfile"]);

    let out = f.0.join("fake-out");
    fs::create_dir_all(&out).unwrap();
    let plan = contract::compile("component App\n  view\n    text \"x\"\n").unwrap();
    fs::write(
        out.join("app.plan"),
        contract::bake(plan, ()).unwrap().encode(),
    )
    .unwrap();
    let host_dir = f.0.join("app/linux").canonicalize().unwrap();
    let host_triple = current_host();
    let managed = |encoded_flags: &str, extra_env: &[(&str, &str)]| -> Value {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_exact-bake"));
        cmd.arg("compat")
            .arg(f.0.join("app"))
            .args([
                "--platform",
                "linux",
                "--target",
                host_triple.as_str(),
                "--host",
                "app-linux",
                "--json",
            ])
            .current_dir(f.0.join("app"))
            .env_remove("CARGO_RESOLVER_LOCKFILE_PATH")
            .env("OUT_DIR", &out)
            .env("CARGO_MANIFEST_DIR", &host_dir)
            .env("EXACT_BAKE_PACKAGE_DIR", &host_dir)
            .env("HOST", &host_triple)
            .env("CARGO_ENCODED_RUSTFLAGS", encoded_flags);
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        let text = ok(&mut cmd);
        serde_json::from_str(&text[text.find('{').unwrap()..]).unwrap()
    };
    let replay = |extra_args: &[&str]| -> Value {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_exact-bake"));
        cmd.arg("compat")
            .arg(f.0.join("app"))
            .args([
                "--platform",
                "linux",
                "--target",
                host_triple.as_str(),
                "--host",
                "app-linux",
                "--json",
            ])
            .args(extra_args)
            .current_dir(f.0.join("app"))
            .env_remove("CARGO_RESOLVER_LOCKFILE_PATH");
        serde_json::from_str(&ok(&mut cmd)).unwrap()
    };

    // Part A: at lock v1, `--cfg=with_codec` leaves the tree unchanged, keeps
    // the closure, and records `targetCfg: { add: ["with_codec"] }`.
    let v1_built = managed("--cfg=with_codec", &[]);
    assert!(v1_built["inputs"]["dataCrate"]["resolve"].is_string());
    assert!(v1_built["inputs"]["dataCrate"].get("wholeLock").is_none());
    assert_eq!(v1_built["targetCfg"], json!({ "add": ["with_codec"] }));
    let cfg_json = v1_built["targetCfg"].to_string();
    let v1_replayed = replay(&[
        "--build-host",
        &host_triple,
        "--target-cfg",
        &cfg_json,
        "--links-overrides",
        "[]",
    ]);
    assert_eq!(
        v1_replayed["inputs"]["dataCrate"],
        v1_built["inputs"]["dataCrate"]
    );
    // Cross-host replay with `--target-cfg` also works cleanly.
    let v1_mac = replay(&[
        "--build-host",
        "aarch64-apple-darwin",
        "--target-cfg",
        &cfg_json,
        "--links-overrides",
        "[]",
    ]);
    assert_eq!(v1_mac["id"], v1_replayed["id"]);
    assert_eq!(v1_mac["targetCfg"], v1_built["targetCfg"]);

    // Lock-only upgrade: `helper 0.2.0` adds `[target.'cfg(with_codec)'.dependencies]`
    // enabling `codec/fast`. Unflagged replay misses it; replaying `--target-cfg`
    // switches to `wholeLock: true` and matches a v2 build under `--cfg=with_codec`.
    f.vendor(
        "helper",
        "0.2.0",
        '4',
        "[target.'cfg(with_codec)'.dependencies]\ncodec = { version = \"*\", features = [\"fast\"] }\n",
    );
    f.cargo("app", &["update", "-p", "helper"]);
    let v2_unflagged = replay(&["--build-host", &host_triple, "--links-overrides", "[]"]);
    assert_eq!(
        v2_unflagged["inputs"]["dataCrate"], v1_built["inputs"]["dataCrate"],
        "without --target-cfg, replay misses the cfg-gated host upgrade"
    );
    let v2_replayed = replay(&[
        "--build-host",
        &host_triple,
        "--target-cfg",
        &cfg_json,
        "--links-overrides",
        "[]",
    ]);
    let v2_built = managed("--cfg=with_codec", &[]);
    assert_eq!(v2_built["inputs"]["dataCrate"]["wholeLock"], json!(true));
    assert_eq!(v2_replayed["inputs"]["dataCrate"]["wholeLock"], json!(true));
    assert_eq!(
        v2_replayed["inputs"]["dataCrate"],
        v2_built["inputs"]["dataCrate"]
    );
    assert_ne!(v2_replayed["id"], v1_replayed["id"]);

    // `-Cpanic=abort` removes `panic="unwind"` and adds `panic="abort"`; a
    // `cfg(panic = "unwind")` dependency is caught on replay via `remove`.
    f.vendor(
        "helper",
        "0.3.0",
        '5',
        "[target.'cfg(panic = \"unwind\")'.dependencies]\ncodec = { version = \"*\", features = [\"fast\"] }\n",
    );
    let abort_v1 = managed("-Cpanic=abort", &[]);
    assert_eq!(
        abort_v1["targetCfg"],
        json!({ "add": ["panic=\"abort\""], "remove": ["panic=\"unwind\""] })
    );
    let abort_cfg = abort_v1["targetCfg"].to_string();
    let abort_v1_replayed = replay(&[
        "--build-host",
        &host_triple,
        "--target-cfg",
        &abort_cfg,
        "--links-overrides",
        "[]",
    ]);
    assert_eq!(
        abort_v1_replayed["inputs"]["dataCrate"],
        abort_v1["inputs"]["dataCrate"]
    );
    f.cargo("app", &["update", "-p", "helper"]);
    let abort_v2_replayed = replay(&[
        "--build-host",
        &host_triple,
        "--target-cfg",
        &abort_cfg,
        "--links-overrides",
        "[]",
    ]);
    let abort_v2_built = managed("-Cpanic=abort", &[]);
    assert_eq!(
        abort_v2_replayed["inputs"]["dataCrate"]["wholeLock"],
        json!(true)
    );
    assert_eq!(
        abort_v2_replayed["inputs"]["dataCrate"],
        abort_v2_built["inputs"]["dataCrate"]
    );
    assert_ne!(abort_v2_replayed["id"], abort_v1_replayed["id"]);

    // Part B: a `cfg(not(with_codec))`-gated optional host dependency activated
    // by `default = ["opt/f"]` leaves `CARGO_FEATURE_DEFAULT=1` alone under
    // `--cfg=with_codec`, making unflagged `selected_tree` return `None`.
    // `flags_change_tree_when_unselected` must still set `wholeLock: true` so
    // the publisher replays `--whole-lock` and matches the binary's `dataCrate`.
    f.krate(
        "app/linux",
        "app-linux",
        "0.1.0",
        "[features]\ndefault = [\"opt/f\"]\nopt = [\"dep:opt\", \"extra\"]\nextra = []\n\
         [dependencies]\napp-data = { path = \"../data\" }\n\
         [target.'cfg(not(with_codec))'.dependencies]\nopt = { version = \"*\", optional = true }\n",
    );
    f.cargo("app", &["generate-lockfile"]);
    let b1_built = managed("--cfg=with_codec", &[("CARGO_FEATURE_DEFAULT", "1")]);
    assert_eq!(b1_built["inputs"]["dataCrate"]["wholeLock"], json!(true));
    assert!(b1_built["inputs"]["dataCrate"]["lockfile"].is_string());
    assert!(b1_built["inputs"]["dataCrate"]
        .get("hostFeatures")
        .is_none());
    assert!(b1_built.get("targetCfg").is_none());
    let b1_replayed = replay(&["--whole-lock"]);
    assert_eq!(
        b1_replayed["inputs"]["dataCrate"],
        b1_built["inputs"]["dataCrate"]
    );
    // A benign flag when `selected_tree` fails identically does not force `wholeLock`.
    let benign_unclosed = managed(
        "--cfg=exact_apple_deployment_targets=\"15.0:18.0::\"",
        &[("CARGO_FEATURE_DEFAULT", "1")],
    );
    assert!(benign_unclosed["inputs"]["dataCrate"]
        .get("wholeLock")
        .is_none());
}

/// Machine-local `[target.<triple>.<links>]` overrides from `$CARGO_HOME` are
/// recorded in `linksOverrides` and replayed independently of the publisher's
/// `$CARGO_HOME`, while project `.cargo/config.toml` (including nested
/// `include` files) stays live from the source tree.
#[test]
fn machine_local_links_overrides_and_config_include() {
    let f = Fixture::new("links-replay-include");
    f.write(
        "app/Cargo.toml",
        "[workspace]\nmembers = [\"data\", \"linux\"]\nresolver = \"2\"\n",
    );
    f.vendor("gen", "1.0.0", '1', "");
    f.krate(
        "app/data",
        "app-data",
        "0.1.0",
        "links = \"custom-native\"\n[build-dependencies]\ngen = \"*\"\n",
    );
    f.write("app/data/build.rs", "fn main() {}\n");
    f.krate(
        "app/linux",
        "app-linux",
        "0.1.0",
        "[dependencies]\napp-data = { path = \"../data\" }\n",
    );
    f.cargo("app", &["generate-lockfile"]);

    let builder_home = f.0.join("builder-cargo-home");
    let clean_home = f.0.join("clean-cargo-home");
    fs::create_dir_all(&builder_home).unwrap();
    fs::create_dir_all(&clean_home).unwrap();
    fs::write(
        builder_home.join("config.toml"),
        format!("[target.{LINUX}.custom-native]\nrustc-link-lib = [\"custom\"]\n"),
    )
    .unwrap();

    // Resolve the checkout's filesystem helper before overriding `CARGO_HOME`
    // so offline runs do not rebuild the helper against an empty Cargo home.
    let helper = exact_bake::bun()
        .get_envs()
        .find(|(name, _)| *name == "EXACT_FILESYSTEM_HELPER")
        .and_then(|(_, value)| value.map(std::ffi::OsStr::to_owned));
    let run = |cargo_home: &Path, extra_args: &[&str]| -> Value {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_exact-bake"));
        if let Some(helper) = &helper {
            cmd.env("EXACT_FILESYSTEM_HELPER", helper);
        }
        cmd.arg("compat")
            .arg(f.0.join("app"))
            .args([
                "--platform",
                "linux",
                "--target",
                LINUX,
                "--host",
                "app-linux",
                "--build-host",
                LINUX,
                "--json",
            ])
            .args(extra_args)
            .current_dir(f.0.join("app"))
            .env("CARGO_HOME", cargo_home)
            .env_remove("CARGO_RESOLVER_LOCKFILE_PATH");
        serde_json::from_str(&ok(&mut cmd)).unwrap()
    };

    // Builder has `$CARGO_HOME/config.toml` override; clean publisher replays it.
    let built_ov = run(&builder_home, &[]);
    assert_eq!(built_ov["inputs"]["dataCrate"]["dependencies"], json!([]));
    assert_eq!(
        built_ov["linksOverrides"],
        json!([format!("{LINUX}:custom-native")])
    );
    let ov_arg = built_ov["linksOverrides"].to_string();
    let replayed_ov = run(&clean_home, &["--links-overrides", &ov_arg]);
    assert_eq!(replayed_ov["id"], built_ov["id"]);
    assert_eq!(
        replayed_ov["inputs"]["dataCrate"],
        built_ov["inputs"]["dataCrate"]
    );
    let without_replay = run(&clean_home, &[]);
    assert_ne!(without_replay["id"], built_ov["id"]);

    // Symmetric: builder has clean `$CARGO_HOME`; polluted publisher ignores
    // its own `$CARGO_HOME` when replaying `--links-overrides []`.
    assert!(without_replay.get("linksOverrides").is_none());
    let polluted_replay = run(&builder_home, &["--links-overrides", "[]"]);
    assert_eq!(polluted_replay["id"], without_replay["id"]);
    assert_eq!(
        polluted_replay["inputs"]["dataCrate"],
        without_replay["inputs"]["dataCrate"]
    );

    // Project `.cargo/config.toml` using nested `include = ["links.toml"]` ->
    // `nested.toml`: Cargo honors it, the bake skips `gen`, does not record a
    // machine-local override, and upgrading `gen` leaves the id unchanged.
    f.write("app/.cargo/config.toml", "include = [\"links.toml\"]\n");
    f.write("app/.cargo/links.toml", "include = [\"nested.toml\"]\n");
    f.write(
        "app/.cargo/nested.toml",
        &format!("[target.{LINUX}.custom-native]\nrustc-link-lib = [\"custom\"]\n"),
    );
    let inc_ov = run(&clean_home, &["--links-overrides", "[]"]);
    assert_eq!(inc_ov["inputs"]["dataCrate"]["dependencies"], json!([]));
    assert!(inc_ov.get("linksOverrides").is_none());
    assert_eq!(inc_ov["id"], built_ov["id"]);
    f.vendor("gen", "1.1.0", '2', "");
    f.cargo("app", &["update", "-p", "gen"]);
    assert_eq!(
        run(&clean_home, &["--links-overrides", "[]"])["id"],
        inc_ov["id"]
    );
    // Creating a shadowing `.cargo/config` beside `config.toml` drops the
    // included override and moves the id.
    f.write("app/.cargo/config", "# shadows config.toml\n");
    let shadowed = run(&clean_home, &["--links-overrides", "[]"]);
    assert_eq!(
        shadowed["inputs"]["dataCrate"]["dependencies"],
        json!([format!("gen 1.1.0 {CRATES_IO}")])
    );
    assert_ne!(shadowed["id"], inc_ov["id"]);

    // Optional out-of-project `include` absent on the builder and present on
    // the publisher: `--links-overrides '[]'` must ignore the out-of-project
    // file (and any nested include it names) rather than loading it into
    // `linksOverrides` or dropping `gen`.
    fs::remove_file(f.0.join("app/.cargo/config")).unwrap();
    f.write(
        "app/.cargo/config.toml",
        "include = [{ path = \"../../machine-local.toml\", optional = true }]\n",
    );
    let builder_no_ext = run(&clean_home, &[]);
    assert_eq!(
        builder_no_ext["inputs"]["dataCrate"]["dependencies"],
        json!([format!("gen 1.1.0 {CRATES_IO}")])
    );
    assert!(builder_no_ext.get("linksOverrides").is_none());
    // Publisher has `machine-local.toml` (both with its own override and
    // including a project file) while replaying the builder's empty overrides.
    f.write(
        "machine-local.toml",
        &format!(
            "include = [\"app/.cargo/nested.toml\"]\n\
             [target.{LINUX}.custom-native]\nrustc-link-lib = [\"machine\"]\n"
        ),
    );
    let pub_replay_empty = run(&clean_home, &["--links-overrides", "[]"]);
    assert_eq!(
        pub_replay_empty["inputs"]["dataCrate"]["dependencies"],
        json!([format!("gen 1.1.0 {CRATES_IO}")])
    );
    assert!(pub_replay_empty.get("linksOverrides").is_none());
    assert_eq!(pub_replay_empty["id"], builder_no_ext["id"]);
    assert_eq!(
        pub_replay_empty["inputs"]["dataCrate"],
        builder_no_ext["inputs"]["dataCrate"]
    );
    // Symmetric: a builder WITH `machine-local.toml` records it as machine-local
    // in `linksOverrides`, and a clean publisher reproduces it via replay.
    let builder_with_ext = run(&clean_home, &[]);
    assert_eq!(
        builder_with_ext["inputs"]["dataCrate"]["dependencies"],
        json!([])
    );
    assert_eq!(
        builder_with_ext["linksOverrides"],
        json!([format!("{LINUX}:custom-native")])
    );
    let ext_ov_arg = builder_with_ext["linksOverrides"].to_string();
    fs::remove_file(f.0.join("machine-local.toml")).unwrap();
    let pub_replay_ext = run(&clean_home, &["--links-overrides", &ext_ov_arg]);
    assert_eq!(pub_replay_ext["id"], builder_with_ext["id"]);
    assert_eq!(
        pub_replay_ext["inputs"]["dataCrate"],
        builder_with_ext["inputs"]["dataCrate"]
    );
}

/// When the host package owns the workspace root and `[workspace]` sets
/// `default-members = ["unused"]`, `cargo tree -p <host>` still selects the
/// host crate instead of falling back to the whole lock.
#[test]
fn root_package_workspace_with_default_members_keeps_closure() {
    let f = Fixture::new("root-default-members");
    f.vendor("itoa", "1.0.18", '1', "");
    f.vendor("other", "1.0.0", '2', "");
    f.write(
        "app/Cargo.toml",
        "[workspace]\nmembers = [\".\", \"data\", \"unused\"]\ndefault-members = [\"unused\"]\nresolver = \"2\"\n\n\
         [package]\nname = \"app-linux\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [dependencies]\napp-data = { path = \"data\" }\n",
    );
    f.write("app/src/lib.rs", "pub fn host() {}\n");
    f.krate(
        "app/data",
        "app-data",
        "0.1.0",
        "[dependencies]\nitoa = \"*\"\n",
    );
    f.krate(
        "app/unused",
        "unused",
        "0.1.0",
        "[dependencies]\nother = \"*\"\n",
    );
    f.cargo("app", &["generate-lockfile"]);

    let (id_before, dc_before) = f.bake_args(
        &[
            "--platform",
            "linux",
            "--target",
            LINUX,
            "--host",
            "app-linux",
        ],
        &[],
    );
    assert!(
        dc_before["resolve"].is_string(),
        "expected closure, got {dc_before}"
    );
    assert_eq!(
        dc_before["dependencies"],
        json!([format!("itoa 1.0.18 {CRATES_IO}")])
    );
    assert!(dc_before.get("wholeLock").is_none());

    // Upgrading `unused`'s dependency must leave the host's id unchanged.
    f.vendor("other", "1.1.0", '3', "");
    f.cargo("app", &["update", "-p", "other"]);
    let (id_after, dc_after) = f.bake_args(
        &[
            "--platform",
            "linux",
            "--target",
            LINUX,
            "--host",
            "app-linux",
        ],
        &[],
    );
    assert_eq!(id_after, id_before);
    assert_eq!(dc_after, dc_before);
}
