//! Whether a RichEdit field is composing (`d3d11::fields`). The message hook
//! dispatches each IME message to the focused field while it holds every
//! field; a synchronous IME message can arrive inside that dispatch, where
//! the hook cannot take them again and leaves the message to Windows. An end
//! of composition that arrives so is kept and applied when the outer call
//! has dispatched, so no composition outlives its end. [`Reports`] keeps
//! each composition's end, and the edit before each start, apart until the
//! presenter reads the field.

use std::cell::Cell;

/// `WM_IME_STARTCOMPOSITION`
/// (<https://learn.microsoft.com/windows/win32/intl/wm-ime-startcomposition>).
pub const START: u32 = 0x010D;
/// `WM_IME_ENDCOMPOSITION`
/// (<https://learn.microsoft.com/windows/win32/intl/wm-ime-endcomposition>).
pub const END: u32 = 0x010E;

/// Whether a field that composed `composing` composes, at each state it
/// passes through in order, once `message` has been dispatched to it:
/// `accepted` when the control took the message without error, `ended` when
/// an end arrived while the hook held the fields. A start begins a
/// composition only if the control accepted it; one that an end arrived
/// inside begins and then ends, so it is reported though it changed
/// nothing. An end finishes one whatever the control answered.
pub fn after(
    composing: bool,
    message: u32,
    accepted: bool,
    ended: bool,
) -> impl Iterator<Item = bool> {
    let composes = !ended
        && match message {
            END => false,
            START => accepted,
            _ => composing,
        };
    // A start the control accepted that an end arrived inside.
    (message == START && accepted && !composing && !composes)
        .then_some(true)
        .into_iter()
        .chain([composes])
}

/// One report of a field: its place among every field's reports on this
/// thread, its state `S`, whether it composes after it and whether a
/// composition began since the report before.
#[derive(Debug, PartialEq)]
pub struct Report<S> {
    pub order: u64,
    pub state: S,
    pub composing: bool,
    pub began: bool,
}

impl<S> Report<S> {
    /// The same report with its state mapped by `f`.
    pub fn map<T>(self, f: impl FnOnce(S) -> T) -> Report<T> {
        Report {
            order: self.order,
            state: f(self.state),
            composing: self.composing,
            began: self.began,
        }
    }
}

thread_local! {
    /// The order of the next report made on this thread, the window's,
    /// where every field's editor lives.
    static NEXT: Cell<u64> = const { Cell::new(0) };
}

/// The order of a report made now.
pub(crate) fn next() -> u64 {
    NEXT.with(|next| {
        let order = next.get();
        next.set(order + 1);
        order
    })
}

/// How many reports this thread has made: a read made when it was this
/// many took every one.
pub fn made() -> u64 {
    NEXT.with(Cell::get)
}

/// Every field's reports, keyed by `K`, in the order they were made, so a
/// field's commit precedes the click that took its focus whichever field
/// holds the lower key.
pub fn in_order<K: Copy, S>(
    fields: impl IntoIterator<Item = (K, Vec<Report<S>>)>,
) -> Vec<(K, Report<S>)> {
    let mut reports: Vec<_> = (fields.into_iter())
        .flat_map(|(key, reports)| reports.into_iter().map(move |report| (key, report)))
        .collect();
    reports.sort_unstable_by_key(|(_, report)| report.order);
    reports
}

/// What one field reports between two reads. Each composition's end is
/// reported apart, with the state `S` it left (the field's text and
/// selection), so each end carries its own text however many compositions
/// begin and end between two reads; so is an edit a composition's start
/// follows, which does not compose. The field's state is reported again
/// only where it changed after the last of these.
pub struct Reports<S> {
    composing: bool,
    /// A composition began since the last report.
    began: bool,
    /// The order of the field's last change since its last report; an end
    /// is a report.
    changed: Option<u64>,
    /// The reports kept since the last read: each composition's end, and
    /// the state before each start that followed an unread change.
    kept: Vec<Report<S>>,
}

/// Which of a field's states a report carries ([`Reports::set`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    /// What the control holds now: where a composition ends.
    Now,
    /// What it held after its last change: where a composition begins after
    /// a change the last read did not take. The message that began the
    /// composition may have changed the control since, as RichEdit does
    /// with a commit and an end nested inside the start.
    Change,
}

/// The reports kept between two reads. A field is read once it holds half
/// as many ([`Reports::backlogged`]), leaving room for the ones a message
/// and a repaint can make before that read. Past the bound, reached only
/// while the presenter is busy and cannot read, a report is merged into the
/// one before it, as a single composition.
const KEPT: usize = 16;

impl<S> Default for Reports<S> {
    fn default() -> Self {
        Self {
            composing: false,
            began: false,
            changed: None,
            kept: Vec::new(),
        }
    }
}

impl<S> Reports<S> {
    /// Whether the field composes now.
    pub fn composing(&self) -> bool {
        self.composing
    }

