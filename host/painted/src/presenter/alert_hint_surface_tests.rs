//! Painted-host edge cases of `popover="hint"` and invalid `popover` words:
//! blur-mutated shell rows, paint/input Z-order parity, modal boundaries,
//! `<select popover="bogus">`, select-in-hint, covered page invokers, nested
//! hint toggles, and detached status menus (LLP 1021 D2).
use super::hint_tests::{act, boot, boot_windowed, click, count, id, tap};
use super::*;

#[test]
fn blur_mutating_shell_menu_rows_does_not_panic_and_resolves_by_key() {
    let source = r#"component App
  state showA = true
  state showB = true
  state dropWhich = "b"
  state aHits = 0
  state bHits = 0
  action onBlur
    if dropWhich == "b"
      showB = false
    else
      showA = false
  action hitA
    aHits = aHits + 1
  action hitB
    bHits = bHits + 1
  action modeDropA
    dropWhich = "a"
    showA = true
    showB = true
  action showTip
    showPopover("tip", source="open")
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" popovertarget="menu" position="absolute" left=10 top=10 width=80 height=30
      column id="menu" testId="menu" popover="auto" role="menu"
        if showA
          button "Row A" id="row-a" testId="row-a" press=hitA popovertarget="menu" popovertargetaction="hide"
        if showB
          button "Row B" id="row-b" testId="row-b" press=hitB popovertarget="menu" popovertargetaction="hide"
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=260 top=10 width=140 height=40
        button "Focus" id="tip-focus" testId="tip-focus" autofocus=true blur=onBlur height=30
"#;
    // Blur removes tapped second row -> no index panic, neither row fires.
    let mut p = boot(source);
    tap(&mut p, "open");
    act(&mut p, "showTip");
    assert_eq!(p.focus, Some(id(&p, "tip-focus")));
    tap(&mut p, "row-b");
    assert_eq!(count(&p, "aHits"), 0.);
    assert_eq!(count(&p, "bHits"), 0.);
    assert!(p.alert_roots().is_empty());
    p.key_down("Escape", 20.);
    p.frame();

    // Pointer press (surface_touch) when blur removes second row -> no panic.
    let mut p = boot(source);
    tap(&mut p, "open");
    act(&mut p, "showTip");
    let row_b = p.surface().unwrap().targets[1].rect;
    let (left, top, ..) = p.brush.top_surface.as_ref().unwrap().rect;
    let (px, py) = (left + row_b.0 + row_b.2 / 2., top + row_b.1 + row_b.3 / 2.);
    p.pointer_down(px, py, 30.).unwrap();
    p.pointer_up(px, py, 40.).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert_eq!(count(&p, "aHits"), 0.);
    assert_eq!(count(&p, "bHits"), 0.);

    // Blur removes first row so second shifts from index 1 -> 0; tap still fires Row B.
    let mut p = boot(source);
    act(&mut p, "modeDropA");
    tap(&mut p, "open");
    act(&mut p, "showTip");
    tap(&mut p, "row-b");
    assert_eq!(count(&p, "aHits"), 0.);
    assert_eq!(count(&p, "bHits"), 1.);

    // A pointer press (surface_touch) on Row A when blur removes Row A
    // and shifts Row B into Row A's rectangle must cancel the press, never selecting Row B.
    for host in ["overlays", "windowed"] {
        let mut p = if host == "overlays" {
            boot(source)
        } else {
            boot_windowed(source)
        };
        act(&mut p, "modeDropA");
        tap(&mut p, "open");
        act(&mut p, "showTip");
        assert_eq!(p.focus, Some(id(&p, "tip-focus")), "{host}");
        let row_a = p.surface().unwrap().targets[0].rect;
        if host == "overlays" {
            let (left, top, ..) = p.brush.top_surface.as_ref().unwrap().rect;
            let (px, py) = (left + row_a.0 + row_a.2 / 2., top + row_a.1 + row_a.3 / 2.);
            p.pointer_down(px, py, 50.).unwrap();
            p.pointer_up(px, py, 60.).unwrap();
        } else {
            let serial = p.surface().unwrap().serial;
            let (px, py) = (row_a.0 + row_a.2 / 2., row_a.1 + row_a.3 / 2.);
            p.surface_tool(serial, 0, (px, py), 1, 50.);
            p.surface_tool(serial, 1, (px, py), 1, 60.);
        }
        p.run_commands(|| ());
        p.frame();
        assert_eq!(
            count(&p, "aHits"),
            0.,
            "{host}: removed Row A must not fire"
        );
        assert_eq!(
            count(&p, "bHits"),
            0.,
            "{host}: Row B shifted into Row A's rect must not fire"
        );
        assert!(
            p.surface().is_some() && p.alert_roots().is_empty(),
            "{host}"
        );
    }
}

