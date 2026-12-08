//! Literal refusals and the measured fallback for virtual collection bounds.
use crate::source::{boxed, NoData};
use contract::BakeError;
use exact_kernel::{Kernel, Offer};
use exact_plan::Value;
use exact_runner::{CollectionFeedback, DataError, DataSource, Runner};

struct Rows;
impl DataSource for Rows {
    fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
        Ok(Value::list(
            (0..64).map(|i| Value::Number(i as f64)).collect(),
        ))
    }
}
fn source(attrs: &str) -> String {
    format!("component App\n  state bound = \"auto\"\n  state grow = 0\n  resource rows = rows() as shape number[]\n  view\n    row\n      list {attrs} testId=\"collection\"\n        for x in rows key=x\n          text `${{x}}` height=20\n")
}

fn margin_source(root: &str, list: &str, wrapped: bool) -> String {
    let (wrapper, indent) = if wrapped {
        ("        column\n", "  ")
    } else {
        ("", "")
    };
    format!(
        r#"component App
  state spaced = true
  action toggle
    spaced = !spaced
  action go
    scrollIntoView("feed", 38, block="end", behavior="instant")
  view
    list virtualized=true id="feed" appearance="none" height=100 width=200 {list}
      for x, i in range(40) key=x
{wrapper}{indent}        column height=20 testId=`row-${{i}}` {root}
{indent}          text `${{x}}`
"#,
    )
}

fn margin_entry(test: &str) -> crate::scratch::Scratch {
    let dir = crate::scratch::Scratch::new(format!("exact-{test}-{}", std::process::id()));
    std::fs::write(
        dir.join("app.forma"),
        "forma t\n\naxes\n  density = regular | compact\n\ntheme\n  ui.space = 1px\n  ui.hairline = -exact-hairline\n  ui.fluid = 2em\n  ui.density = 1px\n    when density=compact: 2px\n  ui.mode-space = 12px\n    when density=compact: 8px\n",
    )
    .unwrap();
    dir.at("app.contract")
}

