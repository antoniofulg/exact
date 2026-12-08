//! LLP 1133.023 D7a's input evidence from a registered global shortcut's
//! press, through this checkout's `@exact/global-shortcuts` beside scratch
//! packages whose names list the input kinds that admit them (LLP 1133.002
//! D14): on the substitute's route and a bound implementation's, by the
//! agent's `tap @ref` and by the host with the registration's number.

use super::GRANTED;
use super::{act, boot, boot_granted, boot_source, logs, op, settle, shortcuts, state, App};
use crate::source::{boxed, Source};
use exact_runner::{agent, CallOrigin, Runner};
use serde_json::{json, Value as Json};
use std::sync::{Arc, Mutex};

/// Names whose origin lists the input kinds that admit them (LLP 1133.002 D14).
const MARKS: &str = r#"{"kind":"interface","name":"@scratch/marks","names":[
  {"send":"markShortcut","answers":"bool","origin":{"input":["shortcut"]}},
  {"send":"markPointer","answers":"bool","origin":{"input":["pointer"]}},
  {"send":"markWindow","answers":"bool","origin":{"input":["window"]}},
  {"send":"markEither","answers":"bool","origin":{"input":["window","shortcut"]}}
]}"#;

const HEARD: &str = r#"use globalShortcut, globalshortcut, globalshortcutup, GlobalShortcut from "@exact/global-shortcuts"
use markShortcut, markPointer, markWindow, markEither from "@scratch/marks"

component App
  state enabled = true
  state shortcuts = 0
  state pointers = 0
  state windows = 0
  state either = 0
  state releases = 0
  resource snap = globalShortcut(id="snap", keys="Control+Alt+K") when enabled as shape GlobalShortcut
  mutation viaShortcut as shape bool then markedShortcut
  mutation viaPointer as shape bool then markedPointer
  mutation viaWindow as shape bool then markedWindow
  mutation viaEither as shape bool then markedEither
  mutation viaRelease as shape bool then markedRelease
  tool enable writes "Enable the shortcut." = enable
  action markAll
    send viaShortcut = markShortcut()
    send viaPointer = markPointer()
    send viaWindow = markWindow()
    send viaEither = markEither()
  action lift(id: string)
    send viaRelease = markShortcut()
  action markedShortcut
    shortcuts = shortcuts + 1
  action markedPointer
    pointers = pointers + 1
  action markedWindow
    windows = windows + 1
  action markedEither
    either = either + 1
  action markedRelease
    releases = releases + 1
  action enable
    enabled = true
  action disable
    enabled = false
  view
    column globalshortcut=markAll globalshortcutup=lift
      button testId="mark" press=markAll
        text "Mark"
"#;

/// Registration sources whose press is one event, `hotkey`: one granted
/// global shortcuts, one a login item, one either line admits, and one
/// that names its line for its `keys` argument.
const HOTKEYS: &str = r#"{"kind":"interface","name":"@scratch/hotkeys","grants":["device.global-shortcuts","device.login-item"],
  "shapes":{"Hotkey":{"id":"string","keys":"string","registered":"bool","reason":"option<enum<in-use|reserved|not-allowed|unsupported|invalid>>"}},
  "names":[
    {"source":"shortcutKey","live":true,"origin":"app","grants":["device.global-shortcuts"],"options":{"id":"string","keys":"string"},"answers":"Hotkey",
     "substitute":{"shortcut":"register","partial":true,"list":{"state":"shortcutKeys","key":"id","tap":{"event":"hotkey","keep":true,"args":["id"]}}}},
    {"source":"loginKey","live":true,"origin":"app","grants":["device.login-item"],"options":{"id":"string","keys":"string"},"answers":"Hotkey",
     "substitute":{"shortcut":"register","partial":true,"list":{"state":"loginKeys","key":"id","tap":{"event":"hotkey","keep":true,"args":["id"]}}}},
    {"source":"eitherKey","live":true,"origin":"app","grants":["device.global-shortcuts","device.login-item"],"options":{"id":"string","keys":"string"},"answers":"Hotkey",
     "substitute":{"shortcut":"register","partial":true,"list":{"state":"eitherKeys","key":"id","tap":{"event":"hotkey","keep":true,"args":["id"]}}}},
    {"source":"argumentKey","live":true,"origin":"app","grants":{"keys":"device.global-shortcuts"},"options":{"id":"string","keys":"string"},"answers":"Hotkey",
     "substitute":{"shortcut":"register","partial":true,"list":{"state":"argumentKeys","key":"id","tap":{"event":"hotkey","keep":true,"args":["id"]}}}},
    {"event":"hotkey","on":"root","raised":"activation","args":["string"],"hold":16}
  ]}"#;

/// An app of `contract` beside `@scratch/marks` and `@scratch/hotkeys`, with
/// a control that runs the tool `control`, where it names one.
fn marked(name: &str, contract: &str, control: Option<&str>) -> App {
    let app = App::new(name);
    for (package, interface) in [("marks", MARKS), ("hotkeys", HOTKEYS)] {
        let dir = app.0.join("node_modules/@scratch").join(package);
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = json!({"name": format!("@scratch/{package}"), "version": "1.0.0", "exports": {".": "./exact.json"}});
        std::fs::write(dir.join("package.json"), manifest.to_string()).unwrap();
        std::fs::write(dir.join("exact.json"), interface).unwrap();
    }
    std::fs::write(app.0.join("app.contract"), contract).unwrap();
    let controls = (control.into_iter())
        .map(|tool| json!({"kind": tool, "title": "Control", "symbol": "plus", "tool": tool}));
    let manifest = json!({"app": {"id": "com.exact.marked", "name": "Marked"},
        "controls": controls.collect::<Vec<_>>()});
    std::fs::write(app.0.join("app.json"), manifest.to_string()).unwrap();
    app
}

/// What a host does with each request: dispatch it through `native_work`,
/// then answer it, a registration as installed and a mark `true`. The
/// bodies of the reads it dispatched, which name their registrations.
fn pump(r: &mut Runner<Source>) -> Vec<Json> {
    pump_answering(
        r,
        |args| json!({"id": args["id"], "keys": args["keys"], "registered": true, "reason": null}),
    )
}

/// [`pump`], answering each read of a registration with `args` as `read`
/// says.
fn pump_answering(r: &mut Runner<Source>, read: impl Fn(&Json) -> Json) -> Vec<Json> {
    let mut reads = Vec::new();
    for _ in 0..8 {
        settle(r);
        let out = r.take_requests();
        if out.is_empty() {
            return reads;
        }
        for out in out {
            let _ = r.native_work(&out.request);
            let body: Json = serde_json::from_slice(&out.request.body).unwrap();
            let answer = match body["source"].as_str() {
                Some(_) => read(&body["args"]),
                None => json!(true),
            };
            if body["source"].is_string() {
                reads.push(body.clone());
            }
            let answer = exact_runner::Response {
                status: 200,
                headers: Vec::new(),
                body: answer.to_string().into_bytes(),
            };
            r.fulfill(out.ticket, exact_runner::Outcome::Response(answer))
                .unwrap();
        }
    }
    panic!("requests kept coming: {}", logs(r));
}

