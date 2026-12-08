//! Running and parsing `cargo tree` for `dataCrate` closure resolution
//! (LLP 1030.007 D3).
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::host::{TargetCfg, WrapperCfg, BUILD_HOST_RUSTC, TARGET_CFG_RUSTC};
use super::{canonical, HostFeatures, CRATES_IO_SOURCE};

/// Wrapper configuration for `host_tree`: an optional foreign build-machine
/// triple and the `exact-bake` executable answering as `RUSTC_WORKSPACE_WRAPPER`.
#[derive(Clone, Copy)]
pub(crate) struct TreeEnv<'a> {
    pub(crate) foreign_host: Option<&'a str>,
    pub(crate) wrapper: Option<&'a Path>,
}

/// Target rustflags or replayed `TargetCfg` applied to `host_tree`.
#[derive(Clone, Copy)]
pub(crate) enum TreeFlags<'a> {
    None,
    Encoded(&'a OsStr),
    TargetCfg(&'a TargetCfg),
}

/// Cargo's resolved tree for `host_manifest` (selected explicitly with
/// `-p host_pkg_spec` so `[workspace] default-members` cannot redirect it)
/// built for `target` (or without `--target` when `None`, where rustflags also
/// reach host units) with `features`, normal and build edges, run from
/// `workspace_root` so Cargo loads that workspace's configuration whatever the
/// caller's directory. With `TreeFlags::None`, `CARGO_ENCODED_RUSTFLAGS` is
/// cleared; with `TreeFlags::Encoded` or `TreeFlags::TargetCfg`, Cargo runs
/// with those flags or cfg delta via `rustc_for_compat`. `Ok(None)` when Cargo
/// cannot resolve it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn host_tree(
    host_manifest: &Path,
    host_pkg_spec: &str,
    workspace_root: &Path,
    target: Option<&str>,
    features: &HostFeatures,
    tree_env: TreeEnv<'_>,
    rustflags: TreeFlags<'_>,
) -> Result<Option<String>, String> {
    if let Some(target) = target {
        debug_assert!(
            target.contains('-'),
            "`all`, `host` and placeholders are no triple"
        );
    }
    debug_assert!(!host_pkg_spec.is_empty());
    let needs_wrapper =
        tree_env.foreign_host.is_some() || matches!(rustflags, TreeFlags::TargetCfg(_));
    if needs_wrapper && tree_env.wrapper.is_none() {
        return Ok(None);
    }
    let manifest = std::path::absolute(host_manifest)
        .map_err(|e| format!("{}: {e}", host_manifest.display()))?;
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = std::process::Command::new(cargo);
    command
        .current_dir(workspace_root)
        .args([
            "tree",
            "--offline",
            "--locked",
            "--color",
            "never",
            "--manifest-path",
        ])
        .arg(&manifest)
        .args(["-p", host_pkg_spec]);
    if let HostFeatures::Explicit(list) = features {
        command.arg("--no-default-features");
        if !list.is_empty() {
            command.args(["--features", &list.join(",")]);
        }
    }
    command.args(["-e", "normal,build"]);
    if let Some(target) = target {
        command.args(["--target", target]);
    }
    command.args([
        "--prefix",
        "indent",
        "--charset",
        "ascii",
        "-f",
        "{p}\t{f}\t",
    ]);
    command
        .env_remove(BUILD_HOST_RUSTC)
        .env_remove(TARGET_CFG_RUSTC);
    match rustflags {
        TreeFlags::Encoded(flags) => {
            command
                .env("CARGO_ENCODED_RUSTFLAGS", flags)
                .env("CARGO_CACHE_RUSTC_INFO", "0");
        }
        TreeFlags::TargetCfg(cfg) => {
            let payload = WrapperCfg {
                mode: if target.is_some() { "target" } else { "host" }.to_string(),
                add: cfg.add.clone(),
                remove: cfg.remove.clone(),
            };
            let encoded = serde_json::to_string(&payload)
                .map_err(|e| format!("encode targetCfg wrapper payload: {e}"))?;
            command
                .env("CARGO_ENCODED_RUSTFLAGS", "")
                .env(TARGET_CFG_RUSTC, encoded)
                .env("CARGO_CACHE_RUSTC_INFO", "0");
        }
        TreeFlags::None => {
            command.env("CARGO_ENCODED_RUSTFLAGS", "");
        }
    }
    if needs_wrapper {
        let wrapper = tree_env.wrapper.expect("checked above");
        // Cargo caches rustc's answers by the rustc it runs, not by the
        // variables that pick the triple or cfg delta. Setting
        // `RUSTC_WRAPPER=""` also disables `CARGO_BUILD_RUSTC_WRAPPER` and
        // `[build] rustc-wrapper` (such as `sccache`).
        command
            .env("RUSTC_WORKSPACE_WRAPPER", wrapper)
            .env("CARGO_CACHE_RUSTC_INFO", "0")
            .env("RUSTC_WRAPPER", "");
        if let Some(triple) = tree_env.foreign_host {
            command.env(BUILD_HOST_RUSTC, triple);
        }
    }
    let output = command.output().map_err(|e| format!("cargo tree: {e}"))?;
    if !output.status.success() {
        return Ok(None);
    }
    Ok(String::from_utf8(output.stdout).ok())
}

