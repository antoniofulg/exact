//! `compositionstart` and `compositionend` on fields the shell hosts
//! (Android's `EditText`, LLP 1115.001 D8).
use super::*;
use crate::presenter::field_action;

fn press(p: &mut Presenter<()>, name: &str) {
    assert!(p.host.dispatch_at(id(p, name), Event::Press, 0.).is_none());
    assert!(p.after_commit().is_none());
}

/// The sequence number and the value the next statement tells `field`.
fn told_value(p: &mut Presenter<()>, field: ViewId) -> (i32, String) {
    let told = told(p).into_iter().find(|t| t.id == field).unwrap();
    (told.seq, told.value)
}

/// A field that logs its events, and buttons that set what its handlers
/// do besides: `lower` rewrites the value in lower case; `lockOnStart`,
/// `roOnStart`, `lockOnInput` and `roOnInput` disable it or make it read
/// only from that handler; `removeOnInput` removes it; `focusOnStart`
/// focuses the other field from `compositionstart`; `preventCommit`
/// prevents a `beforeinput` that does not compose, `roOnBefore` makes
/// the field read-only from `beforeinput`, and `hideOnBefore` and
/// `hideOnCommit` hide it from each `beforeinput` or from one that does not
/// compose.
const APP: &str = r#"component App
  state text = "seed"
  state log = ""
  state mode = ""
  state disabled = false
  state ro = false
  state shown = true
  state hidden = false
  action onStart(v: string)
    log = `${log}[start:${v}]`
    disabled = mode == "lockOnStart"
    ro = mode == "roOnStart"
    if mode == "focusOnStart"
      focus("other")
  action onInput(v: string, e: InputEvent)
    log = `${log}[in:${v}:${e.isComposing}]`
    text = mode == "lower" ? v.toLowerCase() : v
    disabled = mode == "lockOnInput"
    ro = mode == "roOnInput"
    shown = mode != "removeOnInput"
  action onBefore(e: InputEvent)
    if mode == "preventCommit" && not e.isComposing
      preventDefault()
    if mode == "roOnBefore"
      ro = true
    hidden = mode == "hideOnBefore" || (mode == "hideOnCommit" && not e.isComposing)
  action onEnd(v: string)
    log = `${log}[end:${v}]`
  action onChange(v: string)
    log = `${log}[change:${v}]`
  action onBlur
    log = `${log}[blur]`
  action onKey(k: string)
    log = `${log}[key:${k}]`
  action onSubmit
    log = `${log}[submit]`
  action focusOther
    focus("other")
  action setMode(m: string)
    log = ""
    mode = m
    disabled = false
    ro = false
    shown = true
    hidden = false
    if m == "lower"
      text = ""
  view
    column width=320 height=480
      if shown
        input id="ed" testId="ed" value=text disabled=disabled readonly=ro visibility=(hidden ? "hidden" : "visible") beforeinput=onBefore input=onInput change=onChange blur=onBlur key=onKey submit=onSubmit compositionstart=onStart compositionend=onEnd
      input id="other" testId="other" value=""
      button "reset" testId="reset" press=setMode("")
      button "lower" testId="lower" press=setMode("lower")
      button "ls" testId="ls" press=setMode("lockOnStart")
      button "rs" testId="rs" press=setMode("roOnStart")
      button "li" testId="li" press=setMode("lockOnInput")
      button "ri" testId="ri" press=setMode("roOnInput")
      button "rm" testId="rm" press=setMode("removeOnInput")
      button "fs" testId="fs" press=setMode("focusOnStart")
      button "pc" testId="pc" press=setMode("preventCommit")
      button "rb" testId="rb" press=setMode("roOnBefore")
      button "hb" testId="hb" press=setMode("hideOnBefore")
      button "hc" testId="hc" press=setMode("hideOnCommit")
      button "fo" testId="fo" press=focusOther
      text log testId="log"
"#;

