//! The packages this binary composes (`crate::package`), and the native
//! slot's one handler that reaches them (LLP 1133.022 D10 item 5). The
//! handler queues every body with its reply, from any thread, and wakes the
//! loop; the loop's turn (`modules_in`) hands a body that names a composed
//! package's extension to that package's instance on the loop's thread, a
//! shell's (Android's reader's Kotlin) to the shell, and answers the rest
//! `NotSupportedError`. So a shell and the packages never replace each
//! other's handler.

use crate::package::{Context, Entry, Json, Package, Reply, Slot};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

const REGISTRATIONS_MAX: usize = 64;

/// The extension roster a host hands to boot (`Launch`, LLP 1133 D7).
pub(crate) struct BootRoster {
    pub(crate) target: &'static str,
    pub(crate) real: Vec<String>,
    pub(crate) agent: Vec<String>,
}

/// The painted host's default module target (`"linux"` for headless builds on macOS too).
pub(crate) fn default_target() -> &'static str {
    match () {
        _ if cfg!(target_os = "windows") => "windows",
        _ if cfg!(target_os = "android") => "android",
        _ => "linux",
    }
}

/// Split `names` into `(real, agent)` (`EXACT_AGENT_BIND` stays real under `agent`).
pub(crate) fn partition_extensions<'a>(
    names: impl IntoIterator<Item = &'a str>,
    agent: bool,
) -> (Vec<String>, Vec<String>) {
    let bound = std::env::var("EXACT_AGENT_BIND").unwrap_or_default();
    names
        .into_iter()
        .map(str::to_owned)
        .partition(|name| !agent || bound.split(',').any(|b| b == name))
}

/// The target and `(real, agent)` extension roster for `Launch` from a host
/// shell's roster (Android) and/or composed desktop packages.
pub(crate) fn boot_roster(
    shell: Option<BootRoster>,
    packages: &[Entry],
    config_agent: bool,
) -> (&'static str, Vec<String>, Vec<String>) {
    let (shell_target, mut real, mut under) = match shell {
        Some(roster) => (Some(roster.target), roster.real, roster.agent),
        None => (None, Vec::new(), Vec::new()),
    };
    if !packages.is_empty() {
        let agent = config_agent || std::env::var("EXACT_AGENT").as_deref() == Ok("1");
        let (pkg_real, pkg_under) =
            partition_extensions(packages.iter().map(|entry| entry.extension), agent);
        real.extend(pkg_real);
        under.extend(pkg_under);
    }
    (shell_target.unwrap_or_else(default_target), real, under)
}

/// A call whose `admit` status probe is in flight or queued for the next turn.
struct PendingAdmit {
    extension: String,
    is_source: bool,
    name: String,
    origin: String,
    request: Option<u64>,
    registration: Option<u64>,
    args: Json,
    preferred: Option<Json>,
    reply: Reply,
}

#[derive(Default)]
struct Admitting {
    next: u64,
    pending: BTreeMap<u64, PendingAdmit>,
    ready: Vec<u64>,
}

