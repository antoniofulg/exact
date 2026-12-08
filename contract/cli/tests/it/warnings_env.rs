use super::warnings::warned;

#[test]
fn the_windows_env_in_a_route_is_named_with_the_routes_var() {
    // Not every host defines an owner's name for a region or a segment, so neither is warned.
    let src = "routes nav\n  home \"/\"\ncomponent App\n  view\n    main navigationKey=`${top(nav).id}` width=\"100%\" height=\"100%\"\n      for e in stack(nav) key=e.id\n        column navigationKey=`${e.id}`\n          text \"x\" padding-top=\"calc(env(safe-area-inset-top) + 8px)\"\n          text \"y\" width=\"env(viewport-segment-width 0 0)\" padding-left=\"var(--exact-safe-area-inset-left)\"\n          text \"region\" padding-left=\"var(--exact-layout-margins-inset-left)\"\n          dialog\n            text \"z\" padding-top=\"env(safe-area-inset-top)\"\n      text \"outside\" padding-top=\"env(safe-area-inset-top)\"\n";
    let (result, warnings) = contract::compile_warned(src);
    result.unwrap_or_else(|e| panic!("{e}\n{src}"));
    let owner: Vec<_> = warnings
        .iter()
        .filter(|w| w.id == "lower-env-in-owner")
        .collect();
    assert_eq!(owner.iter().map(|w| w.span.line).collect::<Vec<_>>(), [8]);
    let first = owner[0];
    assert!(
        first
            .message
            .contains("`padding-top=\"calc(var(--exact-safe-area-inset-top) + 8px)\"`"),
        "{first:?}"
    );
}

#[test]
fn the_windows_env_with_a_fallback_in_a_route_is_named_with_the_routes_var() {
    let route = |value: &str| {
        format!("routes nav\n  home \"/\"\ncomponent App\n  view\n    main navigationKey=`${{top(nav).id}}` width=\"100%\" height=\"100%\"\n      for e in stack(nav) key=e.id\n        column navigationKey=`${{e.id}}`\n          text \"x\" padding-top=\"{value}\"\n")
    };
    let src = route("env(safe-area-inset-top, 0px)");
    let (_, warnings) = contract::compile_warned(&src);
    let named = warnings
        .iter()
        .find(|w| w.id == "lower-env-in-owner")
        .unwrap_or_else(|| panic!("{warnings:?}"));
    assert!(
        named
            .message
            .contains("`padding-top=\"var(--exact-safe-area-inset-top)\"`"),
        "{named:?}"
    );
    // What it names compiles, and is the route's.
    let owned = warned(&route("var(--exact-safe-area-inset-top)"));
    assert!(
        owned.iter().all(|(id, _)| id != "lower-env-in-owner"),
        "{owned:?}"
    );
}

/// A one-route app whose route is written with `route` and holds `rows`.
fn sided(route: &str, rows: &str) -> String {
    format!("routes nav\n  home \"/\"\ncomponent App\n  view\n    main id=\"root\" navigationKey=`${{top(nav).id}}` width=\"100%\" height=\"100%\"\n      for e in stack(nav) key=e.id\n        column navigationKey=`${{e.id}}` {route}\n{rows}")
}

fn ids(src: &str, id: &str) -> Vec<u32> {
    warned(src)
        .into_iter()
        .filter(|(found, _)| found == id)
        .map(|(_, line)| line)
        .collect()
}

#[test]
fn owner_env_suggestions_compile() {
    let src = format!(
        "style RoutePadding\n  @media (min-width: 600px)\n    padding-bottom=\"env(safe-area-inset-bottom)\"\n\n{}",
        sided(
            "",
            concat!(
                "          view padding-top=\"env(safe-area-inset-top)\"\n",
                "          view width=\"env(safe-area-inset-left)\"\n",
                "          view min-height=\"env(safe-area-inset-top)\"\n",
                "          view top=\"env(safe-area-inset-top)\"\n",
                "          view object-position=\"env(safe-area-inset-left) center\"\n",
                "          view --gutter=\"env(safe-area-inset-top)\" padding-left=\"var(--gutter)\"\n",
                "          view margin=\"env(safe-area-inset-top) auto\"\n",
                "          view class=RoutePadding\n",
            ),
        ),
    );
    let (result, warnings) = contract::compile_warned(&src);
    result.unwrap_or_else(|e| panic!("{e}\n{src}"));
    let owner: Vec<_> = warnings
        .iter()
        .filter(|w| w.id == "lower-env-in-owner")
        .collect();
    let mut lines: Vec<_> = owner.iter().map(|w| w.span.line).collect();
    lines.sort_unstable();
    assert_eq!(lines, [3, 12, 13, 14, 15, 16, 17, 18], "{owner:#?}");

    let mut fixed: Vec<_> = src.lines().map(str::to_owned).collect();
    for warning in owner {
        let original = warning.message.split('`').nth(1).unwrap();
        let (suggested, _) = warning
            .message
            .split_once("Write `")
            .and_then(|(_, rest)| rest.split_once('`'))
            .unwrap_or_else(|| panic!("{warning}"));
        let row = &mut fixed[warning.span.line as usize - 1];
        assert!(row.contains(original), "{warning}\n{row}");
        *row = row.replacen(original, suggested, 1);
    }
    let fixed = fixed.join("\n") + "\n";
    assert!(ids(&fixed, "lower-env-in-owner").is_empty(), "{fixed}");
}

#[test]
fn window_env_warns_in_route_content_and_headers_drawn_there() {
    let header = concat!(
        "          header padding-top=\"env(safe-area-inset-top)\"\n",
        "            text \"Title\" role=\"heading\" padding-top=\"env(safe-area-inset-top)\"\n",
    );
    let body = "          text \"Body\" padding-top=\"env(safe-area-inset-top)\"\n";
    let other_heading = "            text \"Subtitle\" role=\"heading\"\n";
    let kept = "            view appearance=\"none\" padding-top=\"env(safe-area-inset-top)\"\n";
    let repeated = "            for n in [1] key=n\n              text \"More\" role=\"heading\"\n";
    let label = "          text \"Body\" aria-label=\"env(safe-area-inset-top)\"\n";
    for (route, rows, expected) in [
        ("", format!("{header}{body}"), &[10][..]),
        ("navigationBar=\"none\"", header.into(), &[8, 9][..]),
        (
            "navigationBar=(e.name == \"home\" ? \"none\" : \"auto\")",
            header.into(),
            &[8, 9][..],
        ),
        ("", format!("{header}{kept}"), &[8, 9, 10][..]),
        ("", format!("{header}{repeated}"), &[8, 9][..]),
        ("", label.into(), &[][..]),
        (
            "",
            format!("          column popover=none\n  {body}"),
            &[9][..],
        ),
        ("", format!("{header}{other_heading}"), &[8, 9][..]),
        ("", format!("{body}{header}"), &[8, 9, 10][..]),
        (
            "navigationPresentation=\"modal\"",
            header.into(),
            &[8, 9][..],
        ),
        (
            "navigationPresentation=\"popover\" navigationPopoverAnchor=\"root\"",
            header.into(),
            &[8, 9][..],
        ),
    ] {
        let src = sided(route, &rows);
        let mut lines = ids(&src, "lower-env-in-owner");
        lines.sort_unstable();
        assert_eq!(lines, expected, "{src}");
    }
}

