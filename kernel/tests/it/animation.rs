//! What the grnl port added to the `animation` row's bytes (LLP 1055 D5):
//! a `light-dark()` keyframe's dark value and `box-shadow`'s two halves
//! round-trip bit for bit (LLP 1062 D9), and an `-exact-exit-animation` that never
//! ends is refused on both ingress paths (LLP 1063 D2).

use exact_kernel::wire::codec::{Reader, Writer};
use exact_kernel::{
    wire, ApplyError, Kernel, KernelError, NodeType, Op, StyleId, StyleProps, StyleValue,
};
use exact_motion::{AnimationError, Animations, Keyframes};

const LIT: &str = "from{color:light-dark(#4f6657, #b7c9ac);box-shadow:0 6px 32px light-dark(#171b171a, #0000004d)}to{color:#171b17;box-shadow:none}";

fn rows(shorthand: &str) -> Animations {
    exact_kernel::style::link_all();
    let rule = Keyframes::parse(LIT).unwrap();
    let mut a = Animations::parse(shorthand).unwrap();
    assert!(a.resolve(|_| Some(&rule)).is_empty());
    a
}

fn through_the_wire(row: &Animations) -> Animations {
    let mut w = Writer::new();
    w.animations(row);
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    let read = r.animations().unwrap();
    assert_eq!(r.remaining(), 0);
    read
}

fn patch(id: StyleId, animations: &Animations) -> Box<StyleProps> {
    let mut s = StyleProps::default();
    match id {
        StyleId::ExitAnimation => s.rare.exit_animation = animations.clone(),
        _ => s.animation = animations.clone().into(),
    }
    s.mask.set(id);
    Box::new(s)
}

#[test]
fn dark_values_and_shadows_round_trip_through_exwf_bit_for_bit() {
    let row = through_the_wire(&rows("lit 900ms linear 120ms both"));
    assert_eq!(through_the_wire(&row), row);
    let first = &row.0[0].keyframes.0[0];
    assert_eq!(first.dark.len(), 2, "the colour's and the shadow's");
    let ops = vec![
        Op::CreateView {
            id: 1,
            node_type: NodeType::View,
        },
        Op::SetStyle {
            id: 1,
            patch: patch(StyleId::Animation, &row),
        },
        Op::AttachRoot { id: 1 },
    ];
    let mut k = Kernel::with_monospace();
    k.apply_frame(&wire::encode(0, 1, &ops)).unwrap();
    assert_eq!(*k.node(1).unwrap().style.animation, row);
}

#[test]
fn an_exit_that_never_ends_is_refused_on_both_paths() {
    for text in ["lit 1s infinite", "lit 1s paused"] {
        let row = rows(text);
        let mut k = Kernel::with_monospace();
        let result = k.apply(
            0,
            1,
            &[
                Op::CreateView {
                    id: 1,
                    node_type: NodeType::View,
                },
                Op::SetStyle {
                    id: 1,
                    patch: patch(StyleId::ExitAnimation, &row),
                },
            ],
        );
        assert!(
            matches!(
                result,
                Err(KernelError::Apply(ApplyError::InvalidAnimation {
                    op_index: 1,
                    error: AnimationError::Endless
                }))
            ),
            "{text}: {result:?}"
        );
        let mut s = StyleProps::default();
        assert!(s
            .set_dynamic(StyleId::ExitAnimation, &StyleValue::Text(text.into()))
            .is_err());
        // The same row is an ordinary `animation`.
        assert!(s
            .set_dynamic(StyleId::Animation, &StyleValue::Text(text.into()))
            .is_ok());
    }
}