#[test]
fn an_overlapping_hint_paints_above_a_shell_menu_and_takes_the_click() {
    let source = r##"component App
  state badKind = "bogus"
  state menuHits = 0
  state hintHits = 0
  state manHits = 0
  action hitMenu
    menuHits = menuHits + 1
  action hitHint
    hintHits = hintHits + 1
  action hitMan
    manHits = manHits + 1
  action showTip
    showPopover("tip", source="open")
  action showMan
    showPopover("man-over")
  action hideMan
    hidePopover("man-over")
  action showBogus
    showPopover("bogus-over")
  action hideBogus
    hidePopover("bogus-over")
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" popovertarget="menu" position="absolute" left=10 top=10 width=100 height=30
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Item One" press=hitMenu popovertarget="menu" popovertargetaction="hide"
        button "Item Two" press=hitMenu popovertarget="menu" popovertargetaction="hide"
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=10 top=40 width=220 height=110 background-color="#ff00ff"
        button "Overlay" id="hint-btn" testId="hint-btn" press=hitHint width=220 height=110 background-color="#ff00ff"
      view id="man-over" testId="man-over" popover="manual" position="fixed" left=10 top=40 width=220 height=110 background-color="#00ff00"
        button "Manual" id="man-btn" testId="man-btn" press=hitMan width=220 height=110 background-color="#00ff00"
      view id="bogus-over" testId="bogus-over" popover=badKind position="fixed" left=10 top=40 width=220 height=110 background-color="#00ff00"
        button "Bogus" id="bogus-btn" testId="bogus-btn" press=hitMan width=220 height=110 background-color="#00ff00"
"##;
    let mut p = boot(source);
    let tip = id(&p, "tip");
    tap(&mut p, "open");
    act(&mut p, "showTip");
    let frame = p.frame();
    let (mx, my, mw, mh) = p.brush.top_surface.as_ref().expect("shell menu").rect;
    let (hx, hy, hw, hh) = p.rect_of(id(&p, "hint-btn")).expect("hint button");
    let ox = (mx.max(hx) + (mx + mw).min(hx + hw)) / 2.;
    let oy = (my.max(hy) + (my + mh).min(hy + hh)) / 2.;
    assert!(
        ox > mx && ox < mx + mw && oy > my && oy < my + mh,
        "menu ({mx},{my},{mw},{mh}) and hint ({hx},{hy},{hw},{hh}) must overlap"
    );
    let px = frame.pixel(ox as u32, oy as u32).expect("overlap pixel");
    assert!(
        px.red() > 200 && px.green() < 40 && px.blue() > 200,
        "hint opened after shell menu must paint above it, got {px:?}"
    );
    p.pointer_down(ox, oy, 50.).unwrap();
    p.pointer_up(ox, oy, 60.).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert_eq!(count(&p, "hintHits"), 1.);
    assert_eq!(count(&p, "menuHits"), 0.);
    assert!(p.surface().is_none() && p.alert_roots() == vec![tip]);
    p.key_down("Escape", 70.);
    p.frame();

    // Manual and computed "bogus" popovers opened after a shell menu stay
    // painted below it, and are hit there.
    let mut expected_menu_hits = 0.;
    for (show, hide, label) in [
        ("showMan", "hideMan", "manual"),
        ("showBogus", "hideBogus", "bogus"),
    ] {
        tap(&mut p, "open");
        act(&mut p, show);
        let frame = p.frame();
        let (mx, my, mw, mh) = p.brush.top_surface.as_ref().expect("shell menu").rect;
        let row0 = p.surface().unwrap().targets[0].rect;
        let (rx, ry) = (mx + row0.0 + row0.2 / 2., my + row0.1 + row0.3 / 2.);
        let px = frame.pixel(rx as u32, ry as u32).expect("overlap pixel");
        assert!(
            !(px.green() > 200 && px.red() < 40 && px.blue() < 40),
            "{label}: shell menu must paint above {label} popover, got {px:?}"
        );
        p.pointer_down(rx, ry, 100.).unwrap();
        p.pointer_up(rx, ry, 110.).unwrap();
        p.run_commands(|| ());
        p.frame();
        expected_menu_hits += 1.;
        assert_eq!(
            count(&p, "menuHits"),
            expected_menu_hits,
            "{label}: click on visible menu row must activate menu"
        );
        assert_eq!(
            count(&p, "manHits"),
            0.,
            "{label}: covered {label} button must not fire"
        );
        assert!(p.surface().is_none(), "{label}");
        let _ = (mw, mh);
        act(&mut p, hide);
    }
}

