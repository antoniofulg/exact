//! Deliver windowless-editor changes outside its callbacks.
//! @ref LLP 1115.004 D7.1.6.
use super::*;
use exact_ink::device::d3d11::fields;
use exact_runner::{FieldSelection, SelectionDirection};

impl<D: DataSource> Presenter<D> {
    /// Apply editor changes after the native message has returned. Every
    /// report of a live field reaches [`Self::native_field_report`], so its
    /// compositions start and end even where the field takes no edit; the
    /// repaint tells such an edit back. A field whose editor was retired,
    /// or which is gone, composes no more ([`Self::hosted_editor_gone`]).
    pub fn windows_field_edits(&mut self, now: f64) {
        if !fields::enabled() {
            return;
        }
        let edits = fields::take_edits();
        if edits.is_empty() {
            return;
        }
        self.person(now, |p| {
            for edit in edits {
                let id = edit.id;
                let live = p.host.kernel().node(id).filter(|node| {
                    node.key.generation == edit.generation && node.node_type == NodeType::TextInput
                });
                // A disabled field, or one a route covers, takes neither the
                // focus nor an edit; a read-only one takes no edit. The focus
                // follows a click on the editor, not an editor that still holds
                // it after the app moved it.
                let shut = live.map(|node| {
                    node.props.bool(PropId::Disabled) == Some(true) || p.host.route_visibility(id).1
                });
                let Some(shut) = shut.filter(|_| !edit.retired) else {
                    if let Some(error) = p.hosted_editor_gone(id, shut.is_some(), now) {
                        p.host.log(error);
                    }
                    continue;
                };
                if edit.focus_gained && !shut && p.focusable(id) {
                    let _ = p.set_focus(Some(id), now);
                }
                let selection = FieldSelection {
                    start: edit.selection[0],
                    end: edit.selection[1],
                    direction: SelectionDirection::None,
                };
                let state = (edit.began, edit.composing);
                if let Some(error) =
                    p.native_field_report(id, &edit.value, selection, state, shut, now)
                {
                    p.host.log(error);
                }
                p.repaint();
            }
        });
    }
}
