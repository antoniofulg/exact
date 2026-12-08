//! LLP 1145 D6 core raster policy: reveal priority, 16-slot reserve, demotion
//! on expiry, cold eviction, delivery snapshots, and sequence-checked waits.
use exact_raster::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread;
use std::time::{Duration, Instant};

fn demand(view: u64, source: u64, side: u32, priority: Priority, rank: u32) -> Demand {
    let stride = u64::from(side) * 4;
    Demand {
        view: ViewKey {
            view,
            generation: 1,
        },
        key: RasterKey {
            source,
            generation: 1,
            pixels: PixelSize {
                width: side,
                height: side,
            },
            variant: variant::SRGB8,
            crop: Crop::default(),
        },
        metadata: Metadata {
            natural: PixelSize {
                width: side,
                height: side,
            },
            encoded_bytes: 1024,
            header_bytes: 64,
        },
        cost: DecodeCost::checked(stride, side, stride, 0).unwrap(),
        priority,
        rank,
    }
}

#[test]
fn reveal_preempts_ordinary_work_across_sessions_within_running_limit() {
    let gate = Gate::with_limits(2, DELIVERY_CELLS);
    let a = gate.session();
    let b = gate.session();

    let ord_a = a.request(demand(1, 1, 64, Priority::Visible, 0)).unwrap();
    let _ord_a2 = a.request(demand(2, 2, 64, Priority::Visible, 0)).unwrap();
    let rev_b = b
        .request_reveal(demand(3, 3, 64, Priority::Visible, 50))
        .unwrap();

    // First permit goes to session B's reveal even though session A has rank-0 visible work.
    let p1 = gate.next_decode().unwrap();
    assert_eq!(p1.session_id(), b.id());
    assert_eq!(p1.key().source, 3);
    assert_eq!(b.status(rev_b), Some(RequestStatus::Decoding));

    // Second permit fills remaining running slot with session A's ordinary work.
    let p2 = gate.next_decode().unwrap();
    assert_eq!(p2.session_id(), a.id());
    assert_eq!(p2.key().source, 1);
    assert_eq!(a.status(ord_a), Some(RequestStatus::Decoding));

    // Running limit (2) is strictly preserved even if another reveal arrives.
    let _rev_b2 = b
        .request_reveal(demand(4, 4, 64, Priority::Visible, 0))
        .unwrap();
    assert!(gate.next_decode().is_none());

    // As soon as a running permit completes, the queued reveal runs ahead of A's remaining ordinary job.
    let bytes = p2.cost().output_bytes;
    p2.complete(
        (),
        ResidentBytes {
            output: bytes,
            copy: 0,
        },
    )
    .unwrap();
    let p3 = gate.next_decode().unwrap();
    assert_eq!(p3.session_id(), b.id());
    assert_eq!(p3.key().source, 4);
    p1.fail();
    p3.fail();
}

#[test]
fn new_reveal_succeeds_after_expired_reveal_while_ordinary_admission_is_full() {
    let gate = Gate::with_limits(2, DELIVERY_CELLS);
    let session = gate.session();

    // Fill all 64 ordinary pending places.
    for i in 1..=(PENDING_JOBS as u64) {
        session
            .request(demand(i, i, 32, Priority::Visible, i as u32))
            .unwrap();
    }
    assert_eq!(
        session.request(demand(999, 999, 32, Priority::Visible, 0)),
        Err(Refusal::QueueFull)
    );

    // Admit all 16 reveal reserve places despite ordinary being full.
    let mut first_reveal = Vec::new();
    for i in 0..(REVEAL_PENDING_JOBS as u64) {
        let id = 1000 + i;
        first_reveal.push(
            session
                .request_reveal(demand(id, id, 32, Priority::Visible, i as u32))
                .unwrap(),
        );
    }
    assert_eq!(
        session.request_reveal(demand(1999, 1999, 32, Priority::Visible, 0)),
        Err(Refusal::QueueFull)
    );

    // Expire the first reveal: ordinary is full, so all 16 queued reveal
    // entries are ejected back to ordinary admission, freeing the reserve.
    let ejected = session.detach_all_reveals();
    assert_eq!(ejected.len(), REVEAL_PENDING_JOBS);
    for req in &first_reveal {
        assert_eq!(
            session.status(*req),
            Some(RequestStatus::Failed(Refusal::QueueFull))
        );
    }

    // A brand-new reveal succeeds immediately while ordinary is still full.
    let mut second_reveal = Vec::new();
    for i in 0..(REVEAL_PENDING_JOBS as u64) {
        let id = 2000 + i;
        second_reveal.push(
            session
                .request_reveal(demand(id, id, 32, Priority::Visible, i as u32))
                .unwrap(),
        );
    }
    assert_eq!(second_reveal.len(), REVEAL_PENDING_JOBS);
    // Clean up requeued entries via cancel.
    for req in first_reveal {
        assert!(session.cancel(req));
        assert_eq!(session.status(req), None);
    }
}

