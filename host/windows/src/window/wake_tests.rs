//! Worker wakes on the window's event loop (`wake.rs`): one posted per turn,
//! a refused post, input that serves results once no turn has ended for a
//! frame (or, taken by the editor, asks for their turn), native modal loops,
//! and, on winit's own loop, frames and results with a burst queued before
//! each frame ([`Dispatch`]).
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::{DeviceId, MouseScrollDelta, TouchPhase},
};

pub(super) fn run(events: &ActiveEventLoop, proxy: EventLoopProxy<crate::accessibility::Event>) {
    a_burst_posts_one_wake_until_a_turn_drains(events, proxy.clone());
    a_refused_wake_leaves_the_gate_open(proxy.clone());
    input_serves_results_once_no_turn_has_ended_for_a_frame(events, proxy.clone());
    input_the_editor_takes_asks_for_overdue_results(proxy.clone());
    a_wheel_burst_serves_results_and_delivers_its_run_once(events, proxy.clone());
    a_modal_loop_forwards_wakes_unless_winits_handler_runs(proxy.clone());
    a_wake_past_the_modal_deadline_draws_the_frame(events, proxy);
}

fn a_burst_posts_one_wake_until_a_turn_drains(
    events: &ActiveEventLoop,
    proxy: EventLoopProxy<crate::accessibility::Event>,
) {
    let plan = contract::compile("component App\n  view\n    text \"wakes\"\n")
        .unwrap()
        .encode();
    let mut app = windowless_app(proxy, &plan);
    let sender = app.wakes.sender().clone();
    assert_eq!(sender.send(), Ok(true));
    for _ in 0..31 {
        assert_eq!(sender.send(), Ok(false), "a burst posts one wake");
    }
    // `take_queued` counts what winit's hook takes.
    assert_eq!(app.wakes.take_queued(), 1);
    assert!(sender.gate().owed(), "taken, the wake waits for its turn");
    app.about_to_wait::<false>(events);
    assert!(!sender.gate().owed());
    assert_eq!(
        sender.send(),
        Ok(true),
        "a result after the turn posts again"
    );
    assert_eq!(app.wakes.take_queued(), 1);
    assert!(!app.failed);
}

/// On a thread of its own, whose queue this fills, so winit's stays usable.
fn a_refused_wake_leaves_the_gate_open(proxy: EventLoopProxy<crate::accessibility::Event>) {
    std::thread::spawn(move || {
        let wakes = wake::Wakes::new(proxy).unwrap();
        let sender = wakes.sender().clone();
        assert!(wakes.fill_queue() > 0);
        assert!(sender.send().is_err(), "a full queue refuses the wake");
        assert!(!sender.gate().owed(), "and leaves the gate open");
        assert_eq!(wakes.take_queued(), 0);
        assert_eq!(sender.send(), Ok(true), "the next result posts again");
        assert_eq!(wakes.take_queued(), 1);
    })
    .join()
    .unwrap();
}

/// Input that keeps winit's dispatch from ending holds off the turn before
/// the loop waits. An input serves the results whose wake winit's hook took
/// once no turn has ended for a frame (`wake::RESULT_WAIT`), and leaves them
/// to that turn before then.
fn input_serves_results_once_no_turn_has_ended_for_a_frame(
    events: &ActiveEventLoop,
    proxy: EventLoopProxy<crate::accessibility::Event>,
) {
    let plan = contract::compile("component App\n  view\n    text \"input\"\n")
        .unwrap()
        .encode();
    let mut app = windowless_app(proxy, &plan);
    let moved = || WindowEvent::CursorMoved {
        device_id: DeviceId::dummy(),
        position: PhysicalPosition::new(10., 10.),
    };
    app.wakes.sender().notify();
    assert_eq!(app.wakes.take_queued(), 1, "winit's hook took the wake");
    // An hour ahead, the last turn stays under a frame old however slowly
    // this runs.
    app.wakes.served(Instant::now() + Duration::from_secs(3600));
    app.window_event::<false>(events, WindowId::dummy(), moved());
    assert!(
        app.wakes.sender().gate().owed(),
        "while the last turn ended under a frame ago, results wait for the turn before the loop waits"
    );
    app.wakes.served(Instant::now() - Duration::from_secs(1));
    app.window_event::<false>(events, WindowId::dummy(), moved());
    assert!(
        !app.wakes.sender().gate().owed(),
        "the input served the results"
    );
    assert!(!app.failed);
}

