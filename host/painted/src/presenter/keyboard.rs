//! LLP 1039 D11 — `keyboardgeometrychange` resting overlap reconciliation for
//! painted hosts (Android API 31+, desktop Linux, Windows, headless).
use super::super::*;
use exact_plan::EventKind;
use exact_runner::Event;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Resting {
    pub(super) generation: u64,
    pub(super) overlap: f32,
    /// True for the first resting sample after a late callback install on Android:
    /// sets `resting` and `announced` without emitting an event.
    pub(super) seed_silent: bool,
}

/// Per-presenter D11 keyboard geometry state.
pub(in super::super) struct State {
    pub(super) accepted_overlap: f32,
    pub(super) announced_overlap: f32,
    pub(super) generation: u64,
    pub(super) resting: Option<Resting>,
    pub(super) last_resting: Option<f32>,
    pub(super) synthetic_overlap: Option<f32>,
    pub(super) host_moving: bool,
    pub(super) host_resting: Option<f32>,
    pub(super) window_token: u64,
    pub(super) android_gen: u64,
    pub(super) late_install_unknown: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            accepted_overlap: 0.0,
            announced_overlap: 0.0,
            generation: 1,
            resting: Some(Resting {
                generation: 1,
                overlap: 0.0,
                seed_silent: false,
            }),
            last_resting: Some(0.0),
            synthetic_overlap: None,
            host_moving: false,
            host_resting: Some(0.0),
            window_token: 0,
            android_gen: 0,
            late_install_unknown: false,
        }
    }
}

impl<D: DataSource> Presenter<D> {
    /// Whether the session currently needs Android's `WindowInsetsAnimation.Callback`
    /// for resting samples: LLP 1123 owners always follow the keys.
    pub fn wants_keyboard_resting(&self) -> bool {
        true
    }

    pub(super) fn keyboard_geometry_root(&self) -> Option<ViewId> {
        let root = self.host.runner().roots().first().copied()?;
        self.host
            .runner()
            .handlers_of(root)
            .contains(&EventKind::Keyboardgeometrychange)
            .then_some(root)
    }

    pub(super) fn keyboard_effective_overlap(&self, host_overlap: f32) -> f32 {
        self.window
            .d11
            .synthetic_overlap
            .unwrap_or(host_overlap.max(0.0))
    }

    /// Record that D9 accepted `overlap` for the session, then reconcile.
    pub(super) fn did_accept_keyboard_overlap(&mut self, overlap: f32) {
        self.window.d11.accepted_overlap = overlap;
        self.reconcile_keyboard_geometry();
    }

    /// Compute the overlap of an IME bottom inset `ime_bottom_pts` against the
    /// unobscured page frame of the current shell window (same formula as `fit_window`).
    fn overlap_for_ime_bottom(&self, ime_bottom_pts: f32) -> f32 {
        let ime = ime_bottom_pts.max(0.0);
        let Some(window) = self.window.window else {
            return ime;
        };
        if ime <= 0.0 {
            return 0.0;
        }
        let (cover, _) = self.window_policy();
        let overscan = self.tv_margin(window.size);
        let safe: [f32; 4] =
            std::array::from_fn(|i| window.bars[i].max(window.cutout[i]).max(overscan[i]));
        let wants_whole = self.has_bars()
            && self.host.kernel().has_prop(PropId::NavigationBack)
            && !self
                .host
                .kernel()
                .preorder_where(&self.host.roots(), |_, props| {
                    props.str(PropId::NavigationBack).is_some()
                })
                .is_empty();
        let whole = cover || wants_whole;
        let (frame_y, frame_h) = if whole {
            (0.0, window.size.1)
        } else {
            (safe[0], (window.size.1 - safe[0] - safe[2]).max(1.0))
        };
        let top = window.size.1 - ime;
        (frame_y + frame_h - top).clamp(0.0, frame_h)
    }