#[test]
fn a_modal_keeps_a_manual_popover_inert_and_a_hints_escape_beats_a_shortcut() {
    let source = r##"component App
  state badKind = "bogus"
  state panelHits = 0
  state escapes = 0
  state dlgHits = 0
  state inTipHits = 0
  action hitPanel
    panelHits = panelHits + 1
  action onEsc
    escapes = escapes + 1
  action hitDlg
    dlgHits = dlgHits + 1
  action hitInTip
    inTipHits = inTipHits + 1
  action openAny
    showModal("dlg-any")
  action openNone
    showModal("dlg-none")
  action showManual
    showPopover("man-panel")
  action showBogus
    showPopover("bogus-panel")
  action showTip
    showPopover("tip", source="open-any")
  action showSibDlgTip
    showPopover("sib-dlg-tip")
  action showInTip
    showPopover("in-tip", source="dlg-hit")
  action hidePanels
    hidePopover("man-panel")
    hidePopover("bogus-panel")
  view
    box position="relative" width="100%" height="100%"
      button "Any" id="open-any" testId="open-any" press=openAny position="absolute" left=10 top=10 width=70 height=30
      button "None" id="open-none" testId="open-none" press=openNone position="absolute" left=90 top=10 width=70 height=30
      dialog id="dlg-any" testId="dlg-any" closedby="any" background-color="#ffffff" width=240 height=140 padding=8
        button "Esc" id="dlg-esc" testId="dlg-esc" aria-keyshortcuts="Escape" press=onEsc height=30
        button "Hit" id="dlg-hit" testId="dlg-hit" press=hitDlg width=160 height=40
        view id="in-tip" testId="in-tip" popover="hint" role="tooltip" position="fixed" left=10 top=250 width=160 height=50
          button "InTip" id="in-tip-btn" testId="in-tip-btn" press=hitInTip popovertarget="in-subtip" height=30
        view id="in-subtip" testId="in-subtip" popover="hint" role="tooltip" position="fixed" left=180 top=250 width=120 height=40
          text "InSub"
      dialog id="dlg-none" testId="dlg-none" closedby="none" background-color="#ffffff" width=200 height=120 padding=8
        button "Keep" id="dlg-keep" testId="dlg-keep" height=30
      view id="man-panel" testId="man-panel" popover="manual" position="fixed" left=10 top=300 width=140 height=40 background-color="#eeeeee"
        button "Man" id="man-btn" testId="man-btn" autofocus=true press=hitPanel width=140 height=40
      view id="bogus-panel" testId="bogus-panel" popover=badKind position="fixed" left=170 top=300 width=140 height=40 background-color="#eeeeee"
        button "Bogus" id="bogus-btn" testId="bogus-btn" autofocus=true press=hitPanel width=140 height=40
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=160 top=140 width=240 height=120 background-color="#ffdd00"
        button "SibTip" id="sib-tip-btn" testId="sib-tip-btn" autofocus=true press=hitPanel width=240 height=120
      dialog id="sib-dlg-tip" testId="sib-dlg-tip" popover="hint" position="fixed" left=330 top=300 width=140 height=40
        button "SibDlg" id="sib-dlg-btn" testId="sib-dlg-btn" press=hitPanel height=30
"##;
    let mut p = boot(source);
    let dlg_any = id(&p, "dlg-any");
    let dlg_esc = id(&p, "dlg-esc");
    let dlg_none = id(&p, "dlg-none");
    let dlg_keep = id(&p, "dlg-keep");
    let man_btn = id(&p, "man-btn");
    let bogus_btn = id(&p, "bogus-btn");
    let tip = id(&p, "tip");
    let in_tip = id(&p, "in-tip");
    let in_subtip = id(&p, "in-subtip");

    // A sibling manual popover cannot autofocus, tap, or click above a modal (closedby="any").
    tap(&mut p, "open-any");
    assert_eq!(p.focus, Some(dlg_esc));
    act(&mut p, "showManual");
    assert_eq!(
        p.focus,
        Some(dlg_esc),
        "sibling manual popover must not steal focus from modal dialog"
    );
    let _ = p.tap(man_btn);
    p.run_commands(|| ());
    p.frame();
    assert_eq!(
        count(&p, "panelHits"),
        0.,
        "addressed tap must not fire manual sibling"
    );
    assert!(
        !p.alert_roots().contains(&dlg_any),
        "outside tap dismisses closedby=any modal"
    );
    act(&mut p, "hidePanels");

    // Same for pointer click on closedby="none" + computed "bogus" manual popover.
    tap(&mut p, "open-none");
    assert_eq!(p.focus, Some(dlg_keep));
    act(&mut p, "showBogus");
    assert_eq!(p.focus, Some(dlg_keep));
    assert!(
        p.tap(bogus_btn).is_err(),
        "bogus sibling must be inert under closedby=none"
    );
    click(&mut p, "bogus-btn", 40.);
    assert_eq!(count(&p, "panelHits"), 0.);
    assert!(p.alert_roots().contains(&dlg_none));
    act(&mut p, "hidePanels");

    // B ALSO SEEN #1: right-click outside a hint above a modal light-dismisses the hint.
    act(&mut p, "showTip");
    assert_eq!(p.alert_roots(), vec![dlg_none, tip]);
    p.pointer_aux(2, true, 5., 5., 120.);
    p.pointer_aux(2, false, 5., 5., 130.);
    p.frame();
    assert_eq!(
        p.alert_roots(),
        vec![dlg_none],
        "auxiliary button press must light-dismiss hint above modal"
    );
    p.alert_close_key(p.host.kernel().node(dlg_none).unwrap().key, 140.);
    p.frame();

    // A sibling hint (including <dialog popover="hint">) cannot steal focus
    // from modal dialog; clicking where it overlaps the modal hits the modal, not the sibling;
    // a descendant hint inside the modal IS interactive and toggles its nested child hint.
    tap(&mut p, "open-any");
    assert_eq!(p.focus, Some(dlg_esc));
    act(&mut p, "showTip");
    assert_eq!(
        p.focus,
        Some(dlg_esc),
        "sibling hint autofocus must not steal focus from modal dialog"
    );
    let (dx, dy, dw, dh) = p.rect_of(id(&p, "dlg-hit")).unwrap();
    let (tx, ty, tw, th) = p.rect_of(id(&p, "sib-tip-btn")).unwrap();
    let (cx, cy) = (dx + dw / 2., dy + dh / 2.);
    assert!(
        cx >= tx && cx < tx + tw && cy >= ty && cy < ty + th,
        "sibling hint ({tx},{ty},{tw},{th}) must overlap modal button ({dx},{dy},{dw},{dh})"
    );
    p.pointer_down(cx, cy, 150.).unwrap();
    p.pointer_up(cx, cy, 155.).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert_eq!(count(&p, "panelHits"), 0., "sibling hint must stay inert");
    assert_eq!(
        count(&p, "dlgHits"),
        1.,
        "click over inert sibling hint hits modal dialog underneath (Chromium parity)"
    );
    assert_eq!(p.alert_roots(), vec![dlg_any]);
    assert_eq!(p.focus, Some(id(&p, "dlg-hit")));

    act(&mut p, "showSibDlgTip");
    assert_eq!(
        p.focus,
        Some(id(&p, "dlg-hit")),
        "sibling <dialog popover=hint> must not steal focus from modal dialog"
    );
    p.key_down("Escape", 158.);
    p.frame();
    assert_eq!(p.alert_roots(), vec![dlg_any]);

    // Descendant hint inside modal dialog is NOT inert and toggles nested child hint.
    act(&mut p, "showInTip");
    assert_eq!(p.alert_roots(), vec![dlg_any, in_tip]);
    click(&mut p, "in-tip-btn", 200.);
    assert_eq!(count(&p, "inTipHits"), 1.);
    assert_eq!(p.alert_roots(), vec![dlg_any, in_tip, in_subtip]);
    click(&mut p, "in-tip-btn", 260.);
    assert_eq!(count(&p, "inTipHits"), 2.);
    assert_eq!(p.alert_roots(), vec![dlg_any, in_tip]);
    p.key_down("Escape", 320.);
    p.frame();
    assert_eq!(p.alert_roots(), vec![dlg_any]);

    // A sibling hint above a modal blocks the modal's aria-keyshortcuts="Escape" until dismissed.
    act(&mut p, "showTip");
    assert_eq!(p.alert_roots(), vec![dlg_any, tip]);
    p.key_down("Escape", 340.);
    p.frame();
    assert_eq!(p.alert_roots(), vec![dlg_any]);
    assert_eq!(
        count(&p, "escapes"),
        0.,
        "first Escape must dismiss sibling hint"
    );
    p.key_down("Escape", 360.);
    p.frame();
    assert_eq!(
        count(&p, "escapes"),
        1.,
        "second Escape reaches modal shortcut"
    );
}

