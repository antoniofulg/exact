use super::*;
use serde_json::json;

/// exact2's own crates stay out of the closure, since the id's other inputs
/// name them; another app's crates are this app's code.
#[test]
fn the_closure_leaves_out_exact2s_own_crates() {
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps");
    let names = |app: &str| -> Vec<String> {
        path_crates(&apps.join(app).join("data"))
            .unwrap()
            .0
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    };
    assert_eq!(names("markdown"), ["markdown-parse"]);
    assert_eq!(
        names("exact-live"),
        [
            "completion-storm-data",
            "interaction-gallery-data",
            "markdown-parse",
            "markdown-stress-data",
            "messages-stress-data"
        ]
    );
    assert!(names("caltrain").is_empty());
}

const REG: &str = "registry+https://github.com/rust-lang/crates.io-index";

fn closure_of(meta: &Value, lock: &str, target_tree: &str) -> Option<(Vec<String>, String)> {
    closure_from_tree(
        meta,
        lock.as_bytes(),
        "host",
        Path::new(DATA),
        target_tree,
        ("x86_64-unknown-linux-gnu", Some("x86_64-unknown-linux-gnu")),
        &LinksOverrides::default(),
    )
    .unwrap()
    .summary
    .map(|s| (s.dependencies, s.resolve))
}

const DATA: &str = "/w/data";

/// Target edges/features, active proc-macros, active build-script edges
/// (`custom-build` targets only), and host features come directly from
/// `target_tree` on the same build host (including path/git proc-macros).
/// Missing checksums and malformed or contradictory trees fall back cleanly to
/// `None`.
#[test]
fn the_resolve_digest_reads_edges_features_proc_macros_and_checksums() {
    let entry = dependency_entry("itoa", "1.0.18", REG);
    assert_eq!(entry, "itoa 1.0.18 c19b7c6f923b580a");
    let libm_entry = dependency_entry("libm", "0.2.16", REG);
    let path_pkg = |id, n, dir, pm: bool, bs: bool| {
        let mut targets = vec![json!({"kind": [if pm { "proc-macro" } else { "lib" }]})];
        if bs {
            targets.push(json!({"kind": ["custom-build"]}));
        }
        json!({
            "id": id,
            "name": n,
            "version": "1.0.18",
            "source": null,
            "manifest_path": format!("{dir}/Cargo.toml"),
            "targets": targets
        })
    };
    let reg_pkg = |id, n, v, s| {
        json!({
            "id": id,
            "name": n,
            "version": v,
            "source": s,
            "targets": [{"kind": ["lib"]}]
        })
    };
    let meta = || {
        json!({"workspace_root": "/w", "packages": [
            path_pkg("host", "app-host", "/w/host", false, false),
            path_pkg("d", "app-data", "/w/data", false, false),
            path_pkg("h", "helper", "/w/helper", false, true),
            path_pkg("nob", "nobuild", "/w/nobuild", false, false),
            path_pkg("pm", "widget", "/w/my widget", true, false),
            reg_pkg("i", "itoa", "1.0.18", Some(REG)),
            reg_pkg("m", "libm", "0.2.16", Some(REG)),
            reg_pkg("sib", "sibling", "1.0.18", Some(REG)),
            reg_pkg("wb", "win-bld", "0.1.0", Some(REG)),
        ], "resolve": {"root": "d", "nodes": []}})
    };
    // `nobuild` declares `[build-dependencies] win-bld` but has no `custom-build`
    // target, so `win-bld` stays out. `widget` (proc-macro) brings `libm` host-side.
    let target_tree = |features: &str| {
        [
            "app-host v1.0.18 (/w/host)\t\t".to_string(),
            "|-- sibling v1.0.18\t\t".into(),
            "|   `-- helper v1.0.18 (/w/helper)\t\t".into(),
            "|       [build-dependencies]".into(),
            format!("|       `-- itoa v1.0.18\t{features}\t"),
            "`-- app-data v1.0.18 (/w/data)\t\t".into(),
            "    |-- helper v1.0.18 (/w/helper)\t\t (*)".into(),
            "    |-- nobuild v1.0.18 (/w/nobuild)\t\t".into(),
            "    |   [build-dependencies]".into(),
            "    |   `-- win-bld v0.1.0\t\t".into(),
            "    `-- widget v1.0.18 (proc-macro) (/w/my widget)\t\t".into(),
            "        `-- libm v0.2.16\t\t".into(),
            "[build-dependencies]".into(),
            "`-- app-data v1.0.18 (/w/data)\t\t".into(),
            "    `-- sibling v1.0.18\tonly-in-host-build\t".into(),
        ]
        .join("\n")
    };
    let pkg_itoa =
        format!("[[package]]\nname = \"itoa\"\nversion = \"1.0.18\"\nsource = \"{REG}\"\n");
    let pkg_libm = format!(
        "[[package]]\nname = \"libm\"\nversion = \"0.2.16\"\nsource = \"{REG}\"\nchecksum = \"cc\"\n"
    );
    let pkg_wb = format!(
        "[[package]]\nname = \"win-bld\"\nversion = \"0.1.0\"\nsource = \"{REG}\"\nchecksum = \"dd\"\n"
    );
    let lock = |checksum: &str| format!("version = 4\n{pkg_itoa}{checksum}{pkg_libm}{pkg_wb}");
    let aa = lock("checksum = \"aa\"\n");
    let (dependencies, resolve) = closure_of(&meta(), &aa, &target_tree("std,a")).unwrap();
    // `win-bld` stays out: `nobuild` has no `custom-build` target.
    assert_eq!(dependencies, [entry, libm_entry]);
    assert_eq!(
        closure_of(&meta(), &aa, &target_tree("a,std")).unwrap().1,
        resolve
    );
    assert_ne!(
        closure_of(&meta(), &aa, &target_tree("std")).unwrap().1,
        resolve
    );
    // Host-side build-dependencies of `app-host` do not leak into `app-data`'s closure.
    assert_eq!(
        closure_of(
            &meta(),
            &aa,
            &target_tree("std,a").replace("only-in-host-build", "other"),
        )
        .unwrap()
        .1,
        resolve
    );
    // Contradictory host feature sets for the same package id in `target_tree` fall back.
    let contradictory =
        target_tree("std,a").replace("sibling v1.0.18\tonly-in-host-build", "itoa v1.0.18\tother");
    assert_eq!(closure_of(&meta(), &aa, &contradictory), None);
    let bb = lock("checksum = \"bb\"\n");
    let other = "[[package]]\n'name' = \"\"\"\nx\"\"\"\nversion = '1' # a\nsource = 'x'\n";
    let read = closure_of(&meta(), &format!("{aa}{other}"), &target_tree("std,a"));
    assert_eq!(read.unwrap().1, resolve);
    let quoted = aa.replace("name =", "'name' =");
    assert_eq!(closure_of(&meta(), &quoted, &target_tree("")), None);
    // No checksum, or the package twice: the lock's digest stays (but locals are still returned).
    let m = meta();
    let res = closure_from_tree(
        &m,
        lock("").as_bytes(),
        "host",
        Path::new(DATA),
        &target_tree(""),
        ("x86_64-unknown-linux-gnu", Some("x86_64-unknown-linux-gnu")),
        &LinksOverrides::default(),
    )
    .unwrap();
    assert!(res.summary.is_none());
    assert_eq!(
        res.locals.unwrap(),
        HashSet::from(["host", "d", "h", "nob", "pm"])
    );
    assert_eq!(
        closure_of(&meta(), &lock(&bb[12..]), &target_tree("")),
        None
    );
    assert!(resolved_against(&meta(), Path::new("/w/Cargo.lock")));
    assert!(!resolved_against(&meta(), Path::new("/v/Cargo.lock")));
    // Host does not link `app-data` on target (only in host build-dependencies): falls back.
    let host_only = "app-host v1.0.18 (/w/host)\t\t\n[build-dependencies]\n`-- app-data v1.0.18 (/w/data)\t\t\n";
    assert_eq!(closure_of(&meta(), &aa, host_only), None);
    // Malformed or unmatched tree line falls back to None.
    assert_eq!(closure_of(&meta(), &aa, "unknown v1.0.18\t\t\n"), None);
    // A git proc-macro carries `(proc-macro)` before its URL and commit.
    let git = |commit: &str| {
        let mut m = meta();
        m["packages"][5]["source"] = json!(format!("git+https://example.com/i#{commit}0000"));
        m["packages"][5]["targets"] = json!([{"kind": ["proc-macro"]}]);
        let t = [
            "app-host v1.0.18 (/w/host)\t\t".to_string(),
            "`-- app-data v1.0.18 (/w/data)\t\t".into(),
            format!("    `-- itoa v1.0.18 (proc-macro) (https://example.com/i#{commit})\t\t"),
        ]
        .join("\n");
        closure_of(&m, "", &t).unwrap()
    };
    assert!(matches!((git("aaaa"), git("bbbb")), (a, b) if a.0 != b.0 && a.1 != b.1));
}