    /// Commit `overlap` directly when no shell `Window` is attached (desktop/headless hosts).
    fn commit_direct_keyboard_height(&mut self, overlap: f32) -> Option<String> {
        match self
            .host
            .set_window_view(None, None, None, None, Some(overlap), None)
        {
            Ok(changed) => {
                self.window.keyboard = overlap;
                if changed {
                    self.dirty = true;
                    if let Some(err) = self.after_commit() {
                        return Some(err);
                    }
                }
                self.did_accept_keyboard_overlap(overlap);
                None
            }
            Err(e) => Some(e),
        }
    }

    /// Reconcile the current generation's resting sample against D9's accepted overlap.
    pub(super) fn reconcile_keyboard_geometry(&mut self) {
        let Some(sample) = self.window.d11.resting else {
            return;
        };
        if sample.generation != self.window.d11.generation
            || sample.overlap != self.window.d11.accepted_overlap
        {
            return;
        }
        let overlap = sample.overlap;
        self.window.d11.last_resting = Some(overlap);
        if sample.seed_silent {
            // Late-install first resting sample: seed resting & announced without an event.
            self.window.d11.announced_overlap = overlap;
            self.window.d11.resting = Some(Resting {
                generation: sample.generation,
                overlap,
                seed_silent: false,
            });
            return;
        }
        if overlap == self.window.d11.announced_overlap {
            return;
        }
        self.window.d11.announced_overlap = overlap;
        let Some(root) = self.keyboard_geometry_root() else {
            return;
        };
        let now = self.host.now();
        let _ = self
            .host
            .dispatch_at(root, Event::KeyboardGeometryChange(f64::from(overlap)), now);
        self.dirty = true;
        let _ = self.after_commit();
    }

    /// Drive op: `keyboard height <points>`.
    pub fn set_synthetic_keyboard_height(&mut self, height: f32) -> Result<f32, String> {
        if !height.is_finite() || height < 0.0 {
            return Err("keyboard height must be a finite number >= 0".into());
        }
        let d11 = &mut self.window.d11;
        d11.generation += 1;
        d11.synthetic_overlap = Some(height);
        d11.late_install_unknown = false;
        d11.resting = Some(Resting {
            generation: d11.generation,
            overlap: height,
            seed_silent: false,
        });
        let err = if self.window.window.is_some() {
            self.fit_window()
        } else {
            self.commit_direct_keyboard_height(height)
        };
        if let Some(e) = err {
            return Err(e);
        }
        self.reconcile_keyboard_geometry();
        Ok(self.window.d11.accepted_overlap)
    }

    /// Drive op: `keyboard height clear`.
    pub fn clear_synthetic_keyboard_height(&mut self) -> Result<f32, String> {
        let (moving, unknown, host_resting) = {
            let d11 = &mut self.window.d11;
            d11.synthetic_overlap = None;
            d11.generation += 1;
            if d11.host_moving || d11.late_install_unknown {
                d11.resting = None;
                (
                    true,
                    d11.late_install_unknown,
                    d11.host_resting.unwrap_or(0.0),
                )
            } else {
                let host = d11.host_resting.unwrap_or(0.0);
                d11.resting = Some(Resting {
                    generation: d11.generation,
                    overlap: host,
                    seed_silent: false,
                });
                (false, false, host)
            }
        };
        let err = if self.window.window.is_some() {
            self.fit_window()
        } else {
            self.commit_direct_keyboard_height(if moving || unknown { 0.0 } else { host_resting })
        };
        if let Some(e) = err {
            return Err(e);
        }
        if !moving && !unknown {
            self.reconcile_keyboard_geometry();
        }
        Ok(self.window.d11.accepted_overlap)
    }