#[test]
fn hosted_field_composition_commit_cancel_and_held_rewrite() {
    let (_, _guard) = shell();
    let mut p = boot(APP);
    p.reader_fields(1.0);
    let ed = id(&p, "ed");
    p.reader_field_focused(ed, 0, true, 1.0);

    // Start -> updates -> commit with edit: start sees pre-composition value,
    // the committing edit is not composing, and end follows it.
    p.reader_field_composing(ed, 0, true, "seedn", 2.0);
    p.reader_field_edited(ed, (0, 1), "seedn", (5, 5), true, 2.0);
    p.reader_field_edited(ed, (0, 2), "seedに", (5, 5), true, 3.0);
    p.reader_field_edited(ed, (0, 3), "seed日", (5, 5), false, 4.0);
    p.reader_field_composing(ed, 0, false, "seed日", 4.0);
    assert_eq!(
        log(&p),
        "[start:seed][in:seedn:true][in:seedに:true][in:seed日:false][end:seed日]"
    );

    // Commit without edit (`finishComposingText`): end fires once alone.
    press(&mut p, "reset");
    p.reader_field_composing(ed, 0, true, "seed日x", 5.0);
    p.reader_field_edited(ed, (0, 4), "seed日x", (6, 6), true, 5.0);
    p.reader_field_composing(ed, 0, false, "seed日x", 6.0);
    assert_eq!(log(&p), "[start:seed日][in:seed日x:true][end:seed日x]");

    // Cancel with edit: restoring edit precedes compositionend.
    press(&mut p, "reset");
    p.reader_field_composing(ed, 0, true, "seed日xか", 7.0);
    p.reader_field_edited(ed, (0, 5), "seed日xか", (7, 7), true, 7.0);
    p.reader_field_edited(ed, (0, 6), "seed日x", (6, 6), false, 8.0);
    p.reader_field_composing(ed, 0, false, "seed日x", 8.0);
    assert_eq!(
        log(&p),
        "[start:seed日x][in:seed日xか:true][in:seed日x:false][end:seed日x]"
    );

    // Held rewrite (lowercase): compositionend receives pre-rewrite "AB ",
    // and the statement after compositionend delivers the held "ab ".
    press(&mut p, "lower");
    p.reader_field_composing(ed, 0, true, "A", 9.0);
    p.reader_field_edited(ed, (0, 7), "A", (1, 1), true, 9.0);
    assert_eq!(told_value(&mut p, ed), (7, "A".to_string()));
    p.reader_field_edited(ed, (0, 8), "AB ", (3, 3), false, 10.0);
    p.reader_field_composing(ed, 0, false, "AB ", 10.0);
    assert_eq!(log(&p), "[start:][in:A:true][in:AB :false][end:AB ]");
    assert_eq!(told_value(&mut p, ed), (8, "ab ".to_string()));
    // A commit of the text the app's held rewrite holds is still an edit of
    // the field's own text.
    press(&mut p, "lower");
    p.reader_field_composing(ed, 0, true, "A", 11.0);
    p.reader_field_edited(ed, (0, 9), "A", (1, 1), true, 11.0);
    p.reader_field_edited(ed, (0, 10), "a", (1, 1), false, 12.0);
    p.reader_field_composing(ed, 0, false, "a", 12.0);
    assert_eq!(log(&p), "[start:][in:A:true][in:a:false][end:a]");
}