fn app(body: &str) -> String {
    format!("component App\n  view\n{body}")
}

#[test]
fn value_moves_reader_warns_on_same_box_margin_and_inset() {
    let id = "lower-value-moves-reader";
    // Same-side margin, margin shorthand, positioned top/inset, RTL logical start, and own capture.
    for (label, body, expected) in [
        (
            "margin-top reading top",
            "    column height=844\n      box margin-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[4u32][..],
        ),
        (
            "margin shorthand matching top",
            "    column height=844\n      box margin=\"var(--exact-safe-area-inset-top) 0\"\n",
            &[4][..],
        ),
        (
            "margin shorthand on perpendicular side stays quiet",
            "    column height=844\n      box margin=\"0 var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "positioned top reading top",
            "    column height=844\n      box position=\"absolute\" top=\"var(--exact-safe-area-inset-top)\"\n",
            &[4][..],
        ),
        (
            "positioned inset shorthand reading right",
            "    column height=844\n      box position=\"relative\" inset=\"0 var(--exact-safe-area-inset-right) 0 0\"\n",
            &[4][..],
        ),
        (
            "static top has no layout effect",
            "    column height=844\n      box top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "rtl margin-right reads logical start",
            "    column height=844 direction=\"rtl\"\n      box margin-right=\"var(--exact-layout-margins-inset-start)\"\n      box margin-left=\"var(--exact-layout-margins-inset-start)\"\n",
            &[4][..],
        ),
        (
            "own capture read in same box margin-top",
            "    column height=844\n      box --t=\"var(--exact-safe-area-inset-top)\" margin-top=\"var(--t)\"\n",
            &[4][..],
        ),
        (
            "ancestor capture on fixed parent is the repair",
            "    column height=844 --t=\"var(--exact-safe-area-inset-top)\"\n      box margin-top=\"var(--t)\"\n",
            &[][..],
        ),
        (
            "raw targets never depend on box frame",
            "    column height=844\n      box margin-top=\"var(--exact-owner-safe-area-inset-top)\" margin-left=\"var(--exact-bar-inset-start)\"\n      box position=\"absolute\" top=\"var(--exact-window-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "display none is not measured",
            "    column height=844\n      box display=\"none\" margin-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
    ] {
        let src = app(body);
        assert_eq!(ids(&src, id), expected, "{label}:\n{src}");
    }

    // Class row overridden inline by `margin-top=0` does not warn.
    let overridden = "style Bad\n  margin-top=\"var(--exact-safe-area-inset-top)\"\n\ncomponent App\n  view\n    column height=844\n      box class=Bad margin-top=0\n      box class=Bad\n";
    assert_eq!(ids(overridden, id), [8], "{overridden}");
}

#[test]
fn value_moves_reader_warns_on_centred_and_end_aligned_boxes() {
    let id = "lower-value-moves-reader";
    for (label, body, expected) in [
        (
            "D9 worked example: vertically centred content-box child",
            "    column height=844 justify-content=\"center\"\n      column height=10 padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[4u32][..],
        ),
        (
            "centred border-box child with definite height stays quiet",
            "    column height=844 justify-content=\"center\"\n      column height=100 box-sizing=\"border-box\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "centred border-box child with auto height still grows",
            "    column height=844 justify-content=\"center\"\n      column box-sizing=\"border-box\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[4][..],
        ),
        (
            "horizontally centred via align-items",
            "    column width=390 height=844 align-items=\"center\"\n      column padding-left=\"var(--exact-safe-area-inset-left)\"\n",
            &[4][..],
        ),
        (
            "horizontally centred via margin auto with definite width",
            "    view width=390 height=844\n      column width=200 margin=\"0 auto\" padding-left=\"var(--exact-safe-area-inset-left)\"\n",
            &[4][..],
        ),
        (
            "end-aligned via justify-content flex-end",
            "    column height=844 justify-content=\"flex-end\"\n      column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[4][..],
        ),
        (
            "end-aligned via margin-top auto in column",
            "    column height=844\n      column margin-top=\"auto\" height=\"var(--exact-safe-area-inset-bottom)\"\n",
            &[4][..],
        ),
        (
            "column-reverse places items at the bottom end",
            "    column height=844 flex-direction=\"column-reverse\"\n      column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[4][..],
        ),
        (
            "absolute bottom=0 strip reading bottom has fixed bottom edge",
            "    column height=844 position=\"relative\"\n      column position=\"absolute\" bottom=0 left=0 right=0 height=\"var(--exact-safe-area-inset-bottom)\"\n",
            &[][..],
        ),
        (
            "absolute bottom=0 box reading top moves its top edge",
            "    column height=844 position=\"relative\"\n      column position=\"absolute\" bottom=0 left=0 right=0 height=\"var(--exact-safe-area-inset-top)\"\n",
            &[4][..],
        ),
        (
            "absolute centred via inset + margin auto",
            "    column height=844 position=\"relative\"\n      column position=\"absolute\" top=0 bottom=0 margin=\"auto 0\" height=\"var(--exact-safe-area-inset-top)\"\n",
            &[4][..],
        ),
        (
            "paint-only border-radius in centred box stays quiet",
            "    column height=844 justify-content=\"center\"\n      column height=40 border-radius=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "cross-axis horizontal padding in vertically centred stretched box stays quiet",
            "    column width=390 height=844 justify-content=\"center\"\n      column padding-left=\"var(--exact-safe-area-inset-left)\"\n",
            &[][..],
        ),
        (
            "raw target in centred box stays quiet",
            "    column height=844 justify-content=\"center\"\n      column padding-top=\"var(--exact-owner-safe-area-inset-top)\"\n",
            &[][..],
        ),
    ] {
        let src = app(body);
        assert_eq!(ids(&src, id), expected, "{label}:\n{src}");
    }
}

#[test]
fn value_moves_reader_warns_when_an_ancestor_sizes_to_the_box() {
    let id = "lower-value-moves-reader";
    for (label, body, expected) in [
        (
            "auto-height wrapper column sizes to reader on Y",
            "    column height=844\n      column\n        box height=\"var(--exact-safe-area-inset-bottom)\"\n",
            &[5u32][..],
        ),
        (
            "definite-height wrapper breaks ancestor sizing",
            "    column height=844\n      column height=200\n        box height=\"var(--exact-safe-area-inset-bottom)\"\n",
            &[][..],
        ),
        (
            "auto-width flex item in row sizes to reader on X",
            "    row width=390 height=844\n      column\n        box padding-left=\"var(--exact-safe-area-inset-left)\"\n",
            &[5][..],
        ),
        (
            "scroll flex=1 pane in row has fixed width",
            "    row width=390 height=844\n      scroll flex=1 height=\"100%\"\n        column padding-left=\"var(--exact-safe-area-inset-left)\"\n",
            &[][..],
        ),
        (
            "out-of-flow child does not size auto-height ancestor",
            "    column height=844\n      column position=\"relative\"\n        box position=\"absolute\" top=0 height=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "border-box definite height child does not grow auto-height ancestor",
            "    column height=844\n      column\n        column height=100 box-sizing=\"border-box\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
    ] {
        let src = app(body);
        assert_eq!(ids(&src, id), expected, "{label}:\n{src}");
    }

    // Fitted sheets size to their content vertically.
    for route_attr in [
        "navigationPresentation=\"modal\" navigationDetent=\"fit-content\"",
        "navigationPresentation=\"modal\" navigationDetent=\"fit-content large\"",
    ] {
        let src = sided(
            route_attr,
            "          column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
        );
        assert_eq!(ids(&src, id), [8], "{route_attr}:\n{src}");
    }
}

#[test]
fn observed_max_warns_for_live_top_read_in_scroller_under_large_title() {
    let id = "lower-safe-area-observed-max";
    let route = |route_attrs: &str, header: &str, body: &str| {
        sided(route_attrs, &format!("{header}{body}"))
    };
    let large_header =
        "          header\n            text \"Explore\" role=\"heading\" aria-level=1\n";
    let inline_header =
        "          header\n            text \"Explore\" role=\"heading\" aria-level=2\n";

    // Live top safe-area read inside a scroller under a large title warns and names `-exact-safe-area-track="observed-max"`.
    let live = route(
        "navigationBar=\"transparent\" position=\"absolute\" inset=0",
        large_header,
        "          scroll flex=1 min-height=0\n            column height=320 padding-top=\"calc(var(--exact-safe-area-inset-top) + 8px)\"\n",
    );
    let (_, warnings) = contract::compile_warned(&live);
    let found = warnings
        .iter()
        .find(|w| w.id == id)
        .unwrap_or_else(|| panic!("{warnings:?}"));
    assert_eq!(found.span.line, 11, "{found:?}");
    assert!(
        found
            .message
            .contains("-exact-safe-area-track=\"observed-max\""),
        "{found:?}"
    );

    // Adding `-exact-safe-area-track="observed-max"` silences the warning.
    let tracked = route(
        "navigationBar=\"transparent\" position=\"absolute\" inset=0",
        large_header,
        "          scroll flex=1 min-height=0\n            column height=320 -exact-safe-area-track=\"observed-max\" padding-top=\"calc(var(--exact-safe-area-inset-top) + 8px)\"\n",
    );
    assert_eq!(ids(&tracked, id), [0u32; 0], "{tracked}");

    // Capture declared on an ancestor without `observed-max` warns naming the capture,
    // even if the reading child sets `observed-max` (D9: choice is the declaring node's).
    let live_capture = route(
        "position=\"absolute\" inset=0 --hero-top=\"var(--exact-safe-area-inset-top)\"",
        large_header,
        "          scroll flex=1 min-height=0\n            column height=320 -exact-safe-area-track=\"observed-max\" padding-top=\"var(--hero-top)\"\n",
    );
    let (_, warnings) = contract::compile_warned(&live_capture);
    let found = warnings
        .iter()
        .find(|w| w.id == id)
        .unwrap_or_else(|| panic!("{warnings:?}"));
    assert_eq!(found.span.line, 11, "{found:?}");
    assert!(found.message.contains("--hero-top"), "{found:?}");

    // Capture declared with `-exact-safe-area-track="observed-max"` silences the warning.
    let tracked_capture = route(
        "position=\"absolute\" inset=0 -exact-safe-area-track=\"observed-max\" --hero-top=\"var(--exact-safe-area-inset-top)\"",
        large_header,
        "          scroll flex=1 min-height=0\n            column height=320 padding-top=\"var(--hero-top)\"\n",
    );
    assert_eq!(ids(&tracked_capture, id), [0u32; 0], "{tracked_capture}");

    // Inside a `list` under a large title also warns.
    let in_list = route(
        "position=\"absolute\" inset=0",
        large_header,
        "          list flex=1 min-height=0\n            column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
    );
    assert_eq!(ids(&in_list, id), [11], "{in_list}");

    // Cases that must stay quiet: inline title, navigationBar="none", scroller bar, fixed box,
    // horizontal-only scroller, bottom/keyboard/raw reads, and reader outside scroller.
    for (label, route_attrs, header, body) in [
        (
            "inline title (aria-level=2)",
            "position=\"absolute\" inset=0",
            inline_header,
            "          scroll flex=1 min-height=0\n            column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
        ),
        (
            "navigationBar=none",
            "navigationBar=\"none\" position=\"absolute\" inset=0",
            large_header,
            "          scroll flex=1 min-height=0\n            column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
        ),
        (
            "scroller bar stays pinned to scrollport",
            "position=\"absolute\" inset=0",
            large_header,
            "          scroll flex=1 min-height=0\n            row -exact-safe-area-bar=\"top\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
        ),
        (
            "fixed box inside scroller",
            "position=\"absolute\" inset=0",
            large_header,
            "          scroll flex=1 min-height=0\n            column position=\"fixed\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
        ),
        (
            "horizontal-only scroller",
            "position=\"absolute\" inset=0",
            large_header,
            "          scroll overflow-x=\"scroll\" overflow-y=\"hidden\" flex=1 min-height=0\n            column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
        ),
        (
            "bottom, keyboard, and raw window reads",
            "position=\"absolute\" inset=0",
            large_header,
            "          scroll flex=1 min-height=0\n            column padding-bottom=\"var(--exact-safe-area-inset-bottom)\" padding-top=\"var(--exact-keyboard-inset-top)\"\n            column padding-top=\"var(--exact-window-safe-area-inset-top)\"\n",
        ),
        (
            "reader outside scroller",
            "position=\"absolute\" inset=0",
            large_header,
            "          column padding-top=\"var(--exact-safe-area-inset-top)\"\n          scroll flex=1 min-height=0\n            text \"body\"\n",
        ),
    ] {
        let src = route(route_attrs, header, body);
        assert_eq!(ids(&src, id), [0u32; 0], "{label}:\n{src}");
    }
}

#[test]
fn value_moves_reader_handles_sticky_popover_bars_grid_and_alignment_edge_cases() {
    let id = "lower-value-moves-reader";
    for (label, body, expected) in [
        (
            "sticky inset does not move layout",
            "    column height=844\n      box position=\"sticky\" top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "popover defaults to absolute so top moves layout",
            "    column height=844\n      column id=\"pop\" popover=\"auto\" top=\"var(--exact-safe-area-inset-top)\"\n",
            &[4u32][..],
        ),
        (
            "top bar in centred column is laid out in its own top bar slot",
            "    column height=844 justify-content=\"center\"\n      row -exact-safe-area-bar=\"top\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "bottom bar reading top moves its top edge",
            "    column height=844\n      row -exact-safe-area-bar=\"bottom\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[4][..],
        ),
        (
            "grid auto item stretches in track while centred item warns",
            "    column display=\"grid\" height=844\n      column padding-top=\"var(--exact-safe-area-inset-top)\"\n      column align-self=\"center\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[5][..],
        ),
        (
            "auto-sized grid child does not claim ancestor content sizing",
            "    column display=\"grid\" height=844\n      column\n        box height=\"var(--exact-safe-area-inset-bottom)\"\n",
            &[][..],
        ),
        (
            "end auto margin overrides justify-content flex-end",
            "    column height=844 justify-content=\"flex-end\"\n      column margin-bottom=\"auto\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "absolute top=0 bottom=0 auto height is sized by insets",
            "    column height=844 position=\"relative\"\n      column position=\"absolute\" top=0 bottom=0 margin=\"auto 0\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "column-reverse flips flex-start but not logical start",
            "    column\n      column height=844 flex-direction=\"column-reverse\" justify-content=\"start\"\n        column padding-top=\"var(--exact-safe-area-inset-top)\"\n      column height=844 flex-direction=\"column-reverse\" justify-content=\"flex-start\"\n        column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[7][..],
        ),
        (
            "block align-content center moves vertical reader",
            "    view height=844 align-content=\"center\"\n      column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[4][..],
        ),
        (
            "wrap-reverse flips cross-axis flex-start to bottom end",
            "    row width=390 height=844 flex-wrap=\"wrap-reverse\" align-items=\"flex-start\"\n      column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[4][..],
        ),
        (
            "rtl margin-right auto pushes to visual left end",
            "    row width=390 height=844 direction=\"rtl\"\n      column margin-right=\"auto\" padding-left=\"var(--exact-safe-area-inset-left)\"\n",
            &[4][..],
        ),
        (
            "space-evenly and end alignments move vertical reader",
            "    column\n      column height=844 justify-content=\"space-evenly\"\n        column padding-top=\"var(--exact-safe-area-inset-top)\"\n      column height=844 justify-content=\"end\"\n        column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[5, 7][..],
        ),
        (
            "align-self unset inherits parent align-items center",
            "    column width=390 height=844 align-items=\"center\"\n      column align-self=\"unset\" padding-left=\"var(--exact-safe-area-inset-left)\"\n",
            &[4][..],
        ),
        (
            "two-value padding separates vertical Y from horizontal X",
            "    column width=390 height=844 justify-content=\"center\"\n      column padding=\"0 var(--exact-safe-area-inset-top)\"\n      column padding=\"var(--exact-safe-area-inset-top) 0\"\n",
            &[5][..],
        ),
        (
            "flex-basis acts on parent main axis only",
            "    row width=390 height=844 justify-content=\"center\"\n      column flex-basis=\"var(--exact-safe-area-inset-top)\"\n      column flex-basis=\"var(--exact-safe-area-inset-left)\"\n",
            &[5][..],
        ),
        (
            "fit-content width with margin auto centres horizontally",
            "    view width=390 height=844\n      column width=\"fit-content\" margin=\"0 auto\" padding-left=\"var(--exact-safe-area-inset-left)\"\n",
            &[4][..],
        ),
        (
            "unset height is auto even with border-box",
            "    column height=844 justify-content=\"center\"\n      column height=\"unset\" box-sizing=\"border-box\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[4][..],
        ),
        (
            "calc percentage in definite parent with border-box stays quiet",
            "    column height=844 justify-content=\"center\"\n      column height=\"calc(100% - 16px)\" box-sizing=\"border-box\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "dead fallback on valid ancestor or box-target observation stays quiet while unavailable/invalid fallbacks warn",
            "    column height=844\n      box --other=\"16px\"\n      column --fixed=\"16px\" --bad=\"var(--missing, var(--other))\" --cyc=\"var(--cyc)\" --recovered=\"var(--cyc, 16px)\" --self=\"var(--self, 16px)\"\n        box margin-top=\"var(--fixed, var(--exact-safe-area-inset-top))\"\n        box margin-top=\"var(--exact-system-minimum-layout-margins-inset-top, var(--exact-safe-area-inset-top))\"\n        box margin-top=\"var(--recovered, var(--exact-safe-area-inset-top))\"\n        box margin-top=\"var(--exact-presenter-safe-area-inset-top, var(--exact-safe-area-inset-top))\"\n        box margin-top=\"var(--bad, var(--exact-safe-area-inset-top))\"\n        box margin-top=\"var(--self, var(--exact-safe-area-inset-top))\"\n        box margin-top=\"var(--missing, var(--exact-safe-area-inset-top))\"\n",
            &[9, 10, 11, 12][..],
        ),
        (
            "chained and cyclic own captures terminate and detect incoming reads",
            "    column height=844\n      box --a=\"var(--exact-safe-area-inset-top)\" --b=\"var(--a)\" margin-top=\"var(--b)\"\n      box --x=\"var(--y)\" --y=\"var(--x)\" margin-top=\"var(--x)\"\n",
            &[4][..],
        ),
    ] {
        let src = app(body);
        assert_eq!(ids(&src, id), expected, "{label}:\n{src}");
    }

    // Shape 2 on `height` does not suggest `border-box`; Shape 2 on `padding-top` does.
    let (_, h_warn) = contract::compile_warned(&app(
        "    column height=844 justify-content=\"center\"\n      column height=\"var(--exact-safe-area-inset-top)\"\n",
    ));
    let h_msg = &h_warn.iter().find(|w| w.id == id).unwrap().message;
    assert!(!h_msg.contains("border-box"), "{h_msg}");
    let (_, p_warn) = contract::compile_warned(&app(
        "    column height=844 justify-content=\"center\"\n      column height=10 padding-top=\"var(--exact-safe-area-inset-top)\"\n",
    ));
    let p_msg = &p_warn.iter().find(|w| w.id == id).unwrap().message;
    assert!(p_msg.contains("border-box"), "{p_msg}");
}

#[test]
fn value_moves_reader_handles_routes_overrides_media_and_templates() {
    let id = "lower-value-moves-reader";

    // Auto-height `main`: route root and its in-flow child stay quiet (route is out of `main`'s flow).
    let auto_main = "routes nav\n  home \"/\"\ncomponent App\n  view\n    main navigationKey=`${top(nav).id}`\n      for e in stack(nav) key=e.id\n        column navigationKey=`${e.id}`\n          column padding-top=\"var(--exact-safe-area-inset-top)\"\n";
    assert_eq!(ids(auto_main, id), [0u32; 0], "{auto_main}");

    // Fitted sheet route root itself reading own `padding-top`, and cyclic `height="100%"` child, both warn.
    let fitted_root = sided(
        "navigationPresentation=\"modal\" navigationDetent=\"fit-content\" padding-top=\"var(--exact-safe-area-inset-top)\"",
        "          column height=\"100%\" box-sizing=\"border-box\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
    );
    assert_eq!(ids(&fitted_root, id), [7, 8], "{fitted_root}");

    // `navigationSizing="page"` keeps definite Y; `navigationSizing="fitted"` fits Y like `fit-content`;
    // `navigationWidthFollowsPreferredContentSize="true"` sizes to content on X.
    let page_sheet = sided(
        "navigationPresentation=\"modal\" navigationSizing=\"page\"",
        "          column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
    );
    assert_eq!(ids(&page_sheet, id), [0u32; 0], "{page_sheet}");
    let fitted_sizing = sided(
        "navigationPresentation=\"modal\" navigationSizing=\"fitted\" padding-top=\"var(--exact-safe-area-inset-top)\"",
        "          column height=\"100%\" box-sizing=\"border-box\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
    );
    assert_eq!(ids(&fitted_sizing, id), [7, 8], "{fitted_sizing}");
    let pref_width = sided(
        "navigationPresentation=\"modal\" navigationWidthFollowsPreferredContentSize=\"true\"",
        "          column width=\"var(--exact-safe-area-inset-left)\"\n",
    );
    assert_eq!(ids(&pref_width, id), [8], "{pref_width}");

    // Popover route gives benefit of the doubt on sizing rather than claiming definite or content-sized.
    let popover_route = sided(
        "navigationPresentation=\"popover\" navigationPopoverAnchor=\"root\"",
        "          column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
    );
    assert_eq!(ids(&popover_route, id), [0u32; 0], "{popover_route}");

    // Overridden `padding-top` and per-edge `margin` override silence the earlier read;
    // overriding only `margin-top` on a 2-value `margin` still leaves `margin-bottom` active.
    let overridden = "style S\n  padding-top=\"var(--exact-safe-area-inset-top)\"\n  margin=\"var(--exact-safe-area-inset-top) 0 0 0\"\nstyle S2\n  margin=\"var(--exact-safe-area-inset-top) 0\"\n\ncomponent App\n  view\n    column height=844 justify-content=\"center\"\n      column class=S padding-top=0 margin-top=0\n      column class=S padding=16 margin=0\n      column class=S2 margin-top=0\n";
    assert_eq!(ids(overridden, id), [12], "{overridden}");

    // `@media` block setting `box-sizing="border-box"` + `height=100` with its own `padding-top` stays quiet.
    let media_safe = "style Safe\n  @media (min-width: 600px)\n    height=100\n    box-sizing=\"border-box\"\n    padding-top=\"var(--exact-safe-area-inset-top)\"\n\ncomponent App\n  view\n    column height=844 justify-content=\"center\"\n      column class=Safe\n";
    assert_eq!(ids(media_safe, id), [0u32; 0], "{media_safe}");

    // Template shorthand splits segments preserving `${...}` holes; computed top / box-sizing get benefit of doubt.
    let templates = "component App\n  state on = false\n  state pad = 0\n  view\n    column\n      column height=844 position=\"relative\"\n        box margin=`${pad}px var(--exact-safe-area-inset-top)`\n        box margin=`var(--exact-safe-area-inset-top) ${pad}px`\n        box position=\"absolute\" top=(on ? 0 : 10) bottom=0 height=\"var(--exact-safe-area-inset-top)\"\n      column height=844 justify-content=\"center\" --h=\"100px\"\n        column height=100 box-sizing=(on ? \"border-box\" : \"content-box\") padding-top=\"var(--exact-safe-area-inset-top)\"\n        column height=\"var(--h)\" box-sizing=\"border-box\" padding-top=\"var(--exact-safe-area-inset-top)\"\n";
    assert_eq!(ids(templates, id), [8], "{templates}");
}

#[test]
fn observed_max_handles_bars_overflow_cascade_media_owners_and_shadowing() {
    let id = "lower-safe-area-observed-max";
    let large_header =
        "          header\n            text \"Explore\" role=\"heading\" aria-level=1\n";

    // Conditional button in `header` and `h1` shorthand still count as a large-title bar.
    let cond_btn = sided(
        "position=\"absolute\" inset=0",
        concat!(
            "          header\n",
            "            h1 \"Explore\"\n",
            "            if e.id == 0\n",
            "              button \"Add\"\n",
            "          scroll flex=1 min-height=0\n",
            "            column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
        ),
    );
    assert_eq!(ids(&cond_btn, id), [13], "{cond_btn}");

    // `position="absolute"` overrides `-exact-safe-area-bar="top"` inside scroller so it still scrolls.
    let abs_bar = sided(
        "position=\"absolute\" inset=0",
        &format!(
            "{large_header}          scroll flex=1 min-height=0\n            row position=\"absolute\" -exact-safe-area-bar=\"top\" padding-top=\"var(--exact-safe-area-inset-top)\"\n"
        ),
    );
    assert_eq!(ids(&abs_bar, id), [11], "{abs_bar}");

    // `object-position` reading top safe area inside scroller warns.
    let obj_pos = sided(
        "position=\"absolute\" inset=0",
        &format!(
            "{large_header}          scroll flex=1 min-height=0\n            image \"symbol:star\" object-position=\"center var(--exact-safe-area-inset-top)\"\n"
        ),
    );
    assert_eq!(ids(&obj_pos, id), [11], "{obj_pos}");

    // Overflow cascade: `overflow="hidden"` overrides `overflow-y="scroll"`; horizontal `list` is quiet;
    // `overflow-x="scroll"` with default `overflow-y="visible"` computes `overflow-y: auto` (warns).
    for (label, body, expected) in [
        (
            "overflow hidden overrides overflow-y scroll",
            "          scroll overflow-y=\"scroll\" overflow=\"hidden\" flex=1 min-height=0\n            column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "horizontal-only list does not scroll vertically",
            "          list overflow-x=\"scroll\" overflow-y=\"hidden\" flex=1 min-height=0\n            column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
        (
            "column overflow-x scroll computes overflow-y auto",
            "          column overflow-x=\"scroll\" flex=1 min-height=0\n            column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[11u32][..],
        ),
    ] {
        let src = sided("position=\"absolute\" inset=0", &format!("{large_header}{body}"));
        assert_eq!(ids(&src, id), expected, "{label}:\n{src}");
    }

    // Overridden `padding-top=0` from a style class silences `observed-max`.
    let overridden_max = format!(
        "style TopPad\n  padding-top=\"var(--exact-safe-area-inset-top)\"\n\n{}",
        sided(
            "position=\"absolute\" inset=0",
            &format!(
                "{large_header}          scroll flex=1 min-height=0\n            column class=TopPad padding-top=0\n            column class=TopPad padding=16\n"
            ),
        ),
    );
    assert_eq!(ids(&overridden_max, id), [0u32; 0], "{overridden_max}");

    // `@media` setting `-exact-safe-area-track="observed-max"` alongside its read stays quiet,
    // while `@media` reverting `-exact-safe-area-track="live"` on a node declaring `--live` warns.
    let media_cases = format!(
        concat!(
            "style TrackedMedia\n",
            "  @media (min-width: 600px)\n",
            "    -exact-safe-area-track=\"observed-max\"\n",
            "    padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            "style MediaRevertsLive\n",
            "  -exact-safe-area-track=\"observed-max\"\n",
            "  --live=\"var(--exact-safe-area-inset-top)\"\n",
            "  @media (min-width: 600px)\n",
            "    -exact-safe-area-track=\"live\"\n\n",
            "{}",
        ),
        sided(
            "position=\"absolute\" inset=0",
            &format!(
                "{large_header}          column class=MediaRevertsLive\n            scroll flex=1 min-height=0\n              column class=TrackedMedia\n              column padding-top=\"var(--live)\"\n"
            ),
        ),
    );
    assert_eq!(ids(&media_cases, id), [23], "{media_cases}");

    // Owner boundary: a live capture on `main` outside the route does NOT attribute to the route's large title.
    let main_capture = "routes nav\n  home \"/\"\ncomponent App\n  view\n    main navigationKey=`${top(nav).id}` width=\"100%\" height=\"100%\" --hero=\"var(--exact-safe-area-inset-top)\"\n      for e in stack(nav) key=e.id\n        column navigationKey=`${e.id}` position=\"absolute\" inset=0\n          header\n            text \"Explore\" role=\"heading\" aria-level=1\n          scroll flex=1 min-height=0\n            column padding-top=\"var(--hero)\"\n";
    assert_eq!(ids(main_capture, id), [0u32; 0], "{main_capture}");

    // Shadowed capture re-declared on the reading node itself attributes to `this column`, not an ancestor.
    let shadowed_self = sided(
        "position=\"absolute\" inset=0 --hero=\"var(--exact-safe-area-inset-top)\"",
        &format!(
            "{large_header}          scroll flex=1 min-height=0\n            column --hero=\"var(--exact-safe-area-inset-top)\" padding-top=\"var(--hero)\"\n"
        ),
    );
    let (_, warnings) = contract::compile_warned(&shadowed_self);
    let found = warnings.iter().find(|w| w.id == id).unwrap();
    assert!(
        found.message.contains("on this `column`"),
        "expected self attribution, got: {found:?}"
    );

    // Conditional class clears ancestor captures so grandchildren get the benefit of the doubt.
    let cond_class = format!(
        "style A\n  --hero=\"0px\"\nstyle B\n  opacity=1\n\n{}",
        sided(
            "position=\"absolute\" inset=0 --hero=\"var(--exact-safe-area-inset-top)\"",
            &format!(
                "{large_header}          column class=(e.id == 0 ? A : B)\n            scroll flex=1 min-height=0\n              column padding-top=\"var(--hero)\"\n"
            ),
        ),
    );
    assert_eq!(ids(&cond_class, id), [0u32; 0], "{cond_class}");
}

#[test]
fn safe_area_warnings_respect_accept_comments() {
    let accepted = sided(
        "position=\"absolute\" inset=0",
        concat!(
            "          header\n",
            "            text \"Explore\" role=\"heading\" aria-level=1\n",
            "          // exact-accept lower-value-moves-reader\n",
            "          box margin-top=\"var(--exact-safe-area-inset-top)\"\n",
            "          box margin-top=\"var(--exact-safe-area-inset-top)\"\n",
            "          scroll flex=1 min-height=0\n",
            "            // exact-accept lower-safe-area-observed-max\n",
            "            column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            "            column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
        ),
    );
    assert_eq!(
        ids(&accepted, "lower-value-moves-reader"),
        [12],
        "{accepted}"
    );
    assert_eq!(
        ids(&accepted, "lower-safe-area-observed-max"),
        [16],
        "{accepted}"
    );
}

#[test]
fn round_two_route_flex_media_branch_and_reservation_edge_cases() {
    let moves = "lower-value-moves-reader";
    let obs = "lower-safe-area-observed-max";

    // P1-1A/B: fitted sheet root with `position="absolute" inset=0` or cyclic `height="100%"` still warns.
    let fitted_abs = sided(
        "navigationPresentation=\"modal\" navigationDetent=\"fit-content\" position=\"absolute\" inset=0 padding-top=\"var(--exact-safe-area-inset-top)\"",
        "          text \"Hi\"\n",
    );
    assert_eq!(ids(&fitted_abs, moves), [7], "{fitted_abs}");

    let fitted_cyclic = sided(
        "navigationPresentation=\"modal\" navigationDetent=\"fit-content\" height=\"100%\" box-sizing=\"border-box\" padding-top=\"var(--exact-safe-area-inset-top)\"",
        "          text \"Hi\"\n",
    );
    assert_eq!(ids(&fitted_cyclic, moves), [7], "{fitted_cyclic}");

    // P1-1C: `navigationWidthFollowsPreferredContentSize="true"` warns on root and descendants even with `inset=0`.
    let pref_w = sided(
        "navigationPresentation=\"modal\" navigationWidthFollowsPreferredContentSize=\"true\" position=\"absolute\" inset=0 padding-left=\"var(--exact-safe-area-inset-left)\"",
        "          column width=\"var(--exact-safe-area-inset-left)\"\n",
    );
    assert_eq!(ids(&pref_w, moves), [7, 8], "{pref_w}");

    // P1-1D: static route root with `bottom=0` is not inset-anchored.
    let static_route = sided(
        "bottom=0 padding-top=\"var(--exact-safe-area-inset-top)\"",
        "          text \"Hi\"\n",
    );
    assert_eq!(ids(&static_route, moves), [0u32; 0], "{static_route}");

    // P1-1E: fitted sheet root with explicit definite `height=300` breaks Shape 3 for descendants.
    let fitted_fixed = sided(
        "navigationPresentation=\"modal\" navigationDetent=\"fit-content\" height=300",
        "          box height=\"var(--exact-safe-area-inset-bottom)\"\n",
    );
    assert_eq!(ids(&fitted_fixed, moves), [0u32; 0], "{fitted_fixed}");

    // P1-2, P1-3, P2-2, P2-3: wrapping flex cross-axis, fixed flex-basis vs flex-grow=1, concat shorthand.
    for (label, body, expected) in [
        (
            "wrapping flex container does not stretch cross-axis into fixed size (Shape 2)",
            "    row width=390 height=844 flex-wrap=\"wrap\" align-content=\"center\"\n      column padding-top=\"var(--exact-safe-area-inset-top)\"\n        text \"Hi\"\n",
            &[4u32][..],
        ),
        (
            "wrapping flex container sizes line to content (Shape 3)",
            "    row width=390 height=844 flex-wrap=\"wrap\" align-content=\"flex-start\"\n      column\n        box height=\"var(--exact-safe-area-inset-bottom)\"\n",
            &[5][..],
        ),
        (
            "fixed flex-basis with min-width=0 bounds column so descendant stays quiet",
            "    row width=390 height=844\n      column flex=\"0 0 120px\" min-width=0\n        box padding-left=\"var(--exact-safe-area-inset-left)\"\n",
            &[][..],
        ),
        (
            "flex-grow=1 keeps flex-basis auto so growing child still resizes column",
            "    column height=844\n      column flex-grow=1 min-height=0\n        box height=\"var(--exact-safe-area-inset-bottom)\"\n      column flex-grow=1 min-height=0\n        text \"Sibling\"\n",
            &[5][..],
        ),
        (
            "progress defaults to border-box so definite height in centred column stays quiet",
            "    column height=844 justify-content=\"center\"\n      progress value=0.5 height=10 padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            &[][..],
        ),
    ] {
        let src = app(body);
        assert_eq!(ids(&src, moves), expected, "{label}:\n{src}");
    }

    // P1-5A: mutually exclusive route branches do not leak a sibling branch's large title.
    let split_branch = "routes nav\n  home \"/\"\ncomponent App\n  state compact = false\n  view\n    main id=\"root\" navigationKey=`${top(nav).id}` width=\"100%\" height=\"100%\"\n      for e in stack(nav) key=e.id\n        column navigationKey=`${e.id}` position=\"absolute\" inset=0\n          if compact\n            header\n              h2 \"Detail\"\n            scroll flex=1 min-height=0\n              column padding-top=\"var(--exact-safe-area-inset-top)\"\n          else\n            header\n              h1 \"Explore\"\n            text \"Static\"\n";
    assert_eq!(ids(split_branch, obs), [0u32; 0], "{split_branch}");

    // P1-5B: non-choice `Part::Doubt` inside `header` (computed role) gets benefit of doubt.
    let doubt_header = sided(
        "position=\"absolute\" inset=0",
        concat!(
            "          header\n",
            "            h1 \"Explore\"\n",
            "            text \"Extra\" role=(e.id == 0 ? \"heading\" : \"none\")\n",
            "          scroll flex=1 min-height=0\n",
            "            column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
        ),
    );
    assert_eq!(ids(&doubt_header, obs), [0u32; 0], "{doubt_header}");

    // P1-6: `-exact-safe-area-padding` repair never recommends a raw target (raw reads 0 in reservations).
    let (_, res_warns) = contract::compile_warned(&app(
        "    column height=844 justify-content=\"center\"\n      column -exact-safe-area-padding=\"var(--exact-safe-area-inset-top) 0 0 0\"\n",
    ));
    let res_msg = &res_warns.iter().find(|w| w.id == moves).unwrap().message;
    assert!(!res_msg.contains("raw target"), "{res_msg}");

    // P1-7: conditional class with inline `-exact-safe-area-bar="top"` inside scroller stays quiet.
    let cond_bar = format!(
        "style BarA\n  opacity=1\nstyle BarB\n  opacity=0.9\n\n{}",
        sided(
            "position=\"absolute\" inset=0",
            concat!(
                "          header\n",
                "            h1 \"Explore\"\n",
                "          scroll flex=1 min-height=0\n",
                "            row class=(e.id == 0 ? BarB : BarA) -exact-safe-area-bar=\"top\"\n",
                "              column padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            ),
        ),
    );
    assert_eq!(ids(&cond_bar, obs), [0u32; 0], "{cond_bar}");

    // P2-1A/B: subsuming wider `@media` rules apply together; base `display="none"` shown in `@media` warns.
    let media_subsumes = concat!(
        "style Subsumed\n",
        "  @media (min-width: 600px)\n",
        "    height=100\n",
        "    box-sizing=\"border-box\"\n",
        "  @media (min-width: 900px)\n",
        "    padding-top=\"var(--exact-safe-area-inset-top)\"\n",
        "style ShownInMedia\n",
        "  display=\"none\"\n",
        "  @media (min-width: 900px)\n",
        "    display=\"flex\"\n",
        "    margin-top=\"var(--exact-safe-area-inset-top)\"\n\n",
        "component App\n",
        "  view\n",
        "    column height=844 justify-content=\"center\"\n",
        "      column class=Subsumed\n",
        "      column class=ShownInMedia\n",
    );
    assert_eq!(ids(media_subsumes, moves), [17], "{media_subsumes}");

    // Round 3 P1-1: non-element content root (`if`) after `header` still carries large-title state.
    let cond_scroller = "routes nav\n  home \"/\"\ncomponent App\n  state ready = true\n  view\n    main id=\"root\" navigationKey=`${top(nav).id}` width=\"100%\" height=\"100%\"\n      for e in stack(nav) key=e.id\n        column navigationKey=`${e.id}` position=\"absolute\" inset=0\n          header\n            h1 \"Explore\"\n          if ready\n            scroll flex=1 min-height=0\n              column padding-top=\"var(--exact-safe-area-inset-top)\"\n";
    assert_eq!(ids(cond_scroller, obs), [13], "{cond_scroller}");

    // Round 3 P1-2: class `@media` overlays apply on top of inline base attributes.
    let media_over_inline = concat!(
        "style WideMargin\n",
        "  @media (min-width: 600px)\n",
        "    margin-top=\"var(--exact-safe-area-inset-top)\"\n",
        "style SafeOnWide\n",
        "  @media (min-width: 600px)\n",
        "    height=100\n",
        "    box-sizing=\"border-box\"\n",
        "    padding-top=\"var(--exact-safe-area-inset-top)\"\n\n",
        "component App\n",
        "  view\n",
        "    column height=844 justify-content=\"center\"\n",
        "      box class=WideMargin margin-top=0\n",
        "      column class=SafeOnWide height=\"auto\" box-sizing=\"content-box\"\n",
    );
    assert_eq!(ids(media_over_inline, moves), [13], "{media_over_inline}");

    // Round 3 P2-1: `@media` vertical scroller marks direct child `-exact-safe-area-bar` as scroller bar.
    let media_scroller_bar = format!(
        "style WideScroll\n  @media (min-width: 900px)\n    overflow-y=\"scroll\"\n\n{}",
        sided(
            "position=\"absolute\" inset=0",
            concat!(
                "          header\n",
                "            h1 \"Explore\"\n",
                "          column class=WideScroll flex=1 min-height=0\n",
                "            row -exact-safe-area-bar=\"top\" padding-top=\"var(--exact-safe-area-inset-top)\"\n",
            ),
        ),
    );
    assert_eq!(
        ids(&media_scroller_bar, obs),
        [0u32; 0],
        "{media_scroller_bar}"
    );
}

mod platform_reach;

/// The `lower-web-unavailable-read` warnings of the view rows `body` under `styles`, each with its
/// line and message, in an app whose manifest names `hosts`. The view's rows begin at line `4 +`
/// the lines of `styles`.
fn web_unavailable(name: &str, hosts: &str, styles: &str, body: &str) -> Vec<(u32, String)> {
    let dir = super::scratch::Scratch::new(format!(
        "exact-web-unavailable-{name}-{}",
        std::process::id()
    ));
    std::fs::write(
        dir.join("app.json"),
        format!(r#"{{"app":{{"id":"dev.test.web","name":"Web"}},"host":{{{hosts}}}}}"#),
    )
    .unwrap();
    let src = format!("{styles}component App\n  view\n    column\n{body}");
    std::fs::write(dir.join("app.contract"), &src).unwrap();
    let (result, warnings) = contract::compile_path_all_warned(&dir.join("app.contract"), false);
    result.unwrap_or_else(|e| panic!("a warning never fails a build: {e:?}\n{src}"));
    warnings
        .into_iter()
        .filter(|w| w.id == "lower-web-unavailable-read")
        .map(|w| (w.span.line, w.message))
        .collect()
}

#[test]
fn a_read_the_web_leaves_unavailable_with_no_fallback_is_named_with_its_fallback() {
    // LLP 1123 D17: Duo Lab's `ReadingBody` had no side padding in a browser, which drops a
    // declaration whose `var()` has neither a value nor a fallback
    let web = r#""ios":{},"web":{}"#;
    let body = concat!(
        "      view padding-left=\"max(calc(var(--exact-safe-area-corners-inset-left) + 16px), 20px)\"\n",
        "      view padding-left=\"var(--exact-readable-content-inset-left)\" padding-right=\"var(--exact-layout-margins-inset-end)\"\n",
        "      view width=\"var(--exact-viewport-segment-width-0-0)\" left=\"var(--exact-viewport-segment-left-1-0)\"\n",
        "      view --gutter=\"var(--exact-layout-margins-inset-left)\" padding-left=\"var(--gutter, 8px)\"\n",
        "      view padding-top=\"var(--exact-safe-area-inset-start)\" padding-bottom=\"var(--exact-keyboard-inset-top)\"\n",
        "      view padding-left=\"var(--exact-layout-margins-inset-left, var(--exact-readable-content-inset-left))\"\n",
        "      view class=Gutter\n",
        "      view class=Gutter\n",
    );
    let styles = "style Gutter\n  padding-left=\"var(--exact-navigation-safe-area-inset-left)\"\n";
    let found = web_unavailable("named", web, styles, body);
    let said: Vec<(u32, &str)> = found
        .iter()
        .map(|(line, message)| {
            let (_, write) = message.split_once("Write `").expect(message);
            (*line, write.trim_end_matches('`'))
        })
        .collect();
    assert_eq!(
        said,
        [
            (
                6,
                "var(--exact-safe-area-corners-inset-left, var(--exact-safe-area-inset-left))"
            ),
            (7, "var(--exact-readable-content-inset-left, 16px)"),
            (7, "var(--exact-layout-margins-inset-end, 16px)"),
            (8, "var(--exact-viewport-segment-width-0-0, 100vw)"),
            (8, "var(--exact-viewport-segment-left-1-0, 0px)"),
            (9, "var(--exact-layout-margins-inset-left, 16px)"),
            (
                10,
                "var(--exact-safe-area-inset-start, var(--exact-safe-area-inset-left))"
            ),
            (10, "var(--exact-keyboard-inset-top, 0px)"),
            (11, "var(--exact-readable-content-inset-left, 16px)"),
            (
                2,
                "var(--exact-navigation-safe-area-inset-left, var(--exact-safe-area-inset-left))"
            ),
        ],
        "{found:#?}"
    );
    assert!(
        found[0].1.starts_with(
            "`padding-left` reads `var(--exact-safe-area-corners-inset-left)` with no fallback"
        ),
        "{found:#?}"
    );

    // Each fallback it names compiles and answers the warning
    let (mut styles, mut body) = (styles.to_string(), body.to_string());
    for (_, write) in &said {
        let (bare, _) = write.split_once(',').unwrap();
        styles = styles.replace(&format!("{bare})"), write);
        body = body.replace(&format!("{bare})"), write);
    }
    assert_eq!(web_unavailable("fixed", web, &styles, &body), []);
}

#[test]
fn a_read_the_web_answers_and_an_app_that_ships_no_web_are_not_warned() {
    let supplied = concat!(
        "      view padding-top=\"var(--exact-safe-area-inset-top)\" padding-bottom=\"var(--exact-keyboard-inset-bottom)\"\n",
        "      view padding-left=\"var(--exact-bar-inset-start)\" padding-right=\"var(--exact-readable-content-inset-right, 16px)\"\n",
        "      text \"var(--exact-readable-content-inset-left)\" aria-label=\"var(--exact-readable-content-inset-left)\"\n",
    );
    assert_eq!(web_unavailable("supplied", r#""web":{}"#, "", supplied), []);
    let native = "      view padding-left=\"var(--exact-readable-content-inset-left)\"\n";
    assert_eq!(
        web_unavailable("native", r#""ios":{},"macos":{}"#, "", native),
        []
    );
}

#[test]
fn reply_bar_patterns_above_a_routes_bottom_band_compile_quietly_with_fallbacks() {
    let compile_with_hosts = |name: &str, src: &str| {
        let dir =
            super::scratch::Scratch::new(format!("exact-reply-bar-{name}-{}", std::process::id()));
        std::fs::write(
            dir.join("app.json"),
            r#"{"app":{"id":"dev.test.replybar","name":"ReplyBar"},"host":{"ios":{},"android":{},"web":{}}}"#,
        )
        .unwrap();
        std::fs::write(dir.join("app.contract"), src).unwrap();
        let (result, warnings) =
            contract::compile_path_all_warned(&dir.join("app.contract"), false);
        result.unwrap_or_else(|e| panic!("{name}: {e:?}\n{src}"));
        warnings
            .into_iter()
            .map(|w| (w.id, w.span.line, w.message))
            .collect::<Vec<_>>()
    };

    // 1. Bar extends into the bottom band and pads from the screen's bottom.
    let extend = sided(
        r#"-exact-safe-area-ignore="container top" position="absolute" inset=0 display="flex" flex-direction="column""#,
        concat!(
            "          scroll flex=1 min-height=0\n",
            "            text \"Body\"\n",
            "          column -exact-safe-area-ignore=\"container bottom\" padding=\"8px 12px max(40px, calc(6px + var(--exact-safe-area-inset-bottom)))\"\n",
            "            text \"Field\"\n",
        ),
    );
    assert_eq!(compile_with_hosts("extend", &extend), []);

    // 2. Route takes the bottom band, pads its bottom and captures `--foot`.
    let route_capture = sided(
        r#"-exact-safe-area-ignore="container top bottom" padding-bottom="var(--exact-safe-area-inset-bottom)" --foot="var(--exact-safe-area-inset-bottom)" position="absolute" inset=0 display="flex" flex-direction="column""#,
        concat!(
            "          scroll flex=1 min-height=0\n",
            "            text \"Body\"\n",
            "          column padding=\"8px 12px max(6px, calc(40px - var(--foot, 0px)))\"\n",
            "            text \"Field\"\n",
        ),
    );
    assert_eq!(compile_with_hosts("route-capture", &route_capture), []);

    // 3. Outer `main` captures `--foot`; child uses raw owner read with `--foot` fallback.
    let owner_with_fallback = concat!(
        "routes nav\n  home \"/\"\ncomponent App\n  view\n",
        "    main id=\"root\" navigationKey=`${top(nav).id}` --foot=\"var(--exact-safe-area-inset-bottom)\" width=\"100%\" height=\"100%\"\n",
        "      for e in stack(nav) key=e.id\n",
        "        column navigationKey=`${e.id}` -exact-safe-area-ignore=\"container top\" position=\"absolute\" inset=0 display=\"flex\" flex-direction=\"column\"\n",
        "          scroll flex=1 min-height=0\n",
        "            text \"Body\"\n",
        "          column padding=\"8px 12px max(6px, calc(40px - var(--exact-owner-safe-area-inset-bottom, var(--foot, 0px))))\"\n",
        "            text \"Field\"\n",
    );
    assert_eq!(
        compile_with_hosts("owner-fallback", owner_with_fallback),
        []
    );

    // 4. Bare raw owner read warns on web unavailability, never on `lower-value-moves-reader`.
    let owner_bare = sided(
        r#"-exact-safe-area-ignore="container top" position="absolute" inset=0 display="flex" flex-direction="column""#,
        concat!(
            "          scroll flex=1 min-height=0\n",
            "            text \"Body\"\n",
            "          column padding=\"8px 12px max(6px, calc(40px - var(--exact-owner-safe-area-inset-bottom)))\"\n",
            "            text \"Field\"\n",
        ),
    );
    let bare_warnings = compile_with_hosts("owner-bare", &owner_bare);
    assert_eq!(bare_warnings.len(), 1, "{bare_warnings:#?}");
    assert_eq!(bare_warnings[0].0, "lower-web-unavailable-read");
    assert!(
        bare_warnings[0]
            .2
            .contains("var(--exact-owner-safe-area-inset-bottom)"),
        "{bare_warnings:#?}"
    );
}
