//! `Kernel::hold_in_place`: a route a commit shows in place of another waits for its block (LLP 1123, "A route in
//! place of another").
use super::super::owner::tests::{children, create};
use super::*;
use crate::id::Offer;
use crate::kernel::{BlockAxis, HostBlock};
use crate::txn::CommitReceipt;
use crate::wire::Op;

/// 1 the navigation root, 2 its stack's root route (the list), 3 the route above it (the detail), 4 a box in 3;
/// the stack showing its detail in place.
fn stack() -> Kernel {
    let mut k = Kernel::with_monospace();
    let mut ops = create(1..=4);
    ops.extend([route(2), route(3)]);
    ops.extend([children(1, &[2, 3]), children(3, &[4])]);
    ops.push(Op::AttachRoot { id: 1 });
    k.apply(1, 0, &ops).unwrap();
    assert!(!k.set_stack_in_place(2, true).unwrap());
    k
}

fn route(id: ViewId) -> Op {
    Op::SetProp {
        id,
        prop: PropId::NavigationKey,
        value: id.to_string().as_str().into(),
    }
}

/// A commit that puts `detail` (made anew, with a box `inner` in it) above the list in 3's place, or above 3.
fn commit(k: &mut Kernel, stack: &[ViewId], detail: ViewId, inner: ViewId) -> CommitReceipt {
    let mut ops = create([detail, inner]);
    ops.extend([
        route(detail),
        children(detail, &[inner]),
        children(1, stack),
    ]);
    k.apply(1, 1, &ops).unwrap()
}

fn hold(k: &mut Kernel, receipt: &CommitReceipt) -> Vec<ViewId> {
    k.hold_in_place(&receipt.created)
}

fn block() -> Option<HostBlock> {
    Some(HostBlock {
        tactic: Default::default(),
        width: BlockAxis::Is(500.0),
        height: BlockAxis::Is(700.0),
    })
}

/// The route a commit shows in place of the detail waits, its subtree with it, and its first block ends the wait: the
/// layout after the block lays it out, and the next commit holds nothing more.
#[test]
fn a_route_in_place_of_another_waits_for_its_first_block() {
    let mut k = stack();
    let receipt = commit(&mut k, &[2, 5], 5, 6);
    assert_eq!(hold(&mut k, &receipt), vec![5]);
    assert!(k.inside_pending(5) && k.inside_pending(6));
    assert!(!k.inside_pending(2));
    k.compute_layout(1, Offer::definite(800.0, 700.0)).unwrap();
    assert!(k.laid_out_frame(k.node(6).unwrap().key).is_none());
    k.set_host_block(5, block()).unwrap();
    assert!(!k.inside_pending(6));
    k.compute_layout(1, Offer::definite(800.0, 700.0)).unwrap();
    assert!(k.laid_out_frame(k.node(6).unwrap().key).is_some());
    let next = commit(&mut k, &[2, 5, 7], 7, 8);
    assert!(
        hold(&mut k, &next).is_empty(),
        "a route pushed above the detail is no route in place"
    );
}

/// Nothing waits in a stack that does not show its detail in place (a collapsed split,
/// where the detail arrives as a push), or for a route that has its block already.
#[test]
fn only_a_route_shown_in_place_without_a_block_waits() {
    let mut collapsed = stack();
    assert!(!collapsed.set_stack_in_place(2, false).unwrap());
    let receipt = commit(&mut collapsed, &[2, 5], 5, 6);
    assert!(hold(&mut collapsed, &receipt).is_empty());

    let mut kept = stack();
    kept.set_host_block(3, block()).unwrap();
    let receipt = kept.apply(1, 1, &[children(1, &[2, 3])]).unwrap();
    assert!(
        hold(&mut kept, &receipt).is_empty(),
        "3 was made by an earlier commit"
    );
}

/// A route that waits keeps waiting through the commits that change its stack while it stays in the stack's column: one
/// that pushes a route above it, whose view the platform loads alone, and the pop of that route, as the platform places
/// the route it shows. Its wait ends with its block, or in flow once a commit takes it out of the column (its stack's
/// root gone), since its host will place it no more.
#[test]
fn a_wait_lasts_while_its_route_stays_in_the_column() {
    let mut k = stack();
    let receipt = commit(&mut k, &[2, 5], 5, 6);
    assert_eq!(hold(&mut k, &receipt), vec![5]);
    let pushed = commit(&mut k, &[2, 5, 7], 7, 8);
    assert!(
        hold(&mut k, &pushed).is_empty(),
        "7 is pushed, not in place"
    );
    assert!(k.inside_pending(6), "under the top, 5 waits for a pop");
    let popped = k.apply(1, 2, &[children(1, &[2, 5])]).unwrap();
    assert!(hold(&mut k, &popped).is_empty());
    assert!(
        k.inside_pending(6),
        "the pop's platform placement gives 5 its block"
    );
    k.compute_layout(1, Offer::definite(800.0, 700.0)).unwrap();
    assert!(k.laid_out_frame(k.node(6).unwrap().key).is_none());
    k.set_host_block(5, block()).unwrap();
    k.compute_layout(1, Offer::definite(800.0, 700.0)).unwrap();
    assert!(k.laid_out_frame(k.node(6).unwrap().key).is_some());

    let mut k = stack();
    let receipt = commit(&mut k, &[2, 5], 5, 6);
    assert_eq!(hold(&mut k, &receipt), vec![5]);
    let rootless = k.apply(1, 2, &[children(1, &[5])]).unwrap();
    hold(&mut k, &rootless);
    assert!(
        !k.inside_pending(6),
        "no stack shown in place holds 5 any more"
    );
}