#[test]
fn a_select_with_a_computed_bogus_popover_is_manual_while_its_option_list_dismisses() {
    let source = r#"component App
  state badKind = "bogus"
  state noneClose = "none"
  state asPop = true
  state picked = "a"
  state cardHits = 0
  state hideHits = 0
  action choose(v: string)
    picked = v
  action inlineSelect
    asPop = false
  action showBogus
    showPopover("sel-bogus")
  action hideBogus
    hideHits = hideHits + 1
    hidePopover("sel-bogus")
  action showManual
    showPopover("sel-manual")
  action hideManual
    hidePopover("sel-manual")
  action showCard
    showPopover("auto-card")
  action hitCard
    cardHits = cardHits + 1
  action openNoneAlert
    showModal("none-alert")
  action noop
    cardHits = cardHits
  view
    box position="relative" width="100%" height="100%"
      button "Probe" id="probe" testId="probe" press=noop position="absolute" left=10 top=340 width=80 height=30
      button "Hide" id="hide-btn" testId="hide-btn" press=hideBogus position="absolute" left=110 top=340 width=80 height=30
      button "Menu" id="menu-btn" testId="menu-btn" popovertarget="auto-menu" position="absolute" left=210 top=340 width=80 height=30
      select id="sel-bogus" testId="sel-bogus" popover=(asPop ? some(badKind) : none) value=picked change=choose position="absolute" left=10 top=10 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
      select id="sel-manual" testId="sel-manual" popover="manual" value=picked change=choose position="absolute" left=170 top=10 width=140 height=32
        option "Alpha" value="a"
        option "Beta" value="b"
      column id="auto-card" testId="auto-card" popover="auto" role="dialog" position="fixed" left=300 top=120 width=180 height=70
        button "Card btn" id="card-btn" testId="card-btn" press=hitCard height=30
      column id="auto-menu" testId="auto-menu" popover="auto" role="menu"
        button "Item" press=noop popovertarget="auto-menu" popovertargetaction="hide"
      dialog id="none-alert" testId="none-alert" role="alertdialog" closedby=noneClose aria-label="Locked"
        text "Wait"
        button "Close" commandfor="none-alert" command="close"
"#;
    let mut p = boot(source);
    let mut t = 10.;
    for (show, hide, tid) in [
        ("showBogus", "hideBogus", "sel-bogus"),
        ("showManual", "hideManual", "sel-manual"),
    ] {
        let sel = id(&p, tid);
        act(&mut p, show);
        assert_eq!(p.surface().map(|s| s.node), Some(sel), "{tid}");
        assert_eq!(
            p.back_layers().window,
            0,
            "{tid}: manual select takes no Back"
        );
        assert!(
            !p.system_back(t),
            "{tid}: system_back leaves manual select open"
        );
        t += 10.;
        for key in ["Escape", "Tab", "Enter", " "] {
            p.key_down(key, t);
            p.frame();
            assert_eq!(
                p.surface().map(|s| s.node),
                Some(sel),
                "{tid}: {key:?} with no focused row must leave manual select open"
            );
            t += 10.;
        }
        click(&mut p, "probe", t);
        t += 60.;
        assert_eq!(
            p.surface().map(|s| s.node),
            Some(sel),
            "{tid}: outside click leaves open"
        );
        act(&mut p, hide);
        assert!(p.surface().is_none(), "{tid}");
    }

    // While <select popover="bogus"> is open, a newly opened `auto` overlay
    // and page buttons (including hidePopover) remain interactive, focusable, and light-dismissible.
    let sel_bogus = id(&p, "sel-bogus");
    let card = id(&p, "auto-card");
    let card_btn = id(&p, "card-btn");
    act(&mut p, "showBogus");
    act(&mut p, "showCard");
    assert_eq!(p.surface().map(|s| s.node), Some(sel_bogus));
    assert_eq!(p.alert_roots(), vec![card]);
    assert!(
        p.set_focus(Some(card_btn), t).is_none(),
        "auto overlay beside manual select must be focusable"
    );
    t += 10.;
    click(&mut p, "card-btn", t);
    t += 60.;
    assert_eq!(count(&p, "cardHits"), 1.);
    tap(&mut p, "card-btn");
    assert_eq!(count(&p, "cardHits"), 2.);
    // Outside click on page hidePopover button light-dismisses auto card AND closes manual select.
    let before_hides = count(&p, "hideHits");
    click(&mut p, "hide-btn", t);
    t += 60.;
    assert_eq!(count(&p, "hideHits"), before_hides + 1.);
    assert!(p.alert_roots().is_empty() && p.surface().is_none());

    // Escape closes auto overlay while leaving manual select open; agent tap reaches page hide button.
    act(&mut p, "showBogus");
    act(&mut p, "showCard");
    p.key_down("Escape", t);
    t += 10.;
    p.frame();
    assert!(p.alert_roots().is_empty() && p.surface().map(|s| s.node) == Some(sel_bogus));
    tap(&mut p, "hide-btn");
    assert!(p.surface().is_none());

    // Opening <select popover="bogus"> while an auto shell menu is open keeps the menu open.
    let auto_menu = id(&p, "auto-menu");
    tap(&mut p, "menu-btn");
    assert_eq!(p.surface().map(|s| s.node), Some(auto_menu));
    act(&mut p, "showBogus");
    assert_eq!(
        p.surface().map(|s| s.node),
        Some(auto_menu),
        "opening bogus select popover must not close open auto shell menu"
    );
    assert_eq!(p.alert_roots(), vec![sel_bogus]);
    p.key_down("Escape", t);
    t += 10.;
    p.frame();
    assert!(p.surface().is_none() && p.alert_roots() == vec![sel_bogus]);
    act(&mut p, "hideBogus");
    assert!(p.alert_roots().is_empty());

    // Android (windowed): surface flags and back_layers tracking for
    // <select popover="bogus"> vs <dialog role="alertdialog" closedby="none">.
    let mut w = boot_windowed(source);
    let read_flags = |p: &mut Presenter<()>| {
        p.tell_shell();
        let words = p.take_requests().unwrap_or_default();
        let (mut found, mut at) = (None, 0);
        while at < words.len() {
            let n = words[at + 2] as usize;
            if words[at] == 7 && words[at + 4] != 0 {
                found = Some(words[at + 5]);
            }
            at += 3 + n;
        }
        found.expect("surface request")
    };
    act(&mut w, "showBogus");
    assert_eq!(w.back_layers().window, 0);
    assert_eq!(
        read_flags(&mut w) & 3,
        0,
        "manual select must clear BACK_DISMISSES and OUTSIDE_DISMISSES"
    );
    act(&mut w, "hideBogus");
    act(&mut w, "openNoneAlert");
    let alert_serial = w.surface().unwrap().serial;
    assert_eq!(
        w.back_layers().window,
        alert_serial,
        "closedby=none alert must publish window serial for ModuleOwners tracking"
    );
    assert_eq!(read_flags(&mut w) & 3, 0);

    // Opening the `<select>` option list inline still dismisses on Back.
    act(&mut p, "inlineSelect");
    let sel = id(&p, "sel-bogus");
    click(&mut p, "sel-bogus", t);
    t += 60.;
    assert_eq!(p.select_surface(), Some(sel));
    assert_ne!(p.back_layers().window, 0);
    assert!(p.system_back(t));
    p.frame();
    assert!(p.select_surface().is_none());
}

