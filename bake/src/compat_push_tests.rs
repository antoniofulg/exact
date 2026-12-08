use super::Manifest;
use serde_json::{json, Value};
use std::path::Path;

const GRANTS: &str = "device.notifications purpose.notifications\ndevice.push";

/// `@exact/push` installed beside the app as `interface` declares it.
fn install_push(app: &Path, interface: &Value) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages/push");
    let package = app.join("node_modules/@exact/push");
    for platform in ["apple", "android"] {
        std::fs::create_dir_all(package.join(platform)).unwrap();
        let manifest = Path::new(platform).join("exact.json");
        std::fs::copy(source.join(&manifest), package.join(&manifest)).unwrap();
    }
    std::fs::copy(source.join("package.json"), package.join("package.json")).unwrap();
    std::fs::write(package.join("exact.json"), interface.to_string()).unwrap();
}

/// The binary answers `pushSubscription` in the shape it was built with, and a
/// stream's cohort receipt is frozen: a binary answering another shape is
/// another cohort. The input is the declared source's answer, whatever else
/// the package declares, and an app without the package carries none.
#[test]
fn the_push_subscription_shape_is_a_compatibility_input() {
    let dir = std::env::temp_dir().join(format!("exact-compat-push-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let dir = crate::TempDir(dir);
    std::fs::create_dir_all(dir.0.join("strings")).unwrap();
    std::fs::write(
        dir.0.join("strings/en.json"),
        r#"{"purpose.notifications":"Alerts."}"#,
    )
    .unwrap();
    std::fs::write(
        dir.0.join("app.json"),
        r#"{"app":{"id":"com.example.pushcompat","name":"PushCompat"},"deploy":{"store":{"ios":"A","macos":"A","android":"A"}}}"#,
    )
    .unwrap();
    let manifest = Manifest::read(&dir.0).unwrap();
    // Reading the permission alone uses the package, which keeps all its names.
    std::fs::write(
        dir.0.join("app.contract"),
        "use pushPermissionState, PushPermissionStatus from \"@exact/push\"\ncomponent App\n  resource perm = pushPermissionState() as shape PushPermissionStatus\n  view\n    text perm.state\n",
    )
    .unwrap();
    let mut interface: Value = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages/push/exact.json"),
        )
        .unwrap(),
    )
    .unwrap();
    // A source named ahead of `pushSubscription` whose answer also has an `apple` record.
    interface["shapes"]["AppleDiagnostics"] = json!({"available": "bool"});
    interface["shapes"]["PushDiagnostics"] = json!({"apple": "option<AppleDiagnostics>"});
    interface["names"].as_array_mut().unwrap().push(json!({
        "source": "diagnostics", "answers": "PushDiagnostics",
        "substitute": {"default": {"apple": null}}
    }));
    let compat = |platform: &str, target: &str| {
        super::compatibility_id(&dir.0, platform, target, &manifest, Some(GRANTS), false).unwrap()
    };
    for (platform, target) in [
        ("ios", "aarch64-apple-ios"),
        ("macos", "aarch64-apple-darwin"),
        ("android", "aarch64-linux-android"),
    ] {
        install_push(&dir.0, &interface);
        let current = compat(platform, target);
        let subscription = current.inputs["pushSubscription"]["item"]["fields"].as_array();
        let apple = subscription.unwrap().iter().find(|f| f["name"] == "apple");
        let fields = apple.unwrap()["type"]["item"]["fields"].as_array().unwrap();
        let names: Vec<&str> = fields.iter().map(|f| f["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            ["appId", "deviceToken", "environment", "installationId"],
            "{platform}"
        );

        let mut before = interface.clone();
        before["shapes"]["ApplePushSubscription"]
            .as_object_mut()
            .unwrap()
            .remove("environment");
        install_push(&dir.0, &before);
        let earlier = compat(platform, target);
        assert_ne!(earlier.id, current.id, "{platform}");
        let mut rest = current.inputs.clone();
        rest["pushSubscription"] = earlier.inputs["pushSubscription"].clone();
        assert_eq!(rest, earlier.inputs, "{platform}: only the shape differs");
    }

    std::fs::write(
        dir.0.join("app.contract"),
        "component App\n  view\n    text \"hello\"\n",
    )
    .unwrap();
    let plain = compat("ios", "aarch64-apple-ios");
    assert!(plain.inputs.get("pushSubscription").is_none());
}

/// `quiet_push_when_shown: true` is baked into Info.plist and AndroidManifest.xml,
/// so enabling it changes the binary compatibility cohort on iOS, macOS and Android
/// while `false` matches absence and other targets are untouched (LLP 1133.004 §9 P5).
#[test]
fn quiet_push_when_shown_is_a_compatibility_input_on_supported_hosts() {
    let dir = std::env::temp_dir().join(format!("exact-compat-quiet-push-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let dir = crate::TempDir(dir);
    std::fs::create_dir_all(&dir.0).unwrap();
    std::fs::write(
        dir.0.join("app.contract"),
        "component App\n  view\n    text \"hello\"\n",
    )
    .unwrap();
    let write_manifest = |extra: Option<bool>| {
        let mut obj = json!({
            "app": { "id": "com.example.quietpush", "name": "QuietPush" },
            "deploy": { "store": { "ios": "A", "macos": "A", "android": "A", "windows": "0" } },
        });
        if let Some(flag) = extra {
            obj["quiet_push_when_shown"] = Value::Bool(flag);
        }
        std::fs::write(dir.0.join("app.json"), obj.to_string()).unwrap();
        Manifest::read(&dir.0).unwrap()
    };
    let absent = write_manifest(None);
    let disabled = write_manifest(Some(false));
    let enabled = write_manifest(Some(true));
    let compat = |platform: &str, target: &str, manifest: &Manifest| {
        super::compatibility_id(&dir.0, platform, target, manifest, None, false).unwrap()
    };
    for (platform, target) in [
        ("ios", "aarch64-apple-ios"),
        ("macos", "aarch64-apple-darwin"),
        ("android", "aarch64-linux-android"),
    ] {
        let a = compat(platform, target, &absent);
        let d = compat(platform, target, &disabled);
        let e = compat(platform, target, &enabled);
        assert_eq!(a.id, d.id, "{platform}: false matches absence");
        assert_eq!(a.inputs, d.inputs, "{platform}: false matches absence");
        assert!(a.inputs.get("quietPushWhenShown").is_none(), "{platform}");
        assert_ne!(a.id, e.id, "{platform}: true moves compatibility");
        assert_eq!(
            e.inputs["quietPushWhenShown"],
            Value::Bool(true),
            "{platform}"
        );
    }
    for (platform, target) in [
        ("ios", "aarch64-apple-tvos"),
        ("ios", "arm64_32-apple-watchos"),
        ("web", "wasm32-unknown-unknown"),
        ("linux", "x86_64-unknown-linux-gnu"),
        ("windows", "x86_64-pc-windows-msvc"),
    ] {
        let a = compat(platform, target, &absent);
        let e = compat(platform, target, &enabled);
        assert_eq!(a.id, e.id, "{platform}/{target}: unaffected");
        assert!(
            e.inputs.get("quietPushWhenShown").is_none(),
            "{platform}/{target}"
        );
    }
}
