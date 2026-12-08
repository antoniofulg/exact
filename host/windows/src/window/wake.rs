//! Worker wakes for the window's event loop.
//!
//! A worker that publishes a result (a decoded picture, an executor answer:
//! anything `exact_painted::set_event_waker` hears) asks the presentation
//! thread for a service turn. Win32 retrieves posted messages ahead of input,
//! and synthesizes `WM_PAINT` only once neither is waiting (`GetMessage`'s
//! order: <https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-getmessage>),
//! so a turn for each posted result would keep a due frame behind them all.
//!
//! A result's turn is therefore the one winit runs before it waits
//! (`AboutToWait`), which comes once every waiting message has been
//! dispatched, a due frame's `WM_PAINT` included. [`WakeGate`] posts one wake
//! message until that turn drains it, and winit's message hook takes the
//! message, whose only work is to end the wait. Input that arrives faster
//! than it is handled holds that turn off, so input serves results once no
//! turn has ended for `RESULT_WAIT` (`App::serve_overdue`); input the
//! windowless editor takes asks for that turn (`App::ask_for_overdue_results`).
//!
//! A native modal loop (a menu, a move or size, a file dialog, a drag) sends
//! no `AboutToWait`. It dispatches the message to the wake window instead,
//! which asks winit for the turn as a user event. That turn first draws a
//! frame whose deadline has passed (`App::service_event`), and entering the
//! loop asks for the turn owed as it began (`modal.rs`). A loop opened inside
//! winit's handler (a context menu) is the exception: winit holds what it is
//! sent until its handler returns, so the gate stays owed for the turn after
//! it ([`Handler`]).
//!
//! A result has no order against input that an app could rely on: it lands
//! whenever its worker finishes. A native timer and what the person did
//! elsewhere (another launch, a file dialog's answer, the tray, a hotkey) do
//! have one, so they stay winit user events, whose turns run as they arrive,
//! ahead of later input.
//!
//! The message is posted with `PostMessageW` and its result checked: a
//! thread's queue refuses posts past 10,000 messages
//! (<https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-postmessagew>).
//! Winit's `EventLoopProxy::send_event` queues its event before it posts and
//! ignores a refusal, which leaves that event, and each later one, a post behind.
use std::{
    cell::Cell,
    rc::Rc,
    sync::atomic::{
        AtomicU64,
        Ordering::{AcqRel, Acquire, Relaxed, Release},
    },
};

/// Whether a turn is owed: a wake is posted, or was taken, and no turn has
/// drained since. Producers that find one owed add to it.
///
/// The state is odd while a turn is owed. A post's claim adds one, and so
/// does the drain or the refusal that ends it, so each claim's value is its
/// own: a refused post releases only its claim, never one that a later post
/// made after a turn drained the first.
#[derive(Default)]
pub(crate) struct WakeGate {
    state: AtomicU64,
}

impl WakeGate {
    /// A producer published a result: post a wake with `send` unless a turn
    /// is already owed. Returns whether it posted. A refused post leaves the
    /// gate open: the next result posts again, and the loop's next turn takes
    /// the results that found a turn owed meanwhile.
    pub(crate) fn post<E>(&self, send: impl FnOnce() -> Result<(), E>) -> Result<bool, E> {
        // Release, also when a turn is already owed: the drain that ends the
        // claim sees the result published before this.
        let previous = self.state.fetch_or(1, AcqRel);
        if previous & 1 == 1 {
            return Ok(false);
        }
        let claim = previous | 1;
        send().map(|()| true).inspect_err(|_| {
            // Fails once a turn has drained the claim, leaving a later one owed.
            let _ = self
                .state
                .compare_exchange(claim, claim.wrapping_add(1), Release, Relaxed);
        })
    }

    /// A turn is about to take every producer's results: a result published
    /// from now on posts another wake. Returns whether a turn was owed.
    pub(crate) fn drain(&self) -> bool {
        let state = self.state.load(Relaxed);
        // While a claim is owed only its own refusal moves the state, and
        // then no turn is owed. Acquire: this turn sees every result
        // published before the claim it ends.
        state & 1 == 1
            && self
                .state
                .compare_exchange(state, state.wrapping_add(1), AcqRel, Relaxed)
                .is_ok()
    }

    pub(crate) fn owed(&self) -> bool {
        self.state.load(Acquire) & 1 == 1
    }

    /// A native modal loop dispatched a wake to the wake window: whether to
    /// ask winit for a turn. Each request drains the gate, so a result
    /// published after it posts another wake, which asks again. Winit takes
    /// its oldest event at each of its posts, so a request whose post a full
    /// queue refused is delivered by the next one's.
    ///
    /// While winit's handler runs, winit holds a request until the handler
    /// returns, and a loop opened inside it would gather one per result. The
    /// gate then stays owed, for the turn before the loop waits once the
    /// handler has returned, and producers post nothing meanwhile.
    pub(crate) fn forward(&self, handler_running: bool) -> bool {
        !handler_running && self.drain()
    }
}

