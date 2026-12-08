use super::*;

#[test]
fn plist_keys_ignore_translation_prose_and_keep_library_calls() {
    let dir = crate::TempDir(
        std::env::temp_dir().join(format!("exact-plist-sources-{}", std::process::id())),
    );
    let put = |path: &str, text: &str| {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    put("node_modules/@exact/.keep", "");
    std::os::unix::fs::symlink(
        repo.join("packages/geolocation"),
        dir.join("node_modules/@exact/geolocation"),
    )
    .unwrap();
    put(
        "package.json",
        r#"{"dependencies":{"@exact/geolocation":"1.0.0","@repro/lib":"1.0.0"}}"#,
    );
    put(
        "node_modules/@repro/lib/package.json",
        r#"{"name":"@repro/lib","version":"1.0.0","exports":{".":"./index.contract"},"dependencies":{"@exact/geolocation":"1.0.0"}}"#,
    );
    put(
        "node_modules/@repro/lib/index.contract",
        "use requestPreciseLocation, GeolocationStatus from \"@exact/geolocation\"\ncomponent Locate\n  mutation precise as shape GeolocationStatus\n  action ask\n    send precise = requestPreciseLocation(purposeKey=\"nav\")\n  view\n    button press=ask\n      text \"Locate\"\n",
    );
    put("app.contract", "use Locate from \"@repro/lib\"\n");
    put(
        "app.json",
        r#"{"app":{"id":"com.example.plist","name":"Plist"},"watch":{"source":"wrist.contract","component":"Watch"}}"#,
    );
    put(
        "wrist.contract",
        "use Help from \"@repro/watch-help\"\ncomponent Watch\n  view\n    Help()\n",
    );
    put(
        "node_modules/@repro/watch-help/package.json",
        r#"{"name":"@repro/watch-help","version":"1.0.0","exports":"./help.contract"}"#,
    );
    put(
        "node_modules/@repro/watch-help/help.contract",
        "component Help\n  view\n    text \"Example: requestPreciseLocation(purposeKey='example')\"\n",
    );
    put(
        "strings/en.json",
        r#"{"nav":"Precise location for navigation.","help":"Example: requestPreciseLocation(purposeKey='example')"}"#,
    );
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let plan = contract::compile_path(&dir.join("app.contract")).unwrap();
    std::fs::write(out.join("app.plan"), plan.encode()).unwrap();
    let manifest = Manifest::read(&dir).unwrap();
    let entries = contract::snapshot::compile_entries(&dir, &manifest).unwrap();
    let mut compat = Compat {
        id: String::new(),
        inputs: json!({"store":{"L":"0"}}),
        channel: String::new(),
        origin: None,
        activate: "next-launch".into(),
        check_interval: None,
        target: String::new(),
        embedded: json!({"version":"2.3.4","buildNumber":"56"}),
        reach: Value::Null,
        painter: None,
        window_controls_overlay: false,
        game: false,
        host_work: false,
        data_crate_replay: Default::default(),
    };
    emit(
        &mut compat,
        "development",
        &dir,
        ("macos", "aarch64-apple-darwin"),
        &manifest,
        &out,
        &entries,
        None,
    )
    .unwrap();
    assert_eq!(compat.embedded["version"], "2.3.4");
    assert_eq!(compat.embedded["buildNumber"], "56");
    let result = crate::bun()
        .args([
            "--eval",
            r#"
        import assert from 'node:assert/strict';
        import {readFileSync} from 'node:fs';
        import {modulePlist} from './host/apple/plist.mjs';
        import {infoPlist} from './host/apple/build.mjs';
        const dir = process.argv[1];
        const graph = JSON.parse(readFileSync(dir + '/out/artifacts.json', 'utf8'));
        const app = {id:'com.example.plist', displayName:'Plist', dir, manifest:{host:{}}};
        const reach = modulePlist(app, null, 'ios', graph.extensions, graph.contractSources);
        const plist = infoPlist(app, false, {reach});
        assert.match(plist, /<key>nav<\/key>/);
        assert.doesNotMatch(plist, /<key>example<\/key>/);
        assert.ok(graph.contractSources.every(p => p.endsWith('.contract')));
    "#,
        ])
        .arg(&*dir)
        .current_dir(repo)
        .output()
        .unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
