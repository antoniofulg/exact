//! Stage planning for frames and geometry probes (`stage_paint`, `stage_plan`).
use super::*;

impl<D: DataSource> Presenter<D> {
    /// What the painter's stage draws this frame.
    pub(in crate::presenter) fn stage_paint(&mut self) -> Stage {
        // Each zoom's route where it lies in the page, through a split's column where it lies in one
        let frames: Vec<_> = (self.stage.zooms.iter())
            .map(|z| (self.host.kernel().node_by_key(z.route)).and_then(|n| self.pane_block(n.id)))
            .collect();
        for (source, frame) in self.stage.zooms.iter_mut().zip(frames) {
            if let Some(f) = frame {
                source.bounds = (f.x - self.page.0, f.y - self.page.1, f.width, f.height);
                if let Some(shift) = self
                    .stage
                    .shift
                    .as_mut()
                    .filter(|s| s.forward && s.incoming == source.route)
                {
                    if let Some(container) = &mut shift.container {
                        container.route = source.bounds;
                    }
                }
            }
        }
        let bars = self.stage_presents().then(|| self.stage_bars());
        self.stage_plan(bars)
    }

    /// The bars this frame draws in the page, on a shell that presents its
    /// own stage: the page's two and each sheet's crossing one.
    fn stage_bars(&mut self) -> StageBars {
        let (top, bottom) = self.bar_pictures();
        let route = self.bar_route();
        if let Some((tape, frame)) = &top {
            let kernel = self.host.kernel();
            if let Some(route) = route.and_then(|r| kernel.node(r)).map(|n| n.key) {
                self.stage.bar = Some((route, tape.clone(), *frame));
            }
        }
        let sheets = match self.stage_draws_bars() || self.has_visible_covered_sheet() {
            true => self.prepare_sheet_bars(),
            false => Default::default(),
        };
        StageBars {
            top,
            bottom,
            sheets,
        }
    }

    /// The stage for the routes as they lie now, drawing `bars` on a shell
    /// that presents its own stage. Without them it is what a geometry probe
    /// walks: the same routes, sheets and crossings, and nothing recorded.
    pub(in crate::presenter) fn stage_plan(&self, bars: Option<StageBars>) -> Stage {
        let mut stage = Stage::default();
        let kernel = self.host.kernel();
        let stack: Vec<ViewId> = self
            .host
            .shown_stack()
            .map(<[_]>::to_vec)
            .unwrap_or_default();
        let Some(top) = stack.last().copied() else {
            return stage;
        };
        stage.after = self.stage_after(&stack);
        // A top route whose exit is declared is kept, so that its exit can
        // play after the commit that removes it.
        let exits = !self.motion_off()
            && (self.stage.top.as_ref()).is_some_and(|t| {
                t.exit.is_some() && kernel.node(top).is_some_and(|n| n.key == t.key)
            });
        if exits {
            stage.tape.push(top);
        }
        if !self.stage_presents() {
            self.desktop_stage(&mut stage, &stack, exits);
            return stage;
        }
        // A page Back would pop is kept, so that it can slide out after the
        // commit that removes it; any other page, so that a switch to another
        // stack can fade it.
        let kinds: Vec<Presented> = (stack.iter())
            .map(|id| {
                kernel
                    .node(*id)
                    .map_or(Presented::Pushed, |n| Presented::of(&n))
            })
            .collect();
        let zoomed = kernel
            .node(top)
            .is_some_and(|n| self.stage.zooms.iter().any(|z| z.route == n.key));
        let page = kinds[stack.len() - 1] != Presented::Sheet;
        if page && !self.motion_off() && sheet_of(&kinds, stack.len() - 1).is_none() {
            let pops = stack.len() > 1 && (kinds[stack.len() - 1] == Presented::Pushed || zoomed);
            match pops {
                true => stage.tape.push(top),
                false => stage.rest.push(top),
            }
        }
        let now = self.host.now();
        let StageBars {
            top: bar_top,
            bottom: bar_bottom,
            sheets: crossing_bars,
        } = bars.unwrap_or_default();
        let draws_bars = self.stage_draws_bars();
        let mut over_sheets = None;
        if draws_bars {
            let page_shift = self.stage.shift.as_ref().filter(|s| s.sheet.is_none());
            // The page's crossing, or its predictive Back, with each route's bar.
            let page_pair = page_shift
                .map(|s| (s.outgoing, s.incoming))
                .or_else(|| (self.stage.preview.as_ref()).and_then(|p| p.page_pair()));
            if let Some((outgoing, incoming)) = page_pair {
                let (out_pose, in_pose) = self.shift_poses(now, None);
                let forward = page_shift.is_some_and(|s| s.forward);
                // A crossing kept the leaving route's bar; under a preview the bar is still the leaving
                // route's, and the one beneath shows the bar it kept where the leaving route has none.
                let kept = (self.stage.bar.clone())
                    .and_then(|(r, t, f)| (r == incoming).then_some((t, f)));
                let (out_bar, in_bar) = match page_shift {
                    Some(s) => (s.bar.clone(), bar_top.clone()),
                    None => (bar_top.clone(), kept),
                };
                let order = match forward {
                    true => [(outgoing, out_pose, out_bar), (incoming, in_pose, in_bar)],
                    false => [(incoming, in_pose, in_bar), (outgoing, out_pose, out_bar)],
                };
                // Under an owner alone, the other route is its sheet's to draw.
                let alone_exit = page_shift.is_some_and(|s| s.alone && !s.forward);
                let skip = page_shift.filter(|s| s.alone).map(|_| order[0].0);
                for (key, pose, bar) in order {
                    if Some(key) == skip {
                        continue;
                    }
                    if alone_exit && key == outgoing {
                        over_sheets = Some((key, pose, bar));
                    } else {
                        self.stage_page_route(&mut stage, key, pose, bar, None);
                    }
                }
            } else if let Some((tape, frame)) = &bar_top {
                stage
                    .items
                    .push(Item::Picture(tape.clone(), self.window_to_page(*frame)));
            }
            if let Some((tape, frame)) = &bar_bottom {
                stage
                    .items
                    .push(Item::Picture(tape.clone(), self.window_to_page(*frame)));
            }
        }
        if draws_bars || self.has_visible_covered_sheet() {
            self.stage_sheets(&mut stage, now, &crossing_bars);
        }
        if let Some((key, pose, bar)) = over_sheets {
            let live = self
                .host
                .kernel()
                .node_by_key(key)
                .map(|n| (n.id, n.frame.x, n.frame.y));
            self.stage_over_sheets(&mut stage, key, live, pose, bar);
        }
        stage
    }

