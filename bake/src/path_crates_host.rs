//! The machine a data crate's build ran on, effective target cfg deltas from
//! `CARGO_ENCODED_RUSTFLAGS`, and what Cargo needs to replay that build's graph
//! from another machine (LLP 1030.007 D3).
//!
//! Under Cargo's feature resolver v2, host units (build scripts, their
//! `[build-dependencies]`, proc-macros) are selected and feature-unified for
//! the build machine's triple, and an optional host dependency that only that
//! machine enables can turn on target features too. Target rustflags can also
//! add or remove `rustc --print=cfg` entries that later lock upgrades select on.
//! A publisher therefore asks Cargo itself, with this executable as Cargo's
//! `RUSTC_WORKSPACE_WRAPPER` answering for the recorded build host and target
//! cfg delta (`rustc_for_compat`).
use std::collections::{BTreeSet, HashSet};
use std::ffi::OsString;
use std::io::Write;
use std::process::{Command, ExitCode, Stdio};
use std::sync::Mutex;

/// The variable naming the build machine's triple when Cargo runs this
/// executable as `RUSTC_WORKSPACE_WRAPPER`.
pub const BUILD_HOST_RUSTC: &str = "EXACT_BAKE_RUSTC_HOST";

/// The variable naming the JSON target-cfg delta when Cargo runs this
/// executable as `RUSTC_WORKSPACE_WRAPPER` to replay `targetCfg`.
pub const TARGET_CFG_RUSTC: &str = "EXACT_BAKE_RUSTC_CFG";

/// Effective additions and removals to `rustc --print=cfg --target <target>`
/// caused by `CARGO_ENCODED_RUSTFLAGS`, independent of machine-local paths
/// or host-only rustflags (LLP 1030.007 D3).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TargetCfg {
    /// `cfg` lines added by target rustflags (sorted, deduplicated).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add: Vec<String>,
    /// `cfg` lines removed by target rustflags (sorted, deduplicated).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<String>,
}

impl TargetCfg {
    /// Whether this delta changes no `cfg` line.
    pub fn is_empty(&self) -> bool {
        self.add.is_empty() && self.remove.is_empty()
    }

    /// Reject empty lines or control characters that could inject extra lines
    /// into `rustc --print=cfg` output.
    pub fn validate(&self) -> Result<(), String> {
        for entry in self.add.iter().chain(self.remove.iter()) {
            if entry.is_empty() || entry.contains(['\n', '\r', '\0']) {
                return Err(format!("invalid targetCfg entry {entry:?}"));
            }
        }
        Ok(())
    }
}

/// How `CARGO_ENCODED_RUSTFLAGS` alters `rustc --print=cfg --target <target>`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum CfgDelta {
    /// No `CARGO_ENCODED_RUSTFLAGS`, or the flags leave `rustc --print=cfg` unchanged.
    Unchanged,
    /// Flags alter `rustc --print=cfg` by this exact delta.
    Changed(TargetCfg),
    /// Flags were non-UTF-8 or `rustc --print=cfg` failed: treat conservatively.
    Unknown,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct WrapperCfg {
    pub(super) mode: String,
    #[serde(default)]
    pub(super) add: Vec<String>,
    #[serde(default)]
    pub(super) remove: Vec<String>,
}

/// This machine's Rust host triple (`rustc -vV`'s `host:` line), cached once
/// per `RUSTC` binary.
pub(super) fn current_host() -> Option<String> {
    static ASKED: Mutex<Vec<(String, Option<String>)>> = Mutex::new(Vec::new());
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, triple)) = asked.iter().find(|(name, _)| *name == rustc) {
        return triple.clone();
    }
    let triple = Command::new(&rustc)
        .arg("-vV")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .find_map(|line| line.strip_prefix("host:"))
                .map(|rest| rest.trim().to_string())
                .filter(|t| t.contains('-'))
        });
    asked.push((rustc, triple.clone()));
    triple
}

