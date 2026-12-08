use super::*;

fn binding_source(timer: &str) -> String {
    actions::source()
        .replace(
            "  state revision = 0",
            "  state binding = \"old\"\n  state revision = 0",
        )
        .replace("replyTo(m.id)", "replyTo(binding)")
        .replace("input value=draft", "input id=\"composer\" value=draft")
        .replace("  action body\n", &format!("{timer}  action body\n"))
}

#[test]
fn review_timer_effect_is_serviced_when_only_binding_changes() {
    let _service = crate::content_region::test_service();
    for swipe in [false, true] {
        let source = binding_source("  action expire\n    binding = \"new\"\n    focus(\"composer\")\n  task expiry mount\n    after(150, expire)\n");
        let mut p = actions::boot(&source, true, actions::Rows::default());
        let reply = actions::id(
            &p,
            if swipe {
                "reply-hit-message-0"
            } else {
                "reply-message-0"
            },
        );
        let key = p.host.kernel().node(reply).unwrap().key;
        let _gate = actions::block_body(&mut p, 100.);
        let contact = p.retained_down(key).unwrap();
        let epoch = p.host.kernel().epoch();
        if swipe {
            let held = p
                .host
                .hold_begin(reply, exact_motion::Property::Translate, 100.)
                .unwrap()
                .unwrap();
            assert_eq!(
                p.retained_swipe_dispatch(contact.swipe.as_ref().unwrap(), held.token, 200.),
                Ok(false)
            );
        } else {
            assert_eq!(
                p.retained_press_target(contact.press.as_ref().unwrap(), 200.),
                None
            );
        }
        assert_eq!(p.host.runner().slot("binding"), Some(&Value::str("new")));
        assert_eq!(
            p.host.kernel().epoch(),
            epoch,
            "timer changed no rendered property"
        );
        assert_eq!(actions::selected(&p), Value::str(""));
        assert!(
            p.commands.iter().any(|command| command.name == "focus"),
            "timer command must reach the loop, swipe={swipe}"
        );
        p.run_commands(actions::Rows::default);
        assert_eq!(p.focus, Some(actions::id(&p, "composer")), "swipe={swipe}");
    }
}

#[test]
fn review_timer_revalidates_retained_swipe_policy() {
    let _service = crate::content_region::test_service();
    for (old, new) in [
        ("touch-action=\"pan-y\"", "touch-action=(expired ? \"none\" : \"pan-y\")"),
        ("transition=\"translate -exact-spring(300, 30, 1)\"", "transition=(expired ? \"translate -exact-spring(200, 20, 1)\" : \"translate -exact-spring(300, 30, 1)\")"),
    ] {
        let source = actions::source().replace("  state revision = 0", "  state expired = false\n  state revision = 0")
            .replace("  action body\n", "  action expire\n    expired = true\n  task expiry mount\n    after(150, expire)\n  action body\n")
            .replace(old, new);
        let mut p = actions::boot(&source, true, actions::Rows::default());
        let reply = actions::id(&p, "reply-hit-message-0");
        let key = p.host.kernel().node(reply).unwrap().key;
        let _gate = actions::block_body(&mut p, 100.);
        let contact = p.retained_down(key).unwrap();
        let held = p.host.hold_begin(reply, exact_motion::Property::Translate, 100.).unwrap().unwrap();
        assert_eq!(p.retained_swipe_dispatch(contact.swipe.as_ref().unwrap(), held.token, 200.), Ok(false), "{old}");
        assert_eq!(actions::selected(&p), Value::str(""));
    }
}

#[test]
fn review_timer_error_does_not_accept_an_invalidated_press_or_swipe() {
    let _service = crate::content_region::test_service();
    for swipe in [false, true] {
        let source = binding_source("  state fault = false\n  resource failure = clockFault(fault) as shape number\n  action expire\n    binding = \"new\"\n  action fail\n    fault = true\n  task expiry mount\n    after(150, expire)\n  task failure mount\n    after(175, fail)\n");
        let mut p = actions::boot(&source, true, actions::Rows::default());
        let reply = actions::id(
            &p,
            if swipe {
                "reply-hit-message-0"
            } else {
                "reply-message-0"
            },
        );
        let at = actions::point(&mut p, reply);
        let _gate = actions::block_body(&mut p, 100.);
        let composer = actions::id(&p, "composer");
        p.focus = Some(composer);
        if swipe {
            assert!(p.pointer_down(at.0, at.1, 110.).unwrap());
            assert!(p.pointer_move(at.0 + 10., at.1, 120.).unwrap());
            assert!(p.pointer_move(at.0 + 80., at.1, 130.).unwrap());
            assert_eq!(p.pointer_up(at.0 + 90., at.1, 200.), Ok(false));
            assert!(p.contact.is_none());
        } else {
            assert_eq!(p.press_at(at.0, at.1, 200.), None);
        }
        assert_eq!(p.focus, Some(composer));
        assert_eq!(actions::selected(&p), Value::str(""));
        let runner = p.host.runner();
        assert_eq!(runner.resource("failure"), Some(&Value::Number(0.)));
        assert!(
            runner.failed_resources().iter().any(|(name, why)| {
                *name == "failure" && why.contains("answered outside its shape")
            }),
            "the app can still read the resource failure after input"
        );
    }
}

