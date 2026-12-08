//! The display loop's input dispatch, testable without a DRM master.
use crate::input::InputEvent;
use exact_painted::{
    presenter::{secondary_pointer, PointerKind},
    web_engine::pointer::MOVE,
    Presenter,
};
use exact_runner::DataSource;
use std::time::{Duration, SystemTime};

const MAX_DEVICES: usize = 64;
const MAX_POSITIONS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    /// Primary mouse button (`BTN_LEFT`): `None` for relative mice, touchpads,
    /// KVM absolute mice and VNC; `Some(id)` for a hybrid `Absolute::Screen` device.
    Mouse(Option<u32>),
    /// `BTN_TOUCH` on evdev device `id` with its active `PointerKind`.
    Touch(u32, PointerKind),
}

#[derive(Clone, Copy)]
struct Click {
    device: Option<u32>,
    time: SystemTime,
    position: (f32, f32),
    count: u32,
}

#[derive(Clone, Copy)]
struct AuxPress {
    device: Option<u32>,
    buttons: u32,
}

impl Click {
    fn near(&self, (x, y): (f32, f32)) -> bool {
        (self.position.0 - x).abs() <= 5. && (self.position.1 - y).abs() <= 5.
    }
}

pub(super) struct Pointer {
    /// Current logical position for mouse input (`dev == None`: relative mice,
    /// touchpads, KVM absolute mice and VNC).
    position: (f32, f32),
    previous: Option<Click>,
    /// Held primary button for the shared mouse.
    mouse_down: bool,
    /// Auxiliary buttons share one presenter contact. One device owns its chord.
    aux: Option<AuxPress>,
    /// Held `BTN_LEFT` hybrid screen devices (`dev == Some(id)`).
    mouse_devices: Vec<u32>,
    /// Held evdev `BTN_TOUCH` devices: `(device_id, pointer_kind)`.
    touches: Vec<(u32, PointerKind)>,
    /// Active primary owner in the presenter.
    owner: Option<Owner>,
    /// Latest logical position for each `Some(device_id)` screen device.
    device_at: Vec<(u32, (f32, f32))>,
    /// The device and tool that last moved or placed the visible pointer.
    cursor: (Option<u32>, PointerKind),
}

impl Pointer {
    pub(super) fn new(position: (f32, f32)) -> Self {
        Self {
            position,
            previous: None,
            mouse_down: false,
            aux: None,
            mouse_devices: Vec::new(),
            touches: Vec::new(),
            owner: None,
            device_at: Vec::new(),
            cursor: (None, PointerKind::Mouse),
        }
    }

    /// True when the mouse (`dev == None`) owns the active drag or is free to hover/drag aux buttons.
    fn mouse_active(&self) -> bool {
        self.owner == Some(Owner::Mouse(None))
            || (self.owner.is_none()
                && !self.mouse_down
                && self.aux.is_none_or(|press| press.device.is_none()))
    }

    fn aux_active(&self, device: Option<u32>) -> bool {
        self.aux.is_some_and(|press| press.device == device)
    }

    fn place<D: DataSource>(
        &mut self,
        p: &mut Presenter<D>,
        device: Option<u32>,
        kind: PointerKind,
        pos: (f32, f32),
    ) -> bool {
        p.set_pointer_kind(kind);
        p.set_pointer(Some(pos));
        let cursor = (device, kind);
        std::mem::replace(&mut self.cursor, cursor) != cursor
    }

    fn device_pos(&self, id: u32) -> Option<(f32, f32)> {
        self.device_at
            .iter()
            .find(|(d, _)| *d == id)
            .map(|(_, p)| *p)
    }

    fn position_for(&self, device: Option<u32>) -> (f32, f32) {
        device
            .and_then(|id| self.device_pos(id))
            .unwrap_or(self.position)
    }

    fn note_device(&mut self, id: u32, pos: (f32, f32)) -> Option<(f32, f32)> {
        if let Some((_, at)) = self.device_at.iter_mut().find(|(d, _)| *d == id) {
            return Some(std::mem::replace(at, pos));
        }
        if self.device_at.len() >= MAX_POSITIONS {
            self.device_at.remove(0);
        }
        self.device_at.push((id, pos));
        None
    }

    // The standalone evdev and VNC display has no window toolkit. Use GtkSettings'
    // default multi-click distance (logical pixels) and interval (milliseconds).
    fn moved_at(&mut self, dev: Option<u32>, pos: (f32, f32)) {
        self.previous = self
            .previous
            .filter(|click| click.device != dev || click.near(pos));
    }

    fn clicks(&mut self, dev: Option<u32>, pos: (f32, f32), at: SystemTime) -> u32 {
        let count = self
            .previous
            .filter(|click| {
                click.device == dev
                    && click.near(pos)
                    && at
                        .duration_since(click.time)
                        .is_ok_and(|dt| dt <= Duration::from_millis(400))
            })
            .map_or(1, |click| click.count.saturating_add(1));
        self.previous = Some(Click {
            device: dev,
            time: at,
            position: pos,
            count,
        });
        count
    }

    fn any_primary_down(&self) -> bool {
        self.mouse_down || !self.mouse_devices.is_empty() || !self.touches.is_empty()
    }

    fn has_kind_down(&self, kind: PointerKind) -> bool {
        self.touches.iter().any(|&(_, k)| k == kind)
            || (kind == PointerKind::Mouse && (self.mouse_down || !self.mouse_devices.is_empty()))
    }

    fn held_touch(&self, id: u32) -> Option<PointerKind> {
        self.touches
            .iter()
            .find(|&&(device, _)| device == id)
            .map(|&(_, kind)| kind)
    }

