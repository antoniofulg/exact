//! The pointer events' record (LLP 1005 §3; LLP
//! 1056 §3 stage 3, as built): a subset of DOM's `PointerEvent`, by its own
//! names, which an action takes as an optional last parameter (the paint
//! diary's F1: a drawing app had no coordinates, movement or pressure).
//! A `contextmenu` offers the same record (UI Events makes it a
//! `PointerEvent`): where the secondary click was (studio diary R22).
//! `wheel`'s `WheelEvent` and `drop`'s `DragEvent` are the same family,
//! DOM's `MouseEvent`s (studio diary R3, R19).
//!
//! The wire is one UTF-8 line every host writes the same way:
//! `offsetX,offsetY,button,buttons,pressure,pointerType,pointerId,clientX,clientY`
//! (the viewport point last, LLP 1094 D11); a wheel's is
//! `offsetX,offsetY,deltaX,deltaY,deltaMode`; a drop's is
//! `offsetX,offsetY,clientX,clientY` and then one JSON line (`DropEvent`);
//! a press's is `clientX,clientY`, or
//! nothing where there was no pointer. The modifiers follow the point. A
//! pointer line can append `isPrimary`, and a press `detail,pointerType`.

use super::Event;
use exact_plan::Value;

/// One pointer sample, as the node that hears it sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct PointerEvent {
    /// From the left of the node's content box, CSS px (DOM measures from
    /// the target's padding edge; a canvas draws in its content box).
    pub offset_x: f64,
    /// From the top of the node's content box, CSS px.
    pub offset_y: f64,
    /// The button whose press or release this is, DOM's numbering (UI
    /// Events `MouseEvent.button`): 0 primary (or a touch, or a pen's
    /// contact), 1 auxiliary, 2 secondary, 3 back, 4 forward; -1 on a move,
    /// where no button changed (Pointer Events §4.1.1.2).
    pub button: f64,
    /// DOM's bit set: 1 primary (or a touch, or a pen in contact), 2
    /// secondary, 4 auxiliary, 8 back, 16 forward. 0 on `pointerup` and on
    /// a hover move.
    pub buttons: f64,
    /// 0 to 1: a pen's or a pressed touch's force where the platform
    /// measures one, else DOM's defaults, 0.5 while pressed and 0 while not.
    pub pressure: f64,
    /// `mouse`, `pen` or `touch`.
    pub pointer_type: String,
    /// The contact's id: 1 for the mouse, as browsers number it; a touch
    /// or pen gets its own for as long as it is down.
    pub pointer_id: f64,
    /// From the viewport's left, CSS px: `frame()`'s space, so a drag built
    /// by hand can test the pointer against the boxes (LLP 1094 D11).
    pub client_x: f64,
    /// From the viewport's top, CSS px.
    pub client_y: f64,
    /// The modifier keys held, `MouseEvent`'s `shiftKey`… (gallery F20).
    pub held: super::KeyModifiers,
    /// The primary contact of its pointer type in the window.
    pub is_primary: bool,
}

impl PointerEvent {
    /// Decode the wire line, optionally ending in the modifiers held as a
    /// chord prefix (`Shift+Meta`, [`super::KeyModifiers::held`]) and `isPrimary`;
    /// `None` for a malformed one, a non-finite number, a pressure outside
    /// 0 to 1, another pointer type or a modifier DOM does not name.
    pub fn parse(payload: &str) -> Option<PointerEvent> {
        let mut parts = payload.split(',');
        let mut number = || {
            exact_num::parse_f64(parts.next()?)
                .ok()
                .filter(|v| v.is_finite())
        };
        let (offset_x, offset_y, button, buttons, pressure) =
            (number()?, number()?, number()?, number()?, number()?);
        let pointer_type = parts.next()?;
        let pointer_id = exact_num::parse_f64(parts.next()?).ok()?;
        let mut number = || {
            exact_num::parse_f64(parts.next()?)
                .ok()
                .filter(|v| v.is_finite())
        };
        let (client_x, client_y) = (number()?, number()?);
        let held = super::KeyModifiers::held(parts.next().unwrap_or(""))?;
        let is_primary = parts.next().unwrap_or("true").parse().ok()?;
        let valid = parts.next().is_none()
            && (0.0..=1.0).contains(&pressure)
            && button >= -1.0
            && buttons >= 0.0
            && pointer_id.is_finite()
            && matches!(pointer_type, "mouse" | "pen" | "touch");
        valid.then(|| PointerEvent {
            offset_x,
            offset_y,
            button,
            buttons,
            pressure,
            pointer_type: pointer_type.into(),
            pointer_id,
            client_x,
            client_y,
            held,
            is_primary,
        })
    }

    /// The `PointerEvent` record, its fields in the compiler's order.
    pub fn value(&self) -> Value {
        self.value_with_primary(self.is_primary)
    }