/// The registration the last of `reads` named.
fn number(reads: &[Json]) -> u64 {
    let read = reads.last().expect("a read");
    (read["registration"].as_u64()).unwrap_or_else(|| panic!("no registration: {read}"))
}

/// The times `marks.markShortcut` was refused.
fn refusals(r: &Runner<Source>) -> usize {
    logs(r)
        .matches("marks.markShortcut: refused, person-required")
        .count()
}

fn count(r: &Runner<Source>, name: &str) -> f64 {
    match r.slot(name) {
        Some(exact_runner::Value::Number(n)) => *n,
        other => panic!("{name}: {other:?}"),
    }
}

const SNAP: &str = r#"["snap", {"id": "snap", "keys": "Control+Alt+K"}]"#;

/// The host raises `extension`'s `event` for chord `snap`, naming no
/// registration.
fn host_press(r: &mut Runner<Source>, extension: &str, event: &str, origin: CallOrigin) {
    r.raise_module_event(extension, event, SNAP, origin)
        .unwrap();
}

/// The host raises `snap`'s press from the callback registration `number`
/// installed.
fn numbered_press(r: &mut Runner<Source>, number: u64, origin: CallOrigin) {
    (r.raise_registered_event(number, "global-shortcuts", "globalshortcut", SNAP, origin)).unwrap();
}

/// LLP 1133.023 D7a: a registered global shortcut's press carries `shortcut`
/// input evidence from when the runner received it, so a name whose origin
/// lists `shortcut` is admitted for 5,000 ms on the session's clock, hidden
/// or not. The release, a press in the window, a press naming no
/// registration and a registration a control's press asked for carry none
/// that admits it.
#[test]
fn a_shortcut_press_admits_a_name_listing_shortcut_for_five_seconds() {
    let app = marked("heard", HEARD, Some("enable"));
    let mut r = boot(&app, "macos");
    r.bind_extensions(&["marks"], &[]);
    // A call admitted reaches the bound implementation, which answers it.
    fn deliver(r: &mut Runner<Source>) {
        settle(r);
        for out in r.take_requests() {
            assert!(out.target.starts_with("via"), "{}", out.target);
            let answer = exact_runner::Response {
                status: 200,
                headers: Vec::new(),
                body: b"true".to_vec(),
            };
            let answer = exact_runner::Outcome::Response(answer);
            r.fulfill(out.ticket, answer).unwrap();
        }
        settle(r);
    }
    let counts = |r: &Runner<Source>| {
        ["shortcuts", "pointers", "windows", "either", "releases"].map(|name| count(r, name))
    };
    let refused = |r: &Runner<Source>, name: &str| {
        let line = format!("marks.{name}: refused, person-required");
        logs(r).matches(&line).count()
    };
    // The agent's press and release of the chord, received `after_ms`
    // before they are delivered.
    let tap = |r: &mut Runner<Source>, after_ms: f64| {
        let entries = shortcuts(r);
        assert_eq!(entries.len(), 1, "{}", logs(r));
        let at = r.now_ms();
        let tap = json!({"op":"tap", "ticket":entries[0]["ref"]}).to_string();
        agent::answer(r, &tap).expect("an agent op");
        r.advance(at + after_ms).unwrap();
        deliver(r);
    };

    // The press admits what lists `shortcut` and nothing else; the release
    // admits nothing.
    tap(&mut r, 0.0);
    assert_eq!(counts(&r), [1., 0., 0., 1., 0.], "{}", logs(&r));
    assert_eq!(refused(&r, "markPointer"), 1);
    assert_eq!(refused(&r, "markWindow"), 1);
    assert_eq!(refused(&r, "markShortcut"), 1, "the release");

    // A hidden page admits it too: only `window` needs the page to show.
    r.set_page(exact_runner::Page {
        hidden: true,
        ..r.page()
    })
    .unwrap();
    tap(&mut r, 0.0);
    assert_eq!(counts(&r), [2., 0., 0., 2., 0.], "{}", logs(&r));

    // It stands from when the runner received it until 5,000 ms later.
    tap(&mut r, 4_999.0);
    assert_eq!(counts(&r)[0], 3., "{}", logs(&r));
    let refusals = refused(&r, "markShortcut");
    tap(&mut r, 5_000.0);
    assert_eq!(counts(&r)[0], 3., "{}", logs(&r));
    assert_eq!(
        refused(&r, "markShortcut"),
        refusals + 2,
        "the press and its release"
    );

    // A press that names no registration carries nothing, of a chord a live
    // registration holds or not.
    for keys in ["Control+Alt+K", "Control+Alt+J"] {
        let refusals = refused(&r, "markShortcut");
        let args = json!(["snap", {"id": "snap", "keys": keys}]).to_string();
        (r.raise_module_event("global-shortcuts", "globalshortcut", &args, CallOrigin::App))
            .unwrap();
        deliver(&mut r);
        assert_eq!(refused(&r, "markShortcut"), refusals + 1, "{keys}");
    }

    // A press in the window admits `window`, never `shortcut`.
    r.set_page(exact_runner::Page {
        hidden: false,
        ..r.page()
    })
    .unwrap();
    let [shortcuts_now, _, windows_now, either_now, _] = counts(&r);
    let key = r.kernel().find_by_test_id("mark")[0];
    let mark = r.kernel().node_by_key(key).unwrap().id;
    r.dispatch(mark, exact_runner::Event::Press).unwrap();
    deliver(&mut r);
    let [shortcuts_after, _, windows_after, either_after, _] = counts(&r);
    assert_eq!(shortcuts_after, shortcuts_now, "{}", logs(&r));
    assert_eq!(
        (windows_after, either_after),
        (windows_now + 1., either_now + 1.)
    );

    // A registration a control's press asked for, in the foreground or the
    // background, adds that `action` to every press: it carries no evidence.
    let digest = state(&r)["controls"][0]["digest"]
        .as_str()
        .unwrap()
        .to_owned();
    for foreground in [true, false] {
        act(&mut r, "disable");
        let hidden = !foreground;
        r.set_page(exact_runner::Page { hidden, ..r.page() })
            .unwrap();
        let how = exact_runner::CallHow {
            foreground,
            ..Default::default()
        };
        r.press_control("enable", &digest, how).unwrap();
        settle(&mut r);
        let before = counts(&r);
        tap(&mut r, 0.0);
        let label = format!("foreground {foreground}");
        assert_eq!(counts(&r), before, "{label}: {}", logs(&r));
    }
}