#[test]
fn expired_reveal_takes_ordinary_slot_when_room_exists_and_keeps_subscribers() {
    let gate = Gate::with_limits(2, DELIVERY_CELLS);
    let session = gate.session();

    let rev = session
        .request_reveal(demand(1, 100, 32, Priority::Visible, 10))
        .unwrap();
    // An ordinary subscriber joins the reveal entry.
    let ord = session
        .request(demand(2, 100, 32, Priority::Overscan, 50))
        .unwrap();

    // Detaching reveal interest demotes the entry to Ordinary since ordinary < 64.
    let ejected = session.detach_reveal(rev);
    assert!(ejected.is_empty());
    assert_eq!(session.status(rev), Some(RequestStatus::Queued));
    assert_eq!(session.status(ord), Some(RequestStatus::Queued));

    // Reveal reserve is completely free again (all 16 slots available).
    for i in 0..(REVEAL_PENDING_JOBS as u64) {
        let id = 500 + i;
        session
            .request_reveal(demand(id, id, 32, Priority::Visible, i as u32))
            .unwrap();
    }
}

#[test]
fn reveal_joins_existing_queued_and_running_work_without_duplicating() {
    let gate = Gate::with_limits(2, DELIVERY_CELLS);
    let session = gate.session();

    let ord_low = session
        .request(demand(1, 1, 32, Priority::Overscan, 100))
        .unwrap();
    let _ord_high = session
        .request(demand(2, 2, 32, Priority::Visible, 0))
        .unwrap();

    // Reveal joins source 1 (currently low-priority ordinary) and promotes it.
    let rev_join = session
        .request_reveal(demand(3, 1, 32, Priority::Visible, 0))
        .unwrap();
    assert_ne!(ord_low, rev_join);

    let p = gate.next_decode().unwrap();
    assert_eq!(p.key().source, 1);

    // Another reveal joins the already-running decode without starting a second job.
    let _rev_running = session
        .request_reveal(demand(4, 1, 32, Priority::Visible, 0))
        .unwrap();
    let bytes = p.cost().output_bytes;
    p.complete(
        42u32,
        ResidentBytes {
            output: bytes,
            copy: 0,
        },
    )
    .unwrap();

    // Take delivery snapshot frees cell; all subscribers can take leases.
    let (taken_req, _, lease1) = session.take_next_delivery().unwrap();
    assert_eq!(lease1.payload::<u32>(), Some(&42));
    assert_eq!(session.stats().delivery_cells, 0);
    assert!(session.take_next_delivery().is_none());
    for req in [ord_low, rev_join] {
        if req != taken_req {
            assert!(session.take_ready(req).is_some());
        }
    }
}