/// The features Cargo activated on the tree's root, the host crate.
pub(super) fn root_features(tree: &str) -> Option<BTreeSet<&str>> {
    let mut fields = tree.lines().next()?.split('\t');
    let (_, features) = (fields.next()?, fields.next()?);
    Some(features.split(',').filter(|f| !f.is_empty()).collect())
}

pub(super) struct PkgInfo<'a> {
    pub(super) id: &'a str,
    pub(super) name: &'a str,
    pub(super) version: &'a str,
    pub(super) source: Option<&'a str>,
    pub(super) label: String,
    pub(super) dir: Option<PathBuf>,
    pub(super) is_proc_macro: bool,
    pub(super) has_build_script: bool,
    pub(super) links: Option<&'a str>,
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub(super) struct TreeKey<'a> {
    pub(super) id: &'a str,
    pub(super) features: String,
    pub(super) for_host: bool,
}

pub(super) struct ParsedTree<'a> {
    pub(super) root: TreeKey<'a>,
    pub(super) normal_edges: HashMap<TreeKey<'a>, Vec<TreeKey<'a>>>,
    pub(super) build_edges: HashMap<TreeKey<'a>, Vec<TreeKey<'a>>>,
    pub(super) nodes: HashSet<TreeKey<'a>>,
    pub(super) locals: HashSet<&'a str>,
}

fn git_spec_matches(desc: &str, src: &str) -> bool {
    let Some(src) = src.strip_prefix("git+") else {
        return false;
    };
    let (Some((src_url, src_rev)), Some((desc_url, desc_rev))) =
        (src.split_once('#'), desc.split_once('#'))
    else {
        return false;
    };
    !desc_rev.is_empty()
        && src_rev.starts_with(desc_rev)
        && (desc_url == src_url || src_url.split('?').next() == desc_url.split('?').next())
}

fn match_package<'a>(
    spec: &str,
    by_nv: &HashMap<(&str, &str), Vec<&PkgInfo<'a>>>,
) -> Option<&'a str> {
    let (name, rest) = spec.split_once(' ')?;
    let (ver, rest) = match rest.split_once(' ') {
        Some((v, s)) => (v, Some(s)),
        None => (rest, None),
    };
    let version = ver.strip_prefix('v')?;
    // Cargo writes `(proc-macro)` after `v<ver>` and before any path/source
    // parenthetical (e.g. `widget v0.1.0 (proc-macro) (/path/to/widget)`).
    let suffix = rest.and_then(|s| {
        if s == "(proc-macro)" {
            None
        } else {
            Some(s.strip_prefix("(proc-macro) ").unwrap_or(s))
        }
    });
    let candidates = by_nv.get(&(name, version))?;
    let detail = match suffix {
        None => None,
        Some(s) => Some(s.strip_prefix('(')?.strip_suffix(')')?),
    };
    let mut matched = candidates.iter().filter(|pkg| match (detail, pkg.source) {
        (None, Some(src)) => src == CRATES_IO_SOURCE,
        (Some(path), None) => pkg.dir.as_deref() == Some(canonical(Path::new(path)).as_path()),
        (Some(desc), Some(src)) if src.starts_with("git+") => git_spec_matches(desc, src),
        (Some(_), Some(src)) => src != CRATES_IO_SOURCE && !src.starts_with("git+"),
        _ => false,
    });
    let first = matched.next()?;
    matched.next().is_none().then_some(first.id)
}

fn parse_indent(head: &str) -> Option<(usize, &str)> {
    let bytes = head.as_bytes();
    let mut i = 0;
    while i + 4 <= bytes.len() {
        match &bytes[i..i + 4] {
            b"|   " | b"    " => i += 4,
            b"|-- " | b"`-- " => return Some((i / 4 + 1, &head[i + 4..])),
            _ => return None,
        }
    }
    None
}