/// LLP 1133.002 D14: a bound registration's read names its number, which
/// the host's press of it names back: that press carries `shortcut` input
/// for 5,000 ms. The registration closes by its number before the source's
/// whole-name release, and a press naming a closed one is dropped, even
/// once the same chord has opened again under another number.
#[test]
fn a_registration_the_host_dispatches_admits_its_press_by_its_number() {
    let app = marked("dispatched", HEARD, None);
    let mut r = boot(&app, "macos");
    let released = Arc::new(Mutex::new(Vec::new()));
    let told = released.clone();
    r.native_slot().host(Some(Arc::new(move |body: Vec<u8>, _| {
        let body: Json = serde_json::from_slice(&body).unwrap();
        if body["release"].is_string() {
            told.lock().unwrap().push(body);
        }
    })));
    r.bind_extensions(&["marks", "global-shortcuts"], &[]);
    let first = number(&pump(&mut r));
    let press = |r: &mut Runner<Source>, number: u64, origin, after_ms: f64| {
        let at = r.now_ms();
        numbered_press(r, number, origin);
        r.advance(at + after_ms).unwrap();
        pump(r);
    };
    for origin in [CallOrigin::App, CallOrigin::Device] {
        let before = count(&r, "shortcuts");
        press(&mut r, first, origin, 4_999.0);
        assert_eq!(
            count(&r, "shortcuts"),
            before + 1.,
            "{origin:?}: {}",
            logs(&r)
        );
        let refused = refusals(&r);
        press(&mut r, first, origin, 5_000.0);
        assert_eq!(refusals(&r), refused + 1, "{origin:?}: {}", logs(&r));
    }
    // A press that names no registration carries nothing.
    let refused = refusals(&r);
    host_press(
        &mut r,
        "global-shortcuts",
        "globalshortcut",
        CallOrigin::App,
    );
    pump(&mut r);
    assert_eq!(refusals(&r), refused + 1, "{}", logs(&r));

    act(&mut r, "disable");
    pump(&mut r);
    let closed = json!({"extension": "global-shortcuts", "release": "globalShortcut",
        "args": {"id": "snap", "keys": "Control+Alt+K"}, "registration": first});
    let whole = json!({"extension": "global-shortcuts", "release": "globalShortcut"});
    assert_eq!(*released.lock().unwrap(), [closed, whole]);
    let dropped =
        format!("global-shortcuts.globalshortcut: dropped, registration {first} is not open");
    let (before, refused) = (count(&r, "shortcuts"), refusals(&r));
    press(&mut r, first, CallOrigin::App, 0.0);
    assert!(logs(&r).contains(&dropped), "{}", logs(&r));
    assert_eq!((count(&r, "shortcuts"), refusals(&r)), (before, refused));

    act(&mut r, "enable");
    let again = number(&pump(&mut r));
    assert!(again > first, "a number is never given again");
    press(&mut r, first, CallOrigin::App, 0.0);
    assert_eq!(logs(&r).matches(&dropped).count(), 2, "{}", logs(&r));
    press(&mut r, again, CallOrigin::App, 0.0);
    assert_eq!(count(&r, "shortcuts"), before + 1., "{}", logs(&r));

    // A reload numbers after the runner it replaces. The host keeps the old
    // runner's installation, so a press naming its number names none of
    // the new runner's: heard, with no input.
    let (plan, _) = contract::compile_path_all(&app.0.join("app.contract"), false).unwrap();
    let kernel = exact_kernel::Kernel::with_monospace();
    let source = boxed(super::Grants(GRANTED));
    let carried = r.carry();
    let mut r =
        Runner::boot_carrying(plan, source, kernel, &carried, Default::default(), "/").unwrap();
    r.set_module_target("macos");
    r.bind_extensions(&["marks", "global-shortcuts"], &[]);
    pump(&mut r);
    let (before, refused) = (count(&r, "shortcuts"), refusals(&r));
    press(&mut r, again, CallOrigin::App, 0.0);
    assert_eq!(refusals(&r), refused + 1, "{}", logs(&r));
    assert_eq!(count(&r, "shortcuts"), before);
    act(&mut r, "disable");
    act(&mut r, "enable");
    let reloaded = number(&pump(&mut r));
    assert!(reloaded > again, "{reloaded} after {again}");
    press(&mut r, reloaded, CallOrigin::App, 0.0);
    assert_eq!(count(&r, "shortcuts"), before + 1., "{}", logs(&r));
    // A number no runner of the session gave is dropped.
    press(&mut r, reloaded + 1, CallOrigin::App, 0.0);
    let dropped = format!("dropped, registration {} is not open", reloaded + 1);
    assert!(logs(&r).contains(&dropped), "{}", logs(&r));
}

const SHARED: &str = r#"use globalShortcut, globalshortcut, GlobalShortcut from "@exact/global-shortcuts"
use markShortcut from "@scratch/marks"

component App
  state mine = true
  state theirs = false
  state marks = 0
  resource snap = globalShortcut(id="snap", keys="Control+Alt+K") when mine as shape GlobalShortcut
  resource shared = globalShortcut(id="snap", keys="Control+Alt+K") when theirs as shape GlobalShortcut
  mutation viaShortcut as shape bool then marked
  tool share writes "Share the shortcut." = share
  action mark
    send viaShortcut = markShortcut()
  action marked
    marks = marks + 1
  action share
    theirs = true
  action unshare
    theirs = false
  action drop
    mine = false
  action take
    mine = true
  view
    column globalshortcut=mark
      button testId="take" press=take
        text "Take"
"#;

