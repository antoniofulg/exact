//! A declared list the runner keeps where an implementation is bound (LLP
//! 1133.033 §13, Charlie's 2026-10-27 ruling "Runner hands it over"). An
//! interface whose `substitute` is `"runner"` keeps its list forms (`list`,
//! `update`, `unlist`, `listed`) here even when the host binds its
//! implementation; its other names go to the implementation as any bound
//! name does (`admit.rs`'s `route`).
//!
//! - **Handed over:** each time the list changes, and once when the
//!   extension is bound, the implementation is sent `{"extension", "send":
//!   "exact:listed", "args": {"state", "entries"}}`, each entry its fields
//!   and its `ref`. The platform's side of the list (CallKit's and
//!   Core-Telecom's calls) follows it.
//! - **Chosen:** the platform's report of a person's act on its own screen
//!   (an answer on the lock screen, a hang-up from a headset) is a topic the
//!   implementation's `changed` says, `exact-choice:` then `{"extension",
//!   "state", "key", "choice"}`: the entry whose list key is `key` takes the
//!   declared choice as `tap @ref <choice>` does, its event raised with a
//!   person's origin. Only an interface the runner keeps, bound here, may
//!   say one, and only of its declared choices.

use super::super::super::{DataSource, Runner};
use super::super::{Json, ModulesRow};
use crate::request::Reply;
use serde_json::json;

/// The prefix of a `changed` topic that is a bound implementation's choice
/// (module doc).
pub(in crate::runner) const CHOSEN: &str = "exact-choice:";

/// The prefix of a `changed` topic that hydrates a host-reported entry into a
/// bound runner-kept list (LLP 1133.033 D12: cold VoIP push call reported to
/// CallKit before the session booted).
pub(in crate::runner) const HYDRATED: &str = "exact-hydrate:";

impl<D: DataSource> Runner<D> {
    /// Whether the runner answers `row` though its extension is bound: a
    /// list form of an interface the runner keeps (module doc).
    pub(in crate::runner) fn kept_by_runner(&self, row: &ModulesRow) -> bool {
        let s = self.substitute(row);
        s["runner"] == true
            && ["list", "update", "unlist", "listed"]
                .iter()
                .any(|k| !s[*k].is_null())
    }

    /// The lists, by extension and state, of each bound interface the runner
    /// keeps.
    fn handed_lists(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for row in &self.plan.modules {
            let extension = self.plan.str(row.extension);
            let s = self.substitute(row);
            let Some(state) = s["list"]["state"].as_str() else {
                continue;
            };
            let at = (extension.to_owned(), state.to_owned());
            if s["runner"] == true
                && self.extensions.bound.contains(extension)
                && !out.contains(&at)
            {
                out.push(at);
            }
        }
        out
    }

    /// Tell the bound implementation that owns list `state` its entries.
    pub(super) fn hand_over(&self, state: &str) {
        let Some(handler) = self.native_slot().extension_handler() else {
            return;
        };
        for (extension, _) in self.handed_lists().into_iter().filter(|(_, s)| s == state) {
            let entries: Vec<Json> = (self.entries(&extension, state).into_iter())
                .map(|e| {
                    let mut fields = e.fields;
                    fields.insert("ref".into(), json!(e.reference));
                    Json::Object(fields)
                })
                .collect();
            let body = json!({ "extension": extension, "send": "exact:listed",
                "args": { "state": state, "entries": entries } });
            handler(body.to_string().into_bytes(), Reply::new(|_| {}));
        }
    }

    /// Hand every kept list to its implementation, as it is bound.
    pub(in crate::runner) fn hand_over_all(&self) {
        for (_, state) in self.handed_lists() {
            self.hand_over(&state);
        }
    }

