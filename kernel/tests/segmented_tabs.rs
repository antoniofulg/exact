//! The painted looks choose tab segments without changing tab semantics.
use exact_kernel::style::metrics::{self, Column};
use exact_kernel::{Kernel, NodeType, Op, PropId, PropValue, SegmentPlace};

fn prop(id: u32, prop: PropId, value: &str) -> Op {
    Op::SetProp {
        id,
        prop,
        value: PropValue::Str(value.into()),
    }
}

#[test]
fn content_tabs_are_segments_on_the_painted_looks() {
    for column in [Column::Material, Column::Neutral] {
        metrics::set_column(column);
        let mut k = Kernel::with_monospace();
        let mut ops = vec![
            Op::CreateView {
                id: 1,
                node_type: NodeType::View,
            },
            prop(1, PropId::AccessibilityRole, "tablist"),
        ];
        for (id, label) in [(2, "Details"), (4, "Logs")] {
            ops.extend([
                Op::CreateView {
                    id,
                    node_type: NodeType::Control,
                },
                prop(id, PropId::Type, "button"),
                prop(id, PropId::AccessibilityRole, "tab"),
                Op::CreateView {
                    id: id + 1,
                    node_type: NodeType::Text,
                },
                prop(id + 1, PropId::Text, label),
                Op::SetChildren {
                    id,
                    children: vec![id + 1],
                },
            ]);
        }
        ops.extend([
            Op::SetChildren {
                id: 1,
                children: vec![2, 4],
            },
            Op::CreateView {
                id: 10,
                node_type: NodeType::View,
            },
            Op::SetChildren {
                id: 10,
                children: vec![1],
            },
            Op::AttachRoot { id: 10 },
        ]);
        k.apply(0, 1, &ops).unwrap();
        assert_eq!(
            k.button_face_style(2).unwrap().segment,
            Some(SegmentPlace::First),
            "{column:?}"
        );
        assert_eq!(
            k.button_face_style(4).unwrap().segment,
            Some(SegmentPlace::Last)
        );
        // Material can segment tabs that name local panels. The neutral sheet
        // reserves aria-controls for its tab-bar treatment.
        k.apply(1, 2, &[prop(2, PropId::AccessibilityControls, "details")])
            .unwrap();
        assert_eq!(
            k.button_face_style(2).unwrap().segment.is_some(),
            column == Column::Material
        );
        k.apply(
            2,
            3,
            &[prop(1, PropId::AccessibilityOrientation, "vertical")],
        )
        .unwrap();
        assert_eq!(k.button_face_style(2).unwrap().segment, None);
        // A navigation root's controlled tabs stay its navigation bar, even
        // when their faces are text alone.
        k.apply(
            3,
            4,
            &[
                prop(1, PropId::AccessibilityOrientation, "horizontal"),
                Op::CreateView {
                    id: 10,
                    node_type: NodeType::View,
                },
                prop(10, PropId::NavigationKey, "route"),
                Op::CreateView {
                    id: 11,
                    node_type: NodeType::View,
                },
                prop(11, PropId::AccessibilityRole, "tabpanel"),
                prop(11, PropId::Id, "details"),
                Op::SetChildren {
                    id: 10,
                    children: vec![1, 11],
                },
                Op::AttachRoot { id: 10 },
            ],
        )
        .unwrap();
        assert_eq!(k.root_tabs(10).unwrap().tablist, 1);
        assert_eq!(k.button_face_style(2).unwrap().segment, None);
        // The same controls inside a route are local panel switches.
        k.apply(
            4,
            5,
            &[
                Op::CreateView {
                    id: 12,
                    node_type: NodeType::View,
                },
                prop(12, PropId::NavigationKey, "route"),
                Op::SetChildren {
                    id: 12,
                    children: vec![1, 11],
                },
                Op::SetChildren {
                    id: 10,
                    children: vec![12],
                },
            ],
        )
        .unwrap();
        assert_eq!(k.root_tabs(10), None);
        assert_eq!(
            k.button_face_style(2).unwrap().segment.is_some(),
            column == Column::Material
        );
        let mut own = exact_kernel::StyleProps::default();
        own.set_dynamic(
            exact_kernel::StyleId::Appearance,
            &exact_kernel::style::StyleValue::Text("none".into()),
        )
        .unwrap();
        own.written = own.mask;
        k.apply(
            5,
            6,
            &[Op::SetStyle {
                id: 1,
                patch: Box::new(own),
            }],
        )
        .unwrap();
        assert_eq!(k.button_face_style(2).unwrap().segment, None);
    }
    gaining_a_navigation_key_restyles_tabs_behind_the_new_boundary();
    material_radiogroup_image_rendering_and_keyed_tablist_detach();
}

