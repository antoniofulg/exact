//! Reveal-priority demotion, session delivery snapshots, and sequence-checked
//! presenter waits (LLP 1145 D6).
use super::*;

/// Evicted images dropped outside the gate lock: keeps each charge in
/// `cold_bytes` until its payload finishes dropping so concurrent workers and
/// `unheld_bytes()` never observe a transient `retiring_bytes` spike.
pub(super) struct Garbage(Vec<Arc<Image>>);
impl Garbage {
    pub(super) fn new() -> Self {
        Self(Vec::new())
    }
    pub(super) fn push(&mut self, image: Arc<Image>) {
        self.0.push(image);
    }
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
impl Drop for Garbage {
    fn drop(&mut self) {
        for image in self.0.drain(..) {
            let output = image.output.clone();
            let copy = image.copy.clone();
            drop(image);
            output.retire();
            if let Some(copy) = copy {
                copy.retire();
            }
        }
    }
}

pub(super) enum Reclaim {
    Evicted,
    Pending,
    Insufficient,
}

/// Evicts just enough oldest cold entries to cover `short`, accounting for cold
/// bytes already removed into another thread's `Garbage` mid-drop, from the
/// same accounting snapshot that computed `short`.
pub(super) fn reclaim_for_decode(
    session: &mut SessionState,
    short: u64,
    cold_bytes: u64,
    garbage: &mut Garbage,
) -> Reclaim {
    let cold = session.cold_keys();
    let cold_entries: u64 = cold.iter().map(|key| session.entries[key].bytes()).sum();
    debug_assert!(cold_bytes >= cold_entries);
    let reclaiming = cold_bytes.saturating_sub(cold_entries);
    if short > cold_entries.saturating_add(reclaiming) {
        return Reclaim::Insufficient;
    }
    let mut need = short.saturating_sub(reclaiming);
    for cold in cold {
        if need == 0 {
            break;
        }
        need = need.saturating_sub(session.entries[&cold].bytes());
        remove_entry(session, cold, garbage);
        session.evicted += 1;
    }
    if !garbage.is_empty() {
        Reclaim::Evicted
    } else {
        Reclaim::Pending
    }
}

impl RasterLease {
    /// Resident bytes charged to this backing (output plus any CPU copy).
    pub fn resident_bytes(&self) -> u64 {
        self.image.output.bytes() + self.image.copy.as_ref().map_or(0, |c| c.bytes())
    }
    /// Whether another lease or active subscription also pins this backing
    /// (so dropping this lease frees neither bytes nor a subscription slot).
    pub fn is_shared(&self) -> bool {
        let pins = self.image.output.pins();
        debug_assert!(pins >= 1);
        pins > 1
    }
}

impl Gate {
    /// Whether any unpaused, open session with a free delivery cell has a
    /// queued decode with live reveal interest ready to run.
    pub fn has_reveal_work(&self) -> bool {
        let state = self.inner.state.lock().unwrap();
        let delivery_cells = state.delivery_cells;
        state.sessions.values().any(|s| {
            !s.closed
                && !s.paused
                && s.cells < delivery_cells
                && s.entries.values().any(|e| {
                    matches!(e.phase, Phase::Queued { budget: false }) && has_reveal_interest(s, e)
                })
        })
    }
}

impl RasterSession {
    /// Register or promote a reveal-priority request (LLP 1145 D6). Uses the
    /// session's [`REVEAL_PENDING_JOBS`] reserve apart from ordinary demand.
    pub fn request_reveal(&self, demand: Demand) -> Result<RequestId, Refusal> {
        self.subscribe(demand, false, true, true, false)
    }
    /// Register a request with explicit reveal flag (`true` uses the reveal
    /// reserve and priority; `false` is identical to [`Self::request`]).
    pub fn request_with_reveal(&self, demand: Demand, reveal: bool) -> Result<RequestId, Refusal> {
        self.subscribe(demand, false, true, reveal, false)
    }
    /// Register an optional decode (a zoomed picture's part or whole) excluded
    /// from ordinary [`Self::covering`] reuse until an ordinary request asks.
    pub fn request_optional(&self, demand: Demand) -> Result<RequestId, Refusal> {
        self.subscribe(demand, false, true, false, true)
    }
    /// Subscribe to an already-ready entry while preserving its `optional`
    /// status; returns [`Refusal::Stale`] if evicted instead of queuing a
    /// decode.
    pub fn request_cached_optional(&self, demand: Demand) -> Result<RequestId, Refusal> {
        self.subscribe(demand, true, false, false, true)
    }
    /// Ready entries of `source` in `generation` matching `accept` that may
    /// serve, as they are, where an optional decode is wanted: each pinned
    /// one, which [`Self::pin_ready`] shares at no cost in bytes or
    /// subscriptions, and each cold optional one, which
    /// [`Self::request_cached_optional`] attaches. Reports each key, its
    /// resident bytes and whether it is pinned.
    pub fn shareable(
        &self,
        source: u64,
        generation: u64,
        mut accept: impl FnMut(&RasterKey) -> bool,
    ) -> Vec<(RasterKey, u64, bool)> {
        let state = self.owner.gate.inner.state.lock().unwrap();
        let Some(session) = state.sessions.get(&self.id()) else {
            return Vec::new();
        };
        let from = RasterKey {
            source,
            generation,
            pixels: PixelSize::default(),
            variant: 0,
            crop: Crop::default(),
        };
        let max_px = PixelSize {
            width: u32::MAX,
            height: u32::MAX,
        };
        let to = RasterKey {
            source,
            generation,
            pixels: max_px,
            variant: u32::MAX,
            crop: Crop {
                x: u32::MAX,
                y: u32::MAX,
                full: max_px,
            },
        };
        session
            .entries
            .range(from..=to)
            .filter_map(|(key, entry)| {
                let Phase::Ready { image, .. } = &entry.phase else {
                    return None;
                };
                let pinned = image.output.pins() > 0;
                debug_assert!(entry.requests.is_empty() || pinned);
                ((pinned || entry.optional) && accept(key)).then(|| (*key, entry.bytes(), pinned))
            })
            .collect()
    }
    /// `(unheld_bytes(), potential)` from one accounting snapshot: `potential`
    /// subtracts `releasing` unshared held bytes from resident held charges
    /// before clamping to zero, so over-budget sessions after a shrink never
    /// predict capacity that releasing a crop cannot free.
    pub fn unheld_bytes_releasing(&self, releasing: u64) -> (u64, u64) {
        let s = *self.owner.account.usage.lock().unwrap();
        let budget = self.budget();
        let held = s.resident_bytes.saturating_sub(s.cold_bytes);
        (
            budget.saturating_sub(held),
            budget.saturating_sub(held.saturating_sub(releasing)),
        )
    }
    /// Clones a lease from an already-ready, already-pinned entry whose
    /// resident bytes fit the session budget, taking no subscription slot and
    /// leaving `optional` status unchanged. It delivers an undelivered entry,
    /// as [`Self::take_ready`] does: the delivery cell frees, and the entry
    /// stays indexed while the lease lives, whatever its subscribers do.
    pub fn pin_ready(&self, key: RasterKey) -> Option<RasterLease> {
        let mut state = self.owner.gate.inner.state.lock().unwrap();
        let session = state.sessions.get_mut(&self.id())?;
        if session.closed || session.paused {
            return None;
        }
        let budget = session.account.budget();
        let entry = session.entries.get_mut(&key)?;
        let resident = entry.bytes();
        let Phase::Ready { image, delivery } = &mut entry.phase else {
            return None;
        };
        if image.output.pins() == 0 || resident > budget {
            return None;
        }
        let lease = RasterLease::new(image.clone());
        let released = std::mem::take(delivery);
        entry.touched = identity();
        if entry.retain == Retain::Lent {
            entry.retain = Retain::Held;
        }
        if released {
            session.cells -= 1;
        }
        drop(state);
        if released {
            self.owner.gate.inner.wake.notify();
        }
        Some(lease)
    }
    /// Whether subscribing to `key` for a decode peaking at `peak_bytes` needs
    /// more than currently available plus cold-reclaimable bytes. Returns
    /// `false` when `key` is already decoding, ready, or failed and thus joins
    /// without a new decode reservation.
    pub fn decode_needs_reclaim(&self, key: RasterKey, peak_bytes: u64) -> bool {
        let state = self.owner.gate.inner.state.lock().unwrap();
        let Some(session) = state.sessions.get(&self.id()) else {
            return false;
        };
        if session.entries.get(&key).is_some_and(|e| {
            matches!(
                e.phase,
                Phase::Decoding(_) | Phase::Ready { .. } | Phase::Failed(_)
            )
        }) {
            return false;
        }
        let (budget, used, cold_bytes) = session.account.admission_snapshot();
        peak_bytes.saturating_add(used.saturating_sub(cold_bytes)) > budget
    }
    /// Detach reveal interest from one request without cancelling its view's
    /// subscription. Returns any requests ejected back to ordinary admission
    /// because ordinary pending capacity was full when a queued reveal entry
    /// lost its last reveal interest.
    pub fn detach_reveal(&self, request: RequestId) -> Vec<RequestId> {
        let mut ejected = Vec::new();
        let mut changed = false;
        let mut state = self.owner.gate.inner.state.lock().unwrap();
        if let Some(session) = state.sessions.get_mut(&self.id()) {
            if let Some(binding) = session.requests.get_mut(&request) {
                if binding.reveal {
                    binding.reveal = false;
                    let key = binding.demand.key;
                    changed = true;
                    demote_if_needed(session, key, &mut ejected);
                }
            }
        }
        drop(state);
        if changed {
            self.owner.session_wake.notify_all();
            self.owner.gate.inner.wake.notify();
        }
        ejected
    }
    /// Detach reveal interest from every request in this session (when a
    /// reveal finishes, times out, scrolls, or pauses). Queued reveal entries
    /// take an ordinary slot if free, or are ejected back to ordinary admission
    /// (with their request IDs returned and reporting `QueueFull` on `status`).
    pub fn detach_all_reveals(&self) -> Vec<RequestId> {
        let mut ejected = Vec::new();
        let mut changed = false;
        let mut state = self.owner.gate.inner.state.lock().unwrap();
        if let Some(session) = state.sessions.get_mut(&self.id()) {
            let mut keys = BTreeSet::new();
            for binding in session.requests.values_mut() {
                if binding.reveal {
                    binding.reveal = false;
                    changed = true;
                    keys.insert(binding.demand.key);
                }
            }
            for key in keys {
                demote_if_needed(session, key, &mut ejected);
            }
        }
        drop(state);
        if changed {
            self.owner.session_wake.notify_all();
            self.owner.gate.inner.wake.notify();
        }
        ejected
    }
    /// Take the next ready result whose delivery cell is still occupied,
    /// freeing its delivery cell immediately and pinning a lease for one of
    /// its subscribers. Returns `None` once no delivery cell is ready.
    pub fn take_next_delivery(&self) -> Option<(RequestId, ViewKey, RasterLease)> {
        let mut state = self.owner.gate.inner.state.lock().unwrap();
        let session = state.sessions.get_mut(&self.id())?;
        let key = session
            .entries
            .iter()
            .find(|(_, e)| {
                !e.requests.is_empty() && matches!(e.phase, Phase::Ready { delivery: true, .. })
            })
            .map(|(k, _)| *k)?;
        let entry = session.entries.get_mut(&key)?;
        let req = *entry.requests.iter().next()?;
        let view = session.requests.get(&req)?.demand.view;
        let Phase::Ready { image, delivery } = &mut entry.phase else {
            return None;
        };
        if *delivery {
            *delivery = false;
            session.cells -= 1;
        }
        let lease = RasterLease::new(image.clone());
        entry.touched = identity();
        if entry.retain == Retain::Lent {
            entry.retain = Retain::Held;
        }
        drop(state);
        self.owner.gate.inner.wake.notify();
        Some((req, view, lease))
    }
    /// Monotonic sequence bumped whenever a session's ready results, failures,
    /// budget waits, cancellations, or host-notified barrier changes occur.
    pub fn session_sequence(&self) -> u64 {
        self.owner.session_wake.sequence()
    }
    /// Wake a presenter blocked in [`Self::wait_session_since`] (for example,
    /// when a host header read finishes, fails, or rejects a reveal picture).
    pub fn notify_session(&self) {
        self.owner.session_wake.notify_all();
    }
    /// Sequence-checked monotonic timed wait for any session change since
    /// `observed`. Takes no decode permit and runs no run loop.
    pub fn wait_session_since(&self, observed: u64, timeout: Duration) -> u64 {
        self.owner
            .session_wake
            .wait_since_mod(observed, u64::MAX, timeout)
    }
    /// Same as [`Self::wait_session_since`], comparing the low 48 bits of the
    /// sequence counter (for compact C ABI packing).
    pub fn wait_session_since_mod48(&self, observed_low48: u64, timeout: Duration) -> u64 {
        self.owner
            .session_wake
            .wait_since_mod(observed_low48, 0xFFFF_FFFF_FFFF, timeout)
    }
}

pub(super) fn has_reveal_interest(s: &SessionState, e: &Entry) -> bool {
    e.requests
        .iter()
        .any(|r| s.requests.get(r).is_some_and(|b| b.reveal))
}

pub(super) fn demote_if_needed(s: &mut SessionState, key: RasterKey, ejected: &mut Vec<RequestId>) {
    let Some(entry) = s.entries.get(&key) else {
        return;
    };
    if entry.class != AdmissionClass::Reveal || !matches!(entry.phase, Phase::Queued { .. }) {
        return;
    }
    if has_reveal_interest(s, entry) {
        return;
    }
    if s.pending_in(AdmissionClass::Ordinary) < PENDING_JOBS {
        s.entries.get_mut(&key).unwrap().class = AdmissionClass::Ordinary;
        return;
    }
    let entry = s.entries.remove(&key).unwrap();
    for req in entry.requests {
        if let Some(binding) = s.requests.remove(&req) {
            s.views.remove(&binding.demand.view);
            s.requeued.insert(req, binding.demand.view);
            ejected.push(req);
        }
    }
}
