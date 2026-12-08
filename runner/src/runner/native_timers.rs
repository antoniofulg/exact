//! Independent platform timer delivery; virtual clocks retain the ordinary scheduler.
use super::completion::{Identity, Owner};
use super::*;
use std::sync::OnceLock;

/// An ordinary timer whose native callback owns its live firing.
#[derive(Clone, Debug, PartialEq)]
pub struct NativeTimer {
    /// Scheduler row to deliver, stable for this arming generation.
    pub index: u32,
    /// Arming generation; a cancelled callback cannot fire a replacement.
    pub generation: u64,
    /// Nominal next firing in the runner's clock domain.
    pub due_ms: f64,
    /// Authored interval, including a one-shot's initial delay.
    pub interval_ms: u32,
    /// Authored tolerance, passed unchanged to the platform.
    pub tolerance_ms: u32,
    /// Whether the timer fires once.
    pub once: bool,
}

impl<D: DataSource> Runner<D> {
    /// Give live ordinary millisecond timers to independent native timers.
    /// Frame tasks, admission waits and internal deadlines keep their own paths.
    pub fn use_native_timers(&mut self, enabled: bool) {
        self.clock.native_timers = enabled;
    }

    /// Whether independent native timer delivery is configured.
    pub fn uses_native_timers(&self) -> bool {
        self.clock.native_timers
    }

    pub(super) fn native_timer(&self, i: usize) -> bool {
        self.clock.native_timers
            && self.clock_live()
            && !self.timer_row(i).frame
            && !self.timer_row(i).change
            && self.timer_row(i).wait == 0
    }

    /// Current native timer instances. Repeats retain their arming generation.
    pub fn native_timers(&self) -> Vec<NativeTimer> {
        if self.poisoned || self.invocation_stops_timers() {
            return Vec::new();
        }
        self.timers
            .iter()
            .enumerate()
            .filter(|(i, t)| self.native_timer(*i) && t.next_ms.is_finite())
            .map(|(i, t)| {
                t.completion.get_or_init(|| {
                    CompletionReply::callback(
                        self.completion_identity
                            .get_or_init(Identity::default)
                            .clone(),
                        i as u64,
                        Owner::NativeTimer {
                            index: i as u32,
                            generation: t.generation,
                        },
                    )
                });
                NativeTimer {
                    index: i as u32,
                    generation: t.generation,
                    due_ms: t.next_ms,
                    interval_ms: self.timer_interval_ms(i),
                    tolerance_ms: self.timer_row(i).tolerance_ms,
                    once: self.timer_row(i).once,
                }
            })
            .collect()
    }

    /// The reusable authority for this native timer's arming generation.
    /// Repeated snapshots share it; rearming binds a new subscription.
    pub fn native_timer_completion(
        &self,
        index: u32,
        generation: u64,
    ) -> Option<CompletionSubscription> {
        let timer = self.timers.get(index as usize)?;
        if timer.generation != generation {
            return None;
        }
        timer.completion.get()?.subscription()
    }

    /// Deliver only the native timer whose callback ran. Other due native
    /// timers remain the platform's; inputs and frame callbacks do not pull them in.
    pub fn fire_native_timer(&mut self, index: u32, generation: u64, cutoff: f64) -> Advanced {
        let capability = self
            .timers
            .get(index as usize)
            .filter(|timer| timer.generation == generation)
            .and_then(|timer| timer.completion.get())
            .and_then(CompletionReply::delivery);
        let Some(capability) = capability else {
            return self.fire_native_timer_now(index, generation, cutoff);
        };
        let delivered = self.deliver(
            capability,
            Completion::NativeTimer {
                index,
                generation,
                cutoff,
            },
        );
        let mut result = Advanced {
            receipts: Vec::new(),
            now_ms: self.now_ms,
            error: None,
            stopped_on_request: false,
            needs_apply: false,
        };
        match delivered {
            Ok(Some(receipt)) => result.receipts.push(Timed {
                at_ms: self.now_ms,
                receipt,
            }),
            Ok(None) => {}
            Err(error) => result.error = Some(error),
        }
        result
    }

