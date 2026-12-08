//! What another thread's interrupt reaches (LLP 1048.000 D10): the module's
//! live runtime, if one is up, and whether an interrupt is outstanding.

use crate::engine::{Engine, Raw};
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Watch {
    engine: Mutex<Option<Raw>>,
    interrupted: AtomicBool,
}

/// Runs `work` with an interruptible deadline on `watch`, returning `(output,
/// timed_out)`. Wakes and joins the watchdog immediately when `work` finishes.
pub(crate) fn run_with_deadline<T>(
    watch: Arc<Watch>,
    limit: Duration,
    work: impl FnOnce() -> T,
) -> (T, bool) {
    let state = Arc::new((Mutex::new((false, false)), Condvar::new()));
    let thread_state = state.clone();
    let handle = std::thread::spawn(move || {
        let (lock, cvar) = &*thread_state;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let started = Instant::now();
        while !guard.0 {
            let Some(left) = limit.checked_sub(started.elapsed()) else {
                guard.1 = true;
                drop(guard);
                watch.trigger();
                return;
            };
            let (next, result) = cvar
                .wait_timeout(guard, left)
                .unwrap_or_else(|e| e.into_inner());
            guard = next;
            if !guard.0 && result.timed_out() && started.elapsed() >= limit {
                guard.1 = true;
                drop(guard);
                watch.trigger();
                return;
            }
        }
    });
    let output = work();
    let timed_out = {
        let (lock, cvar) = &*state;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        guard.0 = true;
        cvar.notify_one();
        guard.1
    };
    let _ = handle.join();
    (output, timed_out)
}

impl Watch {
    /// Stop the call running now, or the next one to start: Hermes raises
    /// the interrupt at its next async break check. The lock keeps the
    /// runtime alive while it is triggered.
    pub(crate) fn trigger(&self) {
        let engine = self.lock();
        self.interrupted.store(true, Ordering::SeqCst);
        if let Some(raw) = *engine {
            raw.interrupt();
        }
    }

    /// Whether an interrupt is currently pending.
    pub(crate) fn is_interrupted(&self) -> bool {
        self.interrupted.load(Ordering::Acquire)
    }

    /// Whether an interrupt ended the call that just failed. Taking it lets
    /// the next call run.
    pub(crate) fn take(&self) -> bool {
        self.interrupted.swap(false, Ordering::SeqCst)
    }

    fn lock(&self) -> MutexGuard<'_, Option<Raw>> {
        self.engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// An engine its watch reaches from the moment it exists until just before
/// it is destroyed. An interrupt that came first stops its first execution.
pub(crate) struct Watched {
    engine: Engine,
    watch: Arc<Watch>,
}

impl Watched {
    pub(crate) fn new(engine: Engine, watch: Arc<Watch>) -> Watched {
        let raw = engine.raw();
        let mut attached = watch.lock();
        *attached = Some(raw);
        if watch.interrupted.load(Ordering::SeqCst) {
            raw.interrupt();
        }
        drop(attached);
        Watched { engine, watch }
    }
}

impl Deref for Watched {
    type Target = Engine;
    fn deref(&self) -> &Engine {
        &self.engine
    }
}

impl DerefMut for Watched {
    fn deref_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        // Before the engine's own drop destroys the runtime: an interrupt
        // holding the lock finishes first, and none reaches it after.
        let mut attached = self.watch.lock();
        if *attached == Some(self.engine.raw()) {
            *attached = None;
        }
    }
}
