use super::*;

fn id(p: &Presenter<()>, name: &str) -> ViewId {
    let k = p.host.kernel();
    k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
}

fn boot(source: &str) -> (Presenter<()>, ViewId) {
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (420., 240.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let editor = id(&p, "editor");
    p.set_focus(Some(editor), 0.);
    p.frame();
    (p, editor)
}

fn fixture(attrs: &str) -> (Presenter<()>, ViewId) {
    boot(&format!(
        "component App\n  view\n    column\n      textarea testId=\"editor\" value=\"a🦀z\" width=220 height=64 padding=4 appearance=\"none\" outline=\"none\" font-size=16 line-height=\"24px\" {attrs}\n      input testId=\"other\" value=\"other\"\n"
    ))
}

fn replace_crab(p: &mut Presenter<()>, editor: ViewId) -> Target {
    p.mark_field(
        editor,
        "a🦀z",
        FieldSelection {
            start: 1,
            end: 3,
            direction: SelectionDirection::Forward,
        },
        false,
    );
    let target = p.ime_target().unwrap();
    assert!(p.ime_begin(target));
    target
}

#[test]
fn unconverted_ranges_are_relative_clamped_and_replaced_with_each_preedit() {
    let (mut p, editor) = fixture("");
    replace_crab(&mut p, editor);
    p.ime_preedit("に🦀abc", None);
    p.ime_unconverted(&[(3, 20), (0, 1), (u32::MAX, u32::MAX)]);
    assert_eq!(p.ime_paint().unwrap().unconverted, [(1, 2), (4, 7)]);
    p.ime_unconverted(&[(2, 4), (0, 2), (3, 6)]);
    assert_eq!(p.ime_paint().unwrap().unconverted, [(1, 7)]);
    p.ime_preedit("日本", None);
    assert!(p.ime_paint().unwrap().unconverted.is_empty());
    p.ime_unconverted(&[(0, 2)]);
    p.ime_preedit("", None);
    assert!(p.ime_paint().unwrap().unconverted.is_empty());
    p.ime_end();
    p.ime_unconverted(&[(0, 2)]);
    assert!(p.ime_paint().is_none());
}

#[test]
fn composition_replaces_selection_and_commits_once_with_one_undo() {
    let (mut p, editor) = fixture("");
    replace_crab(&mut p, editor);
    p.ime_preedit("に", Some((3, 3)));
    assert_eq!(p.field_text(editor), "aにz");
    assert_eq!(p.field_selection(editor), FieldSelection::caret(2));
    p.ime_preedit("日本🦀", Some((6, 10)));
    assert_eq!(p.field_text(editor), "a日本🦀z");
    let selection = p.field_selection(editor);
    assert_eq!((selection.start, selection.end), (3, 5));
    p.frame();
    assert!(
        p.ime_cursor_area().is_some(),
        "selected clauses still anchor candidates"
    );
    assert!(p.caret_frame().is_none());
    p.ime_preedit("", None);
    assert_eq!(p.field_text(editor), "a🦀z");
    p.ime_commit("日本語");
    p.ime_end();
    assert_eq!(p.field_text(editor), "a日本語z");
    assert_eq!(p.field_selection(editor), FieldSelection::caret(4));
    p.history_action(editor, false, 1.);
    assert_eq!(p.field_text(editor), "a🦀z");
    assert_eq!(
        (
            p.field_selection(editor).start,
            p.field_selection(editor).end
        ),
        (1, 3)
    );
    assert!(!p
        .field_history
        .available(editor, &p.field_text(editor), false));
    p.history_action(editor, true, 2.);
    assert_eq!(p.field_text(editor), "a日本語z");
}

#[test]
fn cancellation_restores_text_selection_and_prior_undo() {
    let (mut p, editor) = fixture("");
    p.type_text(editor, "typed").unwrap();
    let before = p.field_selection(editor);
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_preedit("unfinished", None);
    p.frame();
    assert!(p.caret_frame().is_none(), "the platform can hide the caret");
    p.ime_preedit("", None);
    p.ime_end();
    assert_eq!(p.field_text(editor), "typed");
    assert_eq!(p.field_selection(editor), before);
    p.history_action(editor, false, 1.);
    assert_eq!(p.field_text(editor), "a🦀z");
}

#[test]
fn input_handlers_hear_composition_but_their_rewrites_wait_until_commit() {
    let (mut p, editor) = boot(
        r#"component App
  state value = ""
  state heard = ""
  action edited(v: string, e: InputEvent)
    value = v.toLowerCase()
    heard = e.inputType
  action before(e: InputEvent)
    preventDefault()
  view
    column
      textarea testId="editor" value=value input=edited beforeinput=before width=200 height=64
      text heard testId="heard"
"#,
    );
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_preedit("AB", Some((2, 2)));
    assert_eq!(p.bound_text(editor), "ab");
    assert_eq!(p.field_text(editor), "AB");
    p.frame();
    assert_eq!(p.brush.composition.as_ref().unwrap().value, "AB");
    let heard = id(&p, "heard");
    assert_eq!(
        p.host.kernel().node(heard).unwrap().props.str(PropId::Text),
        Some("insertCompositionText")
    );
    p.ime_commit("ABC");
    assert_eq!(p.field_text(editor), "abc");
    assert_eq!(
        p.host.kernel().node(heard).unwrap().props.str(PropId::Text),
        Some("insertFromComposition")
    );
    assert!(p.ime.is_none());
}

#[test]
fn ime_requires_an_editable_target_and_commits_with_field_limits() {
    for attrs in ["readonly=true", "disabled=true", "inputmode=\"none\""] {
        let (p, _) = fixture(attrs);
        assert!(p.ime_target().is_none(), "{attrs}");
    }
    let (p, _) =
        boot("component App\n  view\n    input testId=\"editor\" type=\"password\" value=\"\"\n");
    assert!(p.ime_target().is_none(), "a password field");
    let (mut p, editor) = fixture("maxlength=4");
    replace_crab(&mut p, editor);
    p.ime_preedit("にほんご", Some((12, 12)));
    assert_eq!(
        p.field_text(editor),
        "aにほんごz",
        "preedit is not truncated"
    );
    p.ime_commit("日🦀本");
    assert_eq!(
        p.field_text(editor),
        "a日z",
        "UTF-16 limits cannot split a scalar"
    );
    let (mut p, editor) = boot("component App\n  view\n    input testId=\"editor\" value=\"\"\n");
    p.ime_begin(p.ime_target().unwrap());
    p.ime_preedit("A\r\nB\rC", Some((4, 4)));
    assert_eq!(
        (p.field_text(editor).as_str(), p.field_selection(editor)),
        ("ABC", FieldSelection::caret(2)),
        "an input's composing text holds no line break"
    );
    p.ime_commit("A\r\nB\rC");
    assert_eq!(p.field_text(editor), "A B C");
    let (mut p, editor) =
        boot("component App\n  view\n    textarea testId=\"editor\" value=\"\"\n");
    p.ime_begin(p.ime_target().unwrap());
    p.ime_preedit("A\r\nB\rC", Some((4, 4)));
    assert_eq!(
        (p.field_text(editor).as_str(), p.field_selection(editor)),
        ("A\nB\nC", FieldSelection::caret(3)),
        "a textarea's composing text holds one line feed for each line break"
    );
    let (mut p, editor) =
        boot("component App\n  view\n    input testId=\"editor\" type=\"number\" value=\"\"\n");
    p.ime_begin(p.ime_target().unwrap());
    p.ime_commit("１\r\n2 x");
    assert_eq!(
        p.field_text(editor),
        "12",
        "a number takes its editor's choice"
    );
    let first = FieldSelection {
        start: 0,
        end: 1,
        direction: SelectionDirection::Forward,
    };
    p.mark_field(editor, "12", first, false);
    p.ime_begin(p.ime_target().unwrap());
    p.ime_commit("x");
    assert_eq!(
        (p.field_text(editor).as_str(), p.field_selection(editor)),
        ("12", first),
        "a commit a number takes nothing of leaves it as it was"
    );
    p.ime_begin(p.ime_target().unwrap());
    p.ime_preedit("x", None);
    p.set_focus(None, 1.);
    assert_eq!(
        p.field_text(editor),
        "12",
        "a blur a number takes nothing of leaves it as it was"
    );
}

#[test]
fn a_blur_keeps_the_composed_text_and_refuses_late_results_and_stale_targets() {
    let (mut p, editor) = fixture("");
    let target = replace_crab(&mut p, editor);
    p.ime_preedit("に", Some((3, 3)));
    let other = id(&p, "other");
    p.set_focus(Some(other), 1.);
    assert!(
        !p.ime_begin(target),
        "a result Windows sends after the blur is refused"
    );
    assert_eq!(p.field_text(editor), "aにz", "the composed text stands");
    assert_eq!(p.field_text(other), "other");
    assert_eq!(p.focus, Some(other));
    let current = p.ime_target().unwrap();
    assert!(p.ime_begin(current));
    assert!(
        !p.ime_begin(target),
        "a stale stream cannot take over another composition"
    );
    p.ime_end();
    p.ime_forget(other);
    assert!(
        !p.ime_begin(current),
        "a renewed field rejects the old stream"
    );
    let renewed = p.ime_target().unwrap();
    p.replaced();
    assert!(
        !p.ime_begin(renewed),
        "runtime replacement rejects the old stream"
    );
}

#[test]
fn window_deactivation_keeps_the_composed_text_and_undo() {
    let (mut p, editor) = fixture("");
    let target = replace_crab(&mut p, editor);
    p.ime_preedit("に", Some((3, 3)));
    p.set_window_active(false);
    assert!(p.ime_target().is_none());
    assert!(!p.ime_begin(target));
    assert_eq!(p.field_text(editor), "aにz");
    p.set_window_active(true);
    assert_eq!(p.focus, Some(editor));
    assert_eq!(p.field_selection(editor), FieldSelection::caret(2));
    p.history_action(editor, false, 1.);
    assert_eq!(p.field_text(editor), "a🦀z");
}

#[test]
fn preedit_cursor_offsets_are_clamped_at_utf8_boundaries_and_underline_is_removed() {
    let (mut p, editor) = fixture("");
    replace_crab(&mut p, editor);
    p.ime_preedit("日🦀", Some((1, usize::MAX)));
    assert_eq!(
        (
            p.field_selection(editor).start,
            p.field_selection(editor).end
        ),
        (1, 4)
    );
    p.ime_preedit("日🦀", Some((7, 7)));
    p.set_caret_visible(false);
    let composing = p.frame().data().to_vec();
    p.ime_commit("日🦀");
    let committed = p.frame().data().to_vec();
    assert_ne!(
        composing, committed,
        "composition ink must be visible and disappear on commit"
    );
    assert_eq!(p.field_text(editor), "a日🦀z");
}

#[test]
fn a_filtered_edit_preserves_the_caret_and_waits_for_composition() {
    let source = r#"component Stock
  state digits = "40"
  action edit(v: string)
    digits = v.split("").filter(c => "0123456789".includes(c)).join("")
  view
    input value=digits input=edit testId="editor"
"#;
    let (mut p, editor) = boot(source);
    for (a, b, typed, shown, caret) in [
        (2, 2, "a", "40", 2),
        (1, 1, "a", "40", 1),
        (1, 1, "7x", "470", 2),
        (1, 2, "a", "40", 1),
    ] {
        let before = p.field_text(editor);
        p.mark_field(
            editor,
            &before,
            FieldSelection {
                start: a,
                end: b,
                direction: SelectionDirection::Forward,
            },
            false,
        );
        p.paste_field(editor, typed, 0.);
        assert_eq!(p.field_text(editor), shown);
        assert_eq!(p.field_selection(editor).start, caret);
        assert_eq!(p.field_selection(editor).end, caret);
    }
    p.history_action(editor, false, 1.);
    assert_eq!(p.field_text(editor), "40");
    for commit in [false, true] {
        p.mark_field(editor, "40", FieldSelection::caret(1), false);
        assert!(p.ime_begin(p.ime_target().unwrap()));
        p.ime_preedit("a", None);
        assert_eq!(p.field_text(editor), "4a0");
        if commit {
            p.ime_commit("a");
        } else {
            p.ime_preedit("", None);
        }
        p.ime_end();
        assert_eq!(p.field_text(editor), "40");
        assert_eq!(p.field_selection(editor), FieldSelection::caret(1));
    }
}

#[test]
fn compositionstart_and_compositionend_bracket_commit_cancel_held_rewrite_and_lifecycle() {
    let source = r#"component App
  state text = "seed"
  state log = ""
  state mode = ""
  state disabled = false
  state shown = true
  action onStart(v: string)
    log = `${log}[start:${v}]`
    disabled = mode == "lockOnStart"
  action onInput(v: string, e: InputEvent)
    log = `${log}[in:${v}:${e.isComposing}]`
    text = mode == "lowerBlur" ? v.toLowerCase() : v
    disabled = mode == "lockOnInput"
    shown = mode != "removeOnInput"
  action onEnd(v: string)
    log = `${log}[end:${v}]`
    if mode == "lowerBlur"
      focus("other")
    if mode == "selectOnEnd"
      setSelectionRange("editor", 0, 2)
  action onChange(v: string)
    log = `${log}[change:${v}]`
  action onBlur
    log = `${log}[blur]`
  action setMode(m: string)
    log = ""
    mode = m
    disabled = false
    shown = true
  view
    column
      if shown
        input id="editor" testId="editor" value=text disabled=disabled input=onInput change=onChange blur=onBlur compositionstart=onStart compositionend=onEnd
      input id="other" testId="other" value=""
      button "c" testId="clear" press=setMode("")
      button "lb" testId="lb" press=setMode("lowerBlur")
      button "se" testId="se" press=setMode("selectOnEnd")
      button "ls" testId="ls" press=setMode("lockOnStart")
      button "li" testId="li" press=setMode("lockOnInput")
      button "ri" testId="ri" press=setMode("removeOnInput")
      text log testId="log"
"#;
    let (mut p, editor) = boot(source);
    let read_log = |p: &Presenter<()>| {
        let node = id(p, "log");
        p.host
            .kernel()
            .node(node)
            .unwrap()
            .props
            .str(PropId::Text)
            .unwrap_or("")
            .to_owned()
    };
    let press_btn = |p: &mut Presenter<()>, tid: &str| {
        let btn = id(p, tid);
        assert!(p.host.dispatch_at(btn, Event::Press, 0.).is_none());
        assert!(p.after_commit().is_none());
    };
    let caret_end = |p: &mut Presenter<()>, view: ViewId| {
        let len = field::utf16_len(&p.field_text(view));
        p.mark_field(view, &p.field_text(view), FieldSelection::caret(len), false);
    };

    // Commit after preedit updates and trailing empty preedit fires start once and end once after commit input.
    caret_end(&mut p, editor);
    let target = p.ime_target().unwrap();
    assert!(p.ime_begin(target));
    assert!(
        p.ime_begin(target),
        "re-entering same session does not re-fire start"
    );
    p.ime_preedit("n", Some((1, 1)));
    p.ime_preedit("に", Some((3, 3)));
    p.ime_preedit("", None);
    p.ime_commit("日");
    p.ime_end();
    assert_eq!(
        read_log(&p),
        "[start:seed][in:seedn:true][in:seedに:true][in:seed日:false][end:seed日]"
    );

    // Cancel restores text and delivers compositionend once.
    press_btn(&mut p, "clear");
    let target = p.ime_target().unwrap();
    assert!(p.ime_begin(target));
    p.ime_preedit("か", Some((3, 3)));
    p.ime_preedit("", None);
    p.ime_end();
    assert_eq!(
        read_log(&p),
        "[start:seed日][in:seed日か:true][in:seed日:true][end:seed日]"
    );
    assert_eq!(p.field_text(editor), "seed日");

    // Held rewrite (lowercase) is NOT reflected in compositionend's text and lands after it;
    // blurOnEnd commits change ONCE and moves focus without duplicate change.
    press_btn(&mut p, "lb");
    let target = p.ime_target().unwrap();
    assert!(p.ime_begin(target));
    p.ime_preedit("K", Some((1, 1)));
    p.ime_commit("KY");
    p.run_commands(|| ());
    assert_eq!(
        read_log(&p),
        "[start:seed日][in:seed日K:true][in:seed日KY:false][end:seed日KY][change:seed日ky][blur]"
    );
    assert_eq!(p.field_text(editor), "seed日ky");
    assert_eq!(p.focus, Some(id(&p, "other")));

    // setSelectionRange inside compositionend is preserved.
    p.set_focus(Some(editor), 1.);
    press_btn(&mut p, "se");
    caret_end(&mut p, editor);
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_commit("!");
    p.run_commands(|| ());
    assert_eq!(
        (
            p.field_selection(editor).start,
            p.field_selection(editor).end
        ),
        (0, 2)
    );

    // Disabling the field in compositionstart ends the session before change and blur and rejects preedit.
    press_btn(&mut p, "ls");
    assert!(!p.ime_begin(p.ime_target().unwrap()));
    assert_eq!(
        read_log(&p),
        "[start:seed日ky!][end:seed日ky!][change:seed日ky!][blur]"
    );
    assert!(p.ime.is_none());

    // Disabling the field in input ends the session before change and blur; a later ime_end is a no-op.
    press_btn(&mut p, "li");
    p.set_focus(Some(editor), 2.);
    caret_end(&mut p, editor);
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_preedit("z", Some((1, 1)));
    p.ime_end();
    assert_eq!(
        read_log(&p),
        "[start:seed日ky!][in:seed日ky!z:true][end:seed日ky!z][change:seed日ky!z][blur]"
    );

    // Removing the field mid-composition delivers no compositionend.
    press_btn(&mut p, "ri");
    p.set_focus(Some(editor), 3.);
    caret_end(&mut p, editor);
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_preedit("x", Some((1, 1)));
    p.ime_end();
    assert_eq!(read_log(&p), "[start:seed日ky!z][in:seed日ky!zx:true]");
}

#[test]
fn a_field_that_loses_the_focus_while_it_composes_ends_the_composition_before_change_and_blur() {
    let (mut p, editor) = boot(
        r#"component App
  state text = "seed"
  state log = ""
  action start(v: string)
    log = `${log}[start:${v}]`
  action typed(v: string, e: InputEvent)
    log = `${log}[in:${v}:${e.isComposing}]`
    text = v
  action end(v: string)
    log = `${log}[end:${v}]`
  action changed(v: string)
    log = `${log}[change:${v}]`
  action left
    log = `${log}[blur]`
  action away(to: string)
    log = ""
    if to == ""
      blur()
    else
      focus(to)
  view
    column
      input testId="editor" value=text input=typed change=changed blur=left compositionstart=start compositionend=end
      input id="other" value=""
      button "Blur" testId="blur" press=away("")
      button "Other" testId="other" press=away("other")
      text log testId="log"
"#,
    );
    for (button, text) in [("blur", "seedx"), ("other", "seedxx")] {
        p.set_focus(Some(editor), 0.);
        let target = p.ime_target().unwrap();
        assert!(p.ime_begin(target));
        p.ime_preedit("x", Some((1, 1)));
        assert!(p
            .host
            .dispatch_at(id(&p, button), Event::Press, 0.)
            .is_none());
        assert!(p.after_commit().is_none());
        p.run_commands(|| ());
        let log = p.host.kernel().node(id(&p, "log")).unwrap();
        assert_eq!(
            log.props.str(PropId::Text),
            Some(format!("[end:{text}][change:{text}][blur]").as_str()),
            "{button}"
        );
        assert_eq!(
            p.field_text(editor),
            text,
            "{button}: the composed text stands"
        );
        assert!(p.ime.is_none());
        assert!(!p.ime_begin(target), "{button}: a late result is refused");
    }
}

/// An input that logs what it hears; `mode` is what its handlers do
/// besides: `lock` disables it and `readonly` makes it read-only from the
/// commit's `beforeinput`, an input type hides it from that type's
/// `beforeinput`, `settled` hides it from an `input` that does not compose,
/// `focus` focuses the other field and `blur` drops the focus from
/// `compositionstart`, and `pause` (from `compositionstart`) and
/// `pausePreedit` (from a preedit's `beforeinput`) make it read-only until
/// `compositionend`.
const LOGGED: &str = r#"component App
  state text = ""
  state log = ""
  state mode = ""
  state disabled = false
  state readonly = false
  state hidden = false
  action start(v: string)
    log = `${log}[start:${v}]`
    if mode == "focus"
      focus("other")
    if mode == "blur"
      blur()
    readonly = mode == "pause"
    if mode == "select"
      setSelectionRange("editor", 0, 2)
    if mode == "clear"
      setRangeText("editor", "", 0, 2)
  action before(e: InputEvent)
    disabled = mode == "lock" && e.inputType == "insertFromComposition"
    readonly = mode == "readonly" && e.inputType == "insertFromComposition" || mode == "pausePreedit" && e.inputType == "insertCompositionText"
    hidden = mode == e.inputType
  action typed(v: string, e: InputEvent)
    log = `${log}[in:${v}:${e.isComposing}]`
    text = v
    if mode == "settled"
      hidden = not e.isComposing
  action end(v: string)
    log = `${log}[end:${v}]`
    readonly = false
  action changed(v: string)
    log = `${log}[change:${v}]`
  action left
    log = `${log}[blur]`
  action set(m: string)
    log = ""
    mode = m
  view
    column
      input id="editor" testId="editor" maxlength=3 value=text disabled=disabled readonly=readonly visibility=(hidden ? "hidden" : "visible") beforeinput=before input=typed change=changed blur=left compositionstart=start compositionend=end
      input id="other" testId="other" value=""
      button "lock" testId="lock" press=set("lock")
      button "readonly" testId="readonly" press=set("readonly")
      button "hide preedit" testId="insertCompositionText" press=set("insertCompositionText")
      button "hide commit" testId="insertFromComposition" press=set("insertFromComposition")
      button "hide settled" testId="settled" press=set("settled")
      button "focus" testId="focus" press=set("focus")
      button "blur" testId="blur" press=set("blur")
      button "pause" testId="pause" press=set("pause")
      button "pause preedit" testId="pausePreedit" press=set("pausePreedit")
      button "select" testId="select" press=set("select")
      button "clear" testId="clear" press=set("clear")
      text log testId="log"
"#;

fn logged(p: &Presenter<()>) -> String {
    let log = p.host.kernel().node(id(p, "log")).unwrap();
    log.props.str(PropId::Text).unwrap_or("").to_owned()
}

/// Presses LOGGED's button `mode`, which sets that mode and clears the log.
fn set_mode(p: &mut Presenter<()>, mode: &str) {
    assert!(p.host.dispatch_at(id(p, mode), Event::Press, 0.).is_none());
    assert!(p.after_commit().is_none());
}

#[test]
fn a_composition_the_field_hid_in_its_beforeinput_ends_and_takes_none_of_that_edit() {
    let (mut p, editor) = boot(LOGGED);
    p.type_text(editor, "ab").unwrap();
    set_mode(&mut p, "insertCompositionText");
    p.mark_field(editor, "ab", FieldSelection::caret(0), false);
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_preedit("にほん", Some((9, 9)));
    assert_eq!(logged(&p), "[start:ab][end:ab][change:ab][blur]");
    assert_eq!((p.field_text(editor).as_str(), p.focus), ("ab", None));
    assert!(p.ime.is_none());

    // The commit's `beforeinput` hides the field: after Windows' cleared
    // preedit, and past the field's `maxlength`, the blur commits nothing.
    for (cleared, preedit) in [(false, "に"), (true, "に"), (false, "abcd")] {
        let (mut p, editor) = boot(LOGGED);
        set_mode(&mut p, "insertFromComposition");
        assert!(p.ime_begin(p.ime_target().unwrap()));
        p.ime_preedit(preedit, Some((preedit.len(), preedit.len())));
        if cleared {
            p.ime_preedit("", None);
        }
        p.ime_commit("日");
        assert_eq!(
            logged(&p),
            format!("[start:][in:{preedit}:true][end:{preedit}][change:{preedit}][blur]"),
            "{cleared} {preedit}"
        );
        assert_eq!((p.field_text(editor).as_str(), p.focus), (preedit, None));
        assert!(p.ime.is_none());
    }
}

#[test]
fn a_commit_whose_input_hides_the_field_ends_with_all_it_committed() {
    let (mut p, editor) = boot(LOGGED);
    set_mode(&mut p, "settled");
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_preedit("n", Some((1, 1)));
    p.ime_commit("日本");
    assert_eq!(
        logged(&p),
        "[start:][in:n:true][in:日本:false][end:日本][change:日本][blur]"
    );
    assert_eq!((p.field_text(editor).as_str(), p.focus), ("日本", None));
    assert!(p.ime.is_none());
}

#[test]
fn a_commit_its_beforeinput_refuses_after_a_cleared_preedit_ends_with_the_text_the_field_holds() {
    let (mut p, editor) = boot(LOGGED);
    set_mode(&mut p, "readonly");
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_preedit("に", Some((3, 3)));
    p.ime_preedit("", None);
    p.ime_commit("日");
    assert_eq!(logged(&p), "[start:][in:に:true][end:に]");
    assert_eq!(p.field_text(editor), "に");
    assert!(p.ime.is_none());
}

#[test]
fn a_field_that_loses_the_focus_commits_what_it_composed_within_its_limits() {
    let (mut p, editor) = boot(LOGGED);
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_preedit("abcd", Some((4, 4)));
    p.set_focus(Some(id(&p, "other")), 1.);
    assert_eq!(
        logged(&p),
        "[start:][in:abcd:true][in:abc:false][end:abc][change:abc][blur]"
    );
    assert_eq!(p.field_text(editor), "abc");
    p.set_focus(Some(editor), 2.);
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_preedit("x", Some((1, 1)));
    p.ime_preedit("", None);
    p.set_focus(Some(id(&p, "other")), 3.);
    assert_eq!(
        p.field_text(editor),
        "abc",
        "a cleared composition commits nothing"
    );
}

#[test]
fn a_field_beforeinput_disables_during_a_commit_takes_no_more_of_it() {
    let (mut p, editor) = boot(LOGGED);
    assert!(p
        .host
        .dispatch_at(id(&p, "lock"), Event::Press, 0.)
        .is_none());
    assert!(p.after_commit().is_none());
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_preedit("に", Some((3, 3)));
    p.ime_commit("日");
    assert_eq!(logged(&p), "[start:][in:に:true][end:に][change:に][blur]");
    assert_eq!((p.field_text(editor).as_str(), p.focus), ("に", None));
    assert!(p.ime.is_none());
}

#[test]
fn focus_or_blur_in_compositionstart_moves_the_focus_before_the_first_preedit() {
    for (mode, focus) in [("focus", Some("other")), ("blur", None)] {
        let (mut p, editor) = boot(LOGGED);
        assert!(p.host.dispatch_at(id(&p, mode), Event::Press, 0.).is_none());
        assert!(p.after_commit().is_none());
        let target = p.ime_target().unwrap();
        assert!(
            !p.ime_begin(target),
            "{mode}: the session ends as it begins"
        );
        p.ime_preedit("に", Some((3, 3)));
        p.ime_commit("日");
        assert_eq!(logged(&p), "[start:][end:][blur]", "{mode}");
        assert_eq!(p.focus, focus.map(|name| id(&p, name)), "{mode}");
        assert_eq!(p.field_text(editor), "", "{mode}");
    }
}

#[test]
fn a_composition_the_app_ended_takes_nothing_more_from_its_platform_session() {
    // What a new composition logs: `pause` pauses it as it begins too.
    for (mode, next_log) in [
        ("pause", "[start:][end:]"),
        ("pausePreedit", "[start:][in:日:false][end:日]"),
    ] {
        let log = "[start:][end:]";
        let (mut p, editor) = boot(LOGGED);
        set_mode(&mut p, mode);
        let target = p.ime_target().unwrap();
        // The window's session goes on with `target` until its host sees
        // that the presenter's target changed.
        if p.ime_begin(target) {
            p.ime_preedit("に", Some((3, 3)));
        }
        assert_eq!(logged(&p), log, "{mode}");
        assert!(p.ime.is_none(), "{mode}");
        assert_ne!(
            p.ime_target(),
            Some(target),
            "{mode}: the target is retired"
        );
        for _ in 0..2 {
            if p.ime_begin(target) {
                p.ime_preedit("日", Some((3, 3)));
                p.ime_commit("日");
            }
        }
        assert_eq!(logged(&p), log, "{mode}: one composition ends once");
        assert_eq!(p.field_text(editor), "", "{mode}");
        let next = p.ime_target().expect("the field takes a new composition");
        if p.ime_begin(next) {
            p.ime_commit("日");
        }
        assert_eq!(logged(&p), format!("{log}{next_log}"), "{mode}");
    }
}

#[test]
fn a_composition_begins_where_its_start_handler_left_the_field() {
    let (mut p, editor) = boot(LOGGED);
    p.type_text(editor, "ab").unwrap();
    set_mode(&mut p, "select");
    assert_eq!(p.field_selection(editor), FieldSelection::caret(2));
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_preedit("に", Some((3, 3)));
    assert_eq!(p.field_text(editor), "に");
    p.ime_commit("日");
    assert_eq!(logged(&p), "[start:ab][in:に:true][in:日:false][end:日]");
    assert_eq!(p.field_text(editor), "日");
    assert_eq!(p.field_selection(editor), FieldSelection::caret(1));
    // So does one in the text its start handler edited.
    let (mut p, editor) = boot(LOGGED);
    p.type_text(editor, "ab").unwrap();
    set_mode(&mut p, "clear");
    assert!(p.ime_begin(p.ime_target().unwrap()));
    p.ime_commit("日");
    assert_eq!(logged(&p), "[start:ab][in::false][in:日:false][end:日]");
    assert_eq!(p.field_text(editor), "日");
}