#[test]
fn running_reveal_keeps_its_class_until_released_and_evicts_cold_off_presenter() {
    let gate = Gate::with_limits(2, DELIVERY_CELLS);
    let session = gate.session_with_budget(SESSION_BYTES);

    // Fill almost all 32 MiB budget with cold 16 MiB entries (2048x2048x4 = 16 MiB).
    let d1 = demand(1, 1, 2048, Priority::Visible, 0);
    let r1 = session.request(d1).unwrap();
    let p1 = gate.next_decode().unwrap();
    let b1 = p1.cost().output_bytes;
    let dropped_on_worker = Arc::new(AtomicBool::new(false));
    let flag_c = dropped_on_worker.clone();
    let gate_c = gate.clone();
    let session_c = session.clone();

    // Put payload in p1 on main, then cancel r1 so it becomes cold.
    // We check eviction happens on the spawned worker thread.
    let main_tid = thread::current().id();
    struct NotMain(Arc<AtomicBool>, thread::ThreadId);
    impl Drop for NotMain {
        fn drop(&mut self) {
            if thread::current().id() != self.1 {
                self.0.store(true, Ordering::SeqCst);
            }
        }
    }
    p1.complete(
        NotMain(flag_c, main_tid),
        ResidentBytes {
            output: b1,
            copy: 0,
        },
    )
    .unwrap();
    assert!(session.take_ready(r1).is_some());
    assert!(session.cancel(r1));
    assert_eq!(session.stats().cold_bytes, b1);

    // Reveal wants 16 MiB output + 16 MiB scratch = 32 MiB peak -> must evict cold entry!
    let _rev = session
        .request_reveal(demand(2, 2, 2048, Priority::Visible, 0))
        .unwrap();

    let handle = thread::spawn(move || {
        let permit = gate_c.next_decode().unwrap();
        assert_eq!(permit.key().source, 2);
        // Detaching reveal while running keeps its Reveal admission class until released.
        assert!(session_c.detach_all_reveals().is_empty());
        let out = permit.cost().output_bytes;
        permit
            .complete(
                99u32,
                ResidentBytes {
                    output: out,
                    copy: 0,
                },
            )
            .unwrap();
    });
    handle.join().unwrap();
    assert!(dropped_on_worker.load(Ordering::SeqCst));
    assert_eq!(session.stats().cold_bytes, 0);
}

#[test]
fn sequence_wait_wakes_on_completion_budget_wait_and_host_notify() {
    let gate = Gate::with_limits(2, DELIVERY_CELLS);
    let session = gate.session();

    // 1. Host notify wakes wait immediately.
    let seen = session.session_sequence();
    let s2 = session.clone();
    let t = thread::spawn(move || {
        s2.notify_session();
    });
    let next = session.wait_session_since(seen, Duration::from_millis(500));
    t.join().unwrap();
    assert_ne!(next, seen);

    // 2. Timeout returns cleanly on monotonic clock when nothing wakes.
    let seen = session.session_sequence();
    let start = Instant::now();
    let same = session.wait_session_since(seen, Duration::from_millis(4));
    assert_eq!(same, seen);
    assert!(start.elapsed() >= Duration::from_millis(3));

    // 3. Budget park wakes presenter immediately.
    let big = demand(1, 1, 2048, Priority::Visible, 0); // 16 MiB output
    let r_pin = session.request(big).unwrap();
    let p_pin = gate.next_decode().unwrap();
    let b_pin = p_pin.cost().output_bytes;
    p_pin
        .complete(
            1u32,
            ResidentBytes {
                output: b_pin,
                copy: 0,
            },
        )
        .unwrap();
    let _held_lease = session.take_ready(r_pin).unwrap(); // 16 MiB pinned (non-evictable)

    // Reveal needing 32 MiB peak (16 MiB out + 16 MiB scratch) cannot fit -> parks WaitingBudget.
    let r_rev = session
        .request_reveal(demand(2, 2, 2048, Priority::Visible, 0))
        .unwrap();
    let seen = session.session_sequence();
    assert!(gate.next_decode().is_none());
    assert_eq!(session.status(r_rev), Some(RequestStatus::WaitingBudget));
    assert_ne!(session.session_sequence(), seen);
}