#[test]
fn workspace_resolver_v2_and_host_selection_follow_cargo_rules() {
    let pid = std::process::id();
    let dir = crate::TempDir(std::env::temp_dir().join(format!("exact-res-{pid}")));
    let check = |name: &str, manifest: &str, edition: Option<&str>| -> bool {
        let ws = dir.join(name);
        std::fs::create_dir_all(&ws).unwrap();
        let path = ws.join("Cargo.toml");
        std::fs::write(&path, manifest).unwrap();
        let packages = match edition {
            Some(ed) => json!([{"manifest_path": path.display().to_string(), "edition": ed}]),
            None => json!([]),
        };
        workspace_resolver_v2(&json!({"packages": packages}), &ws)
    };
    assert!(check("v2", "[workspace]\nresolver = \"2\"\n", None));
    assert!(check("v3", "[workspace]\nresolver = \"3\"\n", None));
    assert!(!check("v1", "[workspace]\nresolver = \"1\"\n", None));
    assert!(!check(
        "virtual-default",
        "[workspace]\nmembers = []\n",
        None
    ));
    assert!(check("ed2021", "[package]\nname = \"a\"\n", Some("2021")));
    assert!(check("ed2024", "[package]\nname = \"a\"\n", Some("2024")));
    assert!(!check("ed2018", "[package]\nname = \"a\"\n", Some("2018")));
    assert!(!check(
        "pkg-v1",
        "[package]\nname = \"a\"\nresolver = \"1\"\n",
        Some("2021")
    ));
    assert!(!check("inline", "workspace = { resolver = \"2\" }\n", None));
    assert!(!check(
        "multiline",
        "[workspace]\ndescription = \"\"\"\nresolver = \"2\"\n\"\"\"\n",
        None
    ));

    // The selection is read, never expanded: Cargo closes it (`selected_tree`).
    let meta = json!({"packages": [{
        "id": "host",
        "features": {"default": ["a"], "a": ["b"], "b": [], "extra": []}
    }]});
    let manifest = Path::new("/w/host/Cargo.toml");
    let select = |meta: &Value, named| host_selection(meta, "host", manifest, named);
    assert!(matches!(select(&meta, None), Some(Selection::Default)));
    assert!(matches!(select(&meta, Some("")), Some(Selection::Named(n)) if n.is_empty()));
    assert!(matches!(
        select(&meta, Some("extra,a,extra")),
        Some(Selection::Named(n)) if n == ["a", "extra"]
    ));
    assert!(select(&meta, Some("no-such")).is_none());
    // Two declared names that Cargo hands a build script as one
    // `CARGO_FEATURE_*` variable give no selection, whichever are on, so a
    // build and the publisher fall back alike.
    let colliding = json!({"packages": [{
        "id": "host",
        "features": {"default": ["foo-bar"], "foo-bar": [], "foo_bar": [], "other": []}
    }]});
    for named in [None, Some("other"), Some("")] {
        assert!(select(&colliding, named).is_none());
    }

    // Inside a build script (`OUT_DIR` + `CARGO_MANIFEST_DIR`), an external host
    // outside `workspace_members` returns `None` rather than falling through to
    // `<app>/<platform>`.
    let app = dir.join("ext-host-app");
    std::fs::create_dir_all(app.join("linux")).unwrap();
    std::fs::write(
        app.join("linux/Cargo.toml"),
        "[package]\nname = \"app-linux\"\n",
    )
    .unwrap();
    let linux_manifest = app.join("linux/Cargo.toml").display().to_string();
    let host_meta = json!({
        "workspace_members": ["h"],
        "packages": [{"id": "h", "name": "app-linux", "manifest_path": linux_manifest}]
    });
    assert!(host_package(&host_meta, &app, "linux", None).is_some());
    assert!(host_package(&host_meta, &app, "linux", Some("other")).is_none());
}