pub(super) const SELECT_IN_HINT_APP: &str = r##"component App
  state badKind = "bogus"
  state picked = "a"
  state tipHits = 0
  state subHits = 0
  state extraHits = 0
  state manHits = 0
  action choose(v: string)
    picked = v
  action hitTip
    tipHits = tipHits + 1
  action hitSub
    subHits = subHits + 1
  action hitExtra
    extraHits = extraHits + 1
  action hitMan
    manHits = manHits + 1
  action showTip
    showPopover("tip", source="open")
  action showSubtip
    showPopover("subtip", source="tip-btn")
  action showTipAuto
    showPopover("tip-auto", source="tip-btn")
  action showExtra
    showPopover("extra", source="open")
  action showExtraOver
    showPopover("extra-over", source="open")
  action showManOver
    showPopover("man-over")
  action hideManOver
    hidePopover("man-over")
  view
    box position="relative" width="100%" height="100%"
      button "Open" id="open" testId="open" position="absolute" left=10 top=10 width=80 height=30
      select id="page-sel" testId="page-sel" value=picked change=choose position="absolute" left=10 top=260 width=160 height=32
        option "Alpha" value="a" testId="page-opt-a"
        option "Beta" value="b" testId="page-opt-b"
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=10 top=60 width=220 height=130
        select id="in-tip" testId="in-tip" value=picked change=choose width=160 height=32
          option "Alpha" value="a" testId="opt-a"
          option "Beta" value="b" testId="opt-b"
        button "Tip btn" id="tip-btn" testId="tip-btn" press=hitTip width=160 height=80
      view id="subtip" testId="subtip" popover="hint" role="tooltip" position="fixed" left=300 top=10 width=140 height=44
        button "Sub btn" id="subtip-btn" testId="subtip-btn" press=hitSub width=140 height=44
      column id="tip-auto" testId="tip-auto" popover="auto" role="dialog" position="fixed" left=250 top=60 width=200 height=70
        select id="in-auto" testId="in-auto" value=picked change=choose width=160 height=32
          option "Alpha" value="a" testId="auto-opt-a"
          option "Beta" value="b" testId="auto-opt-b"
      view id="extra" testId="extra" popover="hint" role="tooltip" position="fixed" left=300 top=280 width=140 height=44
        button "Extra" id="extra-btn" testId="extra-btn" press=hitExtra width=140 height=44
      view id="extra-over" testId="extra-over" popover="hint" role="tooltip" position="fixed" left=10 top=280 width=180 height=90 background-color="#ff00ff"
        button "ExtraOver" id="extra-over-btn" testId="extra-over-btn" press=hitExtra width=180 height=90 background-color="#ff00ff"
      view id="man-over" testId="man-over" popover=badKind position="fixed" left=10 top=280 width=180 height=90 background-color="#00ff00"
        button "ManOver" id="man-over-btn" testId="man-over-btn" press=hitMan width=180 height=90 background-color="#00ff00"
"##;

#[test]
fn a_select_inside_a_hint_chooses_an_option_and_keeps_the_hint_open() {
    for host in ["overlays", "windowed"] {
        let mut p = if host == "overlays" {
            boot(SELECT_IN_HINT_APP)
        } else {
            boot_windowed(SELECT_IN_HINT_APP)
        };
        let tip = id(&p, "tip");
        let in_tip = id(&p, "in-tip");
        act(&mut p, "showTip");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");

        // Pointer click on second option ("Beta") selects it and keeps `tip` open.
        click(&mut p, "in-tip", 10.);
        assert_eq!(p.select_surface(), Some(in_tip), "{host}");
        let opt_b_rect = p.surface().unwrap().targets[1].rect;
        if host == "overlays" {
            let (left, top, ..) = p.brush.top_surface.as_ref().unwrap().rect;
            let (px, py) = (
                left + opt_b_rect.0 + opt_b_rect.2 / 2.,
                top + opt_b_rect.1 + opt_b_rect.3 / 2.,
            );
            p.pointer_down(px, py, 80.).unwrap();
            p.pointer_up(px, py, 90.).unwrap();
        } else {
            let serial = p.surface().unwrap().serial;
            let (px, py) = (
                opt_b_rect.0 + opt_b_rect.2 / 2.,
                opt_b_rect.1 + opt_b_rect.3 / 2.,
            );
            p.surface_tool(serial, 0, (px, py), 1, 80.);
            p.surface_tool(serial, 1, (px, py), 1, 90.);
        }
        p.run_commands(|| ());
        p.frame();
        assert_eq!(
            p.host.runner().slot("picked"),
            Some(&exact_runner::Value::str("b")),
            "{host}: clicking option inside hint must choose it"
        );
        assert!(
            p.select_surface().is_none() && p.alert_roots() == vec![tip],
            "{host}"
        );

        // Agent `tap` on option ("Alpha") selects it and keeps `tip` open.
        click(&mut p, "in-tip", 150.);
        assert_eq!(p.select_surface(), Some(in_tip), "{host}");
        tap(&mut p, "opt-a");
        assert_eq!(
            p.host.runner().slot("picked"),
            Some(&exact_runner::Value::str("a")),
            "{host}: agent tap on option inside hint must choose it"
        );
        assert!(
            p.select_surface().is_none() && p.alert_roots() == vec![tip],
            "{host}"
        );

        // Windowed Android dismissBack (event::DISMISSED) closes only the select list, not `tip`.
        if host == "windowed" {
            click(&mut p, "in-tip", 220.);
            let serial = p.surface().unwrap().serial;
            p.surface_tool(serial, top::event::DISMISSED, (0., 0.), 0, 290.);
            p.frame();
            assert!(
                p.select_surface().is_none() && p.alert_roots() == vec![tip],
                "DISMISSED on select inside hint must keep enclosing hint open"
            );
        }

        // Select inside an `auto` popover on the Hint stack works the same way.
        act(&mut p, "showTipAuto");
        let tip_auto = id(&p, "tip-auto");
        assert_eq!(p.alert_roots(), vec![tip, tip_auto], "{host}");
        click(&mut p, "in-auto", 320.);
        tap(&mut p, "auto-opt-b");
        assert_eq!(
            p.host.runner().slot("picked"),
            Some(&exact_runner::Value::str("b")),
            "{host}"
        );
        assert_eq!(p.alert_roots(), vec![tip, tip_auto], "{host}");
    }
}

