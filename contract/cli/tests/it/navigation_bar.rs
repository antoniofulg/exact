//! LLP 1115.000 D5.2: no navigation bar is something a route says.
//! `navigationBar` is a route's prop, `"none"` or `"auto"`; a literal with
//! any other word is refused, and so is the attribute anywhere but on a
//! route, where no host would read it.

use crate::source::{boxed, NoData};
use exact_kernel::{Kernel, NodeType, PropId};
use exact_runner::Runner;

/// A stack of two routes; `root`, `route` and `inner` are attributes of the
/// navigation root, of each route and of a box inside each.
fn stack(root: &str, route: &str, inner: &str) -> String {
    format!(
        "routes nav\n  home \"/\"\n    viewer \"/viewer\"\ncomponent App\n  view\n    main navigationKey=`${{top(nav).id}}` {root}\n      for e in stack(nav) key=e.id\n        column navigationKey=`${{e.id}}` testId=`route-${{e.name}}` position=\"absolute\" inset=0 {route}\n          column {inner}\n            text e.name\n"
    )
}

#[test]
fn a_route_says_it_has_no_bar_and_the_word_reaches_the_host() {
    let src = stack(
        "",
        "navigationBar=(e.name == \"viewer\" ? \"none\" : \"auto\")",
        "",
    );
    let plan = contract::bake(contract::compile(&src).unwrap(), boxed(NoData)).unwrap();
    let r = Runner::boot(
        plan,
        boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        "/viewer",
    )
    .unwrap();
    let bar = |id: &str| {
        let k = r.kernel();
        k.node_by_key(k.find_by_test_id(id)[0])
            .unwrap()
            .props
            .str(PropId::NavigationBar)
            .map(str::to_string)
    };
    assert_eq!(bar("route-home").as_deref(), Some("auto"));
    assert_eq!(bar("route-viewer").as_deref(), Some("none"));
    // A literal on every route, and none at all (the default).
    for route in ["navigationBar=\"none\"", "navigationBar=\"auto\"", ""] {
        contract::compile(&stack("", route, "")).unwrap_or_else(|e| panic!("{route}: {e}"));
    }
}

#[test]
fn a_literal_outside_none_and_auto_is_refused() {
    for value in ["hidden", "false", "", "None", "none auto"] {
        let error =
            contract::compile(&stack("", &format!("navigationBar=\"{value}\""), "")).unwrap_err();
        assert_eq!(error.id, "lower-attr-value", "{value:?}: {error}");
        assert!(
            error.message.contains("`navigationBar` takes \"none\"")
                && error.message.contains("\"auto\""),
            "{value:?}: {error}"
        );
    }
}

#[test]
fn off_a_route_the_attribute_is_refused_naming_where_it_belongs() {
    // On the navigation root (a guess at "no bars in this app") and on a box
    // inside a screen, no host reads it: the screen would keep its bar.
    for (root, inner, on) in [
        ("navigationBar=\"none\"", "", "the navigation root"),
        (
            "",
            "navigationBar=\"none\"",
            "an element with no `navigationKey`",
        ),
    ] {
        let error = contract::compile(&stack(root, "", inner)).unwrap_err();
        assert_eq!(error.id, "lower-route-bar", "{error}");
        assert!(
            error.message.contains(on) && error.message.contains("belongs to a route"),
            "{error}"
        );
        assert_eq!(
            error.span.line,
            if inner.is_empty() { 6 } else { 9 },
            "{error}"
        );
    }
    // With no navigation root at all it is as misplaced.
    let error = contract::compile("component App\n  view\n    column navigationBar=\"none\"\n")
        .unwrap_err();
    assert_eq!(error.id, "lower-route-bar", "{error}");
}

#[test]
fn detail_search_placement_reaches_the_host_only_on_paired_header_search() {
    let field = r#"input type="search" aria-controls="results" testId="search""#;
    let attr = r#"searchResultsPlacement="detail""#;
    let source = |field: &str, parent: &str| {
        stack("", "", "").replace(
            "column \n",
            &format!("{parent}\n            {field}\n          column id=\"results\"\n"),
        )
    };
    let src = source(&format!("{field} {attr}"), "header");
    let plan = contract::bake(contract::compile(&src).unwrap(), boxed(NoData)).unwrap();
    let runner = Runner::boot(
        plan,
        boxed(NoData),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let kernel = runner.kernel();
    let search = kernel
        .node_by_key(kernel.find_by_test_id("search")[0])
        .unwrap();
    assert_eq!(
        search.props.str(PropId::SearchResultsPlacement),
        Some("detail")
    );
    assert_eq!(
        search.props.str(PropId::AccessibilityControls),
        Some("results")
    );
    for (parent, field, diagnostic) in [
        ("column", format!("{field} {attr}"), "lower-attr-tag"),
        (
            "header",
            format!("input type=\"text\" aria-controls=\"results\" {attr}"),
            "lower-attr-tag",
        ),
        (
            "header",
            format!("input type=\"search\" {attr}"),
            "lower-attr-tag",
        ),
        (
            "header",
            format!("input type=\"search\" aria-controls=\"\" {attr}"),
            "lower-attr-tag",
        ),
        (
            "header",
            format!(
                "input type=\"search\" aria-controls=(e.name == \"viewer\" ? \"\" : \"\") {attr}"
            ),
            "lower-attr-tag",
        ),
        (
            "header",
            format!("{field} searchResultsPlacement=\"sidebar\""),
            "lower-attr-value",
        ),
    ] {
        assert_eq!(
            contract::compile(&source(&field, parent)).unwrap_err().id,
            diagnostic
        );
    }
}

/// A button that presses nothing and opens no popover is no item of the iOS
/// bar and is hidden with the header (euxy port 14's "● Clock" readout):
/// the warning says so and names a readout's `role="status"`.
#[test]
fn a_header_button_that_presses_nothing_is_named() {
    let header = "header\n            text \"Log\" role=\"heading\" aria-level=2\n            button aria-label=\"Clock\"\n              text \"● Clock\"";
    let src = stack("", "", "").replace("column \n", &format!("{header}\n          column\n"));
    let (result, warnings) = contract::compile_warned(&src);
    result.unwrap();
    let ids: Vec<_> = warnings
        .iter()
        .map(|w| (w.id.as_str(), w.span.line))
        .collect();
    assert_eq!(ids, [("lower-header-unplaced", 11)], "{src}");
    let says = &warnings[0].message;
    assert!(
        says.starts_with(
            "a `button` that presses nothing in this route's `header` is not shown on iOS"
        ),
        "{says}"
    );
    assert!(
        says.contains("give a status `role=\"status\"`")
            && says.contains("say `navigationBar=\"none\"` on the route's element"),
        "{says}"
    );
    // A disabled one is UIKit's disabled bar item, shown dimmed: no warning.
    let disabled = src.replace("button aria-label", "button disabled=true aria-label");
    let (result, warnings) = contract::compile_warned(&disabled);
    result.unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    // One that says it is not disabled is still no item.
    let enabled = src.replace("button aria-label", "button disabled=false aria-label");
    let (result, warnings) = contract::compile_warned(&enabled);
    result.unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

/// A symbol image in the heading's own flex row is drawn in the iOS title,
/// before or after its text (`HeaderTitle`): no warning names it. One in a
/// column, a picture, or one beside a text the title does not take is.
#[test]
fn a_symbol_beside_the_heading_in_its_row_is_the_titles() {
    let header = |row: &str, image: &str, extra: &str| {
        format!("header display=\"flex\" align-items=\"center\"\n            {row}\n              image \"{image}\"\n              text \"Detail\" role=\"heading\" aria-level=2{extra}")
    };
    let unplaced = |header: String| {
        let src = stack("", "", "").replace("column \n", &format!("{header}\n          column\n"));
        let (result, warnings) = contract::compile_warned(&src);
        result.unwrap();
        warnings
            .iter()
            .filter(|w| w.id == "lower-header-unplaced")
            .map(|w| w.span.line)
            .collect::<Vec<_>>()
    };
    assert!(unplaced(header("row align-items=\"center\" gap=6", "symbol:add", "")).is_empty());
    assert!(unplaced(header("box display=\"flex\"", "symbol:add", "")).is_empty());
    assert_eq!(unplaced(header("column", "symbol:add", "")), [11]);
    assert_eq!(unplaced(header("row", "photo.png", "")), [11]);
    let beside = "\n              text \"draft\"";
    assert_eq!(
        unplaced(header("row", "symbol:add", beside)),
        [11],
        "a text in the row is the subtitle"
    );
}

/// Issue #364: a route's first `header` that holds buttons and no heading is
/// the bar with no title, so the compiler says nothing of it; one that also
/// holds a text is not, and `lower-header-no-bar` names the text and both
/// repairs.
#[test]
fn a_header_of_buttons_alone_is_the_bar_and_one_with_a_text_is_named() {
    let route = |header: &str| {
        let header: String = header.lines().map(|l| format!("          {l}\n")).collect();
        format!("routes nav\n  home \"/\"\ncomponent App\n  state n = 0\n  action go\n    n = n + 1\n  view\n    main navigationKey=`${{top(nav).id}}` width=\"100%\" height=\"100%\"\n      for e in stack(nav) key=e.id\n        column navigationKey=`${{e.id}}` position=\"absolute\" inset=0\n          header\n{header}          scroll flex=1\n            text \"body\"\n")
    };
    for header in [
        "  button press=go aria-label=\"Add\"\n    image \"symbol:add\"",
        "  row\n    button press=go aria-label=\"Add\"\n      image \"symbol:add\"\n  view flex=1\n  text \"Live\" role=\"status\"",
    ] {
        assert_eq!(crate::warnings::warned(&route(header)), [], "{header}");
    }
    let src =
        route("  text \"Inbox\"\n  button press=go aria-label=\"Add\"\n    image \"symbol:add\"");
    assert_eq!(
        crate::warnings::warned(&src),
        [("lower-header-no-bar".to_string(), 11)]
    );
    let (_, warnings) = contract::compile_warned(&src);
    let m = &warnings[0].message;
    assert!(
        m.contains("holds no heading, and this text in it is not a bar item")
            && m.contains("one `text role=\"heading\"`")
            && m.contains("a header of buttons alone is the bar"),
        "{m}"
    );
    // A text with no words is no spacer to the bar: the warning names the one that is.
    let (_, warnings) = contract::compile_warned(&route(
        "  text \"\" flex=1\n  button press=go aria-label=\"Add\"\n    image \"symbol:add\"",
    ));
    let m = &warnings[0].message;
    assert!(
        m.contains("this `text` with no words in it is not a bar item")
            && m.contains("Write a spacer as `view flex=1`"),
        "{m}"
    );
    // A heading that presses is still the heading, as the kernel's bar
    // reads it: one is the title, the text after it its subtitle, and two
    // are two headings.
    let heading = "  text \"Inbox\" role=\"heading\" press=go\n";
    let subtitle = format!("{heading}  text \"3 unread\"\n");
    assert_eq!(crate::warnings::warned(&route(&subtitle)), []);
    let (_, warnings) = contract::compile_warned(&route(&heading.repeat(2)));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].message.contains("holds 2 headings"),
        "{}",
        warnings[0].message
    );
}