#[test]
fn shareable_and_request_cached_optional_preserve_optional_status() {
    let gate = Gate::with_limits(2, DELIVERY_CELLS);
    let session = gate.session();
    let d_opt = demand(1, 1, 2048, Priority::Visible, 0);
    let r1 = session.request_optional(d_opt).unwrap();
    let permit = gate.next_decode().unwrap();
    let out = permit.cost().output_bytes;
    permit
        .complete(
            7u32,
            ResidentBytes {
                output: out,
                copy: 0,
            },
        )
        .unwrap();
    let lease1 = session.take_ready(r1).unwrap();
    assert!(lease1.is_shared(), "active subscriber still co-pins entry");
    session.cancel(r1);
    assert!(!lease1.is_shared(), "sole lease is not shared");
    let lease1_copy = lease1.clone();
    assert!(lease1.is_shared() && lease1_copy.is_shared());
    drop(lease1_copy);
    assert!(!lease1.is_shared());
    // Pinned optional entry is visible to `shareable` as pinned, hidden from `covering`.
    let pinned = session.shareable(1, 1, |_| true);
    assert_eq!(pinned, vec![(d_opt.key, out, true)]);
    let lease_pin = session
        .pin_ready(d_opt.key)
        .expect("pin_ready must clone an already-pinned ready entry");
    assert_eq!(lease_pin.resident_bytes(), out);
    assert!(lease1.is_shared() && lease_pin.is_shared());
    drop(lease_pin);
    assert!(!lease1.is_shared());
    assert_eq!(
        session.covering(
            1,
            1,
            0,
            PixelSize {
                width: 1024,
                height: 1024
            },
            u64::MAX
        ),
        None
    );
    // Drop lease: entry moves cold, still visible as unpinned (`false`).
    drop(lease1);
    let cold = session.shareable(1, 1, |_| true);
    assert_eq!(cold, vec![(d_opt.key, out, false)]);
    // Re-subscribe via `request_cached_optional`: pins immediately and keeps `optional = true`.
    let d_opt2 = demand(2, 1, 2048, Priority::Visible, 0);
    let r2 = session.request_cached_optional(d_opt2).unwrap();
    assert_eq!(session.status(r2), Some(RequestStatus::Ready));
    let lease2 = session.take_ready(r2).unwrap();
    session.cancel(r2);
    assert_eq!(
        session.covering(
            1,
            1,
            0,
            PixelSize {
                width: 1024,
                height: 1024
            },
            u64::MAX
        ),
        None,
        "request_cached_optional must preserve optional status"
    );
    // Once trimmed after dropping lease, `request_cached_optional` returns `Stale` without queueing.
    drop(lease2);
    session.trim();
    assert!(session.shareable(1, 1, |_| true).is_empty());
    assert_eq!(session.request_cached_optional(d_opt2), Err(Refusal::Stale));
    assert!(gate.next_decode().is_none());
}

#[test]
fn pin_ready_on_an_undelivered_entry_takes_its_delivery_cell() {
    // An optional request's decode, and an ordinary one's.
    for optional in [true, false] {
        let gate = Gate::with_limits(2, DELIVERY_CELLS);
        let session = gate.session();
        let ask = |d| match optional {
            true => session.request_optional(d),
            false => session.request(d),
        };
        let d1 = demand(1, 1, 256, Priority::Visible, 0);
        ask(d1).unwrap();
        let permit = gate.next_decode().unwrap();
        let out = permit.cost().output_bytes;
        let resident = ResidentBytes {
            output: out,
            copy: 0,
        };
        permit.complete(7u32, resident).unwrap();
        assert_eq!(session.stats().delivery_cells, 1);
        let shared = vec![(d1.key, out, true)];
        assert_eq!(session.shareable(1, 1, |k| *k == d1.key), shared);
        // Another view shares it before its subscriber takes it.
        let lease = session.pin_ready(d1.key).unwrap();
        assert_eq!(session.stats().delivery_cells, 0);
        assert_eq!(session.stats().ready, 0);
        // Its view moves to another picture: the shared one stays indexed.
        ask(demand(1, 1, 128, Priority::Visible, 0)).unwrap();
        assert_eq!(session.shareable(1, 1, |k| *k == d1.key), shared);
        assert!(!lease.is_shared());
        drop(lease);
        // Kept cold once the last lease drops, which an optional request
        // attaches only where it is optional.
        let cold = session.shareable(1, 1, |k| *k == d1.key);
        assert_eq!(cold, [(d1.key, out, false)][..usize::from(optional)]);
        let covering = session.covering(1, 1, d1.key.variant, d1.key.pixels, u64::MAX);
        assert_eq!(covering.is_some(), !optional);
    }
}

