//! Role-group focus recovery across input, timer and source commits (LLP 1166.000 D6).
use super::*;
use exact_runner::Value;

fn boot(source: &str) -> Presenter<()> {
    let (mut p, error) = Presenter::boot_with(
        &crate::test_plan(source),
        (),
        (480., 600.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.serve_overlays();
    p.frame();
    p
}

fn id(p: &Presenter<()>, name: &str) -> ViewId {
    let k = p.host.kernel();
    k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
}

fn log(p: &Presenter<()>) -> String {
    p.host
        .runner()
        .slot("log")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

#[test]
fn a1_b3b_overdue_change_task_before_removal_delivers_waiting_key_to_recovered_tab() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state seed = 0
  state seen = 0
  state log = ""
  task bump mount
    after(5, doBump)
  task onSeed key=seed
    change(doSeed)
  task dropB mount
    after(10, doDrop)
  action doBump
    seed = 1
  action doSeed
    seen = seed
  action doDrop
    tabs = tabs.filter(t => t != "b")
  action onKey(name: string, k: string)
    log = `${log}key:${name}:${k};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t key=onKey(t)
"#;
    let mut p = boot(SOURCE);
    assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
    p.key_down("x", 20.);
    p.run_commands(|| ());
    assert_eq!(p.focus(), Some(id(&p, "c")));
    assert_eq!(log(&p), "key:c:x;");
}

#[test]
fn a2_earlier_timer_focus_command_prevents_spurious_recovery_on_later_removal() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state mode = "focus"
  state log = ""
  task moveFocus mount
    after(5, doMove)
  task dropB mount
    after(10, doDrop)
  action useBlur
    mode = "blur"
  action doMove
    if mode == "focus"
      focus("other")
    else
      blur()
  action doDrop
    tabs = tabs.filter(t => t != "b")
  action onFocus(name: string)
    log = `${log}focus:${name};`
  action onBlur(name: string)
    log = `${log}blur:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t focus=onFocus(t) blur=onBlur(t)
      button "Other" id="other" testId="other" focus=onFocus("other") blur=onBlur("other")
      button "Blur" testId="use-blur" retainFocus=true press=useBlur
"#;
    for use_blur in [false, true] {
        let mut stepped = boot(SOURCE);
        if use_blur {
            stepped.tap(id(&stepped, "use-blur")).unwrap();
        }
        assert!(stepped.set_focus(Some(id(&stepped, "b")), 0.).is_none());
        assert!(stepped.clock(5.).1.is_none());
        stepped.run_commands(|| ());
        assert!(stepped.clock(10.).1.is_none());
        stepped.run_commands(|| ());

        let mut jumped_clock = boot(SOURCE);
        if use_blur {
            jumped_clock.tap(id(&jumped_clock, "use-blur")).unwrap();
        }
        assert!(jumped_clock
            .set_focus(Some(id(&jumped_clock, "b")), 0.)
            .is_none());
        assert!(jumped_clock.clock(10.).1.is_none());
        jumped_clock.run_commands(|| ());

        let mut jumped_adv = boot(SOURCE);
        if use_blur {
            jumped_adv.tap(id(&jumped_adv, "use-blur")).unwrap();
        }
        assert!(jumped_adv
            .set_focus(Some(id(&jumped_adv, "b")), 0.)
            .is_none());
        assert!(jumped_adv.advance(10.).is_none());
        jumped_adv.run_commands(|| ());

        let expected = (!use_blur).then(|| id(&stepped, "other"));
        assert_eq!(stepped.focus(), expected);
        assert_eq!(
            jumped_clock.focus(),
            (!use_blur).then(|| id(&jumped_clock, "other")),
            "clock use_blur={use_blur} log={}",
            log(&jumped_clock)
        );
        assert_eq!(
            jumped_adv.focus(),
            (!use_blur).then(|| id(&jumped_adv, "other")),
            "advance use_blur={use_blur} log={}",
            log(&jumped_adv)
        );
        assert_eq!(
            log(&jumped_clock),
            log(&stepped),
            "clock use_blur={use_blur}"
        );
        assert_eq!(
            log(&jumped_adv),
            log(&stepped),
            "advance use_blur={use_blur}"
        );
        assert!(!log(&jumped_clock).contains("focus:c;"));
    }

    // Mirror case: starting with empty focus, 5 ms focuses tab B and 10 ms removes B -> recovers C.
    const FOCUS_THEN_REMOVE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state log = ""
  task t1 mount
    after(5, focusB)
  task t2 mount
    after(10, doDrop)
  action focusB
    focus("b")
  action doDrop
    tabs = tabs.filter(t => t != "b")
  action onFocus(name: string)
    log = `${log}focus:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t focus=onFocus(t)
"#;
    let mut from_empty = boot(FOCUS_THEN_REMOVE);
    assert_eq!(from_empty.focus(), None);
    assert!(from_empty.clock(10.).1.is_none());
    from_empty.run_commands(|| ());
    assert_eq!(from_empty.focus(), Some(id(&from_empty, "c")));
    assert_eq!(log(&from_empty), "focus:b;focus:c;");
}

#[test]
fn a3_same_deadline_timers_deliver_focusout_and_recovery_before_second_timer() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state log = ""
  task t1 mount
    after(10, doDrop)
  task t2 mount
    after(10, doSecond)
  action doDrop
    tabs = tabs.filter(t => t != "b")
  action doSecond
    log = `${log}second;`
  action onOut
    log = `${log}out;`
  action onFocus(name: string)
    log = `${log}focus:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views" focusout=onOut
        for t in tabs key=t
          button t id=t role="tab" testId=t focus=onFocus(t)
"#;
    for use_clock in [true, false] {
        let mut p = boot(SOURCE);
        assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
        if use_clock {
            assert!(p.clock(10.).1.is_none());
        } else {
            assert!(p.advance(10.).is_none());
        }
        p.run_commands(|| ());
        assert_eq!(p.focus(), Some(id(&p, "c")));
        assert_eq!(
            log(&p),
            "focus:b;out;focus:c;second;",
            "use_clock={use_clock}"
        );
    }
}

#[test]
fn a4_finish_removed_commit_drains_commands_when_pending_is_empty() {
    const RECOVER_THEN_FOCUS: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state log = ""
  task t1 mount
    after(10, doDrop)
  task t2 mount
    after(20, doLater)
  action doDrop
    tabs = tabs.filter(t => t != "b")
  action doLater
    log = `${log}t2;`
  action onFocus(name: string)
    log = `${log}focus:${name};`
    if name == "c"
      focus("other")
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t focus=onFocus(t)
      button "Other" id="other" testId="other" focus=onFocus("other")
"#;
    let mut p = boot(RECOVER_THEN_FOCUS);
    assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
    assert!(p.clock(20.).1.is_none());
    p.run_commands(|| ());
    assert_eq!(p.focus(), Some(id(&p, "other")));
    assert_eq!(log(&p), "focus:b;focus:c;focus:other;t2;");

    const LAST_TAB_FOCUS: &str = r#"component App
  state tabs = ["b"]
  state log = ""
  task t1 mount
    after(10, doDrop)
  task t2 mount
    after(20, doLater)
  action doDrop
    tabs = []
    focus("other")
  action doLater
    log = `${log}t2;`
  action onFocus(name: string)
    log = `${log}focus:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t focus=onFocus(t)
      button "Other" id="other" testId="other" focus=onFocus("other")
"#;
    let mut p2 = boot(LAST_TAB_FOCUS);
    assert!(p2.set_focus(Some(id(&p2, "b")), 0.).is_none());
    assert!(p2.clock(20.).1.is_none());
    p2.run_commands(|| ());
    assert_eq!(p2.focus(), Some(id(&p2, "other")));
    assert_eq!(log(&p2), "focus:b;focus:other;t2;");
}

#[test]
fn a5_inert_then_remove_matches_stepped_clock_in_single_jump() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state inertB = false
  state log = ""
  task t1 mount
    after(5, makeInert)
  task t2 mount
    after(10, doDrop)
  action makeInert
    inertB = true
  action doDrop
    tabs = tabs.filter(t => t != "b")
  action onFocus(name: string)
    log = `${log}focus:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t inert=(inertB && t == "b") focus=onFocus(t)
"#;
    let mut stepped = boot(SOURCE);
    assert!(stepped.set_focus(Some(id(&stepped, "b")), 0.).is_none());
    assert!(stepped.clock(5.).1.is_none());
    assert!(stepped.clock(10.).1.is_none());
    stepped.run_commands(|| ());
    assert_eq!(stepped.focus(), None);
    assert_eq!(log(&stepped), "focus:b;");

    let mut jumped = boot(SOURCE);
    assert!(jumped.set_focus(Some(id(&jumped, "b")), 0.).is_none());
    assert!(jumped.clock(10.).1.is_none());
    jumped.run_commands(|| ());
    assert_eq!(jumped.focus(), None, "log={}", log(&jumped));
    assert_eq!(log(&jumped), "focus:b;");
}

#[test]
fn a6_animation_frame_completes_67_removing_frame_tasks() {
    let mut src = String::from("component App\n  state tabs = [");
    for i in 0..70 {
        if i > 0 {
            src.push_str(", ");
        }
        src.push_str(&format!("\"t{i}\""));
    }
    src.push_str(
        "]\n  state count = 0\n  action popOne\n    count = count + 1\n    tabs = tabs.slice(1)\n",
    );
    for i in 0..67 {
        src.push_str(&format!("  task f{i} mount\n    every(frame, popOne)\n"));
    }
    src.push_str(
        "  view\n    column width=480 height=400\n      row role=\"tablist\" aria-label=\"Views\"\n        for t in tabs key=t\n          button t id=t role=\"tab\" testId=t\n",
    );
    let mut p = boot(&src);
    assert!(p.set_focus(Some(id(&p, "t0")), 0.).is_none());
    assert!(p.animation_frame(16.).is_none());
    assert_eq!(p.host.runner().slot("count"), Some(&Value::Number(67.)));
    assert_eq!(p.focus(), Some(id(&p, "t67")));
}

#[test]
fn b1_later_keyup_scope_does_not_merge_into_prior_keydown_pending_recovery() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state mode = "blur-c"
  state log = ""
  action useMissing
    mode = "focus-missing"
  action onKey(k: string)
    if k == "Delete"
      tabs = tabs.filter(t => t != "b")
      haptic("impact-light")
  action onKeyUp(k: string)
    if k == "Delete"
      if mode == "blur-c"
        blur("c")
      else
        focus("missing")
  action onFocus(name: string)
    log = `${log}focus:${name};`
  action onBlur(name: string)
    log = `${log}blur:${name};`
  view
    column width=480 height=400 keyup=onKeyUp
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t key=onKey focus=onFocus(t) blur=onBlur(t)
      button "Missing" testId="use-missing" retainFocus=true press=useMissing
"#;
    let mut blur_p = boot(SOURCE);
    assert!(blur_p.set_focus(Some(id(&blur_p, "b")), 0.).is_none());
    blur_p.key_down("Delete", 1.);
    blur_p.key_up("Delete", "Delete", 2.);
    blur_p.run_commands(|| ());
    assert_eq!(blur_p.focus(), None, "log={}", log(&blur_p));
    assert_eq!(log(&blur_p), "focus:b;focus:c;blur:c;");

    let mut miss_p = boot(SOURCE);
    miss_p.tap(id(&miss_p, "use-missing")).unwrap();
    assert!(miss_p.set_focus(Some(id(&miss_p, "b")), 0.).is_none());
    miss_p.key_down("Delete", 1.);
    miss_p.key_up("Delete", "Delete", 2.);
    miss_p.run_commands(|| ());
    assert_eq!(
        miss_p.focus(),
        Some(id(&miss_p, "c")),
        "log={}",
        log(&miss_p)
    );
}

#[test]
fn b2_nested_defer_recovery_inside_queued_focus_command_records_blur_batch() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state mode = "focus-other"
  state ed = ""
  state log = ""
  action setMode(m: string)
    mode = m
  action focusB
    focus("b")
  action onEdChange(v: string)
    ed = v
    tabs = tabs.filter(t => t != "b")
  action onBlur
    if mode == "focus-other"
      focus("other")
    else if mode == "focus-missing"
      focus("missing")
    else if mode == "blur-b"
      blur("b")
    else if mode == "modal"
      showModal("dlg")
  action onFocus(name: string)
    log = `${log}focus:${name};`
  view
    column width=480 height=600
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t focus=onFocus(t)
      input id="ed" testId="ed" value=ed change=onEdChange blur=onBlur
      button "FocusB" testId="go-b" retainFocus=true press=focusB
      button "Other" id="other" testId="other" focus=onFocus("other")
      dialog id="dlg" testId="dlg" aria-label="Dialog"
        button "Confirm" id="confirm" testId="confirm" autofocus=true commandfor="dlg" command="close"
      for m in ["focus-other", "focus-missing", "blur-b", "modal"] key=m
        button m testId=`m-${m}` retainFocus=true press=setMode(m)
"#;
    for mode in ["focus-other", "focus-missing", "blur-b", "modal"] {
        let mut p = boot(SOURCE);
        p.tap(id(&p, &format!("m-{mode}"))).unwrap();
        let ed = id(&p, "ed");
        p.type_text(ed, "hi").unwrap();
        p.dispatch_press(id(&p, "go-b"), 2., true);
        p.run_commands(|| ());
        p.run_commands(|| ());
        assert!(
            !log(&p).contains("focus:c;"),
            "{mode} must not prematurely focus C: {}",
            log(&p)
        );
        let expected = match mode {
            "focus-other" => Some(id(&p, "other")),
            "focus-missing" | "blur-b" => None,
            "modal" => Some(id(&p, "confirm")),
            _ => unreachable!(),
        };
        assert_eq!(p.focus(), expected, "{mode}: {}", log(&p));
    }
}