    pub(super) fn value_with_primary(&self, is_primary: bool) -> Value {
        Value::record(vec![
            Value::Number(self.offset_x),
            Value::Number(self.offset_y),
            Value::Number(self.button),
            Value::Number(self.buttons),
            Value::Number(self.pressure),
            Value::str(&self.pointer_type),
            Value::Number(self.pointer_id),
            Value::Number(self.client_x),
            Value::Number(self.client_y),
            Value::Bool(self.held.shift),
            Value::Bool(self.held.ctrl),
            Value::Bool(self.held.alt),
            Value::Bool(self.held.meta),
            Value::Bool(is_primary),
        ])
    }
}

/// A press's `MouseEvent`, with its point, click count, device and modifiers
/// (LLP 1021 D2). A press without a pointer has a count of zero.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MouseEvent {
    /// From the viewport's left, CSS px, as a `PointerEvent`'s.
    pub client_x: f64,
    /// From the viewport's top, CSS px.
    pub client_y: f64,
    /// The modifier keys held.
    pub held: super::KeyModifiers,
    /// The click count.
    pub detail: i32,
    /// `mouse`, `pen`, `touch`, or empty when no device is reported.
    pub pointer_type: &'static str,
}

impl MouseEvent {
    /// A press from a host that reports only the point and modifiers.
    pub fn from_point(point: Option<(f64, f64)>, held: super::KeyModifiers) -> Self {
        let (client_x, client_y) = point.unwrap_or_default();
        Self {
            client_x,
            client_y,
            held,
            detail: i32::from(point.is_some()),
            pointer_type: "",
        }
    }

    /// Decode a chord alone, or a point optionally followed by the chord
    /// and click count and device. Refuse malformed lines.
    pub fn parse(payload: &str) -> Option<MouseEvent> {
        let Some((x, tail)) = payload.split_once(',') else {
            return Some(Self::from_point(None, super::KeyModifiers::held(payload)?));
        };
        let mut parts = tail.split(',');
        let point = (finite(x)?, finite(parts.next()?)?);
        let held = super::KeyModifiers::held(parts.next().unwrap_or(""))?;
        let mut press = Self::from_point(Some(point), held);
        if let Some(detail) = parts.next() {
            press.detail = detail.parse().ok()?;
            press.pointer_type = match parts.next()? {
                "" => "",
                "mouse" => "mouse",
                "pen" => "pen",
                "touch" => "touch",
                _ => return None,
            };
        }
        parts.next().is_none().then_some(press)
    }

    /// The `MouseEvent` record, its fields in the compiler's order.
    pub fn value(&self) -> Value {
        Value::record(vec![
            Value::Bool(self.held.shift),
            Value::Bool(self.held.ctrl),
            Value::Bool(self.held.alt),
            Value::Bool(self.held.meta),
            Value::Number(self.client_x),
            Value::Number(self.client_y),
            Value::Number(f64::from(self.detail)),
            Value::str(self.pointer_type),
        ])
    }
}

/// A wheel's turn or a trackpad's scroll over a node (DOM's `WheelEvent`),
/// a pinch delivered as one with Control held, as browsers do.
#[derive(Debug, Clone, PartialEq)]
pub struct WheelEvent {
    /// From the left of the node's content box, CSS px.
    pub offset_x: f64,
    /// From the top of the node's content box, CSS px.
    pub offset_y: f64,
    /// How far it scrolls along x, in `delta_mode`'s units.
    pub delta_x: f64,
    /// How far it scrolls along y; positive scrolls down, as the DOM's.
    pub delta_y: f64,
    /// DOM's `deltaMode`: 0 pixels, 1 lines, 2 pages.
    pub delta_mode: f64,
    /// The modifier keys held (`ctrlKey` for a pinch).
    pub held: super::KeyModifiers,
}

/// One custom typed drag payload delivered in `DragEvent.items` (LLP 1094.002 D1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragDataItem {
    /// 0-based physical or logical source item index (`0..=255`).
    pub index: u16,
    /// Validated `x-exact/<name>` custom type.
    pub kind: String,
    /// Validated UTF-8 string value (`<= 64 KiB`, including `""`).
    pub data: String,
}

impl DragDataItem {
    /// The `DragDataItem` record, its fields in the compiler's order.
    pub(crate) fn value(&self) -> Value {
        Value::record(vec![
            Value::Number(f64::from(self.index)),
            Value::str(&self.kind),
            Value::str(&self.data),
        ])
    }
}