/// `-exact-animation-trigger: view`, the default (LLP 1055 D13): below a row a
/// list says it mounted out of its port, the row reaches motion paused; the
/// commit that names the row revealed resumes it. A node with `none`, and a
/// row with nothing waiting below it, are untouched.
#[test]
fn an_animation_waits_for_its_row_unless_its_trigger_is_none() {
    let row = rows("lit 900ms linear");
    let waiting = patch(StyleId::Animation, &row);
    let mut at_once = patch(StyleId::Animation, &row);
    at_once.rare.animation_trigger = exact_kernel::AnimationTrigger::None;
    at_once.mask.set(StyleId::AnimationTrigger);
    let view = |id| Op::CreateView {
        id,
        node_type: NodeType::View,
    };
    let ops = vec![
        view(1),
        view(2),
        view(3),
        view(4),
        view(5),
        Op::SetStyle {
            id: 3,
            patch: waiting,
        },
        Op::SetStyle {
            id: 5,
            patch: at_once,
        },
        Op::SetChildren {
            id: 2,
            children: vec![3],
        },
        Op::SetChildren {
            id: 4,
            children: vec![5],
        },
        Op::SetChildren {
            id: 1,
            children: vec![2, 4],
        },
        Op::AttachRoot { id: 1 },
    ];
    let mut k = Kernel::with_monospace();
    k.apply(0, 1, &ops).unwrap();
    let paused = |k: &Kernel, id| {
        let node = k.node(id).unwrap();
        k.animation_row(&node).0.iter().all(|a| a.paused)
    };
    assert!(!paused(&k, 3), "no list said its row is out of the port");
    assert!(k.await_view(2));
    assert!(!k.await_view(4), "nothing below row 4 waits");
    assert!(paused(&k, 3));
    assert!(!paused(&k, 5));
    let mut sync = Default::default();
    k.motion_sync_node(k.node(3).unwrap().key, &mut sync);
    assert!(sync.animations[0].1 .0[0].paused);

    assert!(k.reveal(2));
    assert!(!k.reveal(2), "once");
    let receipt = exact_kernel::CommitReceipt {
        revealed: vec![k.node(2).unwrap().key],
        ..Default::default()
    };
    let sync = k.motion_sync(&receipt);
    assert_eq!(sync.animations.len(), 1);
    assert_eq!(sync.animations[0].1, row, "running, from its start");
}

/// A row's wait is the row's while it lives: a row destroyed, or a kernel
/// reset, forgets it, so the same id created again does not start paused.
#[test]
fn a_row_created_again_does_not_wait_for_its_former_self() {
    let row = rows("lit 900ms linear");
    let ops = |root: bool| {
        let mut ops = vec![
            Op::CreateView {
                id: 2,
                node_type: NodeType::View,
            },
            Op::CreateView {
                id: 3,
                node_type: NodeType::View,
            },
            Op::SetStyle {
                id: 3,
                patch: patch(StyleId::Animation, &row),
            },
            Op::SetChildren {
                id: 2,
                children: vec![3],
            },
        ];
        if root {
            ops.insert(
                0,
                Op::CreateView {
                    id: 1,
                    node_type: NodeType::View,
                },
            );
            ops.push(Op::AttachRoot { id: 1 });
        }
        ops.push(Op::SetChildren {
            id: 1,
            children: vec![2],
        });
        ops
    };
    let paused = |k: &Kernel| {
        let node = k.node(3).unwrap();
        k.animation_row(&node).0.iter().all(|a| a.paused)
    };
    let mut k = Kernel::with_monospace();
    k.apply(0, 1, &ops(true)).unwrap();
    assert!(k.await_view(2));
    k.reset();
    k.apply(0, 2, &ops(true)).unwrap();
    assert!(!k.is_awaiting(2), "reset forgets the wait");
    assert!(!paused(&k));

    assert!(k.await_view(2));
    k.apply(0, 3, &[Op::DestroyView { id: 2 }]).unwrap();
    k.apply(0, 4, &ops(false)).unwrap();
    assert!(!k.is_awaiting(2), "destroying the row forgets the wait");
    assert!(!paused(&k));

    assert!(k.await_view(2));
    let mut again = vec![Op::DestroyView { id: 2 }];
    again.extend(ops(false));
    k.apply(0, 5, &again).unwrap();
    assert!(!k.is_awaiting(2), "in the batch that creates it again too");
    assert!(!paused(&k));

    // A multi-phase commit that creates a row, awaits it before finish, and
    // destroys another row keeps the newly awaited live row held.
    k.apply(
        0,
        6,
        &[
            Op::DestroyView { id: 2 },
            Op::CreateView {
                id: 4,
                node_type: NodeType::View,
            },
            Op::SetChildren {
                id: 1,
                children: vec![4],
            },
        ],
    )
    .unwrap();
    let mut phase = vec![Op::DestroyView { id: 4 }];
    phase.extend(ops(false));
    k.begin_document_commit(0, 7, &phase, None).unwrap();
    assert!(k.await_view(2));
    k.finish_document_commit().unwrap();
    assert!(
        k.is_awaiting(2),
        "live row awaited during a multi-phase commit stays held"
    );
    assert!(paused(&k));

    // A row created, awaited, and destroyed across phases of one commit is
    // forgotten when the commit finishes.
    k.apply(0, 8, &[Op::DestroyView { id: 2 }]).unwrap();
    k.begin_document_commit(0, 9, &ops(false), None).unwrap();
    assert!(k.await_view(2));
    k.continue_document_commit(&[Op::DestroyView { id: 2 }])
        .unwrap();
    k.finish_document_commit().unwrap();
    assert!(!k.is_awaiting(2));
    k.apply(0, 10, &ops(false)).unwrap();
    assert!(!k.is_awaiting(2));
    assert!(!paused(&k));
}

