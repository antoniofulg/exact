//! `popover="hint"` two-stack semantics and HTML's case-insensitive / invalid
//! (`manual`) `popover` keyword handling across painted hosts (LLP 1021 D2, #3617).
use super::*;
use exact_runner::Value;

struct NoopPainter;
impl top::SurfacePainter for NoopPainter {
    fn record(
        &mut self,
        size: (f32, f32),
        scale: f32,
        paint: &mut dyn FnMut(&mut dyn Backend),
    ) -> Vec<u32> {
        let mut raster = crate::raster::Raster::transparent();
        raster.begin(size.0, size.1, scale);
        paint(&mut raster);
        raster.finish().unwrap();
        Vec::new()
    }
}

pub(super) fn boot(source: &str) -> Presenter<()> {
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (560., 420.),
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

pub(super) fn boot_windowed(source: &str) -> Presenter<()> {
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (560., 420.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.serve_requests();
    p.serve_windows(Box::new(NoopPainter));
    p.frame();
    p
}

pub(super) fn id(p: &Presenter<()>, name: &str) -> ViewId {
    let k = p.host.kernel();
    k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
}

pub(super) fn act(p: &mut Presenter<()>, action: &str) {
    let receipt = p.host.runner_mut().act(action, vec![]).unwrap();
    let at_ms = p.host.now();
    assert_eq!(
        p.host
            .commit(&[exact_runner::Timed { at_ms, receipt }], None),
        None
    );
    assert_eq!(p.after_commit(), None);
    p.run_commands(|| ());
    p.frame();
}

pub(super) fn tap(p: &mut Presenter<()>, name: &str) {
    p.tap(id(p, name)).unwrap();
    p.run_commands(|| ());
    p.frame();
}

pub(super) fn click(p: &mut Presenter<()>, name: &str, at: f64) {
    let (x, y, w, h) = p.rect_of(id(p, name)).expect("drawn");
    let (x, y) = (x + w / 2., y + h / 2.);
    p.pointer_down(x, y, at).unwrap();
    p.pointer_up(x, y, at + 50.).unwrap();
    p.run_commands(|| ());
    p.frame();
}

pub(super) fn count(p: &Presenter<()>, slot: &str) -> f64 {
    match p.host.runner().slot(slot) {
        Some(Value::Number(n)) => *n,
        other => panic!("expected numeric slot {slot}, got {other:?}"),
    }
}

const ISSUE_APP: &str = r#"component App
  state probes = 0
  state escapes = 0
  state rowHits = 0
  state tipHits = 0
  action probe
    probes = probes + 1
  action onEsc
    escapes = escapes + 1
  action hitRow
    rowHits = rowHits + 1
  action hitTip
    tipHits = tipHits + 1
  action showTip
    showPopover("tip", source="save")
  action showTipFromMenu
    showPopover("tip", source="menu-row")
  action showTip2
    showPopover("tip2", source="info")
  action showSubtip
    showPopover("subtip", source="tip-btn")
  action showTipAuto
    showPopover("tip-auto", source="tip-btn")
  action showOther
    showPopover("other", source="other-btn")
  action showFocusTip
    showPopover("focus-tip", source="save")
  action hideTip
    hidePopover("tip")
  action hideMenu
    hidePopover("menu")
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" popovertarget="menu" position="absolute" left=10 top=10 width=80 height=30
      button "Save" id="save" testId="save" aria-label="Save" position="absolute" left=220 top=10 width=80 height=30
      button "Info" id="info" testId="info" aria-label="Info" position="absolute" left=320 top=10 width=80 height=30
      button "Other" id="other-btn" testId="other-btn" position="absolute" left=420 top=10 width=80 height=30
      button "Probe" id="probe" testId="probe" press=probe position="absolute" left=10 top=340 width=100 height=30
      button "Esc" testId="esc" aria-keyshortcuts="Escape" press=onEsc position="absolute" left=130 top=340 width=80 height=30
      column id="menu" testId="menu" popover="auto" role="dialog" width=160 height=60
        button "Row B" id="menu-other" testId="menu-other" press=hitRow height=30
        button "Row A" id="menu-row" testId="menu-row" press=hitRow height=30
      column id="other" testId="other" popover="auto" role="dialog" width=140 height=50
        text "Other"
      view id="tip" testId="tip" popover="hint" role="tooltip" width=160 height=60
        text "Save the draft"
        button "Tip action" id="tip-btn" testId="tip-btn" press=hitTip height=28
      view id="tip2" testId="tip2" popover="hint" role="tooltip" width=140 height=40
        text "More info"
      view id="subtip" testId="subtip" popover="hint" role="tooltip" width=140 height=40
        text "Nested hint"
      column id="tip-auto" testId="tip-auto" popover="auto" role="dialog" width=140 height=40
        text "Auto in hint"
      view id="focus-tip" testId="focus-tip" popover="hint" role="tooltip" width=160 height=40
        button "Focused" testId="focus-tip-btn" autofocus=true height=30
"#;

/// An open `popover="auto"` menu stays open when `showPopover`
/// opens a `popover="hint"` box.
#[test]
fn a_hint_popover_leaves_an_open_auto_menu_open() {
    let mut p = boot(ISSUE_APP);
    let (menu, tip) = (id(&p, "menu"), id(&p, "tip"));
    tap(&mut p, "open");
    assert_eq!(p.alert_roots(), vec![menu]);
    act(&mut p, "showTip");
    assert_eq!(
        p.alert_roots(),
        vec![menu, tip],
        "showing a hint must leave the open auto menu open"
    );
}

/// The issue's case: hint replacement, nested hints, auto-in-hint,
/// independent auto closing hints, menu-owned hint closing with its menu,
/// light dismiss inside/outside, Escape, Back layers, and focus restoration.
#[test]
fn hint_stacking_light_dismiss_escape_back_and_focus() {
    let mut p = boot(ISSUE_APP);
    let menu = id(&p, "menu");
    let other = id(&p, "other");
    let tip = id(&p, "tip");
    let tip2 = id(&p, "tip2");
    let subtip = id(&p, "subtip");
    let tip_auto = id(&p, "tip-auto");
    let focus_tip = id(&p, "focus-tip");

    // Open menu, show tip -> both open; second hint closes first and leaves menu.
    tap(&mut p, "open");
    act(&mut p, "showTip");
    assert_eq!(p.alert_roots(), vec![menu, tip]);
    act(&mut p, "showTip2");
    assert_eq!(p.alert_roots(), vec![menu, tip2]);

    // Nested hint from inside `tip` keeps `tip` (and `menu`); hiding `tip` hides `subtip`.
    act(&mut p, "showTip");
    act(&mut p, "showSubtip");
    assert_eq!(p.alert_roots(), vec![menu, tip, subtip]);
    act(&mut p, "hideTip");
    assert_eq!(p.alert_roots(), vec![menu]);

    // An `auto` popover opened from inside `tip` stacks with `tip`; an unrelated hint closes both.
    act(&mut p, "showTip");
    act(&mut p, "showTipAuto");
    assert_eq!(p.alert_roots(), vec![menu, tip, tip_auto]);
    act(&mut p, "showTip2");
    assert_eq!(p.alert_roots(), vec![menu, tip2]);

    // Opening another independent `auto` popover closes the hint (and earlier menu).
    act(&mut p, "showOther");
    assert_eq!(p.alert_roots(), vec![other]);
    p.key_down("Escape", 10.);
    p.frame();
    assert!(p.alert_roots().is_empty());

    // Hint shown from a row inside `menu` closes when `menu` closes.
    tap(&mut p, "open");
    act(&mut p, "showTipFromMenu");
    assert_eq!(p.alert_roots(), vec![menu, tip]);
    act(&mut p, "hideMenu");
    assert!(
        p.alert_roots().is_empty(),
        "closing the menu must close a hint shown from inside it"
    );

    // Hint shown from outside `menu` stays open when `menu` hides explicitly.
    tap(&mut p, "open");
    act(&mut p, "showTip");
    assert_eq!(p.alert_roots(), vec![menu, tip]);
    act(&mut p, "hideMenu");
    assert_eq!(p.alert_roots(), vec![tip]);
    act(&mut p, "hideTip");
    assert!(p.alert_roots().is_empty());

    // Press inside a menu-owned hint keeps both hint and menu open.
    tap(&mut p, "open");
    act(&mut p, "showTipFromMenu");
    let before_tip = count(&p, "tipHits");
    click(&mut p, "tip-btn", 100.);
    assert_eq!(p.alert_roots(), vec![menu, tip]);
    assert_eq!(count(&p, "tipHits"), before_tip + 1.);

    // Press inside the menu (not the hint's source) closes the hint only.
    let before_rows = count(&p, "rowHits");
    click(&mut p, "menu-other", 200.);
    assert_eq!(p.alert_roots(), vec![menu]);
    assert_eq!(count(&p, "rowHits"), before_rows + 1.);

    // Press inside an independent hint keeps the hint and closes the unrelated menu.
    act(&mut p, "showTip");
    assert_eq!(p.alert_roots(), vec![menu, tip]);
    click(&mut p, "tip-btn", 300.);
    assert_eq!(p.alert_roots(), vec![tip]);
    act(&mut p, "hideTip");

    // Press outside both closes both on that one press and presses what it lands on.
    tap(&mut p, "open");
    act(&mut p, "showTip");
    assert_eq!(p.alert_roots(), vec![menu, tip]);
    let before_probes = count(&p, "probes");
    click(&mut p, "probe", 400.);
    assert!(p.alert_roots().is_empty());
    assert_eq!(count(&p, "probes"), before_probes + 1.);

    // Escape closes the hint first, then the menu, blocking the Escape shortcut until clear.
    tap(&mut p, "open");
    act(&mut p, "showTip");
    let before_esc = count(&p, "escapes");
    p.key_down("Escape", 500.);
    p.frame();
    assert_eq!(p.alert_roots(), vec![menu]);
    assert_eq!(count(&p, "escapes"), before_esc);
    p.key_down("Escape", 550.);
    p.frame();
    assert!(p.alert_roots().is_empty());
    assert_eq!(count(&p, "escapes"), before_esc);
    p.key_down("Escape", 600.);
    p.frame();
    assert_eq!(count(&p, "escapes"), before_esc + 1.);

    // Back layers report the topmost popover (hint, then menu) and Back closes one per press.
    tap(&mut p, "open");
    let menu_serial = p.back_layers().popover;
    assert_ne!(menu_serial, 0);
    act(&mut p, "showTip");
    let tip_serial = p.back_layers().popover;
    assert_ne!(tip_serial, 0);
    assert_ne!(tip_serial, menu_serial);
    assert_eq!(p.dispatched_back(3, tip_serial, 700.), 1);
    p.frame();
    assert_eq!(p.alert_roots(), vec![menu]);
    assert_eq!(p.back_layers().popover, menu_serial);
    assert!(p.system_back(750.));
    p.frame();
    assert!(p.alert_roots().is_empty());
    assert_eq!(p.back_layers().popover, 0);

    // Focus: showing a hint without autofocus keeps focus; with autofocus moves in and Escape restores.
    tap(&mut p, "open");
    let open_btn = id(&p, "open");
    assert_eq!(p.focus, Some(open_btn));
    act(&mut p, "showTip");
    assert_eq!(p.focus, Some(open_btn));
    act(&mut p, "showFocusTip");
    assert_eq!(p.alert_roots(), vec![menu, focus_tip]);
    assert_eq!(p.focus, Some(id(&p, "focus-tip-btn")));
    p.key_down("Escape", 800.);
    p.frame();
    assert_eq!(p.alert_roots(), vec![menu]);
    assert_eq!(p.focus, Some(open_btn));
}

const SHELL_AND_SELECT_APP: &str = r#"component App
  state picked = "a"
  state clicks = 0
  action choose(v: string)
    picked = v
  action noop
    clicks = clicks + 1
  action showTip
    showPopover("tip", source="save")
  action showTipFromShell
    showPopover("tip", source="shell-row")
  action showBtnHint
    showPopover("btn-hint", source="save")
  action showAlertHint
    showPopover("alert-hint", source="save")
  action showShell
    showPopover("shell-menu", source="shell-btn")
  action hideShell
    hidePopover("shell-menu")
  view
    box position="relative" width="100%" height="100%"
      button "Menu" id="shell-btn" testId="shell-btn" popovertarget="shell-menu" position="absolute" left=10 top=10 width=80 height=30
      button "Save" id="save" testId="save" position="absolute" left=220 top=10 width=80 height=30
      button "Probe" id="probe" testId="probe" press=noop position="absolute" left=10 top=340 width=100 height=30
      select value=picked change=choose id="sel" testId="sel" position="absolute" left=10 top=100 width=120 height=30
        option "Alpha" value="a"
        option "Beta" value="b"
      column id="shell-menu" testId="shell-menu" popover="auto" role="menu"
        button "Item A" id="shell-row" testId="shell-row" press=noop popovertarget="shell-menu" popovertargetaction="hide"
        button "Item B" press=noop popovertarget="shell-menu" popovertargetaction="hide"
        button "Disabled" id="shell-disabled" disabled=true press=noop
      view id="tip" testId="tip" popover="hint" role="tooltip" width=150 height=40
        text "Tooltip text"
        button "Tip act" id="tip-act" testId="tip-act" press=noop height=24
      column id="btn-hint" testId="btn-hint" popover="hint" role="menu" width=150 height=40
        button "Hint button" press=noop
      column id="alert-hint" testId="alert-hint" popover="hint" role="alertdialog" aria-label="Notice" width=150 height=60
        text "Body"
        button "OK" popovertarget="alert-hint" popovertargetaction="hide"
"#;

/// Shell menus and select lists stay open when a hint shows, close the
/// hint when they open, and a hint never becomes a platform menu or alert surface.
#[test]
fn select_list_and_shell_menu_coexist_with_hint_and_close_it_on_open() {
    for host in ["overlays", "windowed"] {
        let mut p = if host == "overlays" {
            boot(SHELL_AND_SELECT_APP)
        } else {
            boot_windowed(SHELL_AND_SELECT_APP)
        };
        let tip = id(&p, "tip");
        let sel = id(&p, "sel");
        let shell_menu = id(&p, "shell-menu");

        // Shell menu stays open when a hint shows; Escape closes hint first, then menu.
        tap(&mut p, "shell-btn");
        assert_eq!(p.surface().map(|s| s.node), Some(shell_menu), "{host}");
        act(&mut p, "showTip");
        assert_eq!(
            p.surface().map(|s| s.node),
            Some(shell_menu),
            "{host}: shell menu stays open"
        );
        assert_eq!(
            p.alert_roots(),
            vec![tip],
            "{host}: hint opens beside shell menu"
        );
        p.key_down("Escape", 50.);
        p.frame();
        assert!(
            p.alert_roots().is_empty(),
            "{host}: first Escape closes hint"
        );
        assert_eq!(
            p.surface().map(|s| s.node),
            Some(shell_menu),
            "{host}: shell menu stays after first Escape"
        );
        p.key_down("Escape", 100.);
        p.frame();
        assert!(
            p.surface().is_none(),
            "{host}: second Escape closes shell menu"
        );

        // Hint shown from a row inside the shell menu closes when the shell menu closes.
        tap(&mut p, "shell-btn");
        act(&mut p, "showTipFromShell");
        assert_eq!(p.surface().map(|s| s.node), Some(shell_menu), "{host}");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
        act(&mut p, "hideShell");
        assert!(p.surface().is_none(), "{host}");
        assert!(
            p.alert_roots().is_empty(),
            "{host}: closing shell menu closes hint shown from inside it"
        );

        // Opening the shell menu programmatically (no outside pointer light-dismiss) closes an open hint.
        act(&mut p, "showTip");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
        act(&mut p, "showShell");
        assert_eq!(p.surface().map(|s| s.node), Some(shell_menu), "{host}");
        assert!(
            p.alert_roots().is_empty(),
            "{host}: opening shell menu closes hint"
        );
        p.key_down("Escape", 150.);
        p.frame();

        // A hint shaped like a menu or alertdialog never becomes a platform surface.
        act(&mut p, "showBtnHint");
        assert!(p.surface().is_none(), "{host}: hint is never a shell menu");
        assert_eq!(p.alert_roots(), vec![id(&p, "btn-hint")], "{host}");
        act(&mut p, "showAlertHint");
        assert!(p.surface().is_none(), "{host}: hint is never a shell alert");
        assert_eq!(p.alert_roots(), vec![id(&p, "alert-hint")], "{host}");
        p.key_down("Escape", 200.);
        p.frame();

        // Select list stays open when a hint shows, and closes a hint when it opens.
        click(&mut p, "sel", 250.);
        assert_eq!(p.select_surface(), Some(sel), "{host}");
        act(&mut p, "showTip");
        assert_eq!(
            p.select_surface(),
            Some(sel),
            "{host}: select list stays open when hint shows"
        );
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
        p.key_down("Escape", 350.);
        p.frame();
        assert!(p.alert_roots().is_empty(), "{host}");
        assert_eq!(p.select_surface(), Some(sel), "{host}");
        p.key_down("Escape", 400.);
        p.frame();
        assert!(p.select_surface().is_none(), "{host}");

        // Opening the select list via keyboard (no pointer light-dismiss) closes an open hint.
        assert!(p.set_focus(Some(sel), 440.).is_none());
        act(&mut p, "showTip");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
        p.key_down("ArrowDown", 450.);
        p.frame();
        assert_eq!(p.select_surface(), Some(sel), "{host}");
        assert!(
            p.alert_roots().is_empty(),
            "{host}: opening select list closes hint"
        );
    }
}

/// The neutral host's painted select list (`self.menu`) stays open when a
/// hint shows, and closes an open hint when it opens.
#[test]
fn neutral_painted_select_list_coexists_with_hint_and_closes_it_on_open() {
    if !crate::presenter::control::range_tests::in_neutral_child() {
        return;
    }
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(SHELL_AND_SELECT_APP),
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
    let tip = id(&p, "tip");
    let sel = id(&p, "sel");

    click(&mut p, "sel", 10.);
    assert_eq!(p.menu, Some(sel));
    act(&mut p, "showTip");
    assert_eq!(
        p.menu,
        Some(sel),
        "painted select list stays open when hint shows"
    );
    assert_eq!(p.alert_roots(), vec![tip]);
    // Ordered Back/Escape/BrowserBack/Alt+Left: hint closes first, then painted select list.
    let tip_serial = p.back_layers().popover;
    assert!(
        p.back_layers().takes(3, tip_serial),
        "newer hint must be active Back target ahead of painted select list"
    );
    let back_ans = p.agent_back(70.).expect("back takes hint");
    assert_eq!(back_ans["back"], "dialog");
    assert!(back_ans.get("refused").is_none(), "{back_ans}");
    p.frame();
    assert!(p.alert_roots().is_empty());
    assert_eq!(p.menu, Some(sel));
    assert!(p.back_layers().takes(4, sel));
    act(&mut p, "showTip");
    p.key_down("Escape", 80.);
    p.frame();
    assert!(p.alert_roots().is_empty() && p.menu == Some(sel));
    act(&mut p, "showTip");
    p.key_down_with("BrowserBack", "BrowserBack", false, 90.);
    p.frame();
    assert!(p.alert_roots().is_empty() && p.menu == Some(sel));
    act(&mut p, "showTip");
    p.hold_modifier("AltLeft", true);
    p.key_down_with("ArrowLeft", "ArrowLeft", false, 100.);
    p.hold_modifier("AltLeft", false);
    p.frame();
    assert!(p.alert_roots().is_empty() && p.menu == Some(sel));
    // Outside click closes both painted select list and independent hint.
    act(&mut p, "showTip");
    click(&mut p, "probe", 110.);
    assert!(
        p.menu.is_none() && p.alert_roots().is_empty(),
        "outside click closes both painted select list and independent hint"
    );
    // Click and agent tap inside independent hint close painted select list, keep hint open, and press button.
    click(&mut p, "sel", 200.);
    act(&mut p, "showTip");
    let before = count(&p, "clicks");
    click(&mut p, "tip-act", 300.);
    assert!(p.menu.is_none() && p.alert_roots() == vec![tip]);
    assert_eq!(count(&p, "clicks"), before + 1.);
    p.key_down("Escape", 360.);
    p.frame();
    click(&mut p, "sel", 400.);
    act(&mut p, "showTip");
    tap(&mut p, "tip-act");
    assert!(p.menu.is_none() && p.alert_roots() == vec![tip]);
    assert_eq!(count(&p, "clicks"), before + 2.);
    p.key_down("Escape", 460.);
    p.frame();
    assert!(p.alert_roots().is_empty() && p.menu.is_none());

    assert!(p.set_focus(Some(sel), 470.).is_none());
    act(&mut p, "showTip");
    assert_eq!(p.alert_roots(), vec![tip]);
    p.key_down("ArrowDown", 480.);
    p.frame();
    assert_eq!(p.menu, Some(sel));
    assert!(
        p.alert_roots().is_empty(),
        "opening painted select list closes hint"
    );
}

fn computed_app(kind_expr: &str, dyn_init: &str) -> String {
    format!(
        r#"component App
  state dynKind = {dyn_init:?}
  state probes = 0
  state escapes = 0
  action probe
    probes = probes + 1
  action onEsc
    escapes = escapes + 1
  action showDyn
    showPopover("dyn", source="save")
  action hideDyn
    hidePopover("dyn")
  action showTip2
    showPopover("tip2", source="info")
  action showOther
    showPopover("other", source="info")
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" popovertarget="menu" position="absolute" left=10 top=10 width=80 height=30
      button "Save" id="save" testId="save" position="absolute" left=220 top=10 width=80 height=30
      button "Info" id="info" testId="info" position="absolute" left=320 top=10 width=80 height=30
      button "Probe" id="probe" testId="probe" press=probe position="absolute" left=10 top=340 width=100 height=30
      button "Esc" testId="esc" aria-keyshortcuts="Escape" press=onEsc position="absolute" left=130 top=340 width=80 height=30
      column id="menu" testId="menu" popover="auto" role="dialog" width=160 height=60
        button "Inside" testId="menu-in" height=30
      column id="other" testId="other" popover="auto" role="dialog" width=140 height=40
        text "Other"
      view id="tip2" testId="tip2" popover="hint" role="tooltip" width=140 height=40
        text "Second"
      view id="dyn" testId="dyn" popover={kind_expr} role="tooltip" width=160 height=50
        button "Dyn focus" testId="dyn-btn" autofocus=true height=30
"#
    )
}

#[derive(Debug, PartialEq)]
struct ManualTrace {
    after_show_beside_menu: Vec<String>,
    after_outside_click: Vec<String>,
    probes_after_outside: f64,
    after_escape: Vec<String>,
    escapes_after_escape: f64,
    back_popover: u32,
    takes_back: bool,
    focus_after_hide: Option<ViewId>,
}

fn trace_manual_like(kind_expr: &str, dyn_init: &str) -> ManualTrace {
    let mut p = boot(&computed_app(kind_expr, dyn_init));
    let names = |p: &Presenter<()>| -> Vec<String> {
        p.alert_roots()
            .into_iter()
            .map(|vid| {
                p.host
                    .kernel()
                    .node(vid)
                    .and_then(|n| n.props.str(PropId::Id))
                    .unwrap_or_default()
                    .to_string()
            })
            .collect()
    };
    tap(&mut p, "open");
    act(&mut p, "showDyn");
    let after_show_beside_menu = names(&p);
    click(&mut p, "probe", 100.);
    let after_outside_click = names(&p);
    let probes_after_outside = count(&p, "probes");
    p.key_down("Escape", 200.);
    p.frame();
    let after_escape = names(&p);
    let escapes_after_escape = count(&p, "escapes");
    let back_popover = p.back_layers().popover;
    let takes_back = p.alert_takes_back();
    assert!(!p.system_back(250.));
    // Focus inside a manual popover is cleared without restoring on hide.
    act(&mut p, "hideDyn");
    tap(&mut p, "open");
    act(&mut p, "showDyn");
    assert_eq!(p.focus, Some(id(&p, "dyn-btn")));
    act(&mut p, "hideDyn");
    let focus_after_hide = p.focus;
    ManualTrace {
        after_show_beside_menu,
        after_outside_click,
        probes_after_outside,
        after_escape,
        escapes_after_escape,
        back_popover,
        takes_back,
        focus_after_hide,
    }
}

#[derive(Debug, PartialEq)]
struct HintTrace {
    beside_menu: Vec<String>,
    after_second_hint: Vec<String>,
    after_other_auto: Vec<String>,
    after_click_inside_menu: Vec<String>,
    after_click_outside: Vec<String>,
    probes_after_outside: f64,
    after_first_esc: Vec<String>,
    after_second_esc: Vec<String>,
    escapes_before_third: f64,
    escapes_after_third: f64,
    back_closes_dyn_first: Vec<String>,
    back_closes_menu_second: Vec<String>,
}

fn trace_hint_like(kind_expr: &str, dyn_init: &str) -> HintTrace {
    let mut p = boot(&computed_app(kind_expr, dyn_init));
    let names = |p: &Presenter<()>| -> Vec<String> {
        p.alert_roots()
            .into_iter()
            .map(|vid| {
                p.host
                    .kernel()
                    .node(vid)
                    .and_then(|n| n.props.str(PropId::Id))
                    .unwrap_or_default()
                    .to_string()
            })
            .collect()
    };
    tap(&mut p, "open");
    act(&mut p, "showDyn");
    let beside_menu = names(&p);
    act(&mut p, "showTip2");
    let after_second_hint = names(&p);
    act(&mut p, "showDyn");
    act(&mut p, "showOther");
    let after_other_auto = names(&p);
    p.key_down("Escape", 50.);
    p.frame();

    tap(&mut p, "open");
    act(&mut p, "showDyn");
    click(&mut p, "menu-in", 100.);
    let after_click_inside_menu = names(&p);

    act(&mut p, "showDyn");
    click(&mut p, "probe", 200.);
    let after_click_outside = names(&p);
    let probes_after_outside = count(&p, "probes");

    tap(&mut p, "open");
    act(&mut p, "showDyn");
    p.key_down("Escape", 300.);
    p.frame();
    let after_first_esc = names(&p);
    p.key_down("Escape", 350.);
    p.frame();
    let after_second_esc = names(&p);
    let escapes_before_third = count(&p, "escapes");
    p.key_down("Escape", 400.);
    p.frame();
    let escapes_after_third = count(&p, "escapes");

    tap(&mut p, "open");
    let menu_serial = p.back_layers().popover;
    act(&mut p, "showDyn");
    let dyn_serial = p.back_layers().popover;
    assert_ne!(dyn_serial, 0);
    assert_ne!(dyn_serial, menu_serial);
    assert!(p.system_back(450.));
    p.frame();
    let back_closes_dyn_first = names(&p);
    assert_eq!(p.back_layers().popover, menu_serial);
    assert!(p.system_back(500.));
    p.frame();
    let back_closes_menu_second = names(&p);

    HintTrace {
        beside_menu,
        after_second_hint,
        after_other_auto,
        after_click_inside_menu,
        after_click_outside,
        probes_after_outside,
        after_first_esc,
        after_second_esc,
        escapes_before_third,
        escapes_after_third,
        back_closes_dyn_first,
        back_closes_menu_second,
    }
}

/// A computed `popover` holding `"bogus"` (or untrimmed whitespace)
/// matches `"manual"`, `"HINT"` matches `"hint"`, and `""` / `"AUTO"` act as `"auto"`.
#[test]
fn computed_popover_bogus_acts_as_manual_and_uppercase_hint_acts_as_hint() {
    let manual = trace_manual_like("\"manual\"", "manual");
    assert_eq!(manual.after_show_beside_menu, vec!["menu", "dyn"]);
    assert_eq!(manual.after_outside_click, vec!["dyn"]);
    assert_eq!(manual.probes_after_outside, 1.);
    assert_eq!(manual.after_escape, vec!["dyn"]);
    assert_eq!(manual.escapes_after_escape, 1.);
    assert_eq!(manual.back_popover, 0);
    assert!(!manual.takes_back);
    assert_eq!(manual.focus_after_hide, None);

    for bad in ["bogus", " hint", "auto "] {
        assert_eq!(
            trace_manual_like("dynKind", bad),
            manual,
            "computed popover {bad:?} must behave identically to \"manual\""
        );
    }

    let hint = trace_hint_like("\"hint\"", "hint");
    assert_eq!(hint.beside_menu, vec!["menu", "dyn"]);
    assert_eq!(hint.after_second_hint, vec!["menu", "tip2"]);
    assert_eq!(hint.after_other_auto, vec!["other"]);
    assert_eq!(hint.after_click_inside_menu, vec!["menu"]);
    assert!(hint.after_click_outside.is_empty());
    assert_eq!(hint.probes_after_outside, 1.);
    assert_eq!(hint.after_first_esc, vec!["menu"]);
    assert!(hint.after_second_esc.is_empty());
    assert_eq!(hint.escapes_before_third, 0.);
    assert_eq!(hint.escapes_after_third, 1.);
    assert_eq!(hint.back_closes_dyn_first, vec!["menu"]);
    assert!(hint.back_closes_menu_second.is_empty());

    assert_eq!(
        trace_hint_like("dynKind", "HINT"),
        hint,
        "computed popover \"HINT\" must behave identically to \"hint\""
    );

    // Computed `""` and `"AUTO"` both resolve to `auto`, closing an open hint.
    for auto_word in ["", "AUTO"] {
        let mut p = boot(&computed_app("dynKind", auto_word));
        act(&mut p, "showTip2");
        assert_eq!(p.alert_roots(), vec![id(&p, "tip2")], "{auto_word:?}");
        act(&mut p, "showDyn");
        assert_eq!(
            p.alert_roots(),
            vec![id(&p, "dyn")],
            "computed {auto_word:?} acts as auto and closes hint"
        );
        p.key_down("Escape", 50.);
        p.frame();
        assert!(p.alert_roots().is_empty(), "{auto_word:?}");
    }
}

/// Pointer presses with a shell menu and a hint, anchoring
/// a hint to a shell-menu row, and open-order Back across select lists and hints.
#[test]
fn shell_menu_and_select_pointer_anchor_and_back_order_with_hint() {
    for host in ["overlays", "windowed"] {
        let mut p = if host == "overlays" {
            boot(SHELL_AND_SELECT_APP)
        } else {
            boot_windowed(SHELL_AND_SELECT_APP)
        };
        let tip = id(&p, "tip");
        let sel = id(&p, "sel");
        let shell_menu = id(&p, "shell-menu");

        // A hint anchored to a shell-menu row places beside that row, not centered.
        tap(&mut p, "shell-btn");
        assert_eq!(p.surface().map(|s| s.node), Some(shell_menu), "{host}");
        act(&mut p, "showTipFromShell");
        let (frames, _) = p.alert_top_layer_frames(None);
        let tip_rect = frames[0]
            .iter()
            .find(|&&(v, ..)| v == tip)
            .expect("tip frame")
            .1;
        assert!(
            tip_rect[0] < 160. && tip_rect[1] < 150.,
            "{host}: hint anchored to upper-left shell row must not center: {tip_rect:?}"
        );

        // Owned hint: a pointer click and an agent tap inside it press its button
        // while keeping both shell menu and hint open.
        let before_owned = count(&p, "clicks");
        click(&mut p, "tip-act", 10.);
        assert_eq!(
            p.surface().map(|s| s.node),
            Some(shell_menu),
            "{host}: click inside owned hint keeps shell menu open"
        );
        assert_eq!(
            p.alert_roots(),
            vec![tip],
            "{host}: click inside owned hint keeps hint open"
        );
        assert_eq!(
            count(&p, "clicks"),
            before_owned + 1.,
            "{host}: click inside owned hint activates hint button"
        );
        tap(&mut p, "tip-act");
        assert_eq!(p.surface().map(|s| s.node), Some(shell_menu), "{host}");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
        assert_eq!(
            count(&p, "clicks"),
            before_owned + 2.,
            "{host}: agent tap inside owned hint activates hint button"
        );
        act(&mut p, "hideShell");
        assert!(
            p.surface().is_none() && p.alert_roots().is_empty(),
            "{host}"
        );

        // Outside press: a shell menu and an independent hint -> one outside click
        // closes both, and the shell menu absorbs the press.
        tap(&mut p, "shell-btn");
        act(&mut p, "showTip");
        assert_eq!(p.surface().map(|s| s.node), Some(shell_menu), "{host}");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
        let clicks_before = count(&p, "clicks");
        click(&mut p, "probe", 70.);
        assert!(
            p.surface().is_none() && p.alert_roots().is_empty(),
            "{host}: outside click must close both shell menu and independent hint"
        );
        assert_eq!(
            count(&p, "clicks"),
            clicks_before,
            "{host}: shell menu absorbs outside press as on origin/main"
        );

        // An agent tap outside both closes both shell menu and independent hint.
        tap(&mut p, "shell-btn");
        act(&mut p, "showTip");
        let tap_out = p.tap(id(&p, "probe")).unwrap();
        p.run_commands(|| ());
        p.frame();
        assert!(tap_out.contains("dismissed"), "{host}: {tap_out}");
        assert!(
            p.surface().is_none() && p.alert_roots().is_empty(),
            "{host}: agent tap outside must close both shell menu and independent hint"
        );

        // Inside an independent hint: closes the shell menu, keeps hint open, presses hint button.
        tap(&mut p, "shell-btn");
        act(&mut p, "showTip");
        let before_tip_click = count(&p, "clicks");
        click(&mut p, "tip-act", 130.);
        assert!(
            p.surface().is_none() && p.alert_roots() == vec![tip],
            "{host}: click inside independent hint closes shell menu and keeps hint"
        );
        assert_eq!(count(&p, "clicks"), before_tip_click + 1., "{host}");
        p.key_down("Escape", 190.);
        p.frame();

        // Inside the shell menu: pressing a disabled row closes the hint and keeps the shell menu.
        tap(&mut p, "shell-btn");
        act(&mut p, "showTip");
        let disabled = p.surface().unwrap().targets[2].rect;
        if host == "overlays" {
            let (left, top, ..) = p.brush.top_surface.as_ref().unwrap().rect;
            let (px, py) = (
                left + disabled.0 + disabled.2 / 2.,
                top + disabled.1 + disabled.3 / 2.,
            );
            p.pointer_down(px, py, 200.).unwrap();
            p.pointer_up(px, py, 210.).unwrap();
        } else {
            let serial = p.surface().unwrap().serial;
            p.surface_tool(
                serial,
                0,
                (disabled.0 + disabled.2 / 2., disabled.1 + disabled.3 / 2.),
                1,
                200.,
            );
            p.surface_tool(
                serial,
                1,
                (disabled.0 + disabled.2 / 2., disabled.1 + disabled.3 / 2.),
                1,
                210.,
            );
        }
        p.frame();
        assert!(
            p.alert_roots().is_empty() && p.surface().map(|s| s.node) == Some(shell_menu),
            "{host}: press inside shell menu closes hint only"
        );
        if host == "windowed" {
            // Android's hardware Escape, forwarded from a focused PopupWindow via event::ESCAPE,
            // dismisses the newer hint first and keeps the shell menu open, then closes the menu.
            act(&mut p, "showTip");
            let serial = p.surface().unwrap().serial;
            p.surface_tool(serial, top::event::ESCAPE, (0., 0.), 0, 220.);
            p.frame();
            assert!(
                p.alert_roots().is_empty() && p.surface().map(|s| s.node) == Some(shell_menu),
                "first surface_tool(ESCAPE) must close newer hint and keep shell menu open"
            );
            p.surface_tool(serial, top::event::ESCAPE, (0., 0.), 0, 230.);
            p.frame();
            assert!(
                p.surface().is_none(),
                "second surface_tool(ESCAPE) must close shell menu"
            );

            // Android system outside-dismiss on PopupWindow also closes an independent hint.
            tap(&mut p, "shell-btn");
            act(&mut p, "showTip");
            let serial = p.surface().unwrap().serial;
            p.surface_tool(serial, top::event::DISMISSED, (0., 0.), 0, 240.);
            p.frame();
            assert!(
                p.surface().is_none() && p.alert_roots().is_empty(),
                "windowed DISMISSED closes both menu and independent hint"
            );
        } else {
            p.key_down("Escape", 240.);
            p.frame();
        }

        // A select list and a newer hint: system_back, agent_back, BrowserBack, Alt+Left,
        // and mouse Back all close the hint first and leave the select list open.
        click(&mut p, "sel", 250.);
        act(&mut p, "showTip");
        assert!(p.system_back(310.), "{host}");
        p.frame();
        assert!(
            p.alert_roots().is_empty() && p.select_surface() == Some(sel),
            "{host}: system_back must close newer hint before select list"
        );
        assert!(p.system_back(320.), "{host}");
        p.frame();
        assert!(p.select_surface().is_none(), "{host}");

        click(&mut p, "sel", 330.);
        act(&mut p, "showTip");
        let first = p.agent_back(390.).expect("agent_back takes hint");
        assert_eq!(first["back"], "dialog", "{host}");
        assert!(first.get("refused").is_none(), "{host}: {first}");
        p.frame();
        assert!(
            p.alert_roots().is_empty() && p.select_surface() == Some(sel),
            "{host}"
        );
        let second = p.agent_back(400.).expect("agent_back takes select");
        assert_eq!(second["back"], "dialog", "{host}");
        assert!(second.get("refused").is_none(), "{host}: {second}");
        p.frame();
        assert!(p.select_surface().is_none(), "{host}");

        click(&mut p, "sel", 410.);
        act(&mut p, "showTip");
        p.key_down_with("BrowserBack", "BrowserBack", false, 470.);
        p.frame();
        assert!(
            p.alert_roots().is_empty() && p.select_surface() == Some(sel),
            "{host}: BrowserBack must close hint before select list"
        );
        p.key_down_with("BrowserBack", "BrowserBack", false, 480.);
        p.frame();
        assert!(p.select_surface().is_none(), "{host}");

        click(&mut p, "sel", 500.);
        act(&mut p, "showTip");
        p.hold_modifier("AltLeft", true);
        p.key_down_with("ArrowLeft", "ArrowLeft", false, 560.);
        p.hold_modifier("AltLeft", false);
        p.frame();
        assert!(
            p.alert_roots().is_empty() && p.select_surface() == Some(sel),
            "{host}: Alt+Left must close hint before select list"
        );
        p.hold_modifier("AltLeft", true);
        p.key_down_with("ArrowLeft", "ArrowLeft", false, 570.);
        p.hold_modifier("AltLeft", false);
        p.frame();
        assert!(p.select_surface().is_none(), "{host}");

        click(&mut p, "sel", 600.);
        act(&mut p, "showTip");
        assert!(!p.pointer_aux(8, true, 10., 10., 660.), "{host}");
        assert!(p.pointer_aux(8, false, 10., 10., 670.), "{host}");
        p.frame();
        assert!(
            p.alert_roots().is_empty() && p.select_surface() == Some(sel),
            "{host}: mouse Back must close hint before select list"
        );
        assert!(!p.pointer_aux(8, true, 10., 10., 680.), "{host}");
        assert!(p.pointer_aux(8, false, 10., 10., 690.), "{host}");
        p.frame();
        assert!(p.select_surface().is_none(), "{host}");
    }
}

/// `role="menu"` and non-modal `role="alertdialog"` with `popover="manual"`
/// or computed `"bogus"` never open as dismissible shell surfaces and leave Back to the page.
#[test]
fn manual_and_bogus_menu_or_alertdialog_stay_manual_overlays() {
    let source = r#"component App
  state badKind = "bogus"
  state clicks = 0
  action noop
    clicks = clicks + 1
  action showBogusMenu
    showPopover("bogus-menu", source="open")
  action showManualMenu
    showPopover("manual-menu", source="open")
  action showBogusAlert
    showPopover("bogus-alert", source="open")
  action hideAll
    hidePopover("bogus-menu")
    hidePopover("manual-menu")
    hidePopover("bogus-alert")
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" popovertarget="auto-menu" position="absolute" left=10 top=10 width=80 height=30
      button "Probe" id="probe" testId="probe" press=noop position="absolute" left=10 top=340 width=80 height=30
      column id="auto-menu" testId="auto-menu" popover="auto" role="menu"
        button "Auto item" press=noop popovertarget="auto-menu" popovertargetaction="hide"
      column id="bogus-menu" testId="bogus-menu" popover=badKind role="menu" width=140 height=50
        button "Bogus item" press=noop
      column id="manual-menu" testId="manual-menu" popover="manual" role="menu" width=140 height=50
        button "Manual item" press=noop
      column id="bogus-alert" testId="bogus-alert" popover=badKind role="alertdialog" aria-label="Notice" width=160 height=70
        text "Body"
        button "OK" popovertarget="bogus-alert" popovertargetaction="hide"
"#;
    for host in ["overlays", "windowed"] {
        let mut p = if host == "overlays" {
            boot(source)
        } else {
            boot_windowed(source)
        };
        let auto_menu = id(&p, "auto-menu");
        let mut t = 10.;
        for (action, tid) in [
            ("showBogusMenu", "bogus-menu"),
            ("showManualMenu", "manual-menu"),
            ("showBogusAlert", "bogus-alert"),
        ] {
            let pop = id(&p, tid);
            tap(&mut p, "open");
            assert_eq!(p.surface().map(|s| s.node), Some(auto_menu), "{host} {tid}");
            act(&mut p, action);
            assert_eq!(
                p.surface().map(|s| s.node),
                Some(auto_menu),
                "{host} {tid}: manual/bogus popover must not replace open auto menu"
            );
            assert_eq!(p.alert_roots(), vec![pop], "{host} {tid}");
            // Dismiss auto menu; manual/bogus stays open and does not take Back or Escape.
            t += 10.;
            p.key_down("Escape", t);
            p.frame();
            assert!(p.surface().is_none(), "{host} {tid}");
            assert_eq!(p.alert_roots(), vec![pop], "{host} {tid}");
            t += 10.;
            assert!(
                !p.system_back(t),
                "{host} {tid}: Back must stay free for page"
            );
            assert_eq!(p.back_layers().popover, 0, "{host} {tid}");
            assert_eq!(p.back_layers().window, 0, "{host} {tid}");
            t += 10.;
            p.key_down("Escape", t);
            p.frame();
            assert_eq!(
                p.alert_roots(),
                vec![pop],
                "{host} {tid}: Escape leaves manual open"
            );
            t += 10.;
            click(&mut p, "probe", t);
            t += 60.;
            assert_eq!(
                p.alert_roots(),
                vec![pop],
                "{host} {tid}: outside click leaves manual open"
            );
            act(&mut p, "hideAll");
            assert!(p.alert_roots().is_empty(), "{host} {tid}");
        }
    }
}

/// Clearing an open owner's `popover` attribute to `none` (or unmounting
/// the owner) still closes hints shown from inside it, and clearing a parent hint's
/// `popover` to `none` closes nested hints above it.
#[test]
fn clearing_or_unmounting_owner_closes_dependent_hints() {
    let source = r#"component App
  state menuPop = true
  state showMenu = true
  state tipPop = true
  action dropMenuPop
    menuPop = false
  action unmountMenu
    showMenu = false
  action dropTipPop
    tipPop = false
  action showMenuPop
    showPopover("menu", source="open")
  action showTipFromMenu
    showPopover("tip", source="menu-row")
  action showSubtip
    showPopover("subtip", source="tip-btn")
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" position="absolute" left=10 top=10 width=80 height=30
      if showMenu
        column id="menu" testId="menu" popover=(menuPop ? some("auto") : none) role="dialog" width=160 height=60
          button "Row" id="menu-row" testId="menu-row" height=30
      view id="tip" testId="tip" popover=(tipPop ? some("hint") : none) role="tooltip" width=140 height=50
        button "Tip" id="tip-btn" testId="tip-btn" height=30
      view id="subtip" testId="subtip" popover="hint" role="tooltip" width=120 height=40
        text "Sub"
"#;
    // Clearing owner's `popover` attribute to `none` closes dependent hint.
    let mut p = boot(source);
    act(&mut p, "showMenuPop");
    act(&mut p, "showTipFromMenu");
    assert_eq!(p.alert_roots().len(), 2);
    act(&mut p, "dropMenuPop");
    assert!(
        p.alert_roots().is_empty(),
        "clearing auto owner's popover attribute to none must close dependent hint"
    );

    // Unmounting owner closes dependent hint.
    let mut p = boot(source);
    act(&mut p, "showMenuPop");
    act(&mut p, "showTipFromMenu");
    assert_eq!(p.alert_roots().len(), 2);
    act(&mut p, "unmountMenu");
    assert!(
        p.alert_roots().is_empty(),
        "unmounting auto owner must close dependent hint"
    );

    // Clearing parent hint's `popover` to `none` closes nested hint.
    let mut p = boot(source);
    act(&mut p, "showMenuPop");
    act(&mut p, "showTipFromMenu");
    act(&mut p, "showSubtip");
    assert_eq!(p.alert_roots().len(), 3);
    act(&mut p, "dropTipPop");
    assert_eq!(
        p.alert_roots(),
        vec![id(&p, "menu")],
        "clearing parent hint's popover to none must close nested subtip"
    );
}

/// `replace_surface` carries the outermost closing popover's focus
/// target (not a hint's inner focus), and a modal `Kind::Alert` with a hint above
/// it keeps `Kind::Alert` key handling and light-dismisses the hint on outside agent tap.
#[test]
fn replace_surface_focus_and_modal_alert_with_hint() {
    // Focus on `open` -> open auto `menu` -> focus `menu-row` -> show `tip`
    // -> replace with `other` (autofocus) -> Escape restores focus to `open`, not `None`.
    let focus_src = r#"component App
  action showTip
    showPopover("tip", source="menu-row")
  action showOther
    showPopover("other", source="other-btn")
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" popovertarget="menu" position="absolute" left=10 top=10 width=80 height=30
      button "Other" id="other-btn" testId="other-btn" position="absolute" left=220 top=10 width=80 height=30
      column id="menu" testId="menu" popover="auto" role="dialog" width=160 height=60
        button "Row" id="menu-row" testId="menu-row" height=30
      column id="other" testId="other" popover="auto" role="dialog" width=140 height=50
        button "In Other" testId="other-in" autofocus=true height=30
      view id="tip" testId="tip" popover="hint" role="tooltip" width=140 height=40
        text "Hint"
"#;
    let mut p = boot(focus_src);
    let open_btn = id(&p, "open");
    let menu_row = id(&p, "menu-row");
    let other_in = id(&p, "other-in");
    assert!(p.set_focus(Some(open_btn), 1.).is_none());
    tap(&mut p, "open");
    assert!(p.set_focus(Some(menu_row), 2.).is_none());
    act(&mut p, "showTip");
    assert_eq!(p.alert_roots().len(), 2);
    act(&mut p, "showOther");
    assert_eq!(p.alert_roots(), vec![id(&p, "other")]);
    assert_eq!(p.focus, Some(other_in));
    p.key_down("Escape", 20.);
    p.frame();
    assert!(p.alert_roots().is_empty());
    assert_eq!(
        p.focus,
        Some(open_btn),
        "dismissing replacement must restore focus to outermost closing popover's trigger"
    );

    // An authored modal `Kind::Alert` (`closedby="any"`) + hint above it.
    let long = "Line of text for scrolling. ".repeat(40);
    let alert_src = format!(
        r##"component App
  state note = ""
  state oks = 0
  state tipClicks = 0
  action setNote(v: string)
    note = v
  action openModal
    showModal("dlg")
  action showTip
    showPopover("tip", source="open")
  action showSubtip
    showPopover("subtip", source="tip-btn")
  action onOk
    oks = oks + 1
  action onTip
    tipClicks = tipClicks + 1
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" press=openModal position="absolute" left=10 top=10 width=80 height=30
      button "Outside" id="bg" testId="bg" position="absolute" left=10 top=350 width=100 height=30
      dialog id="dlg" testId="dlg" role="alertdialog" closedby="any" aria-label="Notice" background-color="#ffffff" overflow="auto" width=240 height=180 padding=12
        text {long:?} testId="msg-text"
        input value=note input=setNote testId="dlg-input"
        button "OK" id="dlg-ok" testId="dlg-ok" press=onOk commandfor="dlg" command="close"
        button "Cancel" id="dlg-cancel" testId="dlg-cancel" commandfor="dlg" command="close"
      view id="tip" testId="tip" popover="hint" role="tooltip" width=110 height=40
        button "Tip btn" id="tip-btn" testId="tip-btn" press=onTip height=30
      view id="subtip" testId="subtip" popover="hint" role="tooltip" width=100 height=36
        text "Subtip"
"##
    );
    let mut p = boot(&alert_src);
    let dlg = id(&p, "dlg");
    let dlg_ok = id(&p, "dlg-ok");
    let dlg_cancel = id(&p, "dlg-cancel");
    let bg = id(&p, "bg");
    let tip = id(&p, "tip");
    tap(&mut p, "open");
    assert!(
        p.surface().is_none(),
        "authored alertdialog opens in alerts"
    );
    assert_eq!(p.alert_roots(), vec![dlg]);
    act(&mut p, "showTip");
    assert_eq!(p.alert_roots(), vec![dlg, tip]);

    // Non-Escape keys keep Kind::Alert behavior: ArrowDown/End scroll the alert,
    // Tab cycles stops inside it, and Space on keydown invokes the focused button.
    assert!(p.set_focus(Some(dlg_ok), 10.).is_none());
    let before_scroll = p.scroll_of(dlg).1;
    p.key_down("ArrowDown", 20.);
    p.frame();
    assert!(
        p.scroll_of(dlg).1 > before_scroll,
        "ArrowDown must still scroll Kind::Alert under an open hint"
    );
    p.key_down("End", 25.);
    p.frame();
    assert!(p.scroll_of(dlg).1 > before_scroll + 40.);
    assert!(p.set_focus(Some(dlg_ok), 30.).is_none());
    p.key_down("Tab", 40.);
    p.frame();
    assert_eq!(
        p.focus,
        Some(dlg_cancel),
        "Tab must still cycle focus in Kind::Alert under an open hint"
    );

    // A sibling hint above a modal dialog is inert (HTML modal inertness):
    // clicking or tapping it light-dismisses the hint without activating its button.
    click(&mut p, "tip-btn", 70.);
    assert_eq!(
        count(&p, "tipClicks"),
        0.,
        "sibling hint above modal must stay inert"
    );
    assert_eq!(p.focus, Some(dlg_cancel));
    assert_eq!(p.alert_roots(), vec![dlg]);
    act(&mut p, "showTip");
    let tap_sib = p.tap(id(&p, "tip-btn")).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert!(tap_sib.contains("\"dismissed\":"), "{tap_sib}");
    assert_eq!(count(&p, "tipClicks"), 0.);
    assert_eq!(p.alert_roots(), vec![dlg]);

    // Agent `tap` on background outside modal light-dismisses stacked hints (not Err hidden/inert).
    act(&mut p, "showTip");
    act(&mut p, "showSubtip");
    assert_eq!(p.alert_roots(), vec![dlg, tip, id(&p, "subtip")]);
    let top_serial = p.back_layers().popover;
    let out = p
        .tap(bg)
        .expect("outside agent tap must light-dismiss stacked hints above modal");
    p.run_commands(|| ());
    p.frame();
    assert!(
        out.contains(&format!("\"dismissed\":{top_serial}")),
        "expected hint dismissal, got {out}"
    );
    assert_eq!(p.alert_roots(), vec![dlg]);

    // Space on keydown invokes focused Kind::Alert button even while a hint is open above it.
    act(&mut p, "showTip");
    assert_eq!(p.alert_roots(), vec![dlg, tip]);
    assert!(p.set_focus(Some(dlg_ok), 150.).is_none());
    p.key_down(" ", 160.);
    p.frame();
    assert_eq!(
        count(&p, "oks"),
        1.,
        "Space keydown must invoke focused Kind::Alert button under an open hint"
    );
    assert!(
        !p.alert_roots().contains(&dlg),
        "dlg-ok command=close closed modal alertdialog"
    );
    p.key_down("Escape", 170.);
    p.frame();
    assert!(p.alert_roots().is_empty());

    // Agent `tap` inside modal (outside hint and its source) light-dismisses hint and presses modal button.
    tap(&mut p, "open");
    act(&mut p, "showTip");
    assert_eq!(p.alert_roots(), vec![dlg, tip]);
    assert!(p.set_focus(Some(dlg_ok), 180.).is_none());
    p.key_down("End", 185.);
    p.frame();
    p.tap(dlg_ok).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert_eq!(count(&p, "oks"), 2.);
    assert!(p.alert_roots().is_empty(), "modal closed and hint closed");
}
