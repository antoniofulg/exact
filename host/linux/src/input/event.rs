//! Events shared by physical input, VNC and the output transform.
use exact_painted::gamepad::Reading as PadReading;
use exact_painted::presenter::PointerKind;

/// One thing the user did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputEvent {
    /// The pointer moved by (dx, dy) device pixels.
    Motion(f32, f32),
    /// The pointer is at a fraction of the screen (an absolute device — a
    /// tablet, a KVM's mouse, VNC): `None` on an axis that did not move; the
    /// third field is the evdev device and its current tool for a `BTN_TOUCH`
    /// device, or `None` for VNC or a non-touch absolute mouse.
    Absolute(Option<f32>, Option<f32>, Option<(u32, Option<PointerKind>)>),
    /// Primary mouse down at the device report's time (or receipt for VNC);
    /// `Some(device_id)` for a `BTN_TOUCH` evdev screen device that also has `BTN_LEFT`.
    MouseDown(std::time::SystemTime, Option<u32>),
    /// A touchscreen or drawing tablet (`device_id`, classified tool) made contact.
    TouchDown(u32, Option<PointerKind>),
    /// Primary mouse button released; same device tag as `MouseDown`.
    ButtonUp(Option<u32>),
    /// Touchscreen or drawing tablet (`device_id`) contact released.
    TouchUp(u32),
    /// The secondary (2), middle (4), back (8) or forward (16) button, by
    /// its `PointerEvent.buttons` bit, went down (`true`) or up. Back and
    /// Forward are the last two's default action on their release (LLP
    /// 1115.000 D5.5). The device tag follows `MouseDown`.
    Aux(u32, bool, Option<u32>),
    /// Carrier/device loss cancels without manufacturing a successful release.
    Cancel,
    /// A wheel: (dx, dy) in points, the web's sign (a positive `dy` scrolls
    /// down). The device tag follows `MouseDown`.
    Wheel(f32, f32, Option<u32>),
    /// A gamepad's whole state in the W3C Gamepad API's standard mapping,
    /// when it changed; `connected: false` when the pad went away.
    Pad {
        /// The pad's index, in the order the pads were opened.
        index: u8,
        /// False once the pad is gone.
        connected: bool,
        /// Its buttons and axes.
        reading: PadReading,
        /// When the device reported it, in the host's clock (milliseconds).
        at: f64,
    },
    /// A keyboard edge. Translate US codes at dispatch, keeping the queue compact.
    Key {
        /// Physical evdev key code, also used by VNC's US mapping.
        code: u16,
        /// Whether the logical key uses the shifted US character.
        shift: bool,
        /// Press (`true`) or release.
        down: bool,
        /// A repeated press while the key is held.
        repeat: bool,
    },
}