#[test]
fn concurrent_cold_eviction_does_not_expose_transient_budget_wait() {
    use std::sync::mpsc;

    struct BlockingDrop {
        entered: mpsc::Sender<()>,
        release: std::sync::Mutex<Option<mpsc::Receiver<()>>>,
    }
    impl Drop for BlockingDrop {
        fn drop(&mut self) {
            let _ = self.entered.send(());
            if let Some(rx) = self.release.lock().unwrap().take() {
                let _ = rx.recv_timeout(Duration::from_secs(5));
            }
        }
    }

    // 1. Unheld cold entry evicted by worker 1: while its payload drops outside
    // the gate lock, worker 2 must not mark the reveal `WaitingBudget` and
    // `unheld_bytes()` must not see a transient `retiring_bytes` spike.
    {
        let gate = Gate::with_limits(2, DELIVERY_CELLS);
        let session = gate.session();
        let d_cold = demand(1, 1, 2048, Priority::Visible, 0); // 16 MiB output
        let r_cold = session.request(d_cold).unwrap();
        let p_cold = gate.next_decode().unwrap();
        let b_cold = p_cold.cost().output_bytes;
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        p_cold
            .complete(
                BlockingDrop {
                    entered: entered_tx,
                    release: std::sync::Mutex::new(Some(release_rx)),
                },
                ResidentBytes {
                    output: b_cold,
                    copy: 0,
                },
            )
            .unwrap();
        assert!(session.take_ready(r_cold).is_some());
        assert!(session.cancel(r_cold));
        assert_eq!(session.stats().cold_bytes, b_cold);

        // Reveal needs 16 MiB output + 16 MiB scratch = 32 MiB peak, requiring eviction.
        let d_rev = demand(2, 2, 2048, Priority::Visible, 0);
        let peak = d_rev.cost.peak().unwrap();
        let r_rev = session.request_reveal(d_rev).unwrap();

        let gate_w1 = gate.clone();
        let w1 = thread::spawn(move || gate_w1.next_decode());
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("worker 1 must enter cold payload drop");

        // While worker 1 is mid-drop: no transient retiring spike and worker 2 must not park it.
        assert_eq!(session.stats().retiring_bytes, 0);
        assert!(
            session.unheld_bytes() >= peak,
            "unheld={} peak={peak}",
            session.unheld_bytes()
        );
        assert!(gate.next_decode().is_none());
        assert_eq!(
            session.status(r_rev),
            Some(RequestStatus::Queued),
            "concurrent worker must not mark reveal WaitingBudget while eviction is dropping"
        );

        release_tx.send(()).unwrap();
        let permit = w1
            .join()
            .unwrap()
            .expect("worker 1 must admit reveal after eviction finishes");
        assert_eq!(permit.key().source, 2);
        drop(permit);
    }

    // 2. Externally retained cold entry: once payload drop finishes and its
    // surviving charge retires to `retiring_bytes`, worker 1 marks `WaitingBudget`.
    {
        let gate = Gate::with_limits(2, DELIVERY_CELLS);
        let session = gate.session();
        let d_cold = demand(1, 1, 2048, Priority::Visible, 0); // 16 MiB output
        let r_cold = session.request(d_cold).unwrap();
        let p_cold = gate.next_decode().unwrap();
        let b_cold = p_cold.cost().output_bytes;
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        p_cold
            .complete(
                BlockingDrop {
                    entered: entered_tx,
                    release: std::sync::Mutex::new(Some(release_rx)),
                },
                ResidentBytes {
                    output: b_cold,
                    copy: 0,
                },
            )
            .unwrap();
        let lease = session.take_ready(r_cold).unwrap();
        let _retained = lease.allocation_charge();
        drop(lease);
        assert!(session.cancel(r_cold));
        assert_eq!(session.stats().cold_bytes, b_cold);

        let d_rev = demand(2, 2, 2048, Priority::Visible, 0);
        let r_rev = session.request_reveal(d_rev).unwrap();

        let gate_w1 = gate.clone();
        let w1 = thread::spawn(move || gate_w1.next_decode());
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("worker 1 must enter cold payload drop");
        assert!(gate.next_decode().is_none());
        assert_eq!(session.status(r_rev), Some(RequestStatus::Queued));

        release_tx.send(()).unwrap();
        assert!(w1.join().unwrap().is_none());
        assert_eq!(session.stats().cold_bytes, 0);
        assert_eq!(session.stats().retiring_bytes, b_cold);
        assert_eq!(session.status(r_rev), Some(RequestStatus::WaitingBudget));
    }
}