/// Exact `rustc --print=cfg --target <target>` delta produced by
/// `CARGO_ENCODED_RUSTFLAGS`. Flags that leave `cfg` unchanged cannot select
/// `[target.'cfg(…)'.dependencies]`. An unreadable answer returns `Unknown`.
pub(super) fn target_cfg_delta(target: &str) -> CfgDelta {
    let Some(flags) = std::env::var_os("CARGO_ENCODED_RUSTFLAGS") else {
        return CfgDelta::Unchanged;
    };
    if flags.is_empty() {
        return CfgDelta::Unchanged;
    }
    let Some(flags) = flags.to_str() else {
        return CfgDelta::Unknown;
    };
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let cfg = |flags: &[&str]| {
        let output = Command::new(&rustc)
            .args(["--print=cfg", "--target", target])
            .args(flags)
            .output()
            .ok()
            .filter(|o| o.status.success())?;
        let text = String::from_utf8(output.stdout).ok()?;
        let lines: BTreeSet<String> = text
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        Some(lines)
    };
    let flags: Vec<&str> = flags.split('\x1f').collect();
    match (cfg(&[]), cfg(&flags)) {
        (Some(plain), Some(flagged)) => {
            let add: Vec<String> = flagged.difference(&plain).cloned().collect();
            let remove: Vec<String> = plain.difference(&flagged).cloned().collect();
            if add.is_empty() && remove.is_empty() {
                CfgDelta::Unchanged
            } else {
                CfgDelta::Changed(TargetCfg { add, remove })
            }
        }
        _ => CfgDelta::Unknown,
    }
}

fn exit_code_of(status: std::process::ExitStatus) -> ExitCode {
    ExitCode::from(
        status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .unwrap_or(1),
    )
}