/// LLP 1141.004 D5, `header-item-left-out`: for each target the app ships
/// whose bar has no place for a header element, that element, named with
/// the targets, in source order; information, not a problem.
#[test]
fn a_header_element_a_targets_bar_has_no_place_for_is_named() {
    let app = |header: &str| {
        format!("routes nav\n  home \"/\"\ncomponent App\n  state n = 0\n  action go\n    n = n + 1\n  view\n    main navigationKey=`${{top(nav).id}}` width=\"100%\" height=\"100%\"\n      for e in stack(nav) key=e.id\n        column navigationKey=`${{e.id}}` position=\"absolute\" inset=0\n          header display=\"flex\"\n            text \"Car\" role=\"heading\" aria-level=1\n{header}          text \"body\"\n")
    };
    let said = |name: &str, targets: &str, view: &str| -> Vec<String> {
        let dir =
            crate::scratch::Scratch::new(format!("exact2-left-out-{name}-{}", std::process::id()));
        std::fs::write(dir.join("app.json"), format!("{{\"app\": {{\"id\": \"dev.test.bar\", \"name\": \"Bar\"}}, \"host\": {{{targets}}}}}")).unwrap();
        std::fs::write(dir.join("app.contract"), view).unwrap();
        let (plan, warnings) = contract::compile_path_all_warned(&dir.at("app.contract"), false);
        plan.unwrap_or_else(|e| panic!("{e:?}"));
        warnings
            .iter()
            .filter(|w| w.id == "header-item-left-out")
            .map(|w| w.message.clone())
            .collect()
    };
    let all = "\"android\": {}, \"macos\": {}";
    // A readout of words the Mac draws, and a spinner it has no place for:
    // each left out on Android, and the spinner sends the Mac's header to
    // the page, said once.
    let words = app("            row role=\"status\" aria-label=\"Live\"\n              text \"Live\"\n            progress\n");
    assert_eq!(
        said("web", "\"web\": {}", &words),
        Vec::<String>::new(),
        "the web draws them"
    );
    let both = said("all", all, &words);
    assert_eq!(both.len(), 3, "{both:?}");
    assert!(
        both[0].starts_with("this readout")
            && both[0].contains("is a bar item on iOS, drawn as written")
            && both[0].contains("android")
            && !both[0].contains("macos"),
        "{}",
        both[0]
    );
    assert!(
        both[1].starts_with(
            "this `progress` in this route's `header` has no place in the bar on android"
        ) && both[1].contains(", and it is left out"),
        "{}",
        both[1]
    );
    assert!(
        both[2].starts_with("on macos") && both[2].contains("whole header is drawn in the page"),
        "{}",
        both[2]
    );
    // Inside an `if`, as the guide's spinner is: a readout holding a spinner,
    // left out on Android, and no face for the Mac's toolbar; a button whose
    // face iOS hosts is an action everywhere; what its author keeps in the
    // page is no item.
    let more = app("            if true\n              row role=\"status\" aria-label=\"Updating\"\n                progress\n            button press=go aria-label=\"Live\"\n              column width=6 height=6 background-color=\"#0a0\"\n              text \"Live\"\n            progress appearance=\"none\"\n");
    let said_more = said("more", all, &more);
    assert_eq!(said_more.len(), 2, "{said_more:?}");
    assert!(
        said_more[0].starts_with("this readout") && said_more[0].contains("android"),
        "{}",
        said_more[0]
    );
    assert!(
        said_more[1].starts_with("on macos")
            && said_more[1].contains("a readout holding more than words"),
        "{}",
        said_more[1]
    );
    // A text in a box after the heading is the Mac's window subtitle; a
    // `progress` that is itself the readout is no face for its toolbar.
    let boxed = said(
        "boxed",
        "\"macos\": {}",
        &app("            column\n              text \"On time\"\n"),
    );
    assert_eq!(boxed, Vec::<String>::new(), "the window's subtitle");
    let spun = said(
        "spun",
        "\"macos\": {}",
        &app("            progress role=\"status\" aria-label=\"Updating\"\n"),
    );
    assert_eq!(spun.len(), 1, "{spun:?}");
    assert!(
        spun[0].contains("a readout holding more than words"),
        "{}",
        spun[0]
    );
    // Arms of a choice never show together: a search field in each is no
    // second one, and a heading in each with a spinner after them is one
    // heading, the spinner still named.
    let arms = |name: &str, targets: &str, header: &str| -> Vec<(String, String)> {
        let dir =
            crate::scratch::Scratch::new(format!("exact2-arms-{name}-{}", std::process::id()));
        std::fs::write(dir.join("app.json"), format!("{{\"app\": {{\"id\": \"dev.test.bar\", \"name\": \"Bar\"}}, \"host\": {{{targets}}}}}")).unwrap();
        std::fs::write(dir.join("app.contract"), format!("routes nav\n  home \"/\"\ncomponent App\n  state q = \"\"\n  state on = true\n  action typed(v: string)\n    q = v\n  view\n    main navigationKey=`${{top(nav).id}}` width=\"100%\" height=\"100%\"\n      for e in stack(nav) key=e.id\n        column navigationKey=`${{e.id}}` position=\"absolute\" inset=0\n          header display=\"flex\"\n{header}          text \"body\"\n")).unwrap();
        let (plan, warnings) = contract::compile_path_all_warned(&dir.at("app.contract"), false);
        plan.unwrap_or_else(|e| panic!("{e:?}"));
        warnings
            .iter()
            .filter(|w| w.id.starts_with("lower-header") || w.id == "header-item-left-out")
            .map(|w| (w.id.to_string(), w.message.clone()))
            .collect()
    };
    let phones = "\"android\": {}";
    let searches = arms("search", phones, "            text \"Car\" role=\"heading\" aria-level=1\n            if on\n              input type=\"search\" value=q input=typed\n            else\n              input type=\"search\" value=q input=typed\n");
    assert_eq!(
        searches,
        Vec::<(String, String)>::new(),
        "one search field whichever arm shows"
    );
    let headed = arms("headed", phones, "            if on\n              text \"Car\" role=\"heading\" aria-level=1\n            else\n              text \"Van\" role=\"heading\" aria-level=1\n            progress\n");
    assert_eq!(headed.len(), 1, "{headed:?}");
    assert!(
        headed[0].0 == "header-item-left-out" && headed[0].1.starts_with("this `progress`"),
        "{headed:?}"
    );
    // A search field after one in each arm is the second whichever shows; a
    // subtitle in each arm is the Mac's one subtitle.
    let second = arms("second", phones, "            text \"Car\" role=\"heading\" aria-level=1\n            if on\n              input type=\"search\" value=q input=typed\n            else\n              input type=\"search\" value=q input=typed\n            input type=\"search\" value=q input=typed\n");
    assert_eq!(second.len(), 1, "{second:?}");
    assert!(
        second[0].0 == "lower-header-unplaced"
            && second[0].1.contains("a second `input type=\"search\"`"),
        "{second:?}"
    );
    let mac = "\"macos\": {}";
    let subtitled = arms("subtitled", mac, "            text \"Car\" role=\"heading\" aria-level=1\n            if on\n              text \"On time\"\n            else\n              text \"Late\"\n");
    assert_eq!(
        subtitled,
        Vec::<(String, String)>::new(),
        "one subtitle whichever arm shows"
    );
    let after = arms("after", mac, "            text \"Car\" role=\"heading\" aria-level=1\n            if on\n              text \"On time\"\n            else\n              text \"Late\"\n            text \"Platform 2\"\n");
    assert_eq!(after.len(), 1, "{after:?}");
    assert!(
        after[0]
            .1
            .contains("a text that is neither its heading nor the one after it"),
        "{after:?}"
    );
    let inside = arms("inside", phones, "            text \"Car\" role=\"heading\" aria-level=1\n            input type=\"search\" value=q input=typed\n            if on\n              input type=\"search\" value=q input=typed\n");
    assert_eq!(inside.len(), 1, "{inside:?}");
    assert!(inside[0].0 == "lower-header-unplaced", "{inside:?}");
    // The Mac's toolbar draws a symbol readout, and makes segments only of
    // two or more titled tabs.
    let symbol = arms("symbol", mac, "            text \"Car\" role=\"heading\" aria-level=1\n            image \"symbol:add\" role=\"status\" aria-label=\"New\"\n");
    assert_eq!(
        symbol,
        Vec::<(String, String)>::new(),
        "a symbol readout is drawn"
    );
    let tab = |n: usize| {
        "              button role=\"tab\" press=typed(\"a\")\n                text \"A\"\n"
            .repeat(n)
    };
    let tablist = |n: usize| {
        format!("            text \"Car\" role=\"heading\" aria-level=1\n            row role=\"tablist\"\n{}", tab(n))
    };
    assert_eq!(
        arms("tabs", mac, &tablist(2)),
        Vec::<(String, String)>::new(),
        "two titled tabs are segments"
    );
    let one = arms("tab", mac, &tablist(1));
    assert_eq!(one.len(), 1, "{one:?}");
    assert!(
        one[0].1.contains("a tablist that is not two or more tabs"),
        "{one:?}"
    );
    // What a title button its author keeps holds stays in the page, hidden
    // by nothing, a second search field in it too.
    let kept = arms("kept", phones, "            button press=typed(\"t\") appearance=\"none\"\n              text \"Car\" role=\"heading\" aria-level=1\n              progress\n              input type=\"search\" value=q input=typed\n              input type=\"search\" value=q input=typed\n");
    assert_eq!(kept, Vec::<(String, String)>::new(), "kept in the page");
    // A message about a place holds however the choices go: two search
    // fields after a heading in each arm, the second hidden; a search field
    // in each of two `if`s, which may never show together, given the benefit.
    let headed_twice = arms("headed-twice", phones, "            if on\n              text \"Car\" role=\"heading\" aria-level=1\n            else\n              text \"Van\" role=\"heading\" aria-level=1\n            input type=\"search\" value=q input=typed\n            input type=\"search\" value=q input=typed\n");
    assert_eq!(headed_twice.len(), 1, "{headed_twice:?}");
    assert!(
        headed_twice[0].0 == "lower-header-unplaced",
        "{headed_twice:?}"
    );
    let apart = arms("apart", phones, "            text \"Car\" role=\"heading\" aria-level=1\n            if on\n              input type=\"search\" value=q input=typed\n            if !on\n              input type=\"search\" value=q input=typed\n");
    assert_eq!(apart, Vec::<(String, String)>::new(), "the benefit");
    // The Mac's toolbar has one search field, and a tab's title is its words,
    // not its `aria-label`; words chosen by an `if` are given the benefit.
    let searched = arms("searched", mac, "            text \"Car\" role=\"heading\" aria-level=1\n            input type=\"search\" value=q input=typed\n            input type=\"search\" value=q input=typed\n");
    assert!(
        searched
            .iter()
            .any(|(id, m)| id == "header-item-left-out" && m.contains("a second search field")),
        "{searched:?}"
    );
    let blank = "              button role=\"tab\" press=typed(\"b\") aria-label=\"B\"\n                text \"\"\n";
    let blank = arms("blank", mac, &format!("{}{blank}", tablist(1)));
    assert_eq!(blank.len(), 1, "{blank:?}");
    assert!(
        blank[0]
            .1
            .contains("a tablist that is not two or more tabs"),
        "{blank:?}"
    );
    let chosen = "              button role=\"tab\" press=typed(\"b\")\n                if on\n                  text \"B\"\n                else\n                  text \"C\"\n";
    assert_eq!(
        arms("chosen", mac, &format!("{}{chosen}", tablist(1))),
        Vec::<(String, String)>::new(),
        "either title"
    );
    // Beside a tablist's segments a line of glyphs is an item of its own,
    // which Android leaves out.
    let lined = arms(
        "lined",
        phones,
        &format!(
            "{}            row\n              image \"symbol:add\"\n              text \"Muted\"\n",
            tablist(2)
        ),
    );
    assert_eq!(lined.len(), 1, "{lined:?}");
    assert!(
        lined[0].1.starts_with("this line of glyphs") && lined[0].1.contains("android"),
        "{lined:?}"
    );
    assert!(contract_lower::warning_rank::information(
        "header-item-left-out"
    ));
}

