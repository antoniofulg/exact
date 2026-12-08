//! @ref LLP 1159.000 D4 — `style-undrawn`: for each target the app ships,
//! each style row it sets that the target's host does not draw there (the
//! schema's `hosts` column), once a row, scope and reason, naming each
//! target; `best-effort` says nothing; a value that leaves the row unset
//! is not judged.

use crate::scratch::Scratch;

fn app(name: &str, targets: &str, view: &str) -> Scratch {
    let dir = Scratch::new(format!("exact2-style-hosts-{name}-{}", std::process::id()));
    std::fs::write(
        dir.join("app.json"),
        format!("{{\"app\": {{\"id\": \"dev.test.styles\", \"name\": \"Styles\"}}, \"host\": {{{targets}}}}}"),
    )
    .unwrap();
    std::fs::write(dir.join("app.contract"), view).unwrap();
    dir.at("app.contract")
}

/// The `style-undrawn` messages, in source order.
fn undrawn(path: &std::path::Path) -> Vec<String> {
    let (plan, warnings) = contract::compile_path_all_warned(path, false);
    plan.unwrap_or_else(|e| panic!("{e:?}"));
    warnings
        .iter()
        .filter(|w| w.id == "style-undrawn")
        .map(|w| w.message.clone())
        .collect()
}

/// Two blended shapes, one by its own row and one by a class, and a
/// filtered box.
const BLENDED: &str = "style Multiplied\n  mix-blend-mode=\"multiply\"\n\ncomponent App\n  view\n    column\n      box filter=\"blur(4px)\" width=20 height=20\n      svg width=20 height=20\n        rect width=10 height=10 mix-blend-mode=\"screen\"\n        rect width=10 height=10 class=Multiplied\n";

#[test]
fn svg_blends_draw_on_every_graphical_host() {
    assert_eq!(undrawn(&app("blend", "\"ios\": {}, \"tvos\": {}, \"macos\": {}, \"web\": {}, \"android\": {}, \"linux\": {}, \"windows\": {}", BLENDED)), Vec::<String>::new());
}

#[test]
fn best_effort_and_an_unset_value_say_nothing() {
    // A backdrop blur differs on iOS and macOS: `vocab` says so, the lint
    // does not.
    let glass = "component App\n  view\n    column\n      box backdrop-filter=\"blur(8px)\" width=20 height=20\n      svg width=20 height=20\n        rect width=10 height=10 mix-blend-mode=\"normal\"\n";
    assert_eq!(
        undrawn(&app(
            "glass",
            "\"ios\": {}, \"macos\": {}, \"linux\": {}, \"android\": {}",
            glass
        )),
        Vec::<String>::new()
    );
}

#[test]
fn it_is_information_like_forma_unreachable() {
    assert!(contract_lower::warning_rank::information("style-undrawn"));
}

#[test]
fn popover_anchor_insets_report_style_undrawn_from_schema_hosts() {
    let view = "component App\n  view\n    column\n      column popover=\"auto\" left=14 right=14 top=\"anchor(bottom)\"\n      column popover=\"auto\" left=14 right=14 top=\"anchor(center)\"\n      column popover=\"auto\" left=14 right=14 bottom=\"anchor(top)\"\n      column popover=\"auto\" left=14 right=14 top=\"anchor(bottom)\" inset=10\n      box position=\"fixed\" top=20 bottom=10\n";
    // Web and painted targets (Linux, Windows, Android) ship no undrawn host for literal block anchor() insets.
    assert_eq!(
        undrawn(&app("anchor-web", "\"web\": {}", view)),
        Vec::<String>::new()
    );
    assert_eq!(
        undrawn(&app(
            "anchor-painted",
            "\"linux\": {}, \"windows\": {}, \"android\": {}",
            view
        )),
        Vec::<String>::new()
    );
    // Unsupported Apple targets (iOS, tvOS, macOS) read `anchor_top` /
    // `anchor_bottom`'s `hosts` entries, counting distinct non-overridden declarations.
    let messages = undrawn(&app(
        "anchor-native",
        "\"ios\": {}, \"tvos\": {}, \"macos\": {}, \"linux\": {}, \"windows\": {}, \"android\": {}, \"web\": {}",
        view,
    ));
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(
        messages[0].starts_with("`top` is not drawn on ")
            && messages[0].contains("set 2 times, the first at line 4")
            && messages[0].contains("`contract vocab top`"),
        "{}",
        messages[0]
    );
    assert!(
        messages[1].starts_with("`bottom` is not drawn on ")
            && messages[1].contains("set at line 6")
            && messages[1].contains("`contract vocab bottom`"),
        "{}",
        messages[1]
    );
    for msg in &messages {
        for host in ["ios", "tvos", "macos"] {
            assert!(msg.contains(host), "missing {host} in {msg}");
        }
        for placed in ["host.web", "linux", "windows", "android"] {
            assert!(!msg.contains(placed), "unexpected {placed} in {msg}");
        }
    }

    // Literal anchor() arriving via a component prop reports style-undrawn on Apple targets too.
    let prop_view = "component App\n  view\n    column\n      Card(pos=\"anchor(bottom)\")\ncomponent Card\n  props\n    pos: string\n  view\n    column id=\"card\" popover=\"auto\" left=14 right=14 top=pos position-try-fallbacks=\"flip-block\"\n";
    let apple = undrawn(&app(
        "anchor-apple-prop",
        "\"ios\": {}, \"macos\": {}, \"web\": {}",
        prop_view,
    ));
    assert_eq!(apple.len(), 1, "{apple:?}");
    assert!(
        apple[0].starts_with("`top` is not drawn on ")
            && apple[0].contains("ios")
            && apple[0].contains("macos")
            && !apple[0].contains("host.web"),
        "{}",
        apple[0]
    );
}

