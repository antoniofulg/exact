use super::*;
use crate::presenter::{PainterChoice, PointerKind, Presenter};
use exact_kernel::{NodeType, Op, PropId, PropValue, StyleId, StyleProps, ViewId};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn walk(kernel: &Kernel, hit: NodeKey) -> PanSet {
    super::walk(kernel, hit).0
}

fn boot(source: &str) -> Presenter<()> {
    let (mut p, error) = Presenter::boot_with(
        &crate::test_plan(source),
        (),
        (400., 400.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    settle(&mut p);
    p
}

fn settle(p: &mut Presenter<()>) {
    for _ in 0..8 {
        assert!(p.pump(p.host.now()).is_none());
        if p.dirty() {
            let _ = p.frame();
        }
    }
}

fn id(p: &Presenter<()>, name: &str) -> ViewId {
    let k = p.host().kernel();
    k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
}

fn key(p: &Presenter<()>, name: &str) -> NodeKey {
    p.host().kernel().find_by_test_id(name)[0]
}

fn log(p: &Presenter<()>) -> String {
    let k = p.host().kernel();
    let node = k.node_by_key(k.find_by_test_id("log")[0]).unwrap();
    node.props.str(PropId::Text).unwrap_or_default().to_string()
}

/// Exact copy of `origin/main`'s `scrollers.rs::gives` kept as the reference.
fn main_gives(action: TouchAction) -> (bool, bool) {
    let action = action.pans().name();
    let names = |axis: &[&str]| {
        matches!(action, "auto" | "manipulation") || axis.iter().any(|a| action.contains(a))
    };
    (
        names(&["pan-x", "pan-left", "pan-right"]),
        names(&["pan-y", "pan-up", "pan-down"]),
    )
}

/// Exact copy of `origin/main`'s `scrollers.rs::touch_kept` kept as the reference.
fn main_touch_kept(kernel: &Kernel, hit: NodeKey) -> (bool, bool) {
    let mut kept = (false, false);
    let mut at = kernel.node_by_key(hit);
    while let Some(node) = at {
        let g = main_gives(node.style.touch_action);
        kept = (kept.0 || !g.0, kept.1 || !g.1);
        let (x, y) = effective_overflow(&node);
        let contains = |o: Overflow| !matches!(o, Overflow::Visible | Overflow::Clip);
        if contains(x) || contains(y) {
            break;
        }
        at = node.parent.and_then(|id| kernel.node(id));
    }
    kept
}

/// Step 1, case 1: an `overflow: hidden` box does not stop the `touch-action`
/// walk, so an ancestor's `touch-action: none` outside it still keeps a finger
/// drag from scrolling the enclosing vertical scroller.
#[test]
fn overflow_hidden_does_not_stop_ancestor_touch_action_none() {
    let mut p = boot(
        r#"component App
  state moves = 0
  state ups = 0
  action down(e: PointerEvent)
    moves = 0
  action moved(e: PointerEvent)
    moves = moves + 1
  action up(e: PointerEvent)
    ups = ups + 1
  view
    column width=400 height=400
      scroll testId="outer" width=400 height=380
        box touch-action="none" width=400 height=200
          box testId="hidden" overflow="hidden" width=400 height=200
            box testId="hit" pointerdown=down pointermove=moved pointerup=up width=400 height=200
        box width=400 height=800
      text `${moves} ${ups}` testId="log" height=20
"#,
    );
    let hidden = id(&p, "hidden");
    let hidden_node = p.host().kernel().node(hidden).unwrap();
    assert_eq!(
        effective_overflow(&hidden_node),
        (Overflow::Hidden, Overflow::Hidden)
    );
    let hit_key = key(&p, "hit");
    let walked = walk(p.host().kernel(), hit_key);
    assert_eq!(walked, PanSet::NONE);
    assert_eq!(walked.kept(), PanSet::ALL);
    assert_eq!(main_touch_kept(p.host().kernel(), hit_key), (false, false));

    let outer = id(&p, "outer");
    let hit = id(&p, "hit");
    let under = p.scrollers_at(200., 100.);
    assert_eq!(
        under.claims,
        PanSet::ALL,
        "ancestor touch-action: none must reach through overflow: hidden"
    );
    assert_eq!(
        p.reader_under(200., 100., 1.)[0] & 0xF,
        i32::from(PanSet::ALL.bits())
    );

    let drag = p.agent_scroll_drag(&serde_json::json!({
        "id": hit,
        "from": [200, 100],
        "scrollDrag": [0, -120],
        "ms": 100
    }));
    assert!(
        drag.as_ref()
            .is_err_and(|e| e.contains("gesture owns this axis")),
        "a vertical finger drag must be refused by touch-action claims; got {drag:?}, scroll={:?}",
        p.scroll_of(outer)
    );
    assert_eq!(p.scroll_of(outer), (0., 0.));

    p.set_pointer_kind(PointerKind::Touch);
    p.pointer_down(200., 150., 1.).unwrap();
    p.pointer_move(200., 30., 2.).unwrap();
    assert!(
        p.contact_position().is_some(),
        "finger stays the page's past touch slop"
    );
    p.pointer_up(200., 30., 3.).unwrap();
    settle(&mut p);
    assert_eq!(log(&p), "1 1");
}

/// Step 1, case 2: an `overflow-x: auto; overflow-y: hidden` box closes only
/// the horizontal axis of the `touch-action` walk, so an ancestor's
/// `touch-action: pan-x` outside it still keeps vertical drags from scrolling
/// the enclosing vertical scroller while horizontal drags still scroll the box.
#[test]
fn overflow_x_auto_y_hidden_keeps_vertical_walk_open_to_ancestor_pan_x() {
    let mut p = boot(
        r#"component App
  state moves = 0
  state ups = 0
  action down(e: PointerEvent)
    moves = 0
  action moved(e: PointerEvent)
    moves = moves + 1
  action up(e: PointerEvent)
    ups = ups + 1
  view
    column width=400 height=400
      scroll testId="outer" width=400 height=380
        box touch-action="pan-x" width=400 height=200
          box testId="strip" overflow-x="auto" overflow-y="hidden" width=400 height=200
            box testId="hit" pointerdown=down pointermove=moved pointerup=up width=1000 height=200
        box width=400 height=800
      text `${moves} ${ups}` testId="log" height=20
"#,
    );
    let strip = id(&p, "strip");
    let strip_node = p.host().kernel().node(strip).unwrap();
    assert_eq!(
        effective_overflow(&strip_node),
        (Overflow::Auto, Overflow::Hidden)
    );
    let hit_key = key(&p, "hit");
    let walked = walk(p.host().kernel(), hit_key);
    assert_eq!(walked, PanSet::X);
    assert_eq!(walked.kept(), PanSet::Y);
    assert_eq!(main_touch_kept(p.host().kernel(), hit_key), (false, false));

    let outer = id(&p, "outer");
    let hit = id(&p, "hit");
    let under = p.scrollers_at(200., 100.);
    assert_eq!(
        under.claims,
        PanSet::Y,
        "ancestor touch-action: pan-x must still govern Y across overflow-x: auto; overflow-y: hidden"
    );
    assert_eq!(
        p.reader_under(200., 100., 1.)[0] & 0xF,
        i32::from(PanSet::Y.bits())
    );

    let vertical = p.agent_scroll_drag(&serde_json::json!({
        "id": hit,
        "from": [200, 100],
        "scrollDrag": [0, -120],
        "ms": 100
    }));
    assert!(
        vertical
            .as_ref()
            .is_err_and(|e| e.contains("gesture owns this axis")),
        "a vertical finger drag must be refused by touch-action claims; got {vertical:?}, scroll={:?}",
        p.scroll_of(outer)
    );
    assert_eq!(p.scroll_of(outer), (0., 0.));

    let horizontal = p.agent_scroll_drag(&serde_json::json!({
        "id": hit,
        "from": [200, 100],
        "scrollDrag": [-120, 0],
        "ms": 100
    }));
    assert!(
        horizontal.is_ok(),
        "horizontal drag still scrolls the inner strip: {horizontal:?}"
    );
    assert!(p.scroll_of(strip).0 > 0.);

    p.set_pointer_kind(PointerKind::Touch);
    p.pointer_down(200., 150., 1000.).unwrap();
    p.pointer_move(200., 30., 1010.).unwrap();
    assert!(
        p.contact_position().is_some(),
        "vertical finger stays the page's past touch slop"
    );
    p.pointer_up(200., 30., 1020.).unwrap();
    settle(&mut p);
    assert_eq!(log(&p), "1 1");
}

/// Mirror and boundary cases for the per-axis walk: hidden on one axis only,
/// fitting `auto` closing its axis, the closing node's own `touch-action`,
/// `clip` passing through on main and here, directional intersection, and
/// one-sided refusal for a missing node key.
#[test]
fn walk_mirror_and_boundary_cases() {
    // Mirror of Step 1 case 2: hidden on X only (`overflow-x: hidden; overflow-y: auto`)
    // under ancestor `touch-action: pan-y` inside an outer horizontal scroller.
    let mut p = boot(
        r#"component App
  view
    box testId="outer" overflow-x="auto" overflow-y="hidden" width=400 height=400
      box width=1200 height=400
        box touch-action="pan-y" width=400 height=300
          box testId="inner" overflow-x="hidden" overflow-y="auto" width=400 height=300
            box testId="hit" width=400 height=800
"#,
    );
    let inner = id(&p, "inner");
    let outer = id(&p, "outer");
    let hit = id(&p, "hit");
    assert_eq!(
        effective_overflow(&p.host().kernel().node(inner).unwrap()),
        (Overflow::Hidden, Overflow::Auto)
    );
    assert_eq!(walk(p.host().kernel(), key(&p, "hit")), PanSet::Y);
    assert_eq!(p.scrollers_at(200., 150.).claims, PanSet::X);
    let horizontal = p.agent_scroll_drag(&serde_json::json!({
        "id": hit,
        "from": [200, 150],
        "scrollDrag": [-120, 0],
        "ms": 100
    }));
    assert!(
        horizontal
            .as_ref()
            .is_err_and(|e| e.contains("gesture owns this axis")),
        "horizontal drag must be refused by ancestor pan-y; got {horizontal:?}"
    );
    assert_eq!(p.scroll_of(outer), (0., 0.));
    let vertical = p.agent_scroll_drag(&serde_json::json!({
        "id": hit,
        "from": [200, 150],
        "scrollDrag": [0, -120],
        "ms": 100
    }));
    assert!(
        vertical.is_ok(),
        "vertical drag still scrolls inner: {vertical:?}"
    );
    assert!(p.scroll_of(inner).1 > 0.);

    // Fitting `overflow-x: auto; overflow-y: hidden` still closes X whether or
    // not content overflows, so an ancestor's `pan-y` does not block X.
    let mut fitting = boot(
        r#"component App
  view
    box overflow-x="auto" overflow-y="hidden" width=400 height=400
      box width=1200 height=400
        box touch-action="pan-y" width=400 height=300
          box testId="inner" overflow-x="auto" overflow-y="hidden" width=400 height=300
            box testId="hit" width=200 height=200
"#,
    );
    assert_eq!(
        effective_overflow(&fitting.host().kernel().node(id(&fitting, "inner")).unwrap()),
        (Overflow::Auto, Overflow::Hidden)
    );
    assert_eq!(
        walk(fitting.host().kernel(), key(&fitting, "hit")),
        PanSet::ALL
    );
    assert_eq!(fitting.scrollers_at(100., 100.).claims, PanSet::NONE);

    // `overflow-x: auto` with unset (`visible`) `overflow-y` computes to
    // `(Auto, Auto)` and closes both axes.
    let mut computed_both = boot(
        r#"component App
  view
    box touch-action="none" width=400 height=400
      box testId="both" overflow-x="auto" width=400 height=300
        box testId="hit" width=200 height=200
"#,
    );
    assert_eq!(
        effective_overflow(
            &computed_both
                .host()
                .kernel()
                .node(id(&computed_both, "both"))
                .unwrap()
        ),
        (Overflow::Auto, Overflow::Auto)
    );
    assert_eq!(
        walk(computed_both.host().kernel(), key(&computed_both, "hit")),
        PanSet::ALL
    );
    assert_eq!(computed_both.scrollers_at(100., 100.).claims, PanSet::NONE);

    // Closing node's own `touch-action` is intersected before its axis closes,
    // while the non-scrolling `hidden` axis continues to ancestors.
    let mut closing = boot(
        r#"component App
  view
    box touch-action="pan-y" width=400 height=400
      box testId="scroller" overflow-x="hidden" overflow-y="auto" touch-action="pan-x" width=400 height=300
        box testId="hit" width=400 height=600
"#,
    );
    let hit_key = key(&closing, "hit");
    assert_eq!(walk(closing.host().kernel(), hit_key), PanSet::NONE);
    assert_eq!(closing.scrollers_at(100., 100.).claims, PanSet::ALL);

    let closing_only = boot(
        r#"component App
  view
    box width=400 height=400
      box overflow="scroll" touch-action="pan-right pan-up" width=400 height=300
        box testId="hit" width=600 height=600
"#,
    );
    assert_eq!(
        walk(closing_only.host().kernel(), key(&closing_only, "hit")),
        PanSet::RIGHT.union(PanSet::UP)
    );

    // `overflow: clip` is not a scroll container and passes through on both
    // `origin/main`'s walk and the new per-axis walk.
    let mut clipped = boot(
        r#"component App
  view
    scroll width=400 height=400
      box touch-action="none" width=400 height=200
        box testId="clip" overflow="clip" width=400 height=200
          box testId="hit" width=400 height=200
      box width=400 height=800
"#,
    );
    assert_eq!(
        effective_overflow(&clipped.host().kernel().node(id(&clipped, "clip")).unwrap()),
        (Overflow::Clip, Overflow::Clip)
    );
    let hit_key = key(&clipped, "hit");
    assert_eq!(walk(clipped.host().kernel(), hit_key), PanSet::NONE);
    assert_eq!(
        main_touch_kept(clipped.host().kernel(), hit_key),
        (true, true)
    );
    assert_eq!(clipped.scrollers_at(100., 100.).claims, PanSet::ALL);

    // `overflow: hidden` with `touch-action: auto` everywhere refuses neither axis.
    let mut hidden_auto = boot(
        r#"component App
  view
    scroll width=400 height=400
      box testId="hidden" overflow="hidden" width=400 height=200
        box testId="hit" width=400 height=200
      box width=400 height=800
"#,
    );
    assert_eq!(
        effective_overflow(
            &hidden_auto
                .host()
                .kernel()
                .node(id(&hidden_auto, "hidden"))
                .unwrap()
        ),
        (Overflow::Hidden, Overflow::Hidden)
    );
    assert_eq!(
        walk(hidden_auto.host().kernel(), key(&hidden_auto, "hit")),
        PanSet::ALL
    );
    assert_eq!(hidden_auto.scrollers_at(100., 100.).claims, PanSet::NONE);
    assert_eq!(hidden_auto.reader_under(100., 100., 1.)[0] & 0xF, 0);

    // Directional intersection along open axes carries all four direction bits
    // through `scrollers_at` and `reader_under` (`pan-left` inside `pan-right`
    // intersects to `NONE`, claiming `ALL`).
    let mut directional = boot(
        r#"component App
  view
    box overflow="scroll" width=400 height=400
      box touch-action="pan-x pan-up" width=400 height=100
        box testId="partial" touch-action="pan-right pan-y" width=400 height=100
      box testId="single" touch-action="pan-right" width=400 height=100
      box touch-action="pan-right" width=400 height=100
        box testId="cancel" touch-action="pan-left" width=400 height=100
      box touch-action="pan-down" width=400 height=100
        box testId="cancel-y" touch-action="pan-up" width=400 height=100
"#,
    );
    let partial = walk(directional.host().kernel(), key(&directional, "partial"));
    assert_eq!(partial, PanSet::RIGHT.union(PanSet::UP));
    assert_eq!(
        directional.scrollers_at(200., 50.).claims,
        PanSet::LEFT.union(PanSet::DOWN)
    );
    assert_eq!(
        directional.reader_under(200., 50., 1.)[0] & 0xF,
        i32::from(PanSet::LEFT.union(PanSet::DOWN).bits())
    );
    assert_eq!(
        walk(directional.host().kernel(), key(&directional, "single")),
        PanSet::RIGHT
    );
    assert_eq!(
        directional.scrollers_at(200., 150.).claims,
        PanSet::LEFT.union(PanSet::Y)
    );
    assert_eq!(
        directional.reader_under(200., 150., 1.)[0] & 0xF,
        i32::from(PanSet::LEFT.union(PanSet::Y).bits())
    );
    let cancel = walk(directional.host().kernel(), key(&directional, "cancel"));
    assert_eq!(cancel, PanSet::NONE);
    assert_eq!(directional.scrollers_at(200., 250.).claims, PanSet::ALL);
    assert_eq!(
        directional.reader_under(200., 250., 1.)[0] & 0xF,
        i32::from(PanSet::ALL.bits())
    );
    let cancel_y = walk(directional.host().kernel(), key(&directional, "cancel-y"));
    assert_eq!(cancel_y, PanSet::NONE);
    assert_eq!(directional.scrollers_at(200., 350.).claims, PanSet::ALL);
    assert_eq!(
        directional.reader_under(200., 350., 1.)[0] & 0xF,
        i32::from(PanSet::ALL.bits())
    );

    // One-sided: a missing/destroyed NodeKey keeps every direction for the page.
    let mut kernel = Kernel::with_monospace();
    kernel
        .apply(
            0,
            1,
            &[
                Op::CreateView {
                    id: 1,
                    node_type: NodeType::View,
                },
                Op::AttachRoot { id: 1 },
            ],
        )
        .unwrap();
    let stale = kernel.node(1).unwrap().key;
    kernel.apply(0, 2, &[Op::DestroyView { id: 1 }]).unwrap();
    let missing = walk(&kernel, stale);
    assert_eq!(missing, PanSet::NONE);
    assert_eq!(missing.kept(), PanSet::ALL);
}

#[test]
fn all_34_authored_touch_actions_match_table_and_main_gives() {
    const L: PanSet = PanSet::LEFT;
    const R: PanSet = PanSet::RIGHT;
    const U: PanSet = PanSet::UP;
    const D: PanSet = PanSet::DOWN;
    const X: PanSet = PanSet::X;
    const Y: PanSet = PanSet::Y;
    const ALL: PanSet = PanSet::ALL;
    const NONE: PanSet = PanSet::NONE;

    assert_eq!(NONE.0, 0);
    assert_eq!(L.0, 1);
    assert_eq!(R.0, 2);
    assert_eq!(U.0, 4);
    assert_eq!(D.0, 8);
    assert_eq!(X.0, 3);
    assert_eq!(Y.0, 12);
    assert_eq!(ALL.0, 15);

    let table: [(TouchAction, PanSet); 34] = [
        (TouchAction::Auto, ALL),
        (TouchAction::None, NONE),
        (TouchAction::PanX, X),
        (TouchAction::PanY, Y),
        (TouchAction::PanLeft, L),
        (TouchAction::PanRight, R),
        (TouchAction::PanUp, U),
        (TouchAction::PanDown, D),
        (TouchAction::PanLeftPanY, L.union(Y)),
        (TouchAction::PanRightPanY, R.union(Y)),
        (TouchAction::PanXPanUp, X.union(U)),
        (TouchAction::PanXPanDown, X.union(D)),
        (TouchAction::Manipulation, ALL),
        (TouchAction::PanXPanY, ALL),
        (TouchAction::PanLeftPanUp, L.union(U)),
        (TouchAction::PanLeftPanDown, L.union(D)),
        (TouchAction::PanRightPanUp, R.union(U)),
        (TouchAction::PanRightPanDown, R.union(D)),
        (TouchAction::PinchZoom, NONE),
        (TouchAction::PanYPinchZoom, Y),
        (TouchAction::PanUpPinchZoom, U),
        (TouchAction::PanDownPinchZoom, D),
        (TouchAction::PanXPinchZoom, X),
        (TouchAction::PanXPanYPinchZoom, ALL),
        (TouchAction::PanXPanUpPinchZoom, X.union(U)),
        (TouchAction::PanXPanDownPinchZoom, X.union(D)),
        (TouchAction::PanLeftPinchZoom, L),
        (TouchAction::PanLeftPanYPinchZoom, L.union(Y)),
        (TouchAction::PanLeftPanUpPinchZoom, L.union(U)),
        (TouchAction::PanLeftPanDownPinchZoom, L.union(D)),
        (TouchAction::PanRightPinchZoom, R),
        (TouchAction::PanRightPanYPinchZoom, R.union(Y)),
        (TouchAction::PanRightPanUpPinchZoom, R.union(U)),
        (TouchAction::PanRightPanDownPinchZoom, R.union(D)),
    ];

    assert_eq!(table.len(), TouchAction::ALL.len());
    let seen: BTreeSet<u8> = table.iter().map(|(a, _)| *a as u8).collect();
    let expected_all: BTreeSet<u8> = TouchAction::ALL.iter().map(|a| *a as u8).collect();
    assert_eq!(seen, expected_all, "table must list every TouchAction once");

    for (action, expected) in table {
        let actual = gives(action);
        assert_eq!(actual, expected, "gives({})", action.name());
        let ref_axes = main_gives(action);
        assert_eq!(
            (actual.intersects(PanSet::X), actual.intersects(PanSet::Y)),
            ref_axes,
            "axis projection for {}",
            action.name()
        );
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn range(&mut self, bound: usize) -> usize {
        (self.next() as usize) % bound
    }
}

#[derive(Clone, Copy)]
struct NodeSpec {
    node_type: NodeType,
    textarea: bool,
    overflow_x: Option<Overflow>,
    overflow_y: Option<Overflow>,
    touch_action: TouchAction,
}

fn build_chain(specs: &[NodeSpec]) -> (Kernel, NodeKey) {
    let mut kernel = Kernel::with_monospace();
    let mut ops = Vec::with_capacity(specs.len() * 3 + 1);
    for (i, spec) in specs.iter().enumerate() {
        let id = (i + 1) as ViewId;
        ops.push(Op::CreateView {
            id,
            node_type: spec.node_type,
        });
        if spec.textarea {
            ops.push(Op::SetProp {
                id,
                prop: PropId::SemanticTag,
                value: PropValue::Str("textarea".into()),
            });
        }
        let patch = StyleProps::default().with_rows(|patch| {
            patch.touch_action = spec.touch_action;
            patch.mask.set(StyleId::TouchAction);
            if let Some(ox) = spec.overflow_x {
                patch.overflow_x = ox;
                patch.mask.set(StyleId::OverflowX);
            }
            if let Some(oy) = spec.overflow_y {
                patch.overflow_y = oy;
                patch.mask.set(StyleId::OverflowY);
            }
        });
        ops.push(Op::SetStyle {
            id,
            patch: Box::new(patch),
        });
    }
    for i in 0..specs.len().saturating_sub(1) {
        ops.push(Op::SetChildren {
            id: (i + 1) as ViewId,
            children: vec![(i + 2) as ViewId],
        });
    }
    ops.push(Op::AttachRoot { id: 1 });
    kernel.apply(0, 1, &ops).unwrap();
    let leaf_key = kernel.node(specs.len() as ViewId).unwrap().key;
    (kernel, leaf_key)
}

/// Independent specification oracle for LLP 1057.001 §1 rule 2 over a
/// leaf-to-root path of `(effective_overflow, touch_action)` pairs: intersects
/// `gives(action)` along each axis's inclusive prefix ending at the first node
/// whose effective overflow on that axis is `auto` or `scroll`.
fn expected_pan_set(path: &[((Overflow, Overflow), TouchAction)]) -> PanSet {
    let x_end = path
        .iter()
        .position(|&((ox, _), _)| scrolls(ox))
        .map_or(path.len(), |i| i + 1);
    let y_end = path
        .iter()
        .position(|&((_, oy), _)| scrolls(oy))
        .map_or(path.len(), |i| i + 1);
    let allowed_x = path[..x_end]
        .iter()
        .fold(PanSet::X, |acc, &(_, a)| acc.intersect(gives(a)));
    let allowed_y = path[..y_end]
        .iter()
        .fold(PanSet::Y, |acc, &(_, a)| acc.intersect(gives(a)));
    allowed_x.union(allowed_y)
}

#[test]
fn walk_differential_against_oracle_on_random_trees() {
    const OVERFLOWS: [Option<Overflow>; 6] = [
        None,
        Some(Overflow::Visible),
        Some(Overflow::Hidden),
        Some(Overflow::Scroll),
        Some(Overflow::Auto),
        Some(Overflow::Clip),
    ];

    let mut rng = Rng(0x2414_D1FF_5EED_A11Eu64);
    let mut agreements = 0usize;
    let mut opposite_dir_cancellations = 0usize;
    let mut shape1_diffs = 0usize;
    let mut shape2_diffs = 0usize;

    for case in 0..4000 {
        let depth = 1 + rng.range(8);
        let mut specs = Vec::with_capacity(depth);
        for level in 0..depth {
            let leaf = level + 1 == depth;
            let (node_type, textarea) = match rng.range(10) {
                0 => (NodeType::ScrollView, false),
                1 => (NodeType::List, false),
                2 if leaf => (NodeType::TextInput, false),
                3 if leaf => (NodeType::TextInput, true),
                _ => (NodeType::View, false),
            };
            // Bias toward `Auto` so walks frequently reach deeper ancestors.
            let touch_action = if rng.range(3) == 0 {
                TouchAction::Auto
            } else {
                TouchAction::ALL[rng.range(TouchAction::ALL.len())]
            };
            specs.push(NodeSpec {
                node_type,
                textarea,
                overflow_x: OVERFLOWS[rng.range(OVERFLOWS.len())],
                overflow_y: OVERFLOWS[rng.range(OVERFLOWS.len())],
                touch_action,
            });
        }

        let (kernel, leaf_key) = build_chain(&specs);
        let got_allowed = walk(&kernel, leaf_key);
        let got_full_axis_kept = (
            !got_allowed.intersects(PanSet::X),
            !got_allowed.intersects(PanSet::Y),
        );
        let reference = main_touch_kept(&kernel, leaf_key);

        // Walk path leaf-to-root, recording effective overflow and touch-action.
        let mut path = Vec::with_capacity(depth);
        let mut at = kernel.node_by_key(leaf_key);
        while let Some(node) = at {
            path.push((effective_overflow(&node), node.style.touch_action));
            at = node.parent.and_then(|id| kernel.node(id));
        }

        // Exact four-direction per-axis inclusive ancestor intersection.
        assert_eq!(
            got_allowed,
            expected_pan_set(&path),
            "case {case}: four-direction walk disagreed with oracle: path={path:?}"
        );

        // Monotonicity: any whole axis `origin/main` kept is still kept here.
        assert!(
            (!reference.0 || got_full_axis_kept.0) && (!reference.1 || got_full_axis_kept.1),
            "case {case}: monotonicity violated: got={got_allowed:?} ref={reference:?} path={path:?}"
        );

        if got_full_axis_kept == reference {
            agreements += 1;
            continue;
        }
        let main_stop = path.iter().position(|&((ox, oy), _)| {
            !matches!(ox, Overflow::Visible | Overflow::Clip)
                || !matches!(oy, Overflow::Visible | Overflow::Clip)
        });
        let prefix_len = main_stop.map_or(path.len(), |i| i + 1);
        for (axis_idx, (got_axis, ref_axis)) in [
            (got_full_axis_kept.0, reference.0),
            (got_full_axis_kept.1, reference.1),
        ]
        .into_iter()
        .enumerate()
        {
            if got_axis == ref_axis {
                continue;
            }
            let axis_end = path
                .iter()
                .position(|&((ox, oy), _)| scrolls(if axis_idx == 0 { ox } else { oy }))
                .map_or(path.len(), |i| i + 1);
            let axis_mask = if axis_idx == 0 { PanSet::X } else { PanSet::Y };
            let prefix_cancelled = !path[..prefix_len]
                .iter()
                .fold(axis_mask, |acc, &(_, a)| acc.intersect(gives(a)))
                .intersects(axis_mask);
            if prefix_cancelled {
                opposite_dir_cancellations += 1;
                continue;
            }
            assert!(
                axis_end > prefix_len,
                "case {case}: axis {axis_idx} did not continue past main_stop={main_stop:?}: path={path:?}"
            );
            let stop_overflow = main_stop.map(|i| path[i].0);
            match stop_overflow {
                Some((Overflow::Hidden, Overflow::Hidden)) => shape1_diffs += 1,
                Some((ox, oy))
                    if (axis_idx == 1 && scrolls(ox) && oy == Overflow::Hidden)
                        || (axis_idx == 0 && ox == Overflow::Hidden && scrolls(oy)) =>
                {
                    shape2_diffs += 1;
                }
                other => panic!(
                    "case {case}: unclassified walk diff on axis {axis_idx} (main_stop={main_stop:?}, stop_overflow={other:?}): got={got_allowed:?} ref={reference:?} path={path:?}"
                ),
            }
        }
    }

    assert!(agreements > 0, "expected agreements");
    assert!(
        opposite_dir_cancellations > 0,
        "expected opposite-direction intersections (e.g. pan-left inside pan-right)"
    );
    assert!(shape1_diffs > 0, "expected hidden-box walk continuation");
    assert!(
        shape2_diffs > 0,
        "expected single-axis auto/hidden walk continuation"
    );
}

#[test]
fn directional_touch_action_gates_signed_deltas_once_at_slop_crossing() {
    // Pointer Events physical directions: pan-left allows dx>0, pan-right allows dx<0,
    // pan-up allows dy>0, pan-down allows dy<0. A forbidden direction keeps the contact
    // for the page; a permitted direction lets the platform scroll take it; reversing
    // mid-drag after crossing slop keeps the initial verdict.
    let cases: &[(&str, (f32, f32), bool)] = &[
        ("pan-right pan-y", (80., 0.), true), // dx>0 = pan-left (forbidden -> kept)
        ("pan-right pan-y", (-80., 0.), false), // dx<0 = pan-right (permitted -> scrolls)
        ("pan-left pan-y", (-80., 0.), true), // dx<0 = pan-right (forbidden -> kept)
        ("pan-left pan-y", (80., 0.), false), // dx>0 = pan-left (permitted -> scrolls)
        ("pan-x pan-up", (0., -80.), true),   // dy<0 = pan-down (forbidden -> kept)
        ("pan-x pan-up", (0., 80.), false),   // dy>0 = pan-up (permitted -> scrolls)
        ("pan-x pan-down", (0., 80.), true),  // dy>0 = pan-up (forbidden -> kept)
        ("pan-x pan-down", (0., -80.), false), // dy<0 = pan-down (permitted -> scrolls)
    ];
    for &(action, (dx, dy), kept) in cases {
        let mut p = boot(&format!(
            r#"component App
  view
    column width=400 height=400
      box touch-action="{action}" width=400 height=400
"#
        ));
        p.set_pointer_kind(PointerKind::Touch);
        p.pointer_down(200., 200., 1.).unwrap();
        p.pointer_move(200. + dx, 200. + dy, 2.).unwrap();
        assert_eq!(
            p.contact_position().is_some(),
            kept,
            "{action} delta ({dx}, {dy})"
        );
        if kept {
            // Reversing past the origin mid-drag does not revoke ownership.
            p.pointer_move(200. - dx, 200. - dy, 3.).unwrap();
            assert!(
                p.contact_position().is_some(),
                "{action} reversed ({dx}, {dy})"
            );
        }
    }
}

#[test]
fn directional_touch_action_is_physical_in_rtl_and_gates_nested_scrollers_and_mixed_yields() {
    use crate::presenter::scrollers::UNDER_YIELD_SHIFT;

    // Physical directions do not mirror in RTL: `pan-right` allows finger-left (dx < 0)
    // and keeps finger-right (dx > 0) for Exact.
    let mut rtl = boot(
        r#"component App
  view
    scroll testId="strip" direction="rtl" overflow-x="auto" overflow-y="hidden" width=400 height=120
      row width=1000 height=120 flex-shrink=0
        box testId="card" touch-action="pan-right pan-y" width=1000 height=120 flex-shrink=0
"#,
    );
    let strip = id(&rtl, "strip");
    let card = id(&rtl, "card");
    assert_eq!(rtl.scrollers_at(200., 60.).claims, PanSet::LEFT);
    assert_eq!(
        rtl.reader_under(200., 60., 1.)[0],
        i32::from(PanSet::LEFT.bits()) | (i32::from(PanSet::LEFT.bits()) << UNDER_YIELD_SHIFT)
    );
    // Finger right (dx > 0 = pan-left, forbidden) is refused by agent_scroll_drag.
    assert!(rtl
        .agent_scroll_drag(&serde_json::json!({
            "id": card, "from": [200, 60], "scrollDrag": [100, 0], "ms": 100
        }))
        .unwrap_err()
        .contains("gesture owns this axis"));
    // Scroll first into negative RTL range via scroll_to so dx < 0 (finger left = pan-right) moves toward 0.
    rtl.scroll_to(strip, (-200., 0.)).unwrap();
    settle(&mut rtl);
    assert!(rtl
        .agent_scroll_drag(&serde_json::json!({
            "id": card, "from": [200, 60], "scrollDrag": [-100, 0], "ms": 100
        }))
        .is_ok());
    assert!(rtl.scroll_of(strip).0 > -200.);

    // Nested horizontal+vertical scrollers with directional `touch-action`: inner `pan-left pan-y`
    // permits finger-right (dx > 0) and vertical scrolling while keeping finger-left (dx < 0).
    let mut nested = boot(
        r#"component App
  view
    scroll testId="outer" overflow-x="auto" overflow-y="auto" width=400 height=400
      column width=1000 height=1000
        box testId="inner" touch-action="pan-left pan-y" width=1000 height=400
"#,
    );
    let outer = id(&nested, "outer");
    let inner = id(&nested, "inner");
    nested.scroll_to(outer, (200., 200.)).unwrap();
    settle(&mut nested);
    assert_eq!(nested.scrollers_at(200., 100.).claims, PanSet::RIGHT);
    assert!(nested
        .agent_scroll_drag(&serde_json::json!({
            "id": inner, "from": [200, 100], "scrollDrag": [-80, 0], "ms": 100
        }))
        .unwrap_err()
        .contains("gesture owns this axis"));
    assert!(nested
        .agent_scroll_drag(&serde_json::json!({
            "id": inner, "from": [200, 100], "scrollDrag": [80, 0], "ms": 100
        }))
        .is_ok());
    assert!(nested.scroll_of(outer).0 < 200.);
    assert!(nested
        .agent_scroll_drag(&serde_json::json!({
            "id": inner, "from": [200, 100], "scrollDrag": [0, -80], "ms": 100
        }))
        .is_ok());
    assert!(nested.scroll_of(outer).1 > 200.);

    // Mixed hard + soft on the same axis: exclusive `swipe-follow="left"` with
    // `touch-action="pan-left pan-y"` (hard RIGHT) inside an ancestor `pan` with
    // `touch-action="pan-y"` (soft X) claims both X directions while marking only LEFT yieldable.
    let mut mixed = boot(
        r#"component App
  state n = 0
  action drag(x: number, y: number)
    n = n + x
  action archive
    n = n + 1
  view
    column pan=drag touch-action="pan-y" width=400 height=400
      column swipe=archive swipe-follow="left" touch-action="pan-left pan-y" width=400 height=120
        test-view width=400 height=120
"#,
    );
    let under = mixed.scrollers_at(200., 60.);
    assert_eq!(under.claims, PanSet::X);
    assert_eq!(under.hard_claims, PanSet::RIGHT);
    assert_eq!(
        mixed.reader_under(200., 60., 1.)[0],
        i32::from(PanSet::X.bits()) | (i32::from(PanSet::LEFT.bits()) << UNDER_YIELD_SHIFT)
    );
}