/// What a drag drops on a node (DOM's `drop` with its `DataTransfer`): its
/// files, each a `Picked` record whose `path` is a `doc:` handle the host
/// minted (LLP 1069.010 D1, LLP 1094.001 D1), its plain text and its link,
/// and its session `types` and custom `items` (LLP 1094.002 D1).
#[derive(Debug, Clone, PartialEq)]
pub struct DropEvent {
    /// From the left of the node's content box, CSS px.
    pub offset_x: f64,
    /// From the top of the node's content box, CSS px.
    pub offset_y: f64,
    /// The dropped files, in the order the platform gave them.
    pub files: Vec<super::Picked>,
    /// The drag's plain text, `""` when it carries none.
    pub text: String,
    /// The drag's first link that is not a file, `""` when it carries none.
    pub url: String,
    /// HTML's `dataTransfer.dropEffect` (LLP 1094.000 D16): a drop's
    /// operation, and at a source's `dragend` the drag's outcome.
    pub drop_effect: DropEffect,
    /// The modifier keys held.
    pub held: super::KeyModifiers,
    /// The point from the left of the viewport, CSS px: `frame()`'s space
    /// (LLP 1094.000 D18).
    pub client_x: f64,
    /// The point from the top of the viewport, CSS px.
    pub client_y: f64,
    /// Deduplicated, sorted lowercase MIME types offered by the drag session
    /// (LLP 1094.002 D1); empty on `dragstart` and `dragend`.
    pub types: Vec<String>,
    /// Accepted custom typed items at `drop` sorted by `index`, empty elsewhere
    /// (LLP 1094.002 D1).
    pub items: Vec<DragDataItem>,
}

/// What a drag did, as HTML's `dropEffect` names it (LLP 1094.000 D16).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DropEffect {
    /// Nothing took it, or it has not dropped.
    #[default]
    None,
    /// A destination took a copy, the one operation Exact offers.
    Copy,
}

impl DropEffect {
    /// HTML's name for it.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            DropEffect::None => "none",
            DropEffect::Copy => "copy",
        }
    }
}

/// `n` finite numbers, then the optional modifiers, from comma-separated
/// fields; `None` for anything else.
fn numbers<const N: usize>(line: &str) -> Option<([f64; N], super::KeyModifiers)> {
    let mut parts = line.split(',');
    let mut out = [0.0; N];
    for slot in &mut out {
        *slot = finite(parts.next()?)?;
    }
    let held = super::KeyModifiers::held(parts.next().unwrap_or(""))?;
    parts.next().is_none().then_some((out, held))
}

fn finite(s: &str) -> Option<f64> {
    exact_num::parse_f64(s).ok().filter(|v| v.is_finite())
}

impl WheelEvent {
    /// Decode the wire line; `None` for a malformed one, a non-finite
    /// number or a `deltaMode` DOM does not name.
    pub fn parse(payload: &str) -> Option<WheelEvent> {
        let ([offset_x, offset_y, delta_x, delta_y, delta_mode], held) = numbers(payload)?;
        [0.0, 1.0, 2.0].contains(&delta_mode).then_some(WheelEvent {
            offset_x,
            offset_y,
            delta_x,
            delta_y,
            delta_mode,
            held,
        })
    }

    /// The `WheelEvent` record, its fields in the compiler's order.
    pub fn value(&self) -> Value {
        Value::record(vec![
            Value::Number(self.offset_x),
            Value::Number(self.offset_y),
            Value::Number(self.delta_x),
            Value::Number(self.delta_y),
            Value::Number(self.delta_mode),
            Value::Bool(self.held.shift),
            Value::Bool(self.held.ctrl),
            Value::Bool(self.held.alt),
            Value::Bool(self.held.meta),
        ])
    }
}

impl DropEvent {
    /// Decode kind 38 (`drop`) from the wasm web target: point line, then one JSON
    /// line `[files, text, url, types, items]` with `[path, name, type, size]` files.
    pub fn parse(payload: &str) -> Option<DropEvent> {
        Self::parse_inner(payload, super::Picked::from_wire_list).flatten()
    }