fn gaining_a_navigation_key_restyles_tabs_behind_the_new_boundary() {
    use exact_kernel::Offer;
    metrics::set_column(Column::Material);
    let tree = |keyed: bool| {
        let mut k = Kernel::with_monospace();
        let mut ops = vec![
            Op::CreateView {
                id: 1,
                node_type: NodeType::View,
            },
            prop(1, PropId::NavigationKey, "root"),
            Op::CreateView {
                id: 2,
                node_type: NodeType::View,
            },
        ];
        if keyed {
            ops.push(prop(2, PropId::NavigationKey, "route"));
        }
        for base in [10, 20] {
            ops.extend([
                Op::CreateView {
                    id: base,
                    node_type: NodeType::View,
                },
                prop(base, PropId::AccessibilityRole, "tablist"),
            ]);
            for (offset, label) in [(1, "Details"), (3, "Logs")] {
                let id = base + offset;
                ops.extend([
                    Op::CreateView {
                        id,
                        node_type: NodeType::Control,
                    },
                    prop(id, PropId::Type, "button"),
                    prop(id, PropId::AccessibilityRole, "tab"),
                    prop(id, PropId::AccessibilityControls, label),
                    Op::CreateView {
                        id: id + 1,
                        node_type: NodeType::Text,
                    },
                    prop(id + 1, PropId::Text, label),
                    Op::SetChildren {
                        id,
                        children: vec![id + 1],
                    },
                ]);
            }
            ops.push(Op::SetChildren {
                id: base,
                children: vec![base + 1, base + 3],
            });
        }
        for (id, name) in [(30, "Details"), (31, "Logs")] {
            ops.extend([
                Op::CreateView {
                    id,
                    node_type: NodeType::View,
                },
                prop(id, PropId::AccessibilityRole, "tabpanel"),
                prop(id, PropId::Id, name),
            ]);
        }
        ops.extend([
            Op::SetChildren {
                id: 2,
                children: vec![10, 20, 30, 31],
            },
            Op::SetChildren {
                id: 1,
                children: vec![2],
            },
            Op::AttachRoot { id: 1 },
        ]);
        k.apply(0, 1, &ops).unwrap();
        // Host-reported 40 dp button boxes with unequal natural widths.
        for (id, width) in [(11, 100.), (13, 60.), (21, 100.), (23, 60.)] {
            k.set_intrinsic_size(id, Some((width, 40.))).unwrap();
        }
        k.compute_layout(1, Offer::definite(400., 600.)).unwrap();
        k
    };
    let fresh = tree(true);
    // The key written on the tabs' parent, or the tabs moved into a new
    // keyed container attached under it: either way they leave the root.
    let key = vec![prop(2, PropId::NavigationKey, "route")];
    let moved = vec![
        Op::CreateView {
            id: 40,
            node_type: NodeType::View,
        },
        prop(40, PropId::NavigationKey, "route"),
        Op::SetChildren {
            id: 40,
            children: vec![10, 20, 30, 31],
        },
        Op::SetChildren {
            id: 2,
            children: vec![40],
        },
    ];
    for ops in [key, moved] {
        let mut mounted = tree(false);
        assert_eq!(mounted.root_tabs(1).unwrap().tablist, 10);
        mounted.apply(1, 2, &ops).unwrap();
        mounted
            .compute_layout(1, Offer::definite(400., 600.))
            .unwrap();
        assert_eq!(mounted.root_tabs(1), None);
        same_segments(&mounted, &fresh);
    }
}

