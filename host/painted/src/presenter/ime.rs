//! Platform composition owns its displayed text until it commits or cancels.
use super::*;
use exact_kernel::NodeKey;
use exact_runner::{FieldSelection, InputDetails, SelectionDirection};
use std::rc::Rc;

/// Identifies a field in this runtime, including replacement of the runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    key: NodeKey,
    id: ViewId,
    runtime: u64,
    epoch: u64,
}

pub(super) struct Composition {
    target: Target,
    before: String,
    selection: FieldSelection,
    paint: Rc<crate::paint::field::Composition>,
    /// The field's text after the composition's last edit: what
    /// `compositionend` passes. A cleared preedit leaves it as it was.
    typed: String,
    changed: bool,
    /// Its last edit, the commit or the cancellation, has gone ahead: a
    /// focus change that edit's `input` causes ends it with nothing to land.
    landed: bool,
}

impl Composition {
    /// One that begins at `selection` of `before`, the field's text.
    fn new(target: Target, before: String, selection: FieldSelection) -> Self {
        Self {
            target,
            paint: Rc::new(crate::paint::field::Composition {
                key: target.key,
                value: before.clone(),
                range: FieldSelection::caret(selection.start),
                cursor: true,
                unconverted: Vec::new(),
            }),
            typed: before.clone(),
            before,
            selection,
            changed: false,
            landed: false,
        }
    }

    /// The text composed: the platform's last preedit, as the field holds it.
    fn composed(&self) -> String {
        let (value, range) = (&self.paint.value, self.paint.range);
        value[field::byte_at(value, range.start)..field::byte_at(value, range.end)].to_owned()
    }
}

impl<D: DataSource> Presenter<D> {
    /// The focused painted editor that can accept platform composition.
    pub fn ime_target(&self) -> Option<Target> {
        let node = self.host.kernel().node(self.focus?)?;
        (!self.requests.packages.window_inactive.get()
            && !self.top_inert(node.id)
            && self.input_live(node.key)
            && node.node_type == NodeType::TextInput
            && !crate::fields::hosts(&node)
            && node.props.bool(PropId::Editable) != Some(false)
            && node.props.str(PropId::Type) != Some("password")
            && node.props.str(PropId::InputMode) != Some("none"))
        .then_some(Target {
            key: node.key,
            id: node.id,
            runtime: self.hosts,
            epoch: self.ime_epoch,
        })
    }

    /// Begin one composition at the selection the platform is replacing.
    /// Returns false when a stale target must not receive further events.
    pub fn ime_begin(&mut self, target: Target) -> bool {
        if self.ime.is_some() && self.composing_field().is_none() {
            self.abandon_ime();
        }
        if let Some(composition) = &self.ime {
            return composition.target == target && self.composing_field().is_some();
        }
        if self.ime_target() != Some(target) {
            return false;
        }
        let id = self.focus.unwrap();
        let (before, selection) = (self.field_text(id), self.field_selection(id));
        self.ime = Some(Composition::new(target, before.clone(), selection));
        self.hold_input(Some(id));
        let now_ms = self.host.now();
        let started = self.send_composition(id, EventKind::Compositionstart, before, now_ms, true);
        if let Some(error) = started.1 {
            self.host.log(error);
        }
        // The start's handler can take the field's focus or its editing: its
        // commands run at once, as a `focus()` does on the web, before the
        // platform's first text reaches the field.
        self.run_commands_now();
        if self.ime_target() != Some(target) {
            self.abandon_ime();
            return false;
        }
        // A start's handler that moves the selection (`setSelectionRange`)
        // moves what the composition replaces, as in Chromium; one that edits
        // the text rebases it ([`Self::ime_commanded`]).
        let (before, selection) = (self.field_text(id), self.field_selection(id));
        self.ime = Some(Composition::new(target, before, selection));
        true
    }

    /// End a composition the app took from the platform, which still holds
    /// it. Its target is retired after the end's handler runs, so a field
    /// that handler gives the editing back begins no second composition
    /// from the same platform session: the window's host sees a new target
    /// and resets its input method, as after [`Self::ime_leave`].
    fn abandon_ime(&mut self) {
        self.finish_ime();
        self.ime_epoch += 1;
    }

    /// Send `compositionstart` or `compositionend` with the field's `value`
    /// to `id` if it listens. `service` false leaves the commit to the
    /// caller (`move_focus_serviced`). Whether a handler ran, and its error.
    pub(super) fn send_composition(
        &mut self,
        id: ViewId,
        kind: EventKind,
        value: String,
        now_ms: f64,
        service: bool,
    ) -> (bool, Option<String>) {
        let event = match kind {
            EventKind::Compositionstart => Event::Compositionstart(value),
            EventKind::Compositionend => Event::Compositionend(value),
            _ => unreachable!("{kind:?} is not a composition event"),
        };
        if !self.host.runner().handlers_of(id).contains(&kind) {
            return (false, None);
        }
        let mut error = self.host.dispatch_at(id, event, now_ms);
        if service {
            error = error.or(self.after_commit());
        }
        (true, error)
    }