#[test]
fn review_hidden_pending_content_paints() {
    let _service = crate::content_region::test_service();
    let source = actions::source();
    let mut ordinary = actions::boot(&source, false, actions::Rows::default());
    let mut p = actions::boot(&source, true, actions::Rows::default());
    let body = actions::id(&p, "body-message-0");
    let key = p.host.kernel().node(body).unwrap().key;
    let first = actions::ack(&mut p);
    let gate = actions::block_body(&mut p, 100.);
    let retained = actions::ack(&mut p);
    assert_eq!(retained.pixels.data(), first.pixels.data());
    assert!(
        !p.host
            .content_region()
            .unwrap()
            .text_snapshot(key)
            .unwrap()
            .current
    );

    actions::action(&mut p, "hide", 150.);
    let hidden = actions::ack(&mut p);
    assert_ne!(hidden.pixels.data(), retained.pixels.data());
    actions::action(&mut ordinary, "body-change", 100.);
    actions::action(&mut ordinary, "hide", 150.);
    assert_eq!(
        hidden.pixels.data(),
        actions::ack(&mut ordinary).pixels.data()
    );
    assert!(p.box_of(body).is_none());
    let region = p.host.content_region().unwrap();
    assert!(region.receipt().unwrap().current);
    assert!(region.publication_painted());
    assert!(region.text_snapshot(key).is_none());
    assert_eq!(region.work_counts(), (1, 0, 0));

    drop(gate);
    let end = Instant::now() + Duration::from_secs(90);
    while p.host.content_region().unwrap().work_counts().0 != 0 {
        assert!(Instant::now() < end, "obsolete body work never completed");
        std::thread::yield_now();
    }
    assert!(!p.host.poll_content_region().unwrap());
    let region = p.host.content_region().unwrap();
    assert_eq!(region.work_counts(), (0, 0, 0));
    assert!(region.refusal().is_none());
    assert!(region.publication_painted());
    assert!(region.text_snapshot(key).is_none());
    assert_eq!(actions::ack(&mut p).pixels.data(), hidden.pixels.data());
}

#[test]
fn retained_release_revalidates_the_original_hit_path() {
    let _service = crate::content_region::test_service();
    let mut delivered = Vec::new();
    for wrapper in [false, true] {
        for swipe in [false, true] {
            let source = actions::source()
                .replace("  state revision = 0", "  state expired = false\n  state revision = 0")
                .replace("  action body\n", "  action expire\n    expired = true\n  task expiry mount\n    after(150, expire)\n  action body\n")
                .replace("swipe=replyTo(m.id)", "press=replyTo(m.id) swipe=replyTo(m.id)")
                .replace("                MessageBubble(message=m)", &format!(
                    "                box inert={}\n                  box testId=`leaf-${{m.id}}` inert={} width=320 height=32\n                  MessageBubble(message=m)",
                    if wrapper { "expired" } else { "false" },
                    if wrapper { "false" } else { "expired" },
                ));
            let mut p = actions::boot(&source, true, actions::Rows::default());
            let leaf = actions::id(&p, "leaf-message-0");
            let at = actions::point(&mut p, leaf);
            let _gate = actions::block_body(&mut p, 100.);
            assert!(p.pointer_down(at.0, at.1, 110.).unwrap());
            if swipe {
                assert!(p.pointer_move(at.0 + 10., at.1, 120.).unwrap());
                assert!(p.pointer_move(at.0 + 80., at.1, 130.).unwrap());
                assert!(p.contact.as_ref().unwrap().hold.is_some());
            }
            let accepted = p.pointer_up(at.0 + if swipe { 90. } else { 0. }, at.1, 200.);
            assert_eq!(p.host.runner().slot("expired"), Some(&Value::Bool(true)));
            if accepted != Ok(false) || actions::selected(&p) != Value::str("") {
                delivered.push((wrapper, swipe, accepted));
            }
            assert!(p.contact.is_none());
        }
    }
    assert!(
        delivered.is_empty(),
        "invalidated paths delivered: {delivered:?}"
    );
}