    /// Decode kind 38 (`drop`) from a native host whose `files` are `doc:` handles,
    /// resolving each via `resolve`; `Ok(None)` when every file failed and nothing else arrived.
    pub fn parse_handles(
        payload: &str,
        resolve: impl FnMut(&str) -> Option<super::Picked>,
    ) -> Result<Option<DropEvent>, &'static str> {
        Self::parse_inner(payload, |raw| super::Picked::resolve_handles(raw, resolve))
            .ok_or("invalid drop event")
    }

    fn parse_inner(
        payload: &str,
        parse_files: impl FnOnce(&[serde_json::Value]) -> Option<Vec<super::Picked>>,
    ) -> Option<Option<DropEvent>> {
        let (point, data) = payload.split_once('\n')?;
        if data.contains('\n') || data.contains('\r') {
            return None;
        }
        let ([offset_x, offset_y, client_x, client_y], held) = numbers(point)?;
        let serde_json::Value::Array(tuple) = serde_json::from_str(data).ok()? else {
            return None;
        };
        if tuple.len() != 5 {
            return None;
        }
        let text: String = serde_json::from_value(tuple[1].clone()).ok()?;
        let url: String = serde_json::from_value(tuple[2].clone()).ok()?;
        let types: Vec<String> = serde_json::from_value(tuple[3].clone()).ok()?;
        let serde_json::Value::Array(raw_items) = &tuple[4] else {
            return None;
        };
        if raw_items.len() > exact_plan::drag_accept::MAX_DROP_CUSTOM_ITEMS {
            return None;
        }
        let mut items = Vec::with_capacity(raw_items.len());
        let mut prev_index: Option<u16> = None;
        let mut total_bytes = 0usize;
        for entry in raw_items {
            let serde_json::Value::Array(parts) = entry else {
                return None;
            };
            if parts.len() != 3 {
                return None;
            }
            let idx = parts[0].as_u64()?;
            if idx >= exact_plan::drag_accept::MAX_DROP_CUSTOM_ITEMS as u64 {
                return None;
            }
            let index = idx as u16;
            if prev_index.is_some_and(|prev| index <= prev) {
                return None;
            }
            prev_index = Some(index);
            let kind = parts[1].as_str()?;
            if !exact_plan::drag_accept::is_valid_custom_type(kind) {
                return None;
            }
            let val = parts[2].as_str()?;
            if !exact_plan::drag_accept::is_valid_custom_data(val) {
                return None;
            }
            total_bytes = total_bytes.checked_add(val.len())?;
            if total_bytes > exact_plan::drag_accept::MAX_DROP_CUSTOM_BYTES {
                return None;
            }
            items.push(DragDataItem {
                index,
                kind: kind.to_owned(),
                data: val.to_owned(),
            });
        }
        let raw_files = tuple[0].as_array()?;
        let files = parse_files(raw_files)?;
        if !(!raw_files.is_empty() || !text.is_empty() || !url.is_empty() || !items.is_empty()) {
            return None;
        }
        let carries = !files.is_empty() || !text.is_empty() || !url.is_empty() || !items.is_empty();
        Some(carries.then_some(DropEvent {
            offset_x,
            offset_y,
            files,
            text,
            url,
            drop_effect: DropEffect::Copy,
            held,
            client_x,
            client_y,
            types,
            items,
        }))
    }

    /// A source's `dragstart` (kind 69): strict point line alone, `types = []`,
    /// `items = []` (LLP 1094.002 D7).
    pub fn parse_point(payload: &str) -> Option<DropEvent> {
        let ([offset_x, offset_y, client_x, client_y], held) = numbers(payload)?;
        Some(DropEvent {
            offset_x,
            offset_y,
            files: Vec::new(),
            text: String::new(),
            url: String::new(),
            drop_effect: DropEffect::None,
            held,
            client_x,
            client_y,
            types: Vec::new(),
            items: Vec::new(),
        })
    }

    /// A destination's `dragenter` (kind 55) or `dragleave` (kind 56): point
    /// line + JSON array `types` line, rejecting trailing lines (LLP 1094.002 D7).
    pub(crate) fn parse_hover(payload: &str) -> Option<DropEvent> {
        let (point, types_json) = payload.split_once('\n')?;
        if types_json.contains('\n') || types_json.contains('\r') {
            return None;
        }
        let types: Vec<String> = serde_json::from_str(types_json).ok()?;
        Some(DropEvent {
            types,
            ..DropEvent::parse_point(point)?
        })
    }

    /// A source's `dragend` (kind 70): strict point line + `dropEffect` line,
    /// `types = []`, `items = []` (LLP 1094.002 D7).
    pub(crate) fn parse_end(payload: &str) -> Option<DropEvent> {
        let (point, effect) = payload.split_once('\n')?;
        let drop_effect = match effect {
            "copy" => DropEffect::Copy,
            "none" => DropEffect::None,
            _ => return None,
        };
        Some(DropEvent {
            drop_effect,
            ..DropEvent::parse_point(point)?
        })
    }

    /// A destination's `dragover` (kind 71): point line + `dropEffect` line +
    /// JSON array `types` line, rejecting trailing lines (LLP 1094.002 D7).
    pub(crate) fn parse_over(payload: &str) -> Option<DropEvent> {
        let (point, rest) = payload.split_once('\n')?;
        let (effect, types_json) = rest.split_once('\n')?;
        if types_json.contains('\n') || types_json.contains('\r') {
            return None;
        }
        let drop_effect = match effect {
            "copy" => DropEffect::Copy,
            "none" => DropEffect::None,
            _ => return None,
        };
        let types: Vec<String> = serde_json::from_str(types_json).ok()?;
        Some(DropEvent {
            drop_effect,
            types,
            ..DropEvent::parse_point(point)?
        })
    }

    /// The `DragEvent` record, its fields in the compiler's order.
    pub fn value(&self) -> Value {
        Value::record(vec![
            Value::Number(self.offset_x),
            Value::Number(self.offset_y),
            Value::list(self.files.iter().map(super::Picked::value).collect()),
            Value::str(&self.text),
            Value::str(&self.url),
            Value::str(self.drop_effect.as_str()),
            Value::Bool(self.held.shift),
            Value::Bool(self.held.ctrl),
            Value::Bool(self.held.alt),
            Value::Bool(self.held.meta),
            Value::Number(self.client_x),
            Value::Number(self.client_y),
            Value::list(self.types.iter().map(|t| Value::str(t)).collect()),
            Value::list(self.items.iter().map(DragDataItem::value).collect()),
        ])
    }
}