#[test]
fn a_neutral_select_in_a_hint_and_an_option_tap_closing_an_unrelated_hint() {
    if !crate::presenter::control::range_tests::in_neutral_child() {
        return;
    }
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(SELECT_IN_HINT_APP),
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
    let in_tip = id(&p, "in-tip");
    act(&mut p, "showTip");
    click(&mut p, "in-tip", 10.);
    assert_eq!(p.menu, Some(in_tip));
    // Click second row ("Beta") in neutral painted select list inside hint.
    let shown = p.shown_painted_menu().expect("painted menu");
    let (px, py) = p.painted_menu_row_point(&shown, 1).expect("row 1");
    p.pointer_down(px, py, 80.).unwrap();
    p.pointer_up(px, py, 90.).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert_eq!(
        p.host.runner().slot("picked"),
        Some(&exact_runner::Value::str("b"))
    );
    assert!(p.menu.is_none() && p.alert_roots() == vec![tip]);
    // Plain agent tap on first option ("Alpha") keeps enclosing hint open.
    click(&mut p, "in-tip", 150.);
    tap(&mut p, "opt-a");
    assert_eq!(
        p.host.runner().slot("picked"),
        Some(&exact_runner::Value::str("a"))
    );
    assert!(p.menu.is_none() && p.alert_roots() == vec![tip]);
    p.key_down("Escape", 220.);
    p.frame();

    // B ALSO SEEN #2: plain tap on option of page select closes unrelated hint above it.
    click(&mut p, "page-sel", 240.);
    act(&mut p, "showExtra");
    assert!(p.menu == Some(id(&p, "page-sel")) && p.alert_roots() == vec![id(&p, "extra")]);
    tap(&mut p, "page-opt-b");
    assert_eq!(
        p.host.runner().slot("picked"),
        Some(&exact_runner::Value::str("b"))
    );
    assert!(
        p.menu.is_none() && p.alert_roots().is_empty(),
        "plain option tap must close unrelated hint above painted select list"
    );

    // Neutral: tip (1) -> select list (2) covering tip-btn -> subtip (3) elsewhere.
    // Clicking the visible select option over tip-btn must choose the option, not fire tip-btn;
    // p.tap(tip-btn) must be refused as covered, while p.tap(subtip-btn) succeeds.
    act(&mut p, "showTip");
    click(&mut p, "in-tip", 300.);
    act(&mut p, "showSubtip");
    let shown = p.shown_painted_menu().expect("painted menu");
    let (px, py) = p.painted_menu_row_point(&shown, 0).expect("row 0");
    let (bx, by, bw, bh) = p.rect_of(id(&p, "tip-btn")).unwrap();
    assert!(
        px >= bx && px < bx + bw && py >= by && py < by + bh,
        "select option ({px},{py}) must cover tip-btn ({bx},{by},{bw},{bh})"
    );
    assert!(
        p.tap(id(&p, "tip-btn")).is_err(),
        "tip-btn behind select list must remain covered even with subtip open"
    );
    p.pointer_down(px, py, 360.).unwrap();
    p.pointer_up(px, py, 370.).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert_eq!(
        p.host.runner().slot("picked"),
        Some(&exact_runner::Value::str("a"))
    );
    assert_eq!(count(&p, "tipHits"), 0., "covered tip-btn must not fire");
    assert!(p.menu.is_none() && p.alert_roots() == vec![tip]);
    click(&mut p, "in-tip", 400.);
    act(&mut p, "showSubtip");
    tap(&mut p, "subtip-btn");
    assert_eq!(count(&p, "subHits"), 1.);
    assert!(p.menu.is_none() && p.alert_roots() == vec![tip, id(&p, "subtip")]);
    p.key_down("Escape", 460.);
    p.key_down("Escape", 470.);
    p.frame();

    // Neutral: an explicit tap_at(btn, Some((5., 5.))) into a hint above a painted
    // select list (both non-overlapping and overlapping) must press the hint button.
    for (show, btn_tid, expect) in [
        ("showExtra", "extra-btn", 1.),
        ("showExtraOver", "extra-over-btn", 2.),
    ] {
        click(&mut p, "page-sel", 500.);
        act(&mut p, show);
        let btn = id(&p, btn_tid);
        p.tap_at(btn, Some((5., 5.))).unwrap();
        p.run_commands(|| ());
        p.frame();
        assert_eq!(
            count(&p, "extraHits"),
            expect,
            "{show}: explicit-at tap on hint button must press it"
        );
        assert!(p.menu.is_none() && p.alert_roots().len() == 1, "{show}");
        p.key_down("Escape", 560.);
        p.frame();
    }

    // Neutral: a computed "bogus" manual popover opened after a painted select
    // list stays painted below the select list and clicks choose the visible option.
    click(&mut p, "page-sel", 600.);
    act(&mut p, "showManOver");
    let frame = p.frame();
    let shown = p.shown_painted_menu().expect("painted menu");
    let (px, py) = p.painted_menu_row_point(&shown, 1).expect("row 1");
    let color = frame.pixel(px as u32, py as u32).expect("overlap pixel");
    assert!(
        !(color.green() > 200 && color.red() < 40 && color.blue() < 40),
        "neutral painted select list must paint above bogus manual popover, got {color:?}"
    );
    p.pointer_down(px, py, 660.).unwrap();
    p.pointer_up(px, py, 670.).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert_eq!(
        p.host.runner().slot("picked"),
        Some(&exact_runner::Value::str("b"))
    );
    assert_eq!(count(&p, "manHits"), 0.);
    act(&mut p, "hideManOver");
}