#[test]
fn retained_press_dispatches_contact_mouse_event_and_refuses_uncaptured_mouse_param() {
    let _service = crate::content_region::test_service();
    // 1) In a regular (non-content-region) virtualized list, a `press=` action taking `MouseEvent`
    // receives full contact detail, device and point.
    let with_event = actions::source()
        .replace(
            "  action replyTo(id: string)\n    replying = id",
            "  action replyTo(id: string)\n    replying = id\n  action replyPress(id: string, e: MouseEvent)\n    replying = `${replying}${id}:${e.detail}:${e.pointerType}@${round(e.clientX)},${round(e.clientY)};`",
        )
        .replace("button press=replyTo(m.id)", "button press=replyPress(m.id)");
    let mut ordinary = actions::boot(&with_event, false, actions::Rows::default());
    let reply = actions::id(&ordinary, "reply-message-0");
    let at = actions::point(&mut ordinary, reply);
    let (x, y) = (at.0.round(), at.1.round());
    ordinary.set_pointer_kind(PointerKind::Mouse);
    ordinary.pointer_down_with_clicks(x, y, 10., 2).unwrap();
    ordinary.pointer_up(x, y, 20.).unwrap();
    ordinary.set_pointer_kind(PointerKind::Touch);
    ordinary.pointer_down(x, y, 30.).unwrap();
    ordinary.pointer_up(x, y, 40.).unwrap();
    ordinary.set_pointer_kind(PointerKind::Pen);
    ordinary.pointer_down(x, y, 50.).unwrap();
    ordinary.pointer_up(x, y, 60.).unwrap();
    let expected =
        format!("message-0:2:mouse@{x},{y};message-0:1:touch@{x},{y};message-0:1:pen@{x},{y};",);
    assert_eq!(actions::selected(&ordinary), Value::str(&expected));

    // 2) Inside a content_region, `ActionBinding` admits only closed scalar actions, so a
    // `press=` action declaring `MouseEvent` is refused rather than downgraded to bare `Event::Press`.
    let mut refused = actions::boot(&with_event, true, actions::Rows::default());
    let reply = actions::id(&refused, "reply-message-0");
    let key = refused.host.kernel().node(reply).unwrap().key;
    assert!(refused.brush.region_blocks_action(reply));
    assert!(refused.retained_down(key).is_none());
    let at = actions::point(&mut refused, reply);
    refused.set_pointer_kind(PointerKind::Mouse);
    refused
        .pointer_down_with_clicks(at.0, at.1, 10., 2)
        .unwrap();
    refused.pointer_up(at.0, at.1, 20.).unwrap();
    assert_eq!(actions::selected(&refused), Value::str(""));
    drop(refused);

    // 3) A qualified scalar retained press action runs through `retained_press` (mouse) and
    // `retained_press_target` (touch/pen) with `Event::PressWith(MouseEvent)` while blocked.
    let mut p = actions::boot(&actions::source(), true, actions::Rows::default());
    let reply = actions::id(&p, "reply-message-0");
    let at = actions::point(&mut p, reply);
    let (x, y) = (at.0.round(), at.1.round());
    let _gate = actions::block_body(&mut p, 100.);
    assert!(p.brush.region_blocks_action(reply));
    for (kind, clicks, t) in [
        (PointerKind::Mouse, 2, 110.),
        (PointerKind::Touch, 1, 130.),
        (PointerKind::Pen, 1, 150.),
    ] {
        actions::action(&mut p, "outside", t - 5.);
        assert_eq!(actions::selected(&p), Value::str("outside"));
        p.set_pointer_kind(kind);
        p.pointer_down_with_clicks(x, y, t, clicks).unwrap();
        p.pointer_up(x, y, t + 5.).unwrap();
        assert_eq!(actions::selected(&p), Value::str("message-0"), "{kind:?}");
    }
    let key = p.host.kernel().node(reply).unwrap().key;
    let binding = p
        .host
        .runner()
        .capture_action_binding(key, EventKind::Press)
        .unwrap();
    assert_eq!(
        p.host.dispatch_retained(key, &binding, Event::Cancel, None),
        Ok(false)
    );
    let mouse = exact_runner::MouseEvent {
        client_x: f64::from(x),
        client_y: f64::from(y),
        held: Default::default(),
        detail: 2,
        pointer_type: "mouse",
    };
    assert_eq!(
        p.host
            .dispatch_retained(key, &binding, Event::PressWith(mouse), None),
        Ok(true)
    );
}