    /// Whether the field has a report the last read did not take: until
    /// then, what it holds is the field's own.
    pub fn unread(&self) -> bool {
        self.changed.is_some() || !self.kept.is_empty()
    }

    /// Whether the field holds so many reports that it must be read before
    /// it can end more compositions.
    pub fn backlogged(&self) -> bool {
        self.kept.len() >= KEPT / 2
    }

    /// The field's state changed: the next read reports it.
    pub fn change(&mut self) {
        self.changed = Some(next());
    }

    /// The field composes `now`. `state` reads what it holds where a
    /// composition ends, which that end reports ([`At::Now`]), or what an
    /// edit the last read did not take left where one begins after it, which
    /// is reported apart so the start follows it ([`At::Change`]); a
    /// composition that begins is a change.
    pub fn set(&mut self, now: bool, state: impl FnOnce(At) -> S) {
        match (self.composing, now) {
            (true, false) => {
                let end = Report {
                    order: next(),
                    state: state(At::Now),
                    composing: false,
                    began: std::mem::take(&mut self.began),
                };
                self.keep(end);
            }
            (false, true) => {
                if let Some(order) = self.changed {
                    debug_assert!(!self.began);
                    let state = state(At::Change);
                    self.keep(Report {
                        order,
                        state,
                        composing: false,
                        began: false,
                    });
                }
                self.began = true;
                self.change();
            }
            _ => {}
        }
        self.composing = now;
        debug_assert!(self.kept.len() <= KEPT);
    }

    /// Keep `report` for the next read; past the bound it is merged into
    /// the one before it.
    fn keep(&mut self, report: Report<S>) {
        let full = self.kept.len() == KEPT;
        match self.kept.last_mut() {
            Some(last) if full => {
                last.order = report.order;
                last.state = report.state;
                last.began |= report.began;
            }
            _ => self.kept.push(report),
        }
        self.changed = None;
    }

