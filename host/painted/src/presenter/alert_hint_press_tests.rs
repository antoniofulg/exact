//! What a press, the agent's tap and a commit leave open in HTML's two
//! popover stacks beside the shell's surface: a select's owners through a
//! press on its row, a tooltip holding a select, a commit at another
//! control, the hiding of a hint select's owner, and a box opened above a
//! surface, a manual select back from aside included. And a tooltip a
//! popover hidden after it holds is not drawn (LLP 1021 D2).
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

fn picked(p: &Presenter<()>) -> Option<&Value> {
    p.host.runner().slot("picked")
}

/// A press on the middle of the open surface's row whose node is `node`:
/// the desktop's pointer, or a finger in the shell's window.
fn press_row(p: &mut Presenter<()>, host: &str, node: ViewId) {
    let shown = p.surface().expect("a surface");
    let row = shown
        .targets
        .iter()
        .find(|t| t.node == node)
        .expect("its row");
    let (x, y, w, h) = row.rect;
    let (x, y, serial) = (x + w / 2., y + h / 2., shown.serial);
    if host == "overlays" {
        let (vx, vy) = p.surface_client((x, y)).unwrap();
        p.pointer_down(vx, vy, 500.).unwrap();
        p.pointer_up(vx, vy, 550.).unwrap();
    } else {
        p.surface_tool(serial, 0, (x, y), 1, 500.);
        p.surface_tool(serial, 1, (x, y), 1, 550.);
    }
    p.run_commands(|| ());
    p.frame();
}

const HINT_FROM_HINT_APP: &str = r#"component App
  state picked = "a"
  action choose(v: string)
    picked = v
  action showHelp
    showPopover("help")
  view
    box position="relative" width="100%" height="100%"
      view id="help" testId="help" popover="hint" role="tooltip" position="fixed" left=300 top=40 width=160 height=60
        button "Pick" testId="pick" popovertarget="hsel"
      select id="hsel" testId="hsel" popover="hint" value=picked change=choose position="absolute" left=10 top=10 width=140 height=32
        option "Alpha" value="a"
        option "Beta" testId="beta" value="b"
"#;

/// A press on a row of a select shown as a hint from a button in another
/// hint keeps that hint, the select's ancestor, open: the row is chosen.
#[test]
fn a_hint_select_opened_from_another_hint_takes_its_choice() {
    for host in ["overlays", "windowed"] {
        for by_tap in [false, true] {
            let mut p = booted(host, HINT_FROM_HINT_APP);
            let (help, hsel, beta) = (id(&p, "help"), id(&p, "hsel"), id(&p, "beta"));
            act(&mut p, "showHelp");
            tap(&mut p, "pick");
            assert_eq!(p.select_surface(), Some(hsel), "{host}");
            if by_tap {
                tap(&mut p, "beta");
            } else {
                press_row(&mut p, host, beta);
            }
            assert_eq!(picked(&p), Some(&Value::str("b")), "{host} tap {by_tap}");
            assert_eq!(p.alert_roots(), vec![help], "{host} tap {by_tap}");
        }
    }
}

const MANUAL_IN_CARD_APP: &str = r#"component App
  state picked = "a"
  action choose(v: string)
    picked = v
  action showCard
    showPopover("card")
  action showManual
    showPopover("msel")
  view
    box position="relative" width="100%" height="100%"
      column id="card" testId="card" popover="auto" role="dialog" position="fixed" left=10 top=10 width=300 height=300
        select id="msel" testId="msel" popover="manual" value=picked change=choose width=140 height=32
          option "Alpha" value="a"
          option "Beta" testId="beta" value="b"
"#;

/// A press on a row of a manual select written in an `auto` popover keeps
/// that popover open, the newest one holding the select: the row is chosen.
#[test]
fn a_manual_select_in_an_auto_popover_takes_its_choice() {
    for by_tap in [false, true] {
        let mut p = boot(MANUAL_IN_CARD_APP);
        let (card, msel, beta) = (id(&p, "card"), id(&p, "msel"), id(&p, "beta"));
        act(&mut p, "showCard");
        act(&mut p, "showManual");
        assert_eq!(p.select_surface(), Some(msel));
        if by_tap {
            tap(&mut p, "beta");
        } else {
            press_row(&mut p, "overlays", beta);
        }
        assert_eq!(picked(&p), Some(&Value::str("b")), "tap {by_tap}");
        assert_eq!(p.alert_roots(), vec![card], "tap {by_tap}");
    }
}

