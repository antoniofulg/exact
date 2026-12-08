use super::*;
use std::collections::BTreeMap;

fn plan(source: &str) -> exact_plan::Plan {
    contract::compile(source).unwrap()
}

fn manifest(json: serde_json::Value) -> contract::Manifest {
    contract::Manifest {
        json,
        id: "test.android.compat".into(),
        name: "Test".into(),
        declared: true,
    }
}

fn uses(linked: &serde_json::Value) -> Vec<String> {
    let names = linked["uses"].as_array().unwrap().iter();
    names.map(|u| u.as_str().unwrap().to_owned()).collect()
}

#[test]
fn an_apk_takes_a_generation_that_first_drops_or_drags_out() {
    let empty_manifest = manifest(serde_json::json!({}));
    let empty_entries = BTreeMap::new();
    let installed = uses(
        &android_linked(
            Path::new(""),
            &plan("component A\n  view\n    text \"No drags here\"\n"),
            &empty_manifest,
            &empty_entries,
            None,
        )
        .unwrap(),
    );
    for later in [
        "component A\n  state n = 0\n  action took(e: DragEvent)\n    n = n + 1\n  view\n    column drop=took\n",
        "component A\n  view\n    column draggable=true dataTransfer=DataTransfer(text=\"Fuji\")\n      text \"Card\"\n",
    ] {
        for need in android_uses(&plan(later)) {
            assert!(installed.iter().any(|have| have == need), "{need} is not in {installed:?}: {later}");
        }
    }
    // `foldAccents` is linked by use on Android, not unconditionally in every APK.
    assert!(!installed.iter().any(|have| have == "fold_accents"));
    let folded = uses(
        &android_linked(
            Path::new(""),
            &plan("component A\n  view\n    text foldAccents(\"é\")\n"),
            &empty_manifest,
            &empty_entries,
            None,
        )
        .unwrap(),
    );
    assert!(folded.iter().any(|have| have == "fold_accents"));
}

#[test]
fn android_linked_includes_ahead_of_use_fold_accents_and_android_widgets() {
    let plain = plan("component A\n  view\n    text \"plain\"\n");
    let fold = plan("component W\n  view\n    text foldAccents(\"Café\")\n");
    let empty_entries = BTreeMap::new();
    let ahead = uses(
        &android_linked(
            Path::new(""),
            &plain,
            &manifest(serde_json::json!({ "link": ["fold_accents"] })),
            &empty_entries,
            None,
        )
        .unwrap(),
    );
    assert!(ahead.iter().any(|have| have == "fold_accents"), "{ahead:?}");

    let entry = |families: &[&str]| {
        let widget = manifest(serde_json::json!({
            "widgets": [{
                "kind": "summary",
                "component": "W",
                "props": "WProps",
                "refresh": "refreshW",
                "families": families,
                "title": "Summary",
                "description": "Summary",
                "preview": {}
            }]
        }))
        .widgets()
        .unwrap()
        .remove(0);
        let mut entries = BTreeMap::new();
        entries.insert(
            "summary".into(),
            contract::snapshot::Entry {
                declaration: contract::snapshot::Declaration::Widget(widget),
                plan: fold.clone(),
            },
        );
        entries
    };
    let ios_only = uses(
        &android_linked(
            Path::new(""),
            &plain,
            &manifest(serde_json::json!({})),
            &entry(&["accessoryCircular"]),
            None,
        )
        .unwrap(),
    );
    assert!(
        !ios_only.iter().any(|have| have == "fold_accents"),
        "{ios_only:?}"
    );
    let android_widget = uses(
        &android_linked(
            Path::new(""),
            &plain,
            &manifest(serde_json::json!({})),
            &entry(&["systemSmall"]),
            None,
        )
        .unwrap(),
    );
    assert!(
        android_widget.iter().any(|have| have == "fold_accents"),
        "{android_widget:?}"
    );
}