/// LLP 1133.023 D7a: a registration keeps the join of every cause admitted
/// to it until its last reader leaves. Once a background control's reader
/// joins the app's chord, no press of it, by reference or the host's,
/// carries input, and the control's reader leaving widens nothing. Once the
/// last reader leaves, a reader the app's own press opens starts afresh,
/// and a press of the control's closed registration stays dropped.
#[test]
fn a_shared_registration_keeps_its_narrowest_reader_until_it_closes() {
    for bound in [false, true] {
        let app = marked(
            if bound { "shared-bound" } else { "shared" },
            SHARED,
            Some("share"),
        );
        let mut r = boot(&app, "macos");
        let modules: &[&str] = if bound {
            &["marks", "global-shortcuts"]
        } else {
            &["marks"]
        };
        r.bind_extensions(modules, &[]);
        let mut open = pump(&mut r).last().map(|read| read["registration"].clone());
        // Each press of the chord, by reference where the agent lists it and
        // by the host where a read named its registration: how many marks
        // each admitted.
        let presses = |r: &mut Runner<Source>, open: &Option<Json>| {
            let mut admitted = Vec::new();
            if !bound {
                let before = count(r, "marks");
                let entries = shortcuts(r);
                assert_eq!(entries.len(), 1, "{}", logs(r));
                op(r, json!({"op": "tap", "ticket": entries[0]["ref"]})).unwrap();
                pump(r);
                admitted.push(count(r, "marks") - before);
            }
            if let Some(number) = open.as_ref().and_then(Json::as_u64) {
                let before = count(r, "marks");
                numbered_press(r, number, CallOrigin::App);
                pump(r);
                admitted.push(count(r, "marks") - before);
            }
            admitted
        };
        assert_eq!(
            presses(&mut r, &open),
            vec![1.],
            "bound {bound}: {}",
            logs(&r)
        );

        let digest = state(&r)["controls"][0]["digest"]
            .as_str()
            .unwrap()
            .to_owned();
        r.set_page(exact_runner::Page {
            hidden: true,
            ..r.page()
        })
        .unwrap();
        let how = exact_runner::CallHow {
            foreground: false,
            ..Default::default()
        };
        r.press_control("share", &digest, how).unwrap();
        pump(&mut r);
        r.set_page(exact_runner::Page {
            hidden: false,
            ..r.page()
        })
        .unwrap();
        assert_eq!(
            presses(&mut r, &open),
            vec![0.],
            "bound {bound}: {}",
            logs(&r)
        );
        act(&mut r, "unshare");
        pump(&mut r);
        assert_eq!(
            presses(&mut r, &open),
            vec![0.],
            "bound {bound}: {}",
            logs(&r)
        );

        // The app's reader leaves after the control's joined: the control's
        // reader alone holds the chord, and then none.
        act(&mut r, "share");
        act(&mut r, "drop");
        pump(&mut r);
        act(&mut r, "unshare");
        pump(&mut r);
        let key = r.kernel().find_by_test_id("take")[0];
        let take = r.kernel().node_by_key(key).unwrap().id;
        r.dispatch(take, exact_runner::Event::Press).unwrap();
        let closed = open.clone();
        open = pump(&mut r).last().map(|read| read["registration"].clone());
        assert_eq!(
            presses(&mut r, &open),
            vec![1.],
            "bound {bound}: {}",
            logs(&r)
        );
        if let Some(closed) = closed.as_ref().and_then(Json::as_u64) {
            assert_ne!(open, Some(json!(closed)));
            let before = count(&r, "marks");
            numbered_press(&mut r, closed, CallOrigin::App);
            pump(&mut r);
            assert_eq!(count(&r, "marks"), before, "{}", logs(&r));
            assert!(logs(&r).contains("dropped, registration"), "{}", logs(&r));
        }
    }
}

/// LLP 1133.023 D7a: a press carries the kinds the grant rows name of the
/// lines that admitted its own registration: not another source's that
/// raises the same event, not a line the app does not hold, and a line a
/// source names for one of its arguments as well as one for every call.
#[test]
fn a_press_carries_only_the_input_its_own_registration_was_granted() {
    let source = r#"use loginKey, eitherKey, argumentKey, hotkey, Hotkey from "@scratch/hotkeys"
use markShortcut from "@scratch/marks"

component App
  state marks = 0
  resource login = loginKey(id="snap", keys="Control+Alt+K") as shape Hotkey
  resource either = eitherKey(id="snip", keys="Control+Alt+J") as shape Hotkey
  resource argument = argumentKey(id="snop", keys="Control+Alt+L") as shape Hotkey
  mutation viaShortcut as shape bool then marked
  action mark
    send viaShortcut = markShortcut()
  action marked
    marks = marks + 1
  view
    column hotkey=mark
      text "Keys"
"#;
    let app = marked("granted", source, None);
    let tap = |r: &mut Runner<Source>, list: &str| {
        let entries = state(r)[list].as_array().cloned().unwrap_or_default();
        assert_eq!(entries.len(), 1, "{list}: {}", logs(r));
        op(r, json!({"op": "tap", "ticket": entries[0]["ref"]})).unwrap();
        pump(r);
    };
    for (grants, granted) in [(GRANTED, 1.), ("device.login-item\n", 0.)] {
        let mut r = boot_granted(&app, "macos", grants);
        r.bind_extensions(&["marks"], &[]);
        pump(&mut r);
        tap(&mut r, "loginKeys");
        host_press(&mut r, "hotkeys", "hotkey", CallOrigin::App);
        pump(&mut r);
        assert_eq!(count(&r, "marks"), 0., "{grants:?}: {}", logs(&r));
        assert_eq!(refusals(&r), 2);
        tap(&mut r, "eitherKeys");
        assert_eq!(count(&r, "marks"), granted, "{grants:?}: {}", logs(&r));
        if granted == 1. {
            tap(&mut r, "argumentKeys");
            assert_eq!(count(&r, "marks"), 2., "{}", logs(&r));
        }
    }
}

/// A data source whose `dataSnap` answers with data code's own read of the
/// app's chord, as an app's data module calls `globalShortcut` itself.
struct DataSnap;

impl exact_runner::DataSource for DataSnap {
    fn query(
        &mut self,
        source: &str,
        _: &[exact_runner::Value],
    ) -> Result<exact_runner::Value, exact_runner::DataError> {
        Err(exact_runner::DataError::UnknownSource(source.into()))
    }

    fn answer(
        &mut self,
        _: &mut exact_runner::Store,
        source: &str,
        _: &[exact_runner::Value],
    ) -> Result<exact_runner::Answer, exact_runner::DataError> {
        if source != "dataSnap" {
            return Err(exact_runner::DataError::UnknownSource(source.into()));
        }
        let body = json!({"extension": "global-shortcuts", "source": "globalShortcut",
            "args": {"id": "snap", "keys": "Control+Alt+K"}});
        let read = exact_runner::Request::native(body.to_string().into_bytes());
        Ok(exact_runner::Answer::Later(read))
    }

    fn parse(
        &mut self,
        _: &mut exact_runner::Store,
        _: &str,
        _: &[exact_runner::Value],
        _: exact_runner::Outcome,
    ) -> Result<exact_runner::Answer, exact_runner::DataError> {
        Ok(exact_runner::Answer::Now(exact_runner::Value::Bool(true)))
    }

    fn grants(&self) -> &str {
        GRANTED
    }
}

/// LLP 1133.023 D7a: data code that reads the app's chord joins its
/// registration as data code's call, whatever its read's body spells, so no
/// press of the chord carries input from then on.
#[test]
fn a_data_reader_of_a_chord_leaves_its_presses_no_input() {
    let contract = r#"use globalShortcut, globalshortcut, GlobalShortcut from "@exact/global-shortcuts"
use markShortcut from "@scratch/marks"

component App
  state theirs = false
  state marks = 0
  resource snap = globalShortcut(id="snap", keys="Control+Alt+K") as shape GlobalShortcut
  resource data = dataSnap() when theirs as shape bool
  mutation viaShortcut as shape bool then marked
  action mark
    send viaShortcut = markShortcut()
  action marked
    marks = marks + 1
  action share
    theirs = true
  view
    column globalshortcut=mark
      text "Keys"
"#;
    let app = marked("data", contract, None);
    let mut r = boot_source(&app, "macos", boxed(DataSnap));
    r.bind_extensions(&["marks", "global-shortcuts"], &[]);
    let snap = number(&pump(&mut r));
    numbered_press(&mut r, snap, CallOrigin::App);
    pump(&mut r);
    assert_eq!(count(&r, "marks"), 1., "{}", logs(&r));

    act(&mut r, "share");
    let reads = pump(&mut r);
    assert_eq!(reads.len(), 1, "data code's read: {}", logs(&r));
    let refused = refusals(&r);
    numbered_press(&mut r, snap, CallOrigin::App);
    pump(&mut r);
    assert_eq!(count(&r, "marks"), 1., "{}", logs(&r));
    assert_eq!(refusals(&r), refused + 1);
}