    /// Android API 31+: an IME animation or controlled drag started, or a late callback
    /// was installed while keys may be moving.
    pub fn android_keyboard_motion(
        &mut self,
        window_token: u64,
        generation: u64,
        late_install_unknown: bool,
    ) {
        let d11 = &mut self.window.d11;
        if window_token < d11.window_token
            || (window_token == d11.window_token && generation < d11.android_gen)
        {
            return;
        }
        d11.window_token = window_token;
        d11.android_gen = generation;
        d11.host_moving = true;
        if late_install_unknown {
            d11.late_install_unknown = true;
        }
        if d11.synthetic_overlap.is_none() {
            d11.generation += 1;
            d11.resting = None;
        }
    }

    /// Android API 31+: a dedicated resting sample carrying `(window_token, generation)`
    /// queued FIFO behind `owner.window` and never dropped by `now == toldWindow`.
    /// Returns whether layout, frame, or a dispatched event changed the presenter state.
    pub fn android_keyboard_resting(
        &mut self,
        window_token: u64,
        generation: u64,
        ime_bottom_pts: f32,
        seed_silent: bool,
    ) -> bool {
        if !ime_bottom_pts.is_finite() || ime_bottom_pts < 0.0 {
            return false;
        }
        {
            let d11 = &self.window.d11;
            if window_token < d11.window_token
                || (window_token == d11.window_token && generation < d11.android_gen)
            {
                return false;
            }
        }
        let overlap = self.overlap_for_ime_bottom(ime_bottom_pts);
        let synthetic_active = {
            let d11 = &mut self.window.d11;
            d11.window_token = window_token;
            d11.android_gen = generation;
            d11.host_moving = false;
            d11.host_resting = Some(overlap);
            d11.synthetic_overlap.is_some()
        };
        if synthetic_active {
            return false;
        }
        let before_dirty = self.dirty;
        let before_epoch = self.host.kernel().epoch();
        let before_frame = self.window.frame;
        // Ensure D9 holds this generation's overlap before reconciling (even if `now == toldWindow`
        // skipped a window call or an animation finished at a changed inset).
        if let Some(w) = self.window.window.as_mut() {
            if w.keyboard[2] != ime_bottom_pts {
                w.keyboard[2] = ime_bottom_pts;
                let _ = self.fit_window();
            } else if self.window.d11.accepted_overlap != overlap {
                let _ = self.fit_window();
            }
        } else if self.window.d11.accepted_overlap != overlap {
            let _ = self.commit_direct_keyboard_height(overlap);
        }
        let silent = seed_silent || self.window.d11.late_install_unknown;
        self.window.d11.late_install_unknown = false;
        let gen = self.window.d11.generation;
        self.window.d11.resting = Some(Resting {
            generation: gen,
            overlap,
            seed_silent: silent,
        });
        self.reconcile_keyboard_geometry();
        (self.dirty && !before_dirty)
            || self.host.kernel().epoch() != before_epoch
            || self.window.frame != before_frame
    }

    /// Snapshot for Android's `AgentDrive` `await keyboard [no] overlap` waiter check:
    /// `[is_resting_and_known, accepted_bits, last_resting_bits, has_last_resting, unknown_flag]`.
    pub fn keyboard_wait_status(&self) -> [i32; 5] {
        let d11 = &self.window.d11;
        let resting_known = !d11.late_install_unknown
            && d11.resting.is_some_and(|r| {
                r.generation == d11.generation
                    && r.overlap == d11.accepted_overlap
                    && !r.seed_silent
            });
        let (has_last, last_bits) = match d11.last_resting {
            Some(v) => (1, v.to_bits() as i32),
            None => (0, 0),
        };
        [
            i32::from(resting_known),
            d11.accepted_overlap.to_bits() as i32,
            last_bits,
            has_last,
            i32::from(d11.late_install_unknown),
        ]
    }