/// A route that waits in place and that a commit puts above a route presented over its stack is that presentation's
/// now: it waits on for its block, as a presented owner does, and is never laid out in flow.
#[test]
fn a_wait_a_presentation_takes_over_lasts_until_the_block() {
    let mut k = stack();
    let receipt = commit(&mut k, &[2, 5], 5, 6);
    assert_eq!(hold(&mut k, &receipt), vec![5]);
    let mut ops = create([9]);
    ops.extend([route(9), presented(9), children(1, &[2, 9, 5])]);
    let receipt = k.apply(1, 2, &ops).unwrap();
    assert!(hold(&mut k, &receipt).is_empty());
    assert!(k.inside_pending(6), "5 waits for the presentation's block");
    assert!(
        !k.set_stack_in_place(2, false).unwrap(),
        "the in-place stack holds 5 no more"
    );
    assert!(k.inside_pending(6));
    k.set_host_block(5, block()).unwrap();
    k.compute_layout(1, Offer::definite(800.0, 700.0)).unwrap();
    assert!(k.laid_out_frame(k.node(6).unwrap().key).is_some());
}

/// A stack said off while its route waits (a split whose columns move, which could not place the route) ends the wait,
/// and the call says so, since the next layout must lay the route out.
#[test]
fn a_stack_said_off_ends_its_wait() {
    let mut k = stack();
    let receipt = commit(&mut k, &[2, 5], 5, 6);
    assert_eq!(hold(&mut k, &receipt), vec![5]);
    assert!(k.set_stack_in_place(2, false).unwrap());
    assert!(!k.inside_pending(6));
    k.compute_layout(1, Offer::definite(800.0, 700.0)).unwrap();
    assert!(k.laid_out_frame(k.node(6).unwrap().key).is_some());
    assert!(
        !k.set_stack_in_place(2, false).unwrap(),
        "nothing waits any more"
    );
}

/// A commit that makes the detail and a route above it (a deep link to the detail's own page) holds both: the split
/// places the top without a transition, and the detail only as a pop shows it. A route presented over the column is no
/// part of it, so under a new sheet only the new detail waits.
#[test]
fn each_route_of_a_column_made_with_its_base_waits() {
    let mut k = stack();
    let mut ops = create([5, 6]);
    ops.extend([route(5), route(6), children(1, &[2, 5, 6])]);
    let receipt = k.apply(1, 1, &ops).unwrap();
    assert_eq!(hold(&mut k, &receipt), vec![5, 6]);
    assert!(k.set_stack_in_place(2, false).unwrap());
    assert!(
        !k.inside_pending(5) && !k.inside_pending(6),
        "a stack told off releases its whole column"
    );

    let mut k = stack();
    let mut ops = create([5, 7]);
    let modal = Op::SetProp {
        id: 7,
        prop: PropId::NavigationPresentation,
        value: "modal".into(),
    };
    ops.extend([route(5), route(7), modal, children(1, &[2, 5, 7])]);
    let receipt = k.apply(1, 1, &ops).unwrap();
    assert_eq!(hold(&mut k, &receipt), vec![5]);
}

/// A route a commit presents (a sheet) waits for the block its host presents it in, with its subtree, and is laid out
/// once that block comes; a route the same commit pushes above it in its column waits too, until the platform shows it.
/// A later commit that changes its stack leaves it waiting: a presented route is never laid out in flow.
#[test]
fn a_presented_route_waits_for_its_block_and_never_lies_in_flow() {
    let mut k = stack();
    let mut ops = create([5, 6, 7]);
    ops.extend([
        route(5),
        presented(5),
        children(5, &[6]),
        route(7),
        children(1, &[2, 3, 5, 7]),
    ]);
    let receipt = k.apply(1, 1, &ops).unwrap();
    assert_eq!(k.hold_presented(&receipt.created, false), vec![5, 7]);
    assert!(k.inside_pending(6) && k.inside_pending(7));
    k.compute_layout(1, Offer::definite(800.0, 700.0)).unwrap();
    assert!(k.laid_out_frame(k.node(6).unwrap().key).is_none());
    let unrelated = k.apply(1, 2, &[children(1, &[2, 3, 5, 7])]).unwrap();
    hold(&mut k, &unrelated);
    assert!(k.hold_presented(&unrelated.created, false).is_empty());
    assert!(
        k.inside_pending(6),
        "a commit that changes the stack keeps the wait"
    );
    k.set_host_block(7, block()).unwrap();
    assert!(
        !k.inside_pending(7) && k.inside_pending(6),
        "the top's block ends its wait alone"
    );
    k.set_host_block(5, block()).unwrap();
    k.compute_layout(1, Offer::definite(800.0, 700.0)).unwrap();
    assert!(k.laid_out_frame(k.node(6).unwrap().key).is_some());
}