#[test]
fn active_transition_warns_once_per_declaration_for_unhonoured_targets() {
    let view = r#"style Press
  transition = "translate 280ms cubic-bezier(0.34, 1.56, 0.64, 1)"
  :active
    translate = "0px 5px"
    transition = "translate 60ms ease-out"

component App
  state n = 0
  action hit
    n = n + 1
  view
    column
      button class=Press press=hit
        text "One"
      button class=Press press=hit
        text "Two"
"#;
    let collect = |path: &std::path::Path| {
        let (plan, warnings) = contract::compile_path_all_warned(path, false);
        plan.unwrap_or_else(|e| panic!("{e:?}"));
        warnings
            .into_iter()
            .filter(|w| w.id == "active-transition-host")
            .collect::<Vec<_>>()
    };

    // Web and painted targets honour `:active transition`, so shipping them alone gets no warning.
    assert!(collect(&app("active-tr-web", "\"web\": {}", view)).is_empty());
    assert!(collect(&app(
        "active-tr-painted",
        "\"linux\": {}, \"windows\": {}, \"android\": {}, \"web\": {}",
        view,
    ))
    .is_empty());

    // App shipping iOS and Linux gets one line for two buttons sharing one `style`, naming only iOS.
    let both = collect(&app(
        "active-tr-ios-linux",
        "\"ios\": {}, \"linux\": {}, \"web\": {}",
        view,
    ));
    assert_eq!(both.len(), 1, "{both:?}");
    assert_eq!(both[0].span.line, 5, "{both:?}");
    assert!(
        both[0].message.contains("ios")
            && both[0]
                .message
                .contains("120 ms both ways there, whatever `transition` says")
            && !both[0].message.contains("linux")
            && !both[0].message.contains("host.web"),
        "{}",
        both[0].message
    );

    // Separate inline declarations (`"none"`, `""`, whitespace-only) warn at their own spans;
    // a press with no `:active transition` does not.
    let multi_decls = format!(
        r#"{view}      column press=hit
        :active
          translate = "0px 2px"
          transition = "none"
      column press=hit transition="translate 280ms"
        :active
          translate = "0px 2px"
          transition = ""
      column press=hit transition="translate 280ms"
        :active
          translate = "0px 2px"
          transition = "   "
      column press=hit transition="translate 280ms"
        :active
          translate = "0px 2px"
"#
    );
    let all = collect(&app(
        "active-tr-all",
        "\"ios\": {}, \"macos\": {}, \"linux\": {}, \"windows\": {}, \"android\": {}, \"web\": {}",
        &multi_decls,
    ));
    let lines: Vec<u32> = all.iter().map(|w| w.span.line).collect();
    assert_eq!(lines, vec![5, 20, 24, 28], "{all:?}");
    for host in ["ios", "macos"] {
        assert!(all[0].message.contains(host), "missing {host}: {}", all[0]);
    }
    for host in ["linux", "windows", "android", "host.web"] {
        assert!(
            !all[0].message.contains(host),
            "unexpected {host}: {}",
            all[0]
        );
    }
}

