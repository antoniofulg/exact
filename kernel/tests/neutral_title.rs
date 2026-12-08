//! Neutral route titles use the web's large-title line (LLP 1115.000 D17).
//! Metric columns are process-wide, so the cases share one test.
use exact_kernel::style::metrics::{self, Column};
use exact_kernel::{
    Kernel, MonospaceMeasurer, NodeType, Offer, Op, PropId, PropValue, StyleId, StyleMask,
    StyleProps, StyleValue,
};

fn prop(id: u32, prop: PropId, value: impl Into<PropValue>) -> Op {
    Op::SetProp {
        id,
        prop,
        value: value.into(),
    }
}

fn style(id: u32, rows: &[(StyleId, &str)]) -> Op {
    let mut patch = StyleProps::default();
    for &(row, value) in rows {
        let value = value
            .parse::<f64>()
            .map_or_else(|_| StyleValue::Text(value.into()), StyleValue::Number);
        patch.set_dynamic(row, &value).unwrap();
    }
    patch.written = patch.mask;
    Op::SetStyle {
        id,
        patch: Box::new(patch),
    }
}

fn route(text: &str, button: bool) -> Kernel {
    let mut k = Kernel::with_monospace();
    let mut ops = vec![
        prop(1, PropId::NavigationKey, "route"),
        prop(2, PropId::SemanticTag, "header"),
        prop(3, PropId::AccessibilityRole, "heading"),
        prop(3, PropId::AccessibilityHeadingLevel, PropValue::Int(1)),
        prop(3, PropId::Text, text),
        style(3, &[(StyleId::FontSize, "1.6875rem")]),
        Op::SetChildren {
            id: 1,
            children: vec![2],
        },
        Op::SetChildren {
            id: 2,
            children: if button { vec![3, 4] } else { vec![3] },
        },
        Op::AttachRoot { id: 1 },
    ];
    if button {
        ops.extend([
            style(
                2,
                &[(StyleId::Display, "flex"), (StyleId::AlignItems, "center")],
            ),
            style(4, &[(StyleId::Width, "44px"), (StyleId::Height, "24px")]),
        ]);
    }
    for id in (1..=5).rev() {
        ops.insert(
            0,
            Op::CreateView {
                id,
                node_type: if id == 3 {
                    NodeType::Text
                } else {
                    NodeType::View
                },
            },
        );
    }
    k.apply(0, 1, &ops).unwrap();
    k
}

fn frame(k: &mut Kernel, id: u32) -> exact_kernel::Frame {
    k.compute_layout(1, Offer::definite(390., 800.)).unwrap();
    k.node(id).unwrap().frame
}

fn near(got: f32, want: f32) {
    assert!((got - want).abs() < 0.001, "{got} != {want}");
}

fn change(k: &mut Kernel, ops: &[Op]) {
    k.apply(0, k.epoch() + 1, ops).unwrap();
}

