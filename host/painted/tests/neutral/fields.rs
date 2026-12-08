use super::{id, pixel, PainterChoice, Presenter};
use exact_painted::presenter::PointerKind;

pub(super) fn appearance_none_keeps_values() {
    for (tag, value, child) in [
        ("select", "Pear", "        option \"Pear\"\n"),
        ("input type=\"date\"", "2026-11-04", ""),
    ] {
        let source = format!(
            r##"component App
  view
    column width=300 height=100 background-color="#ffffff" color="#cc0000" line-height="32px"
      {tag} value="{value}" appearance="none" width=180 height=32 padding=0 border-width=0 testId="field"
{child}      text "{value}" width=180 height=32 testId="reference"
"##
        );
        let plan = contract::compile(&source).unwrap();
        let (mut p, error) = Presenter::boot_with(
            &plan.encode(),
            (),
            (300., 100.),
            1.,
            std::path::PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        let field = super::text_pixels(&mut p, "field");
        let reference = super::text_pixels(&mut p, "reference");
        assert!(reference.iter().any(|c| c[1] < 200));
        assert!(
            field == reference,
            "{tag}: no appearance keeps the value's text"
        );
    }
}

pub(super) fn focus_changes_during_flow_damage() {
    let mut failures = Vec::new();
    for scheme in ["light", "dark"] {
        for kind in ["select", "date", "time", "datetime-local"] {
            let tag = if kind == "select" {
                "select".to_string()
            } else {
                format!("input type=\"{kind}\"")
            };
            let child = if kind == "select" {
                "        option \"One\"\n"
            } else {
                ""
            };
            let source = format!(
                r##"component App
  state offset = 100
  action move(k: string)
    offset = offset + 5
    if k == "f"
      focus("field")
    if k == "n"
      focus("after")
  view
    column width=400 height=360 padding=20 gap=10 align-items="flex-start"
      {tag} id="field" testId="field" width=160 height=40 accent-color="#008800" key=move
{child}      button "After" id="after" testId="after" key=move
      view width=300 height=200 overflow="hidden"
        text "one two three four five six seven eight nine ten one two three four five six seven eight nine ten" width=300 height=200 testId="para"
        view position="absolute" left=offset top=0 width=80 height=60 wrap-flow="both"
"##
            );
            let plan = contract::compile(&source).unwrap();
            let (mut p, error) = Presenter::boot_with(
                &plan.encode(),
                (),
                (440.0, 400.0),
                1.0,
                std::path::PathBuf::new(),
                PainterChoice::Cpu,
            )
            .unwrap();
            assert!(error.is_none(), "{error:?}");
            p.set_system_scheme(scheme == "dark");
            let field = id(&p, "field");
            let before = p.frame();
            let unfocused = before.pixel(100, 21).unwrap();
            assert!(!p.paragraph(id(&p, "para")).unwrap().fragments().is_empty());
            key(&mut p, "after", "m");
            p.frame();
            assert!(
                !p.damage_rects().is_empty(),
                "{scheme} {kind}: flow-only damage"
            );
            for (target, command, focused) in [("after", "f", true), ("field", "n", false)] {
                key(&mut p, target, command);
                p.run_commands(<()>::default);
                assert_eq!(p.focus() == Some(field), focused);
                // Read the first frame: another paint would clear the flow damage
                // and hide a stale or missing ring behind a full repaint.
                let frame = p.frame();
                let expected = if focused {
                    [0, 136, 0]
                } else {
                    [unfocused.red(), unfocused.green(), unfocused.blue()]
                };
                let c = frame.pixel(100, 21).unwrap();
                let actual = [c.red(), c.green(), c.blue()];
                if actual != expected || !p.damage_rects().is_empty() {
                    failures.push(format!("{scheme} {kind}, focused={focused}: ring {actual:?} != {expected:?}, damage {:?}", p.damage_rects()));
                }
                // Establish the correct previous frame for the next transition.
                p.frame();
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub(super) fn select_and_date_focus() {
    let mut failures = Vec::new();
    for scheme in ["light", "dark"] {
        for kind in ["select", "date", "time", "datetime-local"] {
            for bare in [false, true] {
                let tag = if kind == "select" {
                    "select".to_string()
                } else {
                    format!("input type=\"{kind}\"")
                };
                let child = if kind == "select" {
                    "        option \"One\" value=\"one\"\n"
                } else {
                    ""
                };
                let appearance = if bare { "none" } else { "auto" };
                let source = format!(
                    r##"component App
  state invalid = false
  state disabled = false
  action change(k: string)
    if k == "v"
      invalid = !invalid
  action focusField
    focus("field")
  action disable
    disabled = true
  view
    column width=300 height=280 padding=20 gap=10 align-items="flex-start" color-scheme="{scheme}" background-color="#204060"
      button "Before" testId="before"
      {tag} id="field" testId="field" width=160 height=40 appearance="{appearance}" accent-color="#008800" aria-invalid=(invalid ? "true" : "false") disabled=disabled key=change
{child}      button "Focus" press=focusField testId="focus"
      button "Disable" press=disable testId="disable"
      row width=20 height=20 background-color="-exact-system-red" testId="red"
"##
                );
                let plan = contract::compile(&source).unwrap();
                let (mut p, error) = Presenter::boot_with(
                    &plan.encode(),
                    (),
                    (300.0, 280.0),
                    1.0,
                    std::path::PathBuf::new(),
                    PainterChoice::Cpu,
                )
                .unwrap();
                let _roles = p.host().runner().bind_roles();
                assert!(error.is_none(), "{error:?}");
                let field = id(&p, "field");
                // The neutral border occupies pixel 0; a ring also paints pixel 1.
                let unfocused = pixel(&mut p, "field", 80.0, 1.0);
                let red = pixel(&mut p, "red", 10.0, 10.0);
                let context = format!("{scheme} {kind} appearance={appearance}");
                for programmatic in [false, true] {
                    focus(&mut p, programmatic);
                    for (step, invalid) in [false, true, false].into_iter().enumerate() {
                        assert_eq!(p.focus(), Some(field), "{context}");
                        // A native field a press's action focuses shows no ring until
                        // a key, as Chrome's `:focus-visible` has it for `focus()`.
                        let expected = if !bare && programmatic && step == 0 {
                            unfocused
                        } else if invalid && !bare {
                            red
                        } else {
                            [0, 136, 0]
                        };
                        let actual = pixel(&mut p, "field", 80.0, 1.0);
                        if actual != expected {
                            failures.push(format!("{context}, programmatic={programmatic}, invalid={invalid}: {actual:?} != {expected:?}"));
                        }
                        key(&mut p, "field", "Tab");
                        assert_ne!(p.focus(), Some(field), "{context}: blur");
                        assert_eq!(
                            pixel(&mut p, "field", 80.0, 1.0),
                            unfocused,
                            "{context}: blur, invalid={invalid}"
                        );
                        focus(&mut p, programmatic);
                        if step < 2 {
                            key(&mut p, "field", "v");
                        }
                    }
                }
                for pointer in [PointerKind::Touch, PointerKind::Mouse] {
                    p.set_pointer_kind(pointer);
                    let (x, y, w, h) = p.rect_of(field).unwrap();
                    p.press_at(x + w / 2.0, y + h / 2.0, 0.0);
                    assert_eq!(p.focus(), Some(field), "{context}: {pointer:?}");
                    // A native field's press focus shows no ring, by finger or mouse, as
                    // WinUI's ComboBox and DatePicker and GTK's drop-down have
                    // it (LLP 1115.004 D9.2); Chrome rings a clicked select.
                    let expected = if bare { [0, 136, 0] } else { unfocused };
                    let actual = pixel(&mut p, "field", 80.0, 1.0);
                    if actual != expected {
                        failures.push(format!(
                            "{context}, {pointer:?}: {actual:?} != {expected:?}"
                        ));
                    }
                    if kind == "select" {
                        p.press_at(0.0, 0.0, 0.0);
                    }
                }
                p.tap(id(&p, "disable")).unwrap();
                p.tap(id(&p, "focus")).unwrap();
                p.run_commands(<()>::default);
                assert_ne!(p.focus(), Some(field), "{context}: disabled focus refused");
                let disabled = pixel(&mut p, "field", 80.0, 1.0);
                key(&mut p, "before", "Tab");
                assert_ne!(p.focus(), Some(field), "{context}: disabled Tab skipped");
                assert_eq!(pixel(&mut p, "field", 80.0, 1.0), disabled);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn focus(p: &mut Presenter<()>, programmatic: bool) {
    if programmatic {
        p.tap(id(p, "focus")).unwrap();
        p.run_commands(<()>::default);
    } else {
        key(p, "before", "Tab");
    }
}

fn key(p: &mut Presenter<()>, target: &str, key: &str) {
    let target = id(p, target);
    p.type_key(target, key, key, true, false).unwrap();
    p.type_key(target, key, key, false, false).unwrap();
}

pub(super) fn bare_size_and_empty_date_regressions() {
    let mut failures = Vec::new();
    for kind in ["date", "time", "datetime-local"] {
        let source = format!(
            r##"component App
  state bare = false
  action toggle
    bare = !bare
  view
    column width=300 height=300 align-items="flex-start"
      input type="{kind}" appearance=(bare ? "none" : "auto") testId="field"
      input type="{kind}" testId="reference"
      button "Toggle" press=toggle testId="toggle"
"##
        );
        let (mut p, error) = Presenter::boot_with(
            &contract::compile(&source).unwrap().encode(),
            (),
            (300., 300.),
            1.,
            Default::default(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        let field = id(&p, "field");
        let original = super::size(&mut p, "reference");
        assert_eq!(super::size(&mut p, "field"), original);
        for _ in 0..2 {
            p.tap(id(&p, "toggle")).unwrap();
            p.frame();
            assert_eq!(id(&p, "field"), field, "same control");
        }
        let restored = super::size(&mut p, "field");
        if restored != original {
            failures.push(format!(
                "{kind}: restored {restored:?}, native {original:?}"
            ));
        }
        for hint in ["", "Add a date"] {
            let source = format!(
                r##"component App
  view
    column width=300 height=100 background-color="#ffffff" color="#cc0000" line-height="32px"
      input type="{kind}" appearance="none" placeholder="{hint}" width=180 height=32 padding=0 border-width=0 testId="field"
      input appearance="none" placeholder="{hint}" width=180 height=32 padding=0 border-width=0 testId="reference"
"##
            );
            let (mut p, error) = Presenter::boot_with(
                &contract::compile(&source).unwrap().encode(),
                (),
                (300., 100.),
                1.,
                Default::default(),
                PainterChoice::Cpu,
            )
            .unwrap();
            assert!(error.is_none(), "{error:?}");
            if super::text_pixels(&mut p, "field") != super::text_pixels(&mut p, "reference") {
                failures.push(format!(
                    "empty {kind}, hint={hint:?}: differs from bare text"
                ));
            }
        }
    }
    for populated in [false, true] {
        let source = format!(
            r##"component App
  state populated = {populated}
  action clear
    populated = false
  view
    column width=300 height=160 align-items="flex-start" line-height="24px"
      select appearance="none" testId="field"
        if populated
          option "A wide option"
      button "Clear" press=clear testId="clear"
"##
        );
        let (mut p, error) = Presenter::boot_with(
            &contract::compile(&source).unwrap().encode(),
            (),
            (300., 160.),
            1.,
            Default::default(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        p.frame();
        if populated {
            p.tap(id(&p, "clear")).unwrap();
        }
        let size = super::size(&mut p, "field");
        let logs = exact_runner::agent::logs(p.host().runner(), 0);
        if logs.contains("InvalidIntrinsicSize") {
            failures.push(format!(
                "empty select, initially populated={populated}: InvalidIntrinsicSize"
            ));
        }
        if size != (1., 24.) {
            failures.push(format!(
                "empty select, initially populated={populated}: {size:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("; "));
}

/// LLP 1069.011.001 D8 (#3641): under the neutral look, `-exact-control-size`
/// scales native `select` and single-line `input` controls via `rem` (0.875 /
/// 1.0 / 1.125 matching Web Neutral), works inside LLP 1139 `part="control"`,
/// overrides a grouped row's implied body font while yielding to authored
/// `font-size`, tracks `setRootFontSize`, and restores on clear.
pub(super) fn control_size_scales_neutral_select_and_inputs() {
    use exact_kernel::StyleId;
    let source = r##"style Compact
  -exact-control-size = "small"
component App
  state dense = true
  action toggle
    dense = !dense
  action bigRoot
    setRootFontSize(20)
  view
    column width=420 height=900 align-items="flex-start" gap=6 font-size=22
      SelectRow(id="sel-mini", size="mini")
      SelectRow(id="sel-small", size="small")
      SelectRow(id="sel-medium", size="medium")
      SelectRow(id="sel-large", size="large")
      input value="Ada" -exact-control-size="mini" testId="in-mini"
      input value="Ada" -exact-control-size="small" testId="in-small"
      input value="Ada" -exact-control-size="medium" testId="in-medium"
      input value="Ada" -exact-control-size="large" testId="in-large"
      input value="Ada" -exact-control-size="small" font-size=24 testId="in-authored"
      input value="Ada" -exact-control-size="small" font-size="1em" padding-left="1em" testId="in-em"
      select -exact-control-size="small" font-size="1em" padding-left="1em" testId="sel-em" aria-label="Em"
        option "Alpha"
      input value="Ada" class=(dense ? Compact : none) testId="in-dyn"
      input type="checkbox" -exact-control-size="small" testId="cb-small"
      input type="checkbox" -exact-control-size="large" testId="cb-large"
      input type="checkbox" switch -exact-control-size="small" testId="sw-small"
      input type="checkbox" switch -exact-control-size="large" testId="sw-large"
      input type="radio" -exact-control-size="small" testId="ra-small"
      input type="radio" -exact-control-size="large" testId="ra-large"
      input type="range" value=50 -exact-control-size="small" width=160 testId="rg-small"
      input type="range" value=50 -exact-control-size="large" width=160 testId="rg-large"
      input type="date" -exact-control-size="small" testId="dt-small"
      input type="date" -exact-control-size="large" testId="dt-large"
      input type="file" id="f1" -exact-control-size="small" testId="fl-small"
      input type="file" id="f2" -exact-control-size="large" testId="fl-large"
      list appearance="auto" listStyle="inset-grouped" width=360
        section
          row
            text "Grouped"
            select -exact-control-size="small" testId="grp-sel" aria-label="Grouped"
              option "Alpha"
            input value="Hi" -exact-control-size="small" testId="grp-in"
      button "Toggle" press=toggle testId="toggle"
      button "BigRoot" press=bigRoot testId="big-root"
component SelectRow
  props
    id: string
    size: string
  parts
    control: control
  view
    row align-items="center" gap=8
      text "Choice"
      select part="control" testId=id -exact-control-size=size aria-label="Choice"
        option "Option One" value="one"
"##;
    let plan = contract::compile(source).unwrap();
    let (mut p, error) = Presenter::boot_with(
        &plan.encode(),
        (),
        (420.0, 900.0),
        1.0,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    let _roles = p.host().runner().bind_roles();
    assert!(error.is_none(), "{error:?}");
    p.frame();

    let font = |p: &Presenter<()>, name: &str| {
        p.host()
            .kernel()
            .node(id(p, name))
            .unwrap()
            .computed_row(StyleId::FontSize, |s| s.font_size)
    };
    // Exact rem parity with Web Neutral (independent of ancestor font-size=22).
    assert_eq!(font(&p, "sel-mini"), 14.0);
    assert_eq!(font(&p, "sel-small"), 14.0);
    assert_eq!(font(&p, "sel-medium"), 16.0);
    assert_eq!(font(&p, "sel-large"), 18.0);
    assert_eq!(font(&p, "in-mini"), 14.0);
    assert_eq!(font(&p, "in-small"), 14.0);
    assert_eq!(font(&p, "in-medium"), 16.0);
    assert_eq!(font(&p, "in-large"), 18.0);
    // Authored font-size wins (including relative `1em` against the 22px parent);
    // grouped-row implied body font yields.
    assert_eq!(font(&p, "in-authored"), 24.0);
    assert_eq!(font(&p, "in-em"), 22.0);
    assert_eq!(font(&p, "sel-em"), 22.0);
    for name in ["in-em", "sel-em"] {
        assert_eq!(
            p.host()
                .kernel()
                .node(id(&p, name))
                .unwrap()
                .style
                .padding_left,
            exact_kernel::Dimension::Points(22.0),
            "{name}: 1em padding reads resolved authored font"
        );
    }
    assert_eq!(font(&p, "grp-sel"), 14.0);
    assert_eq!(font(&p, "grp-in"), 14.0);

    // Heights scale strictly small < medium < large across all control kinds.
    assert!(super::size(&mut p, "sel-small").1 < super::size(&mut p, "sel-medium").1);
    assert!(super::size(&mut p, "sel-medium").1 < super::size(&mut p, "sel-large").1);
    assert!(super::size(&mut p, "in-small").1 < super::size(&mut p, "in-medium").1);
    assert!(super::size(&mut p, "in-medium").1 < super::size(&mut p, "in-large").1);
    for (small, large) in [
        ("cb-small", "cb-large"),
        ("sw-small", "sw-large"),
        ("ra-small", "ra-large"),
        ("rg-small", "rg-large"),
        ("dt-small", "dt-large"),
        ("fl-small", "fl-large"),
    ] {
        assert!(
            super::size(&mut p, small).1 < super::size(&mut p, large).1,
            "{small} {:?} vs {large} {:?}",
            super::size(&mut p, small),
            super::size(&mut p, large)
        );
    }

    // Dynamic clear restores ancestor inherited font-size (22).
    assert_eq!(font(&p, "in-dyn"), 14.0);
    let dyn_small_h = super::size(&mut p, "in-dyn").1;
    p.tap(id(&p, "toggle")).unwrap();
    p.frame();
    assert_eq!(font(&p, "in-dyn"), 22.0);
    assert!(super::size(&mut p, "in-dyn").1 > dyn_small_h);

    // Host text scaling (Windows 150% text scale) keeps Neutral root-relative
    // rem sizing (21 / 24 / 27 px at 24 px root, never Material's 0.75 = 18 px),
    // returns cleanly at 1.0x, and preserves subsequent setRootFontSize scaling.
    assert_eq!(p.set_text_scale(1.5), None);
    p.frame();
    assert_eq!(font(&p, "sel-mini"), 21.0);
    assert_eq!(font(&p, "sel-small"), 21.0);
    assert_eq!(font(&p, "sel-medium"), 24.0);
    assert_eq!(font(&p, "sel-large"), 27.0);
    assert_eq!(font(&p, "in-mini"), 21.0);
    assert_eq!(font(&p, "in-small"), 21.0);
    assert_eq!(font(&p, "in-medium"), 24.0);
    assert_eq!(font(&p, "in-large"), 27.0);
    assert_eq!(p.set_text_scale(1.0), None);
    p.frame();
    assert_eq!(font(&p, "sel-mini"), 14.0);
    assert_eq!(font(&p, "in-mini"), 14.0);

    // setRootFontSize(20) scales Neutral rem controls proportionally (17.5 / 20 / 22.5).
    let sel_small_before = super::size(&mut p, "sel-small").1;
    p.tap(id(&p, "big-root")).unwrap();
    p.run_commands(<()>::default);
    p.frame();
    assert_eq!(font(&p, "sel-mini"), 17.5);
    assert_eq!(font(&p, "sel-small"), 17.5);
    assert_eq!(font(&p, "sel-medium"), 20.0);
    assert_eq!(font(&p, "sel-large"), 22.5);
    assert_eq!(font(&p, "in-mini"), 17.5);
    assert_eq!(font(&p, "in-small"), 17.5);
    assert!(super::size(&mut p, "sel-small").1 > sel_small_before);
}