/// LLP 1133.023 D7a: an event a package emitted carries the time the runner
/// received it. One the runner's seek clock moved past while it waited to
/// be taken is as old as that wait.
#[test]
fn an_emitted_press_dates_from_when_the_runner_received_it() {
    let app = marked("emitted", HEARD, None);
    let mut r = boot(&app, "macos");
    r.listen(Arc::new(|| {}));
    r.bind_extensions(&["marks", "global-shortcuts"], &[]);
    let snap = number(&pump(&mut r));
    for (waited_ms, admitted) in [(4_999.0, 1.), (6_000.0, 0.)] {
        let before = count(&r, "shortcuts");
        let body = json!({"extension": "global-shortcuts", "event": "globalshortcut",
            "args": ["snap", {"id": "snap", "keys": "Control+Alt+K"}], "seq": waited_ms,
            "registration": snap});
        r.native_slot().changed(&format!("exact-event:{body}"));
        let at = r.now_ms();
        r.advance(at + waited_ms).unwrap();
        pump(&mut r);
        let label = format!("{waited_ms} ms: {}", logs(&r));
        assert_eq!(count(&r, "shortcuts"), before + admitted, "{label}");
    }
}

/// LLP 1133.023 D7a: on a live clock, which only the runner's thread reads,
/// an emitted press dates from its arrival: the clock's last reading and
/// the time since, or the runner's next reading where that is earlier. A
/// runner idle while the clock moves on extends nothing, and a commit made
/// while the press waits dates it no later than its reading.
#[test]
fn an_emitted_press_dates_from_its_arrival_on_the_live_clock() {
    let app = marked("emitted-live", HEARD, None);
    let mut r = boot(&app, "macos");
    let clock = std::rc::Rc::new(std::cell::Cell::new(r.now_ms()));
    let read = clock.clone();
    r.set_live_clock(Some(Box::new(move || read.get())));
    r.listen(Arc::new(|| {}));
    r.bind_extensions(&["marks", "global-shortcuts"], &[]);
    let snap = number(&pump(&mut r));
    for commit in [false, true] {
        for (waited_ms, admitted) in [(4_999.0, 1.), (6_000.0, 0.)] {
            let before = count(&r, "shortcuts");
            let body = json!({"extension": "global-shortcuts", "event": "globalshortcut",
                "args": ["snap", {"id": "snap", "keys": "Control+Alt+K"}], "seq": waited_ms,
                "registration": snap, "commit": commit});
            r.native_slot().changed(&format!("exact-event:{body}"));
            if commit {
                r.act("enable", Vec::new()).unwrap();
            }
            clock.set(clock.get() + waited_ms);
            pump(&mut r);
            let label = format!("commit {commit}, {waited_ms} ms: {}", logs(&r));
            assert_eq!(count(&r, "shortcuts"), before + admitted, "{label}");
        }
    }
}

/// LLP 1133.002 D14: at most 64 registrations are open at once, as a host's
/// adapter holds; a read that would open one more is refused, and one that
/// joins an open registration is not. A reader refused so has left the
/// registration it read before, which closes, so a read then has room.
#[test]
fn a_read_past_the_open_registrations_bound_is_refused() {
    let app = App::new("bounded");
    let mut r = boot(&app, "macos");
    let read = |r: &mut Runner<Source>, id: &str| {
        let body = json!({"extension": "global-shortcuts", "source": "globalShortcut",
            "args": {"id": id, "keys": "Control+Alt+K"}});
        let request = exact_runner::Request::native(body.to_string().into_bytes());
        let exact_runner::Dispatch::Run(exact_runner::Work::Now(work)) =
            r.as_person(|r| r.native_work(&request))
        else {
            panic!("{}", logs(r));
        };
        let exact_runner::Outcome::Response(reply) = work() else {
            panic!("{}", logs(r));
        };
        serde_json::from_slice::<Json>(&reply.body).unwrap()
    };
    // The app's own `snap` is open already.
    for n in 1..64 {
        assert_eq!(read(&mut r, &format!("k{n}"))["registered"], true, "k{n}");
    }
    assert_eq!(read(&mut r, "k64")["error"], "QuotaExceededError");
    assert_eq!(read(&mut r, "k1")["registered"], true);
    let refused = "globalShortcut: refused, too many open registrations";
    assert_eq!(logs(&r).matches(refused).count(), 1);

    // `snap` moves to other keys with no room: refused, its old keys close.
    act(&mut r, "rebind");
    assert_eq!(logs(&r).matches(refused).count(), 2, "{}", logs(&r));
    let snap = shortcuts(&r);
    assert!(
        !snap.iter().any(|e| e["id"] == "snap"),
        "Meta+Shift+2 is released: {}",
        logs(&r)
    );
    assert_eq!(read(&mut r, "k64")["registered"], true, "{}", logs(&r));
}

const REBOUND: &str = r#"use globalShortcut, globalshortcut, GlobalShortcut from "@exact/global-shortcuts"
use markShortcut from "@scratch/marks"

component App
  state chord = "Control+Alt+K"
  state theirs = false
  state boom = false
  state marks = 0
  resource snap = globalShortcut(id="snap", keys=chord) as shape GlobalShortcut
  resource shared = globalShortcut(id="snap", keys="Control+Alt+K") when theirs as shape GlobalShortcut
  mutation viaShortcut as shape bool then marked
  tool rebind writes "Move the shortcut." = rebind
  tool share writes "Share the shortcut." = share
  task watch key=boom ? 0 / 0 : 1
    after(100000, calm)
  action rebind
    chord = "Control+Alt+J"
  action share
    theirs = true
    boom = true
  action calm
    boom = false
  action mark
    send viaShortcut = markShortcut()
  action marked
    marks = marks + 1
  view
    column globalshortcut=mark
      text "Keys"
"#;

/// The packages a test binds: the substitute answers `@exact/global-shortcuts`
/// unless it is `bound`.
fn modules(bound: bool) -> &'static [&'static str] {
    if bound {
        &["marks", "global-shortcuts"]
    } else {
        &["marks"]
    }
}

