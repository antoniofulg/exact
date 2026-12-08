use super::App;
use std::process::Command;

#[path = "../../../contract/cli/tests/it/nonblocking_output.rs"]
mod nonblocking_output;

#[test]
fn nonblocking_stdout_pipe_delivers_all_compat_json() {
    use std::fmt::Write as _;

    let app = App::new("nonblocking-stdout");
    app.write(
        "app.json",
        r#"{"app":{"id":"com.exact.nonblocking","name":"Nonblocking"},"rust":false,"deploy":{"store":{"linux":"0"}}}"#,
    );
    app.write("app.contract", "component App\n  view\n    text \"hi\"\n");
    let pad = "a".repeat(200);
    let mut grants = String::new();
    for i in 0..200 {
        let _ = writeln!(grants, "net.fetch https://example.com/{pad}-{i:03}");
    }

    nonblocking_output::assert_nonblocking_matches_blocking(
        || {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_exact-bake"));
            cmd.arg("compat").arg(&app.0).args([
                "--platform",
                "linux",
                "--grants",
                &grants,
                "--json",
            ]);
            cmd
        },
        nonblocking_output::Stream::Stdout,
    );
}
