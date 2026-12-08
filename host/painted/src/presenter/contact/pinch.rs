//! The transform hold follows the midpoint and span of its fingers (LLP 1057.001 §4).
use super::*;
use crate::presenter::scrollers::PairScroll;

type Point = (f32, f32);
type Finger = (u64, Point);

#[derive(Clone, Copy)]
pub(super) struct Pinch {
    first: Finger,
    second: Option<Finger>,
    binding: TransformDragBinding,
    revision: u64,
    began: f64,
    kept: policy::PanSet,
    scroll: [Option<ViewId>; 2],
    scrolling: Option<(ViewId, usize)>,
    starts: [Point; 2],
    plane: tiny_skia::Transform,
    centre: Point,
    anchor: (Point, f64),
    values: [Value; 2],
}

impl Pinch {
    fn measure(&self) -> (Point, f64) {
        let a = self.first.1;
        let Some((_, b)) = self.second else {
            return (a, 0.);
        };
        (
            ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5),
            (a.0 - b.0).hypot(a.1 - b.1) as f64,
        )
    }

    pub(super) fn position(&self) -> [Value; 2] {
        let (focus, span) = self.measure();
        let (start, initial_span) = self.anchor;
        let k = if initial_span > 0. && span > 0. {
            span / initial_span
        } else {
            1.
        };
        focused(self.values, self.local(start), self.local(focus), k)
    }

    fn local(&self, p: Point) -> Point {
        let mut p = tiny_skia::Point::from_xy(p.0, p.1);
        self.plane.map_point(&mut p);
        (p.x - self.centre.0, p.y - self.centre.1)
    }

    fn drop_finger(&mut self, id: u64) -> bool {
        let Some(other) = self.second.take() else {
            return false;
        };
        if id == self.first.0 {
            self.first = other;
        }
        true
    }
}

fn focused(values: [Value; 2], from: Point, to: Point, k: f64) -> [Value; 2] {
    let [t, scale] = values;
    let x = to.0 as f64 - k * (from.0 as f64 - t.x);
    let y = to.1 as f64 - k * (from.1 as f64 - t.y);
    [Value::new(x, y), Value::new(scale.x * k, scale.y * k)]
}

impl<D: DataSource> Presenter<D> {
    /// Whether the hit leaves the touch pinch to its scroll container.
    pub(in crate::presenter) fn allows_touch_zoom(
        &self,
        hit: ViewId,
        through: Option<ViewId>,
    ) -> bool {
        let kernel = self.host.kernel();
        let mut at = Some(hit);
        while let Some(id) = at {
            let Some(node) = kernel.node(id) else {
                return false;
            };
            if !node.style.touch_action.pinch_zoom() {
                return false;
            }
            if Some(id) == through {
                break;
            }
            at = node.parent;
        }
        true
    }

    fn pinch_binding(&mut self, at: Point) -> Option<TransformDragBinding> {
        let hit = self.hit(at.0, at.1)?;
        self.pinch_binding_at(hit)
    }

    pub(in crate::presenter) fn pinch_binding_at(
        &self,
        hit: ViewId,
    ) -> Option<TransformDragBinding> {
        if self.allows_touch_zoom(hit, self.zoomable_from(hit)) {
            return None;
        }
        let node = self.host.kernel().node(hit)?;
        let Candidate::Transform(b) = self.transform_candidate(node.key)? else {
            return None;
        };
        (!b.axis.is_confined()).then_some(b)
    }