#[test]
fn hosted_field_composition_focus_moves_action_key_and_lifecycle() {
    let (_, _guard) = shell();
    let mut p = boot(APP);
    p.reader_fields(1.0);
    let (ed, other) = (id(&p, "ed"), id(&p, "other"));
    p.reader_field_focused(ed, 0, true, 1.0);

    // Native focus move while composing: compositionend precedes change and blur,
    // and a late fieldComposing(false) does not double-fire.
    p.reader_field_composing(ed, 0, true, "seedか", 2.0);
    p.reader_field_edited(ed, (0, 1), "seedか", (5, 5), true, 2.0);
    p.reader_field_focused(other, 0, true, 3.0);
    p.reader_field_composing(ed, 0, false, "seedか", 3.5);
    assert_eq!(
        log(&p),
        "[start:seed][in:seedか:true][end:seedか][change:seedか][blur]"
    );

    // A composing edit after the app ended the composition is told back.
    p.reader_field_edited(ed, (0, 2), "seedかか", (6, 6), true, 3.6);
    assert_eq!(told_value(&mut p, ed), (2, "seedか".to_string()));

    // Programmatic focus("other") while composing also fires compositionend before change and blur.
    press(&mut p, "reset");
    p.reader_field_focused(ed, 0, true, 4.0);
    p.reader_field_composing(ed, 0, true, "seedか!", 5.0);
    p.reader_field_edited(ed, (0, 2), "seedか!", (6, 6), true, 5.0);
    press(&mut p, "fo");
    p.run_commands(|| ());
    p.reader_field_composing(ed, 0, false, "seedか!", 6.0);
    assert_eq!(
        log(&p),
        "[start:seedか][in:seedか!:true][end:seedか!][change:seedか!][blur]"
    );

    // Action key while composing (Fields.kt flushes composing=false before fieldAction):
    // compositionend runs before Enter, change, submit, and blur.
    press(&mut p, "reset");
    p.reader_field_focused(ed, 0, true, 7.0);
    p.reader_field_composing(ed, 0, true, "seedか!?", 8.0);
    p.reader_field_edited(ed, (0, 3), "seedか!?", (7, 7), true, 8.0);
    p.reader_field_composing(ed, 0, false, "seedか!?", 9.0);
    p.reader_field_action(ed, 0, field_action::DONE, 9.0);
    assert_eq!(
        log(&p),
        "[start:seedか!][in:seedか!?:true][end:seedか!?][key:Enter][change:seedか!?][submit][blur]"
    );

    // Disabling in compositionstart fires compositionend with pre-composition text before blur;
    // the accompanying edit is dropped and the pre-composition text is told back.
    press(&mut p, "ls");
    p.reader_field_focused(ed, 0, true, 10.0);
    p.reader_field_composing(ed, 0, true, "seedか!?X", 11.0);
    p.reader_field_edited(ed, (0, 4), "seedか!?X", (8, 8), true, 11.0);
    p.reader_field_composing(ed, 0, false, "seedか!?X", 12.0);
    assert_eq!(log(&p), "[start:seedか!?][end:seedか!?][blur]");
    assert_eq!(told_value(&mut p, ed), (4, "seedか!?".to_string()));

    // Setting readonly in compositionstart ends the session once (no blur) and drops the edit.
    press(&mut p, "rs");
    p.reader_field_focused(ed, 0, true, 13.0);
    p.reader_field_composing(ed, 0, true, "seedか!?Y", 14.0);
    p.reader_field_edited(ed, (0, 5), "seedか!?Y", (8, 8), true, 14.0);
    p.reader_field_composing(ed, 0, false, "seedか!?Y", 15.0);
    assert_eq!(log(&p), "[start:seedか!?][end:seedか!?]");
    assert_eq!(told_value(&mut p, ed), (5, "seedか!?".to_string()));

    // `focus()` in compositionstart moves the focus at once: the session ends
    // as it begins, before blur, and the edit that began it is told back.
    press(&mut p, "fs");
    p.reader_field_focused(ed, 0, true, 15.5);
    p.reader_field_composing(ed, 0, true, "seedか!?W", 15.6);
    p.reader_field_edited(ed, (0, 50), "seedか!?W", (8, 8), true, 15.6);
    p.reader_field_composing(ed, 0, false, "seedか!?W", 15.7);
    assert_eq!(log(&p), "[start:seedか!?][end:seedか!?][blur]");
    assert_eq!(
        (p.focus, told_value(&mut p, ed)),
        (Some(other), (50, "seedか!?".into()))
    );

    // Disabling in input ends the session before change and blur; late end is a no-op.
    press(&mut p, "li");
    p.reader_field_focused(ed, 0, true, 16.0);
    p.reader_field_composing(ed, 0, true, "seedか!?Z", 17.0);
    p.reader_field_edited(ed, (0, 6), "seedか!?Z", (8, 8), true, 17.0);
    p.reader_field_composing(ed, 0, false, "seedか!?Z", 18.0);
    assert_eq!(
        log(&p),
        "[start:seedか!?][in:seedか!?Z:true][end:seedか!?Z][change:seedか!?Z][blur]"
    );

    // Setting readonly in input ends the session once; late end is a no-op.
    press(&mut p, "ri");
    p.reader_field_focused(ed, 0, true, 19.0);
    p.reader_field_composing(ed, 0, true, "seedか!?Z1", 20.0);
    p.reader_field_edited(ed, (0, 7), "seedか!?Z1", (9, 9), true, 20.0);
    p.reader_field_composing(ed, 0, false, "seedか!?Z1", 21.0);
    assert_eq!(
        log(&p),
        "[start:seedか!?Z][in:seedか!?Z1:true][end:seedか!?Z1]"
    );

    // Stale generation is ignored.
    press(&mut p, "reset");
    p.hosted_renewed(&[ed]);
    p.reader_field_composing(ed, 0, true, "stale", 22.0);
    assert_eq!(log(&p), "");

    // Removing the field mid-composition delivers no compositionend.
    press(&mut p, "rm");
    let _ = p.reader_fields(1.0);
    p.reader_field_focused(ed, 1, true, 23.0);
    p.reader_field_composing(ed, 1, true, "seedか!?Z1!", 24.0);
    p.reader_field_edited(ed, (1, 1), "seedか!?Z1!", (10, 10), true, 24.0);
    p.reader_field_composing(ed, 1, false, "seedか!?Z1!", 25.0);
    assert_eq!(log(&p), "[start:seedか!?Z1][in:seedか!?Z1!:true]");
}