    /// `id` loses the focus: a composition in it ends first, committing the
    /// text composed, as Chromium's `FinishComposingText` commits a
    /// composition whose field blurs, so its `compositionend` precedes the
    /// field's `change` and `blur`.
    /// Whether a handler ran, and its error.
    pub(super) fn ime_leave(
        &mut self,
        id: ViewId,
        now_ms: f64,
        service: bool,
    ) -> (bool, Option<String>) {
        if !self.ime.as_ref().is_some_and(|c| c.target.id == id) {
            return self.hosted_composition_end(id, now_ms, service);
        }
        // What is composed commits as the platform's result would, within
        // the field's limits: an edit where they change what it shows. A
        // composition with nothing to land (its preedit cleared, or none of
        // it a number's) ends as a cancellation does.
        let composition = self.ime.as_ref().unwrap();
        let (composed, changed) = (composition.composed(), composition.changed);
        let (before, at) = (composition.before.clone(), composition.selection);
        let field = self.composing_field().filter(|_| !composition.landed);
        let committed = (!composed.is_empty())
            .then(|| self.ime_committed(id, &composed))
            .flatten();
        let edit = field.and_then(|id| match committed {
            Some((next, selection, text)) => (next != self.field_text(id))
                .then(|| self.ime_edit(id, next, selection, &text, false, service, None)),
            None => changed.then(|| self.ime_edit(id, before, at, "", true, service, None)),
        });
        let (dispatched, error) = self.finish_ime_inner(now_ms, service, false);
        // The platform may still hold the composition: a new epoch is a new
        // target, which the window's host answers by resetting its input
        // method, and a result it sends late is refused.
        self.ime_epoch += 1;
        (dispatched || edit.is_some(), edit.flatten().or(error))
    }

    fn live_ime_node(&self, composition: &Composition) -> Option<ViewId> {
        let node = self.host.kernel().node_by_key(composition.target.key)?;
        (composition.target.runtime == self.hosts
            && composition.target.epoch == self.ime_epoch
            && node.node_type == NodeType::TextInput)
            .then_some(node.id)
    }

    /// The field the composition still holds. One a handler disabled, made
    /// read-only or hid takes none of it; a disabled or hidden one also loses
    /// the focus (`clear_removed_focus`).
    pub(super) fn composing_field(&self) -> Option<ViewId> {
        let id = self.live_ime_node(self.ime.as_ref()?)?;
        let node = self.host.kernel().node(id)?;
        (node.props.bool(PropId::Editable) != Some(false)
            && node.props.bool(PropId::Disabled) != Some(true)
            && !self.focus_fixup(id)
            && !self.in_hidden_mover(id))
        .then_some(id)
    }

    /// Every field's text asks this: only the composition's own target pays
    /// for [`Self::composing_field`].
    pub(super) fn ime_owns(&self, id: ViewId) -> bool {
        self.ime.as_ref().is_some_and(|c| c.target.id == id) && self.composing_field() == Some(id)
    }

    pub(super) fn ime_value(&self, id: ViewId) -> Option<&str> {
        self.ime_owns(id)
            .then(|| self.ime.as_ref().unwrap().paint.value.as_str())
    }

    pub(super) fn ime_paint(&self) -> Option<Rc<crate::paint::field::Composition>> {
        self.composing_field()?;
        Some(self.ime.as_ref()?.paint.clone())
    }

    pub(super) fn ime_edited(&mut self, id: ViewId, value: &str) {
        if self.ime_owns(id) {
            let composition = self.ime.as_mut().unwrap();
            value.clone_into(&mut Rc::make_mut(&mut composition.paint).value);
            value.clone_into(&mut composition.typed);
            composition.changed = true;
            self.sync_field_drafts();
        }
    }

    /// A command (`setRangeText`) edited `id` before the composition first
    /// edited it, as a start's handler can: it begins over that text, at
    /// that selection.
    pub(super) fn ime_commanded(&mut self, id: ViewId, value: &str, selection: FieldSelection) {
        if self.ime_owns(id) && !self.ime.as_ref().unwrap().changed {
            let composition = self.ime.as_mut().unwrap();
            *composition = Composition::new(composition.target, value.to_owned(), selection);
        }
    }

