//! Whether the Canvas recorder gives a node a layer and its reader can play
//! these properties of it as CSS does ([`playable`]).

use super::node_u64;
use exact_kernel::svg::Paint;
use exact_kernel::{Dimension, NodeType};
use exact_motion::Property;

/// Whether the reader can show these animated properties of `n` as CSS
/// does: a box's transform and opacity; an SVG element's opacity; a filled
/// circle's radius as a scale about its centre.
pub(super) fn playable(
    kernel: &exact_kernel::Kernel,
    engine: &exact_motion::Engine,
    n: &exact_kernel::NodeRef<'_>,
    props: &[Property],
) -> bool {
    // What the host paints over the node's own (a press, a look: LLP 1061 D7,
    // LLP 1121 D8; a symbol's effect: LLP 1077 D12) is composed where the
    // engine samples, so it stays there.
    if (props.iter()).any(|p| {
        crate::host::press::paints_over(n, *p) || crate::paint::symbol_effect::composes(n, *p)
    }) {
        return false;
    }
    // A paragraph draws its runs (`paint/inline_opacity.rs`).
    if n.is_inline_run()
        || exact_kernel::svg::in_blended_scene(kernel, n)
        || layerless(kernel, engine, n)
    {
        return false;
    }
    if props.contains(&Property::Opacity) && in_header(kernel, n) {
        return false;
    }
    let s = n.style;
    let svg = n.node_type.is_svg_element();
    let served = |p: &Paint| matches!(p, Paint::Url(..));
    let turns = props
        .iter()
        .any(|p| matches!(p, Property::Translate | Property::Scale | Property::Rotate));
    if (!svg || turns) && exact_kernel::motion::rotation_needs_sampling(s)
        || !svg && s.translate_z != 0.0
    {
        return false;
    }
    if svg {
        // The scene keeps an animated element's transform in parts about its
        // origin; a non-scaling stroke would scale, a clip or effect would not
        // move, and a blend reads the backdrop, which a layer does not hold.
        let moves = props
            .iter()
            .any(|p| matches!(p, Property::Cx | Property::Cy));
        if !s.filter.is_none()
            || s.mix_blend_mode != exact_kernel::MixBlendMode::Normal
            || s.rare.svg_mask.url().is_some()
            || s.rare.clip_path.url().is_some()
            || s.rare.clip_path.has_path()
            || served(&s.fill)
            || served(&s.stroke)
            || (turns && s.vector_effect == exact_kernel::VectorEffect::NonScalingStroke)
        {
            return false;
        }
        let point = |d: Dimension| matches!(d, Dimension::Points(_));
        // A circle's centre is a translation of its drawing, when its centre
        // is a length; not with a turn (two pivots).
        if moves
            && (n.node_type != NodeType::SvgCircle
                || turns
                || !point(s.cx.clone())
                || !point(s.cy.clone()))
        {
            return false;
        }
        // A radius scales the whole drawing: a fill alone. A dash offset is one
        // stroked path's phase; the two in one layer would scale the dash.
        if props.contains(&Property::R) {
            return n.node_type == NodeType::SvgCircle
                && !turns
                && matches!(s.stroke, Paint::None)
                && !props.contains(&Property::StrokeDashoffset)
                && matches!(s.r, Dimension::Points(r) if r > 0.0);
        }
        if props.contains(&Property::StrokeDashoffset) {
            return !turns && n.node_type.is_svg_shape() && !matches!(s.stroke, Paint::None);
        }
        return true;
    }
    !props.contains(&Property::R)
}

/// Whether a box around `n` draws it where the Canvas recorder opens no
/// reader layer: a canvas, whose surface may place its children or
/// composite them into its texture (LLP 1014 D2, D5), as only the loaded
/// surface says; one turned or moved in depth (`rotate` about another axis
/// than z, `translate` in z), which the painter projects as one plane
/// (`paint/space.rs`); or one with a `filter`, which the painter may run on
/// the CPU into a picture (`paint/box_filter.rs`). The reader runs a filter
/// only from Android 12 and within a size budget (`canvas/filter.rs`), which
/// only the paint settles. So does, while it runs, a transition that does
/// either to a box around `n`, or that turns `n` itself ([`awaited`]).
fn layerless(
    kernel: &exact_kernel::Kernel,
    engine: &exact_motion::Engine,
    n: &exact_kernel::NodeRef<'_>,
) -> bool {
    ancestors(kernel, n).any(|a| {
        a.node_type == NodeType::Canvas
            || exact_kernel::motion::rotation_needs_sampling(a.style)
            || a.style.translate_z != 0.0
            || !a.style.filter.is_none()
    }) || awaited(kernel, engine, n).next().is_some()
}

/// The transitions, by box and property, that draw `n` where the recorder
/// opens no layer while they run ([`layerless`]): a `filter`'s on a box
/// around it (LLP 1003.002 D8: one to `none` keeps the picture until it
/// ends; `n`'s own is drawn in its layer), and a `rotate`'s that turns `n`
/// or a box around it about another axis than z on its way (the painter
/// projects by the presented axis).
pub(super) fn awaited<'k>(
    kernel: &'k exact_kernel::Kernel,
    engine: &'k exact_motion::Engine,
    n: &exact_kernel::NodeRef<'k>,
) -> impl Iterator<Item = (u64, Property)> + 'k {
    let turns = |a: u64| {
        (engine.transition_ends(a, Property::Rotate))
            .is_some_and(|t| !exact_motion::rotation::planar(t.from, t.to))
    };
    let own = node_u64(n.key);
    let around = ancestors(kernel, n).flat_map(move |a| {
        let a = node_u64(a.key);
        [
            (engine.is_active(a, Property::Filter), Property::Filter),
            (turns(a), Property::Rotate),
        ]
        .into_iter()
        .filter_map(move |(runs, p)| runs.then_some((a, p)))
    });
    (turns(own).then_some((own, Property::Rotate)).into_iter()).chain(around)
}

/// Whether an element is inside a `<header>` (LLP 1075.003 §9.10): a projected
/// top app bar paints its heading and subtitle at their sampled opacity, so
/// transitions and keyframes inside `<header>` stay sampled rather than
/// lowering to a page layer the bar hides.
fn in_header(kernel: &exact_kernel::Kernel, n: &exact_kernel::NodeRef<'_>) -> bool {
    ancestors(kernel, n).any(|a| a.props.str(exact_kernel::PropId::SemanticTag) == Some("header"))
}

/// `n`'s ancestors, nearest first.
pub(super) fn ancestors<'k>(
    kernel: &'k exact_kernel::Kernel,
    n: &exact_kernel::NodeRef<'k>,
) -> impl Iterator<Item = exact_kernel::NodeRef<'k>> + 'k {
    std::iter::successors(n.parent.and_then(|p| kernel.node(p)), move |a| {
        a.parent.and_then(|p| kernel.node(p))
    })
}