#[test]
fn virtual_flow_margin_forms() {
    let entry = margin_entry("virtual-margin-forms");
    let cases = [
        ("1", None),
        (r#""1px""#, None),
        (r#"`${1}px`"#, None),
        (r#""0.5px""#, None),
        (r#""calc(1px + 0%)""#, None),
        (r#""calc(0.1px + 0%)""#, None),
        (r#""1pt""#, None),
        (r#""ui.space""#, None),
        (r#""space.md""#, None),
        (
            r#""calc(space.md - 12px)""#,
            Some(
                r#""calc(space.md - 12px)" resolves to "calc((10px) - 12px)" on mac in an app mode, which is negative"#,
            ),
        ),
        (r#""calc(ui.mode-space * 0 + 1px)""#, None),
        (r#""1lh""#, None),
        (r#""calc(1lh)""#, None),
        (
            r#""calc(ui.mode-space - 10px)""#,
            Some(
                r#""calc(ui.mode-space - 10px)" resolves to "calc((8px) - 10px)" on ios in an app mode, which is negative"#,
            ),
        ),
        (r#""ui.hairline""#, None),
        (r#""-exact-hairline""#, None),
        ("-1", Some("-1 is negative")),
        (r#""-1px""#, Some(r#""-1px" is negative"#)),
        (
            r#""calc(-1px + 0%)""#,
            Some(r#""calc(-1px + 0%)" is negative"#),
        ),
        (r#""10%""#, Some(r#""10%" depends on layout"#)),
        (r#""1em""#, Some(r#""1em" depends on layout"#)),
        (
            r#""ui.fluid""#,
            Some(r#""ui.fluid" resolves to "2em" on ios in an app mode, which depends on layout"#),
        ),
        (
            r#""ui.density""#,
            Some(r#""ui.density" changes with the app's modes"#),
        ),
        (
            "(i == 0 ? 0 : 1)",
            Some("`(i == 0 ? 0 : 1)` reads the row or its index"),
        ),
        ("x", Some("`x` reads the row or its index")),
        (
            "(spaced ? 0 : 1)",
            Some("`(spaced ? 0 : 1)` is computed at run time"),
        ),
        ("`${i}px`", Some("``${i}px`` reads the row or its index")),
        (
            "`${spaced ? 0 : 1}px`",
            Some("``${spaced ? 0 : 1}px`` is computed at run time"),
        ),
    ];
    let mut failures = Vec::new();
    for prop in ["margin", "margin-top", "margin-bottom"] {
        for (value, reason) in cases {
            let attr = format!("{prop}={value}");
            for container in [false, true] {
                if container && matches!(value, "x" | "(i == 0 ? 0 : 1)" | "`${i}px`") {
                    continue;
                }
                let source = if container {
                    margin_source("", &attr, false)
                } else {
                    margin_source(&attr, "", false)
                };
                let result = contract::compile_path_source(&entry, &source);
                let actual = result.err().map(|e| {
                    let line = source.lines().nth(e.span.line as usize - 1).unwrap();
                    let written = &line[e.span.col as usize - 1..e.span.end_col as usize - 1];
                    (e.id, e.message, written.to_string())
                });
                let root = if container {
                    "virtualized list's"
                } else {
                    "windowed row root's"
                };
                let expected = reason.map(|why| {
                    let uniform = if container { "" } else { ", the same for every row" };
                    (
                        "lower-collection-flow".into(),
                        format!("a {root} `{prop}` must be one fixed nonnegative length{uniform}. {why}."),
                        value.to_string(),
                    )
                });
                if actual != expected {
                    failures.push(format!(
                        "{root} {attr}: expected {expected:?}, got {actual:?}"
                    ));
                }
            }
        }
    }
    let styled = format!(
        "style Spaced\n  margin-bottom=\"10%\"\n{}",
        margin_source("", "class=Spaced", false)
    );
    let error = contract::compile_path_source(&entry, &styled).unwrap_err();
    assert_eq!(error.id, "lower-collection-flow");
    for (class, inline, accepts) in [
        (r#"margin-bottom="10%""#, "margin=0", true),
        (r#"margin="10% 0 0""#, "margin-top=0", true),
        (r#"margin="10% 0""#, "margin-top=0", false),
        ("margin=0", r#"margin-bottom="10%""#, false),
    ] {
        let attrs = format!("class=Spaced {inline}");
        for (root, list) in [(attrs.as_str(), ""), ("", attrs.as_str())] {
            let source = format!(
                "style Spaced\n  {class}\n{}",
                margin_source(root, list, false)
            );
            let error = contract::compile_path_source(&entry, &source).err();
            if accepts != error.is_none() {
                failures.push(format!("{class}, {attrs}: {error:?}"));
            } else if let Some(error) = error {
                assert_eq!(error.id, "lower-collection-flow");
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    contract::compile_path_source(
        &entry,
        &margin_source(r#"margin-bottom="ui.hairline""#, "", true),
    )
    .unwrap();
    contract::compile_path_source(
        &entry,
        &margin_source(r#"margin="1px 2px 3px 4px""#, "", false),
    )
    .unwrap();
}

#[test]
fn terminal_virtual_margins_use_fixed_cells() {
    for (margin, height) in [("1lh", 32.), ("4ch", 48.), ("space.lg", 32.)] {
        let source = format!(
            r#"component App
  view
    list virtualized=true height="6lh" width="25ch"
      for i in range(40) key=i
        text `${{i}}` height="1lh" margin-bottom="{margin}"
"#
        );
        let plan = contract::compile_terminal(&source).unwrap();
        let mut kernel = Kernel::with_monospace();
        kernel.set_cell_spaces(true);
        let mut runner =
            Runner::boot(plan, boxed(NoData), kernel, Default::default(), "/").unwrap();
        let list = runner.collections().remove(0);
        let row = list.rows.first().unwrap().view;
        runner
            .kernel_mut()
            .compute_layout(list.view, Offer::definite(200., 96.))
            .unwrap();
        assert_eq!(runner.kernel().node(row).unwrap().frame.height, height);
        let pixels = source.replace(
            &format!(r#"margin-bottom="{margin}""#),
            r#"margin-bottom="1px""#,
        );
        assert_eq!(
            contract::compile_terminal(&pixels).unwrap_err().id,
            "terminal-length"
        );
    }
}

#[test]
fn virtual_row_margins_are_measured_and_reach_the_end() {
    let entry = margin_entry("virtual-margin-layout");
    for (attr, before, after) in [
        ("margin-bottom=1", 0., 1.),
        (r#"margin-bottom="1px""#, 0., 1.),
        (r#"margin-bottom="calc(1px + 0%)""#, 0., 1.),
        (r#"margin-bottom="calc(0.1px + 0%)""#, 0., 0.1),
        (r#"margin-bottom="ui.space""#, 0., 1.),
        (r#"margin-bottom="space.md""#, 0., 16.),
        (r#"margin-bottom="calc(ui.mode-space * 0 + 1px)""#, 0., 1.),
        (r#"margin-top="0.5px""#, 0.5, 0.),
        (r#"margin-bottom="1pt""#, 0., 4. / 3.),
        (r#"margin-bottom="ui.hairline""#, 0., 0.5),
        (r#"margin-bottom="-exact-hairline""#, 0., 0.5),
        (r#"margin="1px 2px 3px 4px""#, 1., 3.),
        ("class=Spaced margin=0", 0., 0.),
    ] {
        let row_extent = 20. + before + after;
        let total = 40. * row_extent;
        let end = total - 100.;
        let close = |actual: f64, expected: f64| {
            assert!(
                (actual - expected).abs() < 0.001,
                "{attr}: {actual} != {expected}"
            );
        };
        let body = margin_source(attr, &format!("estimated-item-height={row_extent}"), false);
        let source = format!("style Spaced\n  margin-bottom=\"10%\"\n{body}");
        let plan = contract::compile_path_source(&entry, &source).unwrap();
        let mut kernel = Kernel::with_monospace();
        kernel.set_display_scale(2.).unwrap();
        let mut runner =
            Runner::boot(plan, boxed(NoData), kernel, Default::default(), "/").unwrap();
        let report = |runner: &mut Runner<_>, offset| {
            let list = runner.collections().remove(0);
            runner
                .collection_feedback(CollectionFeedback {
                    view: list.view,
                    revision: list.revision,
                    scroll_sequence: list.scroll_sequence + 1,
                    offset,
                    port_main: 100.,
                    port_cross: 200.,
                    cross: 200.,
                    padding: [0.; 2],
                    measurements: vec![],
                    focus_view: None,
                    interaction_view: None,
                })
                .unwrap();
        };
        let measure = |runner: &mut Runner<_>| {
            let list = runner.collections().remove(0);
            let rev = list.revision;
            runner
                .kernel_mut()
                .compute_layout(list.view, Offer::definite(200., 100.))
                .unwrap();
            assert!(runner.measure_laid_out_rows().unwrap().is_none());
            runner.collections()[0].revision != rev
        };
        for offset in [0., end] {
            report(&mut runner, offset);
            let measured = measure(&mut runner);
            assert!(offset == end || measured, "{attr}");
            let list = runner.collections().remove(0);
            close(list.total_extent, total);
            let kernel = runner.kernel();
            close(f64::from(kernel.node(list.view).unwrap().content.1), total);
            assert!(list.rows.len() < list.count);
            for row in &list.rows {
                let wrapper = kernel.node(row.view).unwrap();
                let root = kernel.node(wrapper.children()[0]).unwrap();
                close(f64::from(wrapper.frame.height), row_extent);
                close(
                    f64::from(root.frame.y),
                    row.index as f64 * row_extent + before,
                );
                close(row.size, row_extent);
            }
            if offset == 0. {
                assert!(list.rows.iter().all(|row| row.index != 38));
                runner.act("go", vec![]).unwrap();
                let jumped = runner.collections().remove(0);
                let mut at = jumped.correction.unwrap().offset;
                for _ in 0..3 {
                    measure(&mut runner);
                    report(&mut runner, at);
                    if let Some(correction) = runner.collections()[0].correction {
                        at = correction.offset;
                    }
                }
                close(at, 39. * row_extent - after - 100.);
                assert!(
                    runner.into_view_json().contains("\"status\":\"done\""),
                    "{attr}"
                );
            } else {
                let last = list.rows.last().unwrap();
                assert_eq!(last.index, 39);
                let wrapper = kernel.node(last.view).unwrap();
                let root = kernel.node(wrapper.children()[0]).unwrap();
                close(
                    f64::from(root.frame.y + root.frame.height) - end,
                    100. - after,
                );
            }
        }
    }
}
#[test]
fn literal_auto_and_zero_flex_are_not_vertical_bounds() {
    for attrs in [
        "height=\"auto\"",
        "max-height=\"auto\"",
        "flex=0",
        "height=\"auto\" max-height=\"auto\" flex=0",
    ] {
        let error = contract::compile(&source(&format!("virtualized=true {attrs}"))).unwrap_err();
        assert_eq!(error.id, "lower-collection-unbounded", "{attrs}: {error}");
    }
    for attrs in [
        "height=0",
        "max-height=0",
        "height=200",
        "max-height=200",
        "flex=1",
        "height=\"auto\" max-height=200",
        "height=200 flex=0",
        "height=bound",
        "flex=grow",
    ] {
        contract::compile(&source(&format!("virtualized=true {attrs}"))).unwrap();
    }
}
#[test]
fn expanded_style_bounds_follow_the_same_rule_and_inline_override_wins() {
    let styled = format!(
        "style Unbounded\n  height=\"auto\"\n{}",
        source("virtualized=true class=Unbounded")
    );
    assert_eq!(
        contract::compile(&styled).unwrap_err().id,
        "lower-collection-unbounded"
    );
    contract::compile(&styled.replace("class=Unbounded", "class=Unbounded max-height=200"))
        .unwrap();
}
#[test]
fn bake_checks_computed_auto_height_and_zero_flex_on_virtual_lists() {
    for attrs in ["height=bound", "flex=grow"] {
        let plan = contract::compile(&source(&format!("virtualized=true {attrs}"))).unwrap();
        match contract::bake(plan, boxed(Rows)).unwrap_err() {
            BakeError::Lint { id, message, .. } => {
                assert_eq!(id, "bake-scroll-unbounded");
                assert!(message.contains("testId=\"collection\""), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }
    let bounded = source("virtualized=true height=bound")
        .replace("state bound = \"auto\"", "state bound = 200");
    contract::bake(contract::compile(&bounded).unwrap(), boxed(Rows)).unwrap();
}
#[test]
fn eager_lists_and_actual_parent_stretch_remain_valid() {
    contract::bake(
        contract::compile(&source("virtualized=false height=\"auto\"")).unwrap(),
        boxed(Rows),
    )
    .unwrap();
    let stretched =
        source("virtualized=true height=bound").replace("    row\n", "    row height=200\n");
    contract::bake(contract::compile(&stretched).unwrap(), boxed(Rows)).unwrap();
}

fn nested_source(row: &str) -> String {
    source("virtualized=true height=200").replace("          text `${x}` height=20", row)
}
/// One level of nesting compiles wherever the row puts it (LLP 1070 N6);
/// `collection_nest.rs` refuses a second.
fn nests(source: &str) {
    contract::compile(source).unwrap_or_else(|e| panic!("{e}"));
}
#[test]
fn nested_virtual_templates_compile_through_branches_and_eager_rows() {
    let inner =
        "list virtualized=true height=80\n{indent}  for y in rows key=y\n{indent}    text `${y}`";
    for prefix in [
        "",
        "column\n{indent}  if false\n{indent}    ",
        "list virtualized=false\n{indent}  for z in rows key=z\n{indent}    column\n{indent}      ",
        "column\n{indent}  match some(x)\n{indent}    case some(n)\n{indent}      ",
    ] {
        let indent = "          ";
        let start = format!("{indent}{}", prefix.replace("{indent}", indent));
        let depth = start.rsplit('\n').next().unwrap().len();
        let child = inner.replace("{indent}", &" ".repeat(depth));
        let mut row = format!("{start}{child}");
        if prefix.contains("match") {
            row.push_str("\n              case none\n                text \"empty\"");
        }
        nests(&nested_source(&row));
    }
}
#[test]
fn expanded_components_can_hold_a_nested_virtual_collection() {
    let s = format!("{}\ncomponent Inner\n  props\n    items: number[]\n  view\n    column\n      list virtualized=true height=80\n        for y in items key=y\n          text `${{y}}`\n", nested_source("          Inner(items=rows)"));
    nests(&s);
}
#[test]
fn ordinary_sheet_and_eager_outer_list_can_contain_virtual_collections() {
    let s = nested_source("          column\n            list virtualized=true height=80\n              for y in rows key=y\n                text `${y}`");
    contract::compile(&s.replacen(
        "virtualized=true height=200",
        "virtualized=false height=200",
        1,
    ))
    .unwrap();
    let sheet =
        source("virtualized=true height=200").replace("    row\n", "    column height=400\n");
    contract::compile(&sheet).unwrap();
}

#[test]
fn disabled_lists_and_ordinary_scrolls_remain_valid_inside_virtual_rows() {
    for inner in ["scroll", "list virtualized=false"] {
        let s = nested_source(&format!("          {inner} height=80\n            for y in rows key=y\n              text `${{y}}`"));
        contract::compile(&s).unwrap();
    }
}

/// Main-axis padding is CSS's room before the first row and after the last
/// (LLP 1010 §6.9): a number, an `env()` inset or its `calc()`, computed as
/// a number too; a percentage, or a computed string that could be one, is
/// refused.
#[test]
fn virtual_container_vertical_padding_takes_lengths_not_percentages() {
    for name in ["padding", "padding-top", "padding-bottom"] {
        for value in [
            "16",
            "grow",
            "\"env(safe-area-inset-top)\"",
            "\"calc(env(safe-area-inset-bottom) + 49px)\"",
            "(grow > 0 ? 92 : \"env(safe-area-inset-top)\")",
        ] {
            let s = source(&format!("virtualized=true height=200 {name}={value}"));
            contract::compile(&s).unwrap_or_else(|e| panic!("{name}={value}: {e}"));
        }
        for value in [
            "\"10%\"",
            "\"calc(10% + 8px)\"",
            "bound",
            "(grow > 0 ? 8 : \"5%\")",
        ] {
            let s = source(&format!("virtualized=true height=200 {name}={value}"));
            let error = contract::compile(&s).unwrap_err();
            assert_eq!(error.id, "lower-collection-flow", "{name}={value}: {error}");
            assert!(error.message.contains("percentage"), "{error}");
        }
        let styled = format!(
            "style Insets\n  {name}=64\n{}",
            source("virtualized=true height=200 class=Insets")
        );
        contract::compile(&styled).unwrap();
        let e = contract::compile(&styled.replace("=64", "=\"10%\"")).unwrap_err();
        assert_eq!(e.id, "lower-collection-flow", "{name} in a class: {e}");
    }
    // The shorthand's main-axis sides are what count: `0 0 10%`'s bottom.
    contract::compile(&source(
        "virtualized=true height=200 padding=\"92 4% 49 4%\"",
    ))
    .unwrap();
    let e =
        contract::compile(&source("virtualized=true height=200 padding=\"0 0 10%\"")).unwrap_err();
    assert_eq!(e.id, "lower-collection-flow", "{e}");
}
#[test]
fn horizontal_container_padding_and_measured_row_spacing_still_compile() {
    for attrs in [
        "padding=0 padding-top=0 padding-bottom=0",
        "padding-left=16 padding-right=64",
        "padding-left=grow padding-right=grow",
    ] {
        contract::compile(&source(&format!("virtualized=true height=200 {attrs}"))).unwrap();
    }
    for name in ["padding", "padding-top", "padding-bottom"] {
        let row = format!("          column {name}=grow\n            text `${{x}}`");
        contract::compile(&nested_source(&row)).unwrap();
        contract::compile(&source(&format!("virtualized=false height=200 {name}=64"))).unwrap();
    }
}

/// A literal `flex` bounds a list or scroll through positive grow or a
/// definite basis, including zero. `none`, `initial`, `unset`, `"0"` and
/// zero grow over `auto` or `0%` do not. The shorthand sets shrink too:
/// `flex="none"` does not shrink under a bounded column.
#[test]
fn the_flex_shorthand_text_bounds_as_its_longhands_do() {
    let scroll = |parent: &str, attrs: &str| {
        format!(
            "component App\n  view\n    {parent}\n      scroll {attrs}\n        box height=1000\n"
        )
    };
    for flex in [
        "none",
        "0",
        "initial",
        "unset",
        "0 1 auto",
        "0 0 0%",
        "0 0 content",
    ] {
        let e =
            contract::compile(&source(&format!("virtualized=true flex=\"{flex}\""))).unwrap_err();
        assert_eq!(e.id, "lower-collection-unbounded", "{flex}: {e}");
        let e = contract::compile(&scroll("column", &format!("flex=\"{flex}\""))).unwrap_err();
        assert_eq!(e.id, "lower-scroll-unbounded", "{flex}: {e}");
    }
    // A zero length basis is a definite, empty scrollport, as `height=0` is.
    for flex in [
        "1",
        "auto",
        "2 1 0%",
        "0 0 200px",
        "0 1 50%",
        "0 0 0px",
        "0 0 0",
    ] {
        contract::compile(&source(&format!("virtualized=true flex=\"{flex}\""))).unwrap();
        contract::compile(&scroll("column", &format!("flex=\"{flex}\""))).unwrap();
    }
    // The scroll exception: a shrinking item with a zero minimum under a
    // bounded column, its shrink read from the shorthand.
    contract::compile(&scroll(
        "column height=200",
        "flex=\"0 1 auto\" min-height=0",
    ))
    .unwrap();
    let e =
        contract::compile(&scroll("column height=200", "flex=\"none\" min-height=0")).unwrap_err();
    assert_eq!(e.id, "lower-scroll-unbounded", "{e}");
}

/// Scroll padding applies to every scroller; virtual lists still require
/// resolvable main-axis lengths.
#[test]
fn scroll_padding_applies_to_any_scroller_and_takes_lengths() {
    for attrs in [
        "scroll-padding-top=92",
        "scroll-padding-bottom=\"calc(env(safe-area-inset-bottom) + 49px)\"",
        "scroll-padding=\"92 0 49\"",
        "scroll-padding-top=grow",
        "scroll-padding-left=\"5%\"",
    ] {
        contract::compile(&source(&format!("virtualized=true height=200 {attrs}")))
            .unwrap_or_else(|e| panic!("{attrs}: {e}"));
    }
    for attrs in [
        "scroll-padding-top=\"10%\"",
        "scroll-padding=\"0 0 10%\"",
        "scroll-padding-bottom=bound",
    ] {
        let e = contract::compile(&source(&format!("virtualized=true height=200 {attrs}")))
            .unwrap_err();
        assert_eq!(e.id, "lower-collection-flow", "{attrs}: {e}");
    }
    for attrs in [
        "virtualized=false height=200 scroll-padding-top=92",
        "height=200 scroll-padding=8",
    ] {
        contract::compile(&source(attrs)).unwrap();
    }
    contract::compile(
        "component App\n  view\n    scroll height=200 scroll-padding-top=92\n      box height=1000 scroll-margin=\"8 12 16 20\"\n",
    ).unwrap();
}

#[test]
fn scroll_margins_take_signed_lengths_and_refuse_percentages() {
    for name in [
        "scroll-margin",
        "scroll-margin-top",
        "scroll-margin-right",
        "scroll-margin-bottom",
        "scroll-margin-left",
    ] {
        let source = |value| format!("component App\n  view\n    text \"a\" {name}={value}\n");
        for value in ["10", "\"-4px\"", "\"calc(10px + 4px)\""] {
            contract::compile(&source(value)).unwrap();
        }
        for value in ["\"10%\"", "\"calc(10% + 4px)\"", "\"min(10%, 4px)\""] {
            let result = contract::compile(&source(value));
            assert!(result.is_err(), "{name}={value} compiled");
            let error = result.unwrap_err().to_string();
            assert!(error.contains("no percentage"), "{name}={value}: {error}");
        }
    }
}

/// A `scroll` that a flex row, a grid, its insets, its flex longhands or an
/// aspect ratio bound compiles, and the bake's measure finds it bounded; one
/// that a stacking parent leaves to its content is refused.
#[test]
fn a_scroll_bounded_by_its_parent_or_its_own_longhands_compiles() {
    let app = |parent: &str, scroll: &str| {
        format!("component App\n  view\n    {parent}\n      scroll {scroll}\n        view height=2000\n")
    };
    for (parent, scroll) in [
        ("view display=\"flex\" height=300", "width=200"),
        (
            "view display=\"flex\" flex-direction=\"row-reverse\" height=300",
            "",
        ),
        (
            "view display=\"grid\" grid-template-columns=\"200px 1fr\" height=300",
            "",
        ),
        (
            "view position=\"relative\" height=300",
            "position=\"absolute\" inset=0",
        ),
        (
            "view position=\"relative\" height=300",
            "position=\"absolute\" top=0 bottom=0 width=200",
        ),
        ("column height=300", "flex-grow=1 flex-basis=0"),
        ("column height=300", "flex-basis=100"),
        ("column height=300", "width=100 aspect-ratio=\"1\""),
        ("column height=300", ""),
        ("column max-height=300", "flex-shrink=1"),
        ("column", "flex=\"none\" flex-basis=100"),
    ] {
        let plan = contract::compile(&app(parent, scroll))
            .unwrap_or_else(|e| panic!("{parent} / {scroll}: {e}"));
        contract::bake(plan, boxed(Rows)).unwrap_or_else(|e| panic!("{parent} / {scroll}: {e:?}"));
    }
    for (parent, scroll) in [
        ("view height=300", ""),
        ("view display=\"flex\" flex-direction=\"column\"", ""),
        ("column", "flex-grow=0 flex-basis=\"auto\""),
        ("column height=300", "flex-shrink=0"),
        ("column height=300", "min-height=100"),
        ("column", "flex=1 flex-grow=0 flex-basis=\"0%\""),
        (
            "view position=\"relative\" height=300",
            "position=\"absolute\" top=0",
        ),
        ("column", "aspect-ratio=\"1\""),
    ] {
        let e = contract::compile(&app(parent, scroll)).unwrap_err();
        assert_eq!(e.id, "lower-scroll-unbounded", "{parent} / {scroll}: {e}");
    }
}