    fn sync_holds<D: DataSource>(&self, p: &mut Presenter<D>) {
        let held = match self.owner {
            Some(Owner::Touch(id, _)) => Some(u64::from(id)),
            _ => None,
        };
        let down: Vec<_> = self
            .touches
            .iter()
            .map(|&(id, kind)| (u64::from(id), kind))
            .collect();
        p.set_window_contacts(&down, held);
        p.set_touching(self.any_primary_down());
    }

    fn reset<D: DataSource>(&mut self, p: &mut Presenter<D>) {
        self.owner = None;
        self.mouse_down = false;
        self.aux = None;
        self.mouse_devices.clear();
        self.touches.clear();
        self.device_at.clear();
        self.cursor = (None, PointerKind::Mouse);
        p.set_window_contacts(&[], None);
        p.set_touching(false);
    }
}

/// Deliver `event`, as the person's act where it is one (LLP 1123 D6): a button, a touch, a
/// drag's move, the wheel or a key; a hover and a pad are no act.
pub(super) fn dispatch<D: DataSource>(
    p: &mut Presenter<D>,
    mouse: &mut Pointer,
    (viewport, scale): ((f32, f32), f32),
    event: InputEvent,
    now_ms: f64,
) -> Result<(), String> {
    let act = match event {
        InputEvent::Motion(..) | InputEvent::Absolute(_, _, None) => {
            (mouse.mouse_down || mouse.aux_active(None)) && mouse.mouse_active()
        }
        InputEvent::Absolute(_, _, Some((id, _))) => {
            mouse.held_touch(id).is_some()
                || mouse.owner == Some(Owner::Mouse(Some(id)))
                || mouse.aux_active(Some(id))
        }
        InputEvent::Pad { .. } | InputEvent::Cancel => false,
        _ => true,
    };
    p.person_if(now_ms, act, |p| {
        deliver(p, mouse, viewport, scale, event, now_ms)
    })
}

