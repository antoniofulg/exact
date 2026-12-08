use super::*;
use crate::presenter::PainterChoice;

const SRC: &str = r##"routes nav
  home "/"
  note "/note/:note"
  notfound

component App
  derive current = top(nav)
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${current.id}` navigationBack="back" navigate=follow width="100%" height="100%" testId="root"
      for e in stack(nav) key=e.id
        column navigationKey=`${e.id}` testId=`route-${e.name}` position="absolute" inset=0 padding=10 background-color="#fff"
          text "- [Note](/note/3) and [out](https://example.com) and [inert](ftp://x)" markup="markdown" testId=`reader-${e.name}` font-size=16
"##;

/// Where the run linking to `href` paints in `reader`, in window points.
fn link(p: &mut Presenter<()>, reader: &str, href: &str) -> (f32, f32) {
    p.frame();
    let kernel = p.host.kernel();
    let id = kernel
        .node_by_key(kernel.find_by_test_id(reader)[0])
        .unwrap()
        .id;
    let content = exact_kernel::svg::scene::content_box(kernel, &kernel.node(id).unwrap());
    let rect = p.rect_of(id).unwrap();
    let paragraph = p.paragraph(id).unwrap();
    let (line, baseline) = paragraph
        .layout_runs()
        .zip(paragraph.baselines())
        .next()
        .unwrap();
    let g = line
        .glyphs
        .iter()
        .find(|g| paragraph.runs()[g.run(line.run_base)].href == href)
        .unwrap();
    (
        rect.0 + content.0 + g.x + g.w / 2.0,
        rect.1 + content.1 + baseline - 4.0,
    )
}

#[test]
fn a_markdown_link_to_a_route_navigates_and_one_out_of_the_app_is_logged() {
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(SRC),
        (),
        (400., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    // An inert target paints as words and is no link (`markup::target`).
    assert!(p
        .paragraph_runs_with_href("reader-home")
        .iter()
        .all(|h| h != "ftp://x"));
    let (x, y) = link(&mut p, "reader-home", "/note/3");
    p.press_at(x, y, 10.);
    assert!(
        !p.host.kernel().find_by_test_id("route-note").is_empty(),
        "the route was pushed"
    );
    let (x, y) = link(&mut p, "reader-note", "https://example.com");
    p.press_at(x, y, 20.);
    assert!(
        p.host
            .runner()
            .journal()
            .any(|l| l.contains("openURL https://example.com")),
        "{:?}",
        p.host.runner().journal().collect::<Vec<_>>()
    );
}

#[test]
fn adjacent_inline_links_are_hit_at_their_painted_boundary() {
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(
            r#"component App
  view
    column padding-left=4
      text font-size=16 testId="line"
        text "A" href="/first" testId="first"
        text "B" href="/second" testId="second"
"#,
        ),
        (),
        (200., 100.),
        2.625,
        std::path::PathBuf::new(),
        PainterChoice::Canvas,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.frame();
    let k = p.host.kernel();
    let node = k.node_by_key(k.find_by_test_id("line")[0]).unwrap();
    assert_eq!(node.frame.x, 4.);
    let ids = ["first", "second"].map(|name| k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id);
    let paragraph = p.paragraph(node.id).unwrap();
    let line = paragraph.layout_runs().next().unwrap();
    let second = line
        .glyphs
        .iter()
        .find(|g| g.run(line.run_base) == 1)
        .unwrap();
    let x = node.frame.x + second.x;
    let y = paragraph.baselines()[0] - 4.;
    for (dx, id) in [-0.25, 0.25].into_iter().zip(ids) {
        assert_eq!(p.hit(x + dx / 2.625, y), Some(id));
    }
}

/// A `display: none` run makes no run, and an image in the text makes one
/// (LLP 1011.002): a link after either is hit as itself.
#[test]
fn links_after_a_hidden_run_and_an_image_are_hit_as_themselves() {
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(
            r#"component App
  view
    column
      text font-size=16 testId="line"
        text "A " href="/first"
        text "gone " href="/hidden" display="none"
        text "B" href="/second" testId="second"
        image "app:/x.png" width=16 height=8
        text "C" href="/third" testId="third"
        text "D" href="/fourth"
"#,
        ),
        (),
        (200., 100.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.frame();
    let k = p.host.kernel();
    let node = k.node_by_key(k.find_by_test_id("line")[0]).unwrap();
    let paragraph = p.paragraph(node.id).unwrap();
    let line = paragraph.layout_runs().next().unwrap();
    let (line_id, y) = (node.id, node.frame.y + paragraph.baselines()[0] - 4.);
    // The image is run 2.
    let links = [(1, "second"), (3, "third")].map(|(run, name)| {
        let g = line.glyphs.iter().find(|g| g.run(line.run_base) == run);
        let g = g.unwrap();
        let id = k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id;
        (name, id, node.frame.x + g.x + g.w / 2.)
    });
    for (name, id, x) in links {
        assert_eq!(p.hit(x, y), Some(id), "{name}");
        assert_eq!(p.run_link(line_id, x, y), Some(format!("/{name}")));
    }
}

#[test]
fn a_url_from_outside_goes_to_the_root_when_it_routes_it() {
    // The compiler supplies a fallback even when the source omits one.
    let mut plan = exact_plan::Plan::decode(&crate::test_plan(SRC)).unwrap();
    plan.routes.retain(|route| !route.notfound);
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &plan.encode(),
        (),
        (400., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    // A scheme's URL as Android's intent data carries it: its location, as a link's.
    assert_eq!(p.open_location("shelf://note/7", 10.), None);
    assert!(!p.host.kernel().find_by_test_id("route-note").is_empty());
    let notes = p.host.kernel().find_by_test_id("route-note").len();
    assert_eq!(p.open_location("/note/8?from=shortcut", 20.), None);
    assert_eq!(
        p.host.kernel().find_by_test_id("route-note").len(),
        notes + 1
    );
    // The agent's `type <root> <url>` delivers a URL as one from outside.
    let kernel = p.host.kernel();
    let root = kernel
        .node_by_key(kernel.find_by_test_id("root")[0])
        .unwrap()
        .id;
    p.type_text(root, "shelf://note/9").unwrap();
    assert_eq!(
        p.host.kernel().find_by_test_id("route-note").len(),
        notes + 2
    );
    // A path no route matches is refused, and nothing moves.
    assert_eq!(
        p.open_location("/elsewhere", 30.).as_deref(),
        Some("open /elsewhere: no route matches it")
    );
    assert_eq!(
        p.host.kernel().find_by_test_id("route-note").len(),
        notes + 2
    );
}

#[test]
fn a_url_from_outside_uses_the_notfound_route() {
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(SRC),
        (),
        (400., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    assert!(!p.host.runner().route_matches("/nope-missing"));
    assert_eq!(
        p.open_location("shelf:///nope-missing?from=link#detail", 10.),
        None
    );
    let change = p.host.router_op().unwrap();
    assert_eq!(change.location(), "/nope-missing?from=link#detail");
    assert_eq!(change.visits.len(), 2);
    assert_eq!(p.host.kernel().find_by_test_id("route-notfound").len(), 1);
    assert_eq!(p.open_location("/note/7", 20.), None);
    assert_eq!(p.host.kernel().find_by_test_id("route-note").len(), 1);
}

impl Presenter<()> {
    fn paragraph_runs_with_href(&mut self, reader: &str) -> Vec<String> {
        self.frame();
        let kernel = self.host.kernel();
        let id = kernel
            .node_by_key(kernel.find_by_test_id(reader)[0])
            .unwrap()
            .id;
        let runs = self.paragraph(id).unwrap().runs();
        runs.iter()
            .map(|r| r.href.clone())
            .filter(|h| !h.is_empty())
            .collect()
    }
}

#[test]
fn android_open_url_waits_for_the_intent_and_keeps_declarations_out_of_links() {
    let source = r#"component App
  state status = ""
  action hear(value: string)
    status = status + value
  view
    input id="result" change=hear
"#;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (300., 500.),
        1.,
        Default::default(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none());
    p.compat =
        r#"{"inputs":{"capabilities":{"openUrlSchemes":["demo","unhandled","file","intent"]}}}"#
            .into();
    p.serve_requests();
    let status = |p: &Presenter<()>| {
        p.host
            .runner()
            .slot("status")
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    };
    let open = |p: &mut Presenter<()>, url: &str| {
        p.open_url(&[
            exact_plan::Value::from(url),
            exact_plan::Value::from("result"),
        ]);
    };
    assert!(
        !p.leave("demo:///links"),
        "an inline link keeps its own policy"
    );
    p.take_requests();
    open(&mut p, "DeMo:///links?from=test");
    let words = p
        .take_requests()
        .expect("the declared scheme reaches Android");
    assert_eq!(words[0], 1);
    let accepted = words[1] as u32;
    open(&mut p, "unhandled://item");
    let missing = p.take_requests().unwrap()[1] as u32;
    assert_ne!(accepted, missing);
    p.requests_reset();
    assert_eq!(status(&p), "");
    assert!(p.answer_request(missing, Some("failed")));
    assert!(p.answer_request(accepted, Some("opened")));
    assert!(!p.answer_request(accepted, Some("opened")));
    assert_eq!(status(&p), "failedopened");
    p.take_requests();
    for url in [
        "unlisted:thing",
        "file:///path",
        "intent:thing",
        "demo:\0bad",
    ] {
        open(&mut p, url);
        assert!(p.take_requests().is_none());
    }
    assert_eq!(status(&p), "failedopenedfailedfailedfailedfailed");
    open(&mut p, "https://example.com");
    let old = p.take_requests().unwrap()[1] as u32;
    p.open_url(&[exact_plan::Value::from("https://example.com/queued")]);
    p.opens_replaced();
    assert!(!p.answer_request(old, Some("opened")));
    let queued = p
        .take_requests()
        .expect("an issued link still opens after reload");
    assert_eq!(queued[0], 1);
    open(&mut p, " app-settings: ");
    assert!(p.take_requests().is_none());

    p.agent = true;
    let before = status(&p);
    open(&mut p, "demo:///links");
    assert_eq!(status(&p), before + "opened");
    assert!(p.take_requests().is_none());
    assert!(p
        .host
        .runner()
        .journal()
        .any(|s| s.contains("openURL demo: journaled under the agent")));
}

#[test]
fn a_refused_open_url_journals_its_scheme_and_none_of_the_url() {
    let source = r#"component App
  view
    text "x"
"#;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (300., 500.),
        1.,
        Default::default(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none());
    p.compat = r#"{"inputs":{"capabilities":{"openUrlSchemes":["demo"]}}}"#.into();
    p.serve_requests();
    for url in [
        "unknown:/route?token=private",
        "JavaScript:alert('private')",
        "demo:\0private",
        "/route?token=private",
        "not a url: private",
    ] {
        p.open_url(&[exact_plan::Value::from(url)]);
    }
    assert!(p.take_requests().is_none());
    let refused: Vec<String> = p
        .host
        .runner()
        .journal()
        .filter_map(|l| l.find("openURL refused").map(|at| l[at..].to_owned()))
        .collect();
    let head = |l: &String| l.split(" is not ").next().unwrap_or_default().to_owned();
    assert_eq!(
        refused.iter().map(head).collect::<Vec<_>>(),
        [
            "openURL refused: unknown:",
            "openURL refused: javascript:",
            "openURL refused: demo:",
            "openURL refused: a URL with no scheme",
            "openURL refused: a URL with no scheme",
        ]
    );
    assert!(
        refused.iter().all(|l| !l.contains("private")),
        "{refused:?}"
    );
}

#[test]
fn desktop_links_and_open_url_commands_use_the_registered_handler() {
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    let source = r#"component App
  action launch
    openURL("https://example.com/command?x=1&y=2")
  view
    column width=400 height=300
      text "[Open](https://example.com/link)" markup="markdown" testId="reader" font-size=16
      button press=launch testId="launch" height=40
        text "Open a URL"
"#;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (400., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let opened = Rc::new(RefCell::new(Vec::new()));
    let fail = Rc::new(Cell::new(false));
    p.set_url_opener({
        let (opened, fail) = (opened.clone(), fail.clone());
        move |url| {
            opened.borrow_mut().push(url.to_owned());
            if fail.get() {
                Err("no registered handler".into())
            } else {
                Ok(())
            }
        }
    });
    let (x, y) = link(&mut p, "reader", "https://example.com/link");
    p.press_at(x, y, 10.);
    let launch = p.host.kernel().find_by_test_id("launch")[0];
    p.tap(p.host.kernel().node_by_key(launch).unwrap().id)
        .unwrap();
    p.run_commands(|| ());
    assert_eq!(
        &*opened.borrow(),
        &[
            "https://example.com/link",
            "https://example.com/command?x=1&y=2",
        ]
    );
    for url in [
        " HTTP://example.com/café ",
        "mailto:hello@example.com",
        "tel:+15555550123",
    ] {
        assert!(p.leave(url));
        assert_eq!(opened.borrow().last().unwrap(), url.trim());
    }
    let before = opened.borrow().len();
    for url in [
        "/route",
        "//example.com",
        "file:///test.exe",
        "javascript:alert(1)",
        "ftp://example.com",
        "https://example.com\0ignored",
    ] {
        assert!(!p.leave(url), "{url:?}");
    }
    p.open_url(&[exact_plan::Value::from("app-settings:")]);
    assert_eq!(opened.borrow().len(), before);
    assert!(p.take_requests().is_none());
    fail.set(true);
    assert!(p.leave("https://example.com/unavailable"));
    assert_eq!(opened.borrow().len(), before + 1);
    assert!(p
        .host
        .runner()
        .journal()
        .any(|line| line.contains("no registered handler")));
}

#[test]
fn a_link_with_both_href_and_press_runs_press_without_following_href() {
    let source = r#"routes nav
  home "/"
  step "/step/:n"
component App
  state taps = 0
  action follow(url: string)
    nav = go(nav, url)
  action count
    taps = taps + 1
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow width="100%" height="100%"
      for e in stack(nav) key=e.id
        column navigationKey=`${e.id}` position="absolute" inset=0
          link href="/step/1" press=count testId="both" height=40
            text "Go to step"
          link href="/step/2" testId="plain" height=40
            text "Plain link"
          text `depth ${depth(nav)} taps ${taps}` testId="status"
"#;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (400., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let status = |p: &Presenter<()>| {
        let k = p.host.kernel();
        let key = k.find_by_test_id("status")[0];
        k.node_by_key(key)
            .unwrap()
            .props
            .str(PropId::Text)
            .unwrap()
            .to_string()
    };
    let node_id = |p: &Presenter<()>, tid: &str| {
        let k = p.host.kernel();
        k.node_by_key(k.find_by_test_id(tid)[0]).unwrap().id
    };
    // Pointer tap on a link with both `href` and `press`: runs `press`, does not follow `href`.
    let both = node_id(&p, "both");
    p.tap(both).unwrap();
    assert_eq!(status(&p), "depth 1 taps 1");
    // Keyboard Enter on the same link: runs `press`, does not follow `href`.
    p.set_focus(Some(both), 10.);
    p.key_down("Enter", 10.);
    assert_eq!(status(&p), "depth 1 taps 2");
    // A link with `href` alone still follows it.
    let plain = node_id(&p, "plain");
    p.tap(plain).unwrap();
    assert_eq!(status(&p), "depth 2 taps 2");
}

#[test]
fn a_link_takes_the_press_without_notifying_ancestors() {
    let plan = crate::test_plan(
        r#"component App
  state outer = 0
  state inner = 0
  state destination = "https://example.com/before-focus"
  action outside
    outer = outer + 1
  action inside
    inner = inner + 1
  action checked(v: bool)
    inner = v ? 1 : 0
  action moved(dx: number, dy: number)
    inner = inner + dx
  action focused
    destination = "https://example.com/focused"
  view
    column
      text "Actions" aria-actions="plain" testId="actions"
      column press=outside -exact-press-opacity=0.5
        link href="https://example.com/plain" id="plain" testId="plain" height=40 -exact-press-opacity=0.5
          text "Plain"
        text press=outside
          text "Inline" href="https://example.com/inline" testId="inline"
        text "[Markdown](https://example.com/markdown)" markup="markdown" press=outside testId="markdown"
        link href="https://example.com/wrapped" height=40
          column press=inside testId="wrapped" height=40 -exact-press-opacity=0.5
            text "Inside"
        column disabled=true
          link href="https://example.com/disabled" testId="disabled" height=40
            text "Disabled"
        link href="https://example.com/checkbox"
          input type="checkbox" change=checked testId="checkbox"
        button "Button" testId="button" height=40
        box pan=moved
          link href=destination focus=focused testId="focused" height=40
"#,
    );
    let mut results = Vec::new();
    for (name, inputs, expected) in [
        (
            "plain",
            &[
                "tap", "point", "finger", "mouse", "Enter", "access", "custom",
            ][..],
            (true, 0., 0.),
        ),
        (
            "inline",
            &["tap", "point", "finger", "mouse", "Enter"][..],
            (true, 0., 0.),
        ),
        (
            "markdown",
            &["point", "finger", "mouse"][..],
            (true, 0., 0.),
        ),
        (
            "wrapped",
            &["tap", "point", "finger", "mouse"][..],
            (true, 0., 1.),
        ),
        (
            "disabled",
            &["tap", "point", "finger", "mouse", "Enter"][..],
            (false, 0., 0.),
        ),
        ("checkbox", &["mouse"][..], (false, 0., 1.)),
        ("button", &["tap", "point"][..], (false, 1., 0.)),
        ("focused", &["mouse"][..], (true, 0., 0.)),
    ] {
        for &input in inputs {
            let (mut p, error) = Presenter::boot_with_fixture_fonts(
                &plan,
                (),
                (400., 300.),
                1.,
                std::path::PathBuf::new(),
                PainterChoice::Cpu,
            )
            .unwrap();
            assert!(error.is_none(), "{error:?}");
            let node = |p: &Presenter<()>, id| {
                let k = p.host.kernel();
                k.node_by_key(k.find_by_test_id(id)[0]).unwrap().id
            };
            let id = node(&p, name);
            let url = format!("https://example.com/{name}");
            let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let seen = opened.clone();
            p.set_url_opener(move |url| {
                seen.borrow_mut().push(url.to_owned());
                Ok(())
            });
            p.frame();
            let (x, y) = match name {
                "inline" => p.inline_fragment_boxes(id)[0].1,
                "markdown" => link(&mut p, name, &url),
                _ => p.box_of(id).unwrap().center(),
            };
            match input {
                "tap" => {
                    p.tap(id).unwrap();
                }
                "point" => {
                    p.press_at(x, y, 0.);
                }
                "finger" | "mouse" => {
                    p.agent_finger(input == "finger");
                    p.pointer_down(x, y, 0.).unwrap();
                    if name == "focused" {
                        assert_ne!(p.focus, Some(id));
                    }
                    p.pointer_up(x, y, 10.).unwrap();
                }
                "Enter" => {
                    p.set_focus(Some(id), 0.);
                    p.key_down("Enter", 10.);
                }
                "access" | "custom" => {
                    p.reader_access(1.0, false).unwrap();
                    let view = if input == "custom" {
                        node(&p, "actions")
                    } else {
                        id
                    };
                    let access = p
                        .access_told()
                        .iter()
                        .find(|n| n.view == view)
                        .unwrap_or_else(|| panic!("{name} via {input}: view {view} is not exposed"))
                        .id;
                    assert!(if input == "custom" {
                        p.access_custom_action(access, id, 0.)
                    } else {
                        p.access_act(access, super::super::access::act::CLICK, 0., 0.)
                    });
                }
                _ => unreachable!(),
            }
            let opened = opened.borrow();
            let want: &[_] = if expected.0 {
                std::slice::from_ref(&url)
            } else {
                &[]
            };
            let run = p.host.runner();
            if opened.as_slice() != want
                || run.slot("outer") != Some(&exact_plan::Value::Number(expected.1))
                || run.slot("inner") != Some(&exact_plan::Value::Number(expected.2))
            {
                results.push(format!(
                    "{name} via {input}: opened {opened:?}, outer {:?}, inner {:?}",
                    run.slot("outer"),
                    run.slot("inner"),
                ));
            }
        }
    }
    assert!(results.is_empty(), "{}", results.join("\n"));
}

#[test]
fn external_route_policy_restricts_open_launch_and_agent_type_but_allows_in_app_links() {
    let source = r#"routes nav external=none fallback=notifUnknown
  home "/"
  notifItem "/notifications/item/:id" external=link
  notifUnknown "/notifications/unknown" external=link
  transfer "/transfer"
  notfound
component App
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow width="100%" height="100%" testId="root"
      for e in stack(nav) key=e.id
        column navigationKey=`${e.id}` position="absolute" inset=0
          link href="/transfer" testId=`to-transfer-${e.id}` height=40
            text "Transfer"
          text top(nav).url testId=`url-${e.id}`
"#;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(source),
        (),
        (400., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    // Warm external open (push/link/scheme) to disallowed route redirects to fallback.
    assert_eq!(p.open_location("wallet://transfer?amount=500", 10.), None);
    assert_eq!(p.host.router_op().unwrap().url, "/notifications/unknown");
    // Warm external open to allowlisted route succeeds.
    assert_eq!(p.open_location("wallet://notifications/item/7", 20.), None);
    assert_eq!(p.host.router_op().unwrap().url, "/notifications/item/7");
    // Headless-wake launch to unknown path redirects to fallback.
    assert_eq!(p.launch_location("wallet://bogus/path", 30.), None);
    assert_eq!(p.host.router_op().unwrap().url, "/notifications/unknown");
    // Agent `type <root> <url>` uses the same external choke point.
    let k = p.host.kernel();
    let root = k.node_by_key(k.find_by_test_id("root")[0]).unwrap().id;
    p.type_text(root, "/transfer").unwrap();
    assert_eq!(p.host.router_op().unwrap().url, "/notifications/unknown");
    // In-app `link href="/transfer"` click (`follow`) is internal and still reaches `/transfer`.
    let top_id = p.host.router_op().unwrap().top;
    let link_tid = format!("to-transfer-{top_id}");
    let k = p.host.kernel();
    let link_id = k.node_by_key(k.find_by_test_id(&link_tid)[0]).unwrap().id;
    p.tap(link_id).unwrap();
    assert_eq!(p.host.router_op().unwrap().url, "/transfer");

    // Without fallback: warm `open_location` refuses without changing the route.
    let no_fb = r#"routes nav
  home "/"
  secret "/secret" external=none
component App
  action follow(url: string)
    nav = go(nav, url)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" navigate=follow width="100%" height="100%"
      for e in stack(nav) key=e.id
        column navigationKey=`${e.id}` position="absolute" inset=0
          text top(nav).url
"#;
    let (mut p2, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(no_fb),
        (),
        (400., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let refused = p2.open_location("/secret", 10.).expect("refused");
    assert!(refused.contains("route `secret`"), "{refused}");
    assert_eq!(p2.host.router_op().unwrap().url, "/");
}

#[test]
fn wrapped_inline_tap_and_contextmenu_aim_at_a_live_line_fragment() {
    struct NoopSurface;
    impl super::top::SurfacePainter for NoopSurface {
        fn record(
            &mut self,
            _: (f32, f32),
            _: f32,
            _: &mut dyn FnMut(&mut dyn crate::paint::Backend),
        ) -> Vec<u32> {
            Vec::new()
        }
    }

    // #2712: pressable inline text run that wraps from the end of line 1 to the start of line 2,
    // leaving its union bounding-box center outside its glyphs.
    let wrap_tap = r#"component Wraplink
  state opened = false
  action open
    opened = true
  view
    column testId="root" padding=24 gap=16 width=320
      p font-size=14 line-height="18px" margin=0
        text "Add your details in one step by "
        text "entering the long link text here" text-decoration="underline" press=open testId="inlineLink"
        text "."
      text (opened ? "opened" : "closed") testId="result"
"#;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(wrap_tap),
        (),
        (320., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.frame();
    let link = p
        .host
        .kernel()
        .node_by_key(p.host.kernel().find_by_test_id("inlineLink")[0])
        .unwrap()
        .id;
    let frags = p.inline_fragment_boxes(link);
    assert!(
        frags.len() >= 2,
        "expected wrapped link across >=2 lines, got {}",
        frags.len()
    );
    p.tap(link).expect("wrapped inline link tap must succeed");
    let result = p
        .host
        .kernel()
        .node_by_key(p.host.kernel().find_by_test_id("result")[0])
        .unwrap()
        .id;
    assert_eq!(
        p.host
            .kernel()
            .node(result)
            .unwrap()
            .props
            .str(PropId::Text),
        Some("opened")
    );

    // #2692: wrapped inline contextmenu run (both with nested pressable words and standalone
    // contextmenu-only inline text without press handlers) under Android surface-window mode.
    let wrap_ctx = r#"component App
  state held = ""
  state picked = ""
  action hold(id: string)
    held = id
  action pick(word: string)
    picked = word
  view
    column padding=24 gap=12 width=260 testId="root"
      text font-size=19 line-height=1.75
        text contextmenu=hold("s1") testId="sentence"
          for w, i in ["Maya", "used", "to", "give", "up", "on", "books", "after", "a", "few", "pages"] key=i
            text w press=pick(w) testId=`w${i}`
            text " "
        text " Then a friend told her to read for only ten minutes a day."
      text font-size=16 line-height=1.6
        text "Prefix text before a "
        text "standalone wrapped contextmenu inline run" contextmenu=hold("s2") testId="solo"
        text " suffix."
      text held testId="held"
"#;
    let (mut p2, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(wrap_ctx),
        (),
        (300., 500.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p2.serve_windows(Box::new(NoopSurface));
    p2.frame();

    let sentence = p2
        .host
        .kernel()
        .node_by_key(p2.host.kernel().find_by_test_id("sentence")[0])
        .unwrap()
        .id;
    assert!(p2.inline_fragment_boxes(sentence).len() >= 2);
    p2.contextmenu(sentence, None)
        .expect("wrapped sentence contextmenu must succeed");
    let held = p2
        .host
        .kernel()
        .node_by_key(p2.host.kernel().find_by_test_id("held")[0])
        .unwrap()
        .id;
    assert_eq!(
        p2.host.kernel().node(held).unwrap().props.str(PropId::Text),
        Some("s1")
    );

    let solo = p2
        .host
        .kernel()
        .node_by_key(p2.host.kernel().find_by_test_id("solo")[0])
        .unwrap()
        .id;
    assert!(p2.inline_fragment_boxes(solo).len() >= 2);
    p2.contextmenu(solo, None)
        .expect("standalone wrapped contextmenu inline run must succeed");
    assert_eq!(
        p2.host.kernel().node(held).unwrap().props.str(PropId::Text),
        Some("s2")
    );

    // A genuinely covered wrapped inline run is still refused.
    let covered = r##"component Covered
  state opened = false
  action open
    opened = true
  view
    box position="relative" width=260 height=200
      p font-size=14 line-height="18px" margin=0
        text "Add your details in one step by "
        text "entering the long link text here" press=open testId="inlineLink"
        text "."
      box position="absolute" inset=0 background-color="#000"
"##;
    let (mut p3, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(covered),
        (),
        (260., 200.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p3.frame();
    let blocked = p3
        .host
        .kernel()
        .node_by_key(p3.host.kernel().find_by_test_id("inlineLink")[0])
        .unwrap()
        .id;
    let err = p3.tap(blocked).unwrap_err();
    assert!(err.contains("covered or not hit"), "{err}");
}

#[test]
fn distant_slopped_paragraphs_skip_run_walks_and_run_link_crosses_space() {
    // Cached outer slop bounds reject distant slopped paragraphs without building hit runs.
    let mut src = String::from(
        r#"component App
  state picked = ""
  action pick(w: string)
    picked = w
  view
    column width=360
      button testId="header" height=40 press=pick("header")
        text "Header"
      text testId="links" font-size=20 line-height=2
        text "Docs" testId="doc" href="https://example.com/slop" -exact-hit-slop="8px"
        text " "
        text "next" testId="next"
"#,
    );
    for p in 0..120 {
        src.push_str(&format!(
            "      text testId=\"p{p}\" font-size=16 line-height=1.5\n"
        ));
        for w in 0..10 {
            if w > 0 {
                src.push_str("        text \" \"\n");
            }
            src.push_str(&format!(
                "        text \"word{w}\" press=pick(\"p{p}w{w}\") -exact-hit-slop=\"8px\"\n"
            ));
        }
    }
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(&src),
        (),
        (360., 4000.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.frame();
    let find = |p: &Presenter<()>, name: &str| {
        let k = p.host.kernel();
        k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
    };
    let header = find(&p, "header");
    let hr = p.rect_of(header).unwrap();
    for _ in 0..25 {
        assert_eq!(p.hit(hr.0 + 20.0, hr.1 + 20.0), Some(header));
    }
    for i in 0..120 {
        let pid = find(&p, &format!("p{i}"));
        let inline = p.brush.inline_text.get(&pid).expect("inline");
        assert!(inline.has_slop());
        assert!(
            !inline.hit_runs_built(),
            "distant paragraph p{i} must be rejected by cached slop bounds without building hit runs"
        );
    }

    // run_link on " " beside an href run with horizontal slop resolves to the href.
    let (links, doc, next) = (find(&p, "links"), find(&p, "doc"), find(&p, "next"));
    let dr = p.rect_of(doc).unwrap();
    let nr = p.rect_of(next).unwrap();
    let space_x = dr.0 + dr.2 + (nr.0 - (dr.0 + dr.2)) * 0.5;
    let mid_y = dr.1 + dr.3 * 0.5;
    assert_eq!(
        p.run_link(links, space_x, mid_y).as_deref(),
        Some("https://example.com/slop")
    );
}

#[test]
fn a_mouse_release_over_runs_without_slop_builds_no_run_rectangles() {
    let mut src = String::from(
        "component App\n  state taps = 0\n  action tap\n    taps = taps + 1\n  view\n    column width=360\n      text testId=\"para\" font-size=16 line-height=1.5\n",
    );
    for w in 0..256 {
        src.push_str(&format!("        text \"w{w} \" press=tap\n"));
    }
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(&src),
        (),
        (360., 2000.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.frame();
    let kernel = p.host.kernel();
    let para = kernel
        .node_by_key(kernel.find_by_test_id("para")[0])
        .unwrap()
        .id;
    let r = p.rect_of(para).unwrap();
    let hit = p.hit_after_pointerdown(r.0 + 4.0, r.1 + 12.0).unwrap();
    assert_eq!(p.host.kernel().node(hit).unwrap().parent, Some(para));
    assert!(!p.brush.inline_text[&para].hit_runs_built());
}

#[test]
fn inline_hit_rejects_reparented_and_hidden_runs_before_ack() {
    use exact_kernel::Op;
    let find = |p: &Presenter<()>, name: &str| {
        let k = p.host.kernel();
        k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
    };

    // Sub-case 1: attached display acknowledges Frame A; reparenting group -> tail or hiding
    // tail with display="none" must stop p.hit from returning tail before Frame B is acknowledged.
    let src1 = r#"component App
  state hideTail = false
  state taps = 0
  action hide
    hideTail = true
  action go
    taps = taps + 1
  view
    column padding=20 gap=16 width=300
      button testId="hideBtn" height=24 press=hide
        text "hide"
      text testId="p" width=240 font-size=20 line-height=1.2
        text "Lead "
        text testId="group"
          text "Tail" testId="tail" press=go display=(hideTail ? "none" : "block") -exact-hit-slop="8px"
      text testId="other" width=240 font-size=20 line-height=1.2
        text "Other"
"#;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(src1),
        (),
        (340., 260.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let f1 = p.display_frame().unwrap();
    assert!(p.display_complete(&f1));
    let tail = find(&p, "tail");
    let tr = p.rect_of(tail).unwrap();
    let inner = (tr.0 + tr.2 * 0.5, tr.1 + tr.3 * 0.5);
    let outer = (tr.0 + tr.2 * 0.5, tr.1 - 3.0);
    assert_eq!(p.hit(inner.0, inner.1), Some(tail));
    assert_eq!(p.hit(outer.0, outer.1), Some(tail));

    // Set display="none" on tail without acknowledging a new display frame.
    let hide_btn = find(&p, "hideBtn");
    assert!(p.host.dispatch_at(hide_btn, Event::Press, 1.).is_none());
    assert!(p.after_commit().is_none());
    assert_eq!(p.rect_of(tail), None);
    assert_ne!(
        p.hit(inner.0, inner.1),
        Some(tail),
        "display:none inline run must not hit before acknowledgement"
    );
    assert_ne!(
        p.hit(outer.0, outer.1),
        Some(tail),
        "display:none inline run outer slop must not hit before acknowledgement"
    );

    // Sub-case 1b: reparenting group -> pressable tail from p to other before ACK must also
    // stop p.hit from returning tail (both interior and outer slop).
    let (mut p1b, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(src1),
        (),
        (340., 260.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let f1b = p1b.display_frame().unwrap();
    assert!(p1b.display_complete(&f1b));
    let (para1b, group1b, tail1b, other1b) = (
        find(&p1b, "p"),
        find(&p1b, "group"),
        find(&p1b, "tail"),
        find(&p1b, "other"),
    );
    let tr1b = p1b.rect_of(tail1b).unwrap();
    let inner1b = (tr1b.0 + tr1b.2 * 0.5, tr1b.1 + tr1b.3 * 0.5);
    let outer1b = (tr1b.0 + tr1b.2 * 0.5, tr1b.1 - 3.0);
    assert_eq!(p1b.hit(inner1b.0, inner1b.1), Some(tail1b));
    assert_eq!(p1b.hit(outer1b.0, outer1b.1), Some(tail1b));
    let from1b: Vec<_> = p1b
        .host
        .kernel()
        .node(para1b)
        .unwrap()
        .children()
        .into_iter()
        .filter(|id| *id != group1b)
        .collect();
    let mut to1b = p1b.host.kernel().node(other1b).unwrap().children();
    to1b.push(group1b);
    let receipt1b = p1b
        .host
        .runner_mut()
        .kernel_mut()
        .apply(
            0,
            0,
            &[
                Op::SetChildren {
                    id: para1b,
                    children: from1b,
                },
                Op::SetChildren {
                    id: other1b,
                    children: to1b,
                },
            ],
        )
        .unwrap();
    let now1b = p1b.host.now();
    p1b.host.row_dirty.commit(&receipt1b, now1b);
    p1b.host.layout().unwrap();
    p1b.dirty = true;
    assert_eq!(p1b.rect_of(tail1b), None);
    assert_ne!(
        p1b.hit(inner1b.0, inner1b.1),
        Some(tail1b),
        "reparented pressable inline run must not hit before acknowledgement"
    );
    assert_ne!(
        p1b.hit(outer1b.0, outer1b.1),
        Some(tail1b),
        "reparented pressable inline run outer slop must not hit before acknowledgement"
    );

    // Sub-case 2: reparenting group -> tail from p to other (which has press=wrong and href="/wrong")
    // before repaint/acknowledgement must not let p's hit or run_link follow live parents into other.
    let src2 = r#"component App
  state picked = "none"
  action wrong
    picked = "wrong"
  view
    column padding=20 gap=16 width=300
      text testId="p" width=240 font-size=20 line-height=1.2
        text "Lead "
        text testId="group"
          text "Tail" testId="tail" -exact-hit-slop="8px"
      text testId="other" width=240 font-size=20 line-height=1.2 press=wrong href="/wrong"
        text "Other "
"#;
    let (mut p2, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(src2),
        (),
        (340., 260.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let f2 = p2.display_frame().unwrap();
    assert!(p2.display_complete(&f2));
    let (para, group, tail2, other) = (
        find(&p2, "p"),
        find(&p2, "group"),
        find(&p2, "tail"),
        find(&p2, "other"),
    );
    let tr2 = p2.rect_of(tail2).unwrap();
    let pt = (tr2.0 + tr2.2 * 0.5, tr2.1 + tr2.3 * 0.5);
    let outer2 = (tr2.0 + tr2.2 * 0.5, tr2.1 - 3.0);

    // Reparent group from p to other without acknowledging a new frame.
    let from: Vec<_> = p2
        .host
        .kernel()
        .node(para)
        .unwrap()
        .children()
        .into_iter()
        .filter(|id| *id != group)
        .collect();
    let mut to = p2.host.kernel().node(other).unwrap().children();
    to.push(group);
    let receipt = p2
        .host
        .runner_mut()
        .kernel_mut()
        .apply(
            0,
            0,
            &[
                Op::SetChildren {
                    id: para,
                    children: from,
                },
                Op::SetChildren {
                    id: other,
                    children: to,
                },
            ],
        )
        .unwrap();
    let now = p2.host.now();
    p2.host.row_dirty.commit(&receipt, now);
    p2.host.layout().unwrap();
    p2.dirty = true;

    assert_eq!(
        p2.run_link(para, pt.0, pt.1),
        None,
        "reparented inline run must not walk live parent chain into other's href"
    );
    assert_ne!(
        p2.hit_after_pointerdown(pt.0, pt.1),
        Some(other),
        "reparented inline run must not walk live parent chain into other on mouse release"
    );
    assert_ne!(p2.hit_after_pointerdown(outer2.0, outer2.1), Some(other));
}

#[test]
fn inline_hit_slop_uses_current_safe_area_and_non_link_slop_does_not_shadow_link() {
    let src = r#"component App
  state taps = 0
  action go
    taps = taps + 1
  view
    column padding=40 gap=24 width=320
      text testId="p" width=240 font-size=20 line-height=1.2
        text "Slab" testId="slab" press=go -exact-hit-slop-left="env(safe-area-inset-left)"
      text testId="links" width=240 font-size=20 line-height=2
        text "first" testId="plainFirst" -exact-hit-slop="8px"
        text " "
        text "Docs" testId="docLink" href="https://example.com/docs" -exact-hit-slop="12px"
"#;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(src),
        (),
        (360., 300.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.frame();
    let find = |p: &Presenter<()>, name: &str| {
        let k = p.host.kernel();
        k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
    };
    let slab = find(&p, "slab");
    let sr = p.rect_of(slab).unwrap();
    for left in [0., 10., 0.] {
        assert!(p.set_safe_area([0., 0., 0., left]).is_none());
        assert_eq!(p.hit(sr.0 + 5., sr.1 + 5.), Some(slab));
        assert_eq!(
            p.hit(sr.0 - 5., sr.1 + 5.) == Some(slab),
            left > 0.,
            "safe-area-inset-left={left}"
        );
    }

    // Plain slopped run must not shadow a neighboring slopped href run in run_link.
    let (links, plain_first, doc_link) = (
        find(&p, "links"),
        find(&p, "plainFirst"),
        find(&p, "docLink"),
    );
    let pf_r = p.rect_of(plain_first).unwrap();
    let dl_r = p.rect_of(doc_link).unwrap();
    let probe_x = pf_r.0 + pf_r.2 + 1.0;
    let probe_y = dl_r.1 + dl_r.3 + 4.0;
    assert!(probe_x - (pf_r.0 + pf_r.2) < dl_r.0 - probe_x && dl_r.0 - probe_x < 12.0);
    assert_eq!(
        p.run_link(links, probe_x, probe_y).as_deref(),
        Some("https://example.com/docs"),
        "non-link slopped run must not discard neighboring href slop match"
    );
}

#[test]
fn run_link_respects_published_mode_and_ancestor_clip_before_ack() {
    let src = r#"component App
  state armed = false
  state paraTaps = 0
  action arm
    armed = true
  action onPara
    paraTaps = paraTaps + 1
  view
    column padding=20 gap=16 width=320
      button testId="arm" height=24 press=arm
        text "arm"
      text testId="slopPara" width=240 font-size=20 line-height=2 press=onPara
        text "Docs" testId="docs" href="https://example.com/a" -exact-hit-slop=(armed ? "12px" : "0px")
      text testId="pePara" width=240 font-size=20 line-height=2 press=onPara
        text "Ptr" testId="ptr" href="https://example.com/b" pointer-events=(armed ? "auto" : "none")
      box testId="clipBox" width=240 height=22 overflow="hidden"
        text testId="clipPara" width=240 font-size=20 line-height=2
          text "Clipped" testId="clipped" href="https://example.com/c" -exact-hit-slop="20px"
      text testId="emptyPara" width=240 font-size=20 line-height=1.2
        text "Word " testId="word" press=onPara
        text ""
"#;
    let (mut p, error) = Presenter::boot_with_fixture_fonts(
        &crate::test_plan(src),
        (),
        (340., 360.),
        1.,
        std::path::PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let log = opened.clone();
    p.set_url_opener(move |u| {
        log.borrow_mut().push(u.to_owned());
        Ok(())
    });
    let frame_a = p.display_frame().unwrap();
    assert!(p.display_complete(&frame_a));

    let find = |p: &Presenter<()>, name: &str| {
        let k = p.host.kernel();
        k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
    };
    let (slop_para, docs) = (find(&p, "slopPara"), find(&p, "docs"));
    let (pe_para, ptr) = (find(&p, "pePara"), find(&p, "ptr"));
    let (clip_box, clip_para) = (find(&p, "clipBox"), find(&p, "clipPara"));
    let (empty_para, word) = (find(&p, "emptyPara"), find(&p, "word"));

    // Unslopped paragraph with an empty run must not lazily build hit_runs on exact hit.
    let wr = p.rect_of(word).unwrap();
    assert_eq!(p.hit(wr.0 + wr.2 * 0.5, wr.1 + wr.3 * 0.5), Some(word));
    assert!(
        !p.brush.inline_text[&empty_para].hit_runs_built(),
        "unslopped paragraph with empty run must not build hit_runs on exact hit"
    );

    // Ancestor overflow="hidden" clip must block run_link past the clip boundary.
    let cb = p.rect_of(clip_box).unwrap();
    assert_eq!(
        p.run_link(clip_para, cb.0 + 16.0, cb.1 + cb.3 + 6.0),
        None,
        "run_link must obey ancestor overflow clip"
    );

    let dr = p.rect_of(docs).unwrap();
    let pr = p.rect_of(ptr).unwrap();
    let docs_slop = (dr.0 + dr.2 * 0.5, dr.1 + dr.3 + 5.0);
    let ptr_center = (pr.0 + pr.2 * 0.5, pr.1 + pr.3 * 0.5);

    // Flip armed=true without acknowledging Frame B.
    let arm = find(&p, "arm");
    assert!(p.host.dispatch_at(arm, Event::Press, 1.).is_none());
    assert!(p.after_commit().is_none());

    // Published mode must ignore Commit B's unacknowledged slop and pointer-events.
    assert_eq!(p.hit(docs_slop.0, docs_slop.1), Some(slop_para));
    assert_eq!(p.run_link(slop_para, docs_slop.0, docs_slop.1), None);
    assert_eq!(p.hit(ptr_center.0, ptr_center.1), Some(pe_para));
    assert_eq!(p.run_link(pe_para, ptr_center.0, ptr_center.1), None);

    p.press_at(docs_slop.0, docs_slop.1, 2.);
    p.press_at(ptr_center.0, ptr_center.1, 3.);
    assert!(
        opened.borrow().is_empty(),
        "press_at before ack must not follow Commit B inline links: {:?}",
        opened.borrow()
    );
    assert_eq!(
        p.host.runner().slot("paraTaps"),
        Some(&exact_plan::Value::Number(2.0)),
        "paragraph press must not be suppressed by unacknowledged inline links"
    );

    // After acknowledging Frame B, both inline links are active.
    let frame_b = p.display_frame().unwrap();
    assert!(p.display_complete(&frame_b));
    assert_eq!(
        p.run_link(slop_para, docs_slop.0, docs_slop.1).as_deref(),
        Some("https://example.com/a")
    );
    assert_eq!(
        p.run_link(pe_para, ptr_center.0, ptr_center.1).as_deref(),
        Some("https://example.com/b")
    );
    p.press_at(docs_slop.0, docs_slop.1, 4.);
    p.press_at(ptr_center.0, ptr_center.1, 5.);
    assert_eq!(
        &*opened.borrow(),
        &["https://example.com/a", "https://example.com/b"]
    );
}
