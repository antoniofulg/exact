//! `pointerdown` and `pointerup` (LLP 1005 §3; Charlie, 2026-10-03, the
//! Signal Clone's hold-to-record mic as the consumer): DOM's names for a
//! touch or the primary button going down on a node and coming up, before
//! and apart from `press`; and `pointermove`, each with an optional
//! `PointerEvent` (LLP 1056 §3 stage 3; the paint diary's F1).

use crate::source::{boxed, NoData};
use exact_kernel::Kernel;
use exact_plan::{EventKind, Value};
use exact_runner::{Event, PointerEvent, Runner};

const MIC: &str = r#"component App
  state recording = false
  state sent = 0
  state log = ""
  action begin
    recording = true
    log = `${log}d`
  action end
    recording = false
    sent = sent + 1
    log = `${log}u`
  action tapped
    log = `${log}p`
  view
    button pointerdown=begin pointerup=end press=tapped testId="mic"
      text (recording ? "recording" : "idle")
"#;

#[test]
fn pointer_down_and_up_run_their_actions_beside_press() {
    let plan = contract::compile(MIC).unwrap_or_else(|e| panic!("{e}"));
    let mut r = Runner::boot(
        plan,
        boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let mic = r
        .kernel()
        .node_by_key(r.kernel().find_by_test_id("mic")[0])
        .unwrap()
        .id;
    assert_eq!(
        r.handlers_of(mic),
        vec![
            EventKind::Pointerdown,
            EventKind::Pointerup,
            EventKind::Press
        ]
    );
    r.dispatch(mic, Event::Pointerdown(at("3,4,0,1,0.5,touch,7,13,14")))
        .unwrap();
    assert_eq!(r.slot("recording"), Some(&Value::Bool(true)));
    r.dispatch(mic, Event::Pointerup(at("3,4,0,0,0,touch,7,13,14")))
        .unwrap();
    r.dispatch(mic, Event::Press).unwrap();
    assert_eq!(r.slot("sent"), Some(&Value::Number(1.0)));
    assert_eq!(
        r.slot("log"),
        Some(&Value::str("dup")),
        "DOM's order: down, up, then the click"
    );
}

fn at(line: &str) -> PointerEvent {
    PointerEvent::parse(line).unwrap()
}

#[test]
fn plan_shapes_follow_emitted_field_reads_and_placeholders() {
    let src = r#"component App
  state x = 0
  action picked(e: MouseEvent)
    x = e.clientX
  view
    button "Press" press=picked
"#;
    let legacy = contract::compile(src).unwrap();
    assert!(!legacy.needs_extended_event_records());
    let with_helper = format!("fn clicks(e: MouseEvent): number = e.detail\n\n{src}");
    let unused = contract::compile(&with_helper).unwrap();
    assert_eq!(legacy.encode(), unused.encode());
    let called = contract::compile(&with_helper.replace("e.clientX", "clicks(e)")).unwrap();
    assert!(called.needs_extended_event_records());
    let legacy_bytes = legacy.encode();
    let mut expanded_bytes = called.encode();
    assert_ne!(&legacy_bytes[4..8], &expanded_bytes[4..8]);
    assert_eq!(&legacy_bytes[8..16], &expanded_bytes[8..16]);
    assert!(exact_plan::Plan::decode(&expanded_bytes)
        .unwrap()
        .needs_extended_event_records());
    expanded_bytes[4..8].copy_from_slice(&legacy_bytes[4..8]);
    assert!(exact_plan::Plan::decode(&expanded_bytes).is_err());

    let src = r#"shape Input
  press: MouseEvent

component App
  resource input = source() as shape Input else empty(press=empty(detail=2))
  view
    text `${input.press.clientX}`
"#;
    let legacy = contract::compile(&src.replace("detail=2", "clientX=2")).unwrap();
    let expanded = contract::compile(src).unwrap();
    assert!(!legacy.needs_extended_event_records());
    assert!(expanded.needs_extended_event_records());
    let placeholder =
        Value::from_bytes(expanded.bytes(expanded.resources[0].placeholder_value)).unwrap();
    let Value::Record(input) = placeholder else {
        panic!("expected Input record");
    };
    let Value::Record(press) = &input[0] else {
        panic!("expected MouseEvent record");
    };
    assert_eq!(press[6], Value::Number(2.0));
}

#[test]
fn press_and_pointer_report_the_sample_that_made_the_event() {
    let src = r#"component App
  state log = ""
  action picked(e: MouseEvent)
    log = `${log}${e.detail}:${e.pointerType};`
  action touched(e: PointerEvent)
    log = `${log}${e.isPrimary ? "primary" : "secondary"};`
  view
    button "Press" testId="press" press=picked pointerdown=touched contextmenu=touched
"#;
    let mut r = Runner::boot(
        contract::compile(src).unwrap_or_else(|e| panic!("{e}")),
        boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let button = r
        .kernel()
        .node_by_key(r.kernel().find_by_test_id("press")[0])
        .unwrap()
        .id;
    for event in [
        Event::Press,
        Event::press("Shift+").unwrap(),
        Event::press("0,0,").unwrap(),
        Event::press("1,2,Shift+,2,mouse").unwrap(),
        Event::press("1,2,,-1,pen").unwrap(),
        Event::press("1,2,,0,touch").unwrap(),
        Event::Pointerdown(at("1,2,0,1,0.5,touch,3,1,2")),
        Event::Pointerdown(at("1,2,0,1,0.5,touch,4,1,2,Alt+,false")),
        Event::Contextmenu,
        Event::contextmenu_payload("1,2,2,2,0.5,mouse,1,1,2").unwrap(),
    ] {
        r.dispatch(button, event).unwrap();
    }
    assert_eq!(
        r.slot("log"),
        Some(&Value::str(
            "0:;0:;1:;2:mouse;-1:pen;0:touch;primary;secondary;secondary;secondary;"
        ))
    );
    for bad in [
        "1,2,,2",
        "1,2,,NaN,mouse",
        "1,2,,-2147483649,",
        "1,2,,1,trackpad",
        "1,2,,1,pen,",
    ] {
        assert!(Event::press(bad).is_none(), "{bad}");
    }
    assert!(PointerEvent::parse("1,2,0,1,0.5,touch,4,1,2,,yes").is_none());
}

#[test]
fn event_records_refuse_unadmitted_fields_and_forms_by_name() {
    for (record, event, fields) in [
        (
            "KeyboardEvent",
            "key",
            &[
                "defaultPrevented",
                "target",
                "selectionStart",
                "selectionEnd",
                "direction",
            ][..],
        ),
        (
            "MouseEvent",
            "press",
            &["isTrusted", "defaultPrevented"][..],
        ),
        (
            "PointerEvent",
            "pointercancel",
            &[
                "movementX",
                "movementY",
                "target",
                "width",
                "height",
                "defaultPrevented",
                "reason",
            ][..],
        ),
    ] {
        let lead = if event == "key" { "name: string, " } else { "" };
        for field in fields {
            let src = format!("component App\n  action read({lead}e: {record})\n    let x = e.{field}\n  view\n    button \"Button\" {event}=read\n");
            let error = contract::compile(&src).unwrap_err();
            assert_eq!(error.id, "type-unknown-field", "{error}");
            assert!(error.message.contains(&format!("`{field}`")), "{error}");
        }
    }
    for (declaration, binding, name) in [
        ("action read(name: string, e: KeyboardEvent)\n    let x = e.getModifierState(\"CapsLock\")", "key=read", "getModifierState"),
        ("action read\n    let x = KeyboardEvent(key=\"x\")", "press=read", "KeyboardEvent"),
        ("action read(e: PointerEvent)\n    let x = e.clientX", "hover=read", "PointerEvent"),
        ("action read(hovered: bool, e: PointerEvent)\n    let x = e.clientX", "hover=read", "PointerEvent"),
        ("action read\n    let x = 1", "pointerdowncapture=read", "pointerdowncapture"),
    ] {
        let src = format!("component App\n  {declaration}\n  view\n    button \"Button\" {binding}\n");
        let error = contract::compile(&src).unwrap_err();
        assert!(error.message.contains(name), "expected {name}: {error}");
    }
}

/// A parameter of another type is an argument left unbound, not the
/// record: the arity refusal names both declarations.
#[test]
fn a_pointer_handler_takes_a_pointer_event_or_nothing() {
    let src = MIC.replace("action begin\n", "action begin(x: number)\n");
    let e = contract::compile(&src).unwrap_err();
    assert_eq!(e.id, "analyze-handler-arity", "{e}");
    assert!(e.message.contains("for its `PointerEvent`"), "{e}");
}

const PAD: &str = r#"component App
  state points = ""
  state pressing = 0
  action down(tool: string, e: PointerEvent)
    points = `${tool}:${e.pointerType}#${e.pointerId}@${e.offsetX},${e.offsetY}`
    pressing = e.pressure
  action move(e)
    points = `${points} ${e.offsetX},${e.offsetY}/${e.buttons}@${e.clientX},${e.clientY}`
  action up(e: PointerEvent)
    points = `${points} up${e.button}/${e.buttons}`
  view
    canvas pointerdown=down("pen") pointermove=move pointerup=up testId="pad" width=200 height=100
"#;

#[test]
fn pointer_events_hand_their_record_to_an_action_that_takes_it() {
    let plan = contract::compile(PAD).unwrap_or_else(|e| panic!("{e}"));
    let mut r = Runner::boot(
        plan,
        boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let pad = r
        .kernel()
        .node_by_key(r.kernel().find_by_test_id("pad")[0])
        .unwrap()
        .id;
    r.dispatch(pad, Event::Pointerdown(at("10,20,0,1,0.75,pen,3,110,220")))
        .unwrap();
    r.dispatch(
        pad,
        Event::Pointermove(at("12.5,22,-1,1,0.8,pen,3,112.5,222")),
    )
    .unwrap();
    r.dispatch(pad, Event::Pointerup(at("13,23,0,0,0,pen,3,113,223")))
        .unwrap();
    assert_eq!(
        r.slot("points"),
        Some(&Value::str("pen:pen#3@10,20 12.5,22/1@112.5,222 up0/0"))
    );
    assert_eq!(r.slot("pressing"), Some(&Value::Number(0.75)));
    // A mouse's back and forward buttons, by DOM's numbers (UI Events
    // `button` 3 and 4, `buttons` bits 8 and 16), as Chrome reports them.
    for (down, up, heard) in [
        ("5,5,3,8,0.5,mouse,1,5,5", "5,5,3,0,0,mouse,1,5,5", "up3/0"),
        ("5,5,4,16,0.5,mouse,1,5,5", "5,5,4,0,0,mouse,1,5,5", "up4/0"),
    ] {
        r.dispatch(pad, Event::Pointerdown(at(down))).unwrap();
        r.dispatch(pad, Event::Pointerup(at(up))).unwrap();
        let points = r.slot("points").unwrap().as_str().unwrap().to_string();
        assert!(points.ends_with(heard), "{points}");
    }
}

/// Gallery F20: a `press` action that takes one more parameter hears the
/// click's `MouseEvent` — the modifiers held, for shift-click range
/// selection and ⌘-click — and a pointer's record carries them too.
#[test]
fn a_press_hears_the_modifiers_held() {
    let src = r#"component App
  state log = ""
  action pick(id: string, e: MouseEvent)
    log = `${log}${id}${e.shiftKey ? "+shift" : ""}${e.metaKey ? "+meta" : ""};`
  action down(e: PointerEvent)
    log = `${log}down${e.altKey ? "+alt" : ""};`
  view
    button press=pick("a") pointerdown=down testId="a"
      text log
"#;
    let plan = contract::compile(src).unwrap_or_else(|e| panic!("{e}"));
    let mut r = Runner::boot(
        plan,
        boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let a = r
        .kernel()
        .node_by_key(r.kernel().find_by_test_id("a")[0])
        .unwrap()
        .id;
    r.dispatch(a, Event::Press).unwrap();
    r.dispatch(a, Event::press("Shift+Meta+").unwrap()).unwrap();
    r.dispatch(a, Event::Pointerdown(at("1,1,0,1,0.5,mouse,1,1,1,Alt")))
        .unwrap();
    assert_eq!(r.slot("log"), Some(&Value::str("a;a+shift+meta;down+alt;")));
    assert!(Event::press("Hyper").is_none());
    assert_eq!(Event::press(""), Some(Event::Press));
}

/// LLP 1021 D2: a press's `MouseEvent` says where the pointer was, from the
/// viewport, so a popover can open there; a keyboard's or assistive press is
/// at 0, 0, as Chrome's synthetic `click` is.
#[test]
fn a_press_hears_where_the_pointer_was() {
    let src = r#"component App
  state log = ""
  action pick(e: MouseEvent)
    log = `${log}${e.clientX},${e.clientY}${e.shiftKey ? "+shift" : ""};`
  view
    button press=pick testId="a"
      text log
"#;
    let plan = contract::compile(src).unwrap_or_else(|e| panic!("{e}"));
    let mut r = Runner::boot(
        plan,
        boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let a = r
        .kernel()
        .node_by_key(r.kernel().find_by_test_id("a")[0])
        .unwrap()
        .id;
    r.dispatch(a, Event::press("30.5,8").unwrap()).unwrap();
    r.dispatch(a, Event::press("120,40,Shift+").unwrap())
        .unwrap();
    r.dispatch(a, Event::Press).unwrap();
    assert_eq!(r.slot("log"), Some(&Value::str("30.5,8;120,40+shift;0,0;")));
    for bad in ["1", "1,", "1,2,3", "NaN,1", "1,2,Hyper"] {
        assert!(Event::press(bad).is_none(), "{bad}");
    }
}

/// A board's input as a canvas editor hears it (studio diary R3, R17, R19,
/// R22): a `contextmenu` at its point, a `wheel` (⌘-scroll and a pinch,
/// a Control-held wheel) that it claims with `preventDefault()`, files
/// dropped as `Picked` records whose `path` is a `doc:` handle, and
/// `beforeunload` asking before the window closes while there are unsaved
/// changes.
#[test]
fn a_board_hears_its_menu_point_its_wheel_its_drop_and_its_unload() {
    const BOARD: &str = r#"component App
  state zoom = 1
  state menu = ""
  state dropped = ""
  state dirty = true
  action openMenu(e: PointerEvent)
    menu = `${e.offsetX},${e.offsetY},${e.buttons}`
  action wheeled(e: WheelEvent)
    if e.ctrlKey or e.metaKey
      zoom = zoom - e.deltaY / 100
      preventDefault()
  action took(e: DragEvent)
    dropped = `${e.files.length} ${e.files.map(f => `${f.path}:${f.name}:${f.type}:${f.size}`).join("+")} ${e.offsetX}`
  action leaving
    if dirty
      preventDefault()
  view
    box testId="world" width=400 height=300 contextmenu=openMenu wheel=wheeled drop=took beforeunload=leaving
"#;
    let plan = contract::compile(BOARD).unwrap_or_else(|e| panic!("{e}"));
    let mut r = Runner::boot(
        plan,
        boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let world = r
        .kernel()
        .node_by_key(r.kernel().find_by_test_id("world")[0])
        .unwrap()
        .id;
    let event = |kind: u32, payload: &str| Event::of_host_kind(kind, payload).unwrap();
    r.dispatch(world, event(10, "40,8,2,2,0.5,mouse,1,40,8"))
        .unwrap();
    assert_eq!(r.slot("menu"), Some(&Value::str("40,8,2")));
    // A keyboard's menu key: no point, DOM's record at the origin.
    r.dispatch(world, Event::Contextmenu).unwrap();
    assert_eq!(r.slot("menu"), Some(&Value::str("0,0,0")));
    // A plain wheel scrolls: nothing claims it.
    r.dispatch(world, event(37, "10,10,0,120,0")).unwrap();
    assert_eq!(r.slot("zoom"), Some(&Value::Number(1.0)));
    assert!(!r.take_commands().iter().any(|c| c.name == "preventDefault"));
    // A pinch out (Control held, a negative deltaY) zooms and is claimed.
    r.dispatch(world, event(37, "10,10,0,-50,0,Control"))
        .unwrap();
    assert_eq!(r.slot("zoom"), Some(&Value::Number(1.5)));
    assert!(r.take_commands().iter().any(|c| c.name == "preventDefault"));
    r.dispatch(
        world,
        event(
            38,
            concat!(
                "12,30,112,130,Shift\n",
                r#"[[["doc:/3/plan.board","plan.board","application/octet-stream",12],["doc:/4/b.board","b.board","application/octet-stream",34]],"","",["files"],[]]"#
            ),
        ),
    )
    .unwrap();
    assert_eq!(
        r.slot("dropped"),
        Some(&Value::str(
            "2 doc:/3/plan.board:plan.board:application/octet-stream:12+doc:/4/b.board:b.board:application/octet-stream:34 12"
        ))
    );
    assert!(
        Event::of_host_kind(
            38,
            concat!(
                "12,30,12,30\n",
                r#"[[["/tmp/plan.board","plan.board","application/octet-stream",12]],"","",["files"],[]]"#
            )
        )
        .is_err(),
        "only minted handles drop"
    );
    assert!(
        Event::of_host_kind(
            38,
            concat!(
                "12,30,12,30\n",
                r#"[["doc:/3/plan.board"],"","",["files"],[]]"#
            )
        )
        .is_err(),
        "bare handles are refused on kind 38's web wire"
    );
    // A folder drops with empty type and size 0.
    r.dispatch(
        world,
        event(
            38,
            concat!(
                "0,0,0,0\n",
                r#"[[["doc:/5/photos","photos","",0]],"","",["files"],[]]"#
            ),
        ),
    )
    .unwrap();
    assert_eq!(
        r.slot("dropped"),
        Some(&Value::str("1 doc:/5/photos:photos::0 0"))
    );
    // The runner refuses to dispatch a drop with an unread/negative/fractional size,
    // mismatched handle name, positive size with folder-only empty type, or non-doc path.
    let bad_drop = exact_runner::DropEvent::parse(concat!(
        "0,0,0,0\n",
        r#"[[["doc:/5/a.txt","a.txt","text/plain",1]],"","",["files"],[]]"#
    ))
    .unwrap();
    for size in [-1.0, 1.5, f64::NAN] {
        let mut d = bad_drop.clone();
        d.files[0].size = size;
        assert!(r.dispatch(world, Event::Drop(d)).is_err());
    }
    let mut wrong_name = bad_drop.clone();
    wrong_name.files[0].name = "other.txt".into();
    assert!(r.dispatch(world, Event::Drop(wrong_name)).is_err());
    let mut folder_with_size = bad_drop.clone();
    folder_with_size.files[0].mime.clear();
    assert!(r.dispatch(world, Event::Drop(folder_with_size)).is_err());
    for path in ["/tmp/a.txt", "doc:/oops/a.txt", "doc:/1/../a.txt"] {
        let mut bad_path = bad_drop.clone();
        bad_path.files[0].path = path.into();
        assert!(r.dispatch(world, Event::Drop(bad_path)).is_err(), "{path}");
    }
    r.take_commands();
    r.dispatch(world, event(36, "")).unwrap();
    assert!(
        r.take_commands().iter().any(|c| c.name == "preventDefault"),
        "unsaved: the window stays"
    );
}

/// A file drag over a column (the oracle's chat column, T3 Code
/// `ChatView.tsx`): `dragenter` and `dragleave` bracket it so the app can
/// draw a drop overlay; their `DragEvent` has the point and no files.
#[test]
fn a_column_hears_a_file_drag_enter_and_leave() {
    const COLUMN: &str = r#"component App
  state over = false
  state at = ""
  action entered(e: DragEvent)
    over = true
    at = `${e.offsetX},${e.offsetY},${e.files.length}`
  action left
    over = false
  view
    column testId="column" width=300 height=200 dragenter=entered dragleave=left
"#;
    let plan = contract::compile(COLUMN).unwrap_or_else(|e| panic!("{e}"));
    let mut r = Runner::boot(
        plan,
        boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let column = r
        .kernel()
        .node_by_key(r.kernel().find_by_test_id("column")[0])
        .unwrap()
        .id;
    assert_eq!(
        r.handlers_of(column),
        vec![EventKind::Dragenter, EventKind::Dragleave]
    );
    r.dispatch(column, Event::of_host_kind(55, "7,9,17,19\n[]").unwrap())
        .unwrap();
    assert_eq!(r.slot("over"), Some(&Value::Bool(true)));
    assert_eq!(r.slot("at"), Some(&Value::str("7,9,0")));
    r.dispatch(column, Event::of_host_kind(56, "0,0,0,0\n[]").unwrap())
        .unwrap();
    assert_eq!(r.slot("over"), Some(&Value::Bool(false)));
}

/// A list's insertion line (LLP 1094.000 D18): `dragover` alone tells the
/// node where a drag is, with the host's answer for it and the point from
/// the viewport, and needs the drag in as `drop` does; an action that
/// leaves the record still hears it.
#[test]
fn a_list_hears_where_a_drag_is_and_its_answer() {
    const LIST: &str = r#"component App
  state line = -1
  state seen = ""
  state moves = 0
  action moved(e: DragEvent)
    line = e.dropEffect == "copy" ? round(e.offsetY / 44) : -1
    seen = `${e.offsetX},${e.offsetY},${e.clientX},${e.clientY},${e.files.length},${e.shiftKey}`
  action counted
    moves = moves + 1
  view
    column
      column testId="list" width=300 height=200 dragover=moved
      column testId="other" width=300 height=200 dragover=counted
"#;
    let plan = contract::compile(LIST).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        exact_runner::uses(&plan).has(exact_runner::Capability::DragIn),
        "dragover alone takes the drag in"
    );
    let mut r = Runner::boot(
        plan,
        boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let node = |id: &str| {
        r.kernel()
            .node_by_key(r.kernel().find_by_test_id(id)[0])
            .unwrap()
            .id
    };
    let (list, other) = (node("list"), node("other"));
    assert_eq!(r.handlers_of(list), vec![EventKind::Dragover]);
    r.dispatch(
        list,
        Event::of_host_kind(71, "10,100,30,160,Shift\ncopy\n[\"files\"]").unwrap(),
    )
    .unwrap();
    assert_eq!(r.slot("line"), Some(&Value::Number(2.0)));
    assert_eq!(r.slot("seen"), Some(&Value::str("10,100,30,160,0,true")));
    // Over a field that keeps the drag, the answer is the field's: the line goes
    r.dispatch(
        list,
        Event::of_host_kind(71, "10,100,30,160\nnone\n[]").unwrap(),
    )
    .unwrap();
    assert_eq!(r.slot("line"), Some(&Value::Number(-1.0)));
    r.dispatch(other, Event::of_host_kind(71, "1,1,1,1\nnone\n[]").unwrap())
        .unwrap();
    assert_eq!(r.slot("moves"), Some(&Value::Number(1.0)));
}