#[test]
fn a_reader_field_exact2_moved_the_focus_from_begins_no_composition() {
    let (_, _guard) = shell();
    let mut p = boot(APP);
    p.reader_fields(1.0);
    let (ed, other) = (id(&p, "ed"), id(&p, "other"));
    p.reader_field_focused(ed, 0, true, 1.0);
    // The keyboard began composing in the field before exact2 took the
    // focus from it, and the reader tells exact2 after.
    press(&mut p, "reset");
    press(&mut p, "fo");
    p.run_commands(|| ());
    p.reader_field_composing(ed, 0, true, "seedに", 2.0);
    p.reader_field_edited(ed, (0, 1), "seedに", (5, 5), true, 2.0);
    p.reader_field_composing(ed, 0, false, "seedに", 3.0);
    assert_eq!(log(&p), "[blur]");
    assert_eq!(
        (p.focus, told_value(&mut p, ed)),
        (Some(other), (1, "seed".into()))
    );
}

/// What Windows' RichEdit reports of `field` (`windows_field.rs`): its
/// text, and whether a composition began since its last report and one is
/// open now.
fn report(p: &mut Presenter<()>, field: ViewId, value: &str, state: (bool, bool)) {
    let caret = FieldSelection::caret(utf16_len(value));
    let error = p.native_field_report(field, value, caret, state, false, 2.0);
    assert!(error.is_none(), "{error:?}");
}

#[test]
fn a_native_editor_composition_starts_before_its_first_edit_and_ends_after_its_last() {
    let (_, _guard) = shell();
    let mut p = boot(APP);
    let ed = id(&p, "ed");
    p.set_focus(Some(ed), 1.0);
    report(&mut p, ed, "seedに", (true, true));
    report(&mut p, ed, "seed日", (false, false));
    assert_eq!(
        log(&p),
        "[start:seed][in:seedに:true][in:seed日:false][end:seed日]"
    );
    // A whole composition between two reports, one begun with no `began`,
    // and one that ended as another began.
    press(&mut p, "reset");
    p.set_focus(Some(ed), 3.0);
    report(&mut p, ed, "seed日x", (true, false));
    report(&mut p, ed, "seed日xか", (false, true));
    report(&mut p, ed, "seed日xかy", (true, true));
    assert_eq!(
        log(&p),
        "[start:seed日][in:seed日x:false][end:seed日x][start:seed日x][in:seed日xか:true][end:seed日xか][start:seed日xか][in:seed日xかy:true]"
    );
    // A start whose handler takes the editing refuses the composing edit.
    report(&mut p, ed, "seed日xかy", (false, false));
    press(&mut p, "ls");
    report(&mut p, ed, "seed日xかyz", (true, true));
    assert_eq!(
        log(&p),
        "[start:seed日xかy][end:seed日xかy][change:seed日xかy][blur]"
    );
    assert_eq!(p.field_text(ed), "seed日xかy");
    // A commit of the text the app's held rewrite holds is still an edit of
    // the field's own text.
    press(&mut p, "lower");
    p.set_focus(Some(ed), 5.0);
    report(&mut p, ed, "A", (true, true));
    report(&mut p, ed, "a", (false, false));
    assert_eq!(log(&p), "[start:][in:A:true][in:a:false][end:a]");
}