    pub(super) fn fire_native_timer_now(
        &mut self,
        index: u32,
        generation: u64,
        cutoff: f64,
    ) -> Advanced {
        let mut result = Advanced {
            receipts: Vec::new(),
            now_ms: self.now_ms,
            error: None,
            stopped_on_request: false,
            needs_apply: false,
        };
        let i = index as usize;
        if self.poisoned
            || self.invocation_stops_timers()
            || self
                .timers
                .get(i)
                .is_none_or(|t| !t.next_ms.is_finite() || t.generation != generation)
            || !self.native_timer(i)
        {
            return result;
        }
        if !cutoff.is_finite() || cutoff > MAX_CLOCK_MS {
            result.error = Some(if cutoff.is_finite() {
                RunnerError::ClockOutOfRange
            } else {
                RunnerError::NonFiniteClock
            });
            return result;
        }
        let nominal = self.timers[i].next_ms;
        if cutoff < nominal {
            return result;
        }
        self.receive_announced();
        self.now_ms = self.now_ms.max(cutoff);
        match self.fire_timer(i, nominal, self.now_ms, cutoff, false) {
            Ok(receipt) => result.receipts.extend(receipt.map(|receipt| Timed {
                at_ms: self.now_ms,
                receipt,
            })),
            Err(e) => {
                let what = format!(
                    "native timer {} ({})",
                    i,
                    self.plan
                        .str(self.plan.action(self.timer_row(i).action).name)
                );
                let failed = Err(e);
                self.log_outcome(&what, &failed, false);
                result.error = failed.err();
            }
        }
        result.now_ms = self.now_ms;
        result
    }
}

#[derive(Clone)]
pub(super) struct Timer {
    pub(super) site: usize,
    /// Creation order within a declaration, independent of recycled scheduler rows.
    pub(super) instance: u64,
    pub(super) owner: Option<std::rc::Weak<std::cell::RefCell<vm::Owned>>>,
    pub(super) path: String,
    /// The next due time; infinite once a one-shot timer has fired, and
    /// while a gated task is idle (LLP 1092 D8); a frame task's next
    /// virtual frame (LLP 1073 D3), `virtual_frame(base, k)`.
    pub(super) next_ms: f64,
    /// Whether the task's gate holds (always, for `mount`).
    pub(super) armed: bool,
    /// Armed interval in milliseconds (`row.interval_ms` for literal timers,
    /// evaluated delay for computed `after`, 0 when idle / frame / change).
    pub(super) interval_ms: u32,
    pub(super) generation: u64,
    pub(super) completion: OnceLock<CompletionReply>,
    /// The key it was armed with (`key=`), as `for` compares keys.
    pub(super) key: Option<String>,
    /// A frame task's last presented frame (or mount) …
    pub(super) base: f64,
    /// … and which virtual frame after it is next.
    pub(super) k: u32,
    /// The cause of the commit that armed it, which it fires under (LLP
    /// 1133.023 D7a): a countdown a background action starts stays that
    /// action's.
    pub(super) cause: super::provenance::Cause,
}

/// Equal when the timer would fall due at the same time: the reply its
/// completion is bound to is where a result goes, not when.
impl PartialEq for Timer {
    fn eq(&self, other: &Self) -> bool {
        self.site == other.site
            && self.instance == other.instance
            && self.path == other.path
            && match (&self.owner, &other.owner) {
                (Some(a), Some(b)) => a.ptr_eq(b),
                (None, None) => true,
                _ => false,
            }
            && self.next_ms == other.next_ms
            && self.armed == other.armed
            && self.interval_ms == other.interval_ms
            && self.generation == other.generation
            && self.key == other.key
            && self.base == other.base
            && self.k == other.k
    }
}