    /// Handle `{ "op": "keyboard", ... }` in `host/painted/src/agent.rs`.
    pub(crate) fn agent_keyboard(&mut self, q: &serde_json::Value) -> String {
        if let Some(wait) = q.get("await").and_then(|v| v.as_str()) {
            let label = match wait {
                "overlap" => "overlap",
                "no-overlap" => "no overlap",
                _ => {
                    return serde_json::json!({
                        "error": "await keyboard expects `overlap` or `no-overlap`",
                        "malformed": true
                    })
                    .to_string();
                }
            };
            return serde_json::json!({
                "error": format!("await keyboard {label}: this host has no software keyboard resting samples; use `keyboard height <points>`")
            })
            .to_string();
        }
        if q.get("clear").and_then(|v| v.as_bool()) == Some(true) {
            return match self.clear_synthetic_keyboard_height() {
                Ok(h) => serde_json::json!({ "keyboard": { "height": h, "synthetic": false } })
                    .to_string(),
                Err(e) => serde_json::json!({ "error": e }).to_string(),
            };
        }
        if let Some(height) = q.get("height").and_then(|v| v.as_f64()) {
            if !height.is_finite() || height < 0.0 {
                return serde_json::json!({
                    "error": "keyboard height must be a finite number >= 0",
                    "malformed": true
                })
                .to_string();
            }
            return match self.set_synthetic_keyboard_height(height as f32) {
                Ok(h) => serde_json::json!({ "keyboard": { "height": h, "synthetic": true } })
                    .to_string(),
                Err(e) => serde_json::json!({ "error": e }).to_string(),
            };
        }
        serde_json::json!({
            "error": "keyboard requires `height`, `clear`, or `await`",
            "malformed": true
        })
        .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent;

    fn boot_keyboard_app(with_handler: bool) -> Presenter<()> {
        let handler = if with_handler {
            " keyboardgeometrychange=onKeys"
        } else {
            ""
        };
        let src = format!(
            "shape Viewport\n  keyboardHeight: number\ncomponent App\n  resource viewport = exactViewport() as shape Viewport\n  state events: number[] = []\n  state seenViewport: number[] = []\n  action onKeys(ev: KeyboardGeometryEvent)\n    events = events.concat([ev.height])\n    seenViewport = seenViewport.concat([viewport.keyboardHeight])\n  view\n    main{handler}\n      text \"{{events.length}}\"\n"
        );
        let (p, error) = Presenter::boot_with(
            &crate::test_plan(&src),
            (),
            (390.0, 844.0),
            1.0,
            PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        p
    }

    fn state_json(p: &mut Presenter<()>) -> serde_json::Value {
        serde_json::from_str(&agent::handle(p, r#"{"op":"state"}"#)).expect("state json")
    }

    #[test]
    fn desktop_synthetic_keyboard_height_clear_and_await_refusal() {
        let mut p = boot_keyboard_app(true);
        assert!(p.wants_keyboard_resting());

        let r1: serde_json::Value =
            serde_json::from_str(&agent::handle(&mut p, r#"{"op":"keyboard","height":291}"#))
                .unwrap();
        assert!(r1.get("error").is_none(), "{r1}");
        let s = state_json(&mut p);
        assert_eq!(s["slots"]["events"], serde_json::json!([291]));
        assert_eq!(s["slots"]["seenViewport"], serde_json::json!([291]));
        assert_eq!(s["resources"]["viewport"]["keyboardHeight"], 291);

        // Unchanged synthetic height sends nothing.
        let _ = agent::handle(&mut p, r#"{"op":"keyboard","height":291}"#);
        let s = state_json(&mut p);
        assert_eq!(s["slots"]["events"], serde_json::json!([291]));

        // Synthetic 0 announces 0.
        let _ = agent::handle(&mut p, r#"{"op":"keyboard","height":0}"#);
        let s = state_json(&mut p);
        assert_eq!(s["slots"]["events"], serde_json::json!([291, 0]));

        // Raise and clear restores 0.
        let _ = agent::handle(&mut p, r#"{"op":"keyboard","height":180}"#);
        let _ = agent::handle(&mut p, r#"{"op":"keyboard","clear":true}"#);
        let s = state_json(&mut p);
        assert_eq!(s["slots"]["events"], serde_json::json!([291, 0, 180, 0]));
        assert_eq!(
            s["slots"]["seenViewport"],
            serde_json::json!([291, 0, 180, 0])
        );

        // Desktop refuses await keyboard immediately naming `keyboard height`.
        for mode in ["overlap", "no-overlap"] {
            let reply: serde_json::Value = serde_json::from_str(&agent::handle(
                &mut p,
                &format!(r#"{{"op":"keyboard","await":"{mode}"}}"#),
            ))
            .unwrap();
            let err = reply["error"].as_str().expect("error");
            assert!(err.contains("keyboard height"), "{err}");
        }
    }

    #[test]
    fn wants_keyboard_resting_is_always_true_for_owners() {
        let p_without = boot_keyboard_app(false);
        assert!(p_without.wants_keyboard_resting());
        let p_with = boot_keyboard_app(true);
        assert!(p_with.wants_keyboard_resting());
    }

    #[test]
    fn android_late_install_silently_seeds_then_subsequent_changes_announce() {
        let mut p = boot_keyboard_app(true);
        let mut w = Window {
            size: (390.0, 844.0),
            ..Default::default()
        };
        assert!(p.set_window(w).is_none());

        // Late install during a hide whose target (0) was already dispatched, reversed by a show.
        p.android_keyboard_motion(1, 1, true);
        assert_eq!(p.keyboard_wait_status()[0], 0);
        assert_eq!(p.keyboard_wait_status()[4], 1);

        // Show ends at 300 pts -> first accepted resting sample silently seeds resting & announced.
        w.keyboard[2] = 300.0;
        assert!(p.set_window(w).is_none());
        p.android_keyboard_resting(1, 1, 300.0, true);
        let s = state_json(&mut p);
        assert_eq!(
            s["slots"]["events"],
            serde_json::json!([]),
            "late-install first resting sample must not fire an event"
        );
        assert_eq!(s["resources"]["viewport"]["keyboardHeight"], 300);
        assert_eq!(p.keyboard_wait_status()[0], 1);
        assert_eq!(p.keyboard_wait_status()[4], 0);

        // Subsequent hide to 0 announces normally.
        p.android_keyboard_motion(1, 2, false);
        assert_eq!(p.keyboard_wait_status()[0], 0);
        w.keyboard[2] = 0.0;
        assert!(p.set_window(w).is_none());
        p.android_keyboard_resting(1, 2, 0.0, false);
        let s = state_json(&mut p);
        assert_eq!(s["slots"]["events"], serde_json::json!([0]));
        assert_eq!(s["slots"]["seenViewport"], serde_json::json!([0]));
    }

    #[test]
    fn android_start_of_session_show_announces_from_zero_and_override_isolates() {
        let mut p = boot_keyboard_app(true);
        let mut w = Window {
            size: (390.0, 844.0),
            ..Default::default()
        };
        assert!(p.set_window(w).is_none());

        // Show observed from session start announces 300 from 0.
        p.android_keyboard_motion(1, 1, false);
        w.keyboard[2] = 300.0;
        assert!(p.set_window(w).is_none());
        p.android_keyboard_resting(1, 1, 300.0, false);
        let s = state_json(&mut p);
        assert_eq!(s["slots"]["events"], serde_json::json!([300]));
        assert_eq!(s["slots"]["seenViewport"], serde_json::json!([300]));

        // Synthetic override hides real hide; clear restores 0 and announces.
        assert_eq!(p.set_synthetic_keyboard_height(150.0).unwrap(), 150.0);
        p.android_keyboard_motion(1, 2, false);
        w.keyboard[2] = 0.0;
        assert!(p.set_window(w).is_none());
        p.android_keyboard_resting(1, 2, 0.0, false);
        let s = state_json(&mut p);
        assert_eq!(s["slots"]["events"], serde_json::json!([300, 150]));

        assert_eq!(p.clear_synthetic_keyboard_height().unwrap(), 0.0);
        let s = state_json(&mut p);
        assert_eq!(s["slots"]["events"], serde_json::json!([300, 150, 0]));
    }
}