#[test]
fn a_composition_ends_with_the_text_the_app_heard_not_an_edit_it_refused() {
    let (_, _guard) = shell();
    let mut p = boot(APP);
    p.reader_fields(1.0);
    let ed = id(&p, "ed");
    p.reader_field_focused(ed, 0, true, 1.0);
    press(&mut p, "pc");
    p.reader_field_composing(ed, 0, true, "seedに", 2.0);
    p.reader_field_edited(ed, (0, 1), "seedに", (5, 5), true, 2.0);
    p.reader_field_edited(ed, (0, 2), "seed日", (5, 5), false, 3.0);
    p.reader_field_composing(ed, 0, false, "seed日", 3.0);
    assert_eq!(log(&p), "[start:seed][in:seedに:true][end:seedに]");
    assert_eq!(told_value(&mut p, ed), (2, "seedに".into()));
    // The first edit, which its `beforeinput` refuses, ends the composition.
    press(&mut p, "rb");
    p.reader_field_composing(ed, 0, true, "seedにか", 4.0);
    p.reader_field_edited(ed, (0, 3), "seedにか", (6, 6), true, 4.0);
    p.reader_field_composing(ed, 0, false, "seedにか", 5.0);
    assert_eq!(log(&p), "[start:seedに][end:seedに]");
    assert_eq!(told_value(&mut p, ed), (3, "seedに".into()));
}

#[test]
fn a_composition_its_beforeinput_ends_takes_none_of_that_edit() {
    let (_, _guard) = shell();
    let mut p = boot(APP);
    p.reader_fields(1.0);
    let ed = id(&p, "ed");
    p.reader_field_focused(ed, 0, true, 1.0);
    press(&mut p, "hb");
    p.reader_field_composing(ed, 0, true, "seedA", 2.0);
    p.reader_field_edited(ed, (0, 1), "seedA", (5, 5), true, 2.0);
    p.reader_field_composing(ed, 0, false, "seedA", 3.0);
    assert_eq!(log(&p), "[start:seed][end:seed][blur]");
    assert_eq!((p.focus, p.field_text(ed).as_str()), (None, "seed"));
    // The commit's `beforeinput` hides the field.
    press(&mut p, "hc");
    p.reader_field_focused(ed, 0, true, 4.0);
    p.reader_field_composing(ed, 0, true, "seedに", 4.0);
    p.reader_field_edited(ed, (0, 2), "seedに", (5, 5), true, 4.0);
    p.reader_field_edited(ed, (0, 3), "seed日", (5, 5), false, 5.0);
    p.reader_field_composing(ed, 0, false, "seed日", 5.0);
    assert_eq!(
        log(&p),
        "[start:seed][in:seedに:true][end:seedに][change:seedに][blur]"
    );
    assert_eq!(told_value(&mut p, ed), (3, "seedに".into()));
}

#[test]
fn a_composition_the_app_ended_takes_none_of_its_commit() {
    let (_, _guard) = shell();
    let mut p = boot(APP);
    p.reader_fields(1.0);
    let (ed, other) = (id(&p, "ed"), id(&p, "other"));
    p.reader_field_focused(ed, 0, true, 1.0);
    // `compositionstart` takes the focus; the keyboard commits before the
    // reader's field hears it.
    press(&mut p, "fs");
    p.reader_field_composing(ed, 0, true, "seedに", 2.0);
    p.reader_field_edited(ed, (0, 1), "seedに", (5, 5), true, 2.0);
    p.reader_field_edited(ed, (0, 2), "seed日", (5, 5), false, 3.0);
    p.reader_field_composing(ed, 0, false, "seed日", 3.0);
    assert_eq!(log(&p), "[start:seed][end:seed][blur]");
    assert_eq!(
        (p.focus, told_value(&mut p, ed)),
        (Some(other), (2, "seed".into()))
    );
    // Once the reader's composition ended, its edits are heard again.
    press(&mut p, "reset");
    p.reader_field_focused(ed, 0, true, 4.0);
    p.reader_field_edited(ed, (0, 3), "seedx", (5, 5), false, 4.0);
    assert_eq!(log(&p), "[in:seedx:false]");
}