    fn stage_after(&self, stack: &[ViewId]) -> Vec<ViewId> {
        let kernel = self.host.kernel();
        let Some(top) = stack.last().copied() else {
            return Vec::new();
        };
        if let Some(shift) = self.stage.shift.as_ref().filter(|s| s.through) {
            return [shift.incoming, shift.outgoing]
                .iter()
                .filter_map(|key| kernel.node_by_key(*key))
                .filter_map(|n| shift.destination(kernel, n.id).last().copied())
                .collect();
        }
        let parent = kernel.node(top).and_then(|n| n.parent);
        (parent.and_then(|p| kernel.node(p)))
            .map(|p| p.children())
            .and_then(|children| {
                (children.into_iter()).rev().find(|c| {
                    kernel
                        .node(*c)
                        .is_some_and(|n| n.props.str(PropId::NavigationKey).is_some())
                })
            })
            .into_iter()
            .collect()
    }

    /// On a shell with no bars, a route pushed inside a sheet draws in its sheet's box, kept for exits.
    fn desktop_stage(&self, stage: &mut Stage, stack: &[ViewId], exits: bool) {
        let kernel = self.host.kernel();
        if let Some(shift) = &self.stage.shift {
            let (out_pose, in_pose) = self.shift_poses(self.host.now(), shift.sheet);
            let order = match shift.forward {
                true => [(shift.outgoing, out_pose), (shift.incoming, in_pose)],
                false => [(shift.incoming, in_pose), (shift.outgoing, out_pose)],
            };
            let place = shift.sheet.and_then(|m| self.sheet_block_origin(m));
            for (key, pose) in order {
                self.stage_page_route(
                    stage,
                    key,
                    pose,
                    None,
                    place.map(|at| (at, Some(key) != shift.sheet)),
                );
            }
            return;
        }
        let kinds: Vec<Presented> = stack
            .iter()
            .map(|id| {
                kernel
                    .node(*id)
                    .map_or(Presented::Pushed, |n| Presented::of(&n))
            })
            .collect();
        let Some(sheet) = stack
            .len()
            .checked_sub(1)
            .and_then(|t| sheet_of(&kinds, t).filter(|s| *s != t))
        else {
            return;
        };
        let (Some(modal), Some(shown)) = (
            kernel.node(stack[sheet]),
            kernel.node(*stack.last().unwrap()),
        ) else {
            return;
        };
        let origin =
            Transform::from_translate(modal.frame.x - self.page.0, modal.frame.y - self.page.1);
        stage.skip.push(shown.id);
        stage.items.push(Item::Route {
            id: shown.id,
            place: Place::Block {
                origin,
                pose: Transform::identity(),
            },
            tape: exits,
        });
    }
}