    pub(super) fn ime_forget(&mut self, id: ViewId) {
        if self.ime.as_ref().is_some_and(|c| c.target.id == id) {
            self.ime = None;
            self.ime_epoch += 1;
            self.sync_field_drafts();
        } else if self.focus == Some(id) {
            self.ime_epoch += 1;
        }
    }

    /// Replace the composing region. Cursor offsets are UTF-8 byte offsets,
    /// as the window's IME protocol reports them; field offsets stay UTF-16.
    pub fn ime_preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        let Some(id) = self.composing_field() else {
            return;
        };
        // Winit clears preedit immediately before Commit too. Remove its ink
        // now, but wait for Commit or Disabled before reporting cancellation.
        if text.is_empty() {
            let composition = self.ime.as_mut().unwrap();
            let paint = Rc::make_mut(&mut composition.paint);
            paint.value.clone_from(&composition.before);
            paint.range = FieldSelection::caret(composition.selection.start);
            paint.unconverted.clear();
            paint.cursor = false;
            let (value, selection) = (paint.value.clone(), composition.selection);
            self.mark_field(id, &value, selection, false);
            self.sync_field_drafts();
            self.dirty = true;
            return;
        }
        // Composing text holds its line breaks as Chrome 159 holds them: an
        // input none until the commit, a textarea one LF for each CRLF and
        // lone CR.
        let textarea = (self.host.kernel().node(id))
            .is_some_and(|n| n.props.str(PropId::SemanticTag) == Some("textarea"));
        let held = |part: &str| match textarea {
            true => exact_kernel::control::textarea_value(part).into_owned(),
            false => part.replace(['\r', '\n'], ""),
        };
        let composing = held(text);
        let composition = self.ime.as_ref().unwrap();
        let (next, end) = field::replace(&composition.before, composition.selection, &composing);
        let start = end.start - field::utf16_len(&composing);
        let offset = |mut byte: usize| {
            byte = byte.min(text.len());
            while !text.is_char_boundary(byte) {
                byte -= 1;
            }
            start + field::utf16_len(&held(&text[..byte]))
        };
        let selection = cursor.map_or(end, |(a, b)| {
            FieldSelection::clamped(
                offset(a).into(),
                offset(b).into(),
                if a == b {
                    SelectionDirection::None
                } else {
                    SelectionDirection::Forward
                },
                field::utf16_len(&next),
            )
        });
        let range = FieldSelection {
            start,
            end: end.start,
            direction: SelectionDirection::None,
        };
        let paint = Some((range, cursor.is_some()));
        if let Some(error) = self.ime_edit(id, next, selection, &composing, true, true, paint) {
            self.host.log(error);
        }
        // The input's handler can take the field's editing.
        if self.ime.is_some() && self.composing_field().is_none() {
            self.abandon_ime();
        }
    }

    /// Mark unconverted preedit ranges for dotted underlines, in relative UTF-16 offsets.
    pub fn ime_unconverted(&mut self, ranges: &[(u32, u32)]) {
        if self.composing_field().is_none() {
            return;
        }
        let paint = Rc::make_mut(&mut self.ime.as_mut().unwrap().paint);
        let length = paint.range.end - paint.range.start;
        let mut ranges: Vec<_> = ranges
            .iter()
            .filter_map(|&(start, end)| {
                let end = end.min(length);
                (start < end).then(|| (paint.range.start + start, paint.range.start + end))
            })
            .collect();
        ranges.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::new();
        for (start, end) in ranges {
            if let Some(last) = merged.last_mut().filter(|last| start <= last.1) {
                last.1 = last.1.max(end);
            } else {
                merged.push((start, end));
            }
        }
        if paint.unconverted != merged {
            paint.unconverted = merged;
            self.dirty = true;
        }
    }

    /// Commit the platform's result as one undo transaction.
    pub fn ime_commit(&mut self, text: &str) {
        let Some(id) = self.composing_field() else {
            return self.finish_ime();
        };
        // Nothing a number takes leaves the field as it was.
        let Some((next, selection, text)) = self.ime_committed(id, text) else {
            return self.ime_end();
        };
        if let Some(error) = self.ime_edit(id, next, selection, &text, false, true, None) {
            self.host.log(error);
        }
        self.finish_ime();
    }

    /// What committing `text` makes of composing field `id`: its value, its
    /// selection and the text it takes, within its `maxlength` and, for a
    /// number, the characters a number takes; none where a number takes
    /// none of a text that has some.
    fn ime_committed(&self, id: ViewId, text: &str) -> Option<(String, FieldSelection, String)> {
        let node = self.host.kernel().node(id)?;
        let limit = exact_kernel::control::text_maxlength(node.props);
        let textarea = node.props.str(PropId::SemanticTag) == Some("textarea");
        let composition = self.ime.as_ref()?;
        let text = match number::Number::of(node.props) {
            Some(_) => {
                let taken = number::insertion(
                    text,
                    &composition.before,
                    field::byte_at(&composition.before, composition.selection.start),
                    field::byte_at(&composition.before, composition.selection.end),
                );
                if taken.is_empty() && !text.is_empty() {
                    return None;
                }
                taken.into()
            }
            None => field::insertion(textarea, text),
        };
        let text = field::fit(&text, &composition.before, composition.selection, limit);
        let (next, selection) = field::replace(&composition.before, composition.selection, text);
        Some((next, selection, text.to_owned()))
    }

    /// The platform ended without a result: remove the unfinished composition.
    pub fn ime_end(&mut self) {
        if let Some(id) = self.composing_field() {
            let composition = self.ime.as_ref().unwrap();
            if composition.changed {
                let (before, selection) = (composition.before.clone(), composition.selection);
                if let Some(error) = self.ime_edit(id, before, selection, "", true, true, None) {
                    self.host.log(error);
                }
            }
        }
        self.finish_ime();
    }

    /// The composition's edit of `id`, after its `beforeinput`: it goes
    /// ahead only while the composition still holds the field, which a
    /// handler that took the focus or the editing ended. `paint` is a
    /// preedit's range and whether its caret shows, painted once it does;
    /// none for the composition's last edit.
    #[allow(clippy::too_many_arguments)]
    fn ime_edit(
        &mut self,
        id: ViewId,
        next: String,
        selection: FieldSelection,
        data: &str,
        composing: bool,
        service: bool,
        paint: Option<(FieldSelection, bool)>,
    ) -> Option<String> {
        let details = InputDetails {
            input_type: if composing {
                "insertCompositionText"
            } else {
                "insertFromComposition"
            }
            .into(),
            data: Some(data.into()),
            cancelable: false,
            is_composing: composing,
        };
        let (now_ms, bound) = (self.host.now(), self.bound_text(id));
        match self.before_input_serviced(id, &details, now_ms, service) {
            Err(error) => return Some(error),
            Ok(true) if self.ime_owns(id) => {}
            Ok(_) => return None,
        }
        let composition = self.ime.as_mut().unwrap();
        match paint {
            Some((range, cursor)) => {
                let paint = Rc::make_mut(&mut composition.paint);
                paint.range = range;
                paint.cursor = cursor;
                paint.unconverted.clear();
            }
            None => composition.landed = true,
        }
        let at = field::EditSelection::Presenter(selection);
        self.apply_field_edit_serviced(id, next, at, bound, now_ms, details, service)
    }

    fn finish_ime(&mut self) {
        if let Some(error) = self.finish_ime_inner(self.host.now(), true, true).1 {
            self.host.log(error);
        }
    }

    /// End the composition. The field shows the app's value again, which a
    /// value the app wrote while it composed may have changed, and then the
    /// app hears `compositionend` with the text composed, so a value or a
    /// selection its handler sets stands, and a `change` its focus move
    /// causes carries the app's value. (The web writes that value after the
    /// handler and its focus move, so there the `change` carries the text
    /// composed.) `commit_unfocused` commits a field the focus left without a
    /// blur (a route covering it), for which Windows can send its result late.
    fn finish_ime_inner(
        &mut self,
        now_ms: f64,
        service: bool,
        commit_unfocused: bool,
    ) -> (bool, Option<String>) {
        let Some(composition) = &self.ime else {
            return (false, None);
        };
        // What the field shows while it composes, and its selection there.
        let shown = (self.live_ime_node(composition))
            .map(|id| (id, self.field_text(id), self.field_selection(id)));
        let composition = self.ime.take().unwrap();
        self.sync_field_drafts();
        self.dirty = true;
        let Some((id, shown, kept)) = shown else {
            return (false, None);
        };
        let unfocused = self.focus != Some(id);
        let value = self.field_text(id);
        let selection = kept.through_rewrite(&shown, &value);
        self.mark_field(id, &value, selection, false);
        if composition.changed {
            self.field_history.record(
                id,
                &composition.before,
                composition.selection,
                &value,
                selection,
                "insertFromComposition",
                now_ms,
            );
        }
        let (dispatched, mut error) = self.send_composition(
            id,
            EventKind::Compositionend,
            composition.typed,
            now_ms,
            service,
        );
        if commit_unfocused && unfocused && self.focus != Some(id) {
            let edited = self.edited.replace(id);
            error = error.or(self.commit_text(id, now_ms).flatten());
            if service {
                error = error.or(self.after_commit());
            }
            self.edited = edited.filter(|old| *old != id);
        }
        (dispatched, error)
    }
}

#[cfg(test)]
#[path = "ime_tests.rs"]
mod tests;