    /// The reports since the last read, oldest first: each kept, then
    /// `now`, the state the field holds, where it changed since.
    pub fn take(&mut self, now: impl FnOnce() -> S) -> Vec<Report<S>> {
        let mut reports = std::mem::take(&mut self.kept);
        if let Some(order) = self.changed.take() {
            reports.push(Report {
                order,
                state: now(),
                composing: self.composing,
                began: std::mem::take(&mut self.began),
            });
        }
        debug_assert!(!self.unread());
        debug_assert!(reports.is_sorted_by_key(|report| report.order));
        reports
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each report's state, whether it composes and whether one began.
    fn states<S>(reports: Vec<Report<S>>) -> Vec<(S, bool, bool)> {
        (reports.into_iter())
            .map(|report| (report.state, report.composing, report.began))
            .collect()
    }

    #[test]
    fn each_composition_between_two_reads_ends_with_its_own_text() {
        let mut r = Reports::default();
        r.set(true, |_| unreachable!());
        r.set(false, |_| "日");
        r.set(false, |_| unreachable!());
        r.set(true, |_| unreachable!());
        r.set(false, |_| "日本");
        r.set(true, |_| unreachable!());
        assert!(r.composing());
        r.change();
        assert_eq!(
            states(r.take(|| "日本か")),
            [
                ("日", false, true),
                ("日本", false, true),
                ("日本か", true, true)
            ]
        );
        r.change();
        assert_eq!(states(r.take(|| "日本かな")), [("日本かな", true, false)]);
        r.set(false, |_| "日本仮名");
        assert_eq!(
            states(r.take(|| unreachable!())),
            [("日本仮名", false, false)]
        );
        assert!(r.take(|| unreachable!()).is_empty());
    }

    #[test]
    fn an_end_is_the_last_report_until_the_field_changes_again() {
        let mut r = Reports::default();
        r.set(true, |_| unreachable!());
        assert!(r.unread(), "a composition that begins is reported");
        r.change();
        r.set(false, |_| "日");
        assert!(r.unread());
        assert_eq!(states(r.take(|| unreachable!())), [("日", false, true)]);
        assert!(!r.unread());
        r.set(true, |_| unreachable!());
        r.set(false, |_| "日本");
        r.change();
        assert_eq!(
            states(r.take(|| "日本x")),
            [("日本", false, true), ("日本x", false, false)]
        );
    }

    #[test]
    fn an_edit_a_composition_begins_after_is_reported_apart_before_it() {
        let mut r = Reports::default();
        r.change();
        let before = made();
        r.set(true, |_| "a");
        r.change();
        assert_eq!(
            states(r.take(|| "aに")),
            [("a", false, false), ("aに", true, true)]
        );
        assert_eq!(made(), before + 2, "the edit keeps its own order");
        // With every edit read, a start reports nothing apart.
        r.set(false, |_| "a日");
        r.set(true, |_| unreachable!());
        assert_eq!(
            states(r.take(|| "a日")),
            [("a日", false, false), ("a日", true, true)]
        );
    }

    #[test]
    fn a_field_asks_to_be_read_well_before_its_ends_reach_the_bound() {
        let mut r = Reports::default();
        let mut ended = 0;
        while !r.backlogged() {
            r.set(true, |_| unreachable!());
            r.set(false, |_| ended);
            ended += 1;
        }
        assert!(ended < KEPT - 2, "{ended}");
        let reports = states(r.take(|| unreachable!()));
        assert_eq!(
            reports,
            (0..ended).map(|n| (n, false, true)).collect::<Vec<_>>()
        );
        assert!(!r.backlogged());
    }

    #[test]
    fn ends_past_the_bound_are_reported_with_the_one_before() {
        let mut r = Reports::default();
        for n in 0..=KEPT {
            r.set(true, |_| unreachable!());
            r.set(false, |_| n);
        }
        let reports = states(r.take(|| unreachable!()));
        assert_eq!(reports.len(), KEPT);
        assert_eq!(reports[KEPT - 2], (KEPT - 2, false, true));
        assert_eq!(reports[KEPT - 1], (KEPT, false, true));
    }

    #[test]
    fn every_fields_reports_come_in_the_order_they_were_made() {
        // Field 2 commits, then clicks give the focus to field 1, back to 2
        // and to 1 again, each a change of the field that loses it and then
        // of the one that gains it: field 2's end precedes field 1's focus,
        // and the field that gained it last is reported last.
        let (mut one, mut two) = (Reports::default(), Reports::default());
        two.set(true, |_| unreachable!());
        two.set(false, |_| "日");
        two.change();
        one.change();
        one.change();
        two.change();
        two.change();
        one.change();
        let reports = in_order([(1, one.take(|| "focus")), (2, two.take(|| "blur"))]);
        let reports: Vec<_> = (reports.into_iter())
            .map(|(field, report)| (field, report.state))
            .collect();
        assert_eq!(reports, [(2, "日"), (2, "blur"), (1, "focus")]);
    }

    #[test]
    fn a_retired_fields_retirement_follows_what_it_reported() {
        // Field 1 composes and is retired (`d3d11::fields`), then field 2
        // changes: field 1's state, its retirement (`None`), field 2's.
        let (mut one, mut two) = (Reports::default(), Reports::default());
        one.set(true, |_| unreachable!());
        let mut retired: Vec<_> = (one.take(|| "に").into_iter())
            .map(|report| report.map(Some))
            .collect();
        retired.push(Report {
            order: next(),
            state: None,
            composing: false,
            began: false,
        });
        two.change();
        let two = (two.take(|| "x").into_iter()).map(|report| report.map(Some));
        let reports = in_order([(2, two.collect()), (1, retired)]);
        let reports: Vec<_> = (reports.into_iter())
            .map(|(field, report)| (field, report.state, report.composing))
            .collect();
        assert_eq!(
            reports,
            [
                (1, Some("に"), true),
                (1, None, false),
                (2, Some("x"), false)
            ]
        );
    }

    const KEYDOWN: u32 = 0x0100;
    const COMPOSITION: u32 = 0x010F;

    #[test]
    fn no_composition_outlives_its_end_or_a_start_the_control_refused() {
        let after = |composing, message, accepted, ended| {
            after(composing, message, accepted, ended).collect::<Vec<_>>()
        };
        assert_eq!(after(false, START, true, false), [true]);
        assert_eq!(
            after(false, START, false, false),
            [false],
            "a start that failed"
        );
        assert_eq!(after(true, COMPOSITION, true, false), [true]);
        assert_eq!(
            after(true, COMPOSITION, false, false),
            [true],
            "a failed update ends nothing"
        );
        assert_eq!(after(true, END, true, false), [false]);
        assert_eq!(
            after(true, END, false, false),
            [false],
            "an end that failed"
        );
        assert_eq!(
            after(true, COMPOSITION, true, true),
            [false],
            "an end that arrived nested"
        );
        assert_eq!(
            after(false, START, true, true),
            [true, false],
            "a composition that ended as it began"
        );
        assert_eq!(after(true, START, true, false), [true]);
        assert_eq!(after(false, KEYDOWN, true, false), [false]);
    }

    #[test]
    fn a_composition_that_ends_as_it_begins_is_reported() {
        // An end that arrives inside the start the control accepted, a
        // cancellation that changed nothing: one report that began and
        // composes no more.
        let mut r = Reports::default();
        for now in after(false, START, true, true) {
            r.set(now, |_| "ab");
        }
        assert_eq!(states(r.take(|| unreachable!())), [("ab", false, true)]);
        // After an unread edit `a`, a start inside which the control
        // committed `日` and ended: the edit carries the text it left, not
        // the commit's.
        r.change();
        let held = |at| match at {
            At::Change => "a",
            At::Now => "a日",
        };
        for now in after(false, START, true, true) {
            r.set(now, held);
        }
        assert_eq!(
            states(r.take(|| unreachable!())),
            [("a", false, false), ("a日", false, true)]
        );
    }
}