/// Input the windowless editor takes never reaches `window_event`. Once no
/// turn has ended for a frame, the editor's hook asks for the results' turn
/// by posting a winit user event, and asks again only a frame later.
#[allow(unsafe_code)]
fn input_the_editor_takes_asks_for_overdue_results(
    proxy: EventLoopProxy<crate::accessibility::Event>,
) {
    use std::cell::{OnceCell, RefCell};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetQueueStatus, MSG, QS_POSTMESSAGE};

    let plan = contract::compile("component App\n  view\n    text \"editor\"\n")
        .unwrap()
        .encode();
    let app = Rc::new(RefCell::new(windowless_app(proxy, &plan)));
    let owner = Rc::new(OnceCell::new());
    assert!(owner.set(Rc::downgrade(&app)).is_ok());
    let field_input = app.borrow().field_input.clone();
    // An editor that takes every message.
    let hook = service::editor_input_with(owner, field_input, || true, |_| true);
    let message: MSG = unsafe { std::mem::zeroed() };
    // Whether the hook took the message and posted to this thread meanwhile:
    // the low word counts what arrived since the previous call.
    let posted = || {
        unsafe { GetQueueStatus(QS_POSTMESSAGE) };
        assert!(hook(std::ptr::from_ref(&message).cast()));
        let arrived = unsafe { GetQueueStatus(QS_POSTMESSAGE) };
        arrived & QS_POSTMESSAGE != 0
    };
    app.borrow().wakes.sender().notify();
    assert_eq!(
        app.borrow().wakes.take_queued(),
        1,
        "winit's hook took the wake"
    );
    app.borrow()
        .wakes
        .served(Instant::now() + Duration::from_secs(3600));
    assert!(!posted(), "under a frame after the last turn, results wait");
    app.borrow()
        .wakes
        .served(Instant::now() - Duration::from_secs(1));
    assert!(posted(), "then the editor's input asks for their turn");
    assert!(
        app.borrow().wakes.sender().gate().owed(),
        "which is yet to run"
    );
    assert!(!posted(), "and is not asked for again within a frame");
}

/// Wheel reports wait for their frame, and the turn after it takes the
/// results. Reports that keep winit's dispatch from ending hold off both:
/// once no turn has ended for a frame, a report serves the results, which
/// delivers the run gathered so far once, and then starts a run of its own.
fn a_wheel_burst_serves_results_and_delivers_its_run_once(
    events: &ActiveEventLoop,
    proxy: EventLoopProxy<crate::accessibility::Event>,
) {
    let plan = contract::compile(
        r#"component App
  state count = 0
  state delta = 0
  action wheel(e: WheelEvent)
    count = count + 1
    delta = delta + e.deltaY
    preventDefault()
  view
    box width=160 height=80 wheel=wheel
"#,
    )
    .unwrap()
    .encode();
    let window = events
        .create_window(
            Window::default_attributes()
                .with_visible(false)
                .with_inner_size(PhysicalSize::new(160, 80)),
        )
        .unwrap();
    let id = window.id();
    let mut app = windowless_app(proxy, &plan);
    app.window = Some(Rc::new(window));
    app.direct = false;
    app.pointer = (10., 10.);
    app.presenter.as_mut().unwrap().frame();
    // No frame falls due during the burst.
    app.next_frame = Instant::now() + Duration::from_secs(3600);
    let mut at_ms = 0.;
    let mut report = |app: &mut App<()>| {
        at_ms += 1.;
        app.test_now_ms = Some(at_ms);
        app.window_event::<false>(
            events,
            id,
            WindowEvent::MouseWheel {
                device_id: DeviceId::dummy(),
                delta: MouseScrollDelta::PixelDelta(PhysicalPosition::new(0., -app.scale)),
                phase: TouchPhase::Moved,
            },
        );
    };
    let delivered = |app: &App<()>| {
        let runner = app.presenter.as_ref().unwrap().host().runner();
        [runner.slot("count"), runner.slot("delta")].map(|slot| match slot {
            Some(exact_runner::Value::Number(n)) => *n,
            other => panic!("{other:?}"),
        })
    };
    app.wakes.sender().notify();
    assert_eq!(app.wakes.take_queued(), 1, "winit's hook took the wake");
    app.wakes.served(Instant::now() + Duration::from_secs(3600));
    for _ in 0..3 {
        report(&mut app);
    }
    assert!(app.wheel.waiting(), "the reports wait for their frame");
    assert_eq!(delivered(&app), [0., 0.]);
    assert!(app.wakes.sender().gate().owed(), "and so do the results");
    app.wakes.served(Instant::now() - Duration::from_secs(1));
    report(&mut app);
    assert!(
        !app.wakes.sender().gate().owed(),
        "the report served the results"
    );
    assert_eq!(delivered(&app), [1., 3.], "and delivered the run once");
    assert!(app.wheel.waiting(), "its own report waits for the frame");
    app.wakes.sender().notify();
    assert_eq!(app.wakes.take_queued(), 1);
    app.wakes.served(Instant::now() + Duration::from_secs(3600));
    report(&mut app);
    assert!(
        app.wakes.sender().gate().owed(),
        "under a frame after the last turn, the next results wait"
    );
    assert_eq!(delivered(&app), [1., 3.]);
    assert!(!app.failed);
}

