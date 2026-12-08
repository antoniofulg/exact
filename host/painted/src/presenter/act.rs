//! The person's acts in a painted window (LLP 1123 D6): see `host_dispatch.rs`.

use super::Presenter;
use exact_runner::DataSource;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// The turns an act's settlement takes at most. The bake refuses a change task that feeds itself
/// (`analyze-change-cycle`), so the act's own chain of change tasks ends well within it; the bound
/// stops only a cycle through commands the bake cannot see.
const SETTLE_TURNS: usize = 1024;

impl<D: DataSource> Presenter<D> {
    /// Run `f`, the presenter's handling of one input the person made in the window at
    /// `now_ms`, as their act, then end it and deliver what the renewed budget allows. The
    /// timers due by `now_ms` and the commands their commits issued run first, as their own
    /// work; the commands the act's own commits issue run within it, so the focus a handler's
    /// `focus(...)` moves is the act's. A shell that marks its input calls it around each such
    /// input; elsewhere, or within an act, it only runs `f`.
    pub fn person<T>(&mut self, now_ms: f64, f: impl FnOnce(&mut Self) -> T) -> T {
        if !self.host.may_open_act() {
            return f(self);
        }
        if let Some(error) = self.settle(now_ms) {
            self.host.log(error);
        }
        self.host.open_act();
        let out = f(self);
        self.run_commands_now();
        self.end_act(now_ms);
        out
    }

    /// Run `f` as [`Self::person`] does when `persons` says the shell identifies the input as the
    /// person's, and otherwise only run it.
    pub fn person_if<T>(
        &mut self,
        now_ms: f64,
        persons: bool,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        match persons {
            true => self.person(now_ms, f),
            false => f(self),
        }
    }

    /// Run `f`, a change the person makes to the window that is not an input to its content, as
    /// a resize of it: what it starts carries no lineage, and its end renews the budget once its
    /// layout has settled (LLP 1123 D6). A shell that marks its input calls it around each;
    /// elsewhere, or within an act, it only runs `f`.
    pub fn person_changed<T>(&mut self, now_ms: f64, f: impl FnOnce(&mut Self) -> T) -> T {
        let ends = self.host.may_open_act();
        if ends {
            self.host.renew_at_end(true);
        }
        let out = f(self);
        if ends {
            self.end_act(now_ms);
        }
        out
    }

    /// The window's size or scale changed, as [`Self::person_changed`] says: the same size at the
    /// same scale is no change, and renews nothing, nor does a size or scale the presenter refuses.
    pub fn person_resized(
        &mut self,
        now_ms: f64,
        (width, height): (f32, f32),
        scale: f32,
    ) -> Option<String> {
        // Only a change the presenter installed renews: a refused size or scale changes nothing
        let (before, ends) = ((self.viewport, self.brush.scale), self.host.may_open_act());
        if !ends {
            return self.resize_scaled(width, height, scale);
        }
        self.host.renew_at_end(true);
        let out = self.resize_scaled(width, height, scale);
        match (self.viewport, self.brush.scale) != before {
            true => self.end_act(now_ms),
            false => self.host.renew_at_end(false),
        }
        out
    }

    /// The window's size, scale, display mode or title-bar area changed by the person or the
    /// system, as [`Self::person_changed`] says: no change, or a refused update, renews nothing.
    pub fn person_window_display(
        &mut self,
        now_ms: f64,
        viewport: (f32, f32),
        scale: f32,
        mode: exact_runner::viewport::DisplayMode,
        area: Option<exact_kernel::Rect>,
    ) -> Option<String> {
        let state = |p: &Self| {
            (
                p.viewport,
                p.brush.scale,
                p.host.runner().viewport().preferences.display_mode,
                p.host.kernel().env().titlebar_area,
            )
        };
        let (before, ends) = (state(self), self.host.may_open_act());
        if !ends {
            return self.set_window_display(viewport, scale, mode, area);
        }
        self.host.renew_at_end(true);
        let out = self.set_window_display(viewport, scale, mode, area);
        match out.is_none() && state(self) != before {
            true => self.end_act(now_ms),
            false => self.host.renew_at_end(false),
        }
        out
    }

