//! Mac benchmark carrier. @ref LLP 1149 S1.1, D12.
#![deny(unsafe_code)]

#[cfg(target_os = "macos")]
mod agent;
#[path = "../../../contract/cli/src/output.rs"]
mod output;
#[cfg(target_os = "macos")]
mod window;

pub use exact_painted::app::Services;

/// Mark the benchmark executable's entry on the linked probe's clock.
pub fn main_started() {
    output::blocking_output();
    #[cfg(target_os = "macos")]
    exact_ink::device::apple::trace_mark(c"boot main", || 0.);
}

/// Run a benchmark window over the app's baked plan, data source and services.
pub fn run<D: exact_runner::DataSource + Default + 'static>(
    name: &str,
    plan: &[u8],
    compat: &str,
    services: Services,
) -> i32 {
    if std::env::args().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "{name} — benchmark carrier (LLP 1149 S1.1)\n\
            Ink in a macOS CAMetalLayer; not a shipping Apple presenter.\n\
            EXACT_INK_DEVICE=metal|wgpu (default: metal)\n\
            EXACT_WINDOW_WIDTH / EXACT_WINDOW_HEIGHT: content size in points\n\
            EXACT_AGENT=1: agent JSON lines on stdin/stdout\n\
            EXACT_AGENT_SOCKET=<path>: agent JSON lines on a Unix socket\n\
            No IME, menus, dialogs or accessibility in this benchmark carrier."
        );
        return 0;
    }
    #[cfg(target_os = "macos")]
    {
        window::run::<D>(name, plan, compat, services)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (name, plan, compat, services);
        eprintln!("the benchmark carrier requires macOS");
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carrier_config_links_fold_accents_only_when_services_and_compat_admit_it() {
        if std::env::var_os("EXACT_TEST_APPLE_PAINTED_FOLD").is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::carrier_config_links_fold_accents_only_when_services_and_compat_admit_it",
                ])
                .env("EXACT_TEST_APPLE_PAINTED_FOLD", "1")
                .env("EXACT_PAINTER", "cpu")
                .env_remove("EXACT_PLAN")
                .env_remove("EXACT_DEV_PLAN")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        let plan = contract::compile("component App\n  view\n    text foldAccents(\"Café\")\n")
            .unwrap()
            .encode();
        let with = r#"{"inputs":{"platform":"macos","linked":["format","fold_accents"]}}"#;
        let without = r#"{"inputs":{"platform":"macos","linked":["format"]}}"#;
        let mut default_cfg =
            exact_painted::app::Config::from_bake::<true>(&plan, with, Services::default());
        assert!(exact_painted::app::boot_presenter::<()>(&mut default_cfg, (80., 80.)).is_err());
        let mut unlinked_cfg = exact_painted::app::Config::from_bake::<true>(
            &plan,
            without,
            Services::default().with_fold_accents(),
        );
        assert!(exact_painted::app::boot_presenter::<()>(&mut unlinked_cfg, (80., 80.)).is_err());
        let mut linked_cfg = exact_painted::app::Config::from_bake::<true>(
            &plan,
            with,
            Services::default().with_fold_accents(),
        );
        let (p, warning) =
            exact_painted::app::boot_presenter::<()>(&mut linked_cfg, (80., 80.)).unwrap();
        assert!(warning.is_none(), "{warning:?}");
        let root = p.host().roots()[0];
        assert_eq!(
            p.host().kernel().node(root).unwrap().text_runs()[0].text,
            "Cafe"
        );
        // A later unlinked boot in the same process must not inherit fold_accents.
        let mut after_default =
            exact_painted::app::Config::from_bake::<true>(&plan, with, Services::default());
        assert!(exact_painted::app::boot_presenter::<()>(&mut after_default, (80., 80.)).is_err());
        let mut after_unlinked = exact_painted::app::Config::from_bake::<true>(
            &plan,
            without,
            Services::default().with_fold_accents(),
        );
        assert!(exact_painted::app::boot_presenter::<()>(&mut after_unlinked, (80., 80.)).is_err());
    }
}
