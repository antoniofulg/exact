//! MIDI from the arm (LLP 1125 D6–D8): what the MIDI arm reports of the
//! ports and the inputs, and the agent's `prefer midi.*` and `tap midi`,
//! each in one batch.

use super::{Batch, Host};
use exact_runner::{DataSource, Timed};

impl<D: DataSource> Host<D> {
    /// A MIDI message, in one batch: the arm's (`{"ports":…}`,
    /// `{"messages":…}`, `exact_runner::Runner::midi_host`) or the agent's
    /// (`exact_runner::Runner::midi_agent`); a refusal is the batch's error.
    pub fn midi(&mut self, json: &str) -> String {
        let (receipts, error) = match self.runner.midi_agent(json) {
            Some((receipts, reply)) => (receipts, reply.err()),
            None => match self.runner.midi_host(json) {
                Ok((receipts, e)) => (receipts, e.map(|e| format!("midi: {e:?}"))),
                Err(e) => (Vec::new(), Some(e)),
            },
        };
        if receipts.is_empty() {
            return self.finish(Batch::new(), error);
        }
        let at_ms = self.now_ms;
        let timed: Vec<Timed> = receipts
            .into_iter()
            .map(|receipt| Timed { at_ms, receipt })
            .collect();
        self.commit(&timed, error)
    }

    /// The agent's `prefer extension` (LLP 1124 D7) or `release source` (LLP 1103 D5a).
    pub fn extension(&mut self, json: &str) -> String {
        if let Some(e) = exact_runner::agent::hold_conflict(json) {
            return self.refused(Some(e.into()));
        }
        let Some((receipts, reply)) = self.runner.extension_agent(json) else {
            return match exact_runner::agent::release_source(&mut self.runner, json) {
                Some(Ok(a)) => self.commit(&a.receipts, a.error.map(|e| format!("{e:?}"))),
                Some(Err(e)) => self.refused(Some(e)),
                None => self.finish(Batch::new(), Some("prefer extension: not a request".into())),
            };
        };
        let error = reply.err();
        if receipts.is_empty() {
            return self.finish(Batch::new(), error);
        }
        let at_ms = self.now_ms;
        let timed: Vec<Timed> = receipts
            .into_iter()
            .map(|receipt| Timed { at_ms, receipt })
            .collect();
        self.commit(&timed, error)
    }

    /// A module event the platform reported (LLP 1133.004 D6): `{"extension",
    /// "event", "args", "activation"}`, raised with a person's origin only
    /// when an activation callback of the host's reported it, then heard.
    /// With `"background": id` it is a notification's background action the
    /// person chose (stage 2), run as an invocation that owns its work
    /// (`cold` when the host booted the session for it, `hidden` unless
    /// the app is in front); `{"expire": id}`
    /// says the platform's time for that action ran out.
    pub fn module_event(&mut self, json: &str) -> String {
        let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
        // The session ends: what no handler heard is journaled.
        if v["unheard"] == true {
            self.runner.journal_unheard_events();
            return self.finish(Batch::new(), None);
        }
        if let Some(id) = v["expire"].as_str() {
            let (receipts, error) = self.runner.expire_action(id);
            return self.timed_commit(receipts, error.map(|e| format!("{e:?}")));
        }
        if let (Some(id), Some(event), true) = (
            v["background"].as_str(),
            v["event"].as_str(),
            v["activation"] == true,
        ) {
            let how = exact_runner::WakeHow {
                id: 0,
                cold: v["cold"] == true,
                hidden: v["hidden"] != false,
            };
            let extension = v["extension"].as_str().unwrap_or_default();
            if let Err(e) =
                (self.runner).raise_action(extension, event, &v["args"].to_string(), how, id)
            {
                return self.finish(Batch::new(), Some(e));
            }
            let (receipts, error) = self.runner.apply_announced();
            return self.timed_commit(receipts, error.map(|e| format!("{e:?}")));
        }
        let origin = if v["activation"] == true {
            exact_runner::CallOrigin::App
        } else {
            exact_runner::CallOrigin::Device
        };
        // With no event, what is queued is heard (after an agent's tap of a listed entry).
        if let Some(event) = v["event"].as_str() {
            let raised = self.runner.raise_module_event(
                v["extension"].as_str().unwrap_or_default(),
                event,
                &v["args"].to_string(),
                origin,
            );
            if let Err(e) = raised {
                return self.finish(Batch::new(), Some(e));
            }
            // Raised into the runner's queue, heard by a later call.
            if v["deliver"] == false {
                return self.finish(Batch::new(), None);
            }
        }
        let (receipts, error) = self.runner.apply_announced();
        self.timed_commit(receipts, error.map(|e| format!("{e:?}")))
    }

    fn timed_commit(
        &mut self,
        receipts: Vec<exact_kernel::CommitReceipt>,
        error: Option<String>,
    ) -> String {
        let at_ms = self.now_ms;
        let timed: Vec<Timed> = receipts
            .into_iter()
            .map(|receipt| Timed { at_ms, receipt })
            .collect();
        // Lay out only what the commits move: an event moves the tree through its commits alone
        self.in_inert_entry(|host| host.commit(&timed, error))
    }

    /// The batch of a host that replaces `old` (a boot, a new generation):
    /// the old runner's last outputs go first, every voice ended and every
    /// note it turned on given its note-off now, clock out's Stop sent, so
    /// nothing is left sounding when the new boot's `midi` op lets go of what
    /// the output held (LLP 1125 D4).
    pub fn ending(old: Option<Self>, mut batch: String) -> String {
        let Some(mut old) = old else {
            return batch;
        };
        old.runner.end_sounds();
        let _mode = crate::batch::bind_wire_mode_only(batch == crate::batch::BIN_MARKER);
        let mut last = Batch::new();
        last.timed(&mut old.runner, false);
        if !last.is_empty()
            && (batch == crate::batch::BIN_MARKER || batch.starts_with("{\"ops\":["))
        {
            last.prepend_to(&mut batch);
        }
        batch
    }
}