#[test]
fn b3a_overdue_removal_does_not_hold_input_on_other_presenter_entry_points() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state log = ""
  state textVal = ""
  task dropB mount
    after(10, doDrop)
  action doDrop
    tabs = tabs.filter(t => t != "b")
  action onPress
    log = `${log}press;`
  action onSubmit
    log = `${log}submit;`
  action onFocus(name: string)
    log = `${log}focus:${name};`
  action onCtx
    log = `${log}ctx;`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t focus=onFocus(t)
      button "Go" id="go" testId="go" press=onPress contextmenu=onCtx width=100 height=40
      input id="inp" testId="inp" value=textVal submit=onSubmit width=120 height=32
      button "Other" id="other" testId="other" focus=onFocus("other") width=100 height=40
"#;
    // dispatch_press (including with haptic and when now_ms trails host.now())
    let mut p = boot(SOURCE);
    assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
    p.dispatch_press(id(&p, "go"), 20., false);
    assert_eq!(log(&p), "focus:b;focus:c;press;");
    assert_eq!(p.focus(), Some(id(&p, "c")));

    let mut p_status = boot(&SOURCE.replace(
        "tabs = tabs.filter(t => t != \"b\")",
        "tabs = tabs.filter(t => t != \"b\")\n    haptic(\"impact-light\")",
    ));
    assert!(p_status.set_focus(Some(id(&p_status, "b")), 0.).is_none());
    p_status.tick(20.);
    p_status.status_press(id(&p_status, "go"), 0., false);
    assert_eq!(log(&p_status), "focus:b;focus:c;press;");
    assert_eq!(p_status.focus(), Some(id(&p_status, "c")));

    // submit_event
    let mut p2 = boot(SOURCE);
    assert!(p2.set_focus(Some(id(&p2, "b")), 0.).is_none());
    assert!(p2.submit_event(id(&p2, "inp"), 20.).is_none());
    assert_eq!(log(&p2), "focus:b;focus:c;submit;");
    assert_eq!(p2.focus(), Some(id(&p2, "c")));

    // long_press
    let mut p3 = boot(SOURCE);
    assert!(p3.set_focus(Some(id(&p3, "b")), 0.).is_none());
    let rect = p3.rect_of(id(&p3, "go")).unwrap();
    assert!(p3.long_press(rect.0 + 10., rect.1 + 10., 20.));
    assert_eq!(log(&p3), "focus:b;focus:c;ctx;");
    assert_eq!(p3.focus(), Some(id(&p3, "c")));

    // set_focus
    let mut p4 = boot(SOURCE);
    assert!(p4.set_focus(Some(id(&p4, "b")), 0.).is_none());
    assert!(p4.set_focus(Some(id(&p4, "other")), 20.).is_none());
    assert_eq!(log(&p4), "focus:b;focus:c;focus:other;");
    assert_eq!(p4.focus(), Some(id(&p4, "other")));
}