#[test]
fn a_covered_invoker_a_nested_hint_toggle_and_a_detached_status_menu() {
    // A shell menu covering page invoker `save`, plus an owned hint with a nested toggleable subtip.
    let source = r#"component App
  state menuHits = 0
  state saveHits = 0
  action hitMenu
    menuHits = menuHits + 1
  action hitSave
    saveHits = saveHits + 1
  action showTip
    showPopover("tip", source="save")
  action showTipFromMenu
    showPopover("tip", source="menu-row")
  action showModalAlert
    showModal("alert-dlg")
  view
    box position="relative" width="100%" height="100%"
      button "Menu" id="menu-btn" testId="menu-btn" popovertarget="menu" position="absolute" left=10 top=10 width=100 height=30
      button "Save" id="save" testId="save" press=hitSave popovertarget="tip" position="absolute" left=10 top=42 width=140 height=60
      button "Alert" id="alert-btn" testId="alert-btn" press=showModalAlert position="absolute" left=140 top=10 width=80 height=30
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Row One" id="menu-row" testId="menu-row" press=hitMenu popovertarget="menu" popovertargetaction="hide"
        button "Row Two" press=hitMenu popovertarget="menu" popovertargetaction="hide"
      dialog id="alert-dlg" testId="alert-dlg" role="alertdialog" aria-label="Confirm"
        text "Proceed?"
        button "Cancel" commandfor="alert-dlg" command="close"
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=300 top=10 width=160 height=60
        button "Toggle sub" id="sub-toggle" testId="sub-toggle" popovertarget="subtip" height=30
      view id="subtip" testId="subtip" popover="hint" role="tooltip" position="fixed" left=300 top=90 width=140 height=40
        text "Sub"
"#;
    let mut p = boot(source);
    let menu = id(&p, "menu");
    let tip = id(&p, "tip");
    let subtip = id(&p, "subtip");

    // The shell menu covers page invoker `save`; hovering and clicking hit the menu row.
    tap(&mut p, "menu-btn");
    act(&mut p, "showTip");
    assert!(p.surface().map(|s| s.node) == Some(menu) && p.alert_roots() == vec![tip]);
    let (ml, mt, ..) = p.brush.top_surface.as_ref().unwrap().rect;
    let row0 = p.surface().unwrap().targets[0].rect;
    let (rx, ry) = (ml + row0.0 + row0.2 / 2., mt + row0.1 + row0.3 / 2.);
    let (sx, sy, sw, sh) = p.rect_of(id(&p, "save")).unwrap();
    assert!(
        rx >= sx && rx < sx + sw && ry >= sy && ry < sy + sh,
        "menu row ({rx},{ry}) must lie over covered page invoker ({sx},{sy},{sw},{sh})"
    );
    p.pointer_move(rx, ry, 10.).unwrap();
    p.frame();
    assert_eq!(
        p.desktop_surface_access().and_then(|(v, _)| v),
        Some(id(&p, "menu-row")),
        "hovering menu row over covered hint invoker must highlight row"
    );
    p.pointer_down(rx, ry, 20.).unwrap();
    p.pointer_up(rx, ry, 30.).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert_eq!(count(&p, "menuHits"), 1., "click must activate menu row");
    assert_eq!(
        count(&p, "saveHits"),
        0.,
        "covered page invoker must not fire"
    );
    assert!(p.surface().is_none() && p.alert_roots().is_empty());

    // A nested hint invoker inside a shell-menu-owned hint toggles the subtip closed cleanly.
    tap(&mut p, "menu-btn");
    act(&mut p, "showTipFromMenu");
    click(&mut p, "sub-toggle", 100.);
    assert_eq!(p.surface().map(|s| s.node), Some(menu));
    assert_eq!(p.alert_roots(), vec![tip, subtip]);
    click(&mut p, "sub-toggle", 180.);
    assert_eq!(p.surface().map(|s| s.node), Some(menu));
    assert_eq!(
        p.alert_roots(),
        vec![tip],
        "second click on invoker inside owned hint must toggle subtip closed, not reopen it"
    );
    tap(&mut p, "sub-toggle");
    assert_eq!(p.alert_roots(), vec![tip, subtip]);
    tap(&mut p, "sub-toggle");
    assert_eq!(p.surface().map(|s| s.node), Some(menu));
    assert_eq!(
        p.alert_roots(),
        vec![tip],
        "agent tap must toggle subtip closed"
    );
    p.key_down("Escape", 250.);
    p.key_down("Escape", 260.);
    p.frame();

    // A sibling hint above a modal shell alert is inert (clicking it light-dismisses
    // without toggling subtip), and pressing alert body or Cancel closes open hints on both hosts.
    for host in ["overlays", "windowed"] {
        let mut p = if host == "overlays" {
            boot(source)
        } else {
            boot_windowed(source)
        };
        let tip = id(&p, "tip");
        let alert = id(&p, "alert-dlg");
        tap(&mut p, "alert-btn");
        assert_eq!(p.surface().map(|s| s.node), Some(alert), "{host}");
        act(&mut p, "showTip");
        assert_eq!(p.alert_roots(), vec![tip], "{host}");
        // Clicking the sibling hint above the modal shell alert light-dismisses it, never toggles subtip.
        click(&mut p, "sub-toggle", 300.);
        assert!(
            p.alert_roots().is_empty() && p.surface().map(|s| s.node) == Some(alert),
            "{host}: sibling hint over modal shell alert is inert and light-dismisses"
        );
        // Pressing inside the alert's body text light-dismisses the hint and keeps the alert open.
        act(&mut p, "showTip");
        let (ax, ay) = (8., 8.);
        if host == "overlays" {
            let (left, top, ..) = p.brush.top_surface.as_ref().unwrap().rect;
            p.pointer_down(left + ax, top + ay, 340.).unwrap();
            p.pointer_up(left + ax, top + ay, 350.).unwrap();
        } else {
            let serial = p.surface().unwrap().serial;
            p.surface_tool(serial, 0, (ax, ay), 1, 340.);
            p.surface_tool(serial, 1, (ax, ay), 1, 350.);
        }
        p.run_commands(|| ());
        p.frame();
        assert!(
            p.alert_roots().is_empty() && p.surface().map(|s| s.node) == Some(alert),
            "{host}: press inside shell alert body must light-dismiss open hint"
        );
        // An agent tap on Cancel closes both the alert and the open hint (no orphan hint).
        act(&mut p, "showTip");
        let cancel = p.surface().unwrap().targets[0].node;
        p.tap(cancel).unwrap();
        p.run_commands(|| ());
        p.frame();
        assert!(
            p.surface().is_none() && p.alert_roots().is_empty(),
            "{host}: tapping shell alert Cancel must close both alert and open hint"
        );
    }

    // A detached status menu's own coordinates must not collide with a main-window hint at (0, 0).
    let tray_src = r#"component App
  state picked = 0
  action onPick
    picked = picked + 1
  action showTip
    showPopover("tip")
  view
    box position="relative" width="100%" height="100%"
      button id="tray" testId="tray" -exact-menu="status" aria-label="App" popovertarget="tray-menu"
        image "symbol:star"
      column id="tray-menu" popover="auto" role="menu" aria-label="App"
        button "Pick" press=onPick
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=0 top=0 width=220 height=120
        button "Main hint" width=220 height=120
"#;
    let mut p = boot(tray_src);
    let tray = id(&p, "tray");
    assert!(p.open_status_menu(tray, (400., 300.), false, false, 10.));
    act(&mut p, "showTip");
    let row = p.surface().unwrap().targets[0].rect;
    let (tx, ty) = (row.0 + row.2 / 2., row.1 + row.3 / 2.);
    p.status_menu_pointer(0, tx, ty, 30.);
    p.status_menu_pointer(1, tx, ty, 40.);
    p.run_commands(|| ());
    p.frame();
    assert_eq!(
        count(&p, "picked"),
        1.,
        "tray menu row click at local coords overlapping main-window hint must choose row"
    );
}