fn deliver<D: DataSource>(
    p: &mut Presenter<D>,
    mouse: &mut Pointer,
    viewport: (f32, f32),
    scale: f32,
    event: InputEvent,
    now_ms: f64,
) -> Result<(), String> {
    if !matches!(
        event,
        InputEvent::Key { .. } | InputEvent::Pad { .. } | InputEvent::Cancel
    ) && !p.display_input_mapping(viewport, scale)
    {
        // An uncertified physical release must end capture without executing
        // a drop. Refusing its coordinates must not strand a hold or item pin.
        mouse.previous = None;
        if matches!(
            event,
            InputEvent::ButtonUp(_) | InputEvent::TouchUp(_) | InputEvent::Aux(_, false, _)
        ) {
            mouse.reset(p);
            p.pointer_lost(now_ms)?;
        }
        return Err("pointer mapping does not match the acknowledged surface".into());
    }
    if to_frame(p, mouse, &event) {
        return Ok(());
    }
    match event {
        InputEvent::Motion(dx, dy) => {
            mouse.position.0 = (mouse.position.0 + dx / scale).clamp(0., viewport.0 - 1.);
            mouse.position.1 = (mouse.position.1 + dy / scale).clamp(0., viewport.1 - 1.);
            mouse.moved_at(None, mouse.position);
            if mouse.mouse_active() {
                mouse.place(p, None, PointerKind::Mouse, mouse.position);
                // A canvas sees the device's motion, unbounded by the screen edge.
                p.raw_motion(dx / scale, dy / scale);
                p.web_pointer(MOVE, mouse.position.0, mouse.position.1, 0, 0);
                p.pointer_move(mouse.position.0, mouse.position.1, now_ms)?;
            }
        }
        InputEvent::Absolute(fx, fy, None) => {
            let previous = mouse.position;
            let next = (
                fx.map_or(previous.0, |v| (v * viewport.0).clamp(0., viewport.0 - 1.)),
                fy.map_or(previous.1, |v| (v * viewport.1).clamp(0., viewport.1 - 1.)),
            );
            mouse.position = next;
            if next != previous {
                mouse.moved_at(None, next);
            }
            if mouse.mouse_active()
                && (mouse.place(p, None, PointerKind::Mouse, next) || next != previous)
            {
                p.web_pointer(MOVE, next.0, next.1, 0, 0);
                p.pointer_move(next.0, next.1, now_ms)?;
            }
        }
        InputEvent::Absolute(fx, fy, Some((id, tool))) => {
            let base = mouse.device_pos(id).unwrap_or(mouse.position);
            let next = (
                fx.map_or(base.0, |v| (v * viewport.0).clamp(0., viewport.0 - 1.)),
                fy.map_or(base.1, |v| (v * viewport.1).clamp(0., viewport.1 - 1.)),
            );
            let previous = mouse.note_device(id, next);
            mouse.moved_at(Some(id), next);
            let kind = match mouse.owner {
                Some(Owner::Touch(own, kind)) if own == id => Some(kind),
                Some(Owner::Mouse(Some(own))) if own == id => Some(PointerKind::Mouse),
                None if mouse.aux_active(Some(id)) => Some(PointerKind::Mouse),
                None if mouse.aux.is_none()
                    && mouse.held_touch(id).is_none()
                    && !mouse.mouse_devices.contains(&id) =>
                {
                    tool.filter(|kind| *kind != PointerKind::Touch)
                }
                _ => None,
            };
            if let Some(kind) = kind {
                if mouse.place(p, Some(id), kind, next) || previous != Some(next) {
                    p.web_pointer(MOVE, next.0, next.1, 0, 0);
                    p.pointer_move(next.0, next.1, now_ms)?;
                }
            } else if let Some(kind) = mouse.held_touch(id).filter(|_| previous != Some(next)) {
                secondary_pointer(p, id as i32, 2, next.0, next.1, kind, now_ms);
            }
        }
        InputEvent::MouseDown(at, dev) => {
            let pos = mouse.position_for(dev);
            if let Some(id) = dev {
                if !mouse.mouse_devices.contains(&id) {
                    if mouse.mouse_devices.len() == MAX_DEVICES {
                        return Err("too many held mouse devices".into());
                    }
                    mouse.mouse_devices.push(id);
                }
                mouse.note_device(id, pos);
            } else {
                mouse.mouse_down = true;
            }
            mouse.owner = Some(Owner::Mouse(dev));
            mouse.sync_holds(p);
            mouse.place(p, dev, PointerKind::Mouse, pos);
            let clicks = mouse.clicks(dev, pos, at);
            p.pointer_down_with_clicks(pos.0, pos.1, now_ms, clicks)?;
        }
        InputEvent::TouchDown(id, tool) => {
            if mouse.touches.len() == MAX_DEVICES && mouse.held_touch(id).is_none() {
                return Err("too many held touch devices".into());
            }
            let kind = tool.unwrap_or(PointerKind::Touch);
            let pos = mouse.device_pos(id).unwrap_or(mouse.position);
            mouse.note_device(id, pos);
            mouse.previous = None;
            let secondary = kind != PointerKind::Mouse
                && mouse
                    .touches
                    .iter()
                    .any(|&(held, k)| held != id && k == kind);
            if !secondary {
                mouse.owner = Some(Owner::Touch(id, kind));
            }
            if let Some(entry) = mouse.touches.iter_mut().find(|(device, _)| *device == id) {
                entry.1 = kind;
            } else {
                mouse.touches.push((id, kind));
            }
            mouse.sync_holds(p);
            if secondary {
                secondary_pointer(p, id as i32, 0, pos.0, pos.1, kind, now_ms);
            } else {
                mouse.place(p, Some(id), kind, pos);
                p.pointer_down_device(pos, now_ms, tool)?;
            }
        }
        InputEvent::ButtonUp(dev) => {
            if let Some(id) = dev {
                mouse.mouse_devices.retain(|&d| d != id);
            } else {
                mouse.mouse_down = false;
            }
            let pos = mouse.position_for(dev);
            if mouse.owner == Some(Owner::Mouse(dev)) {
                mouse.owner = None;
                p.set_pointer_kind(PointerKind::Mouse);
                let result = p.pointer_up(pos.0, pos.1, now_ms);
                mouse.sync_holds(p);
                return result.map(drop);
            }
            if !mouse.has_kind_down(PointerKind::Mouse) {
                p.device_released(PointerKind::Mouse);
            }
            mouse.sync_holds(p);
        }
        InputEvent::TouchUp(id) => {
            let pos = mouse.device_pos(id).unwrap_or(mouse.position);
            let lifted = mouse
                .touches
                .iter()
                .position(|&(d, _)| d == id)
                .map(|i| mouse.touches.remove(i).1);
            if matches!(mouse.owner, Some(Owner::Touch(own, _)) if own == id) {
                let Some(Owner::Touch(_, kind)) = mouse.owner.take() else {
                    unreachable!();
                };
                p.set_pointer_kind(kind);
                let result = p.pointer_up(pos.0, pos.1, now_ms);
                mouse.sync_holds(p);
                return result.map(drop);
            }
            if let Some(kind) = lifted {
                secondary_pointer(p, id as i32, 1, pos.0, pos.1, kind, now_ms);
                if !mouse.has_kind_down(kind) {
                    p.device_released(kind);
                }
            }
            mouse.sync_holds(p);
        }
        InputEvent::Aux(bit, down, device) => {
            let mut press = match mouse.aux {
                Some(press) if press.device == device => press,
                None if down => AuxPress { device, buttons: 0 },
                _ => return Ok(()),
            };
            if (press.buttons & bit != 0) == down {
                return Ok(());
            }
            mouse.previous = None;
            let pos = mouse.position_for(device);
            p.set_pointer_kind(PointerKind::Mouse);
            let released = p.pointer_aux(bit, down, pos.0, pos.1, now_ms);
            press.buttons = if down {
                press.buttons | bit
            } else {
                press.buttons & !bit
            };
            mouse.aux = (press.buttons != 0).then_some(press);
            if bit == 2
                && released
                && mouse.aux.is_none()
                && !mouse.mouse_down
                && mouse.mouse_devices.is_empty()
            {
                p.context_menu_at_point(pos);
            }
        }
        InputEvent::Cancel => {
            mouse.previous = None;
            mouse.reset(p);
            p.pointer_lost(now_ms)?;
        }
        InputEvent::Wheel(dx, dy, device) => {
            mouse.previous = None;
            let pos = mouse.position_for(device);
            p.wheel_at(pos.0, pos.1, dx, dy);
        }
        // The report's own time, as the read converted it.
        InputEvent::Pad {
            index,
            connected,
            reading,
            at,
        } => p.hardware_pad(index, connected, reading.buttons, reading.axes, at),
        // The same targeted path as VNC and agent keys: text, Escape blur and a
        // canvas's held keys (`hardware_key`). Escape also abandons the pointer's
        // contact; the button stays down, and a replacement waits for its release.
        InputEvent::Key {
            code,
            shift,
            down,
            repeat,
        } => {
            let Some((code, key)) = crate::input::key(code, shift) else {
                return Ok(());
            };
            if code == "Escape" && down {
                p.pointer_abandoned(now_ms)?;
            }
            if !(down && p.context_menu_key(code, key, repeat)) {
                p.hardware_key(code, key, down, repeat);
            }
        }
    }
    Ok(())
}