pub(crate) fn warned_header(
    name: &str,
    targets: &str,
    root_attrs: &str,
    header_attrs: &str,
    header: &str,
) -> contract::Warned {
    let dir = crate::scratch::Scratch::new(format!("exact2-header-{name}-{}", std::process::id()));
    std::fs::write(
        dir.join("app.json"),
        format!(
            "{{\"app\": {{\"id\": \"dev.test.bar\", \"name\": \"Bar\"}}, \"host\": {{{targets}}}}}"
        ),
    )
    .unwrap();
    let source = format!(
        "style AvatarBox\n  width=32\n  height=32\n  border-radius=16\n  background-color=\"-exact-fill\"\nstyle Gone\n  display=\"none\"\nstyle Kept\n  appearance=\"none\"\nroutes nav\n  home \"/\"\ncomponent App\n  state on = true\n  state more = false\n  action go\n    more = !more\n  view\n    main navigationKey=`${{top(nav).id}}`{root_attrs}\n      for e in stack(nav) key=e.id\n        column navigationKey=`${{e.id}}`\n          header{header_attrs}\n{header}          text \"Body\"\ncomponent CarHeading\n  view\n    text \"Car\" role=\"heading\"\n"
    );
    std::fs::write(dir.join("app.contract"), source).unwrap();
    contract::compile_path_all_warned(&dir.at("app.contract"), false)
}

pub(crate) fn compile_header(
    name: &str,
    targets: &str,
    header: &str,
) -> (Vec<String>, Vec<(String, String)>) {
    header_diagnostics(name, warned_header(name, targets, "", "", header))
}

