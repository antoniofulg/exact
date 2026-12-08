use super::*;
use std::{
    sync::{atomic::AtomicUsize, atomic::Ordering::SeqCst, mpsc},
    time::Duration,
};

fn post(gate: &WakeGate, sent: &mut usize) -> bool {
    gate.post(|| {
        *sent += 1;
        Ok::<(), ()>(())
    })
    .unwrap()
}

#[test]
fn a_burst_posts_one_wake_until_a_turn_drains() {
    let gate = WakeGate::default();
    let mut sent = 0;
    for n in 0..1_000 {
        assert_eq!(post(&gate, &mut sent), n == 0);
    }
    assert_eq!(sent, 1);
    assert!(gate.owed());
    assert!(gate.drain(), "the burst owed a turn");
    assert!(!gate.drain(), "nothing was published since");
    assert!(
        post(&gate, &mut sent),
        "a result after the drain posts again"
    );
    assert_eq!(sent, 2);
}

#[test]
fn a_refused_post_leaves_the_gate_open() {
    let gate = WakeGate::default();
    assert_eq!(gate.post(|| Err("full")), Err("full"));
    assert!(!gate.owed(), "no wake is coming, so none is owed");
    let mut sent = 0;
    assert!(post(&gate, &mut sent), "the next result posts again");
    assert!(!post(&gate, &mut sent));
    assert_eq!(sent, 1);
}

/// A refusal that lands after a turn drained its claim, and after another
/// post claimed the gate again, leaves that post's claim owed: in a native
/// modal loop the wake window forwards that post's wake only while it is.
#[test]
fn a_late_refusal_leaves_a_later_post_owed() {
    let gate = WakeGate::default();
    let (mut first, mut second) = (0, 0);
    let refused = gate.post(|| {
        first += 1;
        assert!(gate.drain(), "the turn took the first result");
        assert!(post(&gate, &mut second), "the next result posts again");
        Err("full")
    });
    assert_eq!(refused, Err("full"));
    assert_eq!((first, second), (1, 1));
    assert!(gate.owed(), "the second post's wake is coming");
    assert!(!post(&gate, &mut second), "and later results add to it");
    assert!(gate.drain());
    assert!(!gate.owed());
}

/// In a native modal loop each wake the wake window takes asks winit for a
/// turn and drains the gate, so the next result posts again: a request a full
/// queue refused is delivered by the next one's post. While winit's handler
/// runs, winit would hold each request until it returns, so none is made: the
/// gate stays owed for the turn after it, and later results post nothing.
#[test]
fn a_modal_loop_asks_for_a_turn_per_wake_unless_winits_handler_runs() {
    let gate = WakeGate::default();
    let handler = Handler::default();
    let mut sent = 0;
    for _ in 0..3 {
        assert!(post(&gate, &mut sent));
        assert!(gate.forward(handler.running()), "the wake asks for a turn");
        assert!(!gate.owed(), "and drains the gate");
    }
    {
        let _running = handler.enter();
        assert!(post(&gate, &mut sent));
        assert!(!gate.forward(handler.running()), "winit would hold it");
        assert!(gate.owed(), "the turn after the handler takes the results");
        assert!(!post(&gate, &mut sent), "so later results post nothing");
    }
    assert!(!handler.running());
    assert!(gate.drain());
    assert_eq!(sent, 4);
}

/// Workers publish while the presentation thread runs winit's iterations: it
/// takes every waiting message, then runs the turn before it waits, which
/// drains the gate and takes the results. Every fifth post is refused, as a
/// full queue refuses it; that queue's other messages keep the loop running.
/// Each worker waits for its result to be served before it publishes the
/// next, so the loop goes idle and is woken again throughout.
#[test]
fn concurrent_results_are_all_served_one_wake_per_turn() {
    const WORKERS: usize = 4;
    const RESULTS: usize = 500;
    // Bounds every wait; only a lost wake reaches it.
    const STALL: Duration = Duration::from_secs(10);
    let gate = WakeGate::default();
    let (posts, refusals) = (AtomicUsize::new(0), AtomicUsize::new(0));
    // A wake, or another message of the full queue that refused one.
    let (queue, messages) = mpsc::channel::<()>();
    let (publish, results) = mpsc::channel::<(usize, usize)>();
    let (mut drains, mut served) = (0, 0);
    std::thread::scope(|scope| {
        let mut acks = Vec::new();
        for worker in 0..WORKERS {
            let (ack, acked) = mpsc::channel::<()>();
            acks.push(ack);
            let (gate, posts, refusals) = (&gate, &posts, &refusals);
            let (queue, publish) = (queue.clone(), publish.clone());
            scope.spawn(move || {
                for n in 0..RESULTS {
                    publish.send((worker, n)).unwrap();
                    let _ = gate.post(|| {
                        queue.send(()).unwrap();
                        if posts.fetch_add(1, SeqCst) % 5 == 4 {
                            refusals.fetch_add(1, SeqCst);
                            return Err(());
                        }
                        Ok(())
                    });
                    acked.recv_timeout(STALL).expect("its result was served");
                }
            });
        }
        let mut next = [0; WORKERS];
        while served < WORKERS * RESULTS {
            let first = messages.recv_timeout(STALL);
            first.expect("a published result wakes the loop");
            messages.try_iter().for_each(drop);
            // `AboutToWait`'s turn takes the results ready as it starts.
            drains += 1;
            gate.drain();
            let ready: Vec<_> = results.try_iter().collect();
            for (worker, n) in ready {
                assert_eq!(n, next[worker], "worker {worker}'s results in order");
                next[worker] += 1;
                served += 1;
                acks[worker].send(()).unwrap();
            }
        }
    });
    let refusals = refusals.load(SeqCst);
    let wakes = posts.load(SeqCst) - refusals;
    assert!(refusals > 0, "every fifth post was refused");
    // Only a drain ends a claim whose wake was posted.
    assert!(wakes <= drains + 1, "{wakes} wakes for {drains} turns");
}