#[test]
fn a_native_editor_composition_the_app_ends_or_refuses_takes_none_of_its_edits() {
    let (_, _guard) = shell();
    let mut p = boot(APP);
    let (ed, other) = (id(&p, "ed"), id(&p, "other"));
    // A whole composition in one report, whose start's handler disables the field.
    press(&mut p, "ls");
    p.set_focus(Some(ed), 1.0);
    report(&mut p, ed, "seed日", (true, false));
    assert_eq!(log(&p), "[start:seed][end:seed][blur]");
    assert_eq!(p.field_text(ed), "seed");
    // An `input` that makes the field read-only ends the composition, and
    // its commit is refused.
    press(&mut p, "ri");
    p.set_focus(Some(ed), 2.0);
    report(&mut p, ed, "seedに", (true, true));
    report(&mut p, ed, "seed日", (false, false));
    assert_eq!(log(&p), "[start:seed][in:seedに:true][end:seedに]");
    assert_eq!(p.field_text(ed), "seedに");
    press(&mut p, "reset");
    report(&mut p, ed, "seedにx", (false, false));
    assert_eq!(log(&p), "[in:seedにx:false]");
    // An editor that lost the focus begins no composition.
    p.set_focus(Some(other), 3.0);
    press(&mut p, "reset");
    report(&mut p, ed, "seedにxか", (false, true));
    report(&mut p, ed, "seedにx", (false, false));
    assert_eq!(log(&p), "");
    p.set_focus(Some(ed), 4.0);
    report(&mut p, ed, "seedにxy", (false, false));
    assert_eq!(log(&p), "[in:seedにxy:false]");
}

#[test]
fn a_native_editor_retired_as_it_composes_ends_its_composition_unheard_where_its_field_is_gone() {
    let (_, _guard) = shell();
    let mut p = boot(APP);
    let ed = id(&p, "ed");
    // Windows retires the editor of a field it no longer draws in one.
    p.set_focus(Some(ed), 1.0);
    report(&mut p, ed, "seedに", (true, true));
    assert!(p.hosted_editor_gone(ed, true, 2.0).is_none());
    assert_eq!(log(&p), "[start:seed][in:seedに:true][end:seedに]");
    assert!(!p.hosted_composing());
    // A composition the app refused, whose field it disabled, takes none of
    // its editor's edits until that editor is retired.
    press(&mut p, "ls");
    p.set_focus(Some(ed), 3.0);
    report(&mut p, ed, "seedに日", (true, true));
    assert_eq!(log(&p), "[start:seedに][end:seedに][change:seedに][blur]");
    assert!(p.hosted_editor_gone(ed, true, 4.0).is_none());
    press(&mut p, "reset");
    p.set_focus(Some(ed), 5.0);
    report(&mut p, ed, "seedにx", (false, false));
    assert_eq!(log(&p), "[in:seedにx:false]");
    // A removed field hears nothing of it, as it hears no blur.
    report(&mut p, ed, "seedにxか", (true, true));
    assert!(p.hosted_composing());
    assert!(p.hosted_editor_gone(ed, false, 6.0).is_none());
    assert_eq!(
        log(&p),
        "[in:seedにx:false][start:seedにx][in:seedにxか:true]"
    );
    assert!(!p.hosted_composing());
}

#[test]
fn a_renewed_native_editor_field_holds_none_of_the_last_items_composition() {
    let (_, _guard) = shell();
    let mut p = boot(APP);
    let ed = id(&p, "ed");
    p.set_focus(Some(ed), 1.0);
    report(&mut p, ed, "seedに", (true, true));
    p.hosted_renewed(&[ed]);
    assert!(!p.hosted_composing());
    // A refused composition is the last item's too.
    press(&mut p, "ls");
    p.set_focus(Some(ed), 2.0);
    report(&mut p, ed, "seedか", (true, true));
    p.hosted_renewed(&[ed]);
    press(&mut p, "reset");
    p.set_focus(Some(ed), 3.0);
    report(&mut p, ed, "seedx", (false, false));
    assert_eq!(log(&p), "[in:seedx:false]");
}