#[test]
fn active_transition_warns_for_each_reachable_winning_declaration() {
    let view = r#"style Dead
  :active
    transition = "translate 10ms"

style Fast
  :active
    transition = "translate 60ms"

style Slow
  :active
    transition = "translate 90ms"

component App
  state fast = true
  action toggle
    fast = !fast
  view
    column
      button class=(false ? Dead : none) press=toggle
        text "Folded away"
      button class=Dead press=toggle
        :active
          translate = "0px 5px"
          transition = "translate 120ms"
        text "Own row wins"
      button class=(fast ? Fast : (false ? Dead : Slow)) press=toggle
        :active
          translate = "0px 5px"
        text "Either class"
"#;
    let path = app("active-tr-precedence", "\"ios\": {}, \"linux\": {}", view);
    let (plan, warnings) = contract::compile_path_all_warned(&path, false);
    plan.unwrap_or_else(|e| panic!("{e:?}"));
    let lines: Vec<_> = warnings
        .iter()
        .filter(|w| w.id == "active-transition-host")
        .map(|w| w.span.line)
        .collect();
    assert_eq!(lines, [7, 11, 24], "{warnings:?}");
}

/// A native bake's compiles return the warning for its build to print: the
/// plain one, the one that scans Cargo's inputs alongside (Windows), and the
/// one that also projects Forma's Swift names.
#[test]
fn native_bake_compiles_return_the_active_transition_warning() {
    let path = app(
        "active-tr-native",
        "\"ios\": {}, \"linux\": {}",
        "style Press\n  transition = \"translate 280ms ease\"\n  :active\n    translate = \"0px 5px\"\n    transition = \"translate 60ms ease-out\"\n\ncomponent App\n  state n = 0\n  action hit\n    n = n + 1\n  view\n    button class=Press press=hit\n      text \"Press me\"\n",
    );
    let lines = |warned: &[contract::CompileError]| {
        warned
            .iter()
            .filter(|w| w.id == "active-transition-host")
            .map(|w| w.span.line)
            .collect::<Vec<_>>()
    };
    for parallel in [false, true] {
        let (_, (compiled, warned)) =
            contract::watch_native_build(&path, parallel, |watch| watch.compile(&path, false));
        compiled.unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(lines(&warned), [5], "parallel {parallel}: {warned:?}");
    }
    let (compiled, warned) = contract::forma_gen::compile_path_swift(&path, false);
    compiled.unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(lines(&warned), [5], "{warned:?}");
}

#[test]
fn box_transform_reports_style_undrawn_for_android_only() {
    let view = r#"component App
  view
    column
      box transform="skewX(-3deg) scaleY(1.06)" width=100 height=40
      box scale=2 transform="translate(0px, 25px)" width=100 height=40
      box transform="skewX(-3deg) scaleY(106%)" width=100 height=40
      box transform="skewX(10deg)" width=100 height=40
        @media (min-width: 600px)
          transform="skewX(-3deg)"
      box transform="translate(0px, 25px) scale(0.8)" width=100 height=40
      box transform="none" width=100 height=40
      svg width=20 height=20
        rect width=10 height=10 transform="skewX(-3deg)"
"#;
    assert_eq!(
        undrawn(&app(
            "transform-drawn",
            "\"web\": {}, \"ios\": {}, \"tvos\": {}, \"macos\": {}, \"linux\": {}, \"windows\": {}",
            view
        )),
        Vec::<String>::new()
    );
    let messages = undrawn(&app(
        "transform-native",
        "\"ios\": {}, \"tvos\": {}, \"macos\": {}, \"linux\": {}, \"windows\": {}, \"android\": {}, \"web\": {}",
        view,
    ));
    assert_eq!(messages.len(), 1, "{messages:?}");
    let msg = &messages[0];
    assert!(
        msg.starts_with("`transform` is not drawn on ")
            && msg.contains("expo/exact#3322")
            && msg.contains("set 5 times, the first at line 4")
            && msg.contains("`contract vocab transform`"),
        "{msg}"
    );
    assert!(msg.contains("android"), "missing android in {msg}");
    // Apple, desktop painted and web hosts draw it (macOS best-effort, not refused).
    for host in ["ios", "tvos", "macos", "linux", "windows", "host.web"] {
        assert!(!msg.contains(host), "unexpected {host} in {msg}");
    }
    // Rewritten-only box transforms (including beside `@media scale` or `@media transform="none"`)
    // lower to individual rows and emit no warning.
    let rewritten = "component App\n  view\n    column\n      box transform=\"translate(0px, 25px) scale(0.8)\" width=100 height=40\n      box transform=\"translate(0px, 25px)\" width=100 height=40\n        @media (min-width: 600px)\n          scale=2\n      box transform=\"translateY(50%)\" width=100 height=40\n        @media (min-width: 600px)\n          transform=\"none\"\n";
    assert_eq!(
        undrawn(&app(
            "transform-rewritten",
            "\"ios\": {}, \"macos\": {}, \"linux\": {}, \"windows\": {}, \"android\": {}",
            rewritten,
        )),
        Vec::<String>::new()
    );
}