#[test]
fn a_route_title_keeps_the_large_title_line() {
    metrics::set_column(Column::Neutral);
    button_font_variants();
    dense_neutral_heading_index_and_churn();
    for text in ["Inbox", "", " "] {
        for button in [false, true] {
            let mut k = route(text, button);
            for root in [13., 16., 20., 32., 16.] {
                k.set_root_font_size(root).unwrap();
                change(&mut k, &[]);
                let line = root * 1.6875 * 1.2;
                let large = root * 2.0625 * 1.2;
                near(frame(&mut k, 2).height, large + 13.);
                let title = frame(&mut k, 3);
                near(title.height, line);
                near(title.y, 6. + (large - line) / 2.);
                if button {
                    let item = frame(&mut k, 4);
                    near(title.y + title.height / 2., item.y + item.height / 2.);
                }
                let mut fresh = k.rehydrate(Box::new(MonospaceMeasurer::default()));
                assert_eq!(frame(&mut fresh, 3), title);
            }
        }
    }

    let mut k = route("Inbox", false);
    near(frame(&mut k, 2).height, 52.6);
    // Normal leading is measured, not guessed from the font size.
    let mut tall = k.rehydrate(Box::new(MonospaceMeasurer {
        line_height_em: 1.4,
        ..Default::default()
    }));
    near(frame(&mut tall, 3).height, 37.8);
    near(frame(&mut tall, 3).y, 6.9);
    near(frame(&mut tall, 2).height, 52.6);

    for (rows, height, y) in [
        (vec![(StyleId::FontSize, "17px")], 20.4, 15.6),
        (vec![(StyleId::LineHeight, "1")], 17., 17.3),
        (vec![(StyleId::LineHeight, "50px")], 50., 6.),
        (
            vec![
                (StyleId::FontSize, "27px"),
                (StyleId::LineHeight, "1.2"),
                (StyleId::Height, "44px"),
            ],
            44.,
            9.6,
        ),
        (vec![(StyleId::Height, "20px")], 32.4, 9.6),
        (
            vec![
                (StyleId::Height, "44px"),
                (StyleId::MarginTop, "0"),
                (StyleId::MarginBottom, "0"),
            ],
            44.,
            6.,
        ),
        (
            vec![(StyleId::Height, "20px"), (StyleId::MinHeight, "0")],
            20.,
            6.,
        ),
    ] {
        change(&mut k, &[style(3, &rows)]);
        let title = frame(&mut k, 3);
        near(title.height, height);
        near(title.y, y);
    }

    let mut k = route("Inbox", false);
    change(&mut k, &[style(3, &[(StyleId::Height, "60px")])]);
    let title = frame(&mut k, 3);
    near(title.height, 60.);
    let key = k.node(3).unwrap().key;
    near(k.measure_auto_height(key).unwrap().0.height, 32.4);
    assert_eq!(frame(&mut k, 3), title);

    let mut k = route("Inbox", false);
    // Each eligibility change restores the ordinary style on the retained node.
    let no_line = [
        prop(3, PropId::AccessibilityHeadingLevel, PropValue::Int(2)),
        prop(3, PropId::AccessibilityRole, "status"),
        prop(2, PropId::Popover, "auto"),
        prop(2, PropId::SemanticTag, "dialog"),
        prop(1, PropId::NavigationPresentation, "modal"),
        style(2, &[(StyleId::Appearance, "none")]),
        Op::SetChildren {
            id: 1,
            children: vec![5, 2],
        },
        Op::SetChildren {
            id: 1,
            children: vec![2, 3],
        },
        Op::ClearProp {
            id: 1,
            prop: PropId::NavigationKey,
        },
    ];
    let restore = [
        prop(3, PropId::AccessibilityHeadingLevel, PropValue::Int(1)),
        prop(3, PropId::AccessibilityRole, "heading"),
        Op::ClearProp {
            id: 2,
            prop: PropId::Popover,
        },
        prop(2, PropId::SemanticTag, "header"),
        Op::ClearProp {
            id: 1,
            prop: PropId::NavigationPresentation,
        },
        Op::ClearStyle {
            id: 2,
            mask: StyleMask::of(StyleId::Appearance),
            written: false,
        },
        Op::SetChildren {
            id: 1,
            children: vec![2],
        },
        Op::SetChildren {
            id: 2,
            children: vec![3],
        },
        prop(1, PropId::NavigationKey, "route"),
    ];
    for op in no_line {
        near(frame(&mut k, 3).y, 9.6);
        change(&mut k, &[op]);
        let title = frame(&mut k, 3);
        let mut own = k.rehydrate(Box::new(MonospaceMeasurer::default()));
        change(
            &mut own,
            &[style(
                3,
                &[
                    (StyleId::MarginTop, "0"),
                    (StyleId::MarginBottom, "0"),
                    (StyleId::MinHeight, "0"),
                ],
            )],
        );
        assert_eq!(title, frame(&mut own, 3));
        change(&mut k, &restore);
    }
    change(
        &mut k,
        &[
            prop(5, PropId::SemanticTag, "nav"),
            Op::SetChildren {
                id: 2,
                children: vec![3, 5],
            },
        ],
    );
    near(frame(&mut k, 3).y, 6.);
    change(
        &mut k,
        &[Op::ClearProp {
            id: 5,
            prop: PropId::SemanticTag,
        }],
    );
    near(frame(&mut k, 3).y, 9.6);
    for (container, value) in [(PropId::SemanticTag, "dialog"), (PropId::Popover, "manual")] {
        for button in [false, true] {
            let mut k = route("Inbox", button);
            change(
                &mut k,
                &[
                    Op::ClearProp {
                        id: 1,
                        prop: PropId::NavigationKey,
                    },
                    prop(5, PropId::NavigationKey, "nested"),
                    Op::SetChildren {
                        id: 5,
                        children: vec![2],
                    },
                    Op::SetChildren {
                        id: 1,
                        children: vec![5],
                    },
                ],
            );
            for root in [16., 20., 32., 16.] {
                k.set_root_font_size(root).unwrap();
                change(&mut k, &[]);
                near(frame(&mut k, 2).height, root * 2.0625 * 1.2 + 13.);
                change(&mut k, &[prop(1, container, value)]);
                if value == "dialog" {
                    k.measure_dialog(1, true);
                }
                let bar = frame(&mut k, 2);
                near(bar.height, root * 1.6875 * 1.2 + 13.);
                near(frame(&mut k, 3).y - bar.y, 6.);
                change(
                    &mut k,
                    &[Op::ClearProp {
                        id: 1,
                        prop: container,
                    }],
                );
                if value == "dialog" {
                    k.measure_dialog(1, false);
                }
                near(frame(&mut k, 2).height, root * 2.0625 * 1.2 + 13.);
            }
        }
    }
    neutral_control_size_em_and_host_font_guard();
    for column in [Column::Ios, Column::Mac, Column::Material] {
        metrics::set_column(column);
        let mut k = route("Inbox", false);
        near(frame(&mut k, 3).height, 32.4);
        near(frame(&mut k, 3).y, 0.);
    }
}