#[test]
fn b4_admitted_wait_frame_timer_finishes_removal_and_haptic_before_second_wait_timer() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c", "d"]
  state disableC = false
  state log = ""
  task t1 mount
    after(10, doDrop, wait=frame)
  task t2 mount
    after(10, doDisable, wait=frame)
  action doDrop
    tabs = tabs.filter(t => t != "b")
    haptic("impact-light")
  action doDisable
    disableC = true
  action onFocus(name: string)
    log = `${log}focus:${name};`
  action onBlur(name: string)
    log = `${log}blur:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t disabled=(disableC && t == "c") focus=onFocus(t) blur=onBlur(t)
"#;
    let now = std::rc::Rc::new(std::cell::Cell::new(0.0f64));
    let clock = std::rc::Rc::clone(&now);
    let mut p = boot(SOURCE);
    p.set_live_clock(Some(std::rc::Rc::new(move || clock.get())));
    assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
    now.set(10.0);
    assert!(p.animation_frame(10.).is_none());
    p.run_commands(|| ());
    assert_eq!(p.focus(), None, "log={}", log(&p));
    assert_eq!(log(&p), "focus:b;focus:c;blur:c;");
}

#[test]
fn b5_held_press_removing_tab_recovers_before_later_disable_timer() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c", "d"]
  state seed = 0
  state seen = 0
  state disableC = false
  state log = ""
  task bump mount
    after(5, doBump)
  task onSeed key=seed
    change(doSeed)
  task disable mount
    after(20, doDisable)
  action doBump
    seed = 1
  action doSeed
    seen = seed
  action doDrop
    tabs = tabs.filter(t => t != "b")
  action doDisable
    disableC = true
  action onFocus(name: string)
    log = `${log}focus:${name};`
  action onBlur(name: string)
    log = `${log}blur:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t disabled=(disableC && t == "c") focus=onFocus(t) blur=onBlur(t)
      button "Drop" testId="drop" retainFocus=true press=doDrop