/// `mounted`'s two tablists are laid out as `fresh`'s, as segments.
fn same_segments(mounted: &Kernel, fresh: &Kernel) {
    for base in [10, 20] {
        for id in base..=base + 4 {
            assert_eq!(
                mounted.node(id).unwrap().frame,
                fresh.node(id).unwrap().frame,
                "node {id}"
            );
        }
        let first = mounted.node(base + 1).unwrap().frame;
        let last = mounted.node(base + 3).unwrap().frame;
        assert_eq!((first.height, last.height), (40., 40.));
        assert!(
            (first.width - last.width).abs() <= 1.,
            "equal columns: {first:?} {last:?}"
        );
        assert_eq!(last.x, first.x + first.width - 1., "shared outline");
    }
}

/// Whole-request button measurer for integration tests (LLP 1208.000 D5.4).
struct SegmentDigestMeasurer(exact_kernel::MonospaceMeasurer);

impl exact_kernel::TextMeasurer for SegmentDigestMeasurer {
    fn measure(
        &mut self,
        request: &exact_kernel::TextMeasureRequest<'_>,
    ) -> exact_kernel::TextMetrics {
        self.0.measure(request)
    }

    fn button_measure(
        &mut self,
        request: &exact_kernel::ButtonMeasureRequest,
    ) -> Option<exact_kernel::ButtonMeasure> {
        let mut h = 0xcbf29ce484222325u64;
        for b in format!("{request:?}").bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100000001b3);
        }
        Some(exact_kernel::ButtonMeasure {
            width: 56.0 + ((h & 0x03FF) as f32) * 0.05,
            height: 36.0 + (((h >> 10) & 0x00FF) as f32) * 0.05,
            provisional: false,
        })
    }
}

fn style_patch(id: u32, rows: &[(exact_kernel::StyleId, &str)]) -> Op {
    let mut patch = exact_kernel::StyleProps::default();
    for &(row, value) in rows {
        patch
            .set_dynamic(row, &exact_kernel::StyleValue::Text(value.into()))
            .unwrap();
    }
    patch.written = patch.mask;
    Op::SetStyle {
        id,
        patch: Box::new(patch),
    }
}

fn assert_all_match_fresh(mounted: &mut Kernel, log: &[Vec<Op>], root: u32, label: &str) {
    let offer = exact_kernel::Offer::definite(400.0, 600.0);
    mounted.compute_layout(root, offer).unwrap();
    let mut fresh = Kernel::on_demand(Box::new(SegmentDigestMeasurer(
        exact_kernel::MonospaceMeasurer::default(),
    )));
    for (i, batch) in log.iter().enumerate() {
        fresh.apply(0, i as u64 + 1, batch).unwrap();
    }
    fresh.compute_layout(root, offer).unwrap();
    // Walk only nodes reachable from `root` for frame equality (detached orphans retain historical
    // arena frames until reattached); compare button_face_style across every live node.
    let mut stack = vec![root];
    let mut attached = Vec::new();
    while let Some(id) = stack.pop() {
        attached.push(id);
        if let Some(node) = mounted.node(id) {
            stack.extend(node.children().iter().copied());
        }
    }
    for id in attached {
        let (a, b) = (mounted.node(id).unwrap(), fresh.node(id).unwrap());
        assert!(
            a.frame.bits_eq(b.frame),
            "{label}: node {id} frame {:?} != {:?}",
            a.frame,
            b.frame
        );
    }
    for id in [1, 2, 3, 4, 5, 6, 10, 11, 12, 13, 14, 20, 30, 31] {
        if mounted.node(id).is_some() {
            assert_eq!(
                mounted.button_face_style(id),
                fresh.button_face_style(id),
                "{label}: node {id} button_face_style"
            );
        }
    }
}