fn header_diagnostics(
    name: &str,
    (plan, warnings): contract::Warned,
) -> (Vec<String>, Vec<(String, String)>) {
    let errors = plan
        .err()
        .into_iter()
        .flatten()
        .map(|e| {
            assert_eq!(e.id, "lower-header-item", "{name}: {e:?}");
            e.message
        })
        .collect();
    let warnings = warnings
        .into_iter()
        .filter(|w| w.id.starts_with("lower-header") || w.id == "header-item-left-out")
        .map(|w| (w.id.to_string(), w.message))
        .collect();
    (errors, warnings)
}

#[test]
fn a_header_counts_headings_per_rendering() {
    let ios = "\"ios\": {}";
    let chosen = "            if on\n              text \"Car\" role=\"heading\"\n            else\n              text \"Van\" role=\"heading\"\n";
    let second = chosen.replace("if on", "if more");
    let row = "            progress\n";
    for (name, header, count) in [
        ("two-choices", format!("{chosen}{second}{row}"), 0),
        ("two-or-more", format!("{chosen}{second}            if on\n              text \"Bike\" role=\"heading\"\n{row}"), 0),
        ("one-choice", format!("{chosen}{row}"), 1),
        ("unrelated-choice", format!("{chosen}            if more\n              column\n{row}"), 1),
        ("nested-choice", format!("            if more\n              text \"Bike\" role=\"heading\"\n            else\n{}{row}", chosen.lines().map(|line| format!("  {line}\n")).collect::<String>()), 1),
        ("untitled-choice", "            if on\n              button press=go\n                progress\n".to_string(), 1),
    ] {
        let (errors, warnings) = compile_header(name, ios, &header);
        assert_eq!(errors.len(), count, "{name}: {errors:?}");
        if let Some(message) = match name {
            "two-choices" => Some("holds 2 headings"),
            "two-or-more" => Some("holds at least 2 headings"),
            _ => None,
        } {
            assert_eq!(warnings.len(), 1, "{warnings:?}");
            assert_eq!(warnings[0].0, "lower-header-no-bar");
            assert!(warnings[0].1.contains(message), "{warnings:?}");
        }
    }
}