/// Manifests, absent intermediate workspace manifests, and conservative
/// `workspace_of` rejection of unreadable/multiline/nested-array/escaped
/// manifests while honoring an explicit `[workspace]` root alongside an
/// inline `package = { ... }` table.
#[cfg(unix)]
#[test]
fn the_watch_list_holds_every_manifest_that_can_move_the_resolve() {
    let pid = std::process::id();
    let dir = crate::TempDir(std::env::temp_dir().join(format!("exact-inputs-{pid}")));
    let files = "ws/Cargo.lock ws/Cargo.toml ws/data/Cargo.toml ws/other/Cargo.toml \
        ext/Cargo.toml ext/a/b/Cargo.toml ext/s/t/Cargo.toml b/shells/Cargo.toml \
        real/data/Cargo.toml c/shells/Cargo.toml c/data/Cargo.toml solo/Cargo.lock solo/d/Cargo.toml \
        outer/Cargo.lock outer/Cargo.toml outer/apps/myapp/data/Cargo.toml \
        bad/Cargo.toml bad/sub/pkg/Cargo.toml \
        solo/inline solo/esc_val solo/esc_key solo/esc_hdr solo/ml_note solo/ml_ws \
        solo/ml_single solo/nested_arr solo/nested_one solo/helper_ws solo/cfg_comma solo/good_arr";
    for file in files.split(' ') {
        std::fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
        let body = match file {
            "ext/a/b/Cargo.toml" | "solo/d/Cargo.toml" | "outer/apps/myapp/data/Cargo.toml"
            | "bad/sub/pkg/Cargo.toml" => "[package]\n",
            "real/data/Cargo.toml" => "[package]\nworkspace = \"../shells\" # b\n",
            "c/data/Cargo.toml" => "[project]\n\"workspace\" = '../shells'\n",
            "bad/Cargo.toml" => "[package]\ndescription = \"\"\"\n[workspace]\n\"\"\"\n",
            "solo/inline" => "package = {}\n",
            "solo/esc_val" => "[package]\nworkspace = '\\'\n",
            "solo/esc_key" => "[package]\n\"work\\u0073pace\" = \"../shells\"\n",
            "solo/esc_hdr" => "[work\\u0073pace]\n",
            "solo/ml_note" => "[package]\ndescription = \"\"\"\n[note]\n\"\"\"\nworkspace = \"../shells\"\n",
            "solo/ml_ws" => "[package]\ndescription = \"\"\"\n[workspace]\n\"\"\"\n",
            "solo/ml_single" => "[package]\ndescription = '''\n[note]\n'''\nworkspace = \"../shells\"\n",
            "solo/nested_arr" => "[package]\nmetadata.pairs = [\n  [\"a\", \"b\"],\n]\nworkspace = \"../shells\"\n",
            "solo/nested_one" => "[package]\nmetadata.pairs = [\n  [\"note\"]\n]\nworkspace = \"../shells\"\n",
            "solo/helper_ws" => "package = { name = \"h\", version = \"0.1.0\" }\n[workspace]\n",
            "solo/cfg_comma" => "[package]\nworkspace = \"../shells\"\n[target.'cfg(all(unix, not(target_os = \"macos\")))'.dependencies]\n",
            "solo/good_arr" => "[workspace]\nmembers = [\n  \"a\", # ]\n  \"b\"]\n# comment with \"\"\"\n",
            _ => "[workspace]\n",
        };
        std::fs::write(dir.join(file), body).unwrap();
    }
    std::os::unix::fs::symlink(dir.join("real/data"), dir.join("b/data")).unwrap();
    let path = |file: &str| dir.join(file).display().to_string();
    let package = |id, file| json!({"id": id, "source": null, "manifest_path": file});
    let ours = Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("contract/cli/Cargo.toml");
    let meta = json!({"workspace_root": path("ws"), "workspace_members": ["d", "o"],
        "resolve": {"root": "d"},
        "packages": [package("d", path("ws/data/Cargo.toml")),
            package("o", path("ws/other/Cargo.toml")), package("e", path("ext/a/b/Cargo.toml")),
            package("s", path("ext/s/t/Cargo.toml")), package("b", path("b/data/Cargo.toml")),
            package("c", path("c/data/Cargo.toml")), package("x", ours.display().to_string()),
            {"id": "r", "source": REG, "manifest_path": path("ws/Cargo.toml")}]});
    let base_files = "ws/Cargo.lock ws/Cargo.toml ws/data/Cargo.toml ws/other/Cargo.toml \
        ext/Cargo.toml ext/a/b/Cargo.toml ext/s/t/Cargo.toml b/shells/Cargo.toml \
        b/data/Cargo.toml c/shells/Cargo.toml c/data/Cargo.toml";
    let mut want: BTreeSet<_> = base_files.split(' ').map(|file| dir.join(file)).collect();
    for start in [&ours, &dir.0] {
        let above = start.ancestors().skip(1).map(|d| d.join("Cargo.toml"));
        want.extend(above.filter(|path| path.is_file()));
    }
    let lock = dir.join("ws/Cargo.lock");
    let locks = |picked| ClosureLocks {
        picked,
        effective: None,
        host_ws: None,
        links_configs: None,
    };
    let ClosureInputs {
        inputs,
        absent_manifests: absent,
        absent_configs,
        known,
    } = closure_inputs(
        &meta,
        &dir.join("ws/data"),
        None,
        locks(Some(&lock)),
        true,
        None,
    );
    assert_eq!(inputs, want);
    assert!(
        known
            && absent == BTreeSet::from([dir.join("ext/a/Cargo.toml")])
            && absent_configs.is_empty()
    );
    // Every unread form returns readable = false, and a missing manifest returns (false, None, false).
    assert_eq!(
        workspace_of(&dir.join("solo/nonexistent")),
        (false, None, false)
    );
    for unread in [
        "solo/inline",
        "solo/esc_val",
        "solo/esc_key",
        "solo/esc_hdr",
        "solo/ml_note",
        "solo/ml_ws",
        "solo/ml_single",
        "solo/nested_arr",
        "solo/nested_one",
    ] {
        let (own, _, readable) = workspace_of(&dir.join(unread));
        assert!(!readable, "{unread} should be unread");
        assert!(
            !own || unread == "solo/esc_hdr",
            "{unread} must not claim own workspace"
        );
    }
    // Explicit [workspace] root is honored even with inline `package = { ... }`.
    assert_eq!(
        workspace_of(&dir.join("solo/helper_ws")),
        (true, None, true)
    );
    assert_eq!(
        workspace_of(&dir.join("solo/cfg_comma")),
        (false, Some("../shells".into()), true)
    );
    assert_eq!(workspace_of(&dir.join("solo/good_arr")), (true, None, true));
    // Unreadable ancestor manifest folds into `known = false` and watches absent below.
    let bad_meta = json!({"workspace_root": path("ws"), "workspace_members": ["d"],
        "resolve": {"root": "d"},
        "packages": [package("d", path("ws/data/Cargo.toml")),
            package("p", path("bad/sub/pkg/Cargo.toml"))]});
    let bad = closure_inputs(
        &bad_meta,
        &dir.join("ws/data"),
        None,
        locks(Some(&lock)),
        true,
        None,
    );
    assert!(!bad.known);
    assert!(bad
        .absent_manifests
        .contains(&dir.join("bad/sub/Cargo.toml")));
    // Nested workspace member outside `exact` records every absent ancestor strictly between data and workspace_root.
    let outer_lock = dir.join("outer/Cargo.lock");
    let outer_meta = json!({"workspace_root": path("outer"), "workspace_members": ["d"],
        "resolve": {"root": "d"},
        "packages": [package("d", path("outer/apps/myapp/data/Cargo.toml"))]});
    let outer = closure_inputs(
        &outer_meta,
        &dir.join("outer/apps/myapp/data"),
        None,
        locks(Some(&outer_lock)),
        true,
        None,
    );
    assert!(outer.known);
    assert_eq!(
        outer.absent_manifests,
        BTreeSet::from([
            dir.join("outer/apps/myapp/Cargo.toml"),
            dir.join("outer/apps/Cargo.toml"),
        ])
    );
    let (solo, lock) = (dir.join("solo/d"), dir.join("solo/Cargo.lock"));
    let meta = json!({"workspace_root": solo, "packages": meta["packages"]});
    let roots = BTreeSet::from([lock.clone(), solo.join("Cargo.toml")]);
    let beside = BTreeSet::from([dir.join("solo/Cargo.toml")]);
    let got = closure_inputs(&meta, &solo, None, locks(Some(&lock)), false, None);
    assert_eq!(
        got,
        ClosureInputs {
            inputs: roots,
            absent_manifests: beside,
            absent_configs: BTreeSet::new(),
            known: true,
        }
    );
    std::os::unix::fs::symlink("Cargo.toml", dir.join("real/data/old.toml")).unwrap();
    let linked = |file: &str, root: &str| through_link(&dir.join(file), &[&dir.join(root)]);
    assert!(!linked("b/data/Cargo.toml", "b/data") && linked("b/data/Cargo.toml", "real"));
    assert!(linked("real/data/old.toml", "real/data"));
}