"#;
    for use_clock in [true, false] {
        let mut p = boot(SOURCE);
        assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
        let drop = id(&p, "drop");
        // Dispatch directly via host so the 10 ms Press waits behind the 5 ms change task in clock.held.
        assert!(p.host.dispatch_at(drop, Event::Press, 10.).is_none());
        assert!(p.after_commit().is_none());
        assert!(p.host.dispatch_at(drop, Event::ActEnd, 10.).is_none());
        assert!(p.after_commit().is_none());
        if use_clock {
            assert!(p.clock(20.).1.is_none());
        } else {
            assert!(p.advance(20.).is_none());
        }
        p.run_commands(|| ());
        assert_eq!(p.focus(), None, "use_clock={use_clock} log={}", log(&p));
        assert_eq!(log(&p), "focus:b;focus:c;blur:c;", "use_clock={use_clock}");
    }
}

#[test]
fn r8_a1_second_keydown_before_run_commands_hits_recovered_tab() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state log = ""
  action onKey(name: string, k: string)
    log = `${log}key:${name}:${k};`
    if name == "b" and k == "Delete"
      tabs = tabs.filter(t => t != "b")
      haptic("impact-light")
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t key=onKey(t)
"#;
    let mut p = boot(SOURCE);
    assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
    p.key_down("Delete", 1.);
    p.key_down("Enter", 2.);
    p.run_commands(|| ());
    assert_eq!(p.focus(), Some(id(&p, "c")));
    assert_eq!(log(&p), "key:b:Delete;key:c:Enter;");
}