#[test]
fn a_header_without_its_optional_heading_has_the_rules_of_an_untitled_bar() {
    let heading = r#"text "Car" role="heading""#;
    let optional = format!("if on|  {heading}");
    let button = "button press=go|  progress";
    let search = r#"input type="search" press=go"#;
    let kept = r#"progress appearance="none""#;
    let kept_button = r#"button press=go appearance="none"|  progress"#;
    let names_progress = "holds no heading, and this `progress`";
    let mut failed = Vec::new();
    for (name, parts, error, warning_text) in [
        ("optional-heading", format!("{optional}|{button}"), "this button, whose face", ""),
        ("opposite-arm", format!("{optional}|else|  button press=go|    progress"), "this button, whose face", ""),
        ("separate-choice", format!("{optional}|if more|  button press=go|    progress"), "this button, whose face", ""),
        ("readout", format!(r#"{optional}|row role="status"|  button press=go|    text "x""#), "a button in a readout", ""),
        ("search-after-optional-heading", format!("{optional}|{search}"), "", ""),
        ("search-after-heading", format!("{heading}|{search}"), "", ""),
        ("search-alone", search.into(), "", ""),
        ("upper-case-search", format!(r#"{heading}|input type="SEARCH" press=go"#), "", ""),
        ("computed-search", format!(r#"{heading}|input type=(on ? "text" : "search") press=go"#), "", ""),
        ("computed-search-only", format!(r#"{heading}|input type=(on ? "search" : "SEARCH") press=go"#), "", ""),
        ("computed-pressable-field", format!(r#"{heading}|input type=(on ? "text" : "password") press=go"#), "this `input`, which presses", ""),
        ("computed-field-type", format!(r#"{optional}|else|  input type=(on ? "text" : "password")|  button press=go|    progress"#), "", ""),
        ("class-may-hide", format!("{optional}|else|  button press=go class=(on ? AvatarBox : Gone)|    progress"), "", ""),
        ("class-may-hide-link", format!(r#"{optional}|else|  link href="/x" class=(on ? AvatarBox : Gone)|    progress"#), "", ""),
        ("class-hides", format!("{optional}|else|  button press=go class=Gone|    progress"), "", ""),
        ("visibility-hides", format!(r#"{optional}|else|  button press=go visibility="hidden"|    progress|  button press=go|    text "Save""#), "", ""),
        ("class-hides-readout-child", format!(r#"{optional}|else|  row role="status"|    text "Ready"|    button class=Gone press=go|      text "Retry""#), "", ""),
        ("class-may-hide-box", format!("{optional}|else|  column class=(on ? AvatarBox : Gone)|    button press=go|      progress"), "", ""),
        ("disabled-may-be-idle", format!("{optional}|else|  button disabled=on|    progress"), "", ""),
        ("href-may-be-empty", format!(r#"{optional}|else|  link href=(on ? "/next" : "")|    progress"#), "", ""),
        ("popover-target-may-be-empty", format!(r#"{optional}|else|  button popovertarget=(on ? "menu" : "")|    progress|  column id="menu" popover="auto""#), "", ""),
        ("appearance-may-be-kept", format!(r#"{optional}|else|  row press=go appearance=(on ? "auto" : "none")|    progress"#), "", ""),
        ("second-search-may-show", format!(r#"{optional}|else|  if more|    input type="search"|    button press=go|      progress|  input type="search""#), "", ""),
        ("idle-button-holds-heading", format!("button|  if on|    {heading}|  else|    button press=go|      progress"), "", ""),
        ("readout-holds-heading", format!(r#"row role="status"|  if on|    {heading}|button press=go|  text "Save""#), "", ""),
        ("kept-sibling", format!("{optional}|else|  button press=go|    progress|{kept}"), "", ""),
        ("kept-sibling-without-heading", format!("{kept}|{button}"), "", names_progress),
        ("kept-box-without-heading", format!(r#"column appearance="none"|  progress|{button}"#), "", names_progress),
        ("kept-blockquote-without-heading", r#"blockquote appearance="none"|  button press=go|    text "Save""#.into(), "", ""),
        ("kept-button-without-heading", kept_button.into(), "", ""),
        ("kept-button-beside-bar-button", format!(r#"{kept_button}|button press=go|  text "Save""#), "", ""),
    ] {
        let (errors, warnings) =
            compile_header(name, "\"ios\": {}", &indent_header(&parts, 12));
        let errors_match = if error.is_empty() {
            errors.is_empty()
        } else {
            matches!(errors.as_slice(), [message] if message.starts_with(error))
        };
        let warnings_match = if warning_text.is_empty() {
            warnings.is_empty()
        } else {
            matches!(warnings.as_slice(), [(id, message)] if id == "lower-header-no-bar"
                && message.contains(warning_text))
        };
        if !errors_match || !warnings_match {
            failed.push((name, errors, warnings));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn an_untitled_rendering_warns_about_a_readout_tvos_leaves_out() {
    let header = indent_header(
        r#"if on|  text "Car" role="heading"|  progress|else|  row role="status"|    text "Ready""#,
        12,
    );
    let (errors, warnings) = compile_header(
        "optional-title-readout",
        "\"tvos\": {}, \"macos\": {}",
        &header,
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert!(
        matches!(warnings.as_slice(), [(id, message)]
        if id == "header-item-left-out" && message.starts_with("this readout")),
        "{warnings:?}"
    );
}

#[test]
fn a_header_hidden_by_its_class_has_no_bar_items_to_warn_about() {
    let name = "hidden-header";
    let header = indent_header(
        r#"if on|  text "Inbox" role="heading"|else|  row role="status"|    text "Ready""#,
        12,
    );
    let (errors, warnings) = header_diagnostics(
        name,
        warned_header(name, "\"tvos\": {}", "", " class=Gone", &header),
    );
    assert!(
        errors.is_empty() && warnings.is_empty(),
        "{errors:?} {warnings:?}"
    );
}

#[test]
fn a_choice_inside_a_pressable_title_can_leave_the_header_in_the_page() {
    let header = "            row press=go\n              if on\n                row press=go\n                  text \"Car\" role=\"heading\"\n              else\n                row press=go\n                  text \"Van\" role=\"heading\"\n            progress\n";
    let (errors, _) = compile_header("nested-title-press", "\"ios\": {}", header);
    assert!(errors.is_empty(), "{errors:?}");

    let header = "            if on\n              row press=go\n                row press=go\n                  text \"Car\" role=\"heading\"\n            row press=go\n              text \"Van\" role=\"heading\"\n            progress\n";
    let (errors, warnings) = compile_header("conditional-title-press", "\"ios\": {}", header);
    assert!(
        errors.is_empty() && warnings.is_empty(),
        "{errors:?} {warnings:?}"
    );
}

#[test]
fn a_header_arm_with_a_second_heading_can_show_a_spinner() {
    let header = "            text \"Car\" role=\"heading\"\n            if more\n              text \"Bike\" role=\"heading\"\n              progress\n";
    let (errors, _) = compile_header("sometimes-two", "\"ios\": {}", header);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn only_a_filled_box_with_a_face_inside_the_title_can_be_its_avatar() {
    let ios = "\"ios\": {}";
    let heading = "            text \"Ada\" role=\"heading\"\n";
    let avatar = "            column background-color=\"blue\"\n              text \"AL\"\n";
    let (errors, _) = compile_header("avatar-sibling", ios, &format!("{avatar}{heading}"));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].starts_with("this box"), "{errors:?}");

    let wrapped = |kids: &str| {
        format!(
            "            row\n{}",
            kids.lines()
                .map(|line| format!("  {line}\n"))
                .collect::<String>()
        )
    };
    let choice = format!("            if on\n  {heading}            else\n  {heading}");
    for (name, title) in [
        ("avatar-inside", heading),
        ("avatar-choice", choice.as_str()),
    ] {
        let (errors, warnings) = compile_header(name, ios, &wrapped(&format!("{avatar}{title}")));
        assert!(
            errors.is_empty() && warnings.is_empty(),
            "{name}: {errors:?} {warnings:?}"
        );
    }
    let spinner = avatar.replace("text \"AL\"", "progress");
    let classed_spinner = spinner.replace("column ", "column class=AvatarBox ");
    let spinner_with_class = spinner.replace("progress", "progress class=AvatarBox");
    for (name, face) in [
        ("avatar-spinner", spinner),
        ("classed-avatar-spinner", classed_spinner),
        ("avatar-with-classed-spinner", spinner_with_class),
    ] {
        let (errors, warnings) = compile_header(name, ios, &wrapped(&format!("{face}{heading}")));
        assert!(errors.is_empty(), "{name}: {errors:?}");
        assert!(
            matches!(warnings.as_slice(), [(id, message)]
                if id == "lower-header-unplaced" && message.starts_with("this box")),
            "{name}: {warnings:?}"
        );
    }
    let button = avatar.replace("text \"AL\"", "button press=go\n                progress");
    let (errors, _) = compile_header("avatar-button", ios, &format!("{button}{heading}"));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].starts_with("this button"), "{errors:?}");
    let photo_or_initials = avatar.replace("text \"AL\"", "if on\n                image \"https://example.com/photo.png\"\n              else\n                text \"AL\"");
    let computed = photo_or_initials.replace(
        "text \"AL\"",
        "text \"AL\" display=(more ? \"block\" : \"none\")",
    );
    for (name, face) in [
        ("avatar-photo-or-initials", photo_or_initials),
        ("avatar-computed", computed),
    ] {
        let (errors, warnings) = compile_header(name, ios, &wrapped(&format!("{face}{heading}")));
        assert!(
            errors.is_empty() && warnings.is_empty(),
            "{name}: {errors:?} {warnings:?}"
        );
    }
    let conditional_button = avatar.replace(
        "text \"AL\"",
        "if on\n                button press=go\n                  progress",
    );
    let (errors, _) = compile_header(
        "avatar-conditional-button",
        ios,
        &wrapped(&format!("{conditional_button}{heading}")),
    );
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].starts_with("this button"), "{errors:?}");
    let (_, warnings) = compile_header("filled-spacer", ios, "            column background-color=\"blue\"\n            button press=go\n              text \"Save\"\n");
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn an_avatar_names_the_content_of_an_arm_that_shows_no_face() {
    let mut failed = Vec::new();
    for (name, face, named) in [
        (
            "photo-or-spinner",
            r#"if on|  image "https://example.com/photo.png"|else|  progress"#,
            Some("this `progress` "),
        ),
        (
            "optional-spinner",
            "if on|  progress",
            Some("this `progress` "),
        ),
        (
            "initials-or-unlabelled-image",
            r#"if on|  text "AL"|else|  text|    image "https://example.com/photo.png""#,
            Some("this `text` "),
        ),
        (
            "optional-photo",
            r#"if on|  image "https://example.com/photo.png""#,
            None,
        ),
        (
            "visible-run-of-a-hidden-text",
            r#"if on|  text visibility="hidden"|    text "AL" visibility="visible""#,
            None,
        ),
        (
            "initials-and-hidden-run",
            r#"text "AL"|if on|  text|    text "unused" display="none""#,
            None,
        ),
        (
            "separate-choices",
            r#"if on|  image "https://example.com/photo.png"|if more|  text "AL""#,
            None,
        ),
        (
            "kept-spinner",
            r#"if on|  image "https://example.com/photo.png"|else|  progress appearance="none""#,
            None,
        ),
    ] {
        let face = indent_header(face, 16);
        let header = format!(
            "            row\n              column background-color=\"blue\"\n{face}              text \"Ada\" role=\"heading\"\n"
        );
        let (errors, warnings) = compile_header(name, "\"ios\": {}", &header);
        let warnings_match = if let Some(named) = named {
            matches!(warnings.as_slice(), [(id, message)] if id == "lower-header-unplaced"
                && message.starts_with(named))
        } else {
            warnings.is_empty()
        };
        if !errors.is_empty() || !warnings_match {
            failed.push((name, errors, warnings));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn the_mac_warns_when_a_header_button_has_no_toolbar_face() {
    let mac = "\"macos\": {}";
    let header = "            text \"Car\" role=\"heading\"\n            button press=go aria-label=\"Edit\"\n              image \"symbol:add\"\n              image \"symbol:info\"\n";
    let (_, warnings) = compile_header("two-symbols", mac, header);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].0, "header-item-left-out");
    assert!(
        warnings[0].1.contains("without a supported toolbar face"),
        "{warnings:?}"
    );

    let painted = format!("{header}              text \"Edit\" font-size=13\n");
    let (_, warnings) = compile_header("two-symbols-painted", mac, &painted);
    assert!(warnings.is_empty(), "{warnings:?}");

    let runs = format!("{header}              text font-size=13\n                text \"Edit\"\n");
    let (errors, warnings) = compile_header("two-symbols-inline-runs", mac, &runs);
    assert!(
        errors.is_empty() && warnings.is_empty(),
        "{errors:?} {warnings:?}"
    );

    let mut failed = Vec::new();
    for (name, label, warns) in [
        ("empty-run", r#"text font-size=13|  text """#, true),
        (
            "hidden-run",
            r#"text font-size=13|  text "Edit" display="none""#,
            true,
        ),
        (
            "invisible-run",
            r#"text font-size=13|  text "Edit" visibility="hidden""#,
            true,
        ),
        (
            "unlabelled-image",
            r#"text font-size=13|  image "https://example.com/photo.png""#,
            true,
        ),
        (
            "labelled-image",
            r#"text font-size=13|  image "https://example.com/photo.png" aria-label="Edit""#,
            false,
        ),
        (
            "image-with-alt",
            r#"text font-size=13|  image "https://example.com/photo.png" alt="Edit""#,
            false,
        ),
        ("space-run", r#"text font-size=13|  text " ""#, false),
        ("strong", r#"strong "Edit" font-size=13"#, false),
        ("em", r#"em "Edit" font-size=13"#, false),
        ("p", r#"p "Edit" font-size=13"#, false),
        (
            "time",
            r#"time datetime=0 format="relative" font-size=13"#,
            false,
        ),
    ] {
        let header = format!("{header}{}", indent_header(label, 14));
        let (errors, warnings) = compile_header(&format!("two-symbols-{name}"), mac, &header);
        let warnings_match = if warns {
            matches!(warnings.as_slice(), [(id, message)] if id == "header-item-left-out"
                && message.contains("without a supported toolbar face"))
        } else {
            warnings.is_empty()
        };
        if !errors.is_empty() || !warnings_match {
            failed.push((name, errors, warnings));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn the_mac_passes_over_the_roots_back_control_before_checking_the_toolbar_face() {
    let control = |id| {
        format!(
            r#"if on|  button id="{id}" press=go appearance="none"|    image "symbol:back"|if more|  text "Inbox" role="heading""#
        )
    };
    let mut failed = Vec::new();
    for (name, parts, warns) in [
        ("back", control("back"), false),
        ("other", control("other"), true),
        (
            "heading-with-back-id",
            r#"text "Inbox" role="heading" id="back"|text "Unread""#.into(),
            false,
        ),
    ] {
        let header = indent_header(&parts, 12);
        let (errors, warnings) = header_diagnostics(
            name,
            warned_header(
                name,
                "\"macos\": {}",
                r#" navigationBack="back""#,
                "",
                &header,
            ),
        );
        let warnings_match = if warns {
            matches!(warnings.as_slice(), [(kind, message)] if kind == "header-item-left-out"
                && message.contains(r#"a button that writes `appearance="none"`"#))
        } else {
            warnings.is_empty()
        };
        if !errors.is_empty() || !warnings_match {
            failed.push((name, errors, warnings));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn the_mac_keeps_a_pressable_prose_heading_in_the_page() {
    let header = indent_header(r#"button press=go|  strong "Inbox" role="heading""#, 12);
    let (errors, warnings) = compile_header("pressable-prose-heading", "\"macos\": {}", &header);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(
        matches!(warnings.as_slice(), [(id, message)]
        if id == "header-item-left-out" && message.contains("a pressable title")),
        "{warnings:?}"
    );
}

#[test]
fn the_mac_accepts_a_header_button_labelled_with_prose() {
    for (name, label) in [
        (
            "strong-run",
            "              text\n                strong \"Save\"\n",
        ),
        ("strong", "              strong \"Save\"\n"),
        ("p", "              p\n                strong \"Save\"\n"),
    ] {
        let header = format!(
            "            text \"Car\" role=\"heading\"\n            button press=go\n{label}"
        );
        let (errors, warnings) = compile_header(name, "\"macos\": {}", &header);
        assert!(
            errors.is_empty() && warnings.is_empty(),
            "{name}: {errors:?} {warnings:?}"
        );
    }
}

#[test]
fn the_mac_accepts_classed_badges_and_sized_dots() {
    let mac = "\"macos\": {}";
    let refusals: Vec<_> = [
        ("classed-picture", "column class=AvatarBox\n                image \"https://example.com/photo.png\""),
        ("classed-symbol", "column class=AvatarBox\n                image \"symbol:add\""),
        ("dot-px", "column width=\"16px\" height=\"16px\" background-color=\"blue\""),
        ("dot-rem", "column width=\"1rem\" height=\"1rem\" background-color=\"blue\""),
    ].into_iter().filter_map(|(name, face)| {
        let header = format!("            text \"Car\" role=\"heading\"\n            button press=go aria-label=\"Profile\"\n              {face}\n");
        let (errors, warnings) = compile_header(name, mac, &header);
        (!(errors.is_empty() && warnings.is_empty())).then_some((name, errors, warnings))
    }).collect();
    assert!(refusals.is_empty(), "{refusals:?}");
}

#[test]
fn the_mac_warns_when_a_visible_top_layer_node_keeps_the_header_in_the_page() {
    let mac = "\"macos\": {}";
    for (name, layer) in [
        ("dialog", "dialog aria-label=\"Details\""),
        ("popover", "column popover=\"manual\""),
    ] {
        let header = format!("            text \"Car\" role=\"heading\"\n            column\n              {layer}\n");
        let (_, warnings) = compile_header(name, mac, &header);
        assert_eq!(warnings.len(), 1, "{name}: {warnings:?}");
        assert_eq!(warnings[0].0, "header-item-left-out");
        assert!(
            warnings[0].1.contains(&format!("holds a {name}")),
            "{warnings:?}"
        );
        let (_, warnings) = compile_header(
            &format!("{name}-hidden"),
            mac,
            &header.replace(layer, &format!("{layer} display=\"none\"")),
        );
        assert!(warnings.is_empty(), "{warnings:?}");
    }
}

#[test]
fn an_ios_badge_refuses_styles_its_face_does_not_draw() {
    let ios = "\"ios\": {}";
    for (name, box_style, part, refused) in [
        ("monogram", "", "text \"AB\" color=\"blue\"", false),
        (
            "photo",
            "",
            "image \"https://example.com/photo.png\" object-fit=\"cover\"",
            false,
        ),
        ("family", "", "text \"AB\" font-family=\"serif\"", true),
        ("style", "", "text \"AB\" font-style=\"italic\"", true),
        (
            "digits",
            "",
            "text \"12\" font-variant-numeric=\"tabular-nums\"",
            true,
        ),
        ("size", "", "text \"AB\" font-size=13", false),
        ("weight", "", "text \"AB\" font-weight=700", false),
        (
            "position",
            "",
            "image \"https://example.com/photo.png\" object-position=\"50% 10%\"",
            true,
        ),
        (
            "part-radius",
            "",
            "image \"https://example.com/photo.png\" border-radius=4",
            true,
        ),
        ("corner", " corner-shape=\"squircle\"", "text \"AB\"", true),
        (
            "tint",
            "",
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            true,
        ),
    ] {
        let header = format!("            text \"Car\" role=\"heading\"\n            button press=go aria-label=\"Profile\"\n              column width=32 height=32 border-radius=16 background-color=\"gray\"{box_style}\n                {part}\n");
        let (errors, _) = compile_header(name, ios, &header);
        assert_eq!(errors.len(), usize::from(refused), "{name}: {errors:?}");
        assert!(
            errors
                .iter()
                .all(|e| e.starts_with("this button, whose face is a badge")),
            "{name}: {errors:?}"
        );
    }
}

#[test]
fn ios_button_faces_read_through_plain_boxes_and_name_their_symbols() {
    for (name, face, refusal) in [
        ("plain", r#"row|  image "symbol:add"|  text "Add""#, ""),
        (
            "layout",
            r#"row gap=6 align-items="center" box-sizing="border-box"|  image "symbol:add"|  text "Add""#,
            "",
        ),
        (
            "nested",
            r#"row|  column|    image "symbol:add"|  text "Add""#,
            "",
        ),
        (
            "opacity",
            r#"row opacity=0.5|  image "symbol:add"|  text "Add""#,
            "holds a box that writes more",
        ),
        (
            "opacity-with-choice",
            r#"row opacity=0.5|  if on|    image "symbol:add"|  text "Add""#,
            "holds a box that writes more",
        ),
        (
            "press",
            r#"row press=go|  image "symbol:add"|  text "Add""#,
            "holds a box that writes more",
        ),
        (
            "two-symbols",
            r#"row|  image "symbol:add"|  column|    image "symbol:stop""#,
            "holds more than one symbol and one text",
        ),
        (
            "two-texts-with-choice",
            r#"row|  p "Save"|  p "Draft"|  if on|    image "symbol:add""#,
            "holds more than one text",
        ),
        (
            "plain-choice-box-beside-opacity",
            r#"row|  if on|    image "symbol:add"|row opacity=0.5|  text "Add""#,
            "holds a box that writes more",
        ),
        (
            "text-with-choice",
            r#"if on|  image "symbol:add"|p "Save""#,
            "",
        ),
        ("choice-alone", r#"row|  if on|    image "symbol:add""#, ""),
        (
            "badge-with-choice",
            r#"column width=32 height=32 background-color="gray"|  p "AB"|if on|  image "symbol:add""#,
            "",
        ),
        ("symbol-label", r#"image "symbol:add" aria-label="Add""#, ""),
        ("symbol-alt", r#"image "symbol:add" alt="Add""#, ""),
        (
            "symbol-color",
            r#"image "symbol:add" alt="Add" color="red""#,
            "writes on its symbol",
        ),
        (
            "empty-box",
            r#"row|  p """#,
            "holds a box with no symbol or words",
        ),
        ("blank-text", r#"p """#, "holds no symbol or words to draw"),
        (
            "symbol-with-blank-text",
            r#"image "symbol:add"|text """#,
            "",
        ),
        ("paragraph", r#"p "Save""#, ""),
        ("live-time", r#"time datetime=0 format="relative""#, ""),
        (
            "strong",
            r#"strong "Save""#,
            "holds a text whose tag sets a font",
        ),
        ("em", r#"em "Save""#, "holds a text whose tag sets a font"),
    ] {
        let header = format!(
            "            text \"Car\" role=\"heading\"\n            button press=go\n{}",
            indent_header(face, 14)
        );
        check_ios_face(&format!("button-face-{name}"), &header, refusal);
    }
}

#[test]
fn ios_badges_draw_the_boxes_corners_and_choose_one_part() {
    let photo = "image \"https://example.com/p.png\" alt=\"Profile\"";
    let text = "p \"AB\"";
    for (name, rows, parts, refusal) in [
        ("box-sizing", " box-sizing=\"border-box\"", text.into(), ""),
        ("gaps", " gap=4 row-gap=3 column-gap=2", text.into(), ""),
        ("corners", " border-top-left-radius=8 border-top-right-radius=9 border-bottom-left-radius=10 border-bottom-right-radius=11", text.into(), ""),
        ("live-badge", "", "time datetime=0 format=\"relative\"".into(), ""),
        ("two-ifs", "", format!("if on|  {photo}|if more|  {text}"), ""),
        ("if-else", "", format!("if on|  {photo}|else|  {text}"), ""),
        ("match", "", format!("match [on].at(0)|  case some(show)|    {photo}|  case none|    {text}"), ""),
        ("match-with-empty-arm", "", format!("match [on].at(0)|  case some(show)|    {photo}|  case none|    p \"\""), ""),
        ("first-always", "", format!("{text}|if on|  {photo}"), "is a badge holding more than one"),
        ("last-always", "", format!("if on|  {photo}|{text}"), "is a badge holding more than one"),
        ("last-choice-always", "", format!("if on|  {photo}|if more|  {text}|else|  p \"CD\""), "is a badge holding more than one"),
        ("two-in-arm", "", format!("if on|  {photo}|  {text}"), "is a badge holding more than one"),
        ("blank-text", "", "p \"\"".into(), "is a badge with no text, symbol or picture"),
        ("no-source", "", "image".into(), "is a badge with no text, symbol or picture"),
        ("empty-source", "", "image \"\"".into(), "is a badge with no text, symbol or picture"),
        ("blank-before-words", "", format!("p \"\"|{text}"), ""),
        ("space-alone", "", "p \" \"".into(), ""),
        ("space-before-words", "", format!("p \" \"|{text}"), "is a badge holding more than one"),
        ("style-in-arm", "", format!("if on|  {photo} opacity=0.5|else|  {text}"), "is a badge whose part writes more"),
        ("border", " border=\"1px solid red\"", text.into(), "is a badge whose box writes more"),
        ("corner-shape", " corner-shape=\"squircle\"", text.into(), "is a badge whose box writes more"),
        ("em-badge", "", "em \"AB\"".into(), "is a badge holding a text whose tag sets a font"),
    ] {
        let header = format!(
            "            text \"Car\" role=\"heading\"\n            button press=go\n              column width=32 height=32 border-radius=16 background-color=\"gray\"{rows}\n{}",
            indent_header(&parts, 16)
        );
        check_ios_face(&format!("badge-face-{name}"), &header, refusal);
    }
}

pub(crate) fn indent_header(parts: &str, spaces: usize) -> String {
    parts
        .split('|')
        .map(|line| format!("{:spaces$}{line}\n", ""))
        .collect()
}

fn check_ios_face(name: &str, header: &str, refusal: &str) {
    let (errors, warnings) = compile_header(name, "\"ios\": {}", header);
    assert!(warnings.is_empty(), "{name}: {warnings:?}");
    if refusal.is_empty() {
        assert!(errors.is_empty(), "{name}: {errors:?}");
    } else {
        assert_eq!(errors.len(), 1, "{name}: {errors:?}");
        assert!(
            errors[0].starts_with(&format!("this button, whose face {refusal}")),
            "{name}: {errors:?}"
        );
    }
}

#[test]
fn ios_titles_and_readouts_take_the_words_of_each_text_tag() {
    for (tag, authored) in [
        ("p", "p \"On time\""),
        ("strong", "strong \"On time\""),
        ("em", "em \"On time\""),
        ("time", "time datetime=0 format=\"relative\""),
    ] {
        let header = format!(
            "            p \"Car\" role=\"heading\" testId=\"heading\"\n            {authored} testId=\"subtitle\"\n            row role=\"status\" aria-label=\"Updated\"\n              {authored} testId=\"readout-text\"\n"
        );
        let (result, warnings) = warned_header(
            &format!("title-readout-{tag}"),
            "\"ios\": {}",
            "",
            "",
            &header,
        );
        let (plan, _) = result.unwrap_or_else(|errors| panic!("{tag}: {errors:?}"));
        assert!(
            warnings.iter().all(|w| !w.id.starts_with("lower-header")),
            "{tag}: {warnings:?}"
        );
        let runner = Runner::boot(
            plan,
            boxed(NoData),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap();
        let kernel = runner.kernel();
        for id in ["heading", "subtitle", "readout-text"] {
            let node = kernel.node_by_key(kernel.find_by_test_id(id)[0]).unwrap();
            assert_eq!(node.node_type, NodeType::Text, "{tag}: {id}");
            assert!(
                node.props.str(PropId::Text).is_some_and(|s| !s.is_empty()),
                "{tag}: {id}"
            );
        }
    }
    let (errors, _) = compile_header(
        "title-readout-picture",
        "\"ios\": {}",
        &indent_header("text \"Car\" role=\"heading\"|row role=\"status\" aria-label=\"Updated\"|  image \"https://example.com/p.png\"", 12),
    );
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("this `image` in a readout"),
        "{errors:?}"
    );
}

#[test]
fn ios_blank_text_does_not_take_a_subtitle_place_or_need_one() {
    for (name, parts, refusal) in [
        (
            "empty",
            "text \"Car\" role=\"heading\"|text \"\"|text \"On time\"|text \" \"",
            "",
        ),
        (
            "grouped-empty",
            "column|  text \"Car\" role=\"heading\"|  text \" \"|  text \"On time\"|  text \"\"",
            "",
        ),
        (
            "second-with-words",
            "text \"Car\" role=\"heading\"|text \"\"|text \"On time\"|text \"Platform 2\"",
            "this text",
        ),
        (
            "blank-run",
            r#"text "Car" role="heading"|p|  em " "|p "On time""#,
            "",
        ),
        (
            "filled-blank-after-subtitle",
            r#"text "Car" role="heading"|text "On time"|text "" width=16 height=16 background-color="red""#,
            "this text",
        ),
    ] {
        let name = format!("blank-subtitle-{name}");
        let header = indent_header(parts, 12);
        let (errors, warnings) = compile_header(&name, "\"ios\": {}", &header);
        assert!(warnings.is_empty(), "{name}: {warnings:?}");
        assert_eq!(
            errors.len(),
            usize::from(!refusal.is_empty()),
            "{name}: {errors:?}"
        );
        assert!(
            errors.iter().all(|e| e.starts_with(refusal)),
            "{name}: {errors:?}"
        );
    }
}

/// LLP 1141.004 D1: in an app that ships iOS, a route's header that is the
/// navigation bar holds the bar's closed set, and the compiler refuses the
/// rest (`lower-header-item`), naming the repair. An app that does not ship
/// iOS, or a header that is not the bar, is drawn as written elsewhere.
#[test]
fn an_element_the_ios_bar_has_no_place_for_is_refused() {
    let refused = |name: &str, targets: &str, header: &str| -> Vec<String> {
        let dir =
            crate::scratch::Scratch::new(format!("exact2-refused-{name}-{}", std::process::id()));
        std::fs::write(dir.join("app.json"), format!("{{\"app\": {{\"id\": \"dev.test.bar\", \"name\": \"Bar\"}}, \"host\": {{{targets}}}}}")).unwrap();
        std::fs::write(dir.join("app.contract"), format!("routes nav\n  home \"/\"\ncomponent App\n  state q = \"\"\n  action go\n    q = \"\"\n  action typed(v: string)\n    q = v\n  view\n    main navigationKey=`${{top(nav).id}}` width=\"100%\" height=\"100%\"\n      for e in stack(nav) key=e.id\n        column navigationKey=`${{e.id}}` position=\"absolute\" inset=0\n          header display=\"flex\"\n{header}          text \"body\"\n")).unwrap();
        let (plan, _) = contract::compile_path_all_warned(&dir.at("app.contract"), false);
        match plan {
            Ok(_) => Vec::new(),
            Err(errors) => errors
                .iter()
                .map(|e| {
                    assert_eq!(e.id, "lower-header-item", "{e:?}");
                    e.message.clone()
                })
                .collect(),
        }
    };
    let ios = "\"ios\": {}";
    let heading = "            text \"Car\" role=\"heading\" aria-level=1\n";
    // The closed set: a subtitle, a symbol button, a filled button of one
    // text, a link of a symbol, a badge, readouts of a dot and words and of a
    // spinner and words, one search field and one tablist of titled tabs.
    let closed = format!("{heading}            text \"On time\"\n            button press=go aria-label=\"Add\"\n              image \"symbol:add\" width=20 height=20\n            button press=go padding=6 background-color=\"-exact-fill\" color=\"-exact-system-red\"\n              text \"Stop\"\n            link href=\"/\" aria-label=\"Home\"\n              image \"symbol:add\"\n            button press=go aria-label=\"Me\"\n              column width=32 height=32 border-radius=16 background-color=\"#e3e3fe\"\n                text \"AB\" font-size=13 color=\"#3838f5\"\n            row role=\"status\" aria-label=\"Live\" gap=6\n              column width=7 height=7 border-radius=4 background-color=\"#0a0\"\n              text \"Live\"\n            row role=\"status\" aria-label=\"Updating\"\n              progress\n              text \"Updating\"\n            input type=\"search\" value=q input=typed\n            row role=\"tablist\"\n              button role=\"tab\" press=go\n                text \"All\"\n              button role=\"tab\" press=go\n                text \"Missed\"\n");
    assert_eq!(
        refused("closed", ios, &closed),
        Vec::<String>::new(),
        "the closed set"
    );
    // A plain box after the heading is read for its words: the subtitle.
    let boxed = format!("{heading}            column\n              text \"On time\"\n");
    assert_eq!(
        refused("boxed", ios, &boxed),
        Vec::<String>::new(),
        "the subtitle in a box"
    );
    // A line of a symbol and words beside a readout is the subtitle, the
    // readout its own item.
    let line = format!("{heading}            row\n              image \"symbol:add\"\n              text \"Muted\"\n              text \"Live\" role=\"status\"\n");
    assert_eq!(
        refused("line", ios, &line),
        Vec::<String>::new(),
        "the glyph line and a readout"
    );
    // Each other element is refused, the repair named.
    for (name, header, what) in [
        ("spinner", format!("{heading}            progress\n"), "this `progress`"),
        ("picture", format!("{heading}            image \"https://example.com/logo.png\" width=20 height=20\n"), "this `image`"),
        ("switch", format!("{heading}            input type=\"checkbox\" role=\"switch\" checked=true aria-label=\"Live\"\n"), "this `input`"),
        ("dot", format!("{heading}            button press=go aria-label=\"Live\"\n              column width=6 height=6 background-color=\"#0a0\"\n              text \"Live\"\n"), "this button, whose face holds a badge and no symbol"),
        ("ink", format!("{heading}            button press=go\n              text \"Stop\" color=\"-exact-system-red\"\n"), "this button, whose face writes on its text more than where it sits"),
        ("symbol ink", format!("{heading}            button press=go aria-label=\"Stop\"\n              image \"symbol:stop\" color=\"-exact-system-red\"\n"), "this button, whose face writes on its symbol more than where it sits, `font-size`, `font-weight` or its accessible name (write `color` on the button)"),
        ("bordered", format!("{heading}            button press=go aria-label=\"Me\"\n              column width=32 height=32 background-color=\"#e3e3fe\" border=\"1px solid #000\"\n                text \"AB\"\n"), "this button, whose face is a badge whose box writes more"),
        ("pressing", format!("{heading}            row role=\"status\" aria-label=\"Offline\"\n              text \"Offline\"\n              button press=go\n                text \"Retry\"\n"), "a button in a readout"),
        ("third", format!("{heading}            text \"On time\"\n            text \"Platform 2\"\n"), "this text"),
        ("pressed switch", format!("{heading}            input type=\"checkbox\" role=\"switch\" checked=true press=go aria-label=\"Alerts\"\n"), "this `input`, which presses"),
    ] {
        let said = refused(name, ios, &header);
        assert_eq!(said.len(), 1, "{name}: {said:?}");
        assert!(said[0].starts_with(what) && said[0].contains("has no place in the iOS navigation bar") && said[0].contains("below the `header`"), "{name}: {}", said[0]);
    }
    // The `color` repair is named for a symbol's `color`, whatever is written before it, and only for it
    let both = format!("{heading}            button press=go aria-label=\"Stop\"\n              image \"symbol:stop\" opacity=0.5 color=\"-exact-system-red\"\n");
    let said = refused("faded red symbol", ios, &both);
    assert!(said[0].contains("write `color` on the button"), "{said:?}");
    let faded = format!("{heading}            button press=go aria-label=\"Stop\"\n              image \"symbol:stop\" opacity=0.5\n");
    let said = refused("faded symbol", ios, &faded);
    assert!(
        said[0].starts_with("this button, whose face writes on its symbol more than where it sits, `font-size`, `font-weight` or its accessible name")
            && !said[0].contains("write `color`"),
        "{said:?}"
    );
    // Refused in an app that ships iOS and Android, an element is not also
    // named as one Android leaves out.
    let dir = crate::scratch::Scratch::new(format!("exact2-refused-both-{}", std::process::id()));
    std::fs::write(dir.join("app.json"), "{\"app\": {\"id\": \"dev.test.bar\", \"name\": \"Bar\"}, \"host\": {\"ios\": {}, \"android\": {}}}").unwrap();
    std::fs::write(dir.join("app.contract"), format!("routes nav\n  home \"/\"\ncomponent App\n  view\n    main navigationKey=`${{top(nav).id}}` width=\"100%\" height=\"100%\"\n      for e in stack(nav) key=e.id\n        column navigationKey=`${{e.id}}` position=\"absolute\" inset=0\n          header display=\"flex\"\n{heading}            progress\n          text \"body\"\n")).unwrap();
    let (plan, warnings) = contract::compile_path_all_warned(&dir.at("app.contract"), false);
    assert!(plan.is_err(), "refused");
    assert!(
        !warnings.iter().any(|w| w.id == "header-item-left-out"),
        "{warnings:?}"
    );
    // An app that does not ship iOS, and a header that is not the bar, draw
    // it as written.
    let picture =
        format!("{heading}            image \"https://example.com/logo.png\" width=20 height=20\n");
    assert_eq!(
        refused("android", "\"android\": {}, \"web\": {}", &picture),
        Vec::<String>::new()
    );
    let twice = format!(
        "{heading}{heading}            image \"https://example.com/logo.png\" width=20 height=20\n"
    );
    assert_eq!(
        refused("twice", ios, &twice),
        Vec::<String>::new(),
        "two headings: no bar"
    );
}

/// UIKit supplies the named Back control on pushed routes. The terminal has no bar.
#[test]
fn the_back_controls_face_and_terminal_headers_are_exempt() {
    let heading = "            text \"Car\" role=\"heading\" aria-level=1\n";
    let bar = "          header display=\"flex\"\n";
    let (errors, _) = header_diagnostics(
        "back-control-face",
        warned_header(
            "back-control-face",
            "\"ios\": {}",
            r#" navigationBack="back""#,
            r#" display="flex""#,
            &format!("            button id=\"back\" press=go\n              image \"symbol:back\"\n              text \"Back\" color=\"-exact-label\"\n{heading}"),
        ),
    );
    assert!(errors.is_empty(), "{errors:?}");

    // The same app's terminal entry is no iOS bar.
    let dir =
        crate::scratch::Scratch::new(format!("exact2-benefit-terminal-{}", std::process::id()));
    std::fs::write(
        dir.join("app.json"),
        "{\"app\": {\"id\": \"dev.test.bar\", \"name\": \"Bar\"}, \"host\": {\"ios\": {}}}",
    )
    .unwrap();
    std::fs::write(dir.join("terminal.contract"), format!("routes nav\n  home \"/\"\ncomponent App\n  view\n    main navigationKey=`${{top(nav).id}}`\n      for e in stack(nav) key=e.id\n        column navigationKey=`${{e.id}}`\n{bar}{heading}            progress\n          text \"body\"\n")).unwrap();
    if let Err(errors) = contract::compile_path_terminal(&dir.at("terminal.contract")) {
        assert!(
            errors.iter().all(|e| e.id != "lower-header-item"),
            "{errors:?}"
        );
    }
}