#[test]
fn delayed_lights_keep_independent_timing_through_patches_and_clears() {
    use exact_kernel::{motion::motion_node, StyleMask};
    use exact_motion::{Engine, Property, Value};

    exact_kernel::timeline::link();
    let light = |delay| {
        let mut animations =
            Animations::parse(&format!("pulse 1s linear {delay}ms infinite both")).unwrap();
        let frames = Keyframes::parse("from{opacity:0}to{opacity:1}").unwrap();
        animations.resolve(|_| Some(&frames));
        let mut style = patch(StyleId::Animation, &animations);
        for (id, value) in [
            (StyleId::AnimationTimeline, "-exact-clock(Beat)"),
            (StyleId::BoxShadow, "0 0 8px #ff8800"),
        ] {
            style
                .set_dynamic(id, &StyleValue::Text(value.into()))
                .unwrap();
        }
        style.written = style.mask;
        style
    };
    let mut k = Kernel::with_monospace();
    let receipt = k
        .apply_frame(&wire::encode(
            0,
            1,
            &[
                Op::CreateView {
                    id: 1,
                    node_type: NodeType::View,
                },
                Op::CreateView {
                    id: 2,
                    node_type: NodeType::View,
                },
                Op::CreateView {
                    id: 3,
                    node_type: NodeType::View,
                },
                Op::SetStyle {
                    id: 2,
                    patch: light(0),
                },
                Op::SetStyle {
                    id: 3,
                    patch: light(250),
                },
                Op::SetChildren {
                    id: 1,
                    children: vec![2, 3],
                },
                Op::AttachRoot { id: 1 },
            ],
        ))
        .unwrap();
    let a = motion_node(k.node(2).unwrap().key);
    let b = motion_node(k.node(3).unwrap().key);
    let mut engine = Engine::new();
    k.motion_sync(&receipt).apply(&mut engine).unwrap();
    let sample = |engine: &Engine, id| {
        let play = &engine.animation_plays(id)[0];
        play.animation
            .sample(
                play.local(engine.now()),
                Property::Opacity,
                Value::scalar(1.0),
            )
            .unwrap()
            .x
    };
    engine.advance(0.5).unwrap();
    assert_eq!(sample(&engine, a), 0.5);
    assert_eq!(sample(&engine, b), 0.25);
    let start = engine.animation_plays(b)[0].start;
    let receipt = k
        .apply(
            0,
            2,
            &[Op::SetStyle {
                id: 3,
                patch: light(100),
            }],
        )
        .unwrap();
    k.motion_sync(&receipt).apply(&mut engine).unwrap();
    assert_eq!(
        engine.animation_plays(b)[0].start,
        start,
        "retimed in place"
    );
    assert_eq!(sample(&engine, a), 0.5);
    assert_eq!(sample(&engine, b), 0.4);
    assert_eq!(k.node(2).unwrap().style.animation.0[0].delay, 0.0);
    assert_eq!(
        k.node(3)
            .unwrap()
            .computed_style(StyleMask::ALL)
            .animation
            .0[0]
            .delay,
        0.1
    );
    let animation = StyleMask::of(StyleId::Animation);
    for (batch, written) in [(3, true), (4, false)] {
        let receipt = k
            .apply(
                0,
                batch,
                &[Op::ClearStyle {
                    id: 3,
                    mask: animation,
                    written,
                }],
            )
            .unwrap();
        k.motion_sync(&receipt).apply(&mut engine).unwrap();
        let node = k.node(3).unwrap();
        assert!(!node.style.mask.has(StyleId::Animation));
        assert_eq!(node.style.written.has(StyleId::Animation), written);
        assert!(node.style.animation.0.is_empty());
        assert!(engine.animation_plays(b).is_empty());
        assert_eq!(sample(&engine, a), 0.5);
    }
    let receipt = k
        .apply(
            0,
            5,
            &[Op::SetStyle {
                id: 3,
                patch: light(250),
            }],
        )
        .unwrap();
    k.motion_sync(&receipt).apply(&mut engine).unwrap();
    assert_eq!(sample(&engine, b), 0.25, "rejoins the live clock");
}