#[test]
fn r8_a2_native_timer_finishes_removal_and_haptic_before_next_native_timer() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c", "d"]
  state disableC = false
  state log = ""
  task t1 mount
    after(10, doDrop)
  task t2 mount
    after(20, doDisable)
  action doDrop
    tabs = tabs.filter(t => t != "b")
    haptic("impact-light")
  action doDisable
    disableC = true
  action onFocus(name: string)
    log = `${log}focus:${name};`
  action onBlur(name: string)
    log = `${log}blur:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t disabled=(disableC && t == "c") focus=onFocus(t) blur=onBlur(t)
"#;
    let now = std::rc::Rc::new(std::cell::Cell::new(0.0f64));
    let read = std::rc::Rc::clone(&now);
    let mut p = boot(SOURCE);
    p.use_native_timers(true);
    p.set_live_clock(Some(std::rc::Rc::new(move || read.get())));
    assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
    let epoch = p.native_timer_generation();
    let mut timers = p.host.runner().native_timers();
    timers.sort_by(|a, b| a.due_ms.total_cmp(&b.due_ms));
    assert_eq!(timers.len(), 2);
    now.set(20.0);
    assert!(p.fire_native_timer(epoch, &timers[0], 20.0).is_none());
    assert!(p.fire_native_timer(epoch, &timers[1], 20.0).is_none());
    p.run_commands(|| ());
    assert_eq!(p.focus(), None, "log={}", log(&p));
    assert_eq!(log(&p), "focus:b;focus:c;blur:c;");
}

#[test]
fn r8_a3_two_source_refreshes_yield_between_removal_and_disable() {
    struct BoolSources;
    impl DataSource for BoolSources {
        fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, exact_runner::DataError> {
            Ok(Value::Bool(false))
        }
    }
    const SOURCE: &str = r#"component App
  resource dropB = s1() as shape bool
  resource disableC = s2() as shape bool
  state log = ""
  action onFocus(name: string)
    log = `${log}focus:${name};`
  action onBlur(name: string)
    log = `${log}blur:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        button "a" id="a" role="tab" testId="a" focus=onFocus("a") blur=onBlur("a")
        if not dropB
          button "b" id="b" role="tab" testId="b" focus=onFocus("b") blur=onBlur("b")
        button "c" id="c" role="tab" testId="c" disabled=disableC focus=onFocus("c") blur=onBlur("c")
        button "d" id="d" role="tab" testId="d" focus=onFocus("d") blur=onBlur("d")