    /// The agent supplies a recognized pinch, paced like UIKit's recognized carrier.
    pub(in crate::presenter) fn drive_transform_pinch(
        &mut self,
        at: Point,
        factor: f64,
    ) -> Result<bool, String> {
        if self.contact_position().is_some() {
            return Err("another contact is down".into());
        }
        let Some(binding) = self.pinch_binding(at) else {
            return Ok(false);
        };
        let clip = self.host.kernel().node_by_key(binding.clip).unwrap().id;
        let Some(frame) = self.pane_frame(clip) else {
            return Ok(false);
        };
        let Some(point) = self.box_of(clip).and_then(|b| b.local(at.0, at.1)) else {
            return Ok(false);
        };
        let focus = (point.0 - frame.width / 2., point.1 - frame.height / 2.);
        let now = self.host.now();
        let Some(mut held) = self.begin_transform_drag(binding, now, now)? else {
            return Ok(false);
        };
        let HeldKind::Transform { pair, .. } = held.kind else {
            unreachable!()
        };
        let start = [pair.translate().value, pair.scale().value];
        let result = (|| {
            for i in 1..=8 {
                let k = 1. + (factor - 1.) * (i as f64 / 8.);
                let values = focused(start, focus, focus, k);
                if !self.move_transform_drag(
                    &mut held,
                    Value::ZERO,
                    Some(values),
                    now,
                    now + i as f64 * 1000. / 60.,
                )? {
                    return Ok(false);
                }
            }
            self.finish_transform_drag(&held, true, now)
        })();
        if !matches!(result, Ok(true)) {
            self.end_transform_drag(pair, None, now)?;
        }
        self.set_collection_interaction(None);
        result
    }

    /// Remember both contacts. An existing pan keeps its hold across the change in membership.
    pub fn begin_transform_pinch(
        &mut self,
        first: Finger,
        next: u64,
        at: Point,
        event: f64,
    ) -> Result<bool, String> {
        if self.pointer_kind != PointerKind::Touch {
            return Ok(false);
        }
        let Some(binding) = self.pinch_binding(at) else {
            return Ok(false);
        };
        let Some(c) = self.contact.as_ref() else {
            return Ok(false);
        };
        if c.canvas.is_some()
            || c.group
            || c.panning
            || c.retained.is_some()
            || !self.contact_live(c)
        {
            return Ok(false);
        }
        let primary = first.1;
        if !c
            .hit
            .and_then(|key| self.host.kernel().node_by_key(key))
            .is_some_and(|node| !self.allows_touch_zoom(node.id, self.zoomable_from(node.id)))
        {
            return Ok(false);
        }
        if c.hold.as_ref().is_some_and(
            |h| !matches!(h.kind, HeldKind::Transform { binding: b, .. } if b == binding),
        ) {
            return Ok(false);
        }
        if !c
            .candidate
            .into_iter()
            .chain(c.rest.iter().copied())
            .any(|candidate| matches!(candidate,Candidate::Transform(b) if b == binding))
        {
            return Ok(false);
        }
        let origin = c.origin;
        let kept = c.touch;
        let revision = self.transform_revision(binding).unwrap();
        let clip = self.host.kernel().node_by_key(binding.clip).unwrap().id;
        let Some(frame) = self.pane_frame(clip) else {
            return Ok(false);
        };
        let Some(plane) = self.box_of(clip).and_then(|b| b.local_transform()) else {
            return Ok(false);
        };
        let under = self.scrollers_at(origin.0, origin.1);
        let scroll = [
            under.chain.iter().find(|s| s.axes.0).map(|s| s.id),
            under.chain.iter().find(|s| s.axes.1).map(|s| s.id),
        ];
        let c = self.contact.as_mut().unwrap();
        let values = c
            .hold
            .as_ref()
            .and_then(|h| match h.kind {
                HeldKind::Transform { pair, .. } => {
                    Some([pair.translate(), pair.scale()].map(|start| {
                        self.host
                            .engine()
                            .value(start.token.node(), start.token.property())
                            .unwrap_or(start.value)
                    }))
                }
                _ => None,
            })
            .unwrap_or([Value::ZERO, Value::new(1., 1.)]);
        let mut pinch = Pinch {
            first,
            second: Some((next, at)),
            binding,
            revision,
            began: event,
            kept,
            plane,
            scroll,
            scrolling: None,
            starts: [primary, at],
            centre: (frame.width / 2., frame.height / 2.),
            anchor: (primary, 0.),
            values,
        };
        pinch.anchor = pinch.measure();
        c.pinch = Some(pinch);
        if let Some(key) = c.feedback.take() {
            self.press_feedback(key, Edge::Cancel, self.pointer_now());
        }
        self.clear_pending_sheet_drag();
        Ok(true)
    }

    /// Whether a pending or recognized pair owns these pointer IDs.
    pub fn tracking_transform_pinch(&self) -> bool {
        self.contact.as_ref().is_some_and(|c| c.pinch.is_some())
    }