#[test]
fn per_axis_scale_rows_and_keyframes_round_trip() {
    use exact_kernel::{StyleCodec, Vec2};
    use exact_motion::{Property, Value};
    assert_eq!(StyleId::Scale.codec(), StyleCodec::Vec2);
    assert_eq!(StyleProps::default().scale, Vec2 { x: 1., y: 1. });
    for (text, pair) in [
        ("1 0.5", (1., 0.5)),
        ("2", (2., 2.)),
        ("100% -50%", (1., -0.5)),
        ("0 1", (0., 1.)),
        ("none", (1., 1.)),
    ] {
        let mut style = StyleProps::default();
        style
            .set_dynamic(StyleId::Scale, &StyleValue::Text(text.into()))
            .unwrap();
        assert_eq!(
            style.scale,
            Vec2 {
                x: pair.0,
                y: pair.1
            }
        );
        let ops = [Op::SetStyle {
            id: 1,
            patch: Box::new(style),
        }];
        let bytes = wire::encode(0, 1, &ops);
        assert_eq!(wire::frame::decode(&bytes).unwrap().ops, ops);
    }
    for text in ["1 2 3", "1px", "NaN", "1 inf", "1e40"] {
        assert!(
            StyleProps::default()
                .set_dynamic(StyleId::Scale, &StyleValue::Text(text.into()))
                .is_err(),
            "{text}"
        );
    }
    let mut row = Animations::parse("flip 1s linear both").unwrap();
    let frames = Keyframes::parse("from{scale:1 0.5}to{scale:-2 0}").unwrap();
    row.resolve(|_| Some(&frames));
    let decoded = through_the_wire(&row);
    assert_eq!(decoded, row);
    assert_eq!(
        decoded.0[0].keyframes.0[1].values,
        vec![(Property::Scale, Value::new(-2., 0.))]
    );
}