    /// A mobile window's size, scale, bars, cutout, keyboard or folding feature changed: a change
    /// of size, scale, bars, cutout or hinge renews the budget once its layout has settled, while
    /// a keyboard-only change renews nothing (LLP 1123 D6).
    #[cfg(any(target_os = "android", test))]
    pub fn person_window(
        &mut self,
        now_ms: f64,
        scale: Option<f32>,
        fold: (i32, i32, [f32; 2]),
        window: super::Window,
    ) -> Option<String> {
        let before = (self.window.window, self.window.feature, self.brush.scale);
        let ends = self.host.may_open_act();
        if ends {
            self.host.renew_at_end(true);
        }
        let mut error = None;
        let scale_changed = scale.is_some_and(|s| s.is_finite() && s > 0.0 && s != before.2);
        if let Some(s) = scale.filter(|_| scale_changed) {
            error = self.set_scale(s);
        }
        self.folding_feature(fold.0, fold.1, fold.2);
        let epoch = self.host.kernel().epoch();
        error = error.or(self.set_window(window));
        // Re-layout when scale changed while point dimensions and insets happened to match
        if scale_changed && self.host.kernel().epoch() == epoch {
            let (w, h) = self.viewport;
            error = error.or(self.resize(w, h));
        }
        if ends {
            let changed = scale_changed
                || self.window.feature != before.1
                || before.0.is_some_and(|prev| {
                    (prev.size, prev.bars, prev.cutout) != (window.size, window.bars, window.cutout)
                });
            match changed {
                true => self.end_act(now_ms),
                false => self.host.renew_at_end(false),
            }
        }
        error
    }

    /// Run `f`, work within the person's act that is not theirs, as a followed link's or a Back's
    /// navigation (LLP 1123 D6): its dispatches, and what their receipts dispatch, carry no mark.
    pub(crate) fn not_the_persons<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let act = self.host.suspend_act();
        let out = f(self);
        self.host.resume_act(act);
        out
    }

    /// Run `f`, work that carries an identified input's lineage, with the person's act's mark, so
    /// that what it dispatches keeps that lineage; it ends no act.
    pub(super) fn with_the_persons_mark<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let act = self.host.suspend_act();
        self.host.resume_act(self.host.marks_acts());
        let out = f(self);
        self.host.resume_act(act);
        out
    }

    /// Run `f` with the lineage `act` captured when deferred work began: marked if it came from a
    /// person's act, bare otherwise, so unrelated open acts neither lend nor strip lineage.
    pub(super) fn with_lineage<T>(&mut self, act: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        match act {
            true => self.with_the_persons_mark(f),
            false => self.not_the_persons(f),
        }
    }

    /// End the act, then deliver what the renewed budget allows at the layout it left. The work
    /// due by `now_ms`, or by the latest time the act's commits took, the act's own held
    /// dispatches among it, lands first through the presenter's own path with the commands it
    /// issues, and the end follows their effects.
    fn end_act(&mut self, now_ms: f64) {
        let settled = self.settle(now_ms);
        // (on a live clock the act's commits sample later times, and the end follows the last)
        let now_ms = now_ms.max(self.host.runner().now_ms());
        self.collections_end_act();
        // A refusal among the work ahead of the end does not stop it: the end lands behind it
        let mut error = None;
        let closed = self.host.close_act(now_ms);
        let ended = closed.as_ref().map(|(_, ended)| Arc::clone(ended));
        if let Some((mut advanced, ended)) = closed {
            loop {
                let again = advanced.needs_apply && !ended.load(Ordering::Relaxed);
                error = error.or(self.apply_advance(now_ms, advanced));
                self.run_commands_now();
                if !again {
                    break;
                }
                advanced = self.host.runner_mut().advance_timed(now_ms);
            }
        }
        self.host.renew_at_end(false);
        self.host.keep_held_end(ended);
        let after = self.after_commit();
        if let Some(error) = settled.or(error).or(after) {
            self.host.log(error);
        }
    }

    /// Advance to `now_ms`, then land what the work since made due, until nothing waits that is
    /// due by then or by the latest time a commit since took on a live clock, and no command
    /// waits, applying each batch the runner yields and running the commands it issues. Only the
    /// first turn fires timers: one that comes due later, a repeating timer's next tick among
    /// them, is the timer's own work and runs at the timer loop's next turn, as does work left at
    /// the bound. What the presenter dispatches in applying a batch is no act's; a command runs as
    /// its issuing commit's.
    fn settle(&mut self, now_ms: f64) -> Option<String> {
        let mut error = None;
        let mut cutoff = now_ms;
        for turn in 0..SETTLE_TURNS {
            let (advanced, yielded) = self.not_the_persons(|p| match turn {
                0 => p.advance_yielding(cutoff),
                _ => p.land_yielding(now_ms),
            });
            self.run_commands_now();
            error = error.or(advanced);
            let later = self.host.runner().now_ms();
            if !yielded && later <= cutoff && self.commands.is_empty() {
                return error;
            }
            cutoff = cutoff.max(later);
        }
        error.or(Some(format!(
            "the person's act settled nothing in {SETTLE_TURNS} turns, so its end goes before the \
             rest: a cycle runs through its commands (LLP 1123 D6)"
        )))
    }
}

#[cfg(test)]
#[path = "act_tests.rs"]
mod tests;