/// The registration the last of `reads` named, if any was dispatched.
fn named(reads: &[Json]) -> Option<u64> {
    reads.last().map(|read| number(std::slice::from_ref(read)))
}

/// A press of `snap`'s chord: by the host naming registration `open`
/// where a read named one, else by reference to the substitute's entry.
fn press_snap(r: &mut Runner<Source>, open: Option<u64>) {
    match open {
        Some(open) => numbered_press(r, open, CallOrigin::App),
        None => {
            let entries = shortcuts(r);
            assert_eq!(entries.len(), 1, "{}", logs(r));
            op(r, json!({"op": "tap", "ticket": entries[0]["ref"]})).unwrap();
        }
    }
    pump(r);
}

/// LLP 1133.002 D14: a registration closes when no reader asks with its
/// `id` and `keys`. A reader refused new keys, here for a tool's origin,
/// has left its old ones all the same: they close, and no press of them is
/// heard.
#[test]
fn a_reader_refused_new_keys_has_left_its_old_ones() {
    for bound in [false, true] {
        let name = if bound { "rebound-bound" } else { "rebound" };
        let app = marked(name, REBOUND, Some("share"));
        let mut r = boot(&app, "macos");
        let released = Arc::new(Mutex::new(Vec::new()));
        let told = released.clone();
        r.native_slot().host(Some(Arc::new(move |body: Vec<u8>, _| {
            let body: Json = serde_json::from_slice(&body).unwrap();
            if body["release"].is_string() {
                told.lock().unwrap().push(body);
            }
        })));
        r.bind_extensions(modules(bound), &[]);
        let old = named(&pump(&mut r));
        let how = exact_runner::CallHow {
            door: "agent".into(),
            ..Default::default()
        };
        r.call_tool("rebind", "{}", how).unwrap();
        pump(&mut r);
        let label = format!("bound {bound}: {}", logs(&r));
        assert!(
            logs(&r).contains("globalShortcut: refused, person-required"),
            "{label}"
        );
        if !bound {
            assert_eq!(shortcuts(&r), Vec::<Json>::new(), "{label}");
        }
        if let Some(old) = old {
            let closed = json!({"extension": "global-shortcuts", "release": "globalShortcut",
                "args": {"id": "snap", "keys": "Control+Alt+K"}, "registration": old});
            assert!(released.lock().unwrap().contains(&closed), "{label}");
            numbered_press(&mut r, old, CallOrigin::App);
            pump(&mut r);
            let dropped = format!("dropped, registration {old} is not open");
            assert!(logs(&r).contains(&dropped), "{}", logs(&r));
        }
        assert_eq!(count(&r, "marks"), 0., "{}", logs(&r));
    }
}

/// LLP 1133.023 D7a: a reader joins its registration only in a commit that
/// stands. A background control's reader of the app's chord, in a commit
/// refused after its read was admitted, leaves the registration as it was,
/// so the app's press still carries its input.
#[test]
fn a_refused_commit_takes_back_its_readers_join() {
    for bound in [false, true] {
        let name = if bound { "rolled-bound" } else { "rolled" };
        let app = marked(name, REBOUND, Some("share"));
        let mut r = boot(&app, "macos");
        r.bind_extensions(modules(bound), &[]);
        let open = named(&pump(&mut r));
        let digest = state(&r)["controls"][0]["digest"]
            .as_str()
            .unwrap()
            .to_owned();
        r.set_page(exact_runner::Page {
            hidden: true,
            ..r.page()
        })
        .unwrap();
        let how = exact_runner::CallHow {
            foreground: false,
            ..Default::default()
        };
        r.press_control("share", &digest, how).unwrap();
        let at = r.now_ms();
        let refused = r.advance(at);
        let label = format!("bound {bound}: {}", logs(&r));
        assert!(
            matches!(refused, Err(exact_runner::RunnerError::TaskKey { .. })),
            "{label}"
        );
        assert!(logs(&r).contains("query shared"), "{label}");
        pump(&mut r);
        r.set_page(exact_runner::Page {
            hidden: false,
            ..r.page()
        })
        .unwrap();
        let label = format!("bound {bound}: {}", logs(&r));
        assert_eq!(count(&r, "marks"), 0., "{label}");
        press_snap(&mut r, open);
        assert_eq!(count(&r, "marks"), 1., "bound {bound}: {}", logs(&r));
    }
}

/// LLP 1133.023 D7a: a press of a registration whose read the runner saw
/// install nothing, refused or answered `registered: false`, is dropped.
#[test]
fn a_registration_that_installed_nothing_hears_no_press() {
    let refused = json!({"error": "NotAllowedError"});
    let in_use =
        json!({"id": "snap", "keys": "Control+Alt+K", "registered": false, "reason": "in-use"});
    for answer in [refused, in_use] {
        let app = marked("uninstalled", HEARD, None);
        let mut r = boot(&app, "macos");
        r.bind_extensions(&["marks", "global-shortcuts"], &[]);
        let snap = number(&pump_answering(&mut r, |_| answer.clone()));
        numbered_press(&mut r, snap, CallOrigin::App);
        pump(&mut r);
        let dropped = format!("dropped, registration {snap} installed nothing");
        assert!(logs(&r).contains(&dropped), "{answer}: {}", logs(&r));
        assert_eq!(count(&r, "shortcuts"), 0., "{answer}");
    }

    // The substitute's answer: installed, then taken by another app. Its
    // registration was the session's first.
    let app = marked("uninstalled-substitute", HEARD, None);
    let mut r = boot(&app, "macos");
    r.bind_extensions(&["marks"], &[]);
    pump(&mut r);
    numbered_press(&mut r, 1, CallOrigin::App);
    pump(&mut r);
    assert_eq!(count(&r, "shortcuts"), 1., "{}", logs(&r));
    let taken = json!({ "op": "prefer", "extension": { "global-shortcuts.globalShortcut":
        { "registered": false, "reason": "in-use" } } });
    r.extension_agent(&taken.to_string()).unwrap().1.unwrap();
    pump(&mut r);
    assert_eq!(shortcuts(&r)[0]["registered"], false, "{}", logs(&r));
    numbered_press(&mut r, 1, CallOrigin::App);
    pump(&mut r);
    let dropped = "dropped, registration 1 installed nothing";
    assert!(logs(&r).contains(dropped), "{}", logs(&r));
    assert_eq!(count(&r, "shortcuts"), 1., "{}", logs(&r));
}

const ONCE: &str = r#"use globalShortcut, globalshortcut, GlobalShortcut from "@exact/global-shortcuts"
use markShortcut from "@scratch/marks"

component App
  state enabled = true
  state marks = 0
  resource snap = globalShortcut(id="snap", keys="Control+Alt+K") when enabled as shape GlobalShortcut
  mutation viaShortcut as shape bool then marked
  action mark
    enabled = false
    send viaShortcut = markShortcut()
  action marked
    marks = marks + 1
  view
    column globalshortcut=mark
      text "Keys"
