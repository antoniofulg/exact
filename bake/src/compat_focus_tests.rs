use super::super::{compatibility_digest, compatibility_id, compatibility_with_trust};
use super::{app, Manifest};

#[test]
fn scroll_and_focus_command_shapes_require_a_new_binary_cohort() {
    use sha2::{Digest, Sha256};
    let digest = |list_shape: &str, focus_shape: &str| {
        let mut h = Sha256::new();
        for name in contract_syntax::HOST_COMMANDS {
            let shape = match *name {
                "share" => "3",
                "showFile" => "2",
                "stopSounds" => "1",
                "setSounds" => "5",
                "playSounds" => "1:4|5|6",
                "playSound" => "6",
                "sendMIDI" => "3",
                "scrollBy" => "2|3",
                "scrollIntoView" => list_shape,
                "saveFile" => "3|4",
                "focus" => focus_shape,
                _ => "positional",
            };
            h.update(format!("{name}:{shape}\n"));
        }
        h.finalize()[..16]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let dir = app("scroll-offset-cohort");
    let manifest = Manifest::read(&dir).unwrap();
    let current = compatibility_with_trust(
        &dir,
        "macos",
        "aarch64-apple-darwin",
        &manifest,
        Some(""),
        "development",
    )
    .unwrap();
    let mut previous = current.inputs.clone();
    assert_eq!(current.inputs["commands"], digest("4|7", "0|1|2"));
    for (scroll, focus) in [("4|6", "0|1|2"), ("4|7", "positional")] {
        previous["commands"] = serde_json::json!(digest(scroll, focus));
        assert_ne!(current.id, compatibility_digest(&previous));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn platform_compatibility_checks_focus_prevent_scroll() {
    let dir = app("focus-prevent-scroll");
    let mut manifest = Manifest::read(&dir).unwrap();
    manifest.json["deploy"]["store"] = serde_json::json!({"windows": "0"});
    for (command, refuses_tvos) in [
        (r#"focus("f", preventScroll=true)"#, true),
        (r#"focus("f", preventScroll=false)"#, true),
        (r#"focus("f", preventScroll=(not quiet))"#, true),
        ("focus(\"f\")\n    focus()", false),
    ] {
        let source = format!(
            r#"component App
  state quiet = true
  action go
    {command}
  view
    column
      input id="f" value=""
"#
        );
        std::fs::write(dir.join("app.contract"), source).unwrap();
        for (platform, target, refuses) in [
            ("ios", "aarch64-apple-tvos-sim", refuses_tvos),
            ("ios", "aarch64-apple-tvos", refuses_tvos),
            ("ios", "aarch64-apple-ios-sim", false),
            ("macos", "aarch64-apple-darwin", false),
            ("linux", "x86_64-unknown-linux-gnu", false),
            ("windows", "x86_64-pc-windows-msvc", false),
            ("android", "aarch64-linux-android", false),
            ("web", "wasm32-unknown-unknown", false),
        ] {
            let res = compatibility_id(&dir, platform, target, &manifest, Some(""), false);
            if refuses {
                let err = res.unwrap_err();
                assert!(
                    err.contains("preventScroll") && err.contains("tvOS"),
                    "{target}: {err}"
                );
            } else {
                res.unwrap_or_else(|e| panic!("{platform}/{target} should accept: {e}"));
            }
        }
    }
    // A game entry (`app/app.contract`) is checked the same way as a root entry.
    let game = dir.join("app");
    std::fs::create_dir(&game).unwrap();
    std::fs::write(
        game.join("app.contract"),
        "component App\n  action go\n    focus(\"f\", preventScroll=true)\n  view\n    input id=\"f\" value=\"\"\n",
    )
    .unwrap();
    std::fs::remove_file(dir.join("app.contract")).unwrap();
    let err = compatibility_id(
        &dir,
        "ios",
        "aarch64-apple-tvos",
        &manifest,
        Some(""),
        false,
    )
    .unwrap_err();
    assert!(
        err.contains("preventScroll") && err.contains("tvOS"),
        "{err}"
    );
    // A watch entry using `preventScroll` is refused at build time, while a phone
    // `app.contract` using `preventScroll` beside a clean watch entry stays valid.
    std::fs::remove_dir_all(&game).unwrap();
    std::fs::write(
        dir.join("app.contract"),
        "component App\n  action go\n    focus(\"f\", preventScroll=true)\n  view\n    input id=\"f\" value=\"\"\n",
    )
    .unwrap();
    manifest.json["watch"] = serde_json::json!({
        "source": "watch.contract",
        "component": "AppWatch",
    });
    std::fs::write(
        dir.join("app.json"),
        serde_json::to_vec(&manifest.json).unwrap(),
    )
    .unwrap();
    let manifest = Manifest::read(&dir).unwrap();
    std::fs::write(
        dir.join("watch.contract"),
        "component AppWatch\n  action go\n    focus(\"f\", preventScroll=true)\n  view\n    column\n      input id=\"f\" value=\"\"\n      button press=go\n        text \"Go\"\n",
    )
    .unwrap();
    for target in [
        "aarch64-apple-watchos-sim",
        "aarch64-apple-watchos",
        "aarch64-apple-ios-sim",
    ] {
        let err = compatibility_id(&dir, "ios", target, &manifest, Some(""), false).unwrap_err();
        assert!(
            err.contains("preventScroll") && err.contains("watchOS"),
            "{target}: {err}"
        );
    }
    std::fs::write(
        dir.join("watch.contract"),
        "component AppWatch\n  action go\n    focus(\"f\")\n  view\n    column\n      input id=\"f\" value=\"\"\n      button press=go\n        text \"Go\"\n",
    )
    .unwrap();
    for target in [
        "aarch64-apple-watchos-sim",
        "aarch64-apple-watchos",
        "aarch64-apple-ios-sim",
    ] {
        compatibility_id(&dir, "ios", target, &manifest, Some(""), false)
            .unwrap_or_else(|e| panic!("{target} should accept clean watch entry: {e}"));
    }
    std::fs::remove_dir_all(dir).unwrap();
}
