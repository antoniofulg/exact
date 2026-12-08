//! LLP 1069.011 on Linux: a native button is a painted button that presses
//! (never toggles), sized as its title in its look's font plus the look's
//! padding, its face never painted as children; `type` refuses it.

use exact_painted::{presenter::PainterChoice, Presenter};

#[test]
fn native_active_colors_replace_only_the_authored_fields() {
    super::pin_font();
    let plan = contract::compile(
        r##"component App
  state count = 0
  action go
    count = count + 1
  view
    column width=400 height=300 background-color="white" align-items="flex-start"
      button appearance="auto" buttonStyle="filled" width=160 height=50 press=go testId="button"
        :active
          background-color = "#ff000080"
          color = "#0000ff"
        text "MMMM"
"##,
    )
    .unwrap();
    let (mut p, error) = Presenter::boot_with(
        &plan.encode(),
        (),
        (400., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let k = p.host().kernel();
    let node = k.node_by_key(k.find_by_test_id("button")[0]).unwrap();
    let id = node.id;
    assert_eq!(node.node_type, exact_kernel::NodeType::Control);
    let frame = node.frame;
    let rest = p.frame();
    let hold = exact_painted::agent::handle(
        &mut p,
        &format!(r#"{{"op":"tap","id":{id},"holdState":"active"}}"#),
    );
    assert!(hold.contains(r#""holdState":"active""#), "{hold}");
    let shown = p.frame();
    let pixel = shown
        .pixel(frame.x as u32 + 10, frame.y as u32 + 10)
        .unwrap();
    assert_eq!([pixel.red(), pixel.green(), pixel.blue()], [255, 127, 127]);
    let corner = shown.pixel(frame.x as u32 + 1, frame.y as u32 + 1).unwrap();
    assert!(
        corner.green() > 240 && corner.blue() > 240,
        "only the native rounded edge covers the corner"
    );
    assert!(
        shown
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| c[2] > 240 && c[0] < 20 && c[1] < 20),
        "the native title shows its active ink"
    );
    let released = exact_painted::agent::handle(
        &mut p,
        &format!(r#"{{"op":"tap","id":{id},"holdState":null}}"#),
    );
    assert!(!released.contains("error"), "{released}");
    assert_eq!(
        p.frame().data(),
        rest.data(),
        "release returns to the native face"
    );
}

#[test]
fn a_native_button_presses_is_sized_and_takes_no_value() {
    super::pin_font();
    let plan = contract::compile(
        r#"component App
  state n = 0
  action go
    n = n + 1
  view
    column align-items="flex-start" press=go testId="row"
      text `pressed ${n}` testId="count"
      button appearance="auto" buttonStyle="filled" press=go testId="filled"
        text "Send"
      button appearance="auto" buttonStyle="filled" press=go testId="wider"
        text "Send this much longer title"
      button appearance="auto" testId="ancestor"
        text "Up"
      button appearance="auto" buttonStyle="filled" press=go disabled=true testId="off"
        text "Off"
"#,
    )
    .unwrap();
    let dir = std::env::temp_dir().join(format!("exact-native-buttons-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (mut p, error) = Presenter::boot_with(
        &plan.encode(),
        (),
        (400., 300.),
        1.,
        dir.clone(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let id = |p: &Presenter<()>, t: &str| {
        let k = p.host().kernel();
        k.node_by_key(k.find_by_test_id(t)[0]).unwrap().id
    };
    let count = |p: &Presenter<()>| {
        let k = p.host().kernel();
        let node = k.node(id(p, "count")).unwrap();
        node.text_runs()
            .iter()
            .map(|r| r.text.to_string())
            .collect::<String>()
    };
    let filled = id(&p, "filled");
    let frame = p.host().kernel().node(filled).unwrap().frame;
    let mut engine = exact_painted::text::TextEngine::new();
    let text = engine.paragraph(
        &exact_painted::paint::text_spec(&exact_kernel::StyleProps::default(), "Send"),
        None,
    );
    assert_eq!(
        (frame.width, frame.height),
        (text.width + 2.0 * 9.0, text.height + 2.0 * 7.0),
        "medium control: 16px host font, 9px horizontal and 7px vertical padding"
    );
    // Measured, not the kernel's 64 × 34 before a host reports a size.
    let wider = p.host().kernel().node(id(&p, "wider")).unwrap().frame;
    assert!(
        wider.width > frame.width + 80.,
        "{wider:?} against {frame:?}: each is its own title's width"
    );
    p.tap(filled).unwrap();
    assert_eq!(count(&p), "pressed 1");
    let ancestor = id(&p, "ancestor");
    p.tap(ancestor).unwrap();
    assert_eq!(
        count(&p),
        "pressed 2",
        "no handler of its own: the ancestor's"
    );
    let off = id(&p, "off");
    let _ = p.tap(off);
    assert_eq!(count(&p), "pressed 2", "disabled");
    assert!(p
        .type_text(filled, "x")
        .unwrap_err()
        .contains("takes a press"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// LLP 1069.011.000 D1: a native button is a button under a tab's role —
/// Enter presses it, as it presses a custom tab.
#[test]
fn a_native_tab_presses_on_enter_as_a_button_does() {
    super::pin_font();
    let plan = contract::compile(
        r#"component App
  state n = 0
  action go
    n = n + 1
  view
    column align-items="flex-start"
      text `pressed ${n}` testId="count"
      row role="tablist" text-transform="uppercase"
        button appearance="auto" role="tab" aria-selected=true press=go testId="tab"
          text "Inbox"
"#,
    )
    .unwrap();
    let dir = std::env::temp_dir().join(format!("exact-native-tabs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (mut p, error) = Presenter::boot_with(
        &plan.encode(),
        (),
        (400., 300.),
        1.,
        dir.clone(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let id = |p: &Presenter<()>, t: &str| {
        let k = p.host().kernel();
        k.node_by_key(k.find_by_test_id(t)[0]).unwrap().id
    };
    let tab = id(&p, "tab");
    p.type_key(tab, "Enter", "Enter", true, false).unwrap();
    // A held key's repeats press it once, as a native `role="button"`'s do.
    p.type_key(tab, "Enter", "Enter", true, true).unwrap();
    p.type_key(tab, "Enter", "Enter", false, false).unwrap();
    // Its face's title is as painted (grok's code review); this host
    // exposes no accessibility tree to name it in (LLP 1080.002 D2).
    let face = p.host().kernel().press_face(tab).and_then(|f| f.title);
    assert_eq!(face.as_deref(), Some("INBOX"));
    let ax = exact_painted::agent::handle(&mut p, r#"{"op":"tree","ax":true}"#);
    assert!(ax.contains(r#""unavailable":true"#), "{ax}");
    let k = p.host().kernel();
    let count = k.node(id(&p, "count")).unwrap();
    let text: String = count
        .text_runs()
        .iter()
        .map(|r| r.text.to_string())
        .collect();
    assert_eq!(text, "pressed 1");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn empty_invoker_targets_still_run_the_press_handler() {
    super::pin_font();
    for attrs in [
        "popovertarget=\"\"",
        "commandfor=\"\" command=\"show-modal\"",
    ] {
        let source = format!(
            r#"component App
  state n = 0
  action go
    n = n + 1
  view
    column
      button "Press" appearance="auto" {attrs} press=go testId="button"
      text `pressed ${{n}}` testId="count"
"#
        );
        let plan = contract::compile(&source).unwrap();
        let (mut p, err) = Presenter::boot_with(
            &plan.encode(),
            (),
            (400., 300.),
            1.,
            std::path::PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(err.is_none(), "{err:?}");
        let k = p.host().kernel();
        let button = k.node_by_key(k.find_by_test_id("button")[0]).unwrap().id;
        p.tap(button).unwrap();
        let k = p.host().kernel();
        let count = k.node_by_key(k.find_by_test_id("count")[0]).unwrap();
        assert_eq!(
            count
                .text_runs()
                .iter()
                .map(|r| r.text.to_string())
                .collect::<String>(),
            "pressed 1",
            "{attrs}"
        );
    }
}

#[test]
fn disabled_buttons_keep_authored_accent_fill() {
    super::pin_font();
    let plan = contract::compile(r##"component App
  view
    column width=400 height=300 background-color="white" align-items="flex-start"
      button "Authored" appearance="auto" buttonStyle="filled" accent-color="#ff0000" disabled=true width=120 height=40 testId="authored"
      button "Default" appearance="auto" buttonStyle="filled" disabled=true width=120 height=40 testId="default"
"##).unwrap();
    let (mut p, err) = Presenter::boot_with(
        &plan.encode(),
        (),
        (400., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(err.is_none(), "{err:?}");
    let sample = |p: &mut Presenter<()>, name: &str| {
        let k = p.host().kernel();
        let f = k.node_by_key(k.find_by_test_id(name)[0]).unwrap().frame;
        let shot = p.frame();
        let c = shot.pixel(f.x as u32 + 60, f.y as u32 + 4).unwrap();
        [c.red(), c.green(), c.blue(), c.alpha()]
    };
    assert_eq!(sample(&mut p, "authored"), [255, 0, 0, 255]);
    assert_ne!(sample(&mut p, "default"), [0, 117, 255, 255]);
}

#[test]
fn native_and_bare_buttons_ring_on_focus_without_a_handler() {
    super::pin_font();
    let plan = contract::compile(r##"component App
  action focusNative
    focus("native")
  action focusBare
    focus("bare")
  action focusOff
    focus("off")
  view
    column width=400 height=300 background-color="white" align-items="flex-start"
      button "Native" id="native" appearance="auto" width=120 height=40 accent-color="#ff0000" testId="native"
      button id="bare" appearance="none" width=120 height=40 accent-color="#ff0000" testId="bare"
        box width="100%" height="100%" background-color="blue"
          text "Bare"
      button "Off" id="off" appearance="none" disabled=true width=120 height=40 testId="off"
      button "Focus native" press=focusNative testId="focusNative"
      button "Focus bare" press=focusBare testId="focusBare"
      button "Focus disabled" press=focusOff testId="focusOff"
"##).unwrap();
    let (mut p, err) = Presenter::boot_with(
        &plan.encode(),
        (),
        (400., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(err.is_none(), "{err:?}");
    let sample = |p: &mut Presenter<()>, name: &str| {
        let k = p.host().kernel();
        let f = k.node_by_key(k.find_by_test_id(name)[0]).unwrap().frame;
        let shot = p.frame();
        let c = shot.pixel(f.x as u32 + 60, f.y as u32).unwrap();
        [c.red(), c.green(), c.blue(), c.alpha()]
    };
    // A focus a press's action moves shows no ring, as Chrome's
    // `:focus-visible` has it for `focus()` after a click; a key then shows it.
    let focus = |p: &mut Presenter<()>, action: &str| {
        let k = p.host().kernel();
        let id = k.node_by_key(k.find_by_test_id(action)[0]).unwrap().id;
        p.tap(id).unwrap();
        p.run_commands(<()>::default);
        let focused = p.focus().unwrap();
        p.type_key(focused, "KeyX", "x", true, false).unwrap();
        p.type_key(focused, "KeyX", "x", false, false).unwrap();
    };
    let k = p.host().kernel();
    let native = k
        .node_by_key(k.find_by_test_id("focusNative")[0])
        .unwrap()
        .id;
    p.tap(native).unwrap();
    p.run_commands(<()>::default);
    assert_ne!(
        sample(&mut p, "native"),
        [255, 0, 0, 255],
        "no ring after a press"
    );
    for dark in [false, true] {
        p.set_system_scheme(dark);
        focus(&mut p, "focusNative");
        assert_eq!(sample(&mut p, "native"), [255, 0, 0, 255]);
        focus(&mut p, "focusBare");
        assert_eq!(sample(&mut p, "bare"), [255, 0, 0, 255]);
        assert_ne!(
            sample(&mut p, "native"),
            [255, 0, 0, 255],
            "old ring cleared"
        );
        focus(&mut p, "focusOff");
        assert_eq!(sample(&mut p, "off"), [255; 4], "disabled never rings");
    }
}

/// LLP 1104 D6 (amended 2026-11-05): `outline="none"` takes the ring off a
/// keyboard-focused button, native or bare, as CSS's does; the focus stays.
/// The same buttons without it ring.
#[test]
fn outline_none_paints_no_ring_on_a_focused_button() {
    super::pin_font();
    for quiet in [false, true] {
        let outline = if quiet { " outline=\"none\"" } else { "" };
        let plan = contract::compile(&format!(r##"component App
  action focusIt(to: string)
    focus(to)
  view
    column width=400 height=300 background-color="white" align-items="flex-start"
      button "Native" id="native" appearance="auto"{outline} width=120 height=40 accent-color="#ff0000" testId="native"
      button id="bare" appearance="none"{outline} width=120 height=40 accent-color="#ff0000" testId="bare"
        box width="100%" height="100%" background-color="blue"
          text "Bare"
      button "Focus native" press=focusIt("native") testId="focusNative"
      button "Focus bare" press=focusIt("bare") testId="focusBare"
"##)).unwrap();
        let (mut p, err) = Presenter::boot_with(
            &plan.encode(),
            (),
            (400., 300.),
            1.,
            std::path::PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(err.is_none(), "{err:?}");
        let id = |p: &Presenter<()>, name: &str| {
            let k = p.host().kernel();
            k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
        };
        // The accent anywhere on the box's top edge, where a ring is.
        let ringed = |p: &mut Presenter<()>, name: &str| {
            let f = p.host().kernel().node(id(p, name)).unwrap().frame;
            let shot = p.frame();
            (0..f.width as u32).any(|x| {
                (0..3).any(|y| {
                    shot.pixel(f.x as u32 + x, f.y as u32 + y)
                        .is_some_and(|c| [c.red(), c.green(), c.blue()] == [255, 0, 0])
                })
            })
        };
        for (action, name) in [("focusNative", "native"), ("focusBare", "bare")] {
            p.tap(id(&p, action)).unwrap();
            p.run_commands(<()>::default);
            let focused = p.focus().unwrap();
            assert_eq!(focused, id(&p, name), "{name} takes the focus");
            p.type_key(focused, "KeyX", "x", true, false).unwrap();
            p.type_key(focused, "KeyX", "x", false, false).unwrap();
            assert_eq!(ringed(&mut p, name), !quiet, "{name}, outline none {quiet}");
        }
    }
}

#[test]
fn scripted_focus_reveals_an_offscreen_button() {
    super::pin_font();
    let present = |p: &mut Presenter<()>| {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "android"))]
        {
            let frame = p.display_frame().unwrap();
            assert!(p.display_complete(&frame));
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "android")))]
        p.frame();
    };
    for initial in ["true", "false"] {
        let source = format!(
            r#"component App
  state listed = {initial}
  action jump
    listed = true
    focus("last")
  view
    column width=360 height=250
      button "Focus last" testId="jump" press=jump
      column testId="port" width=260 height=110 overflow-y="auto"
        box height=280 flex-shrink=0
        if listed
          button "Last row" id="last" testId="last" height=36 flex-shrink=0
"#
        );
        let plan = contract::compile(&source).unwrap();
        let (mut p, error) = Presenter::boot_with(
            &plan.encode(),
            (),
            (360., 250.),
            1.,
            Default::default(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none());
        let id = |p: &Presenter<()>, name| {
            let kernel = p.host().kernel();
            kernel
                .node_by_key(kernel.find_by_test_id(name)[0])
                .unwrap()
                .id
        };
        present(&mut p);
        let (jump, port) = (id(&p, "jump"), id(&p, "port"));
        assert_eq!(p.scroll_of(port).1, 0.);
        p.tap(jump).unwrap();
        p.run_commands(<()>::default);
        assert_eq!(p.focus(), Some(id(&p, "last")));
        present(&mut p);
        assert_eq!(p.scroll_of(port).1, 206., "listed at launch: {initial}");
    }
}

/// One frame, through the display path where this OS has one.
fn present(p: &mut Presenter<()>) {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "android"))]
    {
        let frame = p.display_frame().unwrap();
        assert!(p.display_complete(&frame));
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "android")))]
    p.frame();
}

/// `selectText` takes no focus option: a second argument leaves its reveal
/// as `selectText(id)` has it (expo/exact#2782).
#[test]
fn select_text_reveals_an_offscreen_field_whatever_follows_its_id() {
    super::pin_font();
    let revealed = |call: &str| {
        let plan = contract::compile(&format!(
            r#"component App
  action pick
    {call}
  view
    column width=360 height=250
      button "Select last" testId="pick" press=pick
      column testId="port" width=260 height=110 overflow-y="auto"
        box height=280 flex-shrink=0
        input id="last" testId="last" value="word" height=36 flex-shrink=0
"#
        ))
        .unwrap();
        let (mut p, error) = Presenter::boot_with(
            &plan.encode(),
            (),
            (360., 250.),
            1.,
            Default::default(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none());
        let id = |p: &Presenter<()>, name| {
            let kernel = p.host().kernel();
            kernel
                .node_by_key(kernel.find_by_test_id(name)[0])
                .unwrap()
                .id
        };
        present(&mut p);
        let (pick, port, last) = (id(&p, "pick"), id(&p, "port"), id(&p, "last"));
        p.tap(pick).unwrap();
        p.run_commands(<()>::default);
        assert_eq!(p.focus(), Some(last), "{call}");
        present(&mut p);
        p.scroll_of(port)
    };
    let plain = revealed(r#"selectText("last")"#);
    assert!(plain.1 > 0., "{plain:?}");
    assert_eq!(revealed(r#"selectText("last", true)"#), plain);
}

#[test]
fn focus_prevent_scroll_skips_ancestor_and_page_reveal_while_keeping_caret_and_keyboard_inset() {
    super::pin_font();
    let source = r#"component App
  state quiet = true
  state text = "01234567890123456789012345678901234567890123456789"
  action stay
    focus("field", preventScroll=quiet)
  action stayButton
    focus("farBtn", preventScroll=true)
  action stayLower
    focus("lower", preventScroll=true)
  action allowLower
    focus("lower", preventScroll=false)
  action allow
    focus("field", preventScroll=false)
  action plain
    focus("field")
  action unfocus
    blur()
  view
    column width=360
      row height=30
        button "Stay" testId="stay" press=stay height=30 width=50
        button "StayBtn" testId="stayBtn" press=stayButton height=30 width=50
        button "StayLow" testId="stayLower" press=stayLower height=30 width=50
        button "AllowLow" testId="allowLower" press=allowLower height=30 width=50
        button "Allow" testId="allow" press=allow height=30 width=50
        button "Plain" testId="plain" press=plain height=30 width=50
        button "Blur" testId="unfocus" press=unfocus height=30 width=50
      box height=150 flex-shrink=0
      input id="lower" testId="lower" value="" width=120 height=36 flex-shrink=0
      box height=1200 flex-shrink=0
      column testId="port" width=260 height=110 overflow-y="auto"
        box height=1200 flex-shrink=0
        input id="field" testId="field" value=text width=120 height=36 flex-shrink=0
        button "Far" id="farBtn" testId="farBtn" height=36 flex-shrink=0
"#;
    let plan = contract::compile(source).unwrap();
    let (mut p, error) = Presenter::boot_with(
        &plan.encode(),
        (),
        (360., 250.),
        1.,
        Default::default(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none());
    let window = |keyboard: f32| exact_painted::presenter::Window {
        size: (360., 250.),
        keyboard: [0., 0., keyboard, 0.],
        ..Default::default()
    };
    assert!(p.set_window(window(0.)).is_none());
    let id = |p: &Presenter<()>, name| {
        let kernel = p.host().kernel();
        kernel
            .node_by_key(kernel.find_by_test_id(name)[0])
            .unwrap()
            .id
    };
    present(&mut p);
    let (
        stay,
        stay_btn,
        stay_lower,
        allow_lower,
        allow,
        plain,
        unfocus,
        port,
        field,
        far_btn,
        lower,
    ) = (
        id(&p, "stay"),
        id(&p, "stayBtn"),
        id(&p, "stayLower"),
        id(&p, "allowLower"),
        id(&p, "allow"),
        id(&p, "plain"),
        id(&p, "unfocus"),
        id(&p, "port"),
        id(&p, "field"),
        id(&p, "farBtn"),
        id(&p, "lower"),
    );

    // Focusing an offscreen button or input with preventScroll=true keeps both offsets at 0 across frames.
    for (trigger, target) in [(stay_btn, far_btn), (stay, field)] {
        p.tap(trigger).unwrap();
        p.run_commands(<()>::default);
        assert_eq!(p.focus(), Some(target));
        assert_eq!(p.scroll_of(port), (0., 0.), "immediately after command");
        assert_eq!(p.page(), (0., 0.), "immediately after command");
        for frame in 0..3 {
            present(&mut p);
            assert_eq!(p.scroll_of(port), (0., 0.), "frame {frame} scroller");
            assert_eq!(p.page(), (0., 0.), "frame {frame} page");
        }
    }
    // The field's own horizontal caret scroll still runs.
    assert!(
        p.scroll_of(field).0 > 0.,
        "field scrolled its own caret: {:?}",
        p.scroll_of(field)
    );

    // Software keyboard avoidance still raises a field covered when the keyboard opens.
    p.tap(stay_lower).unwrap();
    p.run_commands(<()>::default);
    assert_eq!(p.focus(), Some(lower));
    assert_eq!(p.page(), (0., 0.));
    assert!(p.set_window(window(120.)).is_none());
    present(&mut p);
    assert!(
        p.page().1 > 0.,
        "visible field rises above keyboard inset: {:?}",
        p.page()
    );

    // With the keyboard already open, `preventScroll=true` skips focus reveal even for a
    // field sitting behind the keyboard (matching iOS and web), while `false` reveals it.
    p.scroll_to(0, (0., 0.));
    p.tap(unfocus).unwrap();
    p.run_commands(<()>::default);
    present(&mut p);
    p.tap(stay_lower).unwrap();
    p.run_commands(<()>::default);
    assert_eq!(p.focus(), Some(lower));
    for frame in 0..3 {
        present(&mut p);
        assert_eq!(p.page(), (0., 0.), "open-keyboard frame {frame} page");
    }
    p.tap(unfocus).unwrap();
    p.run_commands(<()>::default);
    present(&mut p);
    p.tap(allow_lower).unwrap();
    p.run_commands(<()>::default);
    present(&mut p);
    assert_eq!(p.focus(), Some(lower));
    assert!(
        p.page().1 > 0.,
        "preventScroll=false reveals field under open keyboard: {:?}",
        p.page()
    );

    assert!(p.set_window(window(0.)).is_none());
    p.scroll_to(0, (0., 0.));
    present(&mut p);

    // preventScroll=false and omitted preventScroll reveal both ancestor scroller and page identically.
    p.tap(unfocus).unwrap();
    p.run_commands(<()>::default);
    present(&mut p);
    p.tap(allow).unwrap();
    p.run_commands(<()>::default);
    present(&mut p);
    assert_eq!(p.focus(), Some(field));
    let revealed_port = p.scroll_of(port);
    let revealed_page = p.page();
    assert!(revealed_port.1 > 1000., "port={revealed_port:?}");
    assert!(revealed_page.1 > 1000., "page={revealed_page:?}");

    p.scroll_to(port, (0., 0.));
    p.scroll_to(0, (0., 0.));
    present(&mut p);
    p.tap(unfocus).unwrap();
    p.run_commands(<()>::default);
    present(&mut p);
    p.tap(plain).unwrap();
    p.run_commands(<()>::default);
    present(&mut p);
    assert_eq!(p.focus(), Some(field));
    assert_eq!(p.scroll_of(port), revealed_port);
    assert_eq!(p.page(), revealed_page);
}
