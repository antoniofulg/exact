//! What the shell shows beside the hint stack: a manual select set aside
//! while another surface takes the shell's one window, and the live page
//! beside it; a select shown as a hint, under a modal dialog or with a
//! tooltip from one of its rows; and a tooltip inside a closed popover or an
//! inert subtree of an open shell menu (LLP 1021 D2).
use super::hint_tests::{act, boot, boot_windowed, id, tap};
use super::*;
use exact_runner::Value;

fn booted(host: &str, source: &str) -> Presenter<()> {
    if host == "overlays" {
        boot(source)
    } else {
        boot_windowed(source)
    }
}

fn toggles(p: &Presenter<()>) -> Option<&Value> {
    p.host.runner().slot("toggles")
}

const CONFIRM_APP: &str = r#"component App
  state picked = "a"
  state word = "manual"
  state toggles = ""
  action choose(v: string)
    picked = v
  action toggled(e: ToggleEvent)
    toggles = `${toggles}${e.newState} `
  action showManual
    showPopover("msel")
  action hideManual
    hidePopover("msel")
  action ask
    showModal("confirm")
  action keep
    picked = picked
  action toAuto
    word = "auto"
  action toManual
    word = "manual"
  view
    box position="relative" width="100%" height="100%"
      select id="msel" testId="msel" popover=word toggle=toggled value=picked change=choose position="absolute" left=10 top=60 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
      dialog id="confirm" testId="confirm" role="alertdialog" aria-label="Discard?"
        text "The draft is lost."
        button press=keep commandfor="confirm" command="close" testId="discard"
          text "Discard"
        button commandfor="confirm" command="close" testId="cancel"
          text "Cancel"
"#;