/// The composed packages and their instances in this session.
#[derive(Default)]
pub(in crate::presenter) struct Packages {
    table: Vec<Entry>,
    development: bool,
    pub(in crate::presenter) window_inactive: Rc<Cell<bool>>,
    made: Vec<(&'static str, Box<dyn Package>, Context)>,
    /// Extensions told they run under the agent (`--bind` names the others).
    agent: Vec<&'static str>,
    now: Rc<Cell<f64>>,
    lines: Rc<RefCell<Vec<String>>>,
    /// The runner's native slot, which every instance announces into.
    native: Slot,
    publisher: std::sync::Weak<crate::image::Publisher>,
    pictures: Arc<Mutex<Vec<String>>>,
    admitting: Arc<Mutex<Admitting>>,
}

/// Generation-stamped inbox for module calls handed off from worker threads.
#[derive(Default)]
pub(crate) struct ModuleInbox {
    pub(super) generation: u64,
    pub(super) queued: Vec<(Vec<u8>, exact_runner::Reply)>,
}

/// Queue `answers: null` package statements emitted by `ContentRegionRegistration.activate`.
pub(crate) fn install_boot_inbox<D: exact_runner::DataSource>(
    runner: &exact_runner::Runner<D>,
    inbox: Option<Arc<Mutex<ModuleInbox>>>,
) {
    if let Some(inbox) = inbox.filter(|_| runner.has_boot_bindings()) {
        let handler = inbox_handler(inbox, Arc::new(|| {}));
        runner.native_slot().host_packages(Some(handler));
    }
}

/// Native slot handler stamped with the inbox's current replacement generation.
pub(super) fn inbox_handler(
    inbox: Arc<Mutex<ModuleInbox>>,
    wake: Arc<dyn Fn() + Send + Sync>,
) -> exact_runner::NativeHandler {
    let generation = inbox.lock().unwrap_or_else(|e| e.into_inner()).generation;
    Arc::new(move |body, reply| {
        let mut inbox = inbox.lock().unwrap_or_else(|e| e.into_inner());
        if inbox.generation != generation && is_numbered_read(&body) {
            drop(inbox);
            Reply::new(reply).error("AbortError", Some("registration closed"));
            return;
        }
        inbox.queued.push((body, reply));
        drop(inbox);
        wake();
    })
}

/// Restores `Context::registration` when a package callback returns.
struct ScopedRegistration<'a> {
    slot: &'a Cell<Option<u64>>,
    previous: Option<u64>,
}

impl<'a> ScopedRegistration<'a> {
    fn set(slot: &'a Cell<Option<u64>>, value: Option<u64>) -> Self {
        let previous = slot.replace(value);
        Self { slot, previous }
    }
}

impl Drop for ScopedRegistration<'_> {
    fn drop(&mut self) {
        self.slot.set(self.previous);
    }
}

/// The extension a body names.
pub(super) fn extension_of(body: &[u8]) -> Option<String> {
    let v: Json = serde_json::from_slice(body).ok()?;
    Some(v.get("extension")?.as_str()?.to_owned())
}

fn registration_number(request: &Json) -> Result<Option<u64>, &'static str> {
    let Some(raw) = request.get("registration") else {
        return Ok(None);
    };
    let Some(id) = raw.as_u64().filter(|id| (1..(1 << 53)).contains(id)) else {
        return Err("registration must be an integer from 1 through 2^53 - 1");
    };
    let read = request["source"]
        .as_str()
        .is_some_and(|name| !name.is_empty())
        && request.get("release").is_none()
        && request.get("args").is_none_or(Json::is_object);
    let close = request["release"]
        .as_str()
        .is_some_and(|name| !name.is_empty())
        && request.get("source").is_none()
        && request["args"].is_object()
        && request.get("preferred").is_none();
    let conflicting = [
        "send",
        "dispose",
        "cancel",
        "foreground",
        "permissions",
        "view",
        "surface",
        "woke",
    ]
    .into_iter()
    .any(|key| request.get(key).is_some());
    if conflicting || !(read || close) {
        return Err("registration requires a named source or grouped release");
    }
    Ok(Some(id))
}

/// Whether `body` is a valid numbered source read for a composed package.
pub(super) fn is_numbered_read(body: &[u8]) -> bool {
    let Ok(request) = serde_json::from_slice::<Json>(body) else {
        return false;
    };
    request["extension"]
        .as_str()
        .is_some_and(|name| !name.is_empty())
        && request["source"].is_string()
        && matches!(registration_number(&request), Ok(Some(_)))
}

/// Whether a module call is a tell: one that names no `source` or `send`,
/// so no request in flight stands for it.
pub(super) fn told(body: &[u8]) -> bool {
    serde_json::from_slice::<Json>(body).is_ok_and(|v| {
        v.get("extension").is_some() && v.get("source").is_none() && v.get("send").is_none()
    })
}

/// If `body` is a directly dispatched `captureScreens` send, return its `args`.
fn capture_args(body: &[u8]) -> Option<Json> {
    let v: Json = exact_runner::json::parse_exact(body)
        .ok()
        .or_else(|| serde_json::from_slice(body).ok())?;
    (v["send"].as_str() == Some("captureScreens") && v.get("admit").is_none()).then(|| {
        v.get("args")
            .cloned()
            .unwrap_or(Json::Object(Default::default()))
    })
}