/// A native modal loop dispatches a wake to the wake window, which asks
/// winit for a turn and drains the gate, so the next result posts again.
/// While winit's handler runs, winit would hold that request until the
/// handler returns: the gate stays owed for the turn after it.
fn a_modal_loop_forwards_wakes_unless_winits_handler_runs(
    proxy: EventLoopProxy<crate::accessibility::Event>,
) {
    let wakes = wake::Wakes::new(proxy).unwrap();
    let sender = wakes.sender().clone();
    {
        let _running = wakes.handler().enter();
        assert_eq!(sender.send(), Ok(true));
        assert_eq!(wakes.dispatch_queued(), 1);
        assert!(sender.gate().owed(), "the turn after the handler is owed");
        assert_eq!(sender.send(), Ok(false), "and no other wake is posted");
    }
    assert!(wakes.drain());
    for _ in 0..3 {
        assert_eq!(sender.send(), Ok(true), "a result posts a wake");
        assert_eq!(wakes.dispatch_queued(), 1);
        assert!(!sender.gate().owed(), "which asked winit for a turn");
    }
}

/// A native modal loop's frame comes from its timer, whose `WM_TIMER` a run
/// of forwarded wakes would hold off: a wake's turn past the timer's
/// deadline draws the frame, and one before it serves the results only.
fn a_wake_past_the_modal_deadline_draws_the_frame(
    events: &ActiveEventLoop,
    proxy: EventLoopProxy<crate::accessibility::Event>,
) {
    let plan = contract::compile("component App\n  view\n    text \"modal\"\n")
        .unwrap()
        .encode();
    let window = Rc::new(
        events
            .create_window(
                Window::default_attributes()
                    .with_visible(false)
                    .with_inner_size(PhysicalSize::new(160, 80)),
            )
            .unwrap(),
    );
    let RawWindowHandle::Win32(raw) = window.window_handle().unwrap().as_raw() else {
        panic!("expected a Win32 window handle");
    };
    let mut app = windowless_app(proxy.clone(), &plan);
    app.window = Some(window);
    app.direct = false;
    app.modal.install(raw.hwnd.get(), proxy);
    let _dialog = app.modal.enter();
    app.presenter.as_mut().unwrap().frame();
    for due in [false, true] {
        app.next_frame = app.started;
        let deadline = if due {
            Instant::now() - Duration::from_secs(1)
        } else {
            Instant::now() + Duration::from_secs(3600)
        };
        app.modal.wait_until(Some(deadline));
        app.wakes.sender().notify();
        assert_eq!(app.wakes.take_queued(), 1);
        let frames = app.frames;
        app.service_event::<false>(events, crate::accessibility::Event::Wake);
        assert_eq!(app.frames, frames + u64::from(due), "due={due}");
        assert!(!app.wakes.sender().gate().owed(), "due={due}");
    }
    assert!(!app.failed);
}

/// Results published in a burst before each frame is asked for, on winit's
/// own loop with the production message hook (`wake::event_loop`). The
/// burst's one wake is queued ahead of the frame's `WM_PAINT`: the hook
/// takes it, the frame draws, and only then does the turn before the loop
/// waits (`AboutToWait`) drain it. Then a result published after the last
/// turn ends the loop's wait.
pub(super) struct Dispatch {
    /// Visible, since Windows paints no hidden window.
    window: Window,
    wakes: wake::Wakes,
    published: Arc<Published>,
    /// The late result's publisher.
    late: Option<std::thread::JoinHandle<()>>,
    /// Turns that found a turn owed.
    turns: usize,
    frames: usize,
    asked: bool,
    stall: Instant,
}

#[derive(Default)]
struct Published {
    results: AtomicUsize,
    wakes: AtomicUsize,
}