/// A confirmation the shell shows takes its one surface from an open
/// manual select, which HTML leaves open: the select comes back when the
/// confirmation closes, and `hidePopover` closes it while it waits.
#[test]
fn a_manual_select_comes_back_when_a_confirmation_closes() {
    for host in ["overlays", "windowed"] {
        for word in ["manual", "bogus"] {
            let source = CONFIRM_APP.replace(
                r#"state word = "manual""#,
                &format!(r#"state word = "{word}""#),
            );
            let mut p = booted(host, &source);
            let (msel, confirm) = (id(&p, "msel"), id(&p, "confirm"));
            act(&mut p, "showManual");
            let first = p.surface().map(|s| (s.node, s.serial));
            assert_eq!(first.map(|s| s.0), Some(msel), "{host} {word}");
            act(&mut p, "ask");
            assert_eq!(p.surface().map(|s| s.node), Some(confirm), "{host} {word}");
            tap(&mut p, "cancel");
            let shown = p.surface().expect("the select is back");
            assert_eq!(shown.node, msel, "{host} {word}");
            assert_ne!(
                Some(shown.serial),
                first.map(|s| s.1),
                "{host} {word}: a new window"
            );
            assert_eq!(shown.plan.rows().count(), 2, "{host} {word}");
            assert_eq!(toggles(&p), Some(&Value::str("open ")), "{host} {word}");

            act(&mut p, "ask");
            act(&mut p, "hideManual");
            assert_eq!(
                toggles(&p),
                Some(&Value::str("open closed ")),
                "{host} {word}"
            );
            tap(&mut p, "cancel");
            assert!(p.surface().is_none(), "{host} {word}");
        }
    }
}

const HINT_SELECT_APP: &str = r#"component App
  state picked = "a"
  action choose(v: string)
    picked = v
  action showSelect
    showPopover("hsel")
  action showCard
    showPopover("card")
  action showTip
    showPopover("tip")
  action showMenu
    showPopover("menu")
  action noop
    picked = picked
  view
    box position="relative" width="100%" height="100%"
      select id="hsel" testId="hsel" popover="hint" value=picked change=choose position="absolute" left=10 top=60 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
      column id="card" testId="card" popover="auto" role="dialog" position="fixed" left=300 top=60 width=180 height=60
        text "Card"
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=300 top=200 width=160 height=40
        text "Tip"
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Item" press=noop popovertarget="menu" popovertargetaction="hide"
"#;

/// A select shown as a hint is the shell's select list, in the hint stack:
/// it leaves an open `auto` popover open, and another hint or an `auto`
/// popover closes it.
#[test]
fn a_select_shown_as_a_hint_opens_its_list_in_the_hint_stack() {
    for host in ["overlays", "windowed"] {
        let mut p = booted(host, HINT_SELECT_APP);
        let (hsel, card, tip) = (id(&p, "hsel"), id(&p, "card"), id(&p, "tip"));
        if host == "overlays" {
            act(&mut p, "showCard");
            assert_eq!(p.alert_roots(), vec![card], "{host}");
        }
        act(&mut p, "showSelect");
        assert_eq!(p.select_surface(), Some(hsel), "{host}");
        if host == "overlays" {
            assert_eq!(p.alert_roots(), vec![card], "{host}");
        }
        act(&mut p, "showTip");
        assert!(p.surface().is_none(), "{host}");
        assert!(p.alert_roots().contains(&tip), "{host}");

        act(&mut p, "showSelect");
        assert_eq!(p.select_surface(), Some(hsel), "{host}");
        assert!(
            !p.alert_roots().contains(&tip),
            "{host}: the select closed the tip"
        );
        act(&mut p, "showMenu");
        assert_eq!(p.surface().map(|s| s.node), Some(id(&p, "menu")), "{host}");
    }
}

const NESTED_TIP_APP: &str = r#"component App
  state hits = 0
  action noop
    hits = hits + 1
  action showSubTip
    showPopover("sub-tip", source="row-one")
  action showInertTip
    showPopover("inert-tip", source="row-one")
  action showRowTip
    showPopover("row-tip", source="row-one")
  view
    box position="relative" width="100%" height="100%"
      button "Open" testId="open" popovertarget="menu" position="absolute" left=10 top=10 width=100 height=30
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Row one" id="row-one" press=noop popovertarget="menu" popovertargetaction="hide"
        button "Row two" press=noop popovertarget="menu" popovertargetaction="hide"
        column id="sub" popover="manual"
          view id="sub-tip" testId="sub-tip" popover="hint" role="tooltip" width=120 height=30
            text "Sub help"
        view inert=true
          view id="inert-tip" testId="inert-tip" popover="hint" role="tooltip" width=120 height=30
            text "Inert help"
        view id="row-tip" testId="row-tip" popover="hint" role="tooltip" width=120 height=30
          text "Row help"
"#;

/// A tooltip written inside an open shell menu shows only where the page
/// would show it, the menu aside: not inside a closed popover or an inert
/// subtree of the menu.
#[test]
fn a_tooltip_under_a_closed_popover_or_inert_node_of_a_shell_menu_stays_closed() {
    for host in ["overlays", "windowed"] {
        let mut p = booted(host, NESTED_TIP_APP);
        let menu = id(&p, "menu");
        tap(&mut p, "open");
        assert_eq!(p.surface().map(|s| s.node), Some(menu), "{host}");
        act(&mut p, "showSubTip");
        act(&mut p, "showInertTip");
        assert!(p.alert_roots().is_empty(), "{host}");
        assert!(p.rect_of(id(&p, "sub-tip")).is_none(), "{host}");
        act(&mut p, "showRowTip");
        assert_eq!(p.alert_roots(), vec![id(&p, "row-tip")], "{host}");
        assert_eq!(p.surface().map(|s| s.node), Some(menu), "{host}");
    }
}

const ROW_TIP_APP: &str = r##"component App
  state picked = "a"
  action choose(v: string)
    picked = v
  action showSelect
    showPopover("hsel")
  action showRowTip
    showPopover("tip", source="row-a")
  action ask
    showModal("confirm")
  view
    box position="relative" width="100%" height="100%"
      select id="hsel" testId="hsel" popover="hint" value=picked change=choose position="absolute" left=10 top=60 width=140 height=32
        option "Alpha" id="row-a" value="a"
        option "Beta" testId="beta" value="b"
      view id="tip" testId="tip" popover="hint" role="tooltip" width=160 height=40
        text "Tip"
      dialog id="confirm" testId="confirm" background-color="#ffffff" width=200 height=100 padding=8
        text "Sure?"
        button "Close" commandfor="confirm" command="close"
"##;

/// A tooltip shown from a row of a select shown as a hint stacks above the
/// select in the hint stack: it leaves the select open, and Escape closes
/// the tooltip before the select.
#[test]
fn a_tooltip_from_a_hint_selects_row_leaves_the_select_open() {
    for host in ["overlays", "windowed"] {
        let mut p = booted(host, ROW_TIP_APP);
        let (hsel, tip) = (id(&p, "hsel"), id(&p, "tip"));
        act(&mut p, "showSelect");
        act(&mut p, "showRowTip");
        assert_eq!(p.select_surface(), Some(hsel), "{host}");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
        p.key_down("Escape", 10.);
        p.frame();
        assert!(p.alert_roots().is_empty(), "{host}");
        assert_eq!(p.select_surface(), Some(hsel), "{host}");
        p.key_down("Escape", 20.);
        p.frame();
        assert!(p.surface().is_none(), "{host}");
    }
}

/// A select shown as a hint under a modal dialog that does not hold it is
/// no list of the shell's: none of its options can be chosen.
#[test]
fn a_hint_select_under_a_modal_dialog_takes_no_choice() {
    for host in ["overlays", "windowed"] {
        let mut p = booted(host, ROW_TIP_APP);
        act(&mut p, "ask");
        assert_eq!(p.alert_roots(), vec![id(&p, "confirm")], "{host}");
        act(&mut p, "showSelect");
        assert!(p.select_surface().is_none(), "{host}");
        assert!(!p.choose_surface_option(id(&p, "beta")), "{host}");
        // A tap on an option light-dismisses the select at most.
        let _ = p.tap(id(&p, "beta"));
        p.run_commands(|| ());
        assert_eq!(
            p.host.runner().slot("picked"),
            Some(&Value::str("a")),
            "{host}"
        );
    }
}

const BESIDE_APP: &str = r#"component App
  state picked = "a"
  state other = "x"
  state level = 10
  state toggles = ""
  state helps = 0
  action choose(v: string)
    picked = v
  action chooseOther(v: string)
    other = v
  action slide(v: number)
    level = v
  action help
    helps = helps + 1
  action toggled(e: ToggleEvent)
    toggles = `${toggles}${e.newState} `
  action showManual
    showPopover("msel")
  view
    box position="relative" width="100%" height="100%"
      select id="msel" testId="msel" popover="manual" toggle=toggled value=picked change=choose position="absolute" left=10 top=10 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
        option "Gamma" value="c"
      select testId="other" value=other change=chooseOther position="absolute" left=300 top=10 width=140 height=32
        option "Ex" value="x"
        option "Why" testId="why" value="y"
      input type="range" min=0 max=100 value=level input=slide testId="level" position="absolute" left=300 top=200 width=200
      button "Edit" aria-actions="help" position="absolute" left=300 top=300 width=100 height=30
      button "Help" id="help" testId="help" press=help position="absolute" left=420 top=300 width=100 height=30
      button "Wide" testId="wide" press=help position="absolute" left=10 top=100 width=530 height=24
"#;

/// A manual select stays open while the page beside it commits a value:
/// another select's list takes the shell's window and gives it back once
/// an option is chosen, and a letter typed at a closed select or a range
/// dragged beside it closes nothing.
#[test]
fn a_manual_select_stays_open_while_the_page_beside_it_commits() {
    for host in ["overlays", "windowed"] {
        let mut p = booted(host, BESIDE_APP);
        let msel = id(&p, "msel");
        act(&mut p, "showManual");
        tap(&mut p, "other");
        assert_eq!(p.select_list_surface(), Some(id(&p, "other")), "{host}");
        tap(&mut p, "why");
        assert_eq!(
            p.host.runner().slot("other"),
            Some(&Value::str("y")),
            "{host}"
        );
        assert_eq!(p.surface().map(|s| s.node), Some(msel), "{host}");

        assert!(p.set_focus(Some(id(&p, "other")), 30.).is_none());
        p.key_down("e", 40.);
        p.run_commands(|| ());
        p.frame();
        assert_eq!(
            p.host.runner().slot("other"),
            Some(&Value::str("x")),
            "{host}"
        );
        assert_eq!(p.surface().map(|s| s.node), Some(msel), "{host}");
        assert_eq!(toggles(&p), Some(&Value::str("open ")), "{host}");
    }
    let mut p = boot(BESIDE_APP);
    act(&mut p, "showManual");
    let (x, y, w, h) = p.rect_of(id(&p, "level")).unwrap();
    p.pointer_down(x + w * 0.1, y + h / 2., 50.).unwrap();
    p.pointer_move(x + w * 0.8, y + h / 2., 60.).unwrap();
    p.pointer_up(x + w * 0.8, y + h / 2., 70.).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert_ne!(p.host.runner().slot("level"), Some(&Value::Number(10.)));
    assert_eq!(p.surface().map(|s| s.node), Some(id(&p, "msel")));
    assert_eq!(toggles(&p), Some(&Value::str("open ")));
}

/// A control beside a desktop's manual select keeps the custom actions the
/// accessibility tree it is in offers.
#[test]
fn a_control_beside_a_manual_select_keeps_its_custom_actions() {
    let mut p = boot(BESIDE_APP);
    let help = id(&p, "help");
    p.reader_access(1., true);
    let actions = |p: &mut Presenter<()>| {
        let (nodes, ..) = p.access_tree();
        let edit = nodes.iter().find(|n| n.name == "Edit").expect("Edit");
        (edit.id, edit.actions.clone())
    };
    assert_eq!(actions(&mut p).1, vec![(help, "Help".to_string())]);
    act(&mut p, "showManual");
    let (edit, offered) = actions(&mut p);
    assert_eq!(offered, vec![(help, "Help".to_string())]);
    assert!(p.access_custom_action(edit, help, 10.));
    p.run_commands(|| ());
    assert_eq!(p.host.runner().slot("helps"), Some(&Value::Number(1.)));
}

/// The agent's tap at a point of a node's box reaches what a pointer
/// there would: the part a desktop's manual select covers is refused, the
/// part beside it is tapped.
#[test]
fn an_agent_tap_at_a_point_a_manual_select_covers_is_refused() {
    let mut p = boot(BESIDE_APP);
    act(&mut p, "showManual");
    let wide = id(&p, "wide");
    let (sx, sy, sw, sh) = p.brush.top_surface.as_ref().expect("select list").rect;
    let (wx, wy, ww, wh) = p.rect_of(wide).unwrap();
    assert!(wx + 20. > sx && wx + 20. < sx + sw && wy + wh / 2. > sy && wy + wh / 2. < sy + sh);
    assert!(wx + ww / 2. > sx + sw, "its middle is beside the list");
    assert!(p.tap_at(wide, Some((20., wh / 2.))).is_err());
    p.run_commands(|| ());
    assert_eq!(p.host.runner().slot("helps"), Some(&Value::Number(0.)));
    p.tap_at(wide, Some((ww - 20., wh / 2.))).unwrap();
    p.run_commands(|| ());
    assert_eq!(p.host.runner().slot("helps"), Some(&Value::Number(1.)));
}

/// A manual select waiting aside that leaves the `manual` state is hidden
/// there and then, with its `toggle`: coming back to `manual` before the
/// confirmation closes does not bring it back.
#[test]
fn a_waiting_manual_select_that_leaves_the_manual_state_stays_closed() {
    for host in ["overlays", "windowed"] {
        let mut p = booted(host, CONFIRM_APP);
        act(&mut p, "showManual");
        act(&mut p, "ask");
        act(&mut p, "toAuto");
        assert_eq!(toggles(&p), Some(&Value::str("open closed ")), "{host}");
        act(&mut p, "toManual");
        tap(&mut p, "cancel");
        assert!(p.surface().is_none(), "{host}");
        assert_eq!(toggles(&p), Some(&Value::str("open closed ")), "{host}");
    }
}
