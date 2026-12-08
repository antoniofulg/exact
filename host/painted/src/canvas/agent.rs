//! The agent API in the reader's own process (LLP 1012; LLP 1107 D1's
//! `--reader`): `scripts/agent.mjs android --reader` drives the app the
//! reader shows, on a phone, by the Linux host's own protocol. A request is
//! one JSON line and its answer another, as on stdio ([`crate::agent`]);
//! here they cross by `Native.agent`, on the thread that holds the host,
//! from a socket the shell opens for adb (`host/android`, `AgentDrive`).
//!
//! [`CanvasHost::agent`] uses the shared agent handlers. A live request
//! leaves painting to the reader's normal turn, which publishes layer
//! recordings with their tracks. In a seekable drive:
//!
//! - **Its paints reach the reader.** The handler paints as it goes (a
//!   `clock` may paint several times), each paint a stream that defines
//!   faces, pictures and rows the next ones draw with. A recording that
//!   finishes over one the reader has not taken hands the older one here
//!   ([`kept`]), and the reader takes them oldest first ([`next_stream`]).
//! - **What it painted was displayed.** A display admits a touch only on
//!   what its last displayed frame showed, and the handler's own paints
//!   are not displayed frames. After each request the host takes one
//!   display turn, so the next request finds what this one made.
//! - **The clock belongs to the driver by default.** Only a `clock` request
//!   moves the runner's clock. With `--live`, the display owns time from
//!   boot and the reader plays its layers as it does in an ordinary launch.
//!
//! A frame capture's lease (`perf frames capture start`, `perf frames
//! live`) lends the clock to the display until it ends ([`lend`]): its
//! frames are measured as they come (LLP 1079.000 §7.1, `canvas/frames.rs`),
//! and a request that would take the clock back is refused meanwhile.
//!
//! A `screenshot` is answered by the carrier, which takes the device's picture.
//!
//! Only a launch that is a driver's is answered: one whose environment
//! says `EXACT_AGENT=1` or `EXACT_AGENT=live`. A production bake
//! drops that variable before anything reads it (LLP 1069.007 D2), so it
//! answers no request whatever its shell attaches.

use super::CanvasHost;
use crate::agent::{handle, handle_for_window};
use exact_runner::agent::carried;
use exact_runner::json::{error, field_bool, field_str};
use exact_runner::DataSource;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Keep the driver's streams in order while it seeks.
static DRIVEN: AtomicBool = AtomicBool::new(false);
/// A seekable drive holds the runner's clock from boot.
static SEEK: AtomicBool = AtomicBool::new(false);

/// A frame capture's lease lent the display the clock ([`lend`]), and how far
/// the display's wall is ahead of the runner's clock where it took over
/// (milliseconds, as `f64` bits).
static LENT: AtomicBool = AtomicBool::new(false);
static OFFSET: AtomicU64 = AtomicU64::new(0);

/// Whether the display holds a lent clock.
pub(crate) fn lent() -> bool {
    LENT.load(Ordering::Relaxed)
}

/// The display's wall less the runner's clock where a lease took over: the
/// host's turns run at the wall less this, so time goes on from where the
/// driver left it. Zero while nothing is lent.
pub(super) fn offset() -> f64 {
    if lent() {
        f64::from_bits(OFFSET.load(Ordering::Relaxed))
    } else {
        0.0
    }
}

/// A capture lease starts: the display owns time until [`unlend`], from the
/// runner's clock as it stands (no timer fires for the time the driver never
/// moved). A launch the display already times lends nothing.
pub(super) fn lend<D: DataSource>(
    p: &mut crate::presenter::Presenter<D>,
    started: std::time::Instant,
) {
    if lent() || clock(p).is_none() {
        return;
    }
    let offset = started.elapsed().as_secs_f64() * 1000.0 - p.host().now();
    OFFSET.store(offset.to_bits(), Ordering::Relaxed);
    LENT.store(true, Ordering::Relaxed);
    super::clock::set(super::clock::Clock::for_turn(started, None, offset));
    p.set_live_clock(Some(std::rc::Rc::new(move || {
        started.elapsed().as_secs_f64() * 1000.0 - offset
    })));
}

/// The lease ended: the driver's clock again, where the display left it.
pub(super) fn unlend<D: DataSource>(p: &mut crate::presenter::Presenter<D>) {
    if LENT.swap(false, Ordering::Relaxed) {
        let now = super::clock::hold(p.host().now());
        p.tick(now);
        p.set_live_clock(None);
    }
}

/// Whether the recorder queues every stream for the driver.
pub(crate) fn driven() -> bool {
    DRIVEN.load(Ordering::Relaxed)
}

/// Whether the drive launched with a seekable clock, even while it is lent.
pub(super) fn seekable() -> bool {
    SEEK.load(Ordering::Relaxed)
}

