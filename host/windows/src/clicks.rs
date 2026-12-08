//! Native button positions, message timestamps, and Windows' interval and rectangle for multiple clicks.
//! https://devblogs.microsoft.com/oldnewthing/20041018-00/?p=37543
use std::{
    cell::RefCell,
    collections::{HashSet, VecDeque},
    rc::Rc,
};
#[cfg(windows)]
use winit::event::{ElementState, MouseButton};

const MAX_PENDING: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Button {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u16),
}

struct ButtonMessage {
    button: Button,
    pressed: bool,
    point: (i32, i32),
    time_ms: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ButtonSample {
    Native((i32, i32), u32),
    Absent,
    Lost,
}

#[derive(Default)]
struct Pending {
    /// Callbacks whose native samples were evicted on overflow, so they cannot consume later ones.
    dropped: usize,
    queue: VecDeque<ButtonMessage>,
    /// Buttons whose down callback took its native sample and still needs an up.
    held: HashSet<Button>,
}

impl Pending {
    fn push(&mut self, button: Button, pressed: bool, point: (i32, i32), time_ms: u32) {
        if self.queue.len() >= MAX_PENDING {
            self.queue.pop_front();
            self.dropped = self.dropped.saturating_add(1);
        }
        self.queue.push_back(ButtonMessage {
            button,
            pressed,
            point,
            time_ms,
        });
    }

    fn take(&mut self, pressed: bool, button: Button) -> ButtonSample {
        let held_release = !pressed && self.held.remove(&button);
        if self.dropped > 0 {
            self.dropped -= 1;
            return ButtonSample::Lost;
        }
        let Some(event) = self.queue.front() else {
            return if held_release {
                ButtonSample::Lost
            } else {
                ButtonSample::Absent
            };
        };
        if event.pressed == pressed && event.button == button {
            let sample = ButtonSample::Native(event.point, event.time_ms);
            self.queue.pop_front();
            if pressed {
                self.held.insert(button);
            }
            return sample;
        }
        // A second down for this button starts the next click. Its up
        // cannot belong to a gesture whose down was already delivered.
        let matching = if held_release {
            self.queue
                .iter()
                .position(|sample| sample.button == button)
                .filter(|&index| !self.queue[index].pressed)
        } else {
            self.queue
                .iter()
                .position(|sample| sample.pressed == pressed && sample.button == button)
        };
        if let Some(index) = matching {
            self.queue.drain(..=index);
        }
        ButtonSample::Lost
    }

    fn clear(&mut self) {
        self.dropped = 0;
        self.queue.clear();
        self.held.clear();
    }

    #[cfg(test)]
    fn is_empty(&self) -> bool {
        self.dropped == 0 && self.queue.is_empty()
    }
}

#[derive(Default)]
pub(super) struct Clicks {
    previous: Option<(u32, (f64, f64), u32)>,
    size: (i32, i32),
    pending: Rc<RefCell<Pending>>,
}

impl Clicks {
    #[cfg(windows)]
    #[allow(unsafe_code)]
    pub(super) fn install(&self, window: isize) -> Result<(), String> {
        use windows_sys::Win32::UI::Shell::SetWindowSubclass;
        let data = Rc::into_raw(self.pending.clone());
        // Winit omits each button message's coordinates and timestamp and may buffer
        // its callback. Keep the native values in the same order as those events.
        if unsafe { SetWindowSubclass(window as _, Some(observe), 0, data as usize) } == 0 {
            unsafe { drop(Rc::from_raw(data)) };
            return Err("could not observe native mouse button positions".into());
        }
        Ok(())
    }

    #[cfg(windows)]
    pub(super) fn message(&self, state: ElementState, button: MouseButton) -> ButtonSample {
        let button = match button {
            MouseButton::Left => Button::Left,
            MouseButton::Right => Button::Right,
            MouseButton::Middle => Button::Middle,
            MouseButton::Back => Button::Back,
            MouseButton::Forward => Button::Forward,
            MouseButton::Other(other) => Button::Other(other),
        };
        self.pending
            .borrow_mut()
            .take(state == ElementState::Pressed, button)
    }

    pub(super) fn clear(&mut self) {
        self.previous = None;
    }

    pub(super) fn cancel_lost<D: exact_runner::DataSource>(
        &mut self,
        p: &mut exact_painted::Presenter<D>,
        buttons: &mut u32,
        now: f64,
    ) {
        self.clear();
        if std::mem::take(buttons) != 0 {
            if let Err(error) = p.mouse_buttons_lost(now) {
                p.host_mut().log(error);
            }
        }
    }

    pub(super) fn moved(&mut self, point: (f64, f64)) {
        if self
            .previous
            .is_some_and(|(_, origin, _)| !inside(point, origin, self.size))
        {
            self.clear();
        }
    }