"#;

/// LLP 1133.002 D14: no press is heard after its registration closed. Of
/// two presses waiting, the first one's handler closes the registration,
/// and the second is dropped rather than heard.
#[test]
fn a_waiting_press_of_a_closed_registration_is_dropped() {
    for bound in [false, true] {
        let app = marked(if bound { "once-bound" } else { "once" }, ONCE, None);
        let mut r = boot(&app, "macos");
        r.bind_extensions(modules(bound), &[]);
        let open = named(&pump(&mut r));
        for _ in 0..2 {
            match open {
                Some(open) => numbered_press(&mut r, open, CallOrigin::App),
                None => {
                    let entries = shortcuts(&r);
                    let tap = json!({"op": "tap", "ticket": entries[0]["ref"]});
                    agent::answer(&mut r, &tap.to_string()).expect("an agent op");
                }
            }
        }
        pump(&mut r);
        let label = format!("bound {bound}: {}", logs(&r));
        assert_eq!(count(&r, "marks"), 1., "{label}");
        let number = open.unwrap_or(1);
        let dropped = format!("dropped, registration {number} is not open");
        assert!(logs(&r).contains(&dropped), "{label}");
    }
}

/// LLP 1133.002 D14: a registration is its `id` and `keys`, both strings.
/// Data code's read that gives either as anything else is refused
/// `TypeError` and opens nothing, so it takes no room from the bound.
#[test]
fn a_read_without_a_string_id_and_keys_is_refused() {
    for bound in [false, true] {
        let app = App::new(if bound { "unkeyed-bound" } else { "unkeyed" });
        let mut r = boot(&app, "macos");
        if bound {
            r.bind_extensions(&["global-shortcuts"], &[]);
        }
        let read = |r: &mut Runner<Source>, args: &Json| {
            let body = json!({"extension": "global-shortcuts", "source": "globalShortcut",
                "args": args});
            let request = exact_runner::Request::native(body.to_string().into_bytes());
            let exact_runner::Dispatch::Run(exact_runner::Work::Now(work)) =
                r.as_person(|r| r.native_work(&request))
            else {
                return None;
            };
            let exact_runner::Outcome::Response(reply) = work() else {
                panic!("{}", logs(r));
            };
            Some(serde_json::from_slice::<Json>(&reply.body).unwrap())
        };
        let malformed = [
            json!({"keys": "F12"}),
            json!({"id": null, "keys": "F12"}),
            json!({"id": "snap", "keys": 12}),
            json!({"id": "snap"}),
        ];
        for n in 0..70 {
            let args = &malformed[n % malformed.len()];
            let answer = read(&mut r, args);
            let label = format!("bound {bound}, {args}: {}", logs(&r));
            assert_eq!(answer.expect("refused")["error"], "TypeError", "{label}");
        }
        if !bound {
            let args = json!({"id": "k1", "keys": "Control+Alt+K"});
            assert_eq!(read(&mut r, &args).unwrap()["registered"], true);
        }
    }
}

/// The read `r` asks now, dispatched and not answered: its ticket and the
/// registration it names.
fn unanswered_read(r: &mut Runner<Source>) -> (u64, u64) {
    settle(r);
    let out = r.take_requests();
    assert_eq!(out.len(), 1, "{}", logs(r));
    let _ = r.native_work(&out[0].request);
    let body: Json = serde_json::from_slice(&out[0].request.body).unwrap();
    (out[0].ticket, number(&[body]))
}

/// A response carrying `body`.
fn response(body: &Json) -> exact_runner::Outcome {
    exact_runner::Outcome::Response(exact_runner::Response {
        status: 200,
        headers: Vec::new(),
        body: body.to_string().into_bytes(),
    })
}

/// LLP 1133.002 D14: reads and releases reach the implementation in the
/// order the runner decided them. The host's dispatch of a registration's
/// read hands it over at once, so a release decided after it follows it,
/// however late the host runs the dispatch's work; a dispatch made after
/// its reader left is refused `AbortError` and installs nothing.
#[test]
fn a_registrations_read_reaches_its_implementation_before_its_release() {
    for late in [false, true] {
        let app = marked(if late { "withdrawn" } else { "handed" }, HEARD, None);
        let mut r = boot(&app, "macos");
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = told.clone();
        r.native_slot().host(Some(Arc::new(
            move |body: Vec<u8>, reply: exact_runner::Reply| {
                let body: Json = serde_json::from_slice(&body).unwrap();
                let (id, keys) = (&body["args"]["id"], &body["args"]["keys"]);
                let answer = json!({"id": id, "keys": keys, "registered": true, "reason": null});
                heard.lock().unwrap().push(body);
                reply.send(response(&answer));
            },
        )));
        r.bind_extensions(&["marks", "global-shortcuts"], &[]);
        settle(&mut r);
        let out = r.take_requests();
        assert_eq!(out.len(), 1, "{}", logs(&r));
        let snap = number(&[serde_json::from_slice(&out[0].request.body).unwrap()]);
        let dispatch = |r: &mut Runner<Source>| match r.native_work(&out[0].request) {
            exact_runner::Dispatch::Run(work) => work,
            _ => panic!("{}", logs(r)),
        };
        let work = (!late).then(|| dispatch(&mut r));
        act(&mut r, "disable");
        let work = work.unwrap_or_else(|| dispatch(&mut r));
        let settled = Arc::new(Mutex::new(None));
        let into = settled.clone();
        let reply = exact_runner::Reply::new(move |outcome| *into.lock().unwrap() = Some(outcome));
        match work {
            exact_runner::Work::Later(run) => run(reply),
            exact_runner::Work::Now(run) => reply.send(run()),
            _ => panic!("{}", logs(&r)),
        }
        let outcome = settled.lock().unwrap().take().expect("settled");
        let _ = r.fulfill(out[0].ticket, outcome.clone());
        pump(&mut r);
        let said: Vec<(&str, Option<u64>)> = (told.lock().unwrap().iter())
            .map(|b| match b["source"].is_string() {
                true => ("read", b["registration"].as_u64()),
                false => ("release", b["registration"].as_u64()),
            })
            .collect();
        let label = format!("late {late}: {}", logs(&r));
        let read = [("read", Some(snap))];
        let releases = [("release", Some(snap)), ("release", None)];
        let expected: Vec<_> = if late { Vec::new() } else { read.to_vec() };
        assert_eq!(said, [expected, releases.to_vec()].concat(), "{label}");
        let exact_runner::Outcome::Response(answer) = outcome else {
            panic!("{label}");
        };
        let answer: Json = serde_json::from_slice(&answer.body).unwrap();
        let aborted = answer["error"] == "AbortError";
        assert_eq!(aborted, late, "{label}");
    }
}