#[test]
fn a_desktop_select_in_a_hint_with_a_subtip_and_the_access_tree_of_tooltips() {
    // Desktop overlays: tip (1) -> select list (2) covering tip-btn -> subtip (3).
    // Hovering and clicking the visible select option over tip-btn must choose the option,
    // not fire tip-btn underneath.
    let mut p = boot(SELECT_IN_HINT_APP);
    let tip = id(&p, "tip");
    let opt_b = id(&p, "opt-b");
    act(&mut p, "showTip");
    click(&mut p, "in-tip", 10.);
    act(&mut p, "showSubtip");
    let (sl, st, ..) = p.brush.top_surface.as_ref().expect("select overlay").rect;
    let row0 = p.surface().unwrap().targets[0].rect;
    let row1 = p.surface().unwrap().targets[1].rect;
    let (rx, ry) = (sl + row1.0 + row1.2 / 2., st + row1.1 + row1.3 / 2.);
    let (bx, by, bw, bh) = p.rect_of(id(&p, "tip-btn")).unwrap();
    assert!(
        rx >= bx && rx < bx + bw && ry >= by && ry < by + bh,
        "desktop select option ({rx},{ry}) must cover tip-btn ({bx},{by},{bw},{bh}); row0={row0:?}"
    );
    p.pointer_move(rx, ry, 50.).unwrap();
    p.frame();
    assert_eq!(
        p.desktop_surface_access().and_then(|(v, _)| v),
        Some(opt_b),
        "hovering select option over covered tip-btn must highlight option"
    );
    p.pointer_down(rx, ry, 60.).unwrap();
    p.pointer_up(rx, ry, 70.).unwrap();
    p.run_commands(|| ());
    p.frame();
    assert_eq!(
        p.host.runner().slot("picked"),
        Some(&exact_runner::Value::str("b"))
    );
    assert_eq!(count(&p, "tipHits"), 0., "covered tip-btn must not fire");
    assert!(p.surface().is_none() && p.alert_roots() == vec![tip]);

    // The desktop accessibility tree (`access_tree`, `reader_access`, `WindowTree`)
    // exposes live hints above an open shell menu with window-relative bounds and focus,
    // while keeping the covered page inert and omitting inert sibling hints over modal alerts.
    let tooltip_src = r#"component App
  state tipHits = 0
  action hitTip
    tipHits = tipHits + 1
  action noop
    tipHits = tipHits
  action showTip
    showPopover("tip", source="menu-row")
  action hideTip
    hidePopover("tip")
  action showAlert
    showModal("alert-dlg")
  view
    box position="relative" width="100%" height="100%"
      button "Open menu" id="open" testId="open" popovertarget="menu" position="absolute" left=40 top=20 width=100 height=30
      button "Covered page" id="page-btn" testId="page-btn" press=noop position="absolute" left=40 top=340 width=120 height=30
      column id="menu" testId="menu" popover="auto" role="menu"
        button "Save item" id="menu-row" testId="menu-row" press=noop popovertarget="menu" popovertargetaction="hide"
      dialog id="alert-dlg" testId="alert-dlg" role="alertdialog" aria-label="Confirm"
        text "Proceed?"
        button "Cancel" commandfor="alert-dlg" command="close"
      view id="tip" testId="tip" popover="hint" role="tooltip" position="fixed" left=260 top=80 width=180 height=70
        text "Save the draft" testId="tip-text"
        button "More info" id="tip-btn" testId="tip-btn" autofocus=true press=hitTip height=30
"#;
    let mut p = boot(tooltip_src);
    tap(&mut p, "open");
    assert!(p.reader_access(1., true).is_some());
    assert!(p.reader_access(1., false).is_none());

    act(&mut p, "showTip");
    // Cache key invalidates when a hint opens beside the shell menu.
    assert!(
        p.reader_access(1., false).is_some(),
        "opening hint beside shell menu must emit updated accessibility statement"
    );
    let (nodes, serial, _) = p.access_tree();
    assert_eq!(serial, p.surface().unwrap().serial);
    assert!(
        nodes.iter().any(|n| n.name == "Save item"),
        "shell menu row must stay in access_tree"
    );
    assert!(
        nodes.iter().any(|n| n.name == "Save the draft"),
        "live tooltip text must appear in access_tree beside shell menu"
    );
    assert!(
        !nodes.iter().any(|n| n.name == "Covered page"),
        "covered page under shell menu must stay omitted from access_tree"
    );
    let tip_btn_access = nodes
        .iter()
        .find(|n| n.name == "More info")
        .expect("tooltip button in access_tree")
        .id;
    assert_eq!(
        p.access_focus(),
        Some(tip_btn_access),
        "access_focus must report autofocused control inside live hint"
    );

    // AccessKit WindowTree applies access_origin() once: tooltip bounds must match viewport rect.
    let mut win_tree = crate::presenter::accesskit::WindowTree::default();
    let (update, changed) = win_tree.update(&mut p, "App", (560., 420.), 1., false, |_| false);
    assert!(changed);
    let tip_text_rect = p.rect_of(id(&p, "tip-text")).unwrap();
    let tip_ak = update
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Save the draft"))
        .expect("tooltip text in AccessKit WindowTree")
        .1
        .bounds()
        .expect("tooltip bounds");
    assert!(
        (tip_ak.x0 - f64::from(tip_text_rect.0)).abs() < 2.
            && (tip_ak.y0 - f64::from(tip_text_rect.1)).abs() < 2.,
        "WindowTree tooltip bounds ({tip_ak:?}) must match viewport rect ({tip_text_rect:?}), not double-offset"
    );

    // Screen reader click on tooltip button activates it while keeping menu & hint consistent.
    assert!(p.access_act(tip_btn_access, access::act::CLICK, 0., 200.));
    p.run_commands(|| ());
    p.frame();
    assert_eq!(count(&p, "tipHits"), 1.);

    act(&mut p, "hideTip");
    assert!(
        p.reader_access(1., false).is_some(),
        "closing hint beside shell menu must emit updated accessibility statement"
    );
    assert!(!p.access_tree().0.iter().any(|n| n.name == "Save the draft"));
    p.key_down("Escape", 220.);
    p.frame();

    // Inert sibling hint over a modal shell alert must NOT appear in access_tree.
    act(&mut p, "showAlert");
    act(&mut p, "showTip");
    assert!(
        !p.access_tree().0.iter().any(|n| n.name == "Save the draft"),
        "inert sibling hint over modal shell alert must stay excluded from access_tree"
    );
}