/// Who owns time from the boot. A driver's launch (`EXACT_AGENT=1`, the
/// reader's `--agent`) is the runner's seek clock from its boot, as the
/// stdio agent's: its clock starts at zero and its date at the drive's
/// epoch, and no frame before the driver's first request moves it (a live
/// clock there fired every boot timer due in the time since `started`, a
/// plan fetched from a URL included). Any other launch: the display's wall
/// from `started` (the timers RFC, D1).
pub(crate) fn own_time<D: DataSource + Default>(
    p: &mut crate::presenter::Presenter<D>,
    started: std::time::Instant,
) {
    let seek = std::env::var("EXACT_AGENT").as_deref() == Ok("1");
    SEEK.store(seek, Ordering::Relaxed);
    if seek {
        super::clock::set(super::clock::Clock::Held(p.host().now()));
    } else {
        p.set_live_clock(Some(crate::presenter::wall_since(started)));
        super::clock::set(super::clock::Clock::for_turn(started, None, 0.0));
    }
}

/// The clock the host's turns run at while a driver holds it, or from the
/// boot of a driver's launch: the runner's. `None` otherwise: the wall's.
/// While it is the runner's, a display turn presents no frame: frame tasks
/// run at the driver's clock steps, as virtual frames, not once per display
/// refresh at an unmoved time.
pub(super) fn clock<D: DataSource>(p: &crate::presenter::Presenter<D>) -> Option<f64> {
    (seekable() && !lent()).then(|| p.host().now())
}

/// A recording finished over `older`, which the reader never took. With a
/// driver it is queued for the reader; otherwise it is dropped. Unread
/// recordings carry their definitions in [`super::Recorder::finish_stream`].
pub(super) fn kept(older: Option<super::stream::Stream>) {
    super::stream::keep(older.filter(|_| driven()));
}

/// The oldest stream the reader has not taken, before the host's own turn.
pub fn next_stream() -> Option<super::stream::Stream> {
    super::stream::next_stream()
}

/// A turn's latest stream follows any older stream it could not split.
pub fn after_turn(latest: Option<super::stream::Stream>) -> Option<super::stream::Stream> {
    super::stream::after_turn(latest)
}

/// Whether a stream waits for the reader: it is owed another turn.
pub fn waiting() -> bool {
    super::stream::waiting()
}

impl<D: DataSource + Default> CanvasHost<D> {
    /// The reader's handler cannot run while the agent holds this thread.
    /// Service only its request handoff and answers until the operation returns.
    pub fn agent_with_reader(&mut self, line: &str, turn: crate::presenter::AgentTurn) -> String {
        let previous = self.p.set_agent_turn(Some(turn));
        let reply = self.agent(line);
        self.p.set_agent_turn(previous);
        reply
    }

    /// One request of the agent API, answered: a JSON line in, a JSON line
    /// out. `{"op":"ready"}` is the line the stdio carrier writes first.
    pub fn agent(&mut self, line: &str) -> String {
        if !carried() {
            return error("this launch does not carry the agent");
        }
        let live = !seekable();
        if !live && !DRIVEN.swap(true, Ordering::Relaxed) {
            self.p.set_live_clock(None);
        }
        let source_hold = exact_runner::agent::source_hold_refusal(line).is_some();
        let op = (!source_hold).then(|| field_str(line, "op")).flatten();
        match op.as_deref() {
            Some("ready") => {
                return format!(
                    "{{\"ready\":true,\"boot\":null,\"views\":{},\"error\":null}}",
                    self.p.node_count()
                )
            }
            Some("screenshot") => {
                return error("the reader's picture is the device's: the carrier takes it")
            }
            Some("perf") => {
                if let Some(reply) = self.frames_request(line) {
                    return reply;
                }
            }
            // An input's landing leaves the display's clock running.
            Some("clock") if live && !field_bool(line, "land") => {
                return serde_json::json!({"error": "--live runs the app on the wall clock, which the driver does not hold. Let real time pass between operations (perf frames live <ms> waits and measures), or drive without --live to move the clock.",
                    "code": "live-clock"}).to_string();
            }
            Some("clock") if lent() && !field_bool(line, "land") => {
                return serde_json::json!({"error": "Live frame capture holds the display's clock. Stop it with perf frames capture stop before using clock, held-clock or virtual-film operations.",
                    "code": "frame-health-clock-takeover"}).to_string();
            }
            _ => {}
        }
        let request = if source_hold {
            serde_json::Value::Null
        } else {
            serde_json::from_str::<serde_json::Value>(line).unwrap_or_default()
        };
        if let Some(aim) = self.p.reader_agent_tap(&request, self.scale) {
            return aim.map_or_else(|e| error(&e), |contact| contact.to_string());
        }
        let reply = if request["op"] == "tap" && request.get("scrollDrag").is_some() {
            if live && request["probe"] != true {
                self.p.tick(self.now());
            }
            self.p
                .agent_scroll_drag(&request)
                .unwrap_or_else(|e| error(&e))
        } else if live {
            handle_for_window(&mut self.p, line)
        } else {
            handle(&mut self.p, line)
        };
        if live {
            return reply;
        }
        // One display turn, a paint whatever changed: what the request made
        // is admitted to the next one, and its stream follows the handler's.
        self.p.repaint();
        self.force = true;
        let now = self.now();
        let turn = self.frame_held(now, false);
        // The handler's last stream, when the turn painted nothing over it.
        kept(super::stream::take_finished());
        kept(turn);
        reply
    }
}