#[test]
fn cold_eviction_pending_keeps_reveal_ahead_of_ordinary_and_handles_over_budget_shrink() {
    use std::sync::mpsc;

    struct BlockingDrop {
        entered: mpsc::Sender<()>,
        release: std::sync::Mutex<Option<mpsc::Receiver<()>>>,
    }
    impl Drop for BlockingDrop {
        fn drop(&mut self) {
            let _ = self.entered.send(());
            if let Some(rx) = self.release.lock().unwrap().take() {
                let _ = rx.recv_timeout(Duration::from_secs(5));
            }
        }
    }

    // 1. With 40 MiB budget (enough for a 28 MiB reveal AND an 8 MiB ordinary decode
    // once the 16 MiB cold crop drops), a second worker calling `next_decode()` while
    // worker 1 is mid-drop must neither park the reveal nor start the ordinary decode
    // ahead of the reveal.
    {
        let gate = Gate::with_limits(2, DELIVERY_CELLS);
        let session = gate.session_with_budget(40 * 1024 * 1024);
        let d_cold = demand(1, 1, 2048, Priority::Visible, 0); // 16 MiB output
        let r_cold = session.request_optional(d_cold).unwrap();
        let p_cold = gate.next_decode().unwrap();
        let b_cold = p_cold.cost().output_bytes;
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        p_cold
            .complete(
                BlockingDrop {
                    entered: entered_tx,
                    release: std::sync::Mutex::new(Some(release_rx)),
                },
                ResidentBytes {
                    output: b_cold,
                    copy: 0,
                },
            )
            .unwrap();
        assert!(session.take_ready(r_cold).is_some());
        assert!(session.cancel(r_cold));
        assert_eq!(session.stats().cold_bytes, b_cold);

        let mut d_rev = demand(2, 2, 2048, Priority::Visible, 0);
        d_rev.cost = DecodeCost::checked(2048 * 4, 2048, 12 * 1024 * 1024, 0).unwrap(); // 28 MiB peak
        let mut d_ord = demand(3, 3, 1024, Priority::Visible, 0);
        d_ord.cost = DecodeCost::checked(1024 * 4, 1024, 4 * 1024 * 1024, 0).unwrap(); // 8 MiB peak
        let r_rev = session.request_reveal(d_rev).unwrap();
        let _r_ord = session.request(d_ord).unwrap();

        let gate_w1 = gate.clone();
        let w1 = thread::spawn(move || gate_w1.next_decode());
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("worker 1 must enter cold crop drop");

        assert!(
            gate.next_decode().is_none(),
            "worker 2 must not start an ordinary decode ahead of a pending reveal eviction"
        );
        assert_eq!(session.status(r_rev), Some(RequestStatus::Queued));

        release_tx.send(()).unwrap();
        let p_rev = w1
            .join()
            .unwrap()
            .expect("worker 1 must admit reveal once cold crop finishes dropping");
        assert_eq!(p_rev.key().source, 2);
        let p_ord = gate
            .next_decode()
            .expect("ordinary decode fits alongside reveal once cold crop dropped");
        assert_eq!(p_ord.key().source, 3);
        drop(p_ord);
        drop(p_rev);
    }

    // 2. Over-budget session after shrink (24 MiB pinned + 16 MiB cold in 32 MiB):
    // a 10 MiB decode cannot fit even if all cold bytes were evicted, so admission
    // must park it without needlessly evicting cold entries.
    {
        let gate = Gate::with_limits(2, DELIVERY_CELLS);
        let session = gate.session_with_budget(48 * 1024 * 1024);
        let d_pin = demand(1, 1, 2048, Priority::Visible, 0); // 16 MiB
        let d_pin2 = demand(2, 2, 1024, Priority::Visible, 0); // 4 MiB
        let d_pin3 = demand(3, 3, 1024, Priority::Visible, 0); // 4 MiB
        let d_cold = demand(4, 4, 2048, Priority::Visible, 0); // 16 MiB
        let mut leases = Vec::new();
        for d in [d_pin, d_pin2, d_pin3, d_cold] {
            let r = session.request(d).unwrap();
            let p = gate.next_decode().unwrap();
            let out = p.cost().output_bytes;
            p.complete(
                1u8,
                ResidentBytes {
                    output: out,
                    copy: 0,
                },
            )
            .unwrap();
            leases.push((r, session.take_ready(r).unwrap()));
        }
        // Shrink while all 40 MiB are pinned so `trim()` evicts nothing, then drop d_cold.
        session.set_budget(SESSION_BYTES);
        let (r_cold, l_cold) = leases.pop().unwrap();
        drop(l_cold);
        session.cancel(r_cold);
        assert_eq!(session.stats().pinned_bytes, 24 * 1024 * 1024);
        assert_eq!(session.stats().cold_bytes, 16 * 1024 * 1024);

        let mut d_wait = demand(5, 5, 1024, Priority::Visible, 0);
        d_wait.cost = DecodeCost::checked(1024 * 4, 1024, 6 * 1024 * 1024, 0).unwrap(); // 10 MiB peak
        let r_wait = session.request_reveal(d_wait).unwrap();
        assert!(gate.next_decode().is_none());
        assert_eq!(session.status(r_wait), Some(RequestStatus::WaitingBudget));
        assert_eq!(
            session.stats().cold_bytes,
            16 * 1024 * 1024,
            "cold entry must not be evicted when freeing all cold bytes still cannot fit the decode"
        );
        drop(leases);
    }
}