#[test]
fn android_widget_receipt_requires_only_fold_accents() {
    let dir = crate::TempDir(std::env::temp_dir().join(format!(
        "exact-android-widget-receipt-{}",
        std::process::id()
    )));
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(
        dir.join("app.contract"),
        "shape Props\n  title: string\ncomponent App\n  view\n    text \"plain\"\ncomponent Summary\n  props\n    title: string\n  view\n    text title.toLowerCase()\ncomponent Folded\n  props\n    title: string\n  view\n    text foldAccents(title.toLowerCase())\ncomponent Accessory\n  props\n    title: string\n  view\n    text foldAccents(title)\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app.json"),
        r#"{"app":{"id":"test.android.widget.req","name":"Req"},"widgets":[{"kind":"summary","component":"Summary","props":"Props","families":["systemSmall"],"refresh":"refresh","preview":{"title":"Hi"}},{"kind":"folded","component":"Folded","props":"Props","families":["systemSmall"],"refresh":"refresh","preview":{"title":"Hi"}},{"kind":"accessory","component":"Accessory","props":"Props","families":["accessoryCircular"],"refresh":"refresh","preview":{"title":"Hi"}}]}"#,
    )
    .unwrap();
    let app_manifest = contract::Manifest::read(&dir).unwrap();
    let app_plan = contract::compile_path(&dir.join("app.contract")).unwrap();
    let entries = contract::snapshot::entries(&dir).unwrap();
    let mut only_summary = BTreeMap::new();
    only_summary.insert("summary".into(), entries["summary"].clone());
    let summary_linked =
        uses(&android_linked(&dir, &app_plan, &app_manifest, &only_summary, None).unwrap());
    assert!(
        !summary_linked.iter().any(|u| u == "text_transform" || u == "fold_accents"),
        "non-folding widget must not add text_transform or fold_accents to androidLinked: {summary_linked:?}"
    );
    let all_linked = uses(&android_linked(&dir, &app_plan, &app_manifest, &entries, None).unwrap());
    assert!(
        all_linked.iter().any(|u| u == "fold_accents"),
        "{all_linked:?}"
    );
    assert!(
        !all_linked.iter().any(|u| u == "text_transform"),
        "widget text_transform must not leak into androidLinked: {all_linked:?}"
    );

    std::fs::write(out.join("app.plan"), app_plan.encode()).unwrap();
    let mut compat = crate::Compat {
        id: "a".repeat(32),
        inputs: serde_json::json!({
            "platform": "android",
            "trust": "development",
            "store": { "L": "A" },
            "androidLinked": { "uses": ["documents", "drag_out", "drag_in"], "permissions": [], "extensions": [] }
        }),
        channel: "development".into(),
        origin: None,
        activate: "next-launch".into(),
        check_interval: None,
        target: "aarch64-linux-android".into(),
        embedded: serde_json::Value::Null,
        reach: serde_json::Value::Null,
        painter: None,
        window_controls_overlay: false,
        game: false,
        host_work: false,
        data_crate_replay: Default::default(),
    };
    crate::receipt::emit(
        &mut compat,
        "development",
        &dir,
        ("android", "aarch64-linux-android"),
        &app_manifest,
        &out,
        &entries,
        None,
    )
    .unwrap();
    let graph: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out.join("artifacts.json")).unwrap()).unwrap();
    let card = |name: &str| {
        graph["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .unwrap()
    };
    assert!(
        card("plans/summary.plan")["requires"]
            .get("androidUses")
            .is_none(),
        "lowercase-only widget must not require androidUses: {}",
        card("plans/summary.plan")["requires"]
    );
    assert_eq!(
        card("plans/folded.plan")["requires"]["androidUses"],
        serde_json::json!(["fold_accents"])
    );
    assert!(
        card("plans/accessory.plan")["requires"]
            .get("androidUses")
            .is_none(),
        "iOS-only widget must not require androidUses: {}",
        card("plans/accessory.plan")["requires"]
    );
}

#[test]
fn the_same_linked_capabilities_record_the_same_roster() {
    let pasted = "component A\n  state n = 0\n  action pasted(e: ClipboardEvent)\n    n = n + 1\n  view\n    column paste=pasted\n";
    let dropped = "component A\n  state n = 0\n  action took(e: DragEvent)\n    n = n + 1\n  view\n    column drop=took\n";
    let empty_manifest = manifest(serde_json::json!({}));
    let empty_entries = BTreeMap::new();
    assert_eq!(
        uses(
            &android_linked(
                Path::new(""),
                &plan(pasted),
                &empty_manifest,
                &empty_entries,
                None
            )
            .unwrap()
        ),
        uses(
            &android_linked(
                Path::new(""),
                &plan(dropped),
                &empty_manifest,
                &empty_entries,
                None
            )
            .unwrap()
        ),
    );
}