fn button_font_variants() {
    let mut k = Kernel::with_monospace();
    let mut ops: Vec<_> = [
        NodeType::View,
        NodeType::Control,
        NodeType::Text,
        NodeType::Text,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, node_type)| Op::CreateView {
        id: i as u32 + 1,
        node_type,
    })
    .collect();
    ops.extend([
        prop(2, PropId::Type, "button"),
        prop(2, PropId::ButtonStyle, "bordered"),
        prop(3, PropId::Text, "fifl 123"),
        prop(4, PropId::Text, "subtitle"),
        style(
            1,
            &[
                (StyleId::FontFamily, "3"),
                (StyleId::FontVariantLigatures, "none"),
                (StyleId::FontVariantNumeric, "tabular-nums"),
            ],
        ),
        Op::SetChildren {
            id: 1,
            children: vec![2],
        },
        Op::SetChildren {
            id: 2,
            children: vec![3, 4],
        },
        Op::AttachRoot { id: 1 },
    ]);
    k.apply(0, 1, &ops).unwrap();
    let inherited = k.node(1).unwrap().text_style();
    assert_ne!(inherited.font_variant_ligatures, 0);
    assert_ne!(inherited.font_variant_numeric, 0);
    let face = k.button_face_style(2).unwrap();
    for text in [face.title, face.subtitle.unwrap()] {
        assert_eq!(text.font_family, inherited.font_family);
        assert_eq!(text.font_variant_ligatures, 0);
        assert_eq!(text.font_variant_numeric, 0);
    }
    change(
        &mut k,
        &[style(
            3,
            &[
                (StyleId::FontVariantLigatures, "none"),
                (StyleId::FontVariantNumeric, "tabular-nums"),
            ],
        )],
    );
    let title = k.button_face_style(2).unwrap().title;
    assert_eq!(
        title.font_variant_ligatures,
        inherited.font_variant_ligatures
    );
    assert_eq!(title.font_variant_numeric, inherited.font_variant_numeric);
}

