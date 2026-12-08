//! Fault-table snapshots and sharing across in-process reloads and candidate boots.

use super::{table_spec, Faults, FetchFault};
use crate::{DataSource, Runner};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_ARM: AtomicU64 = AtomicU64::new(1);

pub(super) fn next_arm() -> u64 {
    let id = NEXT_ARM.fetch_add(1, Ordering::Relaxed);
    debug_assert!(id != 0, "fault arm id wrapped");
    id
}

/// Point-in-time fault table snapshot for booting a candidate runner, tying
/// each entry to its arming id so [`Runner::share_faults_spent`] never charges
/// a candidate's hits to a rule re-armed in the live table before commit.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FaultSnapshot {
    spec: String,
    arms: Vec<u64>,
}

impl FaultSnapshot {
    pub(crate) fn from_parts(spec: String, arms: Vec<u64>) -> Self {
        Self { spec, arms }
    }

    pub(crate) fn into_parts(self) -> (String, Vec<u64>) {
        (self.spec, self.arms)
    }

    /// The launch spec of the table when this snapshot was taken.
    pub fn spec(&self) -> &str {
        &self.spec
    }
}

impl Faults {
    /// Snapshot the table's launch spec and each entry's arming id under one
    /// lock, for booting a candidate runner beside a live session.
    pub fn snapshot(&self) -> FaultSnapshot {
        let table = self.table();
        FaultSnapshot {
            spec: table_spec(&table),
            arms: table.iter().map(|f| f.arm).collect(),
        }
    }
}

impl<D: DataSource> Runner<D> {
    /// Share the live fault table with the executor's long-poll attempts.
    /// Their journal lines join the runner's at its next pump.
    pub fn fetch_fault(&self) -> FetchFault {
        let faults = self.faults.clone();
        Arc::new(move |url| {
            if !faults.take(url) {
                return None;
            }
            let message = format!("fetch failed (driver fault): {url}");
            let mut lines = faults.lines.lock().unwrap_or_else(|e| e.into_inner());
            lines.push_back(message.clone());
            if lines.len() > crate::runner::JOURNAL_RING {
                lines.pop_front();
            }
            Some(message)
        })
    }

    /// Take over the live table of the session this runner replaces in the
    /// same process. The old executor's long polls take from that table until
    /// they are let go, so a fault one takes after the reload carried the
    /// table stays spent here; what this runner's own table counted since it
    /// was parsed (results its boot kept, faults it took) is added to the live
    /// table: its failures to the rule's count across armings, its hits and
    /// spent uses only to a rule still under the arming it counted them against.
    pub fn share_faults(&mut self, live: &Faults) {
        self.take_fault_logs();
        if !Arc::ptr_eq(&self.faults.entries, &live.entries) {
            let (mine, mut table) = (self.faults.table(), live.table());
            for now in mine.iter() {
                let Some(was) =
                    (self.faults.parsed.iter()).find(|f| f.same(now) && f.arm == now.arm)
                else {
                    continue;
                };
                debug_assert!(now.hits >= was.hits && now.failure_hits >= was.failure_hits);
                let dhits = now.hits.saturating_sub(was.hits);
                let dfail = now.failure_hits.saturating_sub(was.failure_hits);
                let spent = was
                    .left
                    .zip(now.left)
                    .map_or(0, |(b, c)| b.saturating_sub(c));
                if dhits == 0 && dfail == 0 && spent == 0 {
                    continue;
                }
                if let Some(f) = table.iter_mut().find(|l| l.arm == was.arm) {
                    f.hits = f.hits.saturating_add(dhits);
                    f.failure_hits = f.failure_hits.saturating_add(dfail);
                    f.left = f.left.map(|n| n.saturating_sub(spent));
                } else if dfail > 0 {
                    if let Some(f) = table.iter_mut().find(|l| l.same(now)) {
                        f.failure_hits = f.failure_hits.saturating_add(dfail);
                    }
                }
            }
        }
        self.faults = live.share_table();
    }

    /// [`Runner::share_faults`] for a runner that booted on a copy of `live`
    /// captured in `booted_on`: counts spent during boot are merged only into
    /// the exact armings `booted_on` captured, beside what the old executor
    /// took meanwhile. A rule re-armed in `live` before commit keeps its own
    /// count and hits; only cumulative `failure_hits` carries over.
    pub fn share_faults_spent(&mut self, live: &Faults, booted_on: &FaultSnapshot) {
        self.take_fault_logs();
        let copy = std::mem::replace(&mut self.faults, live.share_table());
        if Arc::ptr_eq(&copy.entries, &live.entries) {
            return;
        }
        let base = Faults::parse(booted_on.spec()).expect("a table's own spec parses");
        let (base, copy, mut table) = (base.table(), copy.table(), live.table());
        assert!(base.len() == copy.len());
        for (idx, (c, b)) in copy.iter().zip(base.iter()).enumerate() {
            assert!(
                c.family == b.family
                    && c.prefix == b.prefix
                    && c.method == b.method
                    && c.hits >= b.hits
                    && c.failure_hits >= b.failure_hits
            );
            let (dhits, dfail) = (c.hits - b.hits, c.failure_hits - b.failure_hits);
            let spent = b.left.zip(c.left).map_or(0, |(b, c)| b - c);
            if dhits == 0 && dfail == 0 && spent == 0 {
                continue;
            }
            let arm = booted_on.arms.get(idx).copied();
            if let Some(l) = arm.and_then(|id| table.iter_mut().find(|l| l.arm == id)) {
                l.hits = l.hits.saturating_add(dhits);
                l.failure_hits = l.failure_hits.saturating_add(dfail);
                l.left = l.left.map(|n| n.saturating_sub(spent));
            } else if dfail > 0 {
                if let Some(l) = table.iter_mut().find(|l| l.same(b)) {
                    l.failure_hits = l.failure_hits.saturating_add(dfail);
                }
            }
        }
    }

    /// Drain executor fault messages before a pump or an agent inspection.
    pub fn take_fault_logs(&mut self) {
        let lines =
            std::mem::take(&mut *self.faults.lines.lock().unwrap_or_else(|e| e.into_inner()));
        for line in lines {
            self.log(line);
        }
    }
}