    /// A bound implementation's choice (module doc), applied as the
    /// person's; journaled when refused.
    pub(in crate::runner::modules) fn listed_choice_linked(&mut self, body: &str) {
        let v: Json = serde_json::from_str(body).unwrap_or_default();
        let (Some(extension), Some(state), Some(choice)) = (
            v["extension"].as_str(),
            v["state"].as_str(),
            v["choice"].as_str(),
        ) else {
            self.log(format!("{CHOSEN} not a choice: {body}"));
            return;
        };
        let at = (extension.to_owned(), state.to_owned());
        if !self.handed_lists().contains(&at) {
            self.log(format!(
                "{extension}.{state}: a choice from an implementation whose list the runner does not keep here, refused"
            ));
            return;
        }
        let key = self.list_decl(extension, state)["key"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let reference = (self.entries(extension, state).into_iter())
            .find(|e| e.fields.get(&key) == Some(&v["key"]))
            .map(|e| e.reference);
        let Some(reference) = reference else {
            self.log(format!(
                "{extension}.{state}: `{choice}` for {}: no such entry",
                v["key"]
            ));
            return;
        };
        if let Err(why) = self.tap_choice(extension, state, reference, Some(choice)) {
            self.log(format!("{extension}.{state}: `{choice}` refused: {why}"));
        }
    }

    /// Hydrate an entry reported by the host before the session booted
    /// (LLP 1133.033 D12), idempotent on existing live keys.
    pub(in crate::runner::modules) fn listed_hydrate_linked(&mut self, body: &str) {
        let v: Json = serde_json::from_str(body).unwrap_or_default();
        let (Some(extension), Some(state), Some(entry_obj)) = (
            v["extension"].as_str(),
            v["state"].as_str(),
            v["entry"].as_object(),
        ) else {
            self.log(format!("{HYDRATED} not an entry: {body}"));
            return;
        };
        let at = (extension.to_owned(), state.to_owned());
        if !self.handed_lists().contains(&at) {
            self.log(format!(
                "{extension}.{state}: hydration from an implementation whose list the runner does not keep here, refused"
            ));
            return;
        }
        let wanted_source = v["source"].as_str();
        let row = (self.plan.modules.iter())
            .find(|r| {
                self.plan.str(r.extension) == extension
                    && self.substitute(r)["list"]["state"].as_str() == Some(state)
                    && wanted_source.is_none_or(|s| self.plan.str(r.declared) == s)
            })
            .cloned();
        let Some(row) = row else {
            self.log(format!(
                "{extension}.{state}: no list declaration for hydration"
            ));
            return;
        };
        let list = self.substitute(&row)["list"].clone();
        let Some(list_map) = list.as_object() else {
            return;
        };
        if let Some(ends) = list_map.get("ends").filter(|e| e.is_object()) {
            self.with_list(extension, state, |entries| {
                let before = entries.len();
                entries.retain(|e| !Self::matches(&e.fields, ends));
                ((), entries.len() != before)
            });
        }
        let key = list_map
            .get("key")
            .and_then(Json::as_str)
            .unwrap_or_default();
        let value = entry_obj.get(key).cloned().unwrap_or(Json::Null);
        if (self.entries(extension, state).iter()).any(|e| e.fields.get(key) == Some(&value)) {
            return;
        }
        let mut fields = entry_obj.clone();
        for (k, d) in list_map
            .get("absent")
            .and_then(Json::as_object)
            .into_iter()
            .flatten()
        {
            if fields.get(k).is_none_or(Json::is_null) {
                fields.insert(k.clone(), d.clone());
            }
        }
        for (k, d) in list_map
            .get("with")
            .and_then(Json::as_object)
            .into_iter()
            .flatten()
        {
            fields.insert(k.clone(), d.clone());
        }
        if let Some(stamp) = list_map.get("stamp").and_then(Json::as_str) {
            if fields.get(stamp).and_then(Json::as_f64).is_none() {
                fields.insert(stamp.into(), json!(self.epoch_now()));
            }
        }
        let reference = if list_map.get("scope").and_then(Json::as_str) == Some("app") {
            self.app_reference()
        } else {
            self.next_ticket += 1;
            self.next_ticket - 1
        };
        let source = self
            .plan
            .str(self.plan.sources[row.source.0 as usize].name)
            .to_owned();
        let listed = super::Listed {
            reference,
            source,
            fields,
        };
        self.with_list(extension, state, |entries| {
            entries.push(listed);
            ((), true)
        });
        let named = value
            .as_str()
            .map(|k| format!(" ({k})"))
            .unwrap_or_default();
        self.log(format!("{extension}.{state}: hydrated{named} @{reference}"));
        self.announce_listed(state);
    }
}