impl Published {
    fn publish(&self, sender: &wake::WakeSender) {
        self.results.fetch_add(1, SeqCst);
        if sender.send().expect("the queue took the wake") {
            self.wakes.fetch_add(1, SeqCst);
        }
    }

    /// `count` results from another thread, before this returns.
    fn burst(self: &Arc<Self>, sender: &wake::WakeSender, count: usize) {
        let (published, sender) = (self.clone(), sender.clone());
        std::thread::spawn(move || (0..count).for_each(|_| published.publish(&sender)))
            .join()
            .unwrap();
    }
}

impl Dispatch {
    const FRAMES: usize = 60;
    const BURST: usize = 8;
    /// Bounds the test; only a lost wake, or a frame that never draws, reaches it.
    const STALL: Duration = Duration::from_secs(10);

    pub(super) fn start(
        events: &ActiveEventLoop,
        proxy: EventLoopProxy<crate::accessibility::Event>,
    ) -> Self {
        let window = events
            .create_window(
                Window::default_attributes()
                    .with_title("Wake dispatch regression")
                    .with_active(false)
                    .with_inner_size(LogicalSize::new(64., 64.)),
            )
            .unwrap();
        let wakes = wake::Wakes::new(proxy).unwrap();
        let stall = Instant::now() + Self::STALL;
        events.set_control_flow(ControlFlow::WaitUntil(stall));
        let mut dispatch = Self {
            window,
            wakes,
            published: Arc::default(),
            late: None,
            turns: 0,
            frames: 0,
            asked: false,
            stall,
        };
        dispatch.ask();
        dispatch
    }

    /// Publishes a burst, then asks for a frame.
    fn ask(&mut self) {
        let wakes = self.published.wakes.load(SeqCst);
        self.published.burst(self.wakes.sender(), Self::BURST);
        assert_eq!(
            self.published.wakes.load(SeqCst),
            wakes + 1,
            "a burst posts one wake"
        );
        self.window.request_redraw();
        self.asked = true;
    }

    /// Follows the loop's events; returns whether the test ended, at its
    /// last `AboutToWait`.
    pub(super) fn observe(
        &mut self,
        event: &winit::event::Event<crate::accessibility::Event>,
        events: &ActiveEventLoop,
    ) -> bool {
        use winit::event::Event as Loop;
        match event {
            Loop::NewEvents(StartCause::ResumeTimeReached { .. }) => panic!(
                "stalled with {} results published and {} frames drawn",
                self.published.results.load(SeqCst),
                self.frames
            ),
            Loop::UserEvent(crate::accessibility::Event::Wake) => {
                panic!("a wake reached the wake window: winit's hook did not take it")
            }
            Loop::WindowEvent {
                window_id,
                event: WindowEvent::RedrawRequested,
            } if *window_id == self.window.id() => self.frame(),
            Loop::AboutToWait => return self.turn(events),
            _ => {}
        }
        false
    }

    /// A paint other than the one a turn asked for draws no frame here.
    fn frame(&mut self) {
        if !std::mem::take(&mut self.asked) {
            return;
        }
        self.frames += 1;
        assert!(
            self.wakes.sender().gate().owed(),
            "the burst's wake, queued first, ran no turn before the frame"
        );
    }

    fn turn(&mut self, events: &ActiveEventLoop) -> bool {
        assert!(Instant::now() < self.stall, "{} frames drawn", self.frames);
        assert!(!self.asked, "the frame asked for drew before this turn");
        // A result published from here on posts another wake.
        self.turns += usize::from(self.wakes.drain());
        events.set_control_flow(ControlFlow::WaitUntil(self.stall));
        match self.late.take() {
            None if self.frames < Self::FRAMES => {
                assert_eq!(
                    self.turns, self.frames,
                    "each burst's turn followed its frame"
                );
                self.ask();
                false
            }
            None => {
                let (published, sender) = (self.published.clone(), self.wakes.sender().clone());
                // Published after this turn's drain: short of the stall
                // bound, only its wake ends the loop's wait.
                self.late = Some(std::thread::spawn(move || published.publish(&sender)));
                false
            }
            Some(late) if self.turns == self.frames => {
                self.late = Some(late);
                false
            }
            Some(late) => {
                late.join().unwrap();
                assert_eq!(
                    self.turns,
                    self.published.wakes.load(SeqCst),
                    "a turn other than the one before the loop waits drained a wake"
                );
                assert_eq!(
                    self.published.results.load(SeqCst),
                    Self::FRAMES * Self::BURST + 1
                );
                true
            }
        }
    }
}