#[test]
fn scale_presence_follows_row_changes_removal_and_reset() {
    let mut k = Kernel::with_monospace();
    k.apply(
        0,
        1,
        &[
            Op::CreateView {
                id: 1,
                node_type: NodeType::View,
            },
            Op::CreateView {
                id: 2,
                node_type: NodeType::View,
            },
            Op::SetChildren {
                id: 1,
                children: vec![2],
            },
            Op::AttachRoot { id: 1 },
        ],
    )
    .unwrap();
    let root = k.node(1).unwrap().key;
    assert!(!k.has_scale());
    for (batch, value, scaled) in [(2, "1 0.5", true), (3, "none", false), (4, "2", true)] {
        let mut patch = StyleProps::default();
        patch
            .set_dynamic(StyleId::Scale, &StyleValue::Text(value.into()))
            .unwrap();
        k.apply(
            0,
            batch,
            &[Op::SetStyle {
                id: 2,
                patch: Box::new(patch),
            }],
        )
        .unwrap();
        assert_eq!(k.has_scale(), scaled);
        assert_eq!(k.has_scaled_descendant(root), scaled);
        assert!(!k.has_scaled_descendant(k.node(2).unwrap().key));
    }
    k.apply(0, 5, &[Op::DestroyView { id: 2 }]).unwrap();
    assert!(!k.has_scale());
    assert!(!k.has_scaled_descendant(root));
    let mut patch = StyleProps::default();
    patch
        .set_dynamic(StyleId::Scale, &StyleValue::Text("2".into()))
        .unwrap();
    k.apply(
        0,
        6,
        &[Op::SetStyle {
            id: 1,
            patch: Box::new(patch),
        }],
    )
    .unwrap();
    assert!(k.has_scale());
    assert!(!k.has_scaled_descendant(root));
    k.reset();
    assert!(!k.has_scale());
}

/// A box's and an outer `svg`'s `transform` list makes it a transformed descendant, as a scale
/// does; inner SVG elements' (`is_svg_element()`) belong to their SVG scene and do not (LLP 1055.000 D5).
#[test]
fn transformed_descendants_follow_box_transform_lists() {
    let transform = |id, value: &str| {
        let mut patch = StyleProps::default();
        patch
            .set_dynamic(StyleId::Transform, &StyleValue::Text(value.into()))
            .unwrap();
        Op::SetStyle {
            id,
            patch: Box::new(patch),
        }
    };
    let mut k = Kernel::with_monospace();
    let created = [
        NodeType::View,
        NodeType::View,
        NodeType::Svg,
        NodeType::SvgRect,
    ];
    let mut ops: Vec<Op> = (1..)
        .zip(created)
        .map(|(id, node_type)| Op::CreateView { id, node_type })
        .collect();
    ops.extend([
        Op::SetChildren {
            id: 1,
            children: vec![2, 3],
        },
        Op::SetChildren {
            id: 3,
            children: vec![4],
        },
        Op::AttachRoot { id: 1 },
        transform(4, "skewX(20)"),
    ]);
    k.apply(0, 1, &ops).unwrap();
    let root = k.node(1).unwrap().key;
    assert!(!k.has_transformed_descendant(root));
    // An outer `svg` viewport's `transform` is tracked as a transformed descendant.
    k.apply(0, 2, &[transform(3, "translate(120,0)")]).unwrap();
    assert!(k.has_transformed_descendant(root));
    k.apply(0, 3, &[transform(3, "none")]).unwrap();
    assert!(!k.has_transformed_descendant(root));
    for (batch, value, listed) in [
        (4, "skewX(20deg)", true),
        (5, "none", false),
        (6, "matrix(1, 0, 0, 1, 0, 0)", true),
    ] {
        k.apply(0, batch, &[transform(2, value)]).unwrap();
        assert_eq!(k.has_transformed_descendant(root), listed, "{value}");
        assert!(!k.has_scaled_descendant(root));
        assert!(!k.has_transformed_descendant(k.node(2).unwrap().key));
    }
    k.apply(0, 7, &[Op::DestroyView { id: 2 }]).unwrap();
    assert!(!k.has_transformed_descendant(root));
}