#[test]
fn cargo_config_links_overrides_and_host_unit_tracking() {
    let config = r#"
# Non-ASCII comment: café — ensure UTF-8 boundaries stay valid
target.x86_64-pc-windows-msvc.win-lib = { rustc-link-lib = ["w"] }

[target.x86_64-unknown-linux-gnu]
linker = "cc"
runner = ["qemu"]
rustflags = [
  "-C",
  "debuginfo=1",
]
rustdocflags = []
inline-lib = { rustc-link-lib = ["inline"] }
dotted-lib.rustc-link-lib = ["dotted"]

[target.x86_64-unknown-linux-gnu.table-lib]

[target."x86_64-unknown-linux-gnu"."dotted.name"]
rustc-link-lib = ["dn"]

[target]
aarch64-apple-ios.ios-lib = {}
"aarch64-apple-darwin" = { mac-lib = { rustc-link-lib = ["m"] }, linker = "clang" }

[target.'cfg(unix)'.cfg-ignored]
rustc-link-lib = ["nope"]

[env]
NOTE = """
[target.x86_64-unknown-linux-gnu.in-multiline]
"""
LIT = '''
[target.x86_64-unknown-linux-gnu.in-literal]
'''
"#;
    let mut parsed = HashSet::new();
    parse_config_links(config, &mut parsed);
    for (triple, links) in [
        ("x86_64-unknown-linux-gnu", "inline-lib"),
        ("x86_64-unknown-linux-gnu", "dotted-lib"),
        ("x86_64-unknown-linux-gnu", "table-lib"),
        ("x86_64-unknown-linux-gnu", "dotted.name"),
        ("aarch64-apple-ios", "ios-lib"),
        ("aarch64-apple-darwin", "mac-lib"),
        ("x86_64-pc-windows-msvc", "win-lib"),
    ] {
        assert!(
            parsed.contains(&(triple.into(), links.into())),
            "missing ({triple}, {links}) in {parsed:?}"
        );
    }
    for (triple, links) in [
        ("x86_64-unknown-linux-gnu", "linker"),
        ("x86_64-unknown-linux-gnu", "runner"),
        ("x86_64-unknown-linux-gnu", "rustflags"),
        ("x86_64-unknown-linux-gnu", "rustdocflags"),
        ("aarch64-apple-darwin", "linker"),
        ("cfg(unix)", "cfg-ignored"),
        ("x86_64-unknown-linux-gnu", "in-multiline"),
        ("x86_64-unknown-linux-gnu", "in-literal"),
    ] {
        assert!(
            !parsed.contains(&(triple.into(), links.into())),
            "unexpected ({triple}, {links}) in {parsed:?}"
        );
    }

    // Overriding `links` on target skips target build-deps and marks no host
    // units when no other host unit runs; overriding only target keeps host-side
    // build scripts active.
    let meta = json!({"workspace_root": "/w", "packages": [
        {"id": "host", "name": "app-host", "version": "0.1.0", "source": null,
         "manifest_path": "/w/host/Cargo.toml", "targets": [{"kind": ["lib"]}]},
        {"id": "d", "name": "app-data", "version": "0.1.0", "source": null,
         "manifest_path": "/w/data/Cargo.toml", "links": "native-lib",
         "targets": [{"kind": ["lib"]}, {"kind": ["custom-build"]}]},
        {"id": "g", "name": "gen", "version": "1.0.0", "source": REG,
         "targets": [{"kind": ["lib"]}]},
    ]});
    let tree = [
        "app-host v0.1.0 (/w/host)\t\t",
        "`-- app-data v0.1.0 (/w/data)\t\t",
        "    [build-dependencies]",
        "    `-- gen v1.0.0\t\t",
    ]
    .join("\n");
    let lock = format!(
        "version = 4\n[[package]]\nname = \"gen\"\nversion = \"1.0.0\"\nsource = \"{REG}\"\nchecksum = \"aa\"\n"
    );
    let plain = closure_from_tree(
        &meta,
        lock.as_bytes(),
        "host",
        Path::new(DATA),
        &tree,
        ("x86_64-unknown-linux-gnu", Some("aarch64-apple-darwin")),
        &LinksOverrides::default(),
    )
    .unwrap();
    assert!(plain.has_links_script);
    let plain_sum = plain.summary.unwrap();
    assert!(plain_sum.has_host_units);
    assert_eq!(plain_sum.dependencies.len(), 1);

    let dir =
        crate::TempDir(std::env::temp_dir().join(format!("exact-links-ov-{}", std::process::id())));
    std::fs::create_dir_all(dir.join(".cargo")).unwrap();
    std::fs::write(
        dir.join(".cargo/config.toml"),
        "[target.x86_64-unknown-linux-gnu.native-lib]\nrustc-link-lib = [\"native\"]\n",
    )
    .unwrap();
    let ov = cargo_links_overrides(&dir.0, &dir.0, None);
    let skipped = closure_from_tree(
        &meta,
        lock.as_bytes(),
        "host",
        Path::new(DATA),
        &tree,
        ("x86_64-unknown-linux-gnu", Some("aarch64-apple-darwin")),
        &ov,
    )
    .unwrap();
    assert!(skipped.has_links_script);
    let skipped_sum = skipped.summary.unwrap();
    assert!(!skipped_sum.has_host_units);
    assert!(skipped_sum.dependencies.is_empty());
    assert!(skipped_sum.machine_links_overrides.is_empty());

    // Cargo config `include` arrays (inline, multiline, optional) and `[[include]]`.
    let inc_cfg = r#"
include = [
  # comment with ]
  "a.toml",
  { path = "opt.toml", optional = true },
  { path = 'req.toml', optional = false },
]

[[include]]
path = "aot.toml"
optional = true
"#;
    let (mut inc_ov, mut includes) = (HashSet::new(), Vec::new());
    parse_config_file(inc_cfg, &mut inc_ov, &mut includes);
    assert_eq!(
        includes,
        vec![
            ConfigInclude {
                path: "a.toml".into(),
                optional: false,
            },
            ConfigInclude {
                path: "opt.toml".into(),
                optional: true,
            },
            ConfigInclude {
                path: "req.toml".into(),
                optional: false,
            },
            ConfigInclude {
                path: "aot.toml".into(),
                optional: true,
            },
        ]
    );

    // An `.exact/shells` workspace under `<app>` watches `.cargo/config{,.toml}`
    // from the workspace up to `<app>`, follows nested includes (with cycle
    // detection), watches absent optional includes, and watches a shadowing
    // sibling `config` beside any read `config.toml`.
    let shell_dir = crate::TempDir(
        std::env::temp_dir().join(format!("exact-shells-cfg-{}", std::process::id())),
    );
    let app_dir = shell_dir.join("app");
    let shells_ws = app_dir.join(".exact/shells");
    std::fs::create_dir_all(shells_ws.join("host")).unwrap();
    std::fs::create_dir_all(app_dir.join("data")).unwrap();
    std::fs::create_dir_all(app_dir.join(".cargo")).unwrap();
    std::fs::write(
        shells_ws.join("Cargo.toml"),
        "[workspace]\nresolver = \"2\"\n",
    )
    .unwrap();
    std::fs::write(shells_ws.join("Cargo.lock"), "version = 4\n").unwrap();
    std::fs::write(app_dir.join("data/Cargo.toml"), "[package]\nname = \"d\"\n").unwrap();
    std::fs::write(
        app_dir.join(".cargo/config.toml"),
        "include = [\"links.toml\", { path = \"missing-opt.toml\", optional = true }]\n",
    )
    .unwrap();
    std::fs::write(
        app_dir.join(".cargo/links.toml"),
        "include = [\"nested.toml\", \"config.toml\"]\n",
    )
    .unwrap();
    std::fs::write(
        app_dir.join(".cargo/nested.toml"),
        "[target.x86_64-unknown-linux-gnu.native-lib]\nrustc-link-lib = [\"native\"]\n",
    )
    .unwrap();
    let shell_ov = cargo_links_overrides(&shells_ws, &app_dir, Some(&[]));
    assert_eq!(
        shell_ov.classify("x86_64-unknown-linux-gnu", "native-lib"),
        LinksOverrideKind::Project
    );
    let shell_meta = json!({
        "workspace_root": shells_ws,
        "workspace_members": [],
        "packages": [],
    });
    let got = closure_inputs(
        &shell_meta,
        &app_dir.join("data"),
        None,
        ClosureLocks {
            picked: Some(&shells_ws.join("Cargo.lock")),
            effective: Some(&shells_ws.join("Cargo.lock")),
            host_ws: None,
            links_configs: Some((&shell_ov.config_files, &shell_ov.absent_files)),
        },
        true,
        None,
    );
    for expected_in in [
        app_dir.join(".cargo/config.toml"),
        app_dir.join(".cargo/links.toml"),
        app_dir.join(".cargo/nested.toml"),
    ] {
        assert!(
            got.inputs.contains(&expected_in),
            "missing input {} in {:?}",
            expected_in.display(),
            got.inputs
        );
    }
    assert!(
        got.absent_manifests.is_empty(),
        "absent Cargo configs must stay out of absent_manifests: {:?}",
        got.absent_manifests
    );
    for expected_abs in [
        shells_ws.join(".cargo/config"),
        shells_ws.join(".cargo/config.toml"),
        app_dir.join(".exact/.cargo/config"),
        app_dir.join(".exact/.cargo/config.toml"),
        app_dir.join(".cargo/config"),
        app_dir.join(".cargo/missing-opt.toml"),
    ] {
        assert!(
            got.absent_configs.contains(&expected_abs),
            "missing absent config watch {} in {:?}",
            expected_abs.display(),
            got.absent_configs
        );
    }
    // Machine-local overrides (ancestors above `<app>`): classified as Machine
    // and their read `config.toml` watches its shadowing sibling `config`.
    std::fs::create_dir_all(shell_dir.join(".cargo")).unwrap();
    std::fs::write(
        shell_dir.join(".cargo/config.toml"),
        "[target.x86_64-unknown-linux-gnu.ext-lib]\nrustc-link-lib = [\"ext\"]\n",
    )
    .unwrap();
    let with_machine = cargo_links_overrides(&shells_ws, &app_dir, None);
    assert_eq!(
        with_machine.classify("x86_64-unknown-linux-gnu", "ext-lib"),
        LinksOverrideKind::Machine
    );
    assert!(with_machine
        .config_files
        .contains(&shell_dir.join(".cargo/config.toml")));
    assert!(with_machine
        .absent_files
        .contains(&shell_dir.join(".cargo/config")));
    // Replay mode (`Some(&[])`) ignores ancestors above `<app>` while keeping
    // project overrides and adding only explicitly replayed machine overrides.
    let replayed = cargo_links_overrides(
        &shells_ws,
        &app_dir,
        Some(&[("aarch64-apple-ios".into(), "replayed-lib".into())]),
    );
    assert_eq!(
        replayed.classify("x86_64-unknown-linux-gnu", "native-lib"),
        LinksOverrideKind::Project
    );
    assert_eq!(
        replayed.classify("x86_64-unknown-linux-gnu", "ext-lib"),
        LinksOverrideKind::None
    );
    assert_eq!(
        replayed.classify("aarch64-apple-ios", "replayed-lib"),
        LinksOverrideKind::Machine
    );
}