"#;
    for use_pump in [true, false] {
        let (mut p, error) = Presenter::boot_with(
            &crate::test_plan(SOURCE),
            BoolSources,
            (480., 600.),
            1.,
            PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        p.serve_overlays();
        p.frame();
        let view_of = |p: &Presenter<BoolSources>, name: &str| {
            let k = p.host.kernel();
            k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
        };
        let log_of = |p: &Presenter<BoolSources>| {
            p.host
                .runner()
                .slot("log")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        assert!(p.set_focus(Some(view_of(&p, "b")), 0.).is_none());
        let r1 = exact_runner::agent::handle(
            p.host.runner(),
            r#"{"op":"prefer","faults":{"answerSource":"s1","value":true}}"#,
        );
        let r2 = exact_runner::agent::handle(
            p.host.runner(),
            r#"{"op":"prefer","faults":{"answerSource":"s2","value":true}}"#,
        );
        assert!(!r1.contains("error"), "{r1}");
        assert!(!r2.contains("error"), "{r2}");
        if use_pump {
            assert!(p.pump(1.).is_none());
        } else {
            assert!(p.land_then().1.is_none());
        }
        p.run_commands(|| BoolSources);
        assert_eq!(p.focus(), None, "use_pump={use_pump} log={}", log_of(&p));
        assert_eq!(log_of(&p), "focus:b;focus:c;blur:c;", "use_pump={use_pump}");
    }
}

#[test]
fn r8_a4_earlier_autofocus_mount_does_not_steal_later_removal_recovery() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state showLate = false
  state log = ""
  task mountLate mount
    after(10, doMount)
  task dropB mount
    after(20, doDrop)
  action doMount
    showLate = true
  action doDrop
    tabs = tabs.filter(t => t != "b")
  action onFocus(name: string)
    log = `${log}focus:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t focus=onFocus(t)
      if showLate
        button "Late" id="late" testId="late" autofocus=true focus=onFocus("late") width=100 height=36
"#;
    for mode in ["clock", "advance"] {
        let mut p = boot(SOURCE);
        assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
        if mode == "clock" {
            assert!(p.clock(20.).1.is_none());
        } else {
            assert!(p.advance(20.).is_none());
        }
        p.run_commands(|| ());
        assert_eq!(p.focus(), Some(id(&p, "c")), "mode={mode} log={}", log(&p));
        assert_eq!(log(&p), "focus:b;focus:c;", "mode={mode}");
    }
}

#[test]
fn r8_a5_focus_command_preserves_exact_timer_fire_limit() {
    const ONE_FOCUS: &str = r#"component App
  state ticks = 0
  task tick mount
    every(1, onTick)
  action onTick
    ticks = ticks + 1
    if ticks == 2000
      focus("b")
  view
    column width=480 height=400
      button "B" id="b" testId="b"
"#;
    let mut p = boot(ONE_FOCUS);
    let (_, err) = p.clock(5000.);
    assert!(
        err.as_deref().is_some_and(|e| e.contains("TimerFireLimit")),
        "5000 firings with one focus() must hit TimerFireLimit: {err:?} ticks={:?}",
        p.host.runner().slot("ticks")
    );
    assert_eq!(
        p.host.runner().slot("ticks"),
        Some(&Value::Number(exact_runner::TIMER_FIRE_LIMIT as f64))
    );

    const EVERY_FOCUS: &str = r#"component App
  state ticks = 0
  task tick mount
    every(1, onTick)
  action onTick
    ticks = ticks + 1
    focus("b")
  view
    column width=480 height=400
      button "B" id="b" testId="b"
"#;
    let limit = exact_runner::TIMER_FIRE_LIMIT as f64;
    let mut exact_p = boot(EVERY_FOCUS);
    let (_, err) = exact_p.clock(limit);
    assert!(
        err.is_none(),
        "exactly TIMER_FIRE_LIMIT firings calling focus() must succeed: {err:?}"
    );
    assert_eq!(
        exact_p.host.runner().slot("ticks"),
        Some(&Value::Number(limit))
    );

    let mut over_p = boot(EVERY_FOCUS);
    let (_, err) = over_p.clock(limit + 1.0);
    assert!(
        err.as_deref().is_some_and(|e| e.contains("TimerFireLimit")),
        "TIMER_FIRE_LIMIT + 1 firings calling focus() must hit TimerFireLimit: {err:?}"
    );
    assert_eq!(
        over_p.host.runner().slot("ticks"),
        Some(&Value::Number(limit))
    );
}

#[test]
fn r8_b1_earlier_event_in_defer_scope_focus_command_wins_over_bubbling_removal() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state mode = "focus-other"
  state withHaptic = false
  state log = ""
  action setMode(m: string, h: bool)
    mode = m
    withHaptic = h
  action onTabKey(k: string)
    if k == "Delete"
      if mode == "focus-other"
        focus("other")
      else if mode == "focus-missing"
        focus("missing")
      else if mode == "blur-b"
        blur("b")
  action onGroupKey(k: string)
    if k == "Delete"
      tabs = tabs.filter(t => t != "b")
      if withHaptic
        haptic("impact-light")
  action onFocus(name: string)
    log = `${log}focus:${name};`
  action onBlur(name: string)
    log = `${log}blur:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views" key=onGroupKey
        for t in tabs key=t
          button t id=t role="tab" testId=t key=onTabKey focus=onFocus(t) blur=onBlur(t)
      button "Other" id="other" testId="other" focus=onFocus("other")
      for m in ["focus-other", "focus-missing", "blur-b"] key=m
        button m testId=`m-${m}` retainFocus=true press=setMode(m, false)
        button m testId=`mh-${m}` retainFocus=true press=setMode(m, true)
"#;
    for (mode, prefix) in [
        ("focus-other", "m-"),
        ("focus-other", "mh-"),
        ("focus-missing", "m-"),
        ("focus-missing", "mh-"),
        ("blur-b", "m-"),
        ("blur-b", "mh-"),
    ] {
        let mut p = boot(SOURCE);
        p.tap(id(&p, &format!("{prefix}{mode}"))).unwrap();
        assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
        p.key_down("Delete", 1.);
        p.run_commands(|| ());
        assert!(
            !log(&p).contains("focus:c;"),
            "{prefix}{mode} spuriously focused C: {}",
            log(&p)
        );
        let expected = match mode {
            "focus-other" => Some(id(&p, "other")),
            _ => None,
        };
        assert_eq!(p.focus(), expected, "{prefix}{mode} log={}", log(&p));
    }

    // Pre-move command isolation: `a`'s key handler queues `focus("missing")` without
    // preventDefault, ArrowRight moves focus to `b`, and `b`'s focus handler removes `b`.
    const PRE_MOVE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  action onAKey(k: string)
    if k == "ArrowRight"
      focus("missing")
  action onBFocus
    tabs = tabs.filter(t => t != "b")
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          if t == "a"
            button t id=t role="tab" testId=t key=onAKey
          else if t == "b"
            button t id=t role="tab" testId=t focus=onBFocus
          else
            button t id=t role="tab" testId=t
"#;
    let mut p = boot(PRE_MOVE);
    assert!(p.set_focus(Some(id(&p, "a")), 0.).is_none());
    p.key_down("ArrowRight", 1.);
    p.run_commands(|| ());
    assert_eq!(
        p.focus(),
        Some(id(&p, "c")),
        "command before ArrowRight move must not cancel b's recovery"
    );
}

