//! `dataCrate` records the packages Cargo resolves beneath a data crate where
//! Cargo resolved against the lock the bake finds (LLP 1030.007 D3).
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "compat_data_crate/host.rs"]
mod host;

const LINUX: &str = "x86_64-unknown-linux-gnu";
/// `dependency_entry`'s digest of crates.io's source.
const CRATES_IO: &str = "c19b7c6f923b580a";
/// A vendored package's `.cargo-checksum.json` that gives the lock no checksum.
const UNSUMMED: &str = r#"{"files":{},"package":null}"#;

/// A temporary directory holding an app at `app/`, whose crates.io is the
/// directory source `vendor/`.
struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let pid = std::process::id();
        let f = Self(std::env::temp_dir().join(format!("exact-dc-{name}-{pid}")));
        let _ = fs::remove_dir_all(&f.0);
        f.write("app/app.json", r#"{"app":{"id":"com.exact.c","name":"C"}}"#);
        let source = format!("[source.v]\ndirectory = {:?}\n", f.0.join("vendor"));
        let config = format!("[source.crates-io]\nreplace-with = \"v\"\n{source}");
        f.write(".cargo/config.toml", &config);
        f
    }

    fn write(&self, rel: &str, body: &str) {
        let path = self.0.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    /// A crate at `rel`, with `more` after its `[package]` table's fields.
    fn krate(&self, rel: &str, name: &str, version: &str, more: &str) {
        self.write(&format!("{rel}/src/lib.rs"), "");
        let package = format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n");
        let manifest = format!("{package}edition = \"2021\"\n{more}");
        self.write(&format!("{rel}/Cargo.toml"), &manifest);
    }

    /// A crates.io package whose checksum is `digit` 64 times.
    fn vendor(&self, name: &str, version: &str, digit: char, more: &str) {
        let rel = format!("vendor/{name}-{version}");
        self.krate(&rel, name, version, more);
        let checksum = format!(r#"{{"files":{{}},"package":"{}"}}"#, sum(digit));
        self.write(&format!("{rel}/.cargo-checksum.json"), &checksum);
    }

    fn cargo(&self, rel: &str, args: &[&str]) {
        let mut cargo = Command::new(env!("CARGO"));
        cargo.args(args).arg("--offline");
        cargo.env_remove("CARGO_RESOLVER_LOCKFILE_PATH");
        ok(cargo.current_dir(self.0.join(rel)));
    }

    /// `exact-bake compat` of the app: its id and `dataCrate`.
    fn bake(&self, env: &[(&str, &Path)]) -> (String, Value) {
        self.bake_args(
            &[
                "--platform",
                "linux",
                "--target",
                LINUX,
                "--build-host",
                LINUX,
            ],
            env,
        )
    }

    /// `exact-bake compat` of the app with explicit CLI flags.
    fn bake_args(&self, extra: &[&str], env: &[(&str, &Path)]) -> (String, Value) {
        self.bake_in(&self.0, extra, env)
    }

    /// `exact-bake compat` invoked from `cwd` with explicit CLI flags.
    fn bake_in(&self, cwd: &Path, extra: &[&str], env: &[(&str, &Path)]) -> (String, Value) {
        let mut bake = Command::new(env!("CARGO_BIN_EXE_exact-bake"));
        bake.arg("compat")
            .arg(self.0.join("app"))
            .arg("--json")
            .args(extra);
        bake.current_dir(cwd);
        let bake = bake.env_remove("CARGO_RESOLVER_LOCKFILE_PATH");
        let compat: Value = serde_json::from_str(&ok(bake.envs(env.iter().copied()))).unwrap();
        let id = compat["id"].as_str().unwrap().to_string();
        (id, compat["inputs"]["dataCrate"].clone())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ok(command: &mut Command) -> String {
    let out = command.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    String::from_utf8(out.stdout).unwrap()
}

fn current_host() -> String {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let out = ok(Command::new(rustc).arg("-vV"));
    out.lines()
        .find_map(|line| line.strip_prefix("host:"))
        .unwrap()
        .trim()
        .to_string()
}

fn sum(digit: char) -> String {
    digit.to_string().repeat(64)
}

fn sha256(path: &Path) -> String {
    format!("{:x}", Sha256::digest(fs::read(path).unwrap()))
}

fn edit(path: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "{from}");
    fs::write(path, text.replacen(from, to, 1)).unwrap();
}

/// What the host compiles into the data crate for its target moves the id;
/// unreached packages, dev-deps, other targets, and unused workspace members
/// (even ones enabling `codec/fast`) neither move it nor mask a host-only
/// feature toggle.
#[test]
fn the_id_moves_with_the_closure_and_not_with_the_rest_of_the_lock() {
    let f = Fixture::new("closure");
    f.write(
        "app/app.json",
        r#"{"app":{"id":"com.exact.c","name":"C"},"deploy":{"store":{"linux":"0"}}}"#,
    );
    let members = "[workspace]\nmembers = [\"data\", \"linux\", \"unused\", \"widget\"]\n";
    f.write("app/Cargo.toml", &format!("{members}resolver = \"2\"\n"));
    for (name, digit) in "itoa win devonly unreached lin-bld mac-bld pm-dep nob-bld"
        .split(' ')
        .zip(['1', '2', '3', '4', '5', '0', 'f', 'e'])
    {
        f.vendor(name, "0.1.0", digit, "");
    }
    f.vendor("bld-codec", "0.1.0", '9', "[features]\nfast = []\n");
    f.vendor(
        "win-bld",
        "0.1.0",
        'a',
        "[dependencies]\nbld-codec = { version = \"*\", features = [\"fast\"] }\n",
    );
    f.vendor(
        "nob",
        "0.1.0",
        'b',
        "[build-dependencies]\nnob-bld = \"*\"\n",
    );
    f.vendor(
        "host-bld",
        "0.1.0",
        'c',
        "[dependencies]\nbld-codec = \"*\"\n",
    );
    f.vendor(
        "bld",
        "0.1.0",
        '8',
        "[dependencies]\nbld-codec = \"*\"\n\
         [target.'cfg(target_os = \"linux\")'.dependencies]\nlin-bld = \"*\"\n\
         [target.'cfg(target_os = \"macos\")'.dependencies]\nmac-bld = \"*\"\n",
    );
    f.vendor("codec", "0.1.0", '6', "[features]\nfast = []\n");
    f.vendor("host-dep", "0.1.0", 'd', "[dependencies]\ncodec = \"*\"\n");
    f.krate(
        "app/widget",
        "widget",
        "0.1.0",
        "[lib]\nproc-macro = true\n[dependencies]\npm-dep = \"*\"\n",
    );
    let linked = "[dependencies]\nitoa = \"*\"\ncodec = \"*\"\nnob = \"*\"\nwidget = { path = \"../widget\" }\n\
        [build-dependencies]\nbld = \"*\"\n\
        [target.'cfg(windows)'.build-dependencies]\nwin-bld = \"*\"\n";
    let rest =
        "[dev-dependencies]\ndevonly = \"*\"\n[target.'cfg(windows)'.dependencies]\nwin = \"*\"\n";
    f.krate("app/data", "app-data", "0.1.0", &format!("{linked}{rest}"));
    f.write("app/data/build.rs", "fn main() {}\n");
    let host = "[dependencies]\napp-data = { path = \"../data\" }\nhost-dep = \"*\"\n\
        helper = { path = \"../../helper\" }\n\
        [build-dependencies]\nhost-bld = \"*\"\n";
    f.krate("app/linux", "app-linux", "0.1.0", host);
    f.write("app/linux/build.rs", "fn main() {}\n");
    // An unrelated helper with inline `package = { ... }` and its own `[workspace]`
    // must not force a whole-lock fallback.
    f.write("helper/src/lib.rs", "");
    f.write(
        "helper/Cargo.toml",
        "package = { name = \"helper\", version = \"0.1.0\", edition = \"2021\" }\n[workspace]\n",
    );
    // An unused workspace member already enables `codec/fast` workspace-wide.
    let unused =
        "[dependencies]\nunreached = \"*\"\ncodec = { version = \"*\", features = [\"fast\"] }\n";
    f.krate("app/unused", "unused", "0.1.0", unused);
    f.cargo("app", &["generate-lockfile"]);
    let lock = f.0.join("app/Cargo.lock");
    let (mut id, base) = f.bake(&[]);
    let listed = [
        "bld",
        "bld-codec",
        "codec",
        "itoa",
        "lin-bld",
        "nob",
        "pm-dep",
    ]
    .map(|n| format!("{n} 0.1.0 {CRATES_IO}"));
    assert!(base["dependencies"] == json!(listed) && base.get("lockfile").is_none());
    assert_eq!(base["buildHost"], LINUX);
    // Omitting `--build-host` defaults to this machine's rustc host triple.
    let (_, cur_base) = f.bake_args(&["--platform", "linux", "--target", LINUX], &[]);
    assert_eq!(cur_base["buildHost"], current_host());
    // On a simulated Apple Silicon build host, `mac-bld` replaces `lin-bld`.
    let mac_args = [
        "--platform",
        "linux",
        "--target",
        LINUX,
        "--build-host",
        "aarch64-apple-darwin",
    ];
    let (mac_id, mac_base) = f.bake_args(&mac_args, &[]);
    let mac_listed = [
        "bld",
        "bld-codec",
        "codec",
        "itoa",
        "mac-bld",
        "nob",
        "pm-dep",
    ]
    .map(|n| format!("{n} 0.1.0 {CRATES_IO}"));
    assert_eq!(mac_base["dependencies"], json!(mac_listed));
    assert_eq!(mac_base["buildHost"], "aarch64-apple-darwin");
    assert_ne!(mac_id, id);
    // A member-local `[patch.crates-io]` inside `data/.cargo/config.toml` must
    // neither be loaded nor rewrite `app/Cargo.lock`, leaving subsequent locked
    // host resolves intact.
    f.krate("patched-itoa", "itoa", "0.1.0", "");
    f.write(
        "app/data/.cargo/config.toml",
        "[patch.crates-io]\nitoa = { path = \"../../patched-itoa\" }\n",
    );
    let lock_bytes_before = fs::read(&lock).unwrap();
    assert_eq!(f.bake(&[]), (id.clone(), base.clone()));
    assert_eq!(fs::read(&lock).unwrap(), lock_bytes_before);
    f.cargo("app", &["metadata", "--locked", "--format-version", "1"]);
    fs::remove_dir_all(f.0.join("app/data/.cargo")).unwrap();
    // `CARGO_TERM_COLOR=always` must not inject ANSI escapes or fall back to `lockfile`.
    assert_eq!(
        f.bake(&[("CARGO_TERM_COLOR", Path::new("always"))]),
        (id.clone(), base.clone())
    );
    // Inside a build script (`OUT_DIR` + `CARGO_MANIFEST_DIR`) for an external
    // crate outside `data`'s workspace, `host_package` falls back rather than
    // picking `app/linux`.
    let external = f.0.join("helper");
    let plan = contract::compile("component App\n  view\n    text \"x\"\n").unwrap();
    fs::write(
        external.join("app.plan"),
        contract::bake(plan, ()).unwrap().encode(),
    )
    .unwrap();
    let mut ext_cmd = Command::new(env!("CARGO_BIN_EXE_exact-bake"));
    ext_cmd
        .arg("compat")
        .arg(f.0.join("app"))
        .args(["--platform", "linux", "--target", LINUX, "--json"])
        .current_dir(&f.0)
        .env_remove("CARGO_RESOLVER_LOCKFILE_PATH")
        .env("OUT_DIR", &external)
        .env("CARGO_MANIFEST_DIR", &external)
        .env("EXACT_BAKE_PACKAGE_DIR", &external);
    let ext_out = ok(&mut ext_cmd);
    let ext_json: Value = serde_json::from_str(&ext_out[ext_out.find('{').unwrap()..]).unwrap();
    assert_eq!(ext_json["inputs"]["dataCrate"]["lockfile"], sha256(&lock));
    assert!(ext_json["inputs"]["dataCrate"].get("wholeLock").is_none());
    // Explicit `--host` matches auto-discovery; unknown `--host` falls back to `lockfile`.
    assert_eq!(
        f.bake_args(
            &[
                "--platform",
                "linux",
                "--target",
                LINUX,
                "--build-host",
                LINUX,
                "--host",
                "app-linux"
            ],
            &[]
        ),
        (id.clone(), base.clone())
    );
    assert_eq!(
        f.bake_args(
            &[
                "--platform",
                "linux",
                "--target",
                LINUX,
                "--host",
                "no-such-host"
            ],
            &[]
        )
        .1["lockfile"],
        sha256(&lock)
    );
    // Each change moves the lock, and the lock stays moved after the bake.
    let mut before = sha256(&lock);
    let mut same = |change: &dyn Fn()| {
        change();
        assert_ne!(sha256(&lock), before);
        assert_eq!(f.bake(&[]).0, id);
        assert_ne!(sha256(&lock), before);
        before = sha256(&lock);
    };
    for (name, digit) in [
        ("unreached", '7'),
        ("devonly", '8'),
        ("win", 'e'),
        ("nob-bld", '4'),
    ] {
        same(&|| {
            f.vendor(name, "0.2.0", digit, "");
            f.cargo("app", &["update", "-p", name]);
        });
    }
    // Windows-only `[build-dependencies]` (`win-bld`) and macOS-only host deps
    // (`mac-bld`, including one turning on `bld-codec/fast`) are not built on
    // Linux and must not move the Linux stream ID, while `--build-host
    // aarch64-apple-darwin` tracks both the package upgrade and the host feature.
    same(&|| {
        f.vendor(
            "win-bld",
            "0.2.0",
            '3',
            "[dependencies]\nbld-codec = { version = \"*\", features = [\"fast\"] }\n",
        );
        f.cargo("app", &["update", "-p", "win-bld"]);
    });
    let mac_before_upgrade = f.bake_args(&mac_args, &[]);
    assert_eq!(mac_before_upgrade.0, mac_id);
    same(&|| {
        f.vendor("mac-bld", "0.2.0", '6', "");
        f.cargo("app", &["update", "-p", "mac-bld"]);
    });
    let mac_after_upgrade = f.bake_args(&mac_args, &[]);
    assert_ne!(
        mac_after_upgrade.0, mac_id,
        "mac-bld upgrade moves macOS-built id"
    );
    same(&|| {
        f.vendor(
            "mac-bld",
            "0.2.0",
            '6',
            "[dependencies]\nbld-codec = { version = \"*\", features = [\"fast\"] }\n",
        );
        f.cargo("app", &["update", "-p", "mac-bld"]);
    });
    let mac_after_feat = f.bake_args(&mac_args, &[]);
    assert_eq!(
        mac_after_feat.1["dependencies"],
        mac_after_upgrade.1["dependencies"]
    );
    assert_ne!(
        mac_after_feat.1["resolve"], mac_after_upgrade.1["resolve"],
        "macOS-only host feature toggle moves macOS-built resolve"
    );
    same(&|| {
        f.vendor("unreached", "0.2.0", 'a', "");
        edit(&lock, &sum('7'), &sum('a'));
    });
    same(&|| edit(&lock, "# This", "# A comment.\n# This"));
    // On a Windows target, `win` IS compiled into the data crate and moves the Windows id.
    let win_args = [
        "--platform",
        "linux",
        "--target",
        "x86_64-pc-windows-msvc",
        "--build-host",
        LINUX,
    ];
    let (win_id, win_data) = f.bake_args(&win_args, &[]);
    assert!(win_data["dependencies"].to_string().contains("win 0.2.0"));
    f.vendor("win", "0.3.0", 'f', "");
    f.cargo("app", &["update", "-p", "win"]);
    assert_eq!(f.bake(&[]).0, id, "win update does not move linux id");
    assert_ne!(
        f.bake_args(&win_args, &[]).0,
        win_id,
        "win update moves windows id"
    );
    let mut moved = |label: &str, change: &dyn Fn()| {
        change();
        let (next, data) = f.bake(&[]);
        assert_ne!(next, id, "{label}");
        id = next;
        data
    };
    // Critical soundness check: `unused` already turns on `codec/fast` across the
    // workspace, yet upgrading host-only `host-dep` to turn on `codec/fast` MUST
    // move `resolve` and the id (and downgrading moves it back).
    let featured = moved("host-only toggle masked by unused member", &|| {
        f.vendor(
            "host-dep",
            "0.2.0",
            '5',
            "[dependencies]\ncodec = { version = \"*\", features = [\"fast\"] }\n",
        );
        f.cargo("app", &["update", "-p", "host-dep"]);
    });
    assert_eq!(featured["dependencies"], base["dependencies"]);
    assert_ne!(featured["resolve"], base["resolve"]);
    // `--target all` already sees `bld-codec/fast` via Windows-only `win-bld`,
    // yet upgrading `host-bld` to enable `bld-codec/fast` on Linux MUST move
    // `resolve` and the ID because Cargo now compiles `bld-codec` with `fast`.
    let host_featured = moved(
        "host build-dep enabling feature masked by --target all",
        &|| {
            f.vendor(
                "host-bld",
                "0.2.0",
                '7',
                "[dependencies]\nbld-codec = { version = \"*\", features = [\"fast\"] }\n",
            );
            f.cargo("app", &["update", "-p", "host-bld"]);
        },
    );
    assert_eq!(host_featured["dependencies"], base["dependencies"]);
    assert_ne!(host_featured["resolve"], featured["resolve"]);
    let checksum = moved("a linked checksum", &|| {
        f.vendor("itoa", "0.1.0", '9', "");
        edit(&lock, &sum('1'), &sum('9'));
    });
    assert_eq!(checksum["dependencies"], base["dependencies"]);
    for name in ["itoa", "lin-bld", "pm-dep"] {
        moved(name, &|| {
            f.vendor(name, "0.3.0", 'b', "");
            f.cargo("app", &["update", "-p", name]);
        });
    }
    let gained = moved("a gained dependency", &|| {
        f.vendor("gained", "0.1.0", 'c', "");
        f.vendor("itoa", "0.4.0", 'b', "[dependencies]\ngained = \"*\"\n");
        f.cargo("app", &["update", "-p", "itoa"]);
    });
    assert!(gained["dependencies"].to_string().contains("gained 0.1.0"));
    // Under feature resolver v1, build-dependencies unify with target features
    // per build-host OS, so `dataCrate` falls back to `lockfile`.
    edit(
        &f.0.join("app/Cargo.toml"),
        "resolver = \"2\"",
        "resolver = \"1\"",
    );
    let (_, v1) = f.bake(&[]);
    assert!(v1["lockfile"] == sha256(&lock) && v1.get("resolve").is_none());
    edit(
        &f.0.join("app/Cargo.toml"),
        "resolver = \"1\"",
        "resolver = \"2\"",
    );
    // A linked registry package without a checksum keeps the lock's digest.
    edit(&lock, &format!("checksum = \"{}\"\n", sum('c')), "");
    f.write("vendor/gained-0.1.0/.cargo-checksum.json", UNSUMMED);
    let (_, data) = f.bake(&[]);
    assert!(data["lockfile"] == sha256(&lock) && data.get("dependencies").is_none());
}

/// An edge between two listed versions, and the crate's inherited version.
/// Then, the data crate excluded from the host's workspace, the host's lock
/// still counts only through what the host links into it.
#[test]
fn the_id_moves_with_an_edge_or_the_crates_own_version() {
    let f = Fixture::new("edges");
    let members =
        "[workspace]\nmembers = [\"data\", \"linux\"]\nresolver = \"2\"\n[workspace.package]\n";
    f.write("app/Cargo.toml", &format!("{members}version = \"0.1.0\"\n"));
    f.vendor("leaf", "1.0.0", '1', "");
    f.vendor("leaf", "2.0.0", '2', "");
    f.vendor("pin", "0.1.0", '3', "[dependencies]\nleaf = \"1\"\n");
    f.vendor("reader", "0.1.0", '4', "[dependencies]\nleaf = \">=1\"\n");
    let deps = "[dependencies]\npin = \"*\"\nreader = \"*\"\nleaf = \"2\"\n";
    f.krate("app/data", "app-data", "0.1.0", deps);
    f.krate(
        "app/linux",
        "app-linux",
        "0.1.0",
        "[dependencies]\napp-data = { path = \"../data\" }\n",
    );
    let manifest = f.0.join("app/data/Cargo.toml");
    edit(&manifest, " = \"0.1.0\"", ".workspace = true");
    f.cargo("app", &["generate-lockfile"]);
    let (id, data) = f.bake(&[]);
    assert!(data.get("resolve").is_some());
    let reader = format!("checksum = \"{}\"\ndependencies = [\n \"leaf ", sum('4'));
    let lock = f.0.join("app/Cargo.lock");
    edit(&lock, &format!("{reader}2.0.0"), &format!("{reader}1.0.0"));
    let (switched, data_switched) = f.bake(&[]);
    assert_eq!(data_switched["dependencies"], data["dependencies"]);
    assert!(switched != id && data_switched["resolve"] != data["resolve"]);
    edit(&f.0.join("app/Cargo.toml"), "0.1.0", "0.2.0");
    // Stale lockfile: `exact-bake compat` passes `--locked` and refuses rather
    // than silently rewriting `Cargo.lock`.
    let stale_lock = fs::read(&lock).unwrap();
    let stale = Command::new(env!("CARGO_BIN_EXE_exact-bake"))
        .args(["compat"])
        .arg(f.0.join("app"))
        .args(["--platform", "linux", "--target", LINUX, "--json"])
        .current_dir(&f.0)
        .env_remove("CARGO_RESOLVER_LOCKFILE_PATH")
        .output()
        .unwrap();
    assert!(!stale.status.success());
    assert_eq!(fs::read(&lock).unwrap(), stale_lock);
    f.cargo("app", &["update", "-w"]);
    let (versioned, data_versioned) = f.bake(&[]);
    assert!(versioned != switched && data_versioned["tree"] == data["tree"]);
    // Cargo looks above an excluding workspace for a root; this crate is its
    // own, and the host's workspace still builds it from its lock.
    edit(
        &f.0.join("app/Cargo.toml"),
        "members = [\"data\", \"linux\"]",
        "members = [\"linux\"]\nexclude = [\"data\"]",
    );
    edit(&manifest, ".workspace = true", " = \"0.1.0\"\n[workspace]");
    f.cargo("app", &["update", "-w"]);
    let (excluded_id, excluded) = f.bake(&[]);
    assert_eq!(excluded["dependencies"], data["dependencies"]);
    assert!(excluded["resolve"].is_string() && excluded.get("lockfile").is_none());
    edit(&lock, "# This", "# A comment.\n# This");
    assert_eq!(f.bake(&[]), (excluded_id.clone(), excluded.clone()));
    // The host's build never reads the excluded crate's own lock, so the bake
    // neither writes one nor refuses a stale one.
    let own_lock = f.0.join("app/data/Cargo.lock");
    assert!(!own_lock.exists());
    fs::write(&own_lock, "version = 4\n").unwrap();
    f.cargo("app", &["metadata", "--locked", "--format-version", "1"]);
    assert_eq!(f.bake(&[]).1["resolve"], excluded["resolve"]);
    assert_eq!(fs::read_to_string(&own_lock).unwrap(), "version = 4\n");
    // Linked by no host crate, the excluded crate keeps the lock's digest.
    edit(
        &f.0.join("app/linux/Cargo.toml"),
        "app-data = { path = \"../data\" }\n",
        "",
    );
    f.cargo("app", &["update", "-w"]);
    assert_eq!(f.bake(&[]).1["lockfile"], sha256(&lock));
}

/// A path dependency on the workspace's root package, whose directory holds
/// the lock: the lock counts once, through `resolve` or `lockfile`.
#[test]
fn the_lock_in_a_path_crates_directory_counts_only_through_the_resolve() {
    let f = Fixture::new("root");
    let package = "[package]\nname = \"root\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
    let members = "[workspace]\nmembers = [\"data\", \"linux\"]\nresolver = \"2\"\n";
    f.write("app/Cargo.toml", &format!("{members}{package}"));
    f.write("app/src/lib.rs", "");
    f.vendor("itoa", "0.1.0", '1', "");
    f.vendor("unreached", "0.1.0", '2', "");
    let data = "[dependencies]\nroot = { path = \"..\" }\nitoa = \"*\"\n";
    f.krate("app/data", "app-data", "0.1.0", data);
    let host = "[dependencies]\napp-data = { path = \"../data\" }\nunreached = \"*\"\n";
    f.krate("app/linux", "app-linux", "0.1.0", host);
    f.cargo("app", &["generate-lockfile"]);
    let lock = f.0.join("app/Cargo.lock");
    let (id, data) = f.bake(&[]);
    assert!(data["resolve"].is_string() && data["crates"]["root"].is_string());
    edit(&lock, "# This", "# A comment.\n# This");
    assert_eq!(f.bake(&[]), (id.clone(), data.clone()));
    f.vendor("unreached", "0.2.0", '3', "");
    f.cargo("app", &["update", "-p", "unreached"]);
    assert_eq!(f.bake(&[]), (id, data));
    // Where the closure is not read, the lock's digest still counts it.
    let root_manifest = f.0.join("app/Cargo.toml");
    edit(&root_manifest, "resolver = \"2\"", "resolver = \"1\"");
    let (v1_id, v1) = f.bake(&[]);
    assert_eq!(v1["lockfile"], sha256(&lock));
    edit(&lock, "# A comment.\n", "");
    assert_ne!(f.bake(&[]).0, v1_id);
}

/// Cargo bakes again when the answer can change, and not otherwise: lock
/// capture, override, retargeted manifest link, first introduction of a
/// directory symlink over an ordinary member directory, nearer workspace
/// manifest, unread external manifests (escaped key, multiline string, nested
/// array), and missing checksum fallback + recovery.
#[cfg(unix)]
#[test]
fn cargo_bakes_again_when_the_picked_lock_or_a_linked_manifest_moves() {
    const NAME: &str = "cargo_bakes_again_when_the_picked_lock_or_a_linked_manifest_moves";
    if let Some(app) = std::env::var_os("EXACT_TEST_APP") {
        let (app, out) = (Path::new(&app), std::env::var_os("OUT_DIR").unwrap());
        let plan = contract::compile("component App\n  view\n    text \"x\"\n").unwrap();
        let plan = contract::bake(plan, ()).unwrap().encode();
        fs::write(Path::new(&out).join("app.plan"), plan).unwrap();
        let manifest = contract::Manifest::read(app).unwrap();
        // After libtest's `test … `, so that Cargo reads each line.
        println!();
        let target = std::env::var("TARGET").unwrap();
        let compat = exact_bake::compatibility_id(app, "linux", &target, &manifest, None, false);
        let compat = compat.unwrap().to_json();
        fs::write(Path::new(&out).join("compat.json"), compat).unwrap();
        return;
    }
    use std::os::unix::fs::symlink;
    let f = Fixture::new("cargo");
    let app = f.0.join("app");
    f.vendor("codec", "0.1.0", '1', "[features]\nfast = []\nwide = []\n");
    let ext = "[workspace]\nmembers = [\"a/lib\"]\n[workspace.dependencies]\ncodec = ";
    f.write("ext/Cargo.toml", &format!("{ext}\"*\"\n"));
    let lib = "[dependencies]\ncodec.workspace = true\n";
    f.krate("ext/a/lib", "lib", "0.1.0", lib);
    let members =
        "[workspace]\nmembers = [\"host\", \"../../data\", \"../../other\"]\nresolver = \"2\"\n";
    f.write("app/.exact/shells/Cargo.toml", members);
    let shell = "workspace = \"../.exact/shells\"\n[dependencies]\ncodec";
    // `extra` has no checksum; `x` links it without changing the lock.
    f.vendor("extra", "0.1.0", '2', "");
    f.write("vendor/extra-0.1.0/.cargo-checksum.json", UNSUMMED);
    let extra = "extra = { version = \"*\", optional = true }\n[dev-dependencies]\nextra = \"*\"\n";
    let lib = "lib = { path = \"../../ext/a/lib\" }";
    let data = format!("{shell} = \"*\"\n{lib}\n{extra}[features]\nx = [\"dep:extra\"]\n");
    f.krate("app/data", "app-data", "0.1.0", &data);
    let exe = std::env::current_exe().unwrap();
    let test = "--exact {NAME} --nocapture";
    let run = format!("std::process::Command::new({exe:?}).args({test:?}.split(' '))");
    let bake = format!("{run}.env(\"EXACT_TEST_APP\", {app:?}).status().unwrap()");
    let script = format!("fn main() {{\n    assert!({bake}.success());\n}}\n");
    let host = app.join(".exact/shells/host");
    let host_deps =
        "[dependencies]\napp-data = { path = \"../../../data\" }\nother = { path = \"../../../other\" }\n";
    f.krate("app/.exact/shells/host", "app-host", "0.1.0", host_deps);
    fs::write(host.join("build.rs"), script.replace("{NAME}", NAME)).unwrap();
    // `other`'s manifest links to a link to a file older than any build.
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    let dated = |name: &str, codec: &str| {
        let path = f.0.join(name);
        let package = "[package]\nname = \"other\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
        let data = "app-data = { path = \"../data\" }";
        fs::write(&path, format!("{package}{shell} = {codec}\n{data}\n")).unwrap();
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(old).unwrap();
        path
    };
    let plain = dated("plain.toml", "\"*\"");
    let fast = dated("fast.toml", "{ version = \"*\", features = [\"fast\"] }");
    let current = f.0.join("current");
    f.write("app/other/src/lib.rs", "");
    symlink(&plain, &current).unwrap();
    symlink(&current, app.join("other/Cargo.toml")).unwrap();
    f.cargo("app/.exact/shells", &["generate-lockfile"]);
    let shells = app.join(".exact/shells/Cargo.lock");
    let host_triple = current_host();
    let cli_args = [
        "--platform",
        "linux",
        "--target",
        host_triple.as_str(),
        "--host",
        "app-host",
    ];
    // When the bake last ran, and the build's `dataCrate`, which is the CLI's.
    let build = |env: &[(&str, &Path)]| {
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .current_dir(&host)
            .args(["build", "--offline", "--target", host_triple.as_str()]);
        let unset = "CARGO_TARGET_DIR CARGO_RESOLVER_LOCKFILE_PATH EXACT_BAKE_PACKAGE_DIR";
        for name in unset.split(' ').chain(["EXACT_APP_LOCK"]) {
            cargo.env_remove(name);
        }
        cargo.env("EXACT_ASSET_ROOTS", "");
        cargo.env("EXACT_BACKEND_SELECTION", "absent");
        cargo.arg("--message-format=json").envs(env.iter().copied());
        let messages = ok(&mut cargo);
        let ran = |line: &&str| line.contains("\"build-script-executed\"");
        let line: Value = serde_json::from_str(messages.lines().find(ran).unwrap()).unwrap();
        let out = Path::new(line["out_dir"].as_str().unwrap());
        // No watch broadens to a directory that holds the app.
        let stdout = fs::read_to_string(out.join("../run/stdout")).unwrap();
        for line in stdout.lines() {
            let watched = Path::new(line.strip_prefix("cargo:rerun-if-changed=").unwrap_or(""));
            assert!(!watched.is_dir() || !app.starts_with(watched), "{line}");
        }
        let compat = out.join("compat.json");
        let read: Value = serde_json::from_str(&fs::read_to_string(&compat).unwrap()).unwrap();
        let is_managed = env.iter().any(|(k, _)| *k == "EXACT_BAKE_PACKAGE_DIR");
        if is_managed {
            assert_eq!(read["inputs"]["dataCrate"], f.bake_args(&cli_args, env).1);
            // A builder records a manifest that decides the closure (Cargo's spelling).
            let other = fs::canonicalize(&app).unwrap().join("other/Cargo.toml");
            let has_other = stdout
                .lines()
                .filter_map(|l| l.strip_prefix("cargo:metadata=exact-compat-input="))
                .any(|p| {
                    let p = Path::new(p);
                    p.parent()
                        .and_then(|d| fs::canonicalize(d).ok())
                        .zip(p.file_name())
                        .is_some_and(|(d, name)| d.join(name) == other)
                });
            assert!(has_other || read["inputs"]["dataCrate"]["resolve"].is_null());
        }
        let when = fs::metadata(&compat).unwrap().modified().unwrap();
        (when, read["inputs"]["dataCrate"].clone())
    };
    let host = host.canonicalize().unwrap();
    let package = ("EXACT_BAKE_PACKAGE_DIR", host.as_path());
    let names = |lock, rev| {
        [
            package,
            ("EXACT_APP_LOCK", lock),
            ("EXACT_BAKE_INPUTS", rev),
        ]
    };
    let rev1 = Path::new("rev-1");
    let rev2 = Path::new("rev-2");
    let unchanged = "unchanged, the bake does not run";
    let (first, closure) = build(&names(&shells, rev1));
    assert!(closure.get("dependencies").is_some());
    assert_eq!(build(&names(&shells, rev1)).0, first, "{unchanged}");
    let kept = app.join("Cargo.lock");
    fs::copy(&shells, &kept).unwrap();
    // A captured `app/Cargo.lock` byte-identical to `.exact/shells/Cargo.lock` keeps the closure.
    assert_eq!(build(&names(&kept, rev1)).1, closure);
    // Once `app/Cargo.lock` diverges from `.exact/shells/Cargo.lock`, Cargo rebakes and falls back.
    edit(&kept, "# This", "# Diverged.\n# This");
    let (captured, whole) = build(&names(&kept, rev1));
    assert!(captured != first && whole["lockfile"] == sha256(&kept) && whole["resolve"].is_null());
    // Unmanaged direct builds fall back to `lockfile` and stay warm on ordinary paths.
    let direct_kept = [("EXACT_APP_LOCK", kept.as_path())];
    let warm = build(&direct_kept).0;
    assert_eq!(build(&direct_kept).0, warm, "{unchanged}");
    fs::remove_file(&kept).unwrap();
    let managed_shells = names(&shells, rev1);
    // Pointing `CARGO_RESOLVER_LOCKFILE_PATH` at the lock Cargo already uses keeps the closure
    // (reproducible by the publisher with the variable unset); a diverged override falls back.
    let same_override = [
        managed_shells[0],
        managed_shells[1],
        managed_shells[2],
        ("CARGO_RESOLVER_LOCKFILE_PATH", shells.as_path()),
    ];
    assert_eq!(build(&same_override).1, closure);
    let diverged_lock = f.0.join("diverged/Cargo.lock");
    fs::create_dir_all(diverged_lock.parent().unwrap()).unwrap();
    fs::copy(&shells, &diverged_lock).unwrap();
    edit(&diverged_lock, "# This", "# Override.\n# This");
    let moved = [
        managed_shells[0],
        managed_shells[1],
        managed_shells[2],
        ("CARGO_RESOLVER_LOCKFILE_PATH", diverged_lock.as_path()),
    ];
    assert_eq!(build(&moved).1["lockfile"], sha256(&shells));
    assert_eq!(build(&managed_shells).1, closure);
    // Retargeting a symlink to an older manifest is caught when the managed
    // builder advances `EXACT_BAKE_INPUTS` (as `cargoBakeInputs` does).
    fs::remove_file(&current).unwrap();
    symlink(&fast, &current).unwrap();
    let featured = build(&names(&shells, rev2)).1;
    assert_ne!(featured["resolve"], closure["resolve"]);
    // Replace symlinked manifest with an ordinary file; an unmanaged direct
    // Cargo build falls back to `lockfile`, stays warm on ordinary paths, and
    // keeps warm == fresh even if an ordinary host-dep directory is replaced
    // with a symlink to an older manifest enabling `codec/fast`.
    fs::remove_file(app.join("other/Cargo.toml")).unwrap();
    fs::copy(&plain, app.join("other/Cargo.toml")).unwrap();
    let direct_shells = [("EXACT_APP_LOCK", shells.as_path())];
    let (direct_ts, direct_plain) = build(&direct_shells);
    assert_eq!(direct_plain["lockfile"], sha256(&shells));
    assert_eq!(build(&direct_shells).0, direct_ts, "{unchanged}");
    let old_other = f.0.join("old-other");
    fs::create_dir_all(old_other.join("src")).unwrap();
    fs::write(old_other.join("src/lib.rs"), "").unwrap();
    fs::copy(&fast, old_other.join("Cargo.toml")).unwrap();
    fs::File::options()
        .write(true)
        .open(old_other.join("Cargo.toml"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    fs::remove_dir_all(app.join("other")).unwrap();
    symlink(&old_other, app.join("other")).unwrap();
    let direct_after_swap = build(&direct_shells).1;
    assert_eq!(direct_after_swap["lockfile"], sha256(&shells));
    // Restore ordinary `other` directory with `fast` manifest for the managed checks below.
    fs::remove_file(app.join("other")).unwrap();
    fs::create_dir_all(app.join("other/src")).unwrap();
    fs::write(app.join("other/src/lib.rs"), "").unwrap();
    fs::copy(&fast, app.join("other/Cargo.toml")).unwrap();
    let managed_fast = names(&shells, Path::new("rev-3"));
    assert_eq!(build(&managed_fast).1, featured);
    // A workspace made nearer to `lib` than its own turns another feature on.
    let wide = "{ version = \"*\", features = [\"wide\"] }";
    let inner = format!("{}{wide}\n", ext.replace("a/lib", "lib"));
    f.write("ext/a/Cargo.toml", &inner);
    let nearer = build(&managed_fast).1;
    assert_ne!(nearer["resolve"], featured["resolve"]);
    // `other` links `extra`, so the lock's digest stands in, and its manifest is
    // still watched, so the closure comes back.
    let (off, on) = ("\"../data\" }", "\"../data\", features = [\"x\"] }");
    edit(&app.join("other/Cargo.toml"), off, on);
    assert_eq!(build(&managed_fast).1["lockfile"], sha256(&shells));
    edit(&app.join("other/Cargo.toml"), on, off);
    assert_eq!(build(&managed_fast).1, nearer);
    // `lib` names its workspace in spellings the bake conservatively refuses to
    // parse (escaped value, escaped key, multiline string, nested array).
    let lib_manifest = f.0.join("ext/a/lib/Cargo.toml");
    for unread in [
        "workspace = \"\\u002e\\u002e\"\n",
        "\"work\\u0073pace\" = \"..\"\n",
        "description = \"\"\"\n[note]\n\"\"\"\nworkspace = \"..\"\n",
        "metadata.pairs = [\n  [\"a\", \"b\"],\n]\nworkspace = \"..\"\n",
    ] {
        edit(
            &lib_manifest,
            "[dependencies]",
            &format!("{unread}[dependencies]"),
        );
        assert_eq!(
            build(&managed_fast).1["lockfile"],
            sha256(&shells),
            "{unread}"
        );
        edit(&lib_manifest, unread, "");
    }
    // With no `EXACT_APP_LOCK`, Cargo watches the lock that would be picked first.
    let managed_unnamed = [package];
    assert_eq!(build(&managed_unnamed).1, nearer);
    fs::copy(&shells, &kept).unwrap();
    edit(&kept, "# This", "# Diverged.\n# This");
    assert_eq!(build(&managed_unnamed).1["lockfile"], sha256(&kept));
}

/// Creating an intermediate workspace manifest between a nested workspace
/// member outside `exact` and `workspace_root` changes `workspace_root` before
/// any new `Cargo.lock` exists; Cargo must rebake and record the absent path.
#[cfg(unix)]
#[test]
fn cargo_rebakes_when_an_intermediate_workspace_manifest_appears() {
    const NAME: &str = "cargo_rebakes_when_an_intermediate_workspace_manifest_appears";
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
    let f = Fixture::new("nested-ws");
    f.vendor("codec", "0.1.0", '1', "[features]\nfast = []\n");
    f.write(
        "outer/Cargo.toml",
        "[workspace]\nmembers = [\"apps/myapp/data\", \"apps/myapp/linux\"]\nresolver = \"2\"\n\
         [workspace.dependencies]\ncodec = \"*\"\n",
    );
    f.write(
        "outer/apps/myapp/app.json",
        r#"{"app":{"id":"com.exact.nested","name":"Nested"}}"#,
    );
    f.krate(
        "outer/apps/myapp/data",
        "myapp-data",
        "0.1.0",
        "[dependencies]\ncodec.workspace = true\n",
    );
    let app = f.0.join("outer/apps/myapp");
    let exe = std::env::current_exe().unwrap();
    let test = format!("--exact {NAME} --nocapture");
    let run = format!("std::process::Command::new({exe:?}).args({test:?}.split(' '))");
    let bake = format!("{run}.env(\"EXACT_TEST_APP\", {app:?}).status().unwrap()");
    let script = format!("fn main() {{\n    assert!({bake}.success());\n}}\n");
    let host = app.join("linux");
    f.krate(
        "outer/apps/myapp/linux",
        "myapp-linux",
        "0.1.0",
        "[dependencies]\nmyapp-data = { path = \"../data\" }\n",
    );
    fs::write(host.join("build.rs"), script).unwrap();
    f.cargo("outer", &["generate-lockfile"]);
    let lock = f.0.join("outer/Cargo.lock");
    let host_canon = host.canonicalize().unwrap();
    let host_triple = current_host();
    let run_build = || {
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .current_dir(&host)
            .args(["build", "--offline", "--target", host_triple.as_str()]);
        for name in ["CARGO_TARGET_DIR", "CARGO_RESOLVER_LOCKFILE_PATH"] {
            cargo.env_remove(name);
        }
        cargo.env("EXACT_BAKE_PACKAGE_DIR", &host_canon);
        cargo.env("EXACT_APP_LOCK", &lock);
        cargo.env("EXACT_ASSET_ROOTS", "");
        cargo.env("EXACT_BACKEND_SELECTION", "absent");
        cargo.arg("--message-format=json");
        let messages = ok(&mut cargo);
        let ran = |line: &&str| line.contains("\"build-script-executed\"");
        let line: Value = serde_json::from_str(messages.lines().find(ran).unwrap()).unwrap();
        let out = Path::new(line["out_dir"].as_str().unwrap());
        let stdout = fs::read_to_string(out.join("../run/stdout")).unwrap();
        for line in stdout.lines() {
            let watched = Path::new(line.strip_prefix("cargo:rerun-if-changed=").unwrap_or(""));
            assert!(!watched.is_dir() || !app.starts_with(watched), "{line}");
        }
        let compat: Value =
            serde_json::from_str(&fs::read_to_string(out.join("compat.json")).unwrap()).unwrap();
        (stdout, compat)
    };
    let (stdout, first) = run_build();
    assert!(first["inputs"]["dataCrate"]["resolve"].is_string());
    let apps_toml = fs::canonicalize(f.0.join("outer/apps"))
        .unwrap()
        .join("Cargo.toml");
    let myapp_toml = fs::canonicalize(&app).unwrap().join("Cargo.toml");
    let has_input = |target: &Path| {
        stdout
            .lines()
            .filter_map(|l| l.strip_prefix("cargo:metadata=exact-compat-input="))
            .any(|p| {
                let p = Path::new(p);
                p.parent()
                    .and_then(|d| fs::canonicalize(d).ok())
                    .zip(p.file_name())
                    .is_some_and(|(d, name)| d.join(name) == target)
            })
    };
    assert!(has_input(&apps_toml));
    assert!(has_input(&myapp_toml));
    // Create an intermediate workspace manifest that enables `codec/fast`
    // before any new Cargo.lock exists: `workspace_root` moves to `outer/apps`
    // and both `exact-bake compat` and Cargo move `compat.id`.
    f.write(
        "outer/apps/Cargo.toml",
        "[workspace]\nmembers = [\"myapp/data\", \"myapp/linux\"]\nresolver = \"2\"\n\
         [workspace.dependencies]\ncodec = { version = \"*\", features = [\"fast\"] }\n",
    );
    let (_, second) = run_build();
    assert_ne!(second["id"], first["id"]);
    assert_ne!(
        second["inputs"]["dataCrate"]["resolve"],
        first["inputs"]["dataCrate"]["resolve"]
    );
}

/// On a managed build whose data closure has a `links` build script, absent
/// Cargo config paths (`$CARGO_HOME/config{,.toml}`, `<app>/.exact/.cargo/...`,
/// absent optional `include`s, and ancestor `.cargo/config{,.toml}`) are
/// recorded via `cargo:metadata=exact-compat-input=` and never widened to
/// `cargo:rerun-if-changed=` directory watches.
#[cfg(unix)]
#[test]
fn links_config_watches_never_widen_to_directories() {
    const NAME: &str = "links_config_watches_never_widen_to_directories";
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
    let f = Fixture::new("links-watch-no-widen");
    f.vendor("gen", "1.0.0", '1', "");
    // Place the app beneath `outer/` (whose `.cargo` dir does not exist).
    f.write(
        "outer/app/app.json",
        r#"{"app":{"id":"com.exact.lw","name":"LW"}}"#,
    );
    f.krate(
        "outer/app/data",
        "lw-data",
        "0.1.0",
        "links = \"custom-native\"\n[build-dependencies]\ngen = \"*\"\n",
    );
    f.write("outer/app/data/build.rs", "fn main() {}\n");
    f.write(
        "outer/app/.exact/shells/Cargo.toml",
        "[workspace]\nmembers = [\"linux\"]\nresolver = \"2\"\n",
    );
    let app = f.0.join("outer/app");
    let exe = std::env::current_exe().unwrap();
    let test = format!("--exact {NAME} --nocapture");
    let run = format!("std::process::Command::new({exe:?}).args({test:?}.split(' '))");
    let bake = format!("{run}.env(\"EXACT_TEST_APP\", {app:?}).status().unwrap()");
    let script = format!("fn main() {{\n    assert!({bake}.success());\n}}\n");
    let host = app.join(".exact/shells/linux");
    f.krate(
        "outer/app/.exact/shells/linux",
        "lw-linux",
        "0.1.0",
        "[dependencies]\nlw-data = { path = \"../../../data\" }\n",
    );
    fs::write(host.join("build.rs"), script).unwrap();
    let outside_inc = f.0.join("outer/outside-inc");
    fs::create_dir_all(&outside_inc).unwrap();
    f.write(
        "outer/app/.cargo/config.toml",
        "include = [{ path = \"../../outside-inc/local.toml\", optional = true }]\n",
    );
    f.cargo("outer/app/.exact/shells", &["generate-lockfile"]);

    let lock = app.join(".exact/shells/Cargo.lock");
    let host_canon = host.canonicalize().unwrap();
    let host_triple = current_host();
    let helper = exact_bake::bun()
        .get_envs()
        .find(|(name, _)| *name == "EXACT_FILESYSTEM_HELPER")
        .and_then(|(_, value)| value.map(std::ffi::OsStr::to_owned));

    let cargo_home_toml = f.0.join("cargo-home-toml");
    let cargo_home_empty = f.0.join("cargo-home-empty");
    fs::create_dir_all(&cargo_home_toml).unwrap();
    fs::create_dir_all(&cargo_home_empty).unwrap();
    fs::write(cargo_home_toml.join("config.toml"), "# no overrides\n").unwrap();

    let run_build = |cargo_home: &Path, rev: &str| -> String {
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .current_dir(&host)
            .args(["build", "--offline", "--target", host_triple.as_str()]);
        for name in ["CARGO_TARGET_DIR", "CARGO_RESOLVER_LOCKFILE_PATH"] {
            cargo.env_remove(name);
        }
        if let Some(helper) = &helper {
            cargo.env("EXACT_FILESYSTEM_HELPER", helper);
        }
        cargo
            .env("CARGO_HOME", cargo_home)
            .env("EXACT_BAKE_PACKAGE_DIR", &host_canon)
            .env("EXACT_APP_LOCK", &lock)
            .env("EXACT_BAKE_INPUTS", rev)
            .env("EXACT_ASSET_ROOTS", "")
            .env("EXACT_BACKEND_SELECTION", "absent")
            .arg("--message-format=json");
        let messages = ok(&mut cargo);
        let ran =
            |line: &&str| line.contains("\"build-script-executed\"") && line.contains("lw-linux");
        let line: Value = serde_json::from_str(messages.lines().find(ran).unwrap()).unwrap();
        let out = Path::new(line["out_dir"].as_str().unwrap());
        fs::read_to_string(out.join("../run/stdout")).unwrap()
    };

    let forbidden_dirs = [
        cargo_home_toml.canonicalize().unwrap(),
        cargo_home_empty.canonicalize().unwrap(),
        app.join(".exact").canonicalize().unwrap(),
        app.join(".exact/shells").canonicalize().unwrap(),
        outside_inc.canonicalize().unwrap(),
        f.0.join("outer").canonicalize().unwrap(),
    ];
    let check_no_dir_rerun = |stdout: &str| {
        for line in stdout.lines() {
            let Some(raw) = line.strip_prefix("cargo:rerun-if-changed=") else {
                continue;
            };
            let watched = Path::new(raw);
            let watched_canon = watched
                .canonicalize()
                .unwrap_or_else(|_| watched.to_path_buf());
            for forbidden in &forbidden_dirs {
                assert_ne!(
                    &watched_canon, forbidden,
                    "watch_closure widened an absent Cargo config to directory watch: {line}"
                );
            }
        }
    };

    // Run 1: `$CARGO_HOME/config.toml` exists, `$CARGO_HOME/config` is absent.
    let stdout1 = run_build(&cargo_home_toml, "r1");
    check_no_dir_rerun(&stdout1);
    let app_canon = app.canonicalize().unwrap();
    let outer_canon = f.0.join("outer").canonicalize().unwrap();
    for expected_absent in [
        cargo_home_toml.join("config"),
        app_canon.join(".exact/.cargo/config"),
        app_canon.join(".exact/.cargo/config.toml"),
        app_canon.join(".exact/shells/.cargo/config"),
        app_canon.join(".exact/shells/.cargo/config.toml"),
        app_canon.join(".cargo/config"),
        outer_canon.join("outside-inc/local.toml"),
        outer_canon.join(".cargo/config"),
        outer_canon.join(".cargo/config.toml"),
    ] {
        let meta = format!(
            "cargo:metadata=exact-compat-input={}",
            expected_absent.display()
        );
        let rerun = format!("cargo:rerun-if-changed={}", expected_absent.display());
        assert!(
            stdout1.lines().any(|l| l == meta),
            "missing `{meta}` in:\n{stdout1}"
        );
        assert!(
            !stdout1.lines().any(|l| l == rerun),
            "managed build must not emit `{rerun}`"
        );
    }

    // Run 2: `$CARGO_HOME` exists with neither `config` nor `config.toml`.
    let stdout2 = run_build(&cargo_home_empty, "r2");
    check_no_dir_rerun(&stdout2);
    for expected_absent in [
        cargo_home_empty.join("config"),
        cargo_home_empty.join("config.toml"),
    ] {
        let meta = format!(
            "cargo:metadata=exact-compat-input={}",
            expected_absent.display()
        );
        let rerun = format!("cargo:rerun-if-changed={}", expected_absent.display());
        assert!(
            stdout2.lines().any(|l| l == meta),
            "missing `{meta}` in:\n{stdout2}"
        );
        assert!(
            !stdout2.lines().any(|l| l == rerun),
            "managed build must not emit `{rerun}`"
        );
    }
}