/// The person's press, release, move, wheel or key, to the frame it is
/// over or the frame that holds the keyboard: true when the frame took it,
/// and the presenter is not to hear it. A move goes to both.
fn to_frame<D: DataSource>(p: &mut Presenter<D>, mouse: &mut Pointer, event: &InputEvent) -> bool {
    use exact_painted::web_engine::pointer;
    match *event {
        InputEvent::MouseDown(at, dev) => {
            let (x, y) = mouse.position_for(dev);
            // The press is counted where it lands: a page's press counts it again.
            let previous = mouse.previous;
            let took = p.web_pointer(pointer::DOWN, x, y, 1, mouse.clicks(dev, (x, y), at));
            if !took {
                mouse.previous = previous;
            }
            took
        }
        InputEvent::TouchDown(id, _) => {
            let (x, y) = mouse.position_for(Some(id));
            p.web_pointer(pointer::DOWN, x, y, 1, 1)
        }
        InputEvent::ButtonUp(dev)
            if dev.map_or(!mouse.mouse_down, |id| !mouse.mouse_devices.contains(&id)) =>
        {
            let (x, y) = mouse.position_for(dev);
            p.web_pointer(pointer::UP, x, y, 1, 0)
        }
        InputEvent::TouchUp(id) if mouse.held_touch(id).is_none() => {
            let (x, y) = mouse.position_for(Some(id));
            p.web_pointer(pointer::UP, x, y, 1, 0)
        }
        InputEvent::Aux(bit @ (2 | 4), down, dev) if down || !mouse.aux_active(dev) => {
            let (x, y) = mouse.position_for(dev);
            let kind = if down { pointer::DOWN } else { pointer::UP };
            p.web_pointer(kind, x, y, if bit == 2 { 3 } else { 2 }, 1)
        }
        InputEvent::Wheel(dx, dy, dev) => {
            let (x, y) = mouse.position_for(dev);
            p.web_wheel(x, y, dx, dy)
        }
        InputEvent::Key {
            code, shift, down, ..
        } => crate::input::key(code, shift).is_some_and(|(code, key)| p.web_key(code, key, down)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_kernel::PropId;
    use exact_painted::presenter::PainterChoice;
    use std::path::PathBuf;
    /// An evdev key press (1 Escape, 45 x).
    fn press(code: u16) -> InputEvent {
        InputEvent::Key {
            code,
            shift: false,
            down: true,
            repeat: false,
        }
    }
    fn fixture() -> Presenter<()> {
        let plan = contract::compile(r#"component App
  state count = 0
  action reply
    count = count + 1
  view
    column
      box testId="row" width=400 height=100 swipe=reply swipe-follow="right" touch-action="pan-y" transition="translate -exact-spring(300, 30, 1)"
        text "swipe"
      text `${count}` testId="count"
"#).unwrap();
        Presenter::boot_with(
            &plan.encode(),
            (),
            (400., 500.),
            1.,
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
            PainterChoice::Cpu,
        )
        .unwrap()
        .0
    }
    fn count(p: &Presenter<()>) -> &str {
        let k = p.host().kernel();
        k.node_by_key(k.find_by_test_id("count")[0])
            .unwrap()
            .props
            .str(PropId::Text)
            .unwrap()
    }
    #[test]
    fn repeated_mouse_clicks_select_and_copy_the_rendered_word_and_paragraph() {
        use exact_painted::presenter::clipboard::Clipboard;
        use std::{cell::RefCell, rc::Rc};

        struct CopyBuffer(Rc<RefCell<String>>);
        impl Clipboard for CopyBuffer {
            fn read_text(&mut self) -> Result<Option<String>, String> {
                Ok(Some(self.0.borrow().clone()))
            }
            fn write_text(&mut self, text: &str) -> Result<(), String> {
                *self.0.borrow_mut() = text.into();
                Ok(())
            }
        }
        let plan = contract::compile(r#"component App
  state selected = ""
  action remember(s: Selection)
    selected = s.text
  view
    column
      text "One.\u2029Hello **world**. More words." testId="reader" markup="markdown" user-select="text" selectionchange=remember
        width=120 font-size=18
      text `Selection: ${selected}` testId="count"
"#).unwrap().encode();
        let viewport = (320., 200.);
        let (mut p, err) = Presenter::boot_with(
            &plan,
            (),
            viewport,
            1.,
            Default::default(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(err.is_none());
        let copied = Rc::new(RefCell::new(String::new()));
        p.set_clipboard(Box::new(CopyBuffer(copied.clone())));
        let clear = p.frame();
        let kernel = p.host().kernel();
        let id = kernel
            .node_by_key(kernel.find_by_test_id("reader")[0])
            .unwrap()
            .id;
        let paragraph = p.paragraph(id).unwrap();
        // Click inside the glyph in "world" even when the chosen font wraps the line.
        let glyph_point = |byte| {
            let row = paragraph
                .layout_runs()
                .find(|r| r.glyphs.iter().any(|g| g.start == byte))
                .unwrap();
            let g = row.glyphs.iter().find(|g| g.start == byte).unwrap();
            (g.x + g.w / 2., row.line_y - 2.)
        };
        let point = glyph_point(8);
        let next_word = glyph_point(14);
        let mut at = Pointer::new(point);
        for (ms, selected) in [
            (0, ""),
            (120, "world"),
            (240, "Hello world. More words."),
            (800, ""),
        ] {
            let down =
                InputEvent::MouseDown(std::time::UNIX_EPOCH + Duration::from_millis(ms), None);
            // Several old evdev reports can arrive in one display turn.
            dispatch(&mut p, &mut at, (viewport, 1.), down, 1000.).unwrap();
            dispatch(
                &mut p,
                &mut at,
                (viewport, 1.),
                InputEvent::ButtonUp(None),
                1000.,
            )
            .unwrap();
            assert_eq!(count(&p), format!("Selection: {selected}"));
            if !selected.is_empty() {
                for (code, key, down) in [
                    ("ControlLeft", "Control", true),
                    ("KeyC", "c", true),
                    ("KeyC", "c", false),
                    ("ControlLeft", "Control", false),
                ] {
                    p.hardware_key(code, key, down, false);
                }
                assert_eq!(copied.borrow().as_str(), selected);
                let marked = p.frame();
                assert!((point.0 as u32..point.0 as u32 + 5)
                    .any(|x| (0..point.1 as u32 + 3)
                        .any(|y| clear.pixel(x, y) != marked.pixel(x, y))));
            }
        }
        // Leaving the click rectangle breaks the sequence even after returning to the word.
        for event in [
            InputEvent::Motion(20., 0.),
            InputEvent::Motion(-20., 0.),
            InputEvent::MouseDown(std::time::UNIX_EPOCH + Duration::from_millis(850), None),
            InputEvent::ButtonUp(None),
        ] {
            dispatch(&mut p, &mut at, (viewport, 1.), event, 1000.).unwrap();
        }
        assert_eq!(count(&p), "Selection: ");
        // Extend the double-click by whole words as the held pointer crosses a soft wrap.
        for event in [
            InputEvent::MouseDown(std::time::UNIX_EPOCH + Duration::from_millis(900), None),
            InputEvent::Motion(next_word.0 - point.0, next_word.1 - point.1),
            InputEvent::ButtonUp(None),
        ] {
            dispatch(&mut p, &mut at, (viewport, 1.), event, 1000.).unwrap();
        }
        assert_eq!(count(&p), "Selection: world. More");
    }

    /// LLP 1115.000 D5.4: a desktop's ways Back as evdev reports them, a
    /// mouse's back button (at its release, D5.5), Alt (56) around Left
    /// (105), and KEY_BACK (158), each popping a pushed route that says
    /// nothing about Back. The forward button returns to it (D5.5).
    #[test]
    fn the_back_button_and_the_back_keys_pop_a_pushed_route() {
        let plan = contract::compile(
            r#"routes nav
  home "/"
    detail "/detail"
component App
  action open
    nav = push(nav, "/detail")
  view
    main navigationKey=`${top(nav).id}` width="100%" height="100%"
      for e in stack(nav) key=e.id
        column navigationKey=`${e.id}` position="absolute" inset=0
          if e.name == "home"
            button press=open testId="open"
              text "Open"
          if e.name == "detail"
            text "Detail" testId="detail"
"#,
        )
        .unwrap();
        let mut p = Presenter::boot_with(
            &plan.encode(),
            (),
            (400., 500.),
            1.,
            PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap()
        .0;
        let find = |p: &Presenter<()>, name: &str| {
            let k = p.host().kernel();
            (k.find_by_test_id(name).first()).and_then(|key| Some(k.node_by_key(*key)?.id))
        };
        let on_detail = |p: &Presenter<()>| {
            find(p, "detail").is_some_and(|id| !p.host().route_visibility(id).0)
        };
        let key = |code, down| InputEvent::Key {
            code,
            shift: false,
            down,
            repeat: false,
        };
        let mut at = Pointer::new((20., 40.));
        let ways = [
            vec![
                InputEvent::Aux(8, true, None),
                InputEvent::Aux(8, false, None),
            ],
            vec![
                key(56, true),
                key(105, true),
                key(105, false),
                key(56, false),
            ],
            vec![key(158, true), key(158, false)],
        ];
        for way in ways {
            let open = find(&p, "open").unwrap();
            p.dispatch_press(open, 0., false);
            assert!(on_detail(&p), "pushed");
            for event in &way {
                dispatch(&mut p, &mut at, ((400., 500.), 1.), *event, 10.).unwrap();
            }
            assert!(!on_detail(&p), "{way:?} went back");
            // From the first screen there is nowhere to go: nothing happens.
            for event in &way {
                dispatch(&mut p, &mut at, ((400., 500.), 1.), *event, 20.).unwrap();
            }
            assert!(find(&p, "open").is_some());
        }
        // The forward button goes where Back left, at its release.
        let mut forward = |p: &mut Presenter<()>, down| {
            dispatch(
                p,
                &mut at,
                ((400., 500.), 1.),
                InputEvent::Aux(16, down, None),
                30.,
            )
            .unwrap();
        };
        forward(&mut p, true);
        assert!(!on_detail(&p), "not at the press");
        forward(&mut p, false);
        assert!(on_detail(&p), "forward");
        forward(&mut p, true);
        forward(&mut p, false);
        assert!(on_detail(&p), "nothing further ahead");
    }
    /// Keys from evdev or a VNC client reach the frame that holds the
    /// keyboard with the modifiers held: Ctrl+A with Control, Shift+Tab with
    /// Shift; a modifier released there is not left held in the presenter.
    #[test]
    fn a_frames_keys_from_the_display_carry_their_modifiers() {
        let mut p = Presenter::boot_with(
            &contract::compile("component App\n  view\n    iframe src=\"https://example.com/\" width=300 height=100\n")
                .unwrap()
                .encode(),
            (),
            (400., 500.),
            1.,
            PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap()
        .0;
        let calls = crate::display::web_fake::serve(&mut p);
        for _ in 0..2 {
            p.frame();
            p.web_turn(true);
        }
        let mut at = Pointer::new((50., 50.));
        let view = ((400., 500.), 1.);
        dispatch(
            &mut p,
            &mut at,
            view,
            InputEvent::MouseDown(std::time::SystemTime::now(), None),
            0.,
        )
        .unwrap();
        dispatch(&mut p, &mut at, view, InputEvent::ButtonUp(None), 0.).unwrap();
        calls.take();
        // Control+A, then Shift+Tab (evdev's 29, 30, 42 and 15).
        for (code, shift, down) in [
            (29, false, true),
            (30, false, true),
            (30, false, false),
            (29, false, false),
            (42, false, true),
            (15, true, true),
            (15, true, false),
            (42, false, false),
        ] {
            let key = InputEvent::Key {
                code,
                shift,
                down,
                repeat: false,
            };
            dispatch(&mut p, &mut at, view, key, 0.).unwrap();
        }
        let modifiers = p.modifiers();
        assert!(!modifiers.ctrl && !modifiers.shift, "released in the frame");
        let pressed: Vec<_> = (calls.take().into_iter())
            .filter(|c| c.contains("down: true"))
            .map(|c| {
                let code = c
                    .split("code: \"")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
                    .to_owned();
                let held = c
                    .split("modifiers: ")
                    .nth(1)
                    .unwrap()
                    .trim_end_matches(" }")
                    .to_owned();
                (code, held)
            })
            .collect();
        let expected = [
            ("ControlLeft", "1"),
            ("KeyA", "1"),
            ("ShiftLeft", "2"),
            ("Tab", "2"),
        ];
        assert_eq!(pressed, expected.map(|(c, m)| (c.to_owned(), m.to_owned())));
    }

    /// A device or VNC client lost mid-press (`Cancel`) ends the press a
    /// frame's guest holds, with a release outside its view.
    #[test]
    fn a_cancelled_pointer_ends_a_frames_press() {
        let mut p = Presenter::boot_with(
            &contract::compile("component App\n  view\n    iframe src=\"https://example.com/\" width=300 height=100\n")
                .unwrap()
                .encode(),
            (),
            (400., 500.),
            1.,
            PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap()
        .0;
        let calls = crate::display::web_fake::serve(&mut p);
        for _ in 0..2 {
            p.frame();
            p.web_turn(true);
        }
        let mut at = Pointer::new((50., 50.));
        let view = ((400., 500.), 1.);
        dispatch(
            &mut p,
            &mut at,
            view,
            InputEvent::MouseDown(std::time::SystemTime::now(), None),
            0.,
        )
        .unwrap();
        calls.take();
        dispatch(&mut p, &mut at, view, InputEvent::Cancel, 0.).unwrap();
        let calls = calls.take();
        assert!(
            calls
                .iter()
                .any(|c| c.contains("kind: 2, x: -1.0, y: -1.0, button: 1")),
            "{calls:?}"
        );
    }

    #[test]
    fn keypad_digits_type_into_a_focused_field() {
        let mut p = Presenter::boot_with(
            &contract::compile("component App\n  state note = \"\"\n  action typed(value: string)\n    note = value\n  view\n    input testId=\"field\" value=note input=typed width=200 height=30\n")
                .unwrap()
                .encode(),
            (),
            (400., 500.),
            1.,
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
            PainterChoice::Cpu,
        )
        .unwrap()
        .0;
        let k = p.host().kernel();
        let field = k.node_by_key(k.find_by_test_id("field")[0]).unwrap().id;
        p.tap(field).unwrap();
        let mut at = Pointer::new((20., 40.));
        // KP1, KP2, KPDOT, KP5.
        for code in [79, 80, 83, 76] {
            for down in [true, false] {
                let key = InputEvent::Key {
                    code,
                    shift: false,
                    down,
                    repeat: false,
                };
                dispatch(&mut p, &mut at, ((400., 500.), 1.), key, 0.).unwrap();
            }
        }
        let k = p.host().kernel();
        assert_eq!(
            k.node(field).unwrap().props.str(PropId::Value),
            Some("12.5")
        );
    }
    #[test]
    fn relative_and_absolute_display_events_release_or_escape_once() {
        for cancel in [None, Some(press(1)), Some(InputEvent::Cancel)] {
            let mut p = fixture();
            let mut at = Pointer::new((20., 40.));
            for (time, event) in [
                (0., InputEvent::MouseDown(std::time::UNIX_EPOCH, None)),
                (10., InputEvent::Motion(20., 0.)), // scale2: recognition at30
                (30., InputEvent::Absolute(Some(0.275), None, None)), // logical110
            ] {
                dispatch(&mut p, &mut at, ((400., 500.), 2.), event, time).unwrap();
            }
            assert!(p.collection_interaction().is_some());
            if let Some(event) = cancel {
                dispatch(&mut p, &mut at, ((400., 500.), 2.), event, 40.).unwrap();
            }
            dispatch(
                &mut p,
                &mut at,
                ((400., 500.), 2.),
                InputEvent::ButtonUp(None),
                50.,
            )
            .unwrap();
            assert_eq!(count(&p), if cancel.is_some() { "0" } else { "1" });
            assert_eq!(p.collection_interaction(), None);
        }
    }

    /// Escape abandons a press with the button still down, and a lost
    /// device has none down: a replacement waits for the first's release
    /// (LLP 1029.000.002 D9).
    #[test]
    fn escape_leaves_the_button_down_and_a_lost_device_does_not() {
        use exact_painted::presenter::ReloadResult;
        let next = contract::compile("component App\n  view\n    text \"next\"\n").unwrap();
        for (abandon, held) in [(press(1), true), (InputEvent::Cancel, false)] {
            let mut p = fixture();
            let mut at = Pointer::new((20., 40.));
            let mut send = |p: &mut Presenter<()>, event, time| {
                dispatch(p, &mut at, ((400., 500.), 2.), event, time).unwrap()
            };
            send(
                &mut p,
                InputEvent::MouseDown(std::time::UNIX_EPOCH, None),
                0.,
            );
            send(&mut p, abandon, 10.);
            let result = p.reload(&next.encode(), ()).unwrap();
            assert_eq!(result == ReloadResult::Held("pointer"), held);
            send(&mut p, InputEvent::ButtonUp(None), 20.);
            p.run_commands(|| ());
            assert_eq!(p.replacement_pending(), None);
        }
    }

    #[test]
    fn viewport_pointer_mapping_requires_the_acknowledged_extent_not_live_c() {
        let mut p = fixture();
        let a = p.display_frame().unwrap();
        assert!(p.display_complete(&a));
        assert!(p.resize(300., 300.).is_none());
        let b = p.display_frame().unwrap();
        let b_pixels = b.pixels().data().to_vec();
        assert!(p.resize(800., 1000.).is_none());
        let mut at = Pointer::new((20., 40.));
        let absolute = InputEvent::Absolute(Some(0.25), Some(0.5), None);
        assert!(dispatch(&mut p, &mut at, ((800., 1000.), 1.), absolute, 1.).is_err());
        assert_eq!(
            at.position,
            (20., 40.),
            "refusal must not reinterpret a pointer"
        );
        dispatch(&mut p, &mut at, ((400., 500.), 1.), absolute, 1.).unwrap();
        assert_eq!(at.position, (100., 250.));
        assert_eq!(b.pixels().data(), b_pixels);
        assert!(p.display_complete(&b));
        // No C paint between ACK and input. B's mapping is now authoritative.
        assert!(dispatch(&mut p, &mut at, ((400., 500.), 1.), absolute, 2.).is_err());
        assert_eq!(at.position, (100., 250.));
        dispatch(&mut p, &mut at, ((300., 300.), 1.), absolute, 2.).unwrap();
        assert_eq!(at.position, (75., 150.));
        assert!(p.dirty());
        assert_eq!(b.pixels().data(), b_pixels);
    }

    #[test]
    fn viewport_pointer_scale_or_missing_origin_witness_refuses_but_keys_cancel_continue() {
        let mut p = fixture();
        let a = p.display_frame().unwrap();
        assert!(p.display_complete(&a));
        let mut at = Pointer::new((20., 40.));
        for (extent, scale) in [((400., 500.), 2.), ((800., 1000.), 1.)] {
            assert!(dispatch(
                &mut p,
                &mut at,
                (extent, scale),
                InputEvent::Motion(8., 4.),
                1.,
            )
            .is_err());
            assert_eq!(at.position, (20., 40.));
            dispatch(&mut p, &mut at, (extent, scale), press(45), 1.).unwrap();
            dispatch(&mut p, &mut at, (extent, scale), InputEvent::Cancel, 1.).unwrap();
        }
        let b = p.display_frame().unwrap();
        p.reload(
            &contract::compile("component App\n  view\n    text \"new\"\n")
                .unwrap()
                .encode(),
            (),
        )
        .unwrap();
        assert!(dispatch(
            &mut p,
            &mut at,
            ((400., 500.), 1.),
            InputEvent::MouseDown(std::time::UNIX_EPOCH, None),
            2.,
        )
        .is_err());
        assert!(p.display_complete(&b)); // Old runtime's buffer released only.
        assert!(dispatch(
            &mut p,
            &mut at,
            ((400., 500.), 1.),
            InputEvent::Motion(1., 1.),
            3.,
        )
        .is_err());
        assert_eq!(at.position, (20., 40.));
        mismatched_physical_release_cancels_existing_hold_without_drop();
    }

    fn mismatched_physical_release_cancels_existing_hold_without_drop() {
        for (extent, scale) in [((800., 1000.), 1.), ((400., 500.), 2.)] {
            let mut p = fixture();
            let a = p.display_frame().unwrap();
            assert!(p.display_complete(&a));
            assert!(p.resize(300., 300.).is_none());
            let b = p.display_frame().unwrap();
            let b_pixels = b.pixels().data().to_vec();
            assert!(p.resize(800., 1000.).is_none());
            let mut at = Pointer::new((20., 40.));
            for (time, event) in [
                (1., InputEvent::MouseDown(std::time::UNIX_EPOCH, None)),
                (10., InputEvent::Motion(20., 0.)),
                (20., InputEvent::Motion(70., 0.)),
            ] {
                dispatch(&mut p, &mut at, ((400., 500.), 1.), event, time).unwrap();
            }
            assert!(
                p.collection_interaction().is_some(),
                "recognized hold pins its item"
            );
            assert!(p.contact_position().is_some());
            let certified_position = at.position;
            assert!(dispatch(
                &mut p,
                &mut at,
                (extent, scale),
                InputEvent::ButtonUp(None),
                30.,
            )
            .is_err());
            assert_eq!(
                at.position, certified_position,
                "refusal never guesses new coordinates"
            );
            assert_eq!(
                count(&p),
                "0",
                "cancellation must not execute a successful swipe"
            );
            assert!(p.contact_position().is_none());
            assert!(
                p.collection_interaction().is_none(),
                "physical UP must release its pin"
            );
            assert_eq!(b.pixels().data(), b_pixels);
            assert!(p.display_frame().is_none());
            assert!(p.display_complete(&b));
        }
    }
    #[test]
    fn header_height_relative_absolute_release_cancel_and_escape() {
        let plan = contract::compile(r#"component App
  state target = 180
  state count = 0
  state seen = 0
  action release(h: number, v: number)
    count = count + 1
    seen = h
    target = 360
  view
    box width=400 height=500
      column id="panel" testId="panel" position="absolute" bottom=0 width=400 height=target max-height="100%" box-sizing="border-box" transition="height -exact-spring(300,30,1)"
        box heightDragFor="panel" heightrelease=release height=40
          text "drag header"
      text `${count}` testId="count"
      text `${seen}` testId="seen"
"#).unwrap();
        for cancel in [None, Some(InputEvent::Cancel), Some(press(1))] {
            let mut p = Presenter::boot_with(
                &plan.encode(),
                (),
                (400., 500.),
                1.,
                PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
                PainterChoice::Cpu,
            )
            .unwrap()
            .0;
            let mut at = Pointer::new((200., 340.));
            for (time, event) in [
                (0., InputEvent::MouseDown(std::time::UNIX_EPOCH, None)),
                (10., InputEvent::Motion(0., -20.)), // scale2 -> recognition y330
                (30., InputEvent::Absolute(None, Some(0.42), None)), // y210 -> height300
            ] {
                dispatch(&mut p, &mut at, ((400., 500.), 2.), event, time).unwrap();
            }
            let k = p.host().kernel();
            assert_eq!(
                k.node_by_key(k.find_by_test_id("panel")[0])
                    .unwrap()
                    .frame
                    .height,
                300.
            );
            if let Some(event) = cancel {
                dispatch(&mut p, &mut at, ((400., 500.), 2.), event, 40.).unwrap();
            }
            for time in [50., 60.] {
                dispatch(
                    &mut p,
                    &mut at,
                    ((400., 500.), 2.),
                    InputEvent::ButtonUp(None),
                    time,
                )
                .unwrap();
            }
            assert_eq!(count(&p), if cancel.is_some() { "0" } else { "1" });
            assert!(p.collection_interaction().is_none());
            if cancel.is_none() {
                let k = p.host().kernel();
                assert_eq!(
                    k.node_by_key(k.find_by_test_id("seen")[0])
                        .unwrap()
                        .props
                        .str(PropId::Text),
                    Some("300")
                );
            }
        }
    }

    #[test]
    fn right_click_release_and_menu_keys_open_context_menu() {
        let plan = contract::compile(
            r#"component App
  state opens = 0
  state heard = ""
  action opened
    opens = opens + 1
    heard = `${heard}menu,`
  action down(e: PointerEvent)
    heard = `${heard}down ${e.button}:${e.buttons},`
  action up(e: PointerEvent)
    heard = `${heard}up ${e.button}:${e.buttons},`
  view
    column width=400 height=300
      button testId="item" width=200 height=60 contextmenu=opened contextPopover="menu" pointerdown=down pointerup=up
        text "Item"
      column id="menu" popover="auto" role="menu"
        button "Copy" press=opened
      text `${opens}` testId="count"
      text heard testId="heard"
"#,
        )
        .unwrap();
        let (mut p, err) = Presenter::boot_with(
            &plan.encode(),
            (),
            (400., 300.),
            1.,
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/caltrain")),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(err.is_none(), "{err:?}");
        p.serve_overlays();
        p.frame();
        let mut at = Pointer::new((50., 30.));
        // Unmatched right-button release opens nothing.
        dispatch(
            &mut p,
            &mut at,
            ((400., 300.), 1.),
            InputEvent::Aux(2, false, None),
            1.,
        )
        .unwrap();
        assert_eq!(count(&p), "0");
        assert!(p.surface().is_none());

        // Right press + release opens the context popover and fires contextmenu.
        dispatch(
            &mut p,
            &mut at,
            ((400., 300.), 1.),
            InputEvent::Aux(2, true, None),
            2.,
        )
        .unwrap();
        assert_eq!(count(&p), "0");
        dispatch(
            &mut p,
            &mut at,
            ((400., 300.), 1.),
            InputEvent::Aux(2, false, None),
            3.,
        )
        .unwrap();
        assert_eq!(count(&p), "1");
        let k = p.host().kernel();
        assert_eq!(
            k.node_by_key(k.find_by_test_id("heard")[0])
                .unwrap()
                .props
                .str(PropId::Text),
            Some("down 2:2,up 2:0,menu,"),
            "the handler follows the button's own events"
        );
        assert!(p.surface().is_some());
        dispatch(&mut p, &mut at, ((400., 300.), 1.), press(1), 4.).unwrap();
        assert!(p.surface().is_none());

        // Focus the button via Tab and trigger Menu key (KEY_COMPOSE = 127 and KEY_MENU = 139) and Shift+F10.
        dispatch(&mut p, &mut at, ((400., 300.), 1.), press(15), 5.).unwrap();
        for (i, code) in [127u16, 139u16].into_iter().enumerate() {
            dispatch(
                &mut p,
                &mut at,
                ((400., 300.), 1.),
                press(code),
                10. + i as f64,
            )
            .unwrap();
            assert!(p.surface().is_some(), "evdev {code}");
            dispatch(
                &mut p,
                &mut at,
                ((400., 300.), 1.),
                press(1),
                20. + i as f64,
            )
            .unwrap();
            assert!(p.surface().is_none(), "evdev {code} escape");
        }
        assert_eq!(count(&p), "3");

        dispatch(&mut p, &mut at, ((400., 300.), 1.), press(42), 30.).unwrap();
        dispatch(
            &mut p,
            &mut at,
            ((400., 300.), 1.),
            InputEvent::Key {
                code: 68,
                shift: true,
                down: true,
                repeat: false,
            },
            31.,
        )
        .unwrap();
        assert_eq!(count(&p), "4");
        assert!(p.surface().is_some());
        dispatch(&mut p, &mut at, ((400., 300.), 1.), press(1), 32.).unwrap();
        assert!(p.surface().is_none());

        // The middle button's click, a release with the primary button held,
        // and one after Escape ended the press open none.
        let primary = InputEvent::MouseDown(std::time::UNIX_EPOCH, None);
        for (first, between, after) in [
            (4, None, None),
            (2, Some(primary), Some(InputEvent::ButtonUp(None))),
            (2, Some(press(1)), None),
        ] {
            let down = Some(InputEvent::Aux(first, true, None));
            let up = Some(InputEvent::Aux(first, false, None));
            for event in [down, between, up, after].into_iter().flatten() {
                dispatch(&mut p, &mut at, ((400., 300.), 1.), event, 40.).unwrap();
            }
            assert_eq!(count(&p), "4");
            assert!(p.surface().is_none());
        }
    }
}

#[cfg(test)]
#[path = "pointer_device_tests.rs"]
mod device_tests;