#[test]
fn r8_b2_earlier_fragment_navigation_blurs_before_later_removal() {
    const SOURCE: &str = r#"routes nav
  home "/"
component App
  state tabs = ["a", "b", "c"]
  state showAnchor = true
  state log = ""
  task jump mount
    after(5, doJump)
  task dropAll mount
    after(10, doDrop)
  action doJump
    nav = go(nav, "/#anchor")
  action doDrop
    showAnchor = false
    tabs = tabs.filter(t => t != "b")
  action follow(url: string)
    nav = go(nav, url)
  action back
    nav = back(nav)
  action onFocus(name: string)
    log = `${log}focus:${name};`
  action onBlur(name: string)
    log = `${log}blur:${name};`
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow width="100%" height="100%"
      for e in stack(nav) key=e.id
        column navigationKey=`${e.id}` width=480 height=600
          row role="tablist" aria-label="Views"
            for t in tabs key=t
              button t id=t role="tab" testId=t focus=onFocus(t) blur=onBlur(t)
          if showAnchor
            column id="anchor" testId="anchor" height=40
              text "Anchor"
"#;
    for mode in ["clock", "advance"] {
        let mut p = boot(SOURCE);
        assert!(p.pump(0.).is_none());
        p.frame();
        assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
        if mode == "clock" {
            assert!(p.clock(10.).1.is_none());
        } else {
            assert!(p.advance(10.).is_none());
        }
        p.run_commands(|| ());
        assert_eq!(p.focus(), None, "mode={mode} log={}", log(&p));
        assert_eq!(log(&p), "focus:b;blur:b;", "mode={mode}");
    }
}