impl Packages {
    /// The table the entry handed over; which of them run told they are
    /// under the agent: under the agent, all but those `EXACT_AGENT_BIND`
    /// names (`--bind`).
    pub(super) fn set(&mut self, table: Vec<Entry>, agent: bool, development: bool) {
        self.development = development;
        let bound = std::env::var("EXACT_AGENT_BIND").unwrap_or_default();
        self.agent = (table.iter())
            .map(|e| e.extension)
            .filter(|e| agent && !bound.split(',').any(|b| b == *e))
            .collect();
        self.table = table;
    }

    /// The extensions bound as in production, and those bound under the
    /// agent, for `Runner::bind_extensions`.
    pub(super) fn bound(&self) -> (Vec<&'static str>, Vec<&'static str>) {
        (self.table.iter().map(|e| e.extension)).partition(|e| !self.agent.contains(e))
    }

    /// The instances announce into `native` from now on.
    pub(super) fn slot(&self, native: exact_runner::Native) {
        *self.native.lock().unwrap_or_else(|e| e.into_inner()) = native;
    }

    /// The instances publish written images to `publisher` from now on.
    pub(super) fn publish_to(&mut self, publisher: &std::sync::Arc<crate::image::Publisher>) {
        self.publisher = std::sync::Arc::downgrade(publisher);
        for (_, _, context) in &self.made {
            context.0.notifier.borrow_mut().publisher = self.publisher.clone();
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    pub(super) fn serves(&self, extension: &str) -> bool {
        self.table.iter().any(|e| e.extension == extension)
    }

    fn is_agent(&self, extension: &str) -> bool {
        self.agent.contains(&extension)
    }

    fn take_admitted(&self, ticket: u64) -> Option<PendingAdmit> {
        self.admitting
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pending
            .remove(&ticket)
    }

    /// The journal lines the instances wrote since the last call.
    pub(super) fn take_lines(&self) -> Vec<String> {
        std::mem::take(&mut *self.lines.borrow_mut())
    }

    pub(super) fn take_pictures(&self) -> Vec<String> {
        std::mem::take(&mut *self.pictures.lock().unwrap())
    }

    /// Admitted calls whose status probe succeeded and are ready for this turn.
    pub(super) fn take_ready(&self) -> Vec<u64> {
        std::mem::take(
            &mut self
                .admitting
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .ready,
        )
    }

    /// Dispatch admitted calls snapshotted at the start of this turn, skipping
    /// any cancelled before reaching this point.
    #[cfg(test)]
    pub(super) fn dispatch_admitted(
        &mut self,
        ready: Vec<u64>,
        now: f64,
        wake: &Arc<dyn Fn() + Send + Sync>,
    ) {
        for ticket in ready {
            if let Some(entry) = self.take_admitted(ticket) {
                self.dispatch_one_admitted(entry, now, wake);
            }
        }
    }

    /// Dispatch one admitted call whose status probe succeeded, skipping any
    /// whose registration closed meanwhile.
    fn dispatch_one_admitted(
        &mut self,
        entry: PendingAdmit,
        now: f64,
        wake: &Arc<dyn Fn() + Send + Sync>,
    ) {
        self.now.set(now);
        let Some(at) = self.instance(&entry.extension, wake) else {
            entry.reply.error("NotSupportedError", None);
            return;
        };
        let (_, package, context) = &mut self.made[at];
        if entry
            .registration
            .is_some_and(|id| !context.0.registrations.borrow().contains(&id))
        {
            entry.reply.error("AbortError", Some("registration closed"));
            return;
        }
        *context.0.origin.borrow_mut() = entry.origin;
        context.0.request.set(entry.request);
        let _registration = ScopedRegistration::set(&context.0.registration, entry.registration);
        package.later(
            &entry.name,
            &entry.args,
            entry.preferred.as_ref(),
            entry.reply,
        );
    }

    /// Body `body` of a composed package's extension, at `now` on the
    /// session's clock: its instance (made now if this is the session's
    /// first call) is called. A call that the runner asks to admit first
    /// (`admit`: a tool's or a wake's call that would ask) reads the
    /// instance's own status, and runs on the next turn only if status proves
    /// a non-prompting state and the request was not cancelled meanwhile.
    pub(super) fn dispatch(
        &mut self,
        body: &[u8],
        reply: exact_runner::Reply,
        now: f64,
        wake: &Arc<dyn Fn() + Send + Sync>,
    ) {
        self.now.set(now);
        let Ok(request) = serde_json::from_slice::<Json>(body) else {
            return Reply::new(reply).error("NotSupportedError", Some("not a module call"));
        };
        let registration = match registration_number(&request) {
            Ok(registration) => registration,
            Err(message) => {
                return reply.send(exact_runner::Outcome::module_refusal(
                    "TypeError",
                    Some(message),
                ))
            }
        };
        let reply = Reply::new(reply);
        let extension = request["extension"].as_str().unwrap_or_default();
        let Some(at) = self.instance(extension, wake) else {
            return reply.error("NotSupportedError", None);
        };
        let (_, package, context) = &mut self.made[at];
        let args = request.get("args");
        let named = request.get("source").or(request.get("send"));
        if let Some(name) = request["release"].as_str() {
            if let Some(id) = registration {
                context.0.registrations.borrow_mut().remove(&id);
                crate::desktop::purge_activation(id);
                abort_admitting(
                    &self.admitting,
                    |p| p.extension == extension && p.registration == Some(id),
                    Some("registration closed"),
                );
            } else if args.is_none() {
                abort_admitting(
                    &self.admitting,
                    |p| {
                        p.extension == extension
                            && p.is_source
                            && p.registration.is_none()
                            && p.name == name
                    },
                    Some("source released"),
                );
            }
            let _registration = ScopedRegistration::set(&context.0.registration, registration);
            package.release(name, args);
            reply.send(Json::Object(Default::default()));
        } else if let (Some(values), None) = (request.get("preferred"), named) {
            package.preferred(values, &request["permissions"]);
            reply.send(Json::Object(Default::default()));
        } else if let Some(ids) = request["dispose"].as_array() {
            let ids: Vec<String> = (ids.iter())
                .filter_map(|i| i.as_str().map(str::to_owned))
                .collect();
            package.dispose(&ids);
            reply.send(Json::Object(Default::default()));
        } else if let Some(n) = request["cancel"].as_u64() {
            if !abort_admitting(
                &self.admitting,
                |p| p.extension == extension && p.request == Some(n),
                None,
            ) {
                package.cancel(n);
            }
            reply.send(Json::Object(Default::default()));
        } else if let Some(shown) = request["foreground"].as_bool() {
            context.0.foreground.set(shown);
            package.foreground(shown);
            reply.send(Json::Object(Default::default()));
        } else if let Some(name) = named.and_then(Json::as_str) {
            // The runner names every call's origin; one that names none is no
            // one's (LLP 1133.023 D7a).
            let origin = request["origin"].as_str().unwrap_or("none");
            *context.0.origin.borrow_mut() = origin.to_owned();
            let req_id = request["request"].as_u64();
            if let Some(id) = registration {
                let mut open = context.0.registrations.borrow_mut();
                if open.len() == REGISTRATIONS_MAX && !open.contains(&id) {
                    return reply.error("QuotaExceededError", Some("too many open registrations"));
                }
                open.insert(id);
                debug_assert!(open.len() <= REGISTRATIONS_MAX);
            }
            let exact = package
                .exact_numbers()
                .then(|| exact_runner::json::parse_exact(body).ok())
                .flatten();
            let request = exact.as_ref().unwrap_or(&request);
            let args = request
                .get("args")
                .cloned()
                .unwrap_or(Json::Object(Default::default()));
            match admission(request) {
                Some((status, field, denied)) => {
                    // The instance's own status first (LLP 1133.002 D12):
                    // only a person may answer its prompt.
                    context.0.request.set(None);
                    let _registration = ScopedRegistration::set(&context.0.registration, None);
                    let is_source = request["source"].is_string();
                    let ticket = {
                        let mut state = self.admitting.lock().unwrap_or_else(|e| e.into_inner());
                        let ticket = state.next;
                        state.next += 1;
                        state.pending.insert(
                            ticket,
                            PendingAdmit {
                                extension: extension.to_owned(),
                                is_source,
                                name: name.to_owned(),
                                origin: origin.to_owned(),
                                request: req_id,
                                registration,
                                args,
                                preferred: request.get("preferred").cloned(),
                                reply,
                            },
                        );
                        ticket
                    };
                    let (admitting, wake) = (self.admitting.clone(), wake.clone());
                    let asked = exact_runner::Reply::new(move |outcome| {
                        let mut state = admitting.lock().unwrap_or_else(|e| e.into_inner());
                        if !state.pending.contains_key(&ticket) {
                            return;
                        }
                        if !admitted(&outcome, &field) {
                            let entry = state.pending.remove(&ticket);
                            drop(state);
                            if let Some(entry) = entry {
                                entry.reply.error(&denied, Some("person-required"));
                            }
                            return;
                        }
                        state.ready.push(ticket);
                        drop(state);
                        wake();
                    });
                    let empty = Json::Object(Default::default());
                    package.later(&status, &empty, None, Reply::new(asked));
                }
                None => {
                    context.0.request.set(req_id);
                    let _registration =
                        ScopedRegistration::set(&context.0.registration, registration);
                    package.later(name, &args, request.get("preferred"), reply);
                }
            }
        } else {
            // A view's or a surface's report, a wake's outcome: nothing
            // these hosts' packages serve yet.
            reply.send(Json::Object(Default::default()));
        }
    }

    /// The index of `extension`'s instance in this session, made now if
    /// none is.
    fn instance(
        &mut self,
        extension: &str,
        wake: &std::sync::Arc<dyn Fn() + Send + Sync>,
    ) -> Option<usize> {
        if let Some(at) = self.made.iter().position(|(e, ..)| *e == extension) {
            return Some(at);
        }
        let entry = *self.table.iter().find(|e| e.extension == extension)?;
        #[cfg(windows)]
        crate::com::ensure_sta();
        let (pictures, wake) = (self.pictures.clone(), wake.clone());
        let mut context = Context::new(
            entry.extension,
            self.agent.contains(&entry.extension),
            self.development,
            self.native.clone(),
            self.now.clone(),
            self.lines.clone(),
            std::sync::Arc::new(move |source| {
                let mut pending = pictures.lock().unwrap();
                if !pending.iter().any(|s| s == source) {
                    pending.push(source.to_owned());
                }
                drop(pending);
                wake();
            }),
        );
        Rc::get_mut(&mut context.0).unwrap().window_inactive = self.window_inactive.clone();
        context.0.notifier.borrow_mut().publisher = self.publisher.clone();
        let package = entry.make(context.clone());
        self.made.push((entry.extension, package, context));
        Some(self.made.len() - 1)
    }

    /// The next runner retains these instances but owns a different set of reads.
    pub(super) fn reset_registrations(&mut self) {
        for (_, _, context) in &self.made {
            for registration in context.0.registrations.take() {
                crate::desktop::purge_activation(registration);
            }
        }
        abort_admitting(
            &self.admitting,
            |p| p.registration.is_some(),
            Some("registration closed"),
        );
    }

    /// The session ends: each instance's `destroy`, in the order they were
    /// made, and none called again.
    pub(super) fn destroy(&mut self) {
        self.reset_registrations();
        let pending = {
            let mut state = self.admitting.lock().unwrap_or_else(|e| e.into_inner());
            state.ready.clear();
            std::mem::take(&mut state.pending)
        };
        for (_, entry) in pending {
            entry.reply.error("AbortError", None);
        }
        for (_, mut package, context) in std::mem::take(&mut self.made) {
            package.destroy();
            context.end();
        }
    }
}

/// Abort deferred calls the host has withdrawn before installation.
fn abort_admitting(
    admitting: &Arc<Mutex<Admitting>>,
    withdrawn: impl Fn(&PendingAdmit) -> bool,
    message: Option<&str>,
) -> bool {
    let cancelled: Vec<PendingAdmit> = {
        let mut state = admitting.lock().unwrap_or_else(|e| e.into_inner());
        let tickets: Vec<u64> = state
            .pending
            .iter()
            .filter(|(_, p)| withdrawn(p))
            .map(|(t, _)| *t)
            .collect();
        state
            .ready
            .retain(|ticket| tickets.binary_search(ticket).is_err());
        tickets
            .into_iter()
            .filter_map(|t| state.pending.remove(&t))
            .collect()
    };
    let found = !cancelled.is_empty();
    for entry in cancelled {
        entry.reply.error("AbortError", message);
    }
    found
}

/// Whether a status probe proved permission is in a non-prompting state.
fn admitted(outcome: &exact_runner::Outcome, field: &str) -> bool {
    let exact_runner::Outcome::Response(r) = outcome else {
        return false;
    };
    if !(200..300).contains(&r.status) {
        return false;
    }
    let Ok(body) = serde_json::from_slice::<Json>(&r.body) else {
        return false;
    };
    if body.get("error").is_some() {
        return false;
    }
    matches!(
        body.get(field).and_then(Json::as_str),
        Some("granted" | "limited" | "denied")
    )
}

/// What a call's `admit` asks: the status source's name, the field that
/// reads `prompt`, and the error to fail with.
fn admission(request: &Json) -> Option<(String, String, String)> {
    let admit = request.get("admit")?;
    Some((
        admit["status"].as_str()?.to_owned(),
        admit["field"].as_str()?.to_owned(),
        admit["denied"]
            .as_str()
            .unwrap_or("NotAllowedError")
            .to_owned(),
    ))
}

impl<D: exact_runner::DataSource> super::Presenter<D> {
    /// Register an Android shell and install boot-routed module handlers ahead
    /// of boot's first `after_commit` (LLP 1133 D7).
    pub(crate) fn prepare_boot_modules(&mut self, shell: bool) {
        self.requests.shell |= shell;
        if self.host.runner().has_boot_bindings() {
            self.handle_modules();
            let queued = !self
                .requests
                .inbox
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .queued
                .is_empty();
            if queued {
                (self.executor.waker())();
            }
        }
    }

    /// Before binding the replacement's reads, finish the outgoing calls in
    /// inbox order with announcements directed to the replacement runner.
    pub(super) fn reset_package_registrations(&mut self) {
        let outgoing = {
            let mut inbox = self
                .requests
                .inbox
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            inbox.generation = inbox.generation.wrapping_add(1);
            let mut outgoing = Vec::new();
            for (body, reply) in std::mem::take(&mut inbox.queued) {
                if extension_of(&body).is_some_and(|ext| self.requests.packages.serves(&ext)) {
                    outgoing.push((body, reply));
                } else {
                    inbox.queued.push((body, reply));
                }
            }
            outgoing
        };
        let wake = self.executor.waker();
        let now = self.host.now();
        for (body, reply) in outgoing {
            if is_numbered_read(&body) {
                crate::package::Reply::new(reply).error("AbortError", Some("registration closed"));
            } else {
                let ext = extension_of(&body).unwrap_or_default();
                self.dispatch_package(&ext, &body, reply, now, &wake);
            }
        }
        self.requests.packages.reset_registrations();
        self.package_lines();
    }

    /// Prepare a tightly cropped headless frame only when the headless display
    /// service is bound (`window-management` real) and the call names a `screen`.
    /// Validates selection, display match, crop bounds, and pixel limits before
    /// painting, drops the full pixmap immediately, and rejects failed paints.
    fn headless_capture_crop(&mut self, args: &Json) -> crate::desktop::HeadlessFrame {
        use crate::desktop::{
            crop_pixmap_rgba, Displays, FullScreen, HeadlessCapture, HeadlessFrame,
        };
        use crate::screen_capture::{selection, sizes};
        if args["screen"].is_null() || !args["window"].is_null() {
            return HeadlessFrame::none();
        }
        crate::desktop::surface(self.viewport, self.brush.scale, self.pointer);
        if selection::validate(args).is_err() {
            return HeadlessFrame::set(HeadlessCapture::NoFrame);
        }
        let screens = FullScreen::headless().screens().screens;
        let Some(screen) = screens
            .into_iter()
            .map(|s| s.json(true))
            .find(|s| selection::matches(s, &args["screen"]))
        else {
            return HeadlessFrame::set(HeadlessCapture::NoFrame);
        };
        let fw = ((f64::from(self.viewport.0) * f64::from(self.brush.scale)).round() as u32).max(1);
        let fh = ((f64::from(self.viewport.1) * f64::from(self.brush.scale)).round() as u32).max(1);
        let Ok([cx, cy, cw, ch]) = selection::crop(&screen, &args["rect"], fw, fh) else {
            return HeadlessFrame::set(HeadlessCapture::NoFrame);
        };
        if let Ok(Some(css)) = selection::point(&args["point"]) {
            let sl = screen["left"].as_f64().unwrap_or(0.);
            let st = screen["top"].as_f64().unwrap_or(0.);
            let scale = screen["devicePixelRatio"].as_f64().unwrap_or(1.);
            if selection::map_point(css, [sl, st], scale, [cx, cy]).is_err() {
                return HeadlessFrame::set(HeadlessCapture::NoFrame);
            }
        }
        if sizes([(cw, ch)]).is_err() || !crate::screen_capture::frame_within_budget(fw, fh) {
            return HeadlessFrame::set(HeadlessCapture::NoFrame);
        }
        if !crate::screen_capture::has_queue_room(fw, fh) {
            return HeadlessFrame::set(HeadlessCapture::QueueFull);
        }
        let include_cursor = args["cursor"] == "always";
        let hidden = (!include_cursor).then(|| self.pointer.take()).flatten();
        if hidden.is_some() {
            self.dirty = true;
        }
        let pixels = self.frame_with_canvas_tick(crate::paint::FrameTarget::Pixels, false);
        let succeeded = self.last_frame_succeeded();
        if let Some(pointer) = hidden {
            self.pointer = Some(pointer);
            self.dirty = true;
        }
        if !succeeded {
            return HeadlessFrame::set(HeadlessCapture::PaintFailed);
        }
        let Some(pixmap) = pixels else {
            return HeadlessFrame::set(HeadlessCapture::PaintFailed);
        };
        let Ok(crop) = selection::crop(&screen, &args["rect"], pixmap.width(), pixmap.height())
        else {
            return HeadlessFrame::set(HeadlessCapture::NoFrame);
        };
        if sizes([(crop[2], crop[3])]).is_err() {
            return HeadlessFrame::set(HeadlessCapture::NoFrame);
        }
        let tight = crop_pixmap_rgba(&pixmap, crop);
        drop(pixmap);
        HeadlessFrame::set(HeadlessCapture::Ready(tight))
    }

    fn headless_capture_bound(&self) -> bool {
        crate::desktop::is_headless_displays()
            && !self.requests.packages.is_agent("screen-capture")
            && self.requests.packages.serves("window-management")
            && !self.requests.packages.is_agent("window-management")
    }

    pub(super) fn dispatch_package(
        &mut self,
        extension: &str,
        body: &[u8],
        reply: exact_runner::Reply,
        now: f64,
        wake: &Arc<dyn Fn() + Send + Sync>,
    ) {
        let _headless = if extension == "screen-capture" && self.headless_capture_bound() {
            match capture_args(body) {
                Some(args) => self.headless_capture_crop(&args),
                None => crate::desktop::HeadlessFrame::none(),
            }
        } else {
            crate::desktop::HeadlessFrame::none()
        };
        crate::desktop::surface(self.viewport, self.brush.scale, self.pointer);
        self.requests.packages.dispatch(body, reply, now, wake);
    }

    pub(super) fn dispatch_admitted_packages(
        &mut self,
        ready: Vec<u64>,
        now: f64,
        wake: &Arc<dyn Fn() + Send + Sync>,
    ) {
        for ticket in ready {
            let Some(entry) = self.requests.packages.take_admitted(ticket) else {
                continue;
            };
            let _headless = if entry.extension == "screen-capture"
                && entry.name == "captureScreens"
                && self.headless_capture_bound()
            {
                self.headless_capture_crop(&entry.args)
            } else {
                crate::desktop::HeadlessFrame::none()
            };
            crate::desktop::surface(self.viewport, self.brush.scale, self.pointer);
            self.requests
                .packages
                .dispatch_one_admitted(entry, now, wake);
        }
    }
}

#[cfg(test)]
#[path = "packages_registrations_tests.rs"]
mod tests;