/// Covers Material `radiogroup` raster `image-rendering: auto -> pixelated` (both direct
/// on `Image` and inherited from button/group) and attaching/detaching a keyed route holding
/// a `tablist` on both `Material` and `Neutral` (LLP 1208.000 D1.2, D5.4).
fn material_radiogroup_image_rendering_and_keyed_tablist_detach() {
    use exact_kernel::StyleId;

    // 1. Material radiogroup: raster image-rendering direct + inherited from button + inherited from group.
    metrics::set_column(Column::Material);
    for (case, target_id) in [
        ("direct-image", 3),
        ("inherited-button", 2),
        ("inherited-group", 1),
    ] {
        let mut k = Kernel::new(Box::new(SegmentDigestMeasurer(
            exact_kernel::MonospaceMeasurer::default(),
        )));
        let mut log: Vec<Vec<Op>> = Vec::new();
        let init = vec![
            Op::CreateView {
                id: 10,
                node_type: NodeType::View,
            },
            Op::CreateView {
                id: 1,
                node_type: NodeType::View,
            },
            prop(1, PropId::AccessibilityRole, "radiogroup"),
            // Radio 1 (id=2): raster Image (id=3)
            Op::CreateView {
                id: 2,
                node_type: NodeType::Control,
            },
            prop(2, PropId::Type, "button"),
            prop(2, PropId::AccessibilityRole, "radio"),
            Op::CreateView {
                id: 3,
                node_type: NodeType::Image,
            },
            prop(3, PropId::ImageSource, "https://example.invalid/icon.png"),
            Op::SetChildren {
                id: 2,
                children: vec![3],
            },
            // Radio 2 (id=5): Text (id=6)
            Op::CreateView {
                id: 5,
                node_type: NodeType::Control,
            },
            prop(5, PropId::Type, "button"),
            prop(5, PropId::AccessibilityRole, "radio"),
            Op::CreateView {
                id: 6,
                node_type: NodeType::Text,
            },
            prop(6, PropId::Text, "List"),
            Op::SetChildren {
                id: 5,
                children: vec![6],
            },
            Op::SetChildren {
                id: 1,
                children: vec![2, 5],
            },
            Op::SetChildren {
                id: 10,
                children: vec![1],
            },
            Op::AttachRoot { id: 10 },
        ];
        k.apply(0, 1, &init).unwrap();
        log.push(init);
        assert_all_match_fresh(&mut k, &log, 10, &format!("{case} initial"));
        assert_eq!(
            k.button_face_style(5).unwrap().segment,
            Some(SegmentPlace::Last)
        );

        // Flip image-rendering to pixelated: must invalidate sibling radio 5's segment_place and group grid!
        let pix = vec![style_patch(
            target_id,
            &[(StyleId::ImageRendering, "pixelated")],
        )];
        k.apply(0, 2, &pix).unwrap();
        log.push(pix);
        assert_all_match_fresh(&mut k, &log, 10, &format!("{case} pixelated"));
        assert_eq!(
            k.button_face_style(5).unwrap().segment,
            None,
            "{case}: sibling must lose segment when raster image becomes pixelated"
        );

        // Flip back to auto: both radios regain segments.
        let auto = vec![style_patch(target_id, &[(StyleId::ImageRendering, "auto")])];
        k.apply(0, 3, &auto).unwrap();
        log.push(auto);
        assert_all_match_fresh(&mut k, &log, 10, &format!("{case} back to auto"));
        assert_eq!(
            k.button_face_style(5).unwrap().segment,
            Some(SegmentPlace::Last)
        );
    }

    // 1b. Material radiogroup: hiding/restoring a sole symbol Image face child (display: none)
    // disqualifies/restores the group's grid layout and sibling segment.
    {
        let mut k = Kernel::new(Box::new(SegmentDigestMeasurer(
            exact_kernel::MonospaceMeasurer::default(),
        )));
        let mut log: Vec<Vec<Op>> = Vec::new();
        let init = vec![
            Op::CreateView {
                id: 10,
                node_type: NodeType::View,
            },
            Op::CreateView {
                id: 1,
                node_type: NodeType::View,
            },
            prop(1, PropId::AccessibilityRole, "radiogroup"),
            Op::CreateView {
                id: 2,
                node_type: NodeType::Control,
            },
            prop(2, PropId::Type, "button"),
            prop(2, PropId::AccessibilityRole, "radio"),
            Op::CreateView {
                id: 3,
                node_type: NodeType::Image,
            },
            prop(3, PropId::ImageSource, "symbol:sf/star"),
            Op::SetChildren {
                id: 2,
                children: vec![3],
            },
            Op::CreateView {
                id: 5,
                node_type: NodeType::Control,
            },
            prop(5, PropId::Type, "button"),
            prop(5, PropId::AccessibilityRole, "radio"),
            Op::CreateView {
                id: 6,
                node_type: NodeType::Text,
            },
            prop(6, PropId::Text, "List"),
            Op::SetChildren {
                id: 5,
                children: vec![6],
            },
            Op::SetChildren {
                id: 1,
                children: vec![2, 5],
            },
            Op::SetChildren {
                id: 10,
                children: vec![1],
            },
            Op::AttachRoot { id: 10 },
        ];
        k.apply(0, 1, &init).unwrap();
        log.push(init);
        assert_all_match_fresh(&mut k, &log, 10, "face-child display initial");
        assert_eq!(
            k.button_face_style(5).unwrap().segment,
            Some(SegmentPlace::Last)
        );

        let hide = vec![style_patch(3, &[(StyleId::Display, "none")])];
        k.apply(0, 2, &hide).unwrap();
        log.push(hide);
        assert_all_match_fresh(&mut k, &log, 10, "face-child display:none");
        assert_eq!(k.button_face_style(5).unwrap().segment, None);

        let show = vec![Op::ClearStyle {
            id: 3,
            mask: exact_kernel::StyleMask::of(StyleId::Display),
            written: false,
        }];
        k.apply(0, 3, &show).unwrap();
        log.push(show);
        assert_all_match_fresh(&mut k, &log, 10, "face-child display restored");
        assert_eq!(
            k.button_face_style(5).unwrap().segment,
            Some(SegmentPlace::Last)
        );
    }

    // 2. Attach & detach a keyed route (NavigationKey) holding a tablist on both Material and Neutral.
    for column in [Column::Material, Column::Neutral] {
        metrics::set_column(column);
        let mut k = Kernel::new(Box::new(SegmentDigestMeasurer(
            exact_kernel::MonospaceMeasurer::default(),
        )));
        let mut log: Vec<Vec<Op>> = Vec::new();
        let init = vec![
            Op::CreateView {
                id: 10,
                node_type: NodeType::View,
            },
            prop(10, PropId::NavigationKey, "root"),
            // Container 20 holds tablist 1 (tabs 2, 4) and tabpanel 30.
            Op::CreateView {
                id: 20,
                node_type: NodeType::View,
            },
            Op::CreateView {
                id: 1,
                node_type: NodeType::View,
            },
            prop(1, PropId::AccessibilityRole, "tablist"),
            Op::CreateView {
                id: 2,
                node_type: NodeType::Control,
            },
            prop(2, PropId::Type, "button"),
            prop(2, PropId::AccessibilityRole, "tab"),
            prop(2, PropId::AccessibilityControls, "panel-a"),
            Op::CreateView {
                id: 3,
                node_type: NodeType::Text,
            },
            prop(3, PropId::Text, "Overview"),
            Op::SetChildren {
                id: 2,
                children: vec![3],
            },
            Op::CreateView {
                id: 4,
                node_type: NodeType::Control,
            },
            prop(4, PropId::Type, "button"),
            prop(4, PropId::AccessibilityRole, "tab"),
            prop(4, PropId::AccessibilityControls, "panel-b"),
            Op::CreateView {
                id: 5,
                node_type: NodeType::Text,
            },
            prop(5, PropId::Text, "Activity"),
            Op::SetChildren {
                id: 4,
                children: vec![5],
            },
            Op::SetChildren {
                id: 1,
                children: vec![2, 4],
            },
            Op::CreateView {
                id: 30,
                node_type: NodeType::View,
            },
            prop(30, PropId::AccessibilityRole, "tabpanel"),
            prop(30, PropId::Id, "panel-a"),
            Op::SetChildren {
                id: 20,
                children: vec![1, 30],
            },
            Op::SetChildren {
                id: 10,
                children: vec![20],
            },
            Op::AttachRoot { id: 10 },
        ];
        k.apply(0, 1, &init).unwrap();
        log.push(init);
        assert_all_match_fresh(
            &mut k,
            &log,
            10,
            &format!("{column:?} initial root tablist"),
        );

        // Attach a keyed route wrapper (id=12) between root 10 and container 20.
        let attach_keyed = vec![
            Op::CreateView {
                id: 12,
                node_type: NodeType::View,
            },
            prop(12, PropId::NavigationKey, "child-route"),
            Op::SetChildren {
                id: 12,
                children: vec![20],
            },
            Op::SetChildren {
                id: 10,
                children: vec![12],
            },
        ];
        k.apply(0, 2, &attach_keyed).unwrap();
        log.push(attach_keyed);
        assert_all_match_fresh(&mut k, &log, 10, &format!("{column:?} attach keyed route"));

        // Detach keyed route 12 (orphan it) and reattach container 20 directly under root 10!
        let detach_keyed = vec![
            Op::SetChildren {
                id: 10,
                children: vec![20],
            },
            Op::SetChildren {
                id: 12,
                children: vec![],
            },
        ];
        k.apply(0, 3, &detach_keyed).unwrap();
        log.push(detach_keyed);
        assert_all_match_fresh(&mut k, &log, 10, &format!("{column:?} detach keyed route"));

        // Also test detaching the keyed container 12 WHILE it still holds tablist 1 (orphaned subtree),
        // then reattaching 12 directly as a root!
        let re_wrap = vec![
            Op::SetChildren {
                id: 12,
                children: vec![20],
            },
            Op::SetChildren {
                id: 10,
                children: vec![12],
            },
        ];
        k.apply(0, 4, &re_wrap).unwrap();
        log.push(re_wrap);
        assert_all_match_fresh(&mut k, &log, 10, &format!("{column:?} re-wrap keyed"));

        let orphan_keyed = vec![
            Op::SetChildren {
                id: 10,
                children: vec![],
            },
            Op::AttachRoot { id: 12 },
        ];
        k.apply(0, 5, &orphan_keyed).unwrap();
        log.push(orphan_keyed);
        assert_all_match_fresh(
            &mut k,
            &log,
            12,
            &format!("{column:?} orphaned keyed as root"),
        );
    }
}

