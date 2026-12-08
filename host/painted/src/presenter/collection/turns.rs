//! When a scrolled list's collection turn runs: now, or after the frame that shows the new
//! offset; and the person's act's mark on the lists it moved (LLP 1123 D6).
use super::*;
use exact_runner::geometry::InlineGeometry as _;

impl<D: DataSource> Presenter<D> {
    /// A pass of reports ended, or the person's act did: a list the act moved is no longer its.
    /// A pass a row limit slices leaves the rest of a list's reports to a later one, which
    /// reaches its edges bare.
    pub(in crate::presenter) fn collections_end_act(&mut self) {
        for cursor in self.collection.cursors.values_mut() {
            cursor.act = None;
        }
    }

    /// A wheel moved `view`: its collection turn now, or after the frame
    /// when turns are deferred.
    pub(in crate::presenter) fn collection_scrolled_or_deferred(
        &mut self,
        view: ViewId,
        before: (f32, f32),
    ) {
        let moved = self.scroll_of(view) != before;
        match &mut self.deferred_collections {
            Some(views) => {
                if let Some((_, changed)) = views.iter_mut().find(|(id, _)| *id == view) {
                    *changed |= moved;
                } else {
                    views.push((view, moved));
                }
            }
            None => self.collection_scroll_turn(view, false, moved),
        }
    }

    /// Run a scrolled list's collection turn (feedback, rows mounted and
    /// unmounted, the commit's layout) after the frame that shows the new
    /// offset rather than before it: the frame paints the rows already
    /// mounted — the list's overscan covers the travel — and the turn runs
    /// in the time left before the next one (RecyclerView's prefetch after
    /// the frame). The host calls [`Presenter::run_deferred_collections`]
    /// once its frame is submitted.
    pub fn set_deferred_collections(&mut self, on: bool) {
        if !on {
            self.run_deferred_collections();
        }
        self.deferred_collections = on.then(Vec::new);
    }

    /// The collection turns deferred since the last call; whether any ran.
    pub fn run_deferred_collections(&mut self) -> bool {
        let views = match &mut self.deferred_collections {
            Some(views) if !views.is_empty() => std::mem::take(views),
            _ => return false,
        };
        for (id, moved) in views {
            self.collection_scroll_turn(id, false, moved);
        }
        true
    }

    pub(crate) fn queue_clamped_scroll(&mut self, view: ViewId) {
        if let Some(node) = self.host.kernel().node(view) {
            if self
                .host
                .runner()
                .handlers_of(view)
                .contains(&EventKind::Scroll)
            {
                self.collection
                    .scroll_event(view, node.key, self.host.in_act());
                self.executor.notify();
            }
        }
    }

    /// Use the action reader's geometry so a read inside a handler agrees with
    /// that handler's event, including while a frame is still pending.
    pub(in crate::presenter) fn scroll_event(&self, view: ViewId) -> Event {
        let kernel = self.host.kernel();
        let (x, y) = self.shown_offset(view);
        let [left, top, width, height, client_width, client_height] = self
            .ranges
            .scroll_metrics(kernel, view, (f64::from(x), f64::from(y)))
            .unwrap_or_else(|| self.scroll_event_fallback(view));
        Event::Scroll(ScrollEvent {
            left,
            top,
            width,
            height,
            client_width,
            client_height,
            zoom: self.reported_zoom(view),
        })
    }

    // Reset events still report the box even after it stops being a scrollport.
    fn scroll_event_fallback(&self, view: ViewId) -> [f64; 6] {
        let (x, y) = self.scroll_of(view);
        let kernel = self.host.kernel();
        let Some(node) = kernel.node(view) else {
            return [f64::from(x), f64::from(y), 0., 0., 0., 0.];
        };
        let bounds = self.display.bounds(kernel, view).unwrap_or_else(|| {
            let limit = self.collection_scroll_limits().get(&view).copied();
            self.brush.scroll_bounds(
                kernel,
                self.host.content_region(),
                &node,
                limit,
                &|id| self.host.presented(id),
                self.host.transformed_presented(),
            )
        });
        bounds.metrics((f64::from(x), f64::from(y)))
    }
}