impl Event {
    /// Decode a pointer dispatch from the host (exact.h).
    pub fn pointer_payload(kind: u32, payload: &str) -> Option<Event> {
        let pointer = PointerEvent::parse(payload)?;
        match kind {
            29 => Some(Event::Pointerdown(pointer)),
            30 => Some(Event::Pointerup(pointer)),
            65 => Some(Event::Pointercancel(pointer)),
            31 => Some(Event::Pointermove(pointer)),
            _ => None,
        }
    }

    /// Decode ABI kind 10 (`contextmenu`): no payload when the platform
    /// asked for a menu without a point (a keyboard's menu key), else the
    /// secondary click's pointer line.
    pub fn contextmenu_payload(payload: &str) -> Option<Event> {
        if payload.is_empty() {
            return Some(Event::Contextmenu);
        }
        PointerEvent::parse(payload).map(Event::ContextmenuAt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wire_line_decodes_and_refuses_what_dom_never_sends() {
        let p = PointerEvent::parse("12.5,-3,0,1,0.25,pen,7,40,50.5").unwrap();
        assert_eq!(
            (p.offset_x, p.offset_y, p.button, p.buttons, p.pressure),
            (12.5, -3.0, 0.0, 1.0, 0.25)
        );
        assert_eq!((p.pointer_type.as_str(), p.pointer_id), ("pen", 7.0));
        assert_eq!((p.client_x, p.client_y), (40.0, 50.5));
        for bad in [
            "",
            "1,2,0,1,0.5,mouse",
            // The lines before `button` and before the viewport point: every
            // writer is in the repo, and there is no compatibility parse
            // (LLP 1094 D11).
            "1,2,1,0.5,mouse,1,0,0",
            "1,2,0,1,0.5,mouse,1",
            "1,2,0,1,0.5,mouse,1,Shift",
            "1,2,0,1,1.5,mouse,1,0,0",
            "1,NaN,0,1,0.5,mouse,1,0,0",
            "1,2,-2,1,0.5,mouse,1,0,0",
            "1,2,0,1,0.5,mouse,1,0,Infinity",
            "1,2,0,1,0.5,stylus,1,0,0",
            "1,2,0,1,0.5,mouse,1,0,0,Hyper",
            "1,2,0,1,0.5,mouse,1,0,0,Shift,9",
        ] {
            assert!(PointerEvent::parse(bad).is_none(), "{bad}");
        }
        let held = PointerEvent::parse("1,2,0,1,0.5,mouse,1,3,4,Shift+Meta")
            .unwrap()
            .held;
        assert!(held.shift && held.meta && !held.ctrl && !held.alt);
        assert!(matches!(
            Event::pointer_payload(31, "0,0,-1,0,0,mouse,1,0,0"),
            Some(Event::Pointermove(_))
        ));
        assert!(matches!(
            Event::contextmenu_payload(""),
            Some(Event::Contextmenu)
        ));
        assert!(matches!(
            Event::contextmenu_payload("40,8,2,2,0.5,mouse,1,48,16,Control"),
            Some(Event::ContextmenuAt(p)) if p.offset_x == 40.0 && p.button == 2.0 && p.held.ctrl
        ));
        assert!(Event::contextmenu_payload("x").is_none());
    }

    #[test]
    fn a_wheel_and_a_drop_decode_and_refuse_what_dom_never_sends() {
        let w = WheelEvent::parse("10,20,0,-120.5,0,Control").unwrap();
        assert_eq!((w.delta_x, w.delta_y, w.delta_mode), (0.0, -120.5, 0.0));
        assert!(w.held.ctrl && !w.held.meta);
        for bad in ["", "1,2,3,4", "1,2,3,4,3", "1,2,NaN,4,0", "1,2,3,4,0,Hyper"] {
            assert!(WheelEvent::parse(bad).is_none(), "{bad}");
        }
        let d = DropEvent::parse(
            "5,6,105,206,Shift\n[[[\"doc:/1/a.board\",\"a.board\",\"application/octet-stream\",12],[\"doc:/2/b, c\\n.board\",\"b, c\\n.board\",\"application/octet-stream\",34]],\"\",\"\",[\"files\"],[]]",
        )
        .unwrap();
        let paths: Vec<&str> = d.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["doc:/1/a.board", "doc:/2/b, c\n.board"]);
        assert_eq!(d.files[0].size, 12.0);
        assert_eq!(d.files[1].size, 34.0);
        assert!(d.held.shift && d.text.is_empty() && d.url.is_empty());
        assert_eq!(d.types, ["files"]);
        assert!(d.items.is_empty());
        assert_eq!(
            (d.offset_x, d.offset_y, d.client_x, d.client_y),
            (5.0, 6.0, 105.0, 206.0)
        );
        // Text and a link, with no file; a line break stays inside the text.
        let t = DropEvent::parse(
            "1,2,3,4\n[[],\"Mount Fuji\\nJapan\",\"https://example.com/fuji\",[\"text/plain\",\"text/uri-list\"],[]]",
        )
        .unwrap();
        assert!(t.files.is_empty());
        assert_eq!(
            (t.text.as_str(), t.url.as_str()),
            ("Mount Fuji\nJapan", "https://example.com/fuji")
        );
        // Custom-only drop including empty-string data `""` is valid (LLP 1094.002 D1, D7).
        let custom = DropEvent::parse(
            "1,2,3,4\n[[],\"\",\"\",[\"x-exact/landmark\"],[[0,\"x-exact/landmark\",\"\"],[2,\"x-exact/landmark\",\"1016\"]]]",
        )
        .unwrap();
        assert_eq!(custom.items.len(), 2);
        assert_eq!(custom.items[0].index, 0);
        assert_eq!(custom.items[0].data, "");
        assert_eq!(custom.items[1].index, 2);
        assert_eq!(custom.items[1].data, "1016");
        for bad in [
            "5,6,7,8",
            "5,6,7,8\n[[],\"\",\"\"]",
            "5,6,7,8\n[[],\"\",\"\",[],[]]",
            // Bare handle strings are refused on kind 38's web wire.
            "5,6,7,8\n[[\"doc:/1/a.board\"],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"/tmp/a.board\",\"a.board\",\"text/plain\",4]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/a.board\",\"a.board\",\"text/plain\",-1]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/a.board\",\"a.board\",\"text/plain\",1.5]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/a.board\",\"a.board\",\"text/plain\"]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/real.txt\",\"other.txt\",\"\",7]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/real.txt\",\"other.txt\",\"text/plain\",7]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/real.txt\",\"real.txt\",\"\",7]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/\",\"\",\"\",0]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/real.txt\",\"real.txt\",\"text/plain\",1]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/oops/a.txt\",\"a.txt\",\"text/plain\",1]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/0/a.txt\",\"a.txt\",\"text/plain\",1]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/+1/a.txt\",\"a.txt\",\"text/plain\",1]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/../a.txt\",\"a.txt\",\"text/plain\",1]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/./a.txt\",\"a.txt\",\"text/plain\",1]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1//a.txt\",\"a.txt\",\"text/plain\",1]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/a.txt//\",\"a.txt\",\"text/plain\",1]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/a\\u0000b.txt\",\"a\\u0000b.txt\",\"text/plain\",1]],\"\",\"\",[\"files\"],[]]",
            "5,6,7,8\n[[[\"doc:/1/sub/a\\\\b.txt\",\"a\\\\b.txt\",\"text/plain\",1]],\"\",\"\",[\"files\"],[]]",
            "x\n[[],\"a\",\"\",[\"text/plain\"],[]]",
            "5,6,7,8\ndoc:/1/a",
            "5,6,7,8\n[[],\"a\"]",
            // A point line without the viewport's point
            "5,6\n[[],\"a\",\"\",[\"text/plain\"],[]]",
        ] {
            assert!(DropEvent::parse(bad).is_none(), "{bad}");
        }
        // Source `dragstart` (69) is strict point line alone; destination `dragenter`/`dragleave` (55/56) require types JSON.
        let start = DropEvent::parse_point("1.5,2,11.5,12,Meta").unwrap();
        assert!(
            start.files.is_empty()
                && start.held.meta
                && start.offset_x == 1.5
                && start.client_x == 11.5
                && start.types.is_empty()
                && start.items.is_empty()
        );
        for bad in [
            "",
            "1",
            "1,2",
            "1,2,3,4\ndoc:/1/a",
            "1,2,3,4\n[]",
            "NaN,0,0,0",
            "1,2,3,Infinity",
        ] {
            assert!(DropEvent::parse_point(bad).is_none(), "{bad}");
        }
        let enter = DropEvent::parse_hover("1.5,2,11.5,12,Meta\n[\"x-exact/landmark\"]").unwrap();
        assert_eq!(enter.types, ["x-exact/landmark"]);
        assert!(DropEvent::parse_hover("1.5,2,11.5,12,Meta").is_none());
        // Source `dragend` (70) is point + effect; destination `dragover` (71) is point + effect + types JSON.
        let end = DropEvent::parse_end("3,4,30,40\ncopy").unwrap();
        assert!(end.drop_effect == DropEffect::Copy && end.types.is_empty());
        assert!(DropEvent::parse_end("3,4,30,40\ncopy\n[]").is_none());
        let over = DropEvent::parse_over("3,4,30,40\ncopy\n[\"files\"]").unwrap();
        assert!(
            over.files.is_empty()
                && over.drop_effect == DropEffect::Copy
                && over.client_y == 40.0
                && over.types == ["files"]
        );
        assert!(DropEvent::parse_over("3,4,30,40\ncopy").is_none());
        assert!(DropEvent::parse_over("3,4,30,40\nmove\n[]").is_none());
        // The record appends `types` and `items` after `clientY` (14 fields total).
        let Value::Record(fields) = over.value() else {
            panic!("a record")
        };
        assert_eq!(fields.len(), 14);
        assert_eq!(
            (&fields[10], &fields[11]),
            (&Value::Number(30.0), &Value::Number(40.0))
        );
        assert_eq!(fields[12], Value::list(vec![Value::str("files")]));
        assert_eq!(fields[13], Value::list(Vec::new()));
    }

    #[test]
    fn shared_negative_wire_vectors_and_bounds_are_rejected() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../../../plan/src/drag_accept/cases.json")).unwrap();
        let neg = &cases["negative_wire"];
        for (kind, key) in [
            (38u32, "kind38"),
            (55, "kind55"),
            (56, "kind56"),
            (69, "kind69"),
            (70, "kind70"),
            (71, "kind71"),
        ] {
            for bad in neg[key].as_array().unwrap() {
                let s = bad.as_str().unwrap();
                assert!(
                    Event::of_host_kind(kind, s).is_err(),
                    "kind {kind} must reject {s:?}"
                );
            }
        }
        // 257 empty-payload items exceeds the 256-item cap independently of the 1 MiB byte budget.
        let items_257: Vec<serde_json::Value> = (0..257)
            .map(|i| serde_json::json!([i, "x-exact/a", ""]))
            .collect();
        let payload_257 = format!(
            "1,2,3,4\n{}",
            serde_json::json!([[], "", "", ["x-exact/a"], items_257])
        );
        assert!(DropEvent::parse(&payload_257).is_none());
        // Single item > 64 KiB rejected.
        let big = "x".repeat(exact_plan::drag_accept::MAX_CUSTOM_DATA_BYTES + 1);
        let payload_big = format!(
            "1,2,3,4\n{}",
            serde_json::json!([[], "", "", ["x-exact/a"], [[0, "x-exact/a", big]]])
        );
        assert!(DropEvent::parse(&payload_big).is_none());
        // Aggregate > 1 MiB rejected (16 * 64 KiB + 1 byte).
        let chunk = "x".repeat(exact_plan::drag_accept::MAX_CUSTOM_DATA_BYTES);
        let mut items_over_1m: Vec<serde_json::Value> = (0..16)
            .map(|i| serde_json::json!([i, "x-exact/a", chunk]))
            .collect();
        items_over_1m.push(serde_json::json!([16, "x-exact/a", "z"]));
        let payload_1m = format!(
            "1,2,3,4\n{}",
            serde_json::json!([[], "", "", ["x-exact/a"], items_over_1m])
        );
        assert!(DropEvent::parse(&payload_1m).is_none());
    }