/// Issue #2780: a tab with an empty `aria-controls=""` must not pair with a
/// `tabpanel` whose `id` is also `""`, and does not qualify as a panel tab.
#[test]
fn empty_aria_controls_never_pairs_with_empty_tabpanel_id() {
    let mut k = Kernel::with_monospace();
    let ops = vec![
        Op::CreateView {
            id: 1,
            node_type: NodeType::View,
        },
        prop(1, PropId::NavigationBack, "nav"),
        prop(1, PropId::NavigationKey, "first"),
        Op::CreateView {
            id: 2,
            node_type: NodeType::View,
        },
        prop(2, PropId::AccessibilityRole, "tablist"),
        Op::CreateView {
            id: 3,
            node_type: NodeType::Pressable,
        },
        prop(3, PropId::AccessibilityRole, "tab"),
        prop(3, PropId::AccessibilityControls, ""),
        Op::CreateView {
            id: 4,
            node_type: NodeType::Pressable,
        },
        prop(4, PropId::AccessibilityRole, "tab"),
        prop(4, PropId::AccessibilityControls, "panel-b"),
        Op::CreateView {
            id: 5,
            node_type: NodeType::View,
        },
        prop(5, PropId::AccessibilityRole, "tabpanel"),
        prop(5, PropId::Id, ""),
        Op::CreateView {
            id: 6,
            node_type: NodeType::View,
        },
        prop(6, PropId::AccessibilityRole, "tabpanel"),
        prop(6, PropId::Id, "panel-b"),
        Op::SetChildren {
            id: 2,
            children: vec![3, 4],
        },
        Op::SetChildren {
            id: 1,
            children: vec![2, 5, 6],
        },
        Op::AttachRoot { id: 1 },
    ];
    k.apply(0, 1, &ops).unwrap();
    let tabs = k.root_tabs(1).expect("nonempty tab pairs with panel-b");
    assert_eq!(tabs.tablist, 2);
    assert_eq!(tabs.tabs, vec![4]);
    assert_eq!(tabs.panels, vec![6]);
    assert!(!k.node(3).unwrap().is_neutral_tab());

    // Clearing the one named tab leaves only the empty-controls tab: no root tabs.
    k.apply(
        0,
        2,
        &[Op::ClearProp {
            id: 4,
            prop: PropId::AccessibilityControls,
        }],
    )
    .unwrap();
    assert_eq!(k.root_tabs(1), None);
}