/// Nothing waits for a route no presentation presents, nor a presented route an earlier
/// commit made.
#[test]
fn only_a_presented_route_a_commit_makes_waits() {
    let mut k = stack();
    let receipt = commit(&mut k, &[2, 3, 5], 5, 6);
    assert!(
        k.hold_presented(&receipt.created, false).is_empty(),
        "a pushed route is laid out in flow"
    );
    let receipt = k.apply(1, 2, &[presented(5)]).unwrap();
    assert!(
        k.hold_presented(&receipt.created, false).is_empty(),
        "5 was made by an earlier commit"
    );

    let mut fitted = stack();
    let mut ops = create([5]);
    let detent = Op::SetProp {
        id: 5,
        prop: PropId::NavigationDetent,
        value: "fit-content large".into(),
    };
    ops.extend([route(5), presented(5), detent, children(1, &[2, 3, 5])]);
    let receipt = fitted.apply(1, 1, &ops).unwrap();
    assert!(
        fitted.hold_presented(&receipt.created, false).is_empty(),
        "a `fit-content` sheet is sized by its laid-out content"
    );
    assert_eq!(
        fitted.hold_presented(&receipt.created, true),
        vec![5],
        "or waits where its host measures it in a trial"
    );

    let mut sized_fitted = stack();
    let mut ops = create([5]);
    let sizing = Op::SetProp {
        id: 5,
        prop: PropId::NavigationSizing,
        value: "fitted".into(),
    };
    ops.extend([route(5), presented(5), sizing, children(1, &[2, 3, 5])]);
    let receipt = sized_fitted.apply(1, 1, &ops).unwrap();
    assert!(
        sized_fitted
            .hold_presented(&receipt.created, false)
            .is_empty(),
        "`navigationSizing=\"fitted\"` follows the same rule as `fit-content`"
    );
    assert_eq!(
        sized_fitted.hold_presented(&receipt.created, true),
        vec![5],
        "and waits when its host measures it in a trial"
    );
}

fn presented(id: ViewId) -> Op {
    Op::SetProp {
        id,
        prop: PropId::NavigationPresentation,
        value: "modal".into(),
    }
}

/// A pushed route its host showed in the page that a commit then presents gives back its page's block and waits for the
/// one its presentation gives, where its host lays presentations out itself; a route shown in a block of its own, and
/// one its host has not shown in the page, keep theirs
#[test]
fn a_route_presented_over_its_page_block_gives_it_back_and_waits() {
    let mut k = stack();
    let mut ops = create([5]);
    ops.extend([route(5), children(1, &[2, 3, 5])]);
    k.apply(1, 1, &ops).unwrap();
    k.set_host_block(5, block()).unwrap();
    k.set_block_space(5, crate::BlockSpace::Document).unwrap();
    let receipt = k.apply(1, 2, &[presented(5)]).unwrap();
    assert_eq!(k.hold_newly_presented(&receipt.touched), vec![5]);
    assert_eq!(k.host_block(5), None);
    assert!(k.inside_pending(5));
    // A route pushed above it in its column, which the page held too, waits with it
    let mut column = stack();
    let mut ops = create([5, 6]);
    ops.extend([route(5), route(6), children(1, &[2, 3, 5, 6])]);
    column.apply(1, 1, &ops).unwrap();
    for id in [5, 6] {
        column.set_host_block(id, block()).unwrap();
        column
            .set_block_space(id, crate::BlockSpace::Document)
            .unwrap();
    }
    let receipt = column.apply(1, 2, &[presented(5)]).unwrap();
    assert_eq!(column.hold_newly_presented(&receipt.touched), vec![5, 6]);
    // And so does one the same commit makes above it, which has no block yet
    let mut made = stack();
    let mut ops = create([5]);
    ops.extend([route(5), children(1, &[2, 3, 5])]);
    made.apply(1, 1, &ops).unwrap();
    made.set_host_block(5, block()).unwrap();
    made.set_block_space(5, crate::BlockSpace::Document)
        .unwrap();
    let mut ops = vec![presented(5)];
    ops.extend(create([6]));
    ops.extend([route(6), children(1, &[2, 3, 5, 6])]);
    let receipt = made.apply(1, 2, &ops).unwrap();
    assert_eq!(made.hold_newly_presented(&receipt.touched), vec![5, 6]);
    let mut own = stack();
    let mut ops = create([5]);
    ops.extend([route(5), children(1, &[2, 3, 5])]);
    own.apply(1, 1, &ops).unwrap();
    own.set_host_block(5, block()).unwrap();
    let receipt = own.apply(1, 2, &[presented(5)]).unwrap();
    assert!(own.hold_newly_presented(&receipt.touched).is_empty());
    assert_eq!(own.host_block(5), block());
}