#[test]
fn r8_b3_admitted_wait_idle_timer_finishes_removal_and_haptic_before_next_timer() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c", "d"]
  state disableC = false
  state log = ""
  task t1 mount
    after(10, doDrop, wait=idle)
  task t2 mount
    after(10, doDisable, wait=idle)
  action doDrop
    tabs = tabs.filter(t => t != "b")
    haptic("impact-light")
  action doDisable
    disableC = true
  action onFocus(name: string)
    log = `${log}focus:${name};`
  action onBlur(name: string)
    log = `${log}blur:${name};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t disabled=(disableC && t == "c") focus=onFocus(t) blur=onBlur(t)
"#;
    let now = std::rc::Rc::new(std::cell::Cell::new(0.0f64));
    let clock = std::rc::Rc::clone(&now);
    let mut p = boot(SOURCE);
    p.set_live_clock(Some(std::rc::Rc::new(move || clock.get())));
    assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
    now.set(10.0);
    assert!(p.advance(10.).is_none());
    assert!(p.admit_idle_timer(10.).is_none());
    assert!(p.admit_idle_timer(10.).is_none());
    p.run_commands(|| ());
    assert_eq!(p.focus(), None, "log={}", log(&p));
    assert_eq!(log(&p), "focus:b;focus:c;blur:c;");
}

#[test]
fn r8_b4_nested_resize_after_commit_does_not_reenter_dispatch_focus_yield() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state w1 = 100
  state w2 = 100
  state w3 = 100
  state log = ""
  task dropAndResize mount
    after(10, doDrop)
  action doDrop
    tabs = tabs.filter(t => t != "b")
    w1 = 200
    w2 = 200
  action onPress
    log = `${log}press;`
    w3 = 200
  action onR1(width: number, height: number)
    if width == 200
      log = `${log}r1;`
  action onR2(width: number, height: number)
    if width == 200
      log = `${log}r2;`
  action onR3(width: number, height: number)
    if width == 200
      log = `${log}r3;`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t
      box width=w1 height=20 resize=onR1
      box width=w2 height=20 resize=onR2
      box width=w3 height=20 resize=onR3
      button "Go" id="go" testId="go" press=onPress
"#;
    let mut p = boot(SOURCE);
    assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
    p.dispatch_press(id(&p, "go"), 20., true);
    p.run_commands(|| ());
    assert_eq!(p.focus(), Some(id(&p, "c")));
    assert_eq!(log(&p), "r1;r2;press;r3;");
}

#[test]
fn r8_b5_post_loop_invocation_removal_finishes_before_waiting_key() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state tick = 0
  state log = ""
  tool dropB writes "Drop B." = doDrop
  task nudge mount
    after(10, doNudge)
  action doNudge
    tick = 1
  action doDrop
    tabs = tabs.filter(t => t != "b")
  action onOut
    haptic("impact-light")
  action onKey(name: string, k: string)
    log = `${log}key:${name}:${k};`
  view
    column width=480 height=400
      row role="tablist" aria-label="Views" focusout=onOut
        for t in tabs key=t
          button t id=t role="tab" testId=t key=onKey(t)
"#;
    let mut p = boot(SOURCE);
    assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
    let how = exact_runner::CallHow {
        door: "agent".into(),
        ..Default::default()
    };
    p.host.runner_mut().call_tool("dropB", "{}", how).unwrap();
    p.key_down("Enter", 20.);
    p.run_commands(|| ());
    assert_eq!(p.focus(), Some(id(&p, "c")));
    assert_eq!(log(&p), "key:c:Enter;");
}

#[test]
fn r8_b6_finish_files_drains_held_change_after_overdue_focus_removal() {
    const SOURCE: &str = r#"component App
  state tabs = ["a", "b", "c"]
  state path = ""
  task dropB mount
    every(frame, doDrop)
  action doDrop
    tabs = tabs.filter(t => t != "b")
  action picked(files: Picked[])
    path = files.map(f => f.path).join("")
  view
    column
      row role="tablist" aria-label="Views"
        for t in tabs key=t
          button t id=t role="tab" testId=t
      input type="file" id="attach" change=picked
"#;
    let mut p = boot(SOURCE);
    assert!(p.set_focus(Some(id(&p, "b")), 0.).is_none());
    p.host.runner_mut().present_frames(true);
    assert!(p.host.advance(20.).is_none());
    p.host.runner_mut().present_frames(false);
    let view = p.host.runner().picker("attach").unwrap().view;
    let path = p.host.runner_mut().picked_path("recovery-photo.png");
    let file = crate::picker::resolve(&path).unwrap();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"picked bytes").unwrap();
    let picked = exact_runner::Picked {
        path: path.clone(),
        name: "recovery-photo.png".into(),
        mime: "image/png".into(),
        size: 12.,
        width: None,
        height: None,
        duration: None,
    };
    p.finish_files(view, Ok(super::super::picker::Copies(vec![picked])));
    let got = p.host.runner().slot("path").cloned();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(got, Some(Value::str(&path)));
    assert_eq!(p.focus(), Some(id(&p, "c")));
}
