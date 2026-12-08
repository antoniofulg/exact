//! The GPU tier (LLP 1139.003 D2) between this host and its GPU modules:
//! the agent's told before a module makes any device, the module's answer
//! read back for the page facts, and `prefer gpu-tier` told to every module.
use super::*;

/// The drive's GPU tier (`prefer gpu-tier`), `high` (0) from launch.
pub(crate) static AGENT_TIER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Taken by every test that sets [`AGENT_TIER`], which is the process's: the guard puts it
/// back to `high` when the test ends.
#[cfg(test)]
pub(crate) fn lock_tier() -> TierGuard {
    static TIER_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = TIER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    AGENT_TIER.store(0, std::sync::atomic::Ordering::Relaxed);
    TierGuard(guard)
}

/// [`lock_tier`].
#[cfg(test)]
pub(crate) struct TierGuard(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

#[cfg(test)]
impl Drop for TierGuard {
    fn drop(&mut self) {
        AGENT_TIER.store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

/// What a refused `prefer` puts back of the surfaces ([`Presenter::restore_surfaces`]): the
/// modules tried and loaded, and the world restore `EXACT_WORLD` names, read or not yet, which
/// one canvas takes once.
pub(crate) struct PreferSurfaces {
    attempted: BTreeSet<String>,
    abis: BTreeSet<String>,
    restore_read: bool,
    restore: Option<Result<std::sync::Arc<[u8]>, String>>,
}

/// Under the agent the GPU tier is the drive's, told before the module makes
/// any device, so a world's rung and look frames do not follow the machine
/// (LLP 1139.003 D2); otherwise the module chooses from its adapter.
pub(super) fn agent_tier(abi: &Abi) {
    if std::env::var("EXACT_AGENT").as_deref() == Ok("1") {
        abi.tier(AGENT_TIER.load(std::sync::atomic::Ordering::Relaxed));
    }
}

/// Each `live` view's last update, at the place of its first, so canvases are created in the
/// order they were mounted and no superseded binding reaches its module.
pub(super) fn latest_in_mount_order(
    updates: Vec<exact_runner::SurfaceUpdate>,
    live: impl Fn(u32) -> bool,
) -> Vec<exact_runner::SurfaceUpdate> {
    let mut at = BTreeMap::new();
    let mut latest: Vec<exact_runner::SurfaceUpdate> = Vec::with_capacity(updates.len());
    for update in updates.into_iter().filter(|u| live(u.view)) {
        match at.get(&update.view) {
            Some(&k) => latest[k] = update,
            None => {
                at.insert(update.view, latest.len());
                latest.push(update);
            }
        }
    }
    latest
}

impl Abi {
    /// `gpu_tier(code)`: tells the tier (0 high, 1 mid, 2 low) or, with 3,
    /// asks; the module's answer. None from a module built without it.
    fn tier(&self, code: u32) -> Option<u32> {
        // SAFETY: `gpu_tier(u32) -> u32` as gpu/src/native.rs declares it.
        let tier = unsafe {
            self.library
                .get::<unsafe extern "C" fn(u32) -> u32>(b"gpu_tier")
        }
        .ok()?;
        Some(unsafe { tier(code) })
    }
}

impl Surfaces {
    /// The tier the primary module's surfaces use, for the page facts.
    pub(crate) fn tier(&self) -> Option<u8> {
        let abi = self.abis.get("").or_else(|| self.abis.values().next())?;
        abi.tier(3).map(|code| code as u8)
    }
    /// Each loaded module's tier, as [`Surfaces::retier`] puts it back.
    pub(crate) fn tiers(&self) -> Vec<(String, u8)> {
        (self.abis.iter())
            .filter_map(|(name, abi)| Some((name.clone(), abi.tier(3)? as u8)))
            .collect()
    }
    pub(crate) fn prefer_snapshot(&self) -> PreferSurfaces {
        PreferSurfaces {
            attempted: self.attempted.clone(),
            abis: self.abis.keys().cloned().collect(),
            restore_read: self.restore_read,
            restore: self.restore.clone(),
        }
    }
    /// The surface updates to bind, in the order they were made: those queued, then the
    /// runner's.
    pub(super) fn take_updates<D: DataSource>(
        &mut self,
        host: &mut Host<D>,
    ) -> Vec<exact_runner::SurfaceUpdate> {
        let mut updates = std::mem::take(&mut self.queued);
        updates.extend(host.take_surface_updates());
        updates
    }
    /// `prefer gpu-tier`: the drive's tier, which every module takes unless
    /// `each` names its own (a refused `prefer` puts each back so); each makes
    /// its worlds' renderers again at its rung, keeping the worlds.
    pub(crate) fn retier(&mut self, code: u8, each: &[(String, u8)]) {
        AGENT_TIER.store(u32::from(code), std::sync::atomic::Ordering::Relaxed);
        for (name, abi) in &self.abis {
            let code = (each.iter())
                .find(|(n, _)| n == name)
                .map_or(code, |&(_, c)| c);
            abi.tier(u32::from(code));
            // SAFETY: `gpu_retier()` as gpu/src/native.rs declares it.
            if let Ok(retier) = unsafe { abi.library.get::<unsafe extern "C" fn()>(b"gpu_retier") }
            {
                unsafe { retier() };
            }
        }
    }
}

impl<D: DataSource> Presenter<D> {
    /// Queue the surface updates the runner has published, so the next sync binds them first
    /// and in order, apart from those a `prefer` then makes ([`Presenter::keep_last_bindings`]).
    pub(crate) fn hold_published_bindings(&mut self) {
        let published = self.host.take_surface_updates();
        self.surfaces.queued.extend(published);
    }

    /// Of the surface updates a refused `prefer` made, queue each live canvas's last
    /// ([`latest_in_mount_order`]): a binding to a fact it put back reaches no module.
    pub(crate) fn keep_last_bindings(&mut self) {
        let made = self.host.take_surface_updates();
        let host = &self.host;
        let last = latest_in_mount_order(made, |view| host.kernel().node(view).is_some());
        self.surfaces.queued.extend(last);
    }

    /// `exactPage().gpuTier` takes the primary module's tier (LLP 1139.003 D2); a refusal is
    /// the sync's error. False when it already has it.
    pub(super) fn sync_tier(&mut self) -> bool {
        let page = self.host.runner().page();
        let Some(gpu_tier) = self.surfaces.tier().filter(|&t| t != page.gpu_tier) else {
            return false;
        };
        if let Some(e) = self.set_page(exact_runner::Page { gpu_tier, ..page }) {
            self.surfaces.error.get_or_insert(e);
        }
        true
    }

    /// Retire dead or newly loaded surfaces and unload modules opened during a
    /// refused `prefer`, then resync live canvases; what that refused. A world
    /// restore that a canvas it retires took is owed again.
    pub(crate) fn restore_surfaces(&mut self, before: &PreferSurfaces) -> Option<String> {
        let (attempted, abis) = (&before.attempted, &before.abis);
        let gone: Vec<_> = self
            .surfaces
            .canvases
            .iter()
            .filter(|(&v, c)| self.host.kernel().node(v).is_none() || !abis.contains(&c.artifact))
            .map(|(&v, _)| v)
            .collect();
        let mut changed = false;
        for v in gone {
            changed |= self.surfaces.retire(v, &mut self.host);
            #[cfg(target_os = "android")]
            self.surfaces.windows.remove(&v);
        }
        self.surfaces.abis.retain(|a, _| abis.contains(a));
        self.surfaces.attempted.retain(|a| attempted.contains(a));
        let s = &mut self.surfaces;
        let owed = !before.restore_read || before.restore.is_some();
        let taken = s.restore_read && s.restore.is_none();
        let kept = s.canvases.values().any(|c| {
            c.restore_bytes.is_some() || c.restore_error.is_some() || c.restored_controls.is_some()
        });
        if owed && taken && !kept {
            (s.restore_read, s.restore) = (before.restore_read, before.restore.clone());
        }
        if let Some(e) = changed.then(|| self.after_commit()).flatten() {
            self.surfaces.error.get_or_insert(e);
        }
        self.sync_surfaces();
        self.surfaces.error.take()
    }
}
