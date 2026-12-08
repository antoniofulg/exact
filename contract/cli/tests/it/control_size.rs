//! @ref LLP 1069.011.001 D8, LLP 1104 D3 — `-exact-control-size` on native
//! `select` and single-line `input` controls, and refusals on `textarea`,
//! `appearance="none"`, and devolved text inputs.

use crate::source::{boxed, NoData, Source};
use exact_kernel::{ControlSize, Kernel, StyleId};
use exact_runner::{Event, Runner};

fn app(body: &str) -> String {
    let indented = body
        .lines()
        .map(|l| format!("      {l}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "component App\n  state n = 0\n  action go\n    n = n + 1\n  view\n    column\n{indented}\n"
    )
}

fn boot(src: &str) -> Runner<Source> {
    let plan = contract::compile(src).unwrap_or_else(|e| panic!("compile: {e}\n{src}"));
    Runner::boot(
        plan,
        boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .expect("boot")
}

fn view_of(r: &Runner<Source>, test_id: &str) -> u32 {
    let key = r.kernel().find_by_test_id(test_id)[0];
    r.kernel().node_by_key(key).unwrap().id
}

#[test]
fn control_size_admits_native_select_and_single_line_inputs() {
    let controls = [
        "select\n  option \"A\"",
        "select multiple=true\n  option \"A\"",
        "input",
        "input type=\"text\"",
        "input type=(n == 0 ? \"text\" : \"password\")",
        "input type=\"search\"",
        "input type=\"email\"",
        "input type=\"url\"",
        "input type=\"tel\"",
        "input type=\"password\"",
        "input type=\"number\"",
        "input type=\"number\" appearance=\"textfield\"",
        "input type=\"date\"",
        "input type=\"time\"",
        "input type=\"datetime-local\"",
        "input type=\"color\"",
        "input type=\"checkbox\"",
        "input type=\"checkbox\" switch",
        "input type=\"radio\" name=\"g\"",
        "input type=\"range\"",
        "input type=\"file\"",
    ];
    for size in ["mini", "small", "medium", "large"] {
        for control in controls {
            let body = match control.split_once('\n') {
                Some((head, tail)) => format!("{head} -exact-control-size=\"{size}\"\n{tail}"),
                None => format!("{control} -exact-control-size=\"{size}\""),
            };
            contract::compile(&app(&body)).unwrap_or_else(|e| panic!("{body}: {e}"));
        }
    }

    // Style class, conditional class, and bound component prop work on `select` and `input`.
    let prop_src = "\
style Small
  -exact-control-size = \"small\"
style Plain
  opacity = 1
component App
  state n = 0
  action go
    n = n + 1
  view
    column
      button press=go testId=\"go\"
        text \"Go\"
      SizedPicker(size=(n == 0 ? \"small\" : \"large\"), dense=(n == 0))
component SizedPicker
  props
    size: enum<\"mini\", \"small\", \"medium\", \"large\">
    dense: bool
  view
    column
      select -exact-control-size=size testId=\"sel\"
        option \"One\" value=\"1\"
      input type=\"search\" class=(dense ? Small : Plain) testId=\"inp\"
";
    let mut r = boot(prop_src);
    let (sel, inp) = (view_of(&r, "sel"), view_of(&r, "inp"));
    assert_eq!(
        r.kernel().node(sel).unwrap().style.control_size,
        ControlSize::Small
    );
    assert!(r
        .kernel()
        .node(inp)
        .unwrap()
        .style
        .mask
        .has(StyleId::ControlSize));
    r.dispatch(view_of(&r, "go"), Event::Press).unwrap();
    assert_eq!(
        r.kernel().node(sel).unwrap().style.control_size,
        ControlSize::Large
    );
    assert!(!r
        .kernel()
        .node(inp)
        .unwrap()
        .style
        .mask
        .has(StyleId::ControlSize));

    // Valid `@media`, segmented containers, and per-branch conditional `class=` choices
    // (where only the native arm carries `-exact-control-size`) compile cleanly.
    for src in [
        app("select -exact-control-size=\"small\"\n  @media (min-width: 600px)\n    -exact-control-size = \"large\"\n  option \"A\""),
        app("select\n  @media (min-width: 600px)\n    -exact-control-size = \"small\"\n  option \"A\""),
        app("input\n  @media (min-width: 500px)\n    padding = 8\n    -exact-control-size = \"small\""),
        app("row role=\"tablist\" -exact-control-size=\"small\"\n  button role=\"tab\" \"A\""),
        app("row role=\"radiogroup\" -exact-control-size=\"small\"\n  button role=\"radio\" \"A\""),
        format!(
            "style Auto\n  appearance=\"auto\"\nstyle Plain\n  opacity=1\n{}",
            app("select class=(n == 0 ? Auto : Plain) -exact-control-size=\"small\"\n  option \"A\"")
        ),
        format!(
            "style Bare\n  appearance=\"none\"\n{}",
            app("select class=Bare appearance=\"auto\" -exact-control-size=\"small\"\n  option \"A\"")
        ),
        format!(
            "style Compact\n  -exact-control-size=\"small\"\nstyle Bare\n  appearance=\"none\"\n{}",
            app("select class=(n == 0 ? Compact : Bare)\n  option \"A\"")
        ),
        format!(
            "style Compact\n  -exact-control-size=\"small\"\nstyle Bare\n  appearance=\"none\"\n{}",
            app("select class=(n == 0 ? Compact : Bare)\n  @media (min-width: 600px)\n    opacity = 0.5\n  option \"A\"")
        ),
        format!(
            "style Compact\n  -exact-control-size=\"small\"\nstyle Large\n  -exact-control-size=\"large\"\nstyle Bare\n  appearance=\"none\"\n{}",
            app("select class=(n == 0 ? Bare : n == 1 ? Compact : Large)\n  option \"A\"")
        ),
        format!(
            "style Compact\n  -exact-control-size=\"small\"\nstyle Bare\n  appearance=\"none\"\n{}",
            app("input type=\"checkbox\" class=(n == 0 ? Compact : Bare)")
        ),
    ] {
        contract::compile(&src).unwrap_or_else(|e| panic!("expected compile: {src}: {e}"));
    }

    // Devolved text inputs (direct, shorthand, or folded state paint rows), `appearance="none"`
    // (direct, class, same-branch conditional class, state-bound, or `@media`), unsupported `input`
    // types (e.g. `week`), `textarea`, and `progress` refuse `-exact-control-size` (even with a
    // segmented `role`).
    for src in [
        app("input background-color=\"#fff\" -exact-control-size=\"small\""),
        app("input border=\"1px solid #000\" -exact-control-size=\"small\""),
        "component App\n  state off = true\n  view\n    column\n      input disabled=off -exact-control-size=\"small\"\n        :disabled\n          background-color = \"#eee\"\n".to_string(),
        "component App\n  state off = true\n  view\n    column\n      input disabled=off -exact-control-size=\"small\"\n        :disabled\n          border-color = \"#ccc\"\n".to_string(),
        app("input background-color=\"#fff\"\n  @media (min-width: 500px)\n    -exact-control-size = \"small\""),
        app("input\n  @media (min-width: 500px)\n    background-color = \"#fff\"\n    -exact-control-size = \"small\""),
        app("input -exact-control-size=\"small\"\n  @media (min-width: 500px)\n    border = \"1px solid #000\""),
        app("input\n  @media (min-width: 500px)\n    border-radius = 8\n    -exact-control-size = \"small\""),
        app("input type=\"color\" appearance=\"none\" -exact-control-size=\"small\""),
        app("input type=\"checkbox\" appearance=\"none\" -exact-control-size=\"small\""),
        app("input type=\"checkbox\" switch appearance=\"none\" -exact-control-size=\"small\""),
        app("select appearance=\"none\" -exact-control-size=\"small\"\n  option \"A\""),
        "component App\n  state mode = \"none\"\n  view\n    column\n      select appearance=mode -exact-control-size=\"small\"\n        option \"A\" value=\"a\"\n".to_string(),
        "component App\n  state mode = \"auto\"\n  view\n    column\n      select appearance=mode -exact-control-size=\"small\"\n        option \"A\" value=\"a\"\n".to_string(),
        "component App\n  state mode = \"none\"\n  view\n    column\n      input type=\"checkbox\" appearance=mode -exact-control-size=\"small\"\n".to_string(),
        app("select -exact-control-size=\"small\"\n  @media (min-width: 500px)\n    appearance = \"none\"\n  option \"A\""),
        app("select\n  @media (min-width: 400px)\n    -exact-control-size = \"small\"\n  @media (min-width: 600px)\n    appearance = \"none\"\n  option \"A\""),
        app("select appearance=\"none\"\n  @media (min-width: 500px)\n    -exact-control-size = \"small\"\n  option \"A\""),
        app("select appearance=\"none\"\n  @media (min-width: 500px)\n    appearance = \"auto\"\n    -exact-control-size = \"small\"\n  option \"A\""),
        app("input type=\"week\" -exact-control-size=\"large\""),
        app("input type=\"week\" role=\"tablist\" -exact-control-size=\"large\""),
        app("input type=\"month\" -exact-control-size=\"small\""),
        app("input type=\"hidden\" -exact-control-size=\"small\""),
        app("input type=(n == 0 ? \"text\" : \"week\") -exact-control-size=\"small\""),
        app("textarea -exact-control-size=\"small\""),
        app("textarea role=\"tablist\" -exact-control-size=\"small\""),
        app("textarea role=\"radiogroup\" -exact-control-size=\"small\""),
        app("textarea\n  @media (min-width: 600px)\n    -exact-control-size = \"small\""),
        app("progress value=0.5 max=1 -exact-control-size=\"small\""),
        app("progress role=\"tablist\" value=0.5 max=1 -exact-control-size=\"small\""),
        format!(
            "style Bare\n  appearance=\"none\"\n{}",
            app("input class=Bare -exact-control-size=\"small\"")
        ),
        format!(
            "style Bare\n  appearance=\"none\"\nstyle Auto\n  appearance=\"auto\"\nstyle Plain\n  opacity=1\n{}",
            app("select class=(n == 0 ? Bare : Auto) -exact-control-size=\"small\"\n  option \"A\"")
        ),
        format!(
            "style Bare\n  appearance=\"none\"\nstyle Plain\n  opacity=1\n{}",
            app("select class=(n == 0 ? Bare : Plain) -exact-control-size=\"small\"\n  option \"A\"")
        ),
        format!(
            "style Compact\n  -exact-control-size=\"small\"\nstyle Both\n  appearance=\"none\"\n  -exact-control-size=\"small\"\n{}",
            app("select class=(n == 0 ? Compact : Both)\n  option \"A\"")
        ),
        format!(
            "style Compact\n  -exact-control-size=\"small\"\nstyle Bare\n  appearance=\"none\"\n{}",
            app("select class=(n == 0 ? Compact : Bare) appearance=\"none\"\n  option \"A\"")
        ),
        format!(
            "style Compact\n  -exact-control-size=\"small\"\nstyle Bare\n  appearance=\"none\"\n{}",
            app("select class=(n == 0 ? Compact : Bare) -exact-control-size=\"medium\"\n  option \"A\"")
        ),
        format!(
            "style Compact\n  -exact-control-size=\"small\"\nstyle Bare\n  appearance=\"none\"\n{}",
            app("select class=(n == 0 ? Compact : Bare)\n  @media (min-width: 600px)\n    -exact-control-size = \"large\"\n  option \"A\"")
        ),
        format!(
            "style Compact\n  -exact-control-size=\"small\"\nstyle Bare\n  appearance=\"none\"\n{}",
            app("select class=(n == 0 ? Compact : Bare)\n  @media (min-width: 600px)\n    appearance = \"none\"\n  option \"A\"")
        ),
        format!(
            "style Compact\n  -exact-control-size=\"small\"\n{}",
            app("textarea class=Compact")
        ),
    ] {
        let e = contract::compile(&src).unwrap_err();
        assert_eq!(e.id, "lower-button-style-attr", "{src}: {e}");
    }
}

#[test]
fn unsized_input_with_media_paint_keeps_native_appearance() {
    let src = app(
        "input testId=\"unsized-media-bg\"\n  @media (min-width: 2000px)\n    background-color = \"#fff\"",
    );
    let r = boot(&src);
    let node = r.kernel().node(view_of(&r, "unsized-media-bg")).unwrap();
    assert!(
        !node.style.mask.has(StyleId::Appearance),
        "unsized input with @media paint must keep native base appearance: {:?}",
        node.style.appearance
    );

    // Disjoint `@media` paint does not devolve an unrelated `@media` `-exact-control-size`,
    // and keeps the base field native.
    let disjoint = app(
        "input testId=\"disjoint-media\"\n  @media (max-width: 499px)\n    -exact-control-size = \"small\"\n  @media (min-width: 500px)\n    background-color = \"#fff\"",
    );
    let r2 = boot(&disjoint);
    let node2 = r2.kernel().node(view_of(&r2, "disjoint-media")).unwrap();
    assert!(
        !node2.style.mask.has(StyleId::Appearance),
        "input with disjoint @media paint must keep native base appearance: {:?}",
        node2.style.appearance
    );

    // Overlapping `@media` paint and `-exact-control-size` remain refused.
    let overlap = app(
        "input\n  @media (min-width: 400px)\n    background-color = \"#fff\"\n  @media (min-width: 600px)\n    -exact-control-size = \"small\"",
    );
    assert_eq!(
        contract::compile(&overlap).unwrap_err().id,
        "lower-button-style-attr"
    );
}

#[test]
fn constant_folded_appearance_conditions_admit_or_refuse_by_reachable_arm() {
    // Component called with `bare=false` folds `(bare ? "none" : "auto")` to `"auto"`.
    let native_call = "\
component App
  state flag = false
  view
    column
      SelectBox(bare=false)
      DerivedSelect(bare=false)
      OverrideSelect(bare=false)
      MatchSelect(maybe=none)
      MatchPayloadSelect(opt=some(\"auto\"))
      MatchBranchSelect(flag=flag)
      ConcatSelect()

component SelectBox
  props
    bare: bool
  view
    select appearance=(bare ? \"none\" : \"auto\") -exact-control-size=\"small\"
      option \"One\"

component DerivedSelect
  props
    bare: bool
  derive isBare = bare
  view
    select appearance=(isBare ? \"none\" : \"auto\") -exact-control-size=\"small\"
      option \"One\"

component OverrideSelect
  props
    bare: bool
  view
    select appearance=(bare ? \"none\" : none) -exact-control-size=\"small\"
      option \"One\"

component MatchSelect
  props
    maybe: option<number>
  view
    select appearance=(match maybe { case some(_) => \"none\", case none => \"auto\" }) -exact-control-size=\"small\"
      option \"One\"

component MatchPayloadSelect
  props
    opt: option<string>
  view
    select appearance=(match opt { case some(x) => x, case none => \"none\" }) -exact-control-size=\"small\"
      option \"One\"

component MatchBranchSelect
  props
    flag: bool
  view
    select appearance=(match (flag ? some(\"auto\") : none) { case some(x) => x, case none => \"auto\" }) -exact-control-size=\"small\"
      option \"One\"

component ConcatSelect
  view
    select appearance=(\"au\" + \"to\") -exact-control-size=\"small\"
      option \"One\"
";
    contract::compile(native_call).expect("folded native appearance compiles");

    // 99 `true` operands joined by `and` (depth 99; 100 with the ternary) is the
    // deepest expression the parser accepts; constant evaluation covers the full range.
    let deep_and = vec!["true"; 99].join(" and ");
    let deep_select = app(&format!(
        "select appearance=({deep_and} ? \"auto\" : \"none\") -exact-control-size=\"small\"\n  option \"One\""
    ));
    contract::compile(&deep_select).expect("depth-100 constant appearance condition compiles");

    // Reaching `"none"` (via `bare=true`, runtime state, or `some(...)`) stays refused.
    for bad in [
        "\
component App
  view
    SelectBox(bare=true)

component SelectBox
  props
    bare: bool
  view
    select appearance=(bare ? \"none\" : \"auto\") -exact-control-size=\"small\"
      option \"One\"
",
        "\
component App
  state flag = false
  view
    SelectBox(bare=flag)

component SelectBox
  props
    bare: bool
  view
    select appearance=(bare ? \"none\" : \"auto\") -exact-control-size=\"small\"
      option \"One\"
",
        "\
component App
  view
    OverrideSelect(bare=true)

component OverrideSelect
  props
    bare: bool
  view
    select appearance=(bare ? \"none\" : none) -exact-control-size=\"small\"
      option \"One\"
",
        "\
component App
  view
    MatchSelect(maybe=some(1))

component MatchSelect
  props
    maybe: option<number>
  view
    select appearance=(match maybe { case some(_) => \"none\", case none => \"auto\" }) -exact-control-size=\"small\"
      option \"One\"
",
        "\
component App
  view
    MatchPayloadSelect(opt=some(\"none\"))

component MatchPayloadSelect
  props
    opt: option<string>
  view
    select appearance=(match opt { case some(x) => x, case none => \"auto\" }) -exact-control-size=\"small\"
      option \"One\"
",
        "\
component App
  state flag = false
  view
    select appearance=(match (flag ? some(\"none\") : none) { case some(x) => x, case none => \"auto\" }) -exact-control-size=\"small\"
      option \"One\"
",
        "\
component App
  view
    select appearance=(\"no\" + \"ne\") -exact-control-size=\"small\"
      option \"One\"
",
    ] {
        let e = contract::compile(bad).unwrap_err();
        assert_eq!(e.id, "lower-button-style-attr", "{bad}: {e}");
    }
}

#[test]
fn constant_folded_input_type_stays_native_in_field_appearance_and_control_size() {
    let direct = app(
        "input testId=\"folded\" type=(true ? \"text\" : \"week\") -exact-control-size=\"small\"",
    );
    let r = boot(&direct);
    let node = r.kernel().node(view_of(&r, "folded")).unwrap();
    assert!(
        !node.style.mask.has(StyleId::Appearance),
        "folded native text input must not devolve to appearance:none: {:?}",
        node.style.appearance
    );
    assert_eq!(node.style.control_size, ControlSize::Small);

    let prop_folded = "\
component App
  view
    Field(isText=true)

component Field
  props
    isText: bool
  derive useText = isText
  view
    input testId=\"prop-folded\" type=(useText ? \"text\" : \"week\") -exact-control-size=\"small\"
";
    let r2 = boot(prop_folded);
    let node2 = r2.kernel().node(view_of(&r2, "prop-folded")).unwrap();
    assert!(
        !node2.style.mask.has(StyleId::Appearance),
        "prop-folded native text input must not devolve to appearance:none: {:?}",
        node2.style.appearance
    );
    assert_eq!(node2.style.control_size, ControlSize::Small);

    for bad in [
        app("input type=(false ? \"text\" : \"week\") -exact-control-size=\"small\""),
        app("input type=(true ? \"text\" : \"week\") background-color=\"#fff\" -exact-control-size=\"small\""),
        app("input type=(true ? \"text\" : \"week\") -exact-control-size=\"small\"\n  @media (min-width: 600px)\n    background-color = \"#fff\""),
    ] {
        let e = contract::compile(&bad).unwrap_err();
        assert_eq!(e.id, "lower-button-style-attr", "{bad}: {e}");
    }
}

#[test]
fn media_control_size_clear_allows_appearance_none_in_same_breakpoint() {
    for ok in [
        app("select -exact-control-size=\"small\"\n  @media (min-width: 600px)\n    -exact-control-size = \"unset\"\n    appearance = \"none\"\n  option \"One\""),
        app("select -exact-control-size=\"small\"\n  @media (min-width: 600px)\n    appearance = \"none\"\n    -exact-control-size = \"unset\"\n  option \"One\""),
        app("select -exact-control-size=\"small\"\n  @media (min-width: 600px)\n    -exact-control-size = \"\"\n    appearance = \"none\"\n  option \"One\""),
        app("select\n  @media (min-width: 400px)\n    -exact-control-size = \"small\"\n  @media (min-width: 600px)\n    -exact-control-size = \"unset\"\n    appearance = \"none\"\n  option \"One\""),
        app("input -exact-control-size=\"small\"\n  @media (min-width: 600px)\n    -exact-control-size = \"unset\"\n    background-color = \"#fff\""),
    ] {
        contract::compile(&ok).unwrap_or_else(|e| panic!("expected compile:\n{ok}\n{e}"));
    }

    for bad in [
        format!(
            "style ClearAt600\n  @media (min-width: 600px)\n    -exact-control-size = \"unset\"\n{}",
            app("select class=ClearAt600 -exact-control-size=\"small\"\n  @media (min-width: 600px)\n    -exact-control-size = \"large\"\n    appearance = \"none\"\n  option \"One\"")
        ),
        app("select -exact-control-size=\"small\"\n  @media (min-width: 600px)\n    -exact-control-size = \"unset\"\n    appearance = \"none\"\n  @media (min-width: 800px)\n    -exact-control-size = \"large\"\n  option \"One\""),
        app("select -exact-control-size=\"small\"\n  @media (min-width: 600px)\n    appearance = \"none\"\n  @media (min-width: 800px)\n    -exact-control-size = \"unset\"\n  option \"One\""),
        app("select appearance=\"none\"\n  @media (min-width: 600px)\n    -exact-control-size = \"unset\"\n  option \"One\""),
        app("textarea\n  @media (min-width: 600px)\n    -exact-control-size = \"unset\""),
    ] {
        let e = contract::compile(&bad).unwrap_err();
        assert_eq!(e.id, "lower-button-style-attr", "{bad}: {e}");
    }
}

#[test]
fn inactive_control_size_clears_drop_while_overriding_clears_stay_and_type_folds() {
    use exact_plan::BindingKind;

    // Unreachable branch in constant-folded `input type=` is folded before emitting the plan.
    let folded = contract::compile(&app(
        "input testId=\"f\" type=(true ? \"text\" : \"color\") -exact-control-size=\"small\"",
    ))
    .unwrap();
    let has_color = folded.strings.iter().any(|s| s == "color");
    assert!(
        !has_color,
        "folded input type must not retain unreachable \"color\" string in the plan"
    );

    // Standalone clears (direct, conditional, class-overridden, or @media with no prior size)
    // emit no ControlSize binding at all.
    let no_op = contract::compile(
        "\
style Small
  -exact-control-size = \"small\"
style SmallAt600
  @media (min-width: 600px)
    -exact-control-size = \"small\"
component App
  state flag = false
  view
    column
      input value=\"\" -exact-control-size=\"unset\"
      input type=\"file\" id=\"f\" -exact-control-size=\"unset\"
      input value=\"\" class=Small -exact-control-size=\"unset\"
      input type=\"file\" id=\"f2\" class=SmallAt600
        @media (min-width: 600px)
          -exact-control-size = \"unset\"
      input type=\"file\" id=\"f3\"
        @media (min-width: 800px)
          -exact-control-size = \"large\"
        @media (min-width: 600px)
          -exact-control-size = \"unset\"
      input type=\"file\" id=\"f4\" -exact-control-size=\"large\"
        @media (max-width: 600px)
          -exact-control-size = \"unset\"
        @media (width > 600px)
          -exact-control-size = \"unset\"
      input type=\"file\" id=\"f5\" -exact-control-size=(match some(\"unset\") { case some(x) => x, case none => \"unset\" })
      input type=\"file\" id=\"f6\" -exact-control-size=(match some(\"unset\") { case some(x) => (x == \"unset\" ? \"unset\" : \"large\"), case none => \"unset\" })
      input type=\"file\" id=\"f7\" -exact-control-size=(match (flag ? some(\"unset\") : none) { case some(x) => x, case none => \"unset\" })
      input type=\"file\" id=\"f8\" -exact-control-size=(\"un\" + \"set\")
      input type=\"file\" id=\"f9\" -exact-control-size=(match (flag ? some(\"un\") : none) { case some(x) => x + \"set\", case none => \"unset\" })
      input type=\"file\" id=\"f10\" -exact-control-size=(match (flag ? some(\"unset\") : some(\"\")) { case some(x) => x, case none => \"large\" })
      select
        @media (min-width: 600px)
          -exact-control-size = \"unset\"
        option \"One\"
      list appearance=\"auto\"
        section
          row
            text \"Wi-Fi\"
            input type=\"checkbox\" switch -exact-control-size=\"unset\" checked=false aria-label=\"Wi-Fi\"
",
    )
    .unwrap();
    let has_cs = |plan: &exact_plan::Plan| {
        plan.bindings
            .iter()
            .any(|b| b.kind == BindingKind::Style && b.id == StyleId::ControlSize as u16)
    };
    assert!(
        !has_cs(&no_op),
        "statically inactive control-size clears must emit no ControlSize binding"
    );

    // Clears that override an earlier active size (grouped-list implied switch-size under
    // a conditional clear, or @media clear over an earlier base/media size) are preserved.
    let preserved = contract::compile(
        "\
style Clear
  -exact-control-size = \"unset\"
component App
  state clear = false
  view
    column
      list appearance=\"auto\"
        section
          row
            text \"Wi-Fi\"
            input testId=\"sw\" type=\"checkbox\" switch class=(clear ? Clear : none) checked=false aria-label=\"Wi-Fi\"
      select testId=\"sel\" -exact-control-size=\"small\"
        @media (min-width: 600px)
          -exact-control-size = \"unset\"
        option \"One\"
",
    )
    .unwrap();
    let cs_bindings: Vec<_> = preserved
        .bindings
        .iter()
        .filter(|b| b.kind == BindingKind::Style && b.id == StyleId::ControlSize as u16)
        .collect();
    assert!(
        cs_bindings.iter().any(|b| !b.written) && cs_bindings.iter().any(|b| b.written),
        "grouped-list implied switch-size and overriding conditional clear must both survive"
    );
    assert!(
        preserved.media.iter().any(|m| {
            m.bindings.iter().any(|b| {
                let row = preserved.binding(b);
                row.kind == BindingKind::Style && row.id == StyleId::ControlSize as u16
            })
        }),
        "@media clear overriding base size must survive"
    );
    let mut r = boot(
        "\
component App
  view
    select testId=\"sel\" -exact-control-size=\"small\"
      @media (min-width: 600px)
        -exact-control-size = \"unset\"
      option \"One\"
",
    );
    let sel = view_of(&r, "sel");
    r.set_viewport(500.0, 600.0).unwrap();
    assert_eq!(
        r.kernel().node(sel).unwrap().style.control_size,
        ControlSize::Small
    );
    assert!(r
        .kernel()
        .node(sel)
        .unwrap()
        .style
        .mask
        .has(StyleId::ControlSize));
    r.set_viewport(700.0, 600.0).unwrap();
    assert!(
        !r.kernel()
            .node(sel)
            .unwrap()
            .style
            .mask
            .has(StyleId::ControlSize),
        "@media unset clears the earlier base size at 700px"
    );

    // Partial @media override: `large` wins on [600, 800) and `unset` clears it at >= 800.
    let mut r_partial = boot(
        "\
component App
  view
    select testId=\"sel\"
      @media (min-width: 600px)
        -exact-control-size = \"large\"
      @media (min-width: 800px)
        -exact-control-size = \"unset\"
      option \"One\"
",
    );
    let sel_p = view_of(&r_partial, "sel");
    r_partial.set_viewport(500.0, 600.0).unwrap();
    assert!(!r_partial
        .kernel()
        .node(sel_p)
        .unwrap()
        .style
        .mask
        .has(StyleId::ControlSize));
    r_partial.set_viewport(700.0, 600.0).unwrap();
    assert_eq!(
        r_partial.kernel().node(sel_p).unwrap().style.control_size,
        ControlSize::Large
    );
    r_partial.set_viewport(900.0, 600.0).unwrap();
    assert!(!r_partial
        .kernel()
        .node(sel_p)
        .unwrap()
        .style
        .mask
        .has(StyleId::ControlSize));

    // A runtime `match` whose payload variable shadows an outer `"unset"` binding
    // stays active (`MaySet`) and is not pruned.
    let shadowed_match = contract::compile(
        "\
component App
  state dynOpt: option<string> = some(\"small\")
  view
    Child(x=\"unset\", opt=dynOpt)

component Child
  props
    x: string
    opt: option<string>
  derive outer = x
  view
    input value=\"\" -exact-control-size=(outer == \"never\" ? outer : match opt { case some(outer) => outer, case none => \"unset\" })
",
    )
    .unwrap();
    assert!(
        has_cs(&shadowed_match),
        "runtime match payload shadowing outer unset binding must stay active"
    );

    // A conditional `match` whose reachable `some` payload sets a real size stays active.
    let active_branch_match = contract::compile(
        "\
component App
  state flag = false
  view
    input value=\"\" -exact-control-size=(match (flag ? some(\"small\") : none) { case some(x) => x, case none => \"unset\" })
",
    )
    .unwrap();
    assert!(
        has_cs(&active_branch_match),
        "conditional match with reachable active some payload must stay active"
    );
}

#[test]
fn constant_folding_and_pruning_preserve_trapping_operands() {
    let trap_plan = |src: &str, expected_row: Option<&str>| {
        let plan = contract::compile(src).unwrap_or_else(|e| panic!("compile: {e}\n{src}"));
        match Runner::boot(
            plan,
            boxed(NoData),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        ) {
            Err(err) => {
                let msg = format!("{err:?}");
                assert!(
                    msg.contains("RangeCount"),
                    "expected RangeCount trap, got {msg}\n{src}"
                );
            }
            Ok(r) => {
                let journal: Vec<&str> = r.journal().collect();
                let trapped = journal.iter().any(|line| {
                    line.contains("trapped Trap(RangeCount")
                        && expected_row.is_none_or(|row| line.contains(row))
                });
                assert!(
                    trapped,
                    "expected RangeCount binding trap in journal, got {journal:?}\n{src}"
                );
            }
        }
    };

    // `some(range(n))` inside `match` must not fold away `range(-1)` on `type=`,
    // `some(range(n)) == none` must not fold away `range(-1)`, and `class=` / pruned
    // `-exact-control-size` expressions must likewise preserve trapping operands.
    let trap_type_src = "\
component App
  state n = -1
  view
    input type=((match some(range(n)) { case some(_) => true, case none => false }) ? \"text\" : \"search\")
";
    let plain_type_src = "\
component App
  state n = -1
  view
    input type=\"text\"
";
    assert_ne!(
        contract::compile(trap_type_src).unwrap().encode(),
        contract::compile(plain_type_src).unwrap().encode(),
        "trapping type expression must not collapse to literal type=\"text\""
    );
    trap_plan(trap_type_src, Some("type trapped"));

    trap_plan(
        "\
component App
  state n = -1
  view
    input type=((some(range(n)) == none) ? \"search\" : \"text\")
",
        Some("type trapped"),
    );

    trap_plan(
        "\
style A
  opacity = 1
style B
  opacity = 0.5
component App
  state n = -1
  view
    view class=((match some(range(n)) { case some(_) => true, case none => false }) ? A : B)
",
        Some("opacity trapped"),
    );

    trap_plan(
        "\
component App
  state n = -1
  view
    input value=\"\" -exact-control-size=(range(n).length > 0 ? \"unset\" : \"unset\")
",
        Some("control-size trapped"),
    );

    for trapping_clear in [
        "\
component App
  state n = -1
  view
    select -exact-control-size=(range(n).length > 0 ? \"unset\" : \"unset\")
      option \"One\"
",
        "\
component App
  state n = -1
  view
    input type=\"color\" value=\"#000000\" -exact-control-size=(range(n).length > 0 ? \"unset\" : \"unset\")
",
        "\
component App
  state n = -1
  view
    input type=\"file\" id=\"f\" -exact-control-size=(range(n).length > 0 ? \"unset\" : \"unset\")
",
    ] {
        trap_plan(trapping_clear, Some("control-size trapped"));
    }

    trap_plan(
        "\
component App
  state n = -1
  view
    input value=\"\" -exact-control-size=(match some(range(n)) { case some(_) => \"unset\", case none => \"unset\" })
",
        Some("control-size trapped"),
    );

    trap_plan(
        "\
component App
  state n = -1
  derive bad = range(n).length > 0
  view
    input value=\"\" -exact-control-size=(bad ? \"unset\" : \"unset\")
",
        None,
    );

    trap_plan(
        "\
component App
  state n = -1
  view
    Field(xs=range(n))
component Field
  props
    xs: number[]
  derive ok = (match some(xs) { case some(_) => true, case none => false })
  view
    input type=(ok ? \"text\" : \"search\")
",
        Some("type trapped"),
    );

    // Non-trapping input (`n = 2`) still boots and renders `"text"`.
    let ok = boot(
        "\
component App
  state n = 2
  view
    input testId=\"f\" type=((match some(range(n)) { case some(_) => true, case none => false }) ? \"text\" : \"search\") -exact-control-size=\"small\"
",
    );
    assert_eq!(
        ok.kernel()
            .node(view_of(&ok, "f"))
            .unwrap()
            .style
            .control_size,
        ControlSize::Small
    );
}

#[test]
fn folded_appearance_is_validated_against_element_keywords() {
    // `textfield` is refused with `lower-appearance` on non-text-field elements
    // whether written literally, concatenated, templated, matched, or inside `@media`.
    for bad in [
        app("select appearance=\"textfield\" -exact-control-size=\"small\"\n  option \"One\""),
        app("select appearance=(\"text\" + \"field\") -exact-control-size=\"small\"\n  option \"One\""),
        app("select appearance=(\"text\" + \"field\")\n  option \"One\""),
        app("select appearance=`${\"text\"}field` -exact-control-size=\"small\"\n  option \"One\""),
        app("select appearance=(match some(\"textfield\") { case some(x) => x, case none => \"auto\" }) -exact-control-size=\"small\"\n  option \"One\""),
        "component App\n  state flag = false\n  view\n    select appearance=(match (flag ? some(\"text\") : none) { case some(x) => x + \"field\", case none => \"auto\" }) -exact-control-size=\"small\"\n      option \"One\"\n".to_string(),
        app("select\n  @media (min-width: 600px)\n    appearance = \"textfield\"\n  option \"One\""),
        app("select -exact-control-size=\"small\"\n  @media (min-width: 600px)\n    appearance = \"textfield\"\n  option \"One\""),
        app("input type=\"checkbox\" appearance=(\"text\" + \"field\") -exact-control-size=\"small\""),
        app("column appearance=(\"text\" + \"field\")"),
        "\
component App
  view
    Pick(a=(\"text\" + \"field\"))
component Pick
  props
    a: string
  view
    select appearance=a -exact-control-size=\"small\"
      option \"One\"
"
        .to_string(),
    ] {
        let e = contract::compile(&bad).unwrap_err();
        assert_eq!(e.id, "lower-appearance", "{bad}: {e}");
    }

    // Unknown or wrongly-cased folded appearance keywords fail with `lower-attr-value`,
    // matching the literal rule.
    for bad in [
        app("select appearance=(\"bo\" + \"gus\") -exact-control-size=\"small\"\n  option \"One\""),
        app("select appearance=(\"AU\" + \"TO\") -exact-control-size=\"small\"\n  option \"One\""),
        app("select appearance=(\"bo\" + \"gus\")\n  option \"One\""),
    ] {
        let e = contract::compile(&bad).unwrap_err();
        assert_eq!(e.id, "lower-attr-value", "{bad}: {e}");
    }

    // Valid folded appearances (`"auto"`, `"unset"`, `""`) remain admitted on sized selects.
    for ok in [
        app("select appearance=(\"au\" + \"to\") -exact-control-size=\"small\"\n  option \"One\""),
        app("select appearance=(\"un\" + \"set\") -exact-control-size=\"small\"\n  option \"One\""),
        app("select appearance=(\"\" + \"\") -exact-control-size=\"small\"\n  option \"One\""),
    ] {
        contract::compile(&ok).unwrap_or_else(|e| panic!("expected compile:\n{ok}\n{e}"));
    }
}