/// Late-allocated Neutral `h1` (slot > 10,000) stays indexed across level transitions,
/// excludes `View` with level 1 and `h3` cards, survives slot reuse, and matches fresh
/// from-ops kernels (LLP 1208.000 D3, D5.4).
fn dense_neutral_heading_index_and_churn() {
    let mut log: Vec<Vec<Op>> = Vec::new();
    let mut k = Kernel::with_monospace();
    fn run(k: &mut Kernel, log: &mut Vec<Vec<Op>>, batch: Vec<Op>) {
        change(k, &batch);
        log.push(batch);
    }

    // Build 1,000 cards (each 10 nodes -> > 10,000 slots), each card containing an `h3`
    // and a `View` carrying AccessibilityHeadingLevel == 1 (excluded: not NodeType::Text).
    let mut init = vec![
        Op::CreateView {
            id: 1,
            node_type: NodeType::View,
        },
        prop(1, PropId::NavigationKey, "route"),
        Op::CreateView {
            id: 2,
            node_type: NodeType::View,
        },
        prop(2, PropId::SemanticTag, "header"),
        Op::CreateView {
            id: 3,
            node_type: NodeType::View,
        },
    ];
    let mut cards = Vec::with_capacity(1000);
    for i in 0..1000u32 {
        let base = 100 + i * 11;
        init.push(Op::CreateView {
            id: base,
            node_type: NodeType::View,
        });
        // A View with heading level 1 must NOT enter heading_slots.
        init.push(Op::CreateView {
            id: base + 1,
            node_type: NodeType::View,
        });
        init.push(prop(
            base + 1,
            PropId::AccessibilityHeadingLevel,
            PropValue::Int(1),
        ));
        // An h3 Text card title must NOT enter heading_slots.
        init.push(Op::CreateView {
            id: base + 2,
            node_type: NodeType::Text,
        });
        init.push(prop(base + 2, PropId::AccessibilityRole, "heading"));
        init.push(prop(
            base + 2,
            PropId::AccessibilityHeadingLevel,
            PropValue::Int(3),
        ));
        init.push(prop(base + 2, PropId::Text, format!("Card {i}")));
        let mut kids = vec![base + 1, base + 2];
        for extra in 3..11 {
            init.push(Op::CreateView {
                id: base + extra,
                node_type: NodeType::View,
            });
            kids.push(base + extra);
        }
        init.push(Op::SetChildren {
            id: base,
            children: kids,
        });
        cards.push(base);
    }
    init.push(Op::SetChildren {
        id: 3,
        children: cards,
    });
    // Allocate the route title AFTER 1,000 cards (> 10,000 live slots!).
    let late_title = 20_000;
    init.extend([
        Op::CreateView {
            id: late_title,
            node_type: NodeType::Text,
        },
        prop(late_title, PropId::AccessibilityRole, "heading"),
        prop(
            late_title,
            PropId::AccessibilityHeadingLevel,
            PropValue::Int(2),
        ),
        prop(late_title, PropId::Text, "Late Title"),
        style(late_title, &[(StyleId::FontSize, "1.6875rem")]),
        Op::SetChildren {
            id: 2,
            children: vec![late_title],
        },
        Op::SetChildren {
            id: 1,
            children: vec![2, 3],
        },
        Op::AttachRoot { id: 1 },
    ]);
    run(&mut k, &mut log, init);
    assert!(k.live_count() > 10_000);

    let assert_matches_fresh = |k: &mut Kernel, log: &[Vec<Op>], label: &str| {
        let got_hdr = frame(k, 2);
        let got_title = frame(k, late_title);
        let mut fresh = Kernel::with_monospace_on_demand();
        for batch in log {
            change(&mut fresh, batch);
        }
        assert_eq!(frame(&mut fresh, 2), got_hdr, "{label}: header frame");
        assert_eq!(
            frame(&mut fresh, late_title),
            got_title,
            "{label}: title frame"
        );
    };

    // Level 2 -> not large-title height yet.
    assert_matches_fresh(&mut k, &log, "h2 initial");
    near(frame(&mut k, late_title).y, 6.0);

    // Promote h2 -> h1: must enter heading_slots and apply large-title centering!
    run(
        &mut k,
        &mut log,
        vec![prop(
            late_title,
            PropId::AccessibilityHeadingLevel,
            PropValue::Int(1),
        )],
    );
    assert_matches_fresh(&mut k, &log, "h2 -> h1");
    near(frame(&mut k, late_title).y, 9.6);

    // Demote h1 -> h2: must leave heading_slots and strip large-title defaults.
    run(
        &mut k,
        &mut log,
        vec![prop(
            late_title,
            PropId::AccessibilityHeadingLevel,
            PropValue::Int(2),
        )],
    );
    assert_matches_fresh(&mut k, &log, "h1 -> h2");
    near(frame(&mut k, late_title).y, 6.0);

    // Back to h1, then ClearProp, then destroy + recreate reusing slot!
    run(
        &mut k,
        &mut log,
        vec![prop(
            late_title,
            PropId::AccessibilityHeadingLevel,
            PropValue::Int(1),
        )],
    );
    assert_matches_fresh(&mut k, &log, "h2 -> h1 again");
    run(
        &mut k,
        &mut log,
        vec![Op::ClearProp {
            id: late_title,
            prop: PropId::AccessibilityHeadingLevel,
        }],
    );
    assert_matches_fresh(&mut k, &log, "clear heading level");

    // Churn 200 temporary h1 titles in header, then remove them to exercise neutral_titles shrink.
    let mut churn_add = Vec::new();
    let mut churn_ids = Vec::with_capacity(200);
    for i in 0..200u32 {
        let id = 30_000 + i;
        churn_add.extend([
            Op::CreateView {
                id,
                node_type: NodeType::Text,
            },
            prop(id, PropId::AccessibilityRole, "heading"),
            prop(id, PropId::AccessibilityHeadingLevel, PropValue::Int(1)),
            prop(id, PropId::Text, "Temp"),
        ]);
        churn_ids.push(id);
    }
    let mut hdr_kids = vec![late_title];
    hdr_kids.extend_from_slice(&churn_ids);
    churn_add.push(Op::SetChildren {
        id: 2,
        children: hdr_kids,
    });
    run(&mut k, &mut log, churn_add);
    let _ = frame(&mut k, 2);

    let mut churn_del = vec![Op::SetChildren {
        id: 2,
        children: vec![late_title],
    }];
    for id in churn_ids {
        churn_del.push(Op::DestroyView { id });
    }
    // Also destroy and recreate late_title (slot reuse) as a fresh h1.
    churn_del.extend([
        Op::SetChildren {
            id: 2,
            children: vec![],
        },
        Op::DestroyView { id: late_title },
        Op::CreateView {
            id: late_title,
            node_type: NodeType::Text,
        },
        prop(late_title, PropId::AccessibilityRole, "heading"),
        prop(
            late_title,
            PropId::AccessibilityHeadingLevel,
            PropValue::Int(1),
        ),
        prop(late_title, PropId::Text, "Reused Title"),
        style(late_title, &[(StyleId::FontSize, "1.6875rem")]),
        Op::SetChildren {
            id: 2,
            children: vec![late_title],
        },
    ]);
    run(&mut k, &mut log, churn_del);
    assert_matches_fresh(&mut k, &log, "post churn + slot reuse");
    near(frame(&mut k, late_title).y, 9.6);
}