/// `clip-path` keyframes (expo/exact#3616) travel under tag 30 with a typed
/// payload: every kind round-trips, and a payload that is no clip is
/// refused, a count past its bound before anything it counts is read.
#[test]
fn clip_keyframes_round_trip_and_malformed_payloads_are_refused() {
    use exact_kernel::DecodeError;
    use exact_motion::{AnimationError, MAX_PATH_COMMANDS, MAX_POLYGON_POINTS};
    exact_kernel::style::link_all();
    let row = |frames: &str| {
        let rule = Keyframes::parse(frames).unwrap();
        let mut row = Animations::parse("k 1s linear").unwrap();
        assert!(row.resolve(|_| Some(&rule)).is_empty());
        row
    };
    for clip in [
        "none",
        "inset(1px 2% 3px 4% round 5px 6% / 7px)",
        "circle(closest-side at left top)",
        "circle(10px at 50% 50%)",
        "ellipse(farthest-side 20% at 3px 4%)",
        "polygon(evenodd, 0 0, 10px 0, 50% 100%)",
        "path(evenodd, 'M0 0 L10 0 A5 5 0 1 0 0 10 Q1 2 3 4 C1 2 3 4 5 6 Z')",
    ] {
        let row = row(&format!(
            "from{{opacity:0}}to{{clip-path:{clip};opacity:1}}"
        ));
        assert_eq!(through_the_wire(&row), row, "{clip}");
    }
    // The bytes of a row whose one keyframe is `to{clip-path:none}`, up to
    // its clip's kind: the payloads below follow them.
    let prefix = {
        let mut w = Writer::new();
        w.animations(&row("to{clip-path:none}"));
        let mut bytes = w.into_vec();
        assert_eq!(bytes.pop(), Some(0), "kind 0, `none`");
        assert_eq!(bytes.last(), Some(&30), "tag 30, `clip-path`");
        bytes
    };
    let read = |payload: &[u8]| Reader::new(&[&prefix[..], payload].concat()).animations();
    assert!(read(&[0]).is_ok());
    let f32s = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
    let counted =
        |kind: u8, fill: u8, n: usize| [vec![kind, fill], (n as u16).to_le_bytes().into()];
    let path = |n: usize, body: &[u8]| [counted(1, 0, n).concat(), body.to_vec()].concat();
    let polygon = |fill: u8, n: usize| counted(2, fill, n).concat();
    let circle = |radius: &[u8]| [&[4][..], &f32s(&[0., 50., 0., 50.]), radius].concat();
    let moved = [&b"M"[..], &f32s(&[0., 0.])].concat();
    let refused = [
        (vec![6], "no kind 6"),
        (path(0, &[]), "a path of no command"),
        (path(MAX_PATH_COMMANDS + 1, &[]), "commands past the bound"),
        (polygon(0, 0), "a polygon of no point"),
        (polygon(0, MAX_POLYGON_POINTS + 1), "points past the bound"),
        (polygon(2, 1), "a fill rule that is neither"),
        (circle(&[3]), "no radius tag 3"),
        (
            circle(&[[2].as_slice(), &f32s(&[f32::NAN, 0.])].concat()),
            "a radius that is no number",
        ),
        (path(1, b"X"), "no verb X"),
        (
            path(2, &[&moved[..], b"A", &f32s(&[5., 5., 0.]), &[2]].concat()),
            "an arc flag that is neither",
        ),
    ];
    for (payload, why) in refused {
        assert_eq!(read(&payload), Err(DecodeError::BadAnimation), "{why}");
    }
    // A radius is nonnegative: `[-1, 0]` and `[-2, 0]` are what Apple reads
    // as `closest-side` and `farthest-side`, which travel as their own tags.
    let length = |px: f32| [[2].as_slice(), &f32s(&[px, 0.])].concat();
    let ellipse = |rx: &[u8]| [&[5][..], &f32s(&[0., 50., 0., 50.]), rx, &[0]].concat();
    let rounded = |r: f32| [&[3][..], &f32s(&[0.; 8]), &f32s(&[r, 0.]), &f32s(&[0.; 14])].concat();
    let invalid = [
        (
            path(1, &[&b"L"[..], &f32s(&[1., 2.])].concat()),
            "a path begins with a move",
        ),
        (circle(&length(-1.)), "a circle's radius of -1px"),
        (circle(&length(-2.)), "a circle's radius of -2px"),
        (ellipse(&length(-0.5)), "an ellipse's radius below zero"),
        (rounded(-5.), "an inset's corner below zero"),
    ];
    for (payload, why) in invalid {
        assert_eq!(
            read(&payload),
            Err(DecodeError::InvalidAnimation(AnimationError::InvalidClip)),
            "{why}"
        );
    }
    assert!(read(&rounded(5.)).is_ok(), "a corner of 5px");
    assert!(read(&circle(&length(0.))).is_ok(), "a radius of 0");
}