    /// Whether the reader waits on the word for a pair
    /// ([`Presenter::note_pair`]).
    pub fn waits_on_pair(&self) -> bool {
        self.reader.pair_waits
    }

    /// After a finger's down, or a touch or finger while the reader waits on
    /// a pair: what became of the pair, for the reader
    /// ([`Presenter::take_pair`]), or nothing while it is still undecided.
    /// Every way the pair ends is told, a contact a commit retired included.
    /// The words: 1 the pair is the transform's (even one its lift has
    /// ended), 2 a scroll's, 0 exact2 let go of the touch with neither (a
    /// finger it did not pair, a lift or a cancel before the pair moved, a
    /// transform that changed or went), 3 neither while exact2 keeps the
    /// touch. A scroll's go on with its axis (0 sideways, 1 up and down), the
    /// pair's midpoint's travel along it in pixels as float bits, measured as
    /// `transform_finger` measures it, the pair's two fingers as they were
    /// then (-1 the touch's own, -2 none), and the scroller's eleven words as
    /// [`Presenter::reader_under`] gives them, when it is still under the
    /// touch.
    pub fn note_pair(&mut self, scale: f32) {
        let scroll = self.reader.pair_scroll.take();
        let held = std::mem::take(&mut self.reader.pair_held);
        let contact = self
            .contact
            .as_ref()
            .map(|c| (c.pinch.is_some(), c.hold.is_some()));
        let undecided = !held && scroll.is_none() && contact == Some((true, false));
        self.reader.pair_waits = undecided;
        if undecided {
            self.reader.pair = None;
            return;
        }
        let mut words = vec![match (held, contact) {
            (true, _) | (_, Some((true, true))) => 1,
            _ if scroll.is_some() => 2,
            (_, None) => 0,
            _ => 3,
        }];
        if let Some(s) = scroll.filter(|_| words[0] == 2) {
            words.extend([s.axis as i32, (s.travel * scale).to_bits() as i32]);
            words.extend(s.fingers.map(|f| f.map_or(-2, |id| id as i32)));
            words.extend(
                self.reader_scroller(s.origin, s.target, scale)
                    .into_iter()
                    .flatten(),
            );
        }
        self.reader.pair = Some(words);
    }

    /// What [`Presenter::note_pair`] kept, once.
    pub fn take_pair(&mut self) -> Option<Vec<i32>> {
        self.reader.pair.take()
    }

    fn cancel_pinch(&mut self, now: f64) -> Result<bool, String> {
        self.pointer_released();
        self.pointer_cancel(now)?;
        Ok(true)
    }

    /// A finger in a paired hold moved, lifted or was cancelled. One finger left down pans
    /// from its own position. Only the last lift dispatches the release.
    pub fn transform_finger(
        &mut self,
        finger: Finger,
        companion: Option<Finger>,
        action: i32,
        now: f64,
        event: f64,
    ) -> Result<bool, String> {
        let Some(owner) = self
            .contact
            .as_ref()
            .and_then(|c| c.pinch.and(Some(c.press.0)))
        else {
            return Ok(false);
        };
        self.with_pointer(owner, |p| {
            p.step_pinch(finger, companion, action, (now, event))
        })
    }