/// LLP 1133.002 D14: a press of a registration carries input only once an
/// answer said it is installed. One heard before any did is heard with no
/// input; one waiting is dropped if the answer, or the read's failure,
/// says it installed nothing, and keeps its input if it says installed.
#[test]
fn a_press_carries_input_only_once_its_installation_is_confirmed() {
    let installed =
        json!({"id": "snap", "keys": "Control+Alt+K", "registered": true, "reason": null});
    let in_use =
        json!({"id": "snap", "keys": "Control+Alt+K", "registered": false, "reason": "in-use"});
    let failed = || exact_runner::Outcome::Failed {
        kind: exact_runner::FailureKind::Network,
        message: "the module went away".into(),
    };
    let boot_bound = |name: &str| {
        let app = marked(name, HEARD, None);
        let mut r = boot(&app, "macos");
        r.bind_extensions(&["marks", "global-shortcuts"], &[]);
        (app, r)
    };

    // Heard while its read is unanswered: the handler runs with no input.
    let (_app, mut r) = boot_bound("unconfirmed");
    let (ticket, snap) = unanswered_read(&mut r);
    numbered_press(&mut r, snap, CallOrigin::App);
    settle(&mut r);
    r.fulfill(ticket, response(&installed)).unwrap();
    pump(&mut r);
    assert_eq!(refusals(&r), 1, "{}", logs(&r));
    assert_eq!(count(&r, "shortcuts"), 0., "{}", logs(&r));

    // Waiting while its read is answered or fails.
    let cases = [
        ("confirmed", response(&installed), 1.),
        ("in-use", response(&in_use), 0.),
        ("failed", failed(), 0.),
    ];
    for (name, outcome, admitted) in cases {
        let (_app, mut r) = boot_bound(name);
        let (ticket, snap) = unanswered_read(&mut r);
        numbered_press(&mut r, snap, CallOrigin::App);
        let _ = r.fulfill(ticket, outcome);
        pump(&mut r);
        let label = format!("{name}: {}", logs(&r));
        assert_eq!(count(&r, "shortcuts"), admitted, "{label}");
        let dropped = format!("dropped, registration {snap} installed nothing");
        assert_eq!(logs(&r).contains(&dropped), admitted == 0., "{label}");
    }

    // Arriving after the read failed.
    let (_app, mut r) = boot_bound("failed-before");
    let (ticket, snap) = unanswered_read(&mut r);
    let _ = r.fulfill(ticket, failed());
    pump(&mut r);
    numbered_press(&mut r, snap, CallOrigin::App);
    pump(&mut r);
    let dropped = format!("dropped, registration {snap} installed nothing");
    assert!(logs(&r).contains(&dropped), "{}", logs(&r));
    assert_eq!(count(&r, "shortcuts"), 0., "{}", logs(&r));
}

const HELD: &str = r#"use globalShortcut, globalshortcut, globalshortcutup, GlobalShortcut from "@exact/global-shortcuts"

component App
  state enabled = true
  state downs = 0
  state ups = 0
  resource snap = globalShortcut(id="snap", keys="Control+Alt+K") when enabled as shape GlobalShortcut
  action down(id: string)
    enabled = false
    downs = downs + 1
  action up(id: string)
    ups = ups + 1
  action enable
    enabled = true
  view
    column globalshortcut=down globalshortcutup=up
      text "Keys"
"#;

/// The presses and the releases `HELD`'s handlers heard.
fn edges(r: &Runner<Source>) -> (f64, f64) {
    (count(r, "downs"), count(r, "ups"))
}

/// The host raises the release of `snap` from registration `number`.
fn numbered_release(r: &mut Runner<Source>, number: u64) {
    let event = "globalshortcutup";
    (r.raise_registered_event(number, "global-shortcuts", event, SNAP, CallOrigin::App)).unwrap();
}

/// LLP 1133.002 D14: each press heard is owed one release, heard under its
/// registration's cause even once that registration has closed: here the
/// press's own handler closes it. A release with no press heard is not.
#[test]
fn a_press_heard_is_owed_its_release_after_its_registration_closes() {
    let app = marked("owed", HELD, None);
    let mut r = boot(&app, "macos");
    r.bind_extensions(&["global-shortcuts"], &[]);
    let snap = number(&pump(&mut r));
    numbered_release(&mut r, snap);
    pump(&mut r);
    let unpressed = format!("dropped, registration {snap} has no press heard");
    assert!(logs(&r).contains(&unpressed), "{}", logs(&r));
    assert_eq!(count(&r, "ups"), 0.);

    // Both edges wait, and the press's handler closes its reader.
    numbered_press(&mut r, snap, CallOrigin::App);
    numbered_release(&mut r, snap);
    pump(&mut r);
    assert_eq!(edges(&r), (1., 1.), "{}", logs(&r));
    numbered_release(&mut r, snap);
    pump(&mut r);
    assert_eq!(count(&r, "ups"), 1., "{}", logs(&r));

    // The lift arrives after the press's handler closed its registration.
    act(&mut r, "enable");
    let again = number(&pump(&mut r));
    numbered_press(&mut r, again, CallOrigin::App);
    pump(&mut r);
    numbered_release(&mut r, again);
    pump(&mut r);
    assert_eq!(edges(&r), (2., 2.), "{}", logs(&r));

    // The substitute's held chord, withdrawn by the press's own handler.
    let app = marked("owed-substitute", HELD, None);
    let mut r = boot(&app, "macos");
    let entries = shortcuts(&r);
    let down = json!({"op": "tap", "ticket": entries[0]["ref"], "choice": "down"});
    op(&mut r, down).unwrap();
    pump(&mut r);
    assert_eq!(edges(&r), (1., 1.), "{}", logs(&r));
}

/// LLP 1133.002 D14: a reload carries the registrations still open, whose
/// installations the host may keep, and a press naming one is heard with
/// no input. A press naming one that closed before the reload is dropped.
#[test]
fn a_reload_drops_presses_of_registrations_closed_before_it() {
    let app = marked("closed-reload", HEARD, None);
    let mut r = boot(&app, "macos");
    r.bind_extensions(&["marks", "global-shortcuts"], &[]);
    let closed = number(&pump(&mut r));
    act(&mut r, "disable");
    pump(&mut r);
    let (plan, _) = contract::compile_path_all(&app.0.join("app.contract"), false).unwrap();
    let kernel = exact_kernel::Kernel::with_monospace();
    let source = boxed(super::Grants(GRANTED));
    let carried = r.carry();
    let mut r =
        Runner::boot_carrying(plan, source, kernel, &carried, Default::default(), "/").unwrap();
    r.set_module_target("macos");
    r.bind_extensions(&["marks", "global-shortcuts"], &[]);
    pump(&mut r);
    numbered_press(&mut r, closed, CallOrigin::App);
    pump(&mut r);
    let dropped = format!("dropped, registration {closed} is not open");
    assert!(logs(&r).contains(&dropped), "{}", logs(&r));
    assert_eq!(refusals(&r), 0, "{}", logs(&r));
}