/// Parse one `cargo tree -f '{p}\t{f}\t'` output, keeping target (`!for_host`)
/// and host (`for_host`) occurrences as distinct keys.
pub(super) fn parse_tree<'a>(
    tree: &str,
    host_id: &str,
    packages: &HashMap<&'a str, PkgInfo<'a>>,
    by_nv: &HashMap<(&str, &str), Vec<&PkgInfo<'a>>>,
) -> Option<ParsedTree<'a>> {
    let mut normal_edges: HashMap<TreeKey<'a>, Vec<TreeKey<'a>>> = HashMap::new();
    let mut build_edges: HashMap<TreeKey<'a>, Vec<TreeKey<'a>>> = HashMap::new();
    let mut nodes: HashSet<TreeKey<'a>> = HashSet::new();
    let mut locals: HashSet<&'a str> = HashSet::new();
    let mut root: Option<TreeKey<'a>> = None;
    let mut stack: Vec<(usize, TreeKey<'a>, bool, bool)> = Vec::new();
    for line in tree.lines() {
        if line.is_empty() {
            continue;
        }
        if let Some(prefix) = line.strip_suffix("[build-dependencies]") {
            if !prefix.bytes().all(|b| b == b' ' || b == b'|') || prefix.len() % 4 != 0 {
                return None;
            }
            let parent_depth = prefix.len() / 4;
            while stack.last().is_some_and(|(d, _, _, _)| *d > parent_depth) {
                stack.pop();
            }
            let (d, _, _, in_build) = stack.last_mut()?;
            if *d != parent_depth {
                return None;
            }
            *in_build = true;
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(head), Some(raw_feats), Some(tail), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let tail = tail.trim();
        let deduped = tail == "(*)";
        if !tail.is_empty() && !deduped {
            return None;
        }
        let (depth, spec) = if stack.is_empty() {
            (0, head)
        } else {
            parse_indent(head)?
        };
        while stack.last().is_some_and(|(d, _, _, _)| *d >= depth) {
            stack.pop();
        }
        let pkg_id = match_package(spec, by_nv)?;
        let for_host = if let Some((parent_depth, _, parent_for_host, parent_build)) = stack.last()
        {
            if *parent_depth + 1 != depth {
                return None;
            }
            *parent_for_host || *parent_build || packages[pkg_id].is_proc_macro
        } else {
            if pkg_id != host_id || root.is_some() {
                return None;
            }
            false
        };
        let mut feat_list: Vec<&str> = raw_feats.split(',').filter(|s| !s.is_empty()).collect();
        feat_list.sort_unstable();
        feat_list.dedup();
        let key = TreeKey {
            id: pkg_id,
            features: feat_list.join(","),
            for_host,
        };
        if let Some((_, parent_key, _, parent_build)) = stack.last() {
            let map = if *parent_build {
                &mut build_edges
            } else {
                &mut normal_edges
            };
            map.entry(parent_key.clone()).or_default().push(key.clone());
        } else {
            root = Some(key.clone());
        }
        // `(*)` repeats a node printed above, on the same side: under
        // `--target`, Cargo keys its nodes by compile kind.
        if deduped {
            if !nodes.contains(&key) {
                return None;
            }
        } else {
            nodes.insert(key.clone());
        }
        if packages[pkg_id].source.is_none() {
            locals.insert(pkg_id);
        }
        stack.push((depth, key, for_host, false));
    }
    Some(ParsedTree {
        root: root?,
        normal_edges,
        build_edges,
        nodes,
        locals,
    })
}

/// Every target-side (`!for_host`) node matching `data_id` reached from
/// `tree.root` over normal non-proc-macro edges.
pub(super) fn find_data_starts<'a>(
    tree: &ParsedTree<'a>,
    data_id: &str,
    packages: &HashMap<&'a str, PkgInfo<'a>>,
) -> Vec<TreeKey<'a>> {
    let mut seen = HashSet::new();
    let mut queue = vec![tree.root.clone()];
    let mut starts = Vec::new();
    let max_nodes = tree.nodes.len();
    while let Some(node) = queue.pop() {
        if !seen.insert(node.clone()) {
            continue;
        }
        debug_assert!(seen.len() <= max_nodes);
        if node.id == data_id {
            starts.push(node.clone());
        }
        for child in tree.normal_edges.get(&node).into_iter().flatten() {
            if !child.for_host && !packages[child.id].is_proc_macro {
                queue.push(child.clone());
            }
        }
    }
    starts
}