/// Answer as rustc for Cargo's `RUSTC_WORKSPACE_WRAPPER` (`<rustc> <args>…`)
/// under `cargo tree`, rewriting `-vV` and host `--print` queries for
/// `EXACT_BAKE_RUSTC_HOST` and/or `--print=cfg` output for
/// `EXACT_BAKE_RUSTC_CFG`. `cargo tree` compiles nothing, so any other call
/// is refused.
pub fn rustc_for_compat(mut args: impl Iterator<Item = OsString>) -> ExitCode {
    let host = std::env::var_os(BUILD_HOST_RUSTC).filter(|v| !v.is_empty());
    let raw_cfg = std::env::var_os(TARGET_CFG_RUSTC).filter(|v| !v.is_empty());
    let refuse = |why: &str| {
        eprintln!("exact-bake as rustc wrapper: {why}");
        ExitCode::from(2)
    };
    let cfg: Option<WrapperCfg> = match raw_cfg {
        Some(raw) => match raw
            .to_str()
            .and_then(|s| serde_json::from_str::<WrapperCfg>(s).ok())
            .filter(|c| matches!(c.mode.as_str(), "target" | "host"))
        {
            Some(parsed) => Some(parsed),
            None => return refuse("invalid EXACT_BAKE_RUSTC_CFG"),
        },
        None => None,
    };
    let Some(rustc) = args.next() else {
        return refuse("Cargo named no rustc");
    };
    let args: Vec<OsString> = args.collect();
    let base_cmd = || {
        let mut command = Command::new(&rustc);
        command
            .env_remove(BUILD_HOST_RUSTC)
            .env_remove(TARGET_CFG_RUSTC);
        command
    };
    if args.len() == 1 && args[0] == "-vV" {
        let mut command = base_cmd();
        command.args(&args);
        let Some(host) = &host else {
            return match command.status() {
                Ok(status) => exit_code_of(status),
                Err(error) => refuse(&format!("{}: {error}", rustc.display())),
            };
        };
        let output = match command.output() {
            Ok(output) => output,
            Err(error) => return refuse(&format!("{}: {error}", rustc.display())),
        };
        if !output.status.success() {
            eprint!("{}", String::from_utf8_lossy(&output.stderr));
            return refuse("rustc -vV failed");
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let mut named = false;
        for line in text.lines() {
            if line.starts_with("host: ") {
                named = true;
                println!("host: {}", host.display());
            } else {
                println!("{line}");
            }
        }
        return if named {
            ExitCode::SUCCESS
        } else {
            refuse("rustc -vV named no host")
        };
    }
    let mut print_spans: Vec<(usize, usize, String)> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].to_str();
        if let Some(val) = arg.and_then(|s| s.strip_prefix("--print=")) {
            print_spans.push((i, i + 1, val.to_string()));
            i += 1;
        } else if arg == Some("--print") {
            let Some(val) = args.get(i + 1).and_then(|a| a.to_str()) else {
                return refuse("truncated --print flag");
            };
            print_spans.push((i, i + 2, val.to_string()));
            i += 2;
        } else {
            i += 1;
        }
    }
    if print_spans.is_empty() {
        return refuse("a call that is not a `--print` query");
    }
    let has_target = args.iter().any(|a| {
        a.to_str()
            .is_some_and(|s| s == "--target" || s.starts_with("--target="))
    });
    let apply_cfg = cfg.as_ref().filter(|c| match c.mode.as_str() {
        "target" => has_target,
        "host" => !has_target,
        _ => false,
    });
    let cfg_spans: Vec<(usize, usize)> = print_spans
        .iter()
        .filter(|(_, _, kind)| kind == "cfg")
        .map(|(s, e, _)| (*s, *e))
        .collect();
    let Some((cfg_delta, cfg_span)) =
        apply_cfg.and_then(|c| (cfg_spans.len() == 1).then(|| (c, cfg_spans[0])))
    else {
        if apply_cfg.is_some() && cfg_spans.len() > 1 {
            return refuse("multiple --print=cfg flags");
        }
        let mut command = base_cmd();
        command.args(&args);
        if !has_target {
            if let Some(host) = &host {
                command.arg("--target").arg(host);
            }
        }
        return match command.status() {
            Ok(status) => exit_code_of(status),
            Err(error) => refuse(&format!("{}: {error}", rustc.display())),
        };
    };
    if print_spans.last().map(|(s, e, _)| (*s, *e)) != Some(cfg_span) {
        return refuse("--print=cfg is not the last --print query");
    }
    let in_span = |idx: usize, (s, e): (usize, usize)| idx >= s && idx < e;
    if print_spans.len() > 1 {
        let mut command = base_cmd();
        for (idx, arg) in args.iter().enumerate() {
            if !in_span(idx, cfg_span) {
                command.arg(arg);
            }
        }
        if !has_target {
            if let Some(host) = &host {
                command.arg("--target").arg(host);
            }
        }
        let output = match command.stdin(Stdio::null()).output() {
            Ok(output) => output,
            Err(error) => return refuse(&format!("{}: {error}", rustc.display())),
        };
        if !output.status.success() {
            eprint!("{}", String::from_utf8_lossy(&output.stderr));
            return exit_code_of(output.status);
        }
        if let Err(error) = std::io::stdout().write_all(&output.stdout) {
            return refuse(&format!("stdout: {error}"));
        }
    }
    let mut cfg_cmd = base_cmd();
    for (idx, arg) in args.iter().enumerate() {
        if !print_spans.iter().any(|(s, e, _)| in_span(idx, (*s, *e))) {
            cfg_cmd.arg(arg);
        }
    }
    cfg_cmd.arg("--print=cfg");
    if !has_target {
        if let Some(host) = &host {
            cfg_cmd.arg("--target").arg(host);
        }
    }
    let output = match cfg_cmd.stdin(Stdio::null()).output() {
        Ok(output) => output,
        Err(error) => return refuse(&format!("{}: {error}", rustc.display())),
    };
    if !output.status.success() {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        return exit_code_of(output.status);
    }
    let Ok(text) = String::from_utf8(output.stdout) else {
        return refuse("rustc --print=cfg returned non-UTF-8");
    };
    let remove: HashSet<&str> = cfg_delta.remove.iter().map(String::as_str).collect();
    let mut present: HashSet<String> = HashSet::new();
    let mut stdout = std::io::stdout().lock();
    for line in text.lines() {
        if remove.contains(line) {
            continue;
        }
        present.insert(line.to_owned());
        if let Err(error) = writeln!(stdout, "{line}") {
            return refuse(&format!("stdout: {error}"));
        }
    }
    for line in &cfg_delta.add {
        if present.insert(line.clone()) {
            if let Err(error) = writeln!(stdout, "{line}") {
                return refuse(&format!("stdout: {error}"));
            }
        }
    }
    ExitCode::SUCCESS
}