/// Whether winit's handler is running: the application handler
/// (`file_drop::Window`) enters it in each of its methods. Winit holds an
/// event it is sent meanwhile until the handler returns, so a native modal
/// loop opened inside it (a context menu, a paste warning) cannot run a turn.
#[derive(Clone, Default)]
pub(crate) struct Handler(Rc<Cell<bool>>);

impl Handler {
    pub(crate) fn enter(&self) -> Running {
        let entered = self.0.replace(true);
        debug_assert!(!entered, "winit does not reenter its handler");
        Running(self.0.clone())
    }

    pub(crate) fn running(&self) -> bool {
        self.0.get()
    }
}

/// Winit's handler runs until this drops.
pub(crate) struct Running(Rc<Cell<bool>>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod os {
    use super::{Handler, WakeGate};
    use crate::accessibility::Event;
    use std::{
        cell::Cell,
        ffi::c_void,
        sync::{Arc, OnceLock},
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::HWND,
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, PostMessageW, RegisterWindowMessageW, HWND_MESSAGE,
                MSG, WM_NCDESTROY,
            },
        },
    };
    use winit::{
        error::EventLoopError,
        event_loop::{EventLoop, EventLoopProxy},
        platform::windows::EventLoopBuilderExtWindows,
    };

    /// The registered `Exact.Wake` message; none if Windows refused it.
    fn wake_message() -> Option<u32> {
        static MESSAGE: OnceLock<u32> = OnceLock::new();
        let id = *MESSAGE.get_or_init(|| {
            let name: Vec<u16> = "Exact.Wake\0".encode_utf16().collect();
            unsafe { RegisterWindowMessageW(name.as_ptr()) }
        });
        (id != 0).then_some(id)
    }

    /// The window's event loop, on the calling thread
    /// (`crate::on_desktop_stack`'s, not the process's first). Winit keeps
    /// one message hook: it takes the wakes, then asks `hook`, which returns
    /// whether it took the message.
    pub(crate) fn event_loop(
        mut hook: impl FnMut(*const c_void) -> bool + 'static,
    ) -> Result<EventLoop<Event>, EventLoopError> {
        let mut builder = EventLoop::<Event>::with_user_event();
        builder.with_any_thread(true);
        builder.with_msg_hook(move |message| taken(message) || hook(message));
        builder.build()
    }

    /// Whether `message` is a wake, which winit's own dispatch takes in its
    /// message hook. Its turn is `AboutToWait`'s, after the dispatch.
    fn taken(message: *const c_void) -> bool {
        let Some(wake) = wake_message() else {
            return false;
        };
        // The hook lends this MSG until it returns.
        unsafe { message.cast::<MSG>().as_ref() }.is_some_and(|m| m.message == wake)
    }

    /// The longest results wait for a turn while input holds off the turn
    /// before the loop waits: a frame at 60 Hz, counted from the end of the
    /// last turn, so that input which arrives during a long turn does not
    /// start the next one at once.
    pub(crate) const RESULT_WAIT: Duration = Duration::from_micros(16_667);

    /// The message-only window wakes are posted to. It belongs to the event
    /// loop's thread, which alone may destroy it.
    pub(crate) struct Wakes {
        window: HWND,
        sender: WakeSender,
        handler: Handler,
        /// When the last turn ended, or was asked for.
        served: Cell<Instant>,
    }

    /// Posts wakes to [`Wakes`]' window, from any thread.
    #[derive(Clone)]
    pub(crate) struct WakeSender {
        window: isize,
        message: u32,
        gate: Arc<WakeGate>,
    }

    /// What the wake window needs in a native modal loop; the window owns it
    /// until `WM_NCDESTROY`.
    struct Forward {
        message: u32,
        gate: Arc<WakeGate>,
        handler: Handler,
        proxy: EventLoopProxy<Event>,
    }

    impl Wakes {
        pub(crate) fn new(proxy: EventLoopProxy<Event>) -> Result<Self, String> {
            let message = wake_message().ok_or_else(|| {
                format!(
                    "could not register the wake message: {}",
                    std::io::Error::last_os_error()
                )
            })?;
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let window = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    std::ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            if window.is_null() {
                return Err(format!(
                    "could not create the wake window: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let gate = Arc::new(WakeGate::default());
            let handler = Handler::default();
            let forward = Box::into_raw(Box::new(Forward {
                message,
                gate: gate.clone(),
                handler: handler.clone(),
                proxy,
            }));
            if unsafe { SetWindowSubclass(window, Some(dispatched), 0, forward as usize) } == 0 {
                unsafe {
                    drop(Box::from_raw(forward));
                    DestroyWindow(window);
                }
                return Err("could not observe the wake window".into());
            }
            Ok(Self {
                window,
                sender: WakeSender {
                    window: window as isize,
                    message,
                    gate,
                },
                handler,
                served: Cell::new(Instant::now()),
            })
        }

        pub(crate) fn sender(&self) -> &WakeSender {
            &self.sender
        }

        pub(crate) fn handler(&self) -> &Handler {
            &self.handler
        }

        /// A turn is about to take every result ([`WakeGate::drain`]).
        /// Returns whether a turn was owed.
        pub(crate) fn drain(&self) -> bool {
            self.sender.gate.drain()
        }

        /// A turn ended at `at`, or was asked for then.
        pub(crate) fn served(&self, at: Instant) {
            self.served.set(at);
        }

        /// Whether a turn is owed and none has ended, or been asked for, in
        /// the last [`RESULT_WAIT`].
        pub(crate) fn overdue(&self, now: Instant) -> bool {
            self.sender.gate.owed()
                && now.saturating_duration_since(self.served.get()) >= RESULT_WAIT
        }

        /// Removes every message waiting for the wake window; returns how
        /// many were wakes winit's hook takes.
        #[cfg(test)]
        pub(crate) fn take_queued(&self) -> usize {
            use windows_sys::Win32::UI::WindowsAndMessaging::{PeekMessageW, PM_REMOVE};
            let mut wakes = 0;
            let mut message: MSG = unsafe { std::mem::zeroed() };
            while unsafe { PeekMessageW(&mut message, self.window, 0, 0, PM_REMOVE) } != 0 {
                wakes += usize::from(taken(std::ptr::from_ref(&message).cast()));
            }
            wakes
        }

        /// Dispatches every message waiting for the wake window, as a native
        /// modal loop does; returns how many there were.
        #[cfg(test)]
        pub(crate) fn dispatch_queued(&self) -> usize {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, PeekMessageW, PM_REMOVE,
            };
            let mut dispatched = 0;
            let mut message: MSG = unsafe { std::mem::zeroed() };
            while unsafe { PeekMessageW(&mut message, self.window, 0, 0, PM_REMOVE) } != 0 {
                unsafe { DispatchMessageW(&message) };
                dispatched += 1;
            }
            dispatched
        }

        /// Posts other messages to the wake window until this thread's queue
        /// refuses one; returns how many it took.
        #[cfg(test)]
        pub(crate) fn fill_queue(&self) -> usize {
            use windows_sys::Win32::UI::WindowsAndMessaging::WM_NULL;
            // Windows' limit is 10,000 posted messages unless configured lower.
            const BOUND: usize = 1_000_000;
            let posted = (0..BOUND)
                .take_while(|_| unsafe { PostMessageW(self.window, WM_NULL, 0, 0) } != 0)
                .count();
            assert!(posted < BOUND, "the queue refused no message");
            posted
        }
    }

    impl Drop for Wakes {
        fn drop(&mut self) {
            unsafe { DestroyWindow(self.window) };
        }
    }

    impl WakeSender {
        /// Ask for a service turn, after publishing the result it is for.
        /// Returns whether a wake was posted; the error is `PostMessageW`'s
        /// (a full queue, or the wake window destroyed as the app ended).
        pub(crate) fn send(&self) -> Result<bool, String> {
            self.gate.post(|| {
                if unsafe { PostMessageW(self.window as HWND, self.message, 0, 0) } != 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error().to_string())
                }
            })
        }

        /// [`Self::send`] for a producer the gate answers for: a refused
        /// post leaves the gate open ([`WakeGate::post`]).
        pub(crate) fn notify(&self) {
            let _ = self.send();
        }

        pub(crate) fn closure(&self) -> impl Fn() + Send + Sync + 'static {
            let sender = self.clone();
            move || sender.notify()
        }

        #[cfg(test)]
        pub(crate) fn gate(&self) -> &WakeGate {
            &self.gate
        }
    }

    /// The wake window's subclass. A wake reaches it only when a loop other
    /// than winit's own dispatched it, since winit's hook takes the rest: a
    /// native modal loop, which sends no `AboutToWait`. So its turn is asked
    /// for as a winit user event ([`WakeGate::forward`]).
    unsafe extern "system" fn dispatched(
        window: HWND,
        message: u32,
        wparam: usize,
        lparam: isize,
        subclass: usize,
        data: usize,
    ) -> isize {
        unsafe {
            let forward = &*(data as *const Forward);
            if message == forward.message {
                if forward.gate.forward(forward.handler.running()) {
                    // Only a closed loop refuses, and it has no turn to ask for.
                    let _ = forward.proxy.send_event(Event::Wake);
                }
                return 0;
            }
            if message == WM_NCDESTROY {
                RemoveWindowSubclass(window, Some(dispatched), subclass);
                drop(Box::from_raw(data as *mut Forward));
            }
            DefSubclassProc(window, message, wparam, lparam)
        }
    }
}

#[cfg(all(windows, test))]
pub(crate) use os::WakeSender;
#[cfg(windows)]
pub(crate) use os::{event_loop, Wakes};

#[cfg(test)]
#[path = "wake/tests.rs"]
mod tests;