/// Absent Cargo configs (`$CARGO_HOME/config{,.toml}`, `<app>/.exact/.cargo/...`,
/// absent optional `include`s, and ancestor `.cargo/config{,.toml}`) are
/// tracked via `exact-compat-input` without widening to directory watches,
/// while replay mode skips out-of-project includes and symlinks completely.
#[test]
fn watch_closure_never_widens_absent_cargo_configs_and_replay_blocks_out_of_project_includes() {
    let root = crate::TempDir(
        std::env::temp_dir().join(format!("exact-cfg-watch-{}", std::process::id())),
    );
    let outer = root.join("outer");
    let app_dir = outer.join("app");
    let shells_ws = app_dir.join(".exact/shells");
    let outside_inc = outer.join("outside-inc");
    let cargo_home_toml = root.join("cargo-home-toml");
    let cargo_home_empty = root.join("cargo-home-empty");
    let cargo_home_missing = root.join("cargo-home-missing");
    let ext_ws_parent = root.join("ext/a");
    let out_dir = root.join("target/out");
    for d in [
        shells_ws.as_path(),
        app_dir.join("data").as_path(),
        app_dir.join(".cargo").as_path(),
        outside_inc.as_path(),
        cargo_home_toml.as_path(),
        cargo_home_empty.as_path(),
        ext_ws_parent.as_path(),
        out_dir.as_path(),
    ] {
        std::fs::create_dir_all(d).unwrap();
    }
    let lock = shells_ws.join("Cargo.lock");
    std::fs::write(
        shells_ws.join("Cargo.toml"),
        "[workspace]\nresolver = \"2\"\n",
    )
    .unwrap();
    std::fs::write(&lock, "version = 4\n").unwrap();
    std::fs::write(app_dir.join("data/Cargo.toml"), "[package]\nname = \"d\"\n").unwrap();
    std::fs::write(cargo_home_toml.join("config.toml"), "# no overrides\n").unwrap();
    std::fs::write(
        app_dir.join(".cargo/config.toml"),
        "include = [{ path = \"../../outside-inc/local.toml\", optional = true }]\n",
    )
    .unwrap();

    // Live mode records absent `$CARGO_HOME/config{,.toml}` (whether
    // `$CARGO_HOME` has only `config.toml`, is empty, or does not exist) and
    // absent ancestor `.cargo/config{,.toml}` above `<app>`.
    let ov_toml =
        cargo_links_overrides_with_home(&shells_ws, &app_dir, None, Some(cargo_home_toml.clone()));
    assert!(ov_toml
        .absent_files
        .contains(&cargo_home_toml.join("config")));
    assert!(ov_toml.absent_files.contains(&outer.join(".cargo/config")));
    assert!(ov_toml
        .absent_files
        .contains(&outer.join(".cargo/config.toml")));
    assert!(ov_toml
        .absent_files
        .contains(&outside_inc.join("local.toml")));

    for home in [&cargo_home_empty, &cargo_home_missing] {
        let ov = cargo_links_overrides_with_home(&shells_ws, &app_dir, None, Some(home.clone()));
        assert!(ov.absent_files.contains(&home.join("config")));
        assert!(ov.absent_files.contains(&home.join("config.toml")));
        assert!(ov.absent_files.contains(&outer.join(".cargo/config")));
        assert!(ov.absent_files.contains(&outer.join(".cargo/config.toml")));
    }

    let meta = json!({
        "workspace_root": shells_ws,
        "workspace_members": [],
        "packages": [],
    });
    let mut watch = closure_inputs(
        &meta,
        &app_dir.join("data"),
        None,
        ClosureLocks {
            picked: Some(&lock),
            effective: Some(&lock),
            host_ws: None,
            links_configs: Some((&ov_toml.config_files, &ov_toml.absent_files)),
        },
        true,
        None,
    );
    // Add an absent workspace manifest alongside the absent Cargo configs to
    // verify manifests still widen while Cargo configs never do.
    let absent_manifest = ext_ws_parent.join("Cargo.toml");
    watch.absent_manifests.insert(absent_manifest.clone());

    let forbidden_dirs = [
        cargo_home_toml.clone(),
        app_dir.join(".exact"),
        shells_ws.clone(),
        outside_inc.clone(),
        outer.clone(),
    ];
    for managed in [true, false] {
        let lines = watch_closure_lines(
            &app_dir,
            Some(&lock),
            &watch,
            &out_dir,
            managed,
            Some(lock.as_os_str()),
        );
        let reruns: Vec<&Path> = lines
            .iter()
            .filter_map(|l| l.strip_prefix("cargo:rerun-if-changed=").map(Path::new))
            .collect();
        for dir in &forbidden_dirs {
            assert!(
                !reruns.contains(&dir.as_path()),
                "managed={managed}: watch_closure emitted directory rerun on {}",
                dir.display()
            );
        }
        // Workspace manifest still widens to `ext/a`.
        assert!(
            reruns.contains(&ext_ws_parent.as_path()),
            "managed={managed}: absent workspace manifest should still widen to {}",
            ext_ws_parent.display()
        );
        for expected_cfg in [
            cargo_home_toml.join("config"),
            app_dir.join(".exact/.cargo/config"),
            app_dir.join(".exact/.cargo/config.toml"),
            shells_ws.join(".cargo/config"),
            shells_ws.join(".cargo/config.toml"),
            app_dir.join(".cargo/config"),
            outside_inc.join("local.toml"),
            outer.join(".cargo/config"),
            outer.join(".cargo/config.toml"),
        ] {
            let meta_line = format!(
                "cargo:metadata=exact-compat-input={}",
                expected_cfg.display()
            );
            assert!(
                lines.iter().any(|l| l == &meta_line),
                "managed={managed}: missing `{meta_line}`"
            );
            if managed {
                assert!(
                    !reruns.contains(&expected_cfg.as_path()),
                    "managed build must not emit rerun-if-changed for absent config {}",
                    expected_cfg.display()
                );
            }
        }
    }

    // Replay mode (`Some(&[])`) must ignore an out-of-project `include` (and
    // any nested include back into the project, plus symlinks outside project)
    // before pushing `config_files`, extending `machine`, or recursing.
    std::fs::write(
        app_dir.join(".cargo/back-in-project.toml"),
        "[target.x86_64-unknown-linux-gnu.nested-lib]\nrustc-link-lib = [\"n\"]\n",
    )
    .unwrap();
    std::fs::write(
        outside_inc.join("local.toml"),
        "include = [\"../app/.cargo/back-in-project.toml\"]\n\
         [target.x86_64-unknown-linux-gnu.out-lib]\nrustc-link-lib = [\"o\"]\n",
    )
    .unwrap();
    let live =
        cargo_links_overrides_with_home(&shells_ws, &app_dir, None, Some(cargo_home_empty.clone()));
    assert_eq!(
        live.classify("x86_64-unknown-linux-gnu", "out-lib"),
        LinksOverrideKind::Machine
    );
    assert_eq!(
        live.classify("x86_64-unknown-linux-gnu", "nested-lib"),
        LinksOverrideKind::Machine
    );
    let replay = cargo_links_overrides_with_home(
        &shells_ws,
        &app_dir,
        Some(&[]),
        Some(cargo_home_empty.clone()),
    );
    assert_eq!(
        replay.classify("x86_64-unknown-linux-gnu", "out-lib"),
        LinksOverrideKind::None
    );
    assert_eq!(
        replay.classify("x86_64-unknown-linux-gnu", "nested-lib"),
        LinksOverrideKind::None
    );
    assert!(!replay
        .config_files
        .contains(&outside_inc.join("local.toml")));
    assert!(!replay
        .config_files
        .contains(&app_dir.join(".cargo/back-in-project.toml")));
    assert!(!replay
        .absent_files
        .contains(&cargo_home_empty.join("config")));
    assert!(!replay.absent_files.contains(&outer.join(".cargo/config")));

    #[cfg(unix)]
    {
        let sym = app_dir.join(".cargo/sym-outside.toml");
        std::os::unix::fs::symlink(outside_inc.join("local.toml"), &sym).unwrap();
        std::fs::write(
            app_dir.join(".cargo/config.toml"),
            "include = [\"sym-outside.toml\"]\n",
        )
        .unwrap();
        let replay_sym = cargo_links_overrides_with_home(
            &shells_ws,
            &app_dir,
            Some(&[]),
            Some(cargo_home_empty),
        );
        assert_eq!(
            replay_sym.classify("x86_64-unknown-linux-gnu", "out-lib"),
            LinksOverrideKind::None
        );
        assert_eq!(
            replay_sym.classify("x86_64-unknown-linux-gnu", "nested-lib"),
            LinksOverrideKind::None
        );
        assert!(!replay_sym.config_files.contains(&sym));
    }
}