/// On the neutral look, `-exact-control-size` on native `select` and
/// single-line `input` sets a `rem` starting rule like Web CSS: authored
/// `font-size: 1em` resolves against the parent (24 px), non-font `em` rows
/// read the control's computed font (24 px with authored `1em`, 14 px without),
/// and Neutral ignores `env.field_fonts` for non-button controls.
fn neutral_control_size_em_and_host_font_guard() {
    use exact_kernel::{ButtonFonts, ControlFont, ControlTextStyles, Dimension, Env, FontStyle};
    metrics::set_column(Column::Neutral);
    let mut k = Kernel::with_monospace();
    k.apply(
        0,
        0,
        &[
            Op::CreateView {
                id: 1,
                node_type: NodeType::View,
            },
            style(1, &[(StyleId::FontSize, "24")]),
            Op::CreateView {
                id: 2,
                node_type: NodeType::Control,
            },
            prop(2, PropId::Type, "select"),
            style(
                2,
                &[
                    (StyleId::ControlSize, "small"),
                    (StyleId::FontSize, "1em"),
                    (StyleId::PaddingLeft, "1em"),
                ],
            ),
            Op::CreateView {
                id: 3,
                node_type: NodeType::TextInput,
            },
            style(
                3,
                &[
                    (StyleId::ControlSize, "small"),
                    (StyleId::FontSize, "1em"),
                    (StyleId::PaddingLeft, "1em"),
                ],
            ),
            Op::CreateView {
                id: 4,
                node_type: NodeType::Control,
            },
            prop(4, PropId::Type, "select"),
            style(
                4,
                &[
                    (StyleId::ControlSize, "small"),
                    (StyleId::PaddingLeft, "1em"),
                ],
            ),
            Op::CreateView {
                id: 5,
                node_type: NodeType::TextInput,
            },
            style(
                5,
                &[
                    (StyleId::ControlSize, "small"),
                    (StyleId::PaddingLeft, "1em"),
                ],
            ),
            Op::SetChildren {
                id: 1,
                children: vec![2, 3, 4, 5],
            },
            Op::AttachRoot { id: 1 },
        ],
    )
    .unwrap();
    let _ = frame(&mut k, 1);

    for id in [2, 3] {
        let node = k.node(id).unwrap();
        assert_eq!(
            node.computed_row(StyleId::FontSize, |s| s.font_size),
            24.0,
            "node {id}: authored 1em resolves against 24px parent on Neutral"
        );
        assert_eq!(
            node.style.padding_left,
            Dimension::Points(24.0),
            "node {id}: 1em padding reads resolved authored font"
        );
    }
    for id in [4, 5] {
        let node = k.node(id).unwrap();
        assert_eq!(
            node.computed_row(StyleId::FontSize, |s| s.font_size),
            14.0,
            "node {id}: unsized font-size takes Neutral small rem (14px)"
        );
        assert_eq!(
            node.style.padding_left,
            Dimension::Points(14.0),
            "node {id}: 1em padding reads Neutral small control font (14px)"
        );
    }

    // Updating parent font-size updates authored 1em controls and their em padding.
    change(&mut k, &[style(1, &[(StyleId::FontSize, "30")])]);
    for id in [2, 3] {
        let node = k.node(id).unwrap();
        assert_eq!(node.computed_row(StyleId::FontSize, |s| s.font_size), 30.0);
        assert_eq!(node.style.padding_left, Dimension::Points(30.0));
    }

    // Even if env.field_fonts is populated, Neutral excludes non-button controls
    // from host field_fonts sizing (`uses_host_control_size_font`).
    let f = |px| ControlFont {
        family: "System".into(),
        family_id: 1,
        size: px,
        weight: 400,
        style: FontStyle::Normal,
    };
    k.set_env(Env {
        control_text_styles: Some(ControlTextStyles {
            field: f(16.0),
            textarea: f(16.0),
            button: f(16.0),
        }),
        field_fonts: Some(ButtonFonts {
            mini: Some(f(12.0)),
            small: Some(f(14.0)),
            medium: Some(f(16.0)),
            large: Some(f(18.0)),
        }),
        ..Env::default()
    })
    .unwrap();
    assert_eq!(
        k.node(4)
            .unwrap()
            .computed_row(StyleId::FontSize, |s| s.font_size),
        30.0,
        "Column::Neutral excludes non-button controls from host field_fonts"
    );
}