const MENU_TIP_SELECT_APP: &str = r#"component App
  state picked = "a"
  state hits = 0
  action choose(v: string)
    picked = v
  action noop
    hits = hits + 1
  action showRowTip
    showPopover("tip", source="row-one")
  view
    box position="relative" width="100%" height="100%"
      button "Open" testId="open" popovertarget="menu" position="absolute" left=10 top=10 width=100 height=30
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Row one" id="row-one" press=noop popovertarget="menu" popovertargetaction="hide"
        button "Row two" press=noop popovertarget="menu" popovertargetaction="hide"
      view id="tip" testId="tip" popover="hint" role="tooltip" width=200 height=60
        select testId="inner" value=picked change=choose width=140 height=32
          option "Alpha" value="a"
          option "Beta" testId="beta" value="b"
"#;

/// A select in a tooltip shown from a shell menu's row opens its list in
/// the shell's window. The menu gives that window up, and the tooltip,
/// which the list stacks on, stays open.
#[test]
fn a_select_in_a_tooltip_from_a_menu_row_opens_its_list() {
    for host in ["overlays", "windowed"] {
        let mut p = booted(host, MENU_TIP_SELECT_APP);
        let (tip, inner) = (id(&p, "tip"), id(&p, "inner"));
        tap(&mut p, "open");
        act(&mut p, "showRowTip");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
        tap(&mut p, "inner");
        assert_eq!(p.select_list_surface(), Some(inner), "{host}");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
        tap(&mut p, "beta");
        assert_eq!(picked(&p), Some(&Value::str("b")), "{host}");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
    }
}

const COMMIT_APP: &str = r#"component App
  state picked = "a"
  state level = 10
  action choose(v: string)
    picked = v
  action slide(v: number)
    level = v
  action showSelect
    showPopover("hsel")
  action showRowTip
    showPopover("tip", source="row-a")
  view
    box position="relative" width="100%" height="100%"
      select id="hsel" testId="hsel" popover="hint" value=picked change=choose position="absolute" left=10 top=10 width=140 height=32
        option "Alpha" id="row-a" value="a"
        option "Beta" value="b"
      view id="tip" testId="tip" popover="hint" role="tooltip" width=220 height=60
        input type="range" min=0 max=100 value=level input=slide testId="level" width=200
"#;

/// A value another control commits, a range in a tooltip shown from the
/// select's row, leaves the select's list open; the select's own closes it.
#[test]
fn a_select_list_closes_only_on_its_own_commit() {
    for host in ["overlays", "windowed"] {
        let mut p = booted(host, COMMIT_APP);
        let (hsel, tip, level) = (id(&p, "hsel"), id(&p, "tip"), id(&p, "level"));
        act(&mut p, "showSelect");
        act(&mut p, "showRowTip");
        p.set_control_value(level, "60").unwrap();
        p.run_commands(|| ());
        p.frame();
        assert_eq!(
            p.host.runner().slot("level"),
            Some(&Value::Number(60.)),
            "{host}"
        );
        assert_eq!(p.select_surface(), Some(hsel), "{host}");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
        p.set_control_value(hsel, "b").unwrap();
        p.run_commands(|| ());
        p.frame();
        assert_eq!(picked(&p), Some(&Value::str("b")), "{host}");
        assert!(p.surface().is_none(), "{host}");
    }
}

const OWNER_APP: &str = r#"component App
  state picked = "a"
  action choose(v: string)
    picked = v
  action showCard
    showPopover("card")
  action showSelect
    showPopover("hsel", source="inside")
  action hideCard
    hidePopover("card")
  view
    box position="relative" width="100%" height="100%"
      column id="card" testId="card" popover="auto" role="dialog" position="fixed" left=300 top=60 width=180 height=100
        button "Inside" id="inside"
      select id="hsel" testId="hsel" popover="hint" value=picked change=choose position="absolute" left=10 top=10 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
"#;

/// A select shown as a hint from inside an `auto` popover depends on it,
/// as an in-page hint does: hiding that popover hides the select.
#[test]
fn hiding_a_hint_selects_owner_hides_it() {
    let mut p = boot(OWNER_APP);
    act(&mut p, "showCard");
    act(&mut p, "showSelect");
    assert_eq!(p.select_surface(), Some(id(&p, "hsel")));
    act(&mut p, "hideCard");
    assert!(p.alert_roots().is_empty());
    assert!(p.surface().is_none());
}

const COVER_APP: &str = r#"component App
  state picked = "a"
  state helps = 0
  action choose(v: string)
    picked = v
  action help
    helps = helps + 1
  action showManual
    showPopover("msel")
  action ask
    showModal("confirm")
  action dismiss
    close("confirm")
  action showCover
    showPopover("cover")
  view
    box position="relative" width="100%" height="100%"
      select id="msel" testId="msel" popover="manual" value=picked change=choose position="absolute" left=10 top=10 width=140 height=32
        option "Alpha" value="a"
        option "Beta" testId="beta" value="b"
      dialog id="confirm" role="alertdialog" aria-label="Discard?"
        text "The draft is lost."
        button "Cancel" commandfor="confirm" command="close"
      view id="cover" popover="hint" role="tooltip" position="fixed" left=0 top=30 width=60 height=300
        button "Help" testId="cover-btn" press=help width=60 height=300