    #[cfg(windows)]
    pub(super) fn down(&mut self, point: (f64, f64), time_ms: Option<u32>) -> u32 {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let Some(time_ms) = time_ms else {
            self.clear();
            return 1;
        };
        // These settings are live user preferences; reading them changes no state.
        #[allow(unsafe_code)]
        let (timeout, size) = unsafe {
            (
                GetDoubleClickTime(),
                (
                    GetSystemMetrics(SM_CXDOUBLECLK),
                    GetSystemMetrics(SM_CYDOUBLECLK),
                ),
            )
        };
        self.at(point, time_ms, timeout, size)
    }

    pub(super) fn at(
        &mut self,
        point: (f64, f64),
        time_ms: u32,
        timeout_ms: u32,
        size: (i32, i32),
    ) -> u32 {
        self.size = size;
        let count = self
            .previous
            .filter(|&(then, origin, _)| {
                let elapsed = time_ms.wrapping_sub(then) as i32;
                elapsed >= 0 && (elapsed as u32) <= timeout_ms && inside(point, origin, size)
            })
            .map_or(1, |(_, _, count)| count.saturating_add(1));
        self.previous = Some((time_ms, point, count));
        count
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
unsafe extern "system" fn observe(
    window: windows_sys::Win32::Foundation::HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    subclass: usize,
    data: usize,
) -> isize {
    use windows_sys::Win32::UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass},
        WindowsAndMessaging::*,
    };
    use Button::{Back, Forward, Left, Middle, Other, Right};
    unsafe {
        let pending = &*(data as *const RefCell<Pending>);
        let event = match message {
            WM_LBUTTONDOWN => Some((Left, true)),
            WM_LBUTTONUP => Some((Left, false)),
            WM_RBUTTONDOWN => Some((Right, true)),
            WM_RBUTTONUP => Some((Right, false)),
            WM_MBUTTONDOWN => Some((Middle, true)),
            WM_MBUTTONUP => Some((Middle, false)),
            WM_XBUTTONDOWN | WM_XBUTTONUP => {
                let button = match (wparam >> 16) as u16 {
                    1 => Back,
                    2 => Forward,
                    other => Other(other),
                };
                Some((button, message == WM_XBUTTONDOWN))
            }
            _ => None,
        };
        if let Some((button, pressed)) = event {
            // Client coordinates are signed, including captured releases outside
            // the window: https://learn.microsoft.com/windows/win32/inputdev/wm-lbuttonup
            let point = (i32::from(lparam as i16), i32::from((lparam >> 16) as i16));
            let time_ms = GetMessageTime() as u32;
            pending.borrow_mut().push(button, pressed, point, time_ms);
        }
        if message == WM_NCDESTROY {
            RemoveWindowSubclass(window, Some(observe), subclass);
            pending.borrow_mut().clear();
            drop(Rc::from_raw(data as *const RefCell<Pending>));
        }
        DefSubclassProc(window, message, wparam, lparam)
    }
}

fn inside(point: (f64, f64), origin: (f64, f64), size: (i32, i32)) -> bool {
    point.0 >= origin.0 - f64::from(size.0 / 2)
        && point.0 < origin.0 + f64::from(size.0 / 2)
        && point.1 >= origin.1 - f64::from(size.1 / 2)
        && point.1 < origin.1 + f64::from(size.1 / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    #[allow(unsafe_code)]
    fn native_button_positions_survive_buffering_and_preserve_captured_coordinates() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        use ElementState::{Pressed, Released};
        use MouseButton::{Back, Forward, Left, Middle, Right};
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        unsafe {
            let window = CreateWindowExW(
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
            );
            assert!(!window.is_null());
            let clicks = Clicks::default();
            clicks.install(window as isize).unwrap();
            assert_eq!(Rc::strong_count(&clicks.pending), 2);
            let cases = [
                (WM_LBUTTONDOWN, 0, Left, Pressed, (1066i16, 26i16)),
                (WM_LBUTTONUP, 0, Left, Released, (-40, 900)),
                (WM_RBUTTONDOWN, 0, Right, Pressed, (12, -9)),
                (WM_RBUTTONUP, 0, Right, Released, (17, 20)),
                (WM_MBUTTONDOWN, 0, Middle, Pressed, (100, 40)),
                (WM_MBUTTONUP, 0, Middle, Released, (101, 45)),
                (WM_XBUTTONDOWN, 1usize << 16, Back, Pressed, (19, 23)),
                (WM_XBUTTONUP, 1usize << 16, Back, Released, (20, 24)),
                (WM_XBUTTONDOWN, 2usize << 16, Forward, Pressed, (30, 34)),
                (WM_XBUTTONUP, 2usize << 16, Forward, Released, (31, 35)),
            ];
            for (message, wparam, _, _, (x, y)) in cases {
                let packed = (u32::from(x as u16) | (u32::from(y as u16) << 16)) as isize;
                SendMessageW(window, message, wparam, packed);
            }
            for (_, _, button, state, (x, y)) in cases {
                let ButtonSample::Native(point, _) = clicks.message(state, button) else {
                    panic!("no native position for {button:?} {state:?}");
                };
                assert_eq!(point, (i32::from(x), i32::from(y)));
            }
            assert!(clicks.pending.borrow().is_empty());
            SendMessageW(window, WM_LBUTTONDOWN, 0, 17);
            assert_eq!(clicks.message(Released, Left), ButtonSample::Lost);
            assert!(matches!(
                clicks.message(Pressed, Left),
                ButtonSample::Native((17, 0), _)
            ));
            SendMessageW(window, WM_LBUTTONDOWN, 0, 26);
            assert_ne!(DestroyWindow(window), 0);
            assert!(clicks.pending.borrow().is_empty());
            assert_eq!(Rc::strong_count(&clicks.pending), 1);
        }
    }

    #[test]
    fn clicks_follow_system_time_and_rectangle_and_reset_after_interruption() {
        let mut clicks = Clicks::default();
        let start = 1_000u32;
        let limit = 400u32;
        assert_eq!(clicks.at((10., 10.), start, limit, (4, 6)), 1);
        assert_eq!(clicks.at((11., 12.), start + limit, limit, (4, 6)), 2);
        assert_eq!(clicks.at((11., 12.), start + limit * 2, limit, (4, 6)), 3);
        assert_eq!(clicks.at((11., 12.), start + limit * 2, limit, (4, 6)), 4);
        assert_eq!(clicks.at((13., 12.), start + limit * 2, limit, (4, 6)), 1);
        assert_eq!(clicks.at((13., 12.), start + limit * 4, limit, (4, 6)), 1);
        clicks.clear();
        assert_eq!(clicks.at((13., 12.), start + limit * 4, limit, (4, 6)), 1);
        clicks.moved((20., 12.));
        assert_eq!(clicks.at((13., 12.), start + limit * 4, limit, (4, 6)), 1);
    }

    #[test]
    fn buffered_native_timestamps_prevent_false_double_click_and_handle_wraparound() {
        use exact_painted::{
            presenter::{PainterChoice, PointerKind},
            Presenter,
        };
        let plan = contract::compile(
            r#"component App
  state log = ""
  action press(e: MouseEvent)
    log = `${log}${e.detail}:${e.pointerType};`
  view
    column width=200 height=120
      button "Hit" press=press width=200 height=80
"#,
        )
        .unwrap()
        .encode();
        let (mut p, err) = Presenter::boot_with(
            &plan,
            (),
            (200., 120.),
            1.,
            Default::default(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(err.is_none());
        p.frame();
        let mut clicks = Clicks::default();
        let limit = 400u32;
        // Two clicks whose native Win32 timestamps are 600 ms apart (> 400 ms) delivered back-to-back
        // at the same presenter clock must both report detail == 1 (no false double-click).
        for msg_time in [1_000u32, 1_600u32] {
            let count = clicks.at((50., 40.), msg_time, limit, (4, 4));
            p.set_pointer_kind(PointerKind::Mouse);
            p.pointer_down_with_clicks(50., 40., 2_000., count).unwrap();
            p.pointer_up(50., 40., 2_000.).unwrap();
        }
        // Two clicks 250 ms apart across u32::MAX tick wraparound report detail == 1 then 2,
        // and a backward timestamp resets to 1.
        for msg_time in [u32::MAX - 100, 149, 100] {
            let count = clicks.at((50., 40.), msg_time, limit, (4, 4));
            p.set_pointer_kind(PointerKind::Mouse);
            p.pointer_down_with_clicks(50., 40., 3_000., count).unwrap();
            p.pointer_up(50., 40., 3_000.).unwrap();
        }
        assert_eq!(
            p.host().runner().slot("log").and_then(|v| v.as_str()),
            Some("1:mouse;1:mouse;1:mouse;2:mouse;1:mouse;")
        );
    }

    #[test]
    fn pending_overflow_cancels_the_held_click_and_preserves_surviving_samples() {
        use exact_painted::{
            presenter::{PainterChoice, PointerKind},
            Presenter,
        };
        let plan = contract::compile(
            r#"component App
  state a = 0
  state b = ""
  state cancelled = 0
  action hitA
    a = a + 1
  action hitB(e: MouseEvent)
    b = `${b}${e.detail},`
  action cancel(e: PointerEvent)
    cancelled = cancelled + 1
  view
    row width=200 height=80
      button "A" press=hitA pointercancel=cancel width=100 height=80
      button "B" press=hitB width=100 height=80
"#,
        )
        .unwrap()
        .encode();
        let (mut p, err) = Presenter::boot_with(
            &plan,
            (),
            (200., 80.),
            1.,
            Default::default(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(err.is_none());
        p.frame();

        let mut clicks = Clicks::default();
        let mut buttons = 1;
        p.set_pointer_kind(PointerKind::Mouse);
        p.pointer_down_with_clicks(50., 40., 0., 1).unwrap();
        // Overflow drops A's held release and a complete click on B, while the
        // cursor is still on A. The remaining double-click on B keeps its positions.
        {
            let mut q = clicks.pending.borrow_mut();
            q.push(Button::Left, false, (50, 40), 900);
            let mut push_pair = |point: (i32, i32), t: u32| {
                q.push(Button::Left, true, point, t);
                q.push(Button::Left, false, point, t + 10);
            };
            push_pair((150, 40), 1_000);
            push_pair((150, 40), 1_600);
            push_pair((150, 40), 1_700);
            for i in 3..128u32 {
                push_pair((50, 40), 2_000 + i * 500);
            }
            push_pair((150, 40), 70_000);
        }

        for pressed in [false, true, false] {
            let sample = clicks.pending.borrow_mut().take(pressed, Button::Left);
            assert_eq!(sample, ButtonSample::Lost);
            clicks.cancel_lost(&mut p, &mut buttons, 1.);
        }
        assert_eq!(buttons, 0);
        assert_eq!(
            p.host().runner().slot("cancelled"),
            Some(&exact_runner::Value::Number(1.))
        );
        for i in 1..129 {
            let ButtonSample::Native((x, y), time_ms) =
                clicks.pending.borrow_mut().take(true, Button::Left)
            else {
                panic!("surviving down lost its sample");
            };
            let count = clicks.at((f64::from(x), f64::from(y)), time_ms, 400, (4, 4));
            p.pointer_down_with_clicks(x as f32, y as f32, f64::from(i * 10), count)
                .unwrap();

            let ButtonSample::Native((x, y), _) =
                clicks.pending.borrow_mut().take(false, Button::Left)
            else {
                panic!("surviving release lost its sample");
            };
            p.pointer_up(x as f32, y as f32, f64::from(i * 10 + 5))
                .unwrap();
        }
        assert!(clicks.pending.borrow().is_empty());
        assert_eq!(
            p.host().runner().slot("a"),
            Some(&exact_runner::Value::Number(125.))
        );
        assert_eq!(
            p.host().runner().slot("b").and_then(|v| v.as_str()),
            Some("1,2,1,")
        );

        // Non-left buttons round-trip in order and clear resets dropped.
        let mut q = clicks.pending.borrow_mut();
        for button in [
            Button::Right,
            Button::Middle,
            Button::Back,
            Button::Forward,
            Button::Other(3),
        ] {
            q.push(button, true, (1, 2), 99);
            assert_eq!(q.take(true, button), ButtonSample::Native((1, 2), 99));
        }
        for i in 0..(MAX_PENDING + 3) {
            q.push(Button::Left, true, (i as i32, 0), i as u32);
        }
        q.clear();
        assert!(q.is_empty());
    }

    #[test]
    fn a_stale_sample_does_not_consume_the_next_clicks_callbacks() {
        let mut pending = Pending::default();
        pending.push(Button::Left, true, (3, 4), 100);
        pending.push(Button::Left, false, (3, 4), 120);
        pending.push(Button::Left, true, (8, 9), 200);
        pending.push(Button::Left, false, (8, 9), 220);
        assert_eq!(pending.take(false, Button::Left), ButtonSample::Lost);
        assert_eq!(
            pending.take(true, Button::Left),
            ButtonSample::Native((8, 9), 200)
        );
        assert_eq!(
            pending.take(false, Button::Left),
            ButtonSample::Native((8, 9), 220)
        );
        assert!(pending.is_empty());
    }

    #[test]
    fn a_missing_release_does_not_consume_the_next_clicks_samples() {
        for missing in [Button::Left, Button::Right] {
            let mut pending = Pending::default();
            pending.push(missing, true, (1, 2), 80);
            assert_eq!(
                pending.take(true, missing),
                ButtonSample::Native((1, 2), 80)
            );
            pending.push(Button::Left, true, (3, 4), 100);
            pending.push(Button::Left, false, (8, 9), 120);
            assert_eq!(pending.take(false, missing), ButtonSample::Lost);
            assert_eq!(
                pending.take(true, Button::Left),
                ButtonSample::Native((3, 4), 100)
            );
            assert_eq!(
                pending.take(false, Button::Left),
                ButtonSample::Native((8, 9), 120)
            );
            assert!(pending.is_empty());
        }
    }
}