    #[test]
    fn kind_38_delivers_picked_records_and_parse_handles_omits_unreadable_files() {
        let payload = "5,6,105,206,Shift\n[[[\"doc:/1/photo.png\",\"photo.png\",\"image/png\",128],[\"doc:/2/photos\",\"photos\",\"\",0]],\"hi\",\"https://example.com\",[\"files\"],[]]";
        let Event::Drop(drop) = Event::of_host_kind(38, payload).unwrap() else {
            panic!("drop event")
        };
        assert_eq!(drop.files.len(), 2);
        let picked_record = |path: &str, name: &str, mime: &str, size: f64| {
            Value::record(vec![
                Value::str(path),
                Value::str(name),
                Value::str(mime),
                Value::Number(size),
                Value::NONE,
                Value::NONE,
                Value::NONE,
            ])
        };
        let expected = Value::record(vec![
            Value::Number(5.0),
            Value::Number(6.0),
            Value::list(vec![
                picked_record("doc:/1/photo.png", "photo.png", "image/png", 128.0),
                picked_record("doc:/2/photos", "photos", "", 0.0),
            ]),
            Value::str("hi"),
            Value::str("https://example.com"),
            Value::str("copy"),
            Value::Bool(true),
            Value::Bool(false),
            Value::Bool(false),
            Value::Bool(false),
            Value::Number(105.0),
            Value::Number(206.0),
            Value::list(vec![Value::str("files")]),
            Value::list(Vec::new()),
        ]);
        assert_eq!(drop.value(), expected);
        assert_eq!(Event::Drop(drop).record(), Some(expected));

        // Native handle wire resolves each handle and drops unreadable ones;
        // if every file fails and nothing else arrived, Ok(None) stops dispatch.
        let native = "5,6,105,206,Shift\n[[\"doc:/1/photo.png\",\"doc:/2/gone.txt\",\"doc:/3/photos/\"],\"\",\"\",[\"files\"],[]]";
        let resolved = DropEvent::parse_handles(native, |path| match path {
            "doc:/1/photo.png" => {
                Some(super::super::Picked::from_document(path.into(), 128, false))
            }
            "doc:/3/photos/" => Some(super::super::Picked::from_document(path.into(), 0, true)),
            _ => None,
        })
        .unwrap()
        .unwrap();
        assert_eq!(resolved.files.len(), 2);
        assert_eq!(
            (
                resolved.files[0].name.as_str(),
                resolved.files[0].mime.as_str(),
                resolved.files[0].size
            ),
            ("photo.png", "image/png", 128.0)
        );
        assert_eq!(
            (
                resolved.files[1].name.as_str(),
                resolved.files[1].mime.as_str(),
                resolved.files[1].size
            ),
            ("photos", "", 0.0)
        );
        let all_gone = "5,6,105,206\n[[\"doc:/2/gone.txt\"],\"\",\"\",[\"files\"],[]]";
        assert_eq!(DropEvent::parse_handles(all_gone, |_| None), Ok(None));
        let empty_wire = "5,6,105,206\n[[],\"\",\"\",[],[]]";
        assert_eq!(
            DropEvent::parse_handles(empty_wire, |_| None),
            Err("invalid drop event")
        );
        assert_eq!(
            DropEvent::parse_handles(
                "5,6,105,206\n[[\"doc:/1/real.txt\"],\"\",\"\",[\"files\"],[]]",
                |_| Some(super::super::Picked {
                    path: "doc:/1/real.txt".into(),
                    name: "other.txt".into(),
                    mime: String::new(),
                    size: 7.0,
                    width: None,
                    height: None,
                    duration: None,
                }),
            ),
            Err("invalid drop event")
        );
        // Malformed wire fields and document handle paths fail before invoking the handle resolver.
        for bad in [
            "5,6,105,206\n[[\"doc:/1/a.txt\"],123,\"\",[\"files\"],[]]",
            "5,6,105,206\n[[\"doc:/oops/a.txt\"],\"\",\"\",[\"files\"],[]]",
            "5,6,105,206\n[[\"doc:/1/../a.txt\"],\"\",\"\",[\"files\"],[]]",
            "5,6,105,206\n[[\"doc:/1/\"],\"\",\"\",[\"files\"],[]]",
        ] {
            let mut called = false;
            assert_eq!(
                DropEvent::parse_handles(bad, |_| {
                    called = true;
                    None
                }),
                Err("invalid drop event"),
                "{bad}"
            );
            assert!(!called, "{bad}");
        }
    }
}