    fn step_pinch(
        &mut self,
        finger: Finger,
        companion: Option<Finger>,
        action: i32,
        (now, event): (f64, f64),
    ) -> Result<bool, String> {
        let c = self.contact.as_mut().unwrap();
        let mut p = c.pinch.unwrap();
        let previous = p;
        let pending = c.hold.is_none();
        let (id, at) = finger;
        if let Some((other, point)) = companion {
            if other == p.first.0 {
                p.first.1 = point;
            } else if let Some(second) = p.second.as_mut().filter(|f| f.0 == other) {
                second.1 = point;
            }
        }
        if action == 0 {
            if p.second.is_none() && id != p.first.0 {
                self.begin_transform_pinch(p.first, id, at, event)?;
            }
            return Ok(true);
        }
        if id == p.first.0 {
            p.first.1 = at;
        } else if let Some(f) = p.second.as_mut().filter(|f| f.0 == id) {
            f.1 = at;
        } else {
            return Ok(true);
        }
        if action == 3 {
            return self.cancel_pinch(now);
        }
        let (focus, span) = p.measure();
        if pending {
            if p.second.is_some() && p.anchor.1 == 0. {
                p.anchor = (focus, span);
            }
            let (start, distance) = p.anchor;
            let dx = focus.0 - start.0;
            let dy = focus.1 - start.1;
            let travel = dx.hypot(dy) as f64;
            let spread = (span - distance).abs();
            c.pinch = Some(p);
            let axis = usize::from(dy.abs() >= dx.abs());
            let dir = policy::PanSet::from_delta(axis == 0, dx as f64, dy as f64);
            let scroll_target =
                p.scroll[axis].filter(|_| !dir.is_empty() && !p.kept.intersects(dir));
            let past_slop = travel > self.slop || spread > self.slop;
            // Windows reports the two positions separately. A single moving finger
            // on a scrollable axis can be the first half of either gesture.
            let ambiguous = action == 2
                && companion.is_none()
                && previous.first.1 == p.starts[0]
                && previous.second.is_some_and(|s| s.1 == p.starts[1])
                && scroll_target.is_some()
                && p.second
                    .is_some_and(|s| (p.first.1 == p.starts[0]) != (s.1 == p.starts[1]));
            if p.scrolling.is_none() && (!past_slop || ambiguous) {
                if action == 1 {
                    if !p.drop_finger(id) {
                        return self.cancel_pinch(now);
                    }
                    p.anchor = p.measure();
                    p.began = event;
                    c.pinch = Some(p);
                }
                return Ok(true);
            }
            let parallel = p.second.is_none_or(|s| {
                let along = |point: Point| if axis == 0 { point.0 } else { point.1 };
                (along(p.first.1) - along(p.starts[0])) * (along(s.1) - along(p.starts[1])) > 0.
            });
            if p.scrolling.is_none()
                && travel > self.slop
                && (spread <= self.slop || parallel && 2. * travel >= spread)
            {
                p.scrolling = scroll_target.map(|id| (id, axis));
            }
            if let Some((target, axis)) = p.scrolling {
                if self.zooms.shell_taps {
                    // The reader scrolls by itself: it is told where, and takes the touch from there.
                    self.reader.pair_scroll = Some(PairScroll {
                        target,
                        axis,
                        travel: if axis == 0 { dx } else { dy },
                        fingers: [Some(p.first.0), p.second.map(|s| s.0)],
                        origin: self.contact.as_ref().unwrap().origin,
                    });
                    self.cancel_pinch(now)?;
                } else {
                    let (x, y) = self.scroll_of(target);
                    self.scroll_to(target, if axis == 0 { (x - dx, y) } else { (x, y - dy) });
                    if action == 1 && !p.drop_finger(id) {
                        return self.cancel_pinch(now);
                    }
                    p.anchor = p.measure();
                    self.contact.as_mut().unwrap().pinch = Some(p);
                }
                return Ok(true);
            }
            if self.transform_revision(p.binding) != Some(p.revision) {
                return self.cancel_pinch(now);
            }
            let Some(held) = self.begin_transform_drag(p.binding, now, p.began)? else {
                return self.cancel_pinch(now);
            };
            let HeldKind::Transform { pair, .. } = held.kind else {
                unreachable!()
            };
            p.values = [pair.translate().value, pair.scale().value];
            self.reader.pair_held = self.zooms.shell_taps;
            let c = self.contact.as_mut().unwrap();
            c.hold = Some(held);
            c.candidate = Some(Candidate::Transform(p.binding));
            c.rest.clear();
        }
        let c = self.contact.as_mut().unwrap();
        if action == 1 && p.second.is_some() {
            // Membership changes the centroid. Only motion at the lift adds a sample.
            let moved = pending || previous.position() != p.position();
            p.values = p.position();
            p.drop_finger(id);
            p.anchor = p.measure();
            c.position = p.first.1;
            c.pinch = Some(p);
            if moved {
                let (x, y) = p.first.1;
                self.pointer_move_at(x, y, now, event)?;
            }
        } else {
            c.pinch = Some(p);
            if action == 1 {
                self.pointer_up_at(focus.0, focus.1, now, event)?;
            } else if p.second.is_none() || span > 0. {
                self.pointer_move_at(focus.0, focus.1, now, event)?;
            }
        }
        Ok(true)
    }
}