#[test]
fn cached_only_subscriptions_check_resident_bytes_not_original_scratch() {
    let gate = Gate::with_limits(2, DELIVERY_CELLS);
    let session = gate.session_with_budget(64 * 1024 * 1024);

    // 4 MiB output with 48 MiB original scratch (52 MiB peak > 32 MiB shrunk budget).
    let mut d_crop = demand(1, 1, 1024, Priority::Visible, 0);
    d_crop.cost = DecodeCost::checked(1024 * 4, 1024, 48 * 1024 * 1024, 0).unwrap();
    let r1 = session.request_optional(d_crop).unwrap();
    let p1 = gate.next_decode().unwrap();
    let out1 = p1.cost().output_bytes;
    p1.complete(
        1u8,
        ResidentBytes {
            output: out1,
            copy: 0,
        },
    )
    .unwrap();
    let lease1 = session.take_ready(r1).unwrap();
    session.cancel(r1);

    // 36 MiB resident output (> 32 MiB shrunk budget).
    let d_huge = demand(2, 2, 3072, Priority::Visible, 0);
    let r_huge = session.request_optional(d_huge).unwrap();
    let p_huge = gate.next_decode().unwrap();
    let out_huge = p_huge.cost().output_bytes;
    p_huge
        .complete(
            2u8,
            ResidentBytes {
                output: out_huge,
                copy: 0,
            },
        )
        .unwrap();
    let lease_huge = session.take_ready(r_huge).unwrap();
    session.cancel(r_huge);

    // Shrink budget to 32 MiB while both are pinned, then let them go cold.
    session.set_budget(SESSION_BYTES);
    drop(lease1);
    drop(lease_huge);
    assert_eq!(session.stats().cold_bytes, out1 + out_huge);

    // Cached-only subscription to the 4 MiB resident crop must succeed despite 52 MiB original peak.
    let mut d_crop2 = d_crop;
    d_crop2.view.view = 3;
    let r2 = session
        .request_cached_optional(d_crop2)
        .expect("4 MiB resident crop must be admitted after shrinking budget below 52 MiB scratch");
    let lease2 = session.take_ready(r2).unwrap();
    session.cancel(r2);
    drop(lease2);

    // Ordinary `request_cached` keeps peak-against-budget refusal for non-optional entries.
    let mut d_crop3 = d_crop;
    d_crop3.view.view = 4;
    assert_eq!(session.request_cached(d_crop3), Err(Refusal::TooLarge));

    // A 36 MiB resident output entry still exceeds the 32 MiB budget and returns TooLarge.
    let mut d_huge2 = d_huge;
    d_huge2.view.view = 5;
    assert_eq!(
        session.request_cached_optional(d_huge2),
        Err(Refusal::TooLarge)
    );
}