/// A press on an inline atom of a Markdown text or field (LLP 1045.000 D7):
/// its kind, source, destination and source range, and the modifiers held.
#[derive(Debug, Clone, PartialEq)]
pub struct AtomEvent {
    /// The declaring `atom`'s name.
    pub kind: String,
    /// The atom's whole source text, the faces' key.
    pub source: String,
    /// A link atom's destination as written; empty for a prefix token.
    pub href: String,
    /// Its source range, UTF-16.
    pub start: f64,
    /// One past its last code unit.
    pub end: f64,
    /// The modifier keys held.
    pub held: super::KeyModifiers,
}

impl AtomEvent {
    /// Decode ABI kind 59: `start,end,modifiers`, then the kind, the
    /// destination and the source a line each, the source verbatim. `None`
    /// for a malformed line, a range that is not whole and ordered, or a
    /// range whose length is not the source's.
    pub fn parse(payload: &str) -> Option<AtomEvent> {
        let mut lines = payload.splitn(4, '\n');
        let ([start, end], held) = numbers(lines.next()?)?;
        let (kind, href, source) = (lines.next()?, lines.next()?, lines.next()?);
        let whole = |n: f64| n >= 0.0 && n.fract() == 0.0;
        let fits = whole(start)
            && whole(end)
            && start < end
            && (end - start) as usize == source.encode_utf16().count();
        (fits && !kind.is_empty()).then(|| AtomEvent {
            kind: kind.into(),
            source: source.into(),
            href: href.into(),
            start,
            end,
            held,
        })
    }

    /// The `AtomEvent` record, its fields in the compiler's order.
    pub fn value(&self) -> Value {
        Value::record(vec![
            Value::str(&self.kind),
            Value::str(&self.source),
            Value::str(&self.href),
            Value::Number(self.start),
            Value::Number(self.end),
            Value::Bool(self.held.shift),
            Value::Bool(self.held.ctrl),
            Value::Bool(self.held.alt),
            Value::Bool(self.held.meta),
        ])
    }
}
