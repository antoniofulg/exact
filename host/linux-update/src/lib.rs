//! Optional Linux delivery composition (LLP 1030 D4).
//! A binary-only app calls `exact_linux::run`; an update-capable app calls this crate.
#![deny(missing_docs)]
pub use exact_painted::{app::Services, Composed};
pub use exact_painted_update::Updates;
use exact_runner::{DataSource, Delivery};

/// Run the app with its update store attached before boot and the services its
/// bake selected.
pub fn run<D: DataSource + Default>(baked: &[u8], compat: &str, services: Services) -> i32 {
    run_composed::<D>(baked, compat, Default::default(), services)
}

/// [`run`] with the app's hatches (LLP 1075.003.000.001 §5), as
/// `exact_linux::run_with_hatches` takes them.
pub fn run_with_hatches<D: DataSource + Default, H: exact_painted::Hatches>(
    baked: &[u8],
    compat: &str,
    words: &'static [&'static str],
    services: Services,
) -> i32 {
    let composed = Composed {
        hatches: Some(exact_painted::hatches::install::<H>(words)),
        ..Default::default()
    };
    run_composed::<D>(baked, compat, composed, services)
}

/// [`run`] with what the app's build composed, as `exact_linux::run_composed`
/// takes it, and the services its bake selected.
pub fn run_composed<D: DataSource + Default>(
    baked: &[u8],
    compat: &str,
    composed: exact_painted::Composed,
    services: Services,
) -> i32 {
    #[cfg(target_os = "linux")]
    if let Some(code) = exact_linux::drag_copy_helper() {
        return code;
    }
    if exact_painted::app::print_baked_receipt(compat) {
        return 0;
    }
    if let Err(why) = exact_runner::delivery::refuse_analysis(compat) {
        eprintln!("exact: {why}");
        return 1;
    }
    if Delivery::default().with_compat(compat).store == '0' {
        eprintln!(
            "exact: this binary-only app must use the core host entry; regenerate the app entry"
        );
        return 1;
    }
    let started = std::time::Instant::now();
    let mut config = exact_painted::app::Config::from_bake::<true>(baked, compat, services);
    config.read_linux_launch();
    config.hatches = composed.hatches;
    config.packages = composed.packages;
    let base = exact_painted::picker::xdg_base("XDG_DATA_HOME", ".local/share");
    match Updates::open(compat, baked, &config.assets, base.as_deref()) {
        Ok(updates) => config.use_updates(Box::new(updates), baked),
        Err(error) => eprintln!("exact update: {error}"),
    }
    exact_linux::run_config::<D>(&mut config, started)
}

#[cfg(test)]
mod app_tests;

/// A test's directory, removed when dropped, so a test that fails or panics
/// leaves nothing in the system temp directory.
#[cfg(test)]
pub(crate) struct TempDir(pub(crate) std::path::PathBuf);

#[cfg(test)]
impl std::ops::Deref for TempDir {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

#[cfg(test)]
impl AsRef<std::path::Path> for TempDir {
    fn as_ref(&self) -> &std::path::Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod fold_tests {
    #[test]
    fn run_composed_links_fold_accents_from_services() {
        if let Ok(mode) = std::env::var("EXACT_TEST_LINUX_UPDATE_FOLD") {
            let plan = contract::compile("component App\n  view\n    text foldAccents(\"Café\")\n")
                .expect("compile foldAccents fixture")
                .encode();
            let compat = r#"{"id":"fixture00000000","inputs":{"app":"com.exact.fixture","platform":"linux","trust":"development","store":{"L":"A"},"linked":["format","fold_accents"]}}"#;
            let linked = mode == "linked";
            let services = if linked {
                super::Services::default().with_fold_accents()
            } else {
                super::Services::default()
            };
            let code = super::run_composed::<()>(&plan, compat, Default::default(), services);
            assert_eq!(code, if linked { 0 } else { 1 });
            return;
        }
        let exe = std::env::current_exe().expect("test executable");
        let spawn = |mode: &str| {
            use std::io::Write;
            use std::process::{Command, Stdio};
            let home = super::TempDir(std::env::temp_dir().join(format!(
                "exact-linux-update-fold-{mode}-{}",
                std::process::id()
            )));
            std::fs::create_dir_all(&home).unwrap();
            let mut child = Command::new(&exe)
                .args([
                    "--exact",
                    "fold_tests::run_composed_links_fold_accents_from_services",
                    "--nocapture",
                ])
                .env("EXACT_TEST_LINUX_UPDATE_FOLD", mode)
                .env("EXACT_AGENT", "1")
                .env("HOME", &*home)
                .env_remove("XDG_DATA_HOME")
                .env_remove("DISPLAY")
                .env_remove("WAYLAND_DISPLAY")
                .env_remove("WAYLAND_SOCKET")
                .env_remove("EXACT_VNC")
                .env_remove("EXACT_DRM")
                .env_remove("EXACT_PLAN")
                .env_remove("EXACT_DEV_PLAN")
                .env_remove("EXACT_SMOKE")
                .env_remove("EXACT_SHOT")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("spawn linux-update fold test subprocess");
            child
                .stdin
                .take()
                .unwrap()
                .write_all(b"{\"op\":\"tree\"}\n")
                .unwrap();
            child
                .wait_with_output()
                .expect("wait for linux-update fold test subprocess")
        };

        let linked = spawn("linked");
        let linked_out = String::from_utf8_lossy(&linked.stdout);
        let linked_err = String::from_utf8_lossy(&linked.stderr);
        assert!(
            linked.status.success(),
            "stdout={linked_out}\nstderr={linked_err}"
        );
        assert!(linked_out.contains("\"Cafe\""), "stdout={linked_out}");

        let unlinked = spawn("unlinked");
        let unlinked_out = String::from_utf8_lossy(&unlinked.stdout);
        let unlinked_err = String::from_utf8_lossy(&unlinked.stderr);
        assert!(
            unlinked.status.success(),
            "stdout={unlinked_out}\nstderr={unlinked_err}"
        );
        assert!(
            unlinked_err.contains("fold_accents"),
            "stderr={unlinked_err}"
        );
    }
}