"#;

/// A manual select that comes back from aside keeps its place in the top
/// layer: a hint opened while a confirmation held the shell's window is
/// above it, and a click there is the hint's.
#[test]
fn a_manual_select_back_from_aside_stays_under_a_hint_opened_meanwhile() {
    let mut p = boot(COVER_APP);
    act(&mut p, "showManual");
    act(&mut p, "ask");
    act(&mut p, "showCover");
    act(&mut p, "dismiss");
    assert_eq!(p.surface().map(|s| s.node), Some(id(&p, "msel")));
    let (x, y, _, h) = p.surface_row_box(id(&p, "beta")).expect("Beta's row");
    let (x, y) = (x + 10., y + h / 2.);
    let (cx, cy, cw, ch) = p.rect_of(id(&p, "cover-btn")).expect("the hint drawn");
    assert!(x > cx && x < cx + cw && y > cy && y < cy + ch);
    p.pointer_down(x, y, 500.).unwrap();
    p.pointer_up(x, y, 550.).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert_eq!(picked(&p), Some(&Value::str("a")));
    assert_eq!(p.host.runner().slot("helps"), Some(&Value::Number(1.)));
}

/// The agent's tap at a point of a surface's row is refused where a box
/// opened above the surface covers that point, and chooses it beside.
#[test]
fn an_agent_tap_at_a_covered_point_of_a_row_is_refused() {
    let mut p = boot(COVER_APP);
    let beta = id(&p, "beta");
    act(&mut p, "showManual");
    act(&mut p, "showCover");
    let (_, _, w, h) = p.surface_row_box(beta).expect("Beta's row");
    let refused = p.tap_at(beta, Some((10., h / 2.)));
    assert!(
        refused.as_ref().is_err_and(|e| e.contains("covered")),
        "{refused:?}"
    );
    p.run_commands(|| ());
    assert_eq!(picked(&p), Some(&Value::str("a")));
    p.tap_at(beta, Some((w - 10., h / 2.))).unwrap();
    p.run_commands(|| ());
    assert_eq!(picked(&p), Some(&Value::str("b")));
}

const NEUTRAL_COVER_APP: &str = r#"component App
  state picked = "a"
  action choose(v: string)
    picked = v
  action showCover
    showPopover("cover")
  view
    box position="relative" width="100%" height="100%"
      select testId="sel" value=picked change=choose position="absolute" left=10 top=10 width=140 height=32
        option "Alpha" value="a"
        option "Beta" testId="beta" value="b"
      view id="cover" popover="hint" role="tooltip" position="fixed" left=0 top=0 width=300 height=300
        text "Help"
"#;

/// On the neutral host, the agent's tap on an option of the painted
/// select list is refused where a hint opened after the list covers it.
#[test]
fn a_neutral_agent_tap_on_a_covered_option_is_refused() {
    if !crate::presenter::control::range_tests::in_neutral_child() {
        return;
    }
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(NEUTRAL_COVER_APP),
        (),
        (560., 420.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    assert!(p.neutral_alerts());
    p.frame();
    tap(&mut p, "sel");
    assert_eq!(p.menu, Some(id(&p, "sel")));
    act(&mut p, "showCover");
    let refused = p.tap(id(&p, "beta"));
    assert!(
        refused.as_ref().is_err_and(|e| e.contains("covered")),
        "{refused:?}"
    );
    p.run_commands(|| ());
    assert_eq!(picked(&p), Some(&Value::str("a")));
}

const HELD_TIP_APP: &str = r#"component App
  action showBoth
    showPopover("panel")
    showPopover("tip", source="inside")
  action hidePanel
    hidePopover("panel")
  view
    box position="relative" width="100%" height="100%"
      view id="panel" popover="manual" position="fixed" left=10 top=10 width=200 height=200
        button "Inside" id="inside"
        view id="tip" testId="tip" popover="hint" role="tooltip" width=120 height=30
          text "Help" testId="help"
"#;

/// A tooltip written in a popover that is hidden while the tooltip shows
/// is neither drawn nor hit.
#[test]
fn a_tooltip_a_closed_popover_holds_is_not_drawn() {
    for host in ["overlays", "windowed"] {
        let mut p = booted(host, HELD_TIP_APP);
        let (tip, help) = (id(&p, "tip"), id(&p, "help"));
        act(&mut p, "showBoth");
        let (x, y, w, h) = p.rect_of(help).expect("the tooltip drawn");
        act(&mut p, "hidePanel");
        assert!(p.rect_of(help).is_none(), "{host}");
        let hit = p.hit(x + w / 2., y + h / 2.);
        assert!(hit != Some(help) && hit != Some(tip), "{host}: {hit:?}");
    }
}
