//! The search tab's words (LLP 1141.002 D1): `rel="search"` on a root tab.

use crate::warnings::{tabs, warned};

/// LLP 1141.002 D1: a root tab that says `rel="search"` is the app's search
/// tab. Written last it compiles quietly; anywhere else, or a second one,
/// is named. `rel` off a tab, a link or a form, and `role="search"` on a
/// tab, are refused with their repair.
#[test]
fn a_search_tab_is_written_last_and_once() {
    const HOME: &str = "  button role=\"tab\" aria-controls=\"panel-home\" aria-selected=true";
    const MORE: &str = "  button role=\"tab\" aria-controls=\"panel-more\" aria-selected=false";
    let last = tabs(&format!(
        "{HOME}\n    text \"Home\"\n{MORE} rel=\"search\"\n    text \"Search\""
    ));
    assert_eq!(warned(&last), []);
    let first = tabs(&format!(
        "{HOME} rel=\"Search\"\n    text \"Home\"\n{MORE}\n    text \"More\""
    ));
    assert_eq!(warned(&first), [("lower-search-tab-last".to_string(), 13)]);
    let both = tabs(&format!(
        "{HOME} rel=\"search\"\n    text \"Home\"\n{MORE} rel=\"search\"\n    text \"More\""
    ));
    assert_eq!(
        warned(&both),
        [
            ("lower-search-tab-second".to_string(), 15),
            ("lower-search-tab-last".to_string(), 13)
        ]
    );
    // Other link types say nothing about search.
    let other = tabs(&format!(
        "{HOME} rel=\"help\"\n    text \"Home\"\n{MORE}\n    text \"More\""
    ));
    assert_eq!(warned(&other), []);
    let off_tab = tabs(&format!(
        "{HOME}\n    text \"Home\" rel=\"search\"\n{MORE}\n    text \"More\""
    ));
    let e = contract::compile(&off_tab)
        .expect_err("rel on a text")
        .to_string();
    assert!(
        e.contains("lower-attr-tag") && e.contains("`rel` belongs to `link` and `form`"),
        "{e}"
    );
    let role = tabs(&format!("  button role=\"search\" aria-controls=\"panel-home\"\n    text \"Home\"\n{MORE}\n    text \"More\""));
    let e = contract::compile(&role)
        .expect_err("role=search on a tab")
        .to_string();
    assert!(
        e.contains("keep `role=\"tab\"`; write `rel=\"search\"`"),
        "{e}"
    );
}

/// LLP 1156.006.000 D1: a root tab bar that some branch leaves out is named,
/// with `display="none"` as the way to hide it; one that every branch draws,
/// or that hides by its `display`, is not.
#[test]
fn a_tab_bar_some_branch_leaves_out_is_named() {
    let app = tabs(
        "  button role=\"tab\" aria-controls=\"panel-home\" aria-selected=true\n    text \"Home\"\n  button role=\"tab\" aria-controls=\"panel-more\" aria-selected=false\n    text \"More\"",
    );
    assert_eq!(warned(&app), []);
    let (head, bar) = app.split_once("      row role=\"tablist\"\n").unwrap();
    let bar = format!(
        "        row role=\"tablist\"\n{}",
        bar.lines().map(|l| format!("  {l}\n")).collect::<String>()
    );
    let named = [("lower-tablist-conditional".to_string(), 13)];
    let hidden = format!("{head}      if nav.tab == \"home\"\n{bar}");
    assert_eq!(warned(&hidden), named);
    let (_, warnings) = contract::compile_warned(&hidden);
    assert!(
        warnings[0]
            .message
            .contains("hide it with `display=\"none\"`"),
        "{warnings:?}"
    );
    let repeated = format!("{head}      for x in nav.tabs key=x.name\n{bar}");
    assert_eq!(warned(&repeated), named);
    let either = format!("{head}      if nav.tab == \"home\"\n{bar}      else\n{bar}");
    assert_eq!(warned(&either), []);
    let styled = app.replace(
        "row role=\"tablist\"",
        "row role=\"tablist\" display=(nav.tab == \"home\" ? \"flex\" : \"none\")",
    );
    assert_eq!(warned(&styled), []);
}

/// Issue #2780: a single `role="tab"` with `aria-controls=""` (directly or via
/// a typed component prop) is omitted at runtime, so it is not a panel tab and
/// does not emit `lower-single-tab`.
#[test]
fn a_single_tab_with_empty_aria_controls_is_not_a_panel_tab_bar() {
    let empty_one = r#"component App
  view
    column
      row role="tablist"
        button "Only" role="tab" aria-controls=""
"#;
    assert_eq!(warned(empty_one), []);

    let forwarded = r#"component App
  state open = false
  view
    column
      row role="tablist"
        Tab(controls="", open=open)

component Tab
  props
    controls: string
    open: bool
  view
    button "Only" role="tab" aria-controls=(open ? controls : "")
"#;
    assert_eq!(warned(forwarded), []);
}

/// `aria-controls=""` names no panel and is left out at runtime, so a search
/// landmark that writes it is no tab; one whose `aria-controls` may name a
/// panel is still refused as one.
#[test]
fn a_search_landmark_whose_aria_controls_is_empty_is_no_tab() {
    let search = |controls: &str| {
        format!("component App\n  state open = false\n  state target = \"results\"\n  view\n    column role=\"search\" aria-controls={controls}\n      text \"Search\"\n")
    };
    for empty in [
        "\"\"",
        "`${\"\"}`",
        "(open ? \"\" : \"\")",
        "`${open ? \"\" : \"\"}`",
        "(match some(\"\") { case some(v) => v, case none => \"\" })",
    ] {
        contract::compile(&search(empty)).unwrap_or_else(|e| panic!("{empty}: {e}"));
    }
    let forwarded = |controls: &str| {
        format!(
            "component App\n  state open = false\n  view\n    SearchBox(controls={controls}, open=open)\n\ncomponent SearchBox\n  props\n    controls: string\n    open: bool\n  view\n    column role=\"search\" aria-controls=(open ? controls : \"\")\n      text \"Search\"\n"
        )
    };
    contract::compile(&forwarded("\"\"")).unwrap_or_else(|e| panic!("{e}"));
    let optional = |target: &str, none_arm: &str| {
        format!(
            "component App\n  view\n    Search(target={target})\n\ncomponent Search\n  props\n    target: option<string>\n  view\n    column role=\"search\" aria-controls=(match target {{ case some(v) => v, case none => {none_arm} }})\n      text \"Search\"\n"
        )
    };
    contract::compile(&optional("none", "\"\"")).unwrap_or_else(|e| panic!("none: {e}"));
    contract::compile(&optional("some(\"\")", "\"panel-home\""))
        .unwrap_or_else(|e| panic!("some empty: {e}"));
    for nonempty in [
        search("target"),
        forwarded("\"panel-home\""),
        optional("some(\"panel-home\")", "\"\""),
        optional("none", "\"panel-home\""),
    ] {
        let e = contract::compile(&nonempty)
            .expect_err("an aria-controls that may name a panel")
            .to_string();
        assert!(
            e.contains("keep `role=\"tab\"`; write `rel=\"search\"`"),
            "{e}"
        );
    }
}
