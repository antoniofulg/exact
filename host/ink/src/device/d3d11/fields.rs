//! Window-thread editor state, drawn by Ink and drained by the presenter.
//! @ref LLP 1115.004 D7. Callbacks never borrow the presenter.
use super::{rich_edit::RichEdit, *};
use crate::device::composing;
use std::cell::{Cell, RefCell};
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Field<'a> {
    pub id: u32,
    pub generation: u32,
    pub rect: [f32; 4],
    pub size: f32,
    pub color: [u8; 4],
    pub selection_colors: Option<[[u8; 4]; 2]>,
    pub value: &'a str,
    pub placeholder: &'a str,
    pub selection: [u32; 2],
    pub focused: bool,
    pub multiline: bool,
    pub readonly: bool,
}

pub struct Edit {
    pub id: u32,
    pub generation: u32,
    pub value: String,
    pub selection: [u32; 2],
    /// It took the focus, by a click, since the report before.
    pub focus_gained: bool,
    pub composing: bool,
    /// A composition began since the last report.
    pub began: bool,
    /// Its editor was retired (its field removed, replaced, renewed or no
    /// longer drawn in one) and composes no more; it reports nothing else.
    pub retired: bool,
}

/// What an editor reports: its text, its selection and whether it took the
/// focus by a click before the report.
type State = (String, [u32; 2], bool);

/// A report the next read takes: an editor's state, or `None` where it was
/// retired.
type Report = composing::Report<Option<State>>;

struct Editor {
    edit: RichEdit,
    generation: u32,
    rect: [f32; 4],
    focused: bool,
    /// Its reports: each composition's end with the text and selection it
    /// left, then its state where it changed since, each with whether it
    /// took the focus by a click before it.
    reports: composing::Reports<State>,
    /// It took the focus by a click since its last report.
    gained: bool,
    seen: bool,
    /// Its field was renewed (`renew`): its next paint replaces it.
    renewed: bool,
    value: String,
    selection: [u32; 2],
}

impl Editor {
    /// The editor composes `now`; a composition that ends is reported with
    /// the text and selection it left, and an edit a start follows with
    /// those [`Self::read`] saved after it.
    fn compose(&mut self, now: bool) {
        let Self {
            edit,
            reports,
            gained,
            value,
            selection,
            ..
        } = self;
        reports.set(now, |at| {
            if at == composing::At::Now {
                if let Ok(text) = edit.text() {
                    *value = text;
                }
                if let Ok(at) = edit.selection() {
                    *selection = at;
                }
            }
            (value.clone(), *selection, std::mem::take(gained))
        });
    }

    /// The text and selection the editor holds after a message: a change
    /// from what it held is reported.
    fn read(&mut self) {
        if let Ok(value) = self.edit.text() {
            if value != self.value {
                self.value = value;
                self.reports.change();
            }
        }
        if let Ok(selection) = self.edit.selection() {
            if selection != self.selection {
                self.selection = selection;
                self.reports.change();
            }
        }
    }
}

#[derive(Default)]
struct Fields {
    window: Option<Window>,
    device: Option<ID3D11Device>,
    editors: BTreeMap<u32, Editor>,
    focused: Option<u32>,
    /// What retired editors reported and the presenter has not read, each
    /// editor's last report its retirement (`None`), keyed by its id and
    /// generation.
    retired: Vec<((u32, u32), Report)>,
}

impl Fields {
    /// Retire `id`'s editor: what it reported is kept for the next read,
    /// then that it is retired, so a composition it held ends there. A
    /// renewed field's reports were the last item's, and are not kept.
    fn retire(&mut self, id: u32) -> Option<Editor> {
        let mut editor = self.editors.remove(&id)?;
        if self.focused == Some(id) {
            self.focused = None;
        }
        let key = (id, editor.generation);
        let Editor {
            reports,
            gained,
            value,
            selection,
            renewed,
            ..
        } = &mut editor;
        let now = || (value.clone(), *selection, std::mem::take(gained));
        let reports = reports.take(now).into_iter().filter(|_| !*renewed);
        (self.retired).extend(reports.map(|report| (key, report.map(Some))));
        let gone = Report {
            order: composing::next(),
            state: None,
            composing: false,
            began: false,
        };
        self.retired.push((key, gone));
        Some(editor)
    }

    /// Retire every editor, whose textures belong to a device no longer
    /// drawn with.
    fn retire_all(&mut self) {
        let ids: Vec<u32> = self.editors.keys().copied().collect();
        for id in ids {
            self.retire(id);
        }
    }
}

thread_local! {
    static FIELDS: RefCell<Fields> = RefCell::new(Fields::default());
    /// An end of composition that arrived while the fields were held.
    static ENDED: Cell<bool> = const { Cell::new(false) };
    /// How many reports had been made when [`take_edits`] last read them
    /// (`composing::made`).
    static READ: Cell<u64> = const { Cell::new(0) };
}

pub fn enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("EXACT_INK_RICHEDIT").as_deref() == Ok("1"))
}

pub fn clear() {
    if !enabled() {
        return;
    }
    FIELDS.with(|fields| *fields.borrow_mut() = Fields::default());
}

pub fn begin() {
    if !enabled() {
        return;
    }
    FIELDS.with(|f| {
        for editor in f.borrow_mut().editors.values_mut() {
            editor.seen = false;
        }
    });
}
pub fn end(device: &mut D3d11) -> Result<()> {
    if !enabled() {
        return Ok(());
    }
    FIELDS.with(|f| {
        let mut f = f.borrow_mut();
        // Texture IDs belong to one device. A replacement with no eligible
        // field has not adopted these editors; their owner releases its map.
        if f.device.as_ref() != Some(&device.device) {
            f.retire_all();
            let retired = std::mem::take(&mut f.retired);
            *f = Fields {
                retired,
                ..Default::default()
            };
            return Ok(());
        }
        let dead: Vec<_> = f
            .editors
            .iter()
            .filter_map(|(&id, e)| (!e.seen).then_some(id))
            .collect();
        for id in dead {
            let editor = f.retire(id).unwrap();
            device.retire_texture(editor.edit.texture())?;
        }
        Ok(())
    })
}

/// A refusal leaves the ordinary painted field in place.
pub fn paint(device: &mut D3d11, window: Window, field: &Field<'_>) -> Result<Option<TextureId>> {
    if !enabled() || field.rect[2] <= 0. || field.rect[3] <= 0. {
        return Ok(None);
    }
    FIELDS.with(|fields| {
        let mut fields = fields.borrow_mut();
        if fields.device.as_ref() != Some(&device.device) {
            fields.retire_all();
            let retired = std::mem::take(&mut fields.retired);
            *fields = Fields {
                device: Some(device.device.clone()),
                retired,
                ..Default::default()
            };
        }
        fields.window = Some(window.clone());
        let size = [field.rect[2].ceil() as u32, field.rect[3].ceil() as u32];
        if (fields.editors.get(&field.id))
            .is_some_and(|e| e.generation != field.generation || e.renewed)
        {
            let old = fields.retire(field.id).unwrap();
            device.retire_texture(old.edit.texture())?;
        }
        if let std::collections::btree_map::Entry::Vacant(entry) = fields.editors.entry(field.id) {
            let edit = RichEdit::new(device, window, size)?;
            if std::env::var_os("EXACT_AGENT_WINDOW_READY").is_some() {
                eprintln!(
                    "exact-windows: RichEdit field {} generation {}",
                    field.id, field.generation
                );
            }
            edit.message(WM_KILLFOCUS, 0, 0)?;
            entry.insert(Editor {
                edit,
                generation: field.generation,
                rect: field.rect,
                focused: false,
                reports: Default::default(),
                gained: false,
                seen: true,
                renewed: false,
                value: String::new(),
                selection: [0, 0],
            });
        }
        if field.focused {
            fields.focused = Some(field.id);
        } else if fields.focused == Some(field.id) {
            fields.focused = None;
        }
        let editor = fields.editors.get_mut(&field.id).unwrap();
        editor.seen = true;
        editor.rect = field.rect;
        editor.edit.resize(device, size)?;
        editor.edit.name(field.placeholder)?;
        editor.edit.selection_colors(field.selection_colors)?;
        editor.edit.configure(
            [field.rect[0].round() as i32, field.rect[1].round() as i32],
            field.size,
            field.color,
            field.multiline,
            field.readonly,
        )?;
        // What the editor holds is its own until the presenter has read it.
        let unread = editor.reports.unread();
        // It composes only while its field holds the focus and takes edits:
        // one that loses the focus composes no more, and an end that arrives
        // inside is its own; one whose field was made read-only as it
        // composed loses the focus and takes it back. The presenter ended
        // that composition, or refuses it, so the field's text is told back
        // at once.
        if editor.focused && (!field.focused || field.readonly && editor.reports.composing()) {
            editor.edit.message(WM_KILLFOCUS, 0, 0)?;
            editor.focused = false;
            ENDED.take();
            editor.compose(false);
        }
        if !editor.reports.composing() && !unread {
            if editor.value != field.value {
                editor.edit.set_text(field.value)?;
                field.value.clone_into(&mut editor.value);
            }
            if editor.selection != field.selection {
                editor.edit.select(field.selection)?;
                editor.selection = field.selection;
            }
        }
        if field.focused && !editor.focused {
            editor.edit.message(WM_SETFOCUS, 0, 0)?;
            editor.focused = true;
        }
        editor.edit.draw(device).map(Some)
    })
}

pub fn caret(id: u32) -> Option<[f32; 4]> {
    if !enabled() {
        return None;
    }
    FIELDS.with(|fields| {
        let fields = fields.borrow();
        let editor = fields.editors.get(&id)?;
        let [x, y, w, h] = editor.edit.caret()?;
        Some([
            editor.rect[0] + x as f32,
            editor.rect[1] + y as f32,
            w as f32,
            h as f32,
        ])
    })
}

/// Every editor's reports since the last call, in the order the window made
/// them: each composition's end, then its state where it changed; a retired
/// editor's end with its retirement.
pub fn take_edits() -> Vec<Edit> {
    FIELDS.with(|fields| {
        let mut fields = fields.borrow_mut();
        let fields = &mut *fields;
        // An end that arrived while the hook held the fields.
        let ended = ENDED.take();
        let live = fields.editors.iter_mut().map(|(&id, e)| {
            if ended {
                e.compose(false);
            }
            let Editor {
                reports,
                gained,
                value,
                selection,
                generation,
                renewed,
                ..
            } = e;
            let now = || (value.clone(), *selection, std::mem::take(gained));
            // A renewed field's editor holds the last item's text.
            let reports = reports.take(now).into_iter().filter(|_| !*renewed);
            (
                (id, *generation),
                reports.map(|report| report.map(Some)).collect(),
            )
        });
        let retired = (fields.retired.drain(..)).map(|(key, report)| (key, vec![report]));
        let edits = (composing::in_order(live.chain(retired).collect::<Vec<_>>()).into_iter())
            .map(|((id, generation), report)| {
                let retired = report.state.is_none();
                let (value, selection, focus_gained) = report.state.unwrap_or_default();
                Edit {
                    id,
                    generation,
                    value,
                    selection,
                    focus_gained,
                    composing: report.composing,
                    began: report.began,
                    retired,
                }
            })
            .collect();
        READ.set(composing::made());
        edits
    })
}

/// Whether an editor made a report [`take_edits`] has not read, or an end
/// arrived that it will report: the window reads them before the next event
/// it delivers, which follows them.
pub fn unread() -> bool {
    enabled() && (READ.get() != composing::made() || ENDED.get())
}

/// Field `id` was renewed (LLP 1078: its list row rebound to another item):
/// what its editor holds is the last item's, so its next paint replaces it.
pub fn renew(id: u32) {
    if !enabled() {
        return;
    }
    FIELDS.with(|fields| {
        if let Some(editor) = fields.borrow_mut().editors.get_mut(&id) {
            editor.renewed = true;
        }
    });
}

/// Whether an editor holds so many composition ends that the presenter must
/// read them before the next message (`Reports::backlogged`). False while
/// the hook holds the fields, where nothing can read them.
pub fn backlogged() -> bool {
    enabled()
        && FIELDS.with(|fields| {
            (fields.try_borrow())
                .is_ok_and(|fields| fields.editors.values().any(|e| e.reports.backlogged()))
        })
}

pub fn identity(id: u32) -> Option<u32> {
    FIELDS.with(|f| f.borrow().editors.get(&id).map(|e| e.generation))
}
pub fn provider(
    id: u32,
    site: &windows::Win32::UI::Accessibility::IRawElementProviderWindowlessSite,
) -> Result<windows::Win32::UI::Accessibility::IRawElementProviderSimple> {
    FIELDS.with(|f| {
        f.borrow()
            .editors
            .get(&id)
            .ok_or_else(|| Error::Invalid("field retired".into()))?
            .edit
            .provider(site)
    })
}

pub fn focused() -> bool {
    FIELDS.with(|f| f.borrow().focused.is_some())
}

pub fn message_hook() -> impl Fn(*const std::ffi::c_void) -> bool {
    message
}

/// Called by the carrier's message hook before winit translates an editor key.
/// The pointer is borrowed only during this call, as winit's hook requires.
fn message(raw: *const std::ffi::c_void) -> bool {
    if !enabled() {
        return false;
    }
    // SAFETY: the carrier passes the live MSG from EventLoopBuilder::with_msg_hook.
    let Some(message) = (unsafe { raw.cast::<MSG>().as_ref() }) else {
        return false;
    };
    FIELDS.with(|fields| {
        // Synchronous IME messages can nest a callback. The document callbacks
        // record changes only; a nested pump must not take a second mutable borrow.
        let Ok(mut fields) = fields.try_borrow_mut() else {
            if message.message == composing::END {
                ENDED.set(true);
            }
            return false;
        };
        if ENDED.take() {
            for editor in fields.editors.values_mut() {
                editor.compose(false);
            }
        }
        if fields
            .window
            .as_ref()
            .is_none_or(|w| w.hwnd != message.hwnd)
        {
            return false;
        }
        let kind = message.message;
        let mouse = matches!(
            kind,
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP | WM_MOUSEMOVE
        );
        let point = [
            (message.lParam.0 as i16) as f32,
            ((message.lParam.0 >> 16) as i16) as f32,
        ];
        if matches!(kind, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
            let hit = fields.editors.iter().find_map(|(&id, e)| {
                let [x, y, w, h] = e.rect;
                (point[0] >= x && point[0] < x + w && point[1] >= y && point[1] < y + h)
                    .then_some(id)
            });
            if fields.focused != hit {
                if let Some(old) = fields.focused.and_then(|id| fields.editors.get_mut(&id)) {
                    let _ = old.edit.message(WM_KILLFOCUS, 0, 0);
                    old.focused = false;
                    old.reports.change();
                    // It composes no more, and an end that arrived inside is
                    // its own, not the next editor's.
                    ENDED.take();
                    old.compose(false);
                }
                fields.focused = hit;
                if let Some(new) = hit.and_then(|id| fields.editors.get_mut(&id)) {
                    let _ = new.edit.message(WM_SETFOCUS, 0, 0);
                    new.focused = true;
                    new.gained = true;
                    new.reports.change();
                }
            }
        }
        let Some(id) = fields.focused else {
            return false;
        };
        let editor = fields.editors.get_mut(&id).unwrap();
        let ime = matches!(
            kind,
            WM_IME_STARTCOMPOSITION
                | WM_IME_COMPOSITION
                | WM_IME_ENDCOMPOSITION
                | WM_IME_CHAR
                | WM_IME_REQUEST
                | WM_IME_NOTIFY
                | WM_IME_SETCONTEXT
                | WM_IME_CONTROL
                | WM_IME_SELECT
                | WM_IME_KEYDOWN
                | WM_IME_KEYUP
        );
        let keyboard = matches!(
            kind,
            WM_KEYDOWN | WM_KEYUP | WM_CHAR | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR
        );
        if !mouse && !ime && !keyboard {
            return false;
        }
        if keyboard && !editor.reports.composing() && matches!(message.wParam.0, 9 | 13) {
            return false;
        }
        if mouse && kind == WM_MOUSEMOVE && message.wParam.0 & 1 == 0 {
            return false;
        }
        let lparam = if mouse {
            let x = (point[0] - editor.rect[0]).round() as i16;
            let y = (point[1] - editor.rect[1]).round() as i16;
            (x as u16 as isize) | ((y as u16 as isize) << 16)
        } else {
            message.lParam.0
        };
        let confirming = editor.reports.composing() && keyboard && message.wParam.0 == 13;
        let dispatched = editor.edit.dispatch(kind, message.wParam.0, lparam);
        let was = editor.reports.composing();
        for now in composing::after(was, kind, dispatched.is_ok(), ENDED.take()) {
            editor.compose(now);
        }
        let handled = match dispatched {
            Ok(handled) => handled,
            Err(error) => {
                eprintln!("exact-windows: RichEdit input: {error}");
                return false;
            }
        };
        // An end has read what the editor holds, and a message after it
        // that changes nothing (a notification, a key's release) reports
        // nothing more.
        editor.read();
        if handled && matches!(kind, WM_KEYDOWN | WM_SYSKEYDOWN) {
            unsafe {
                let _ = TranslateMessage(message);
            }
        }
        handled || confirming
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Stage 1w field lifecycle; Windows desktop, isolated process"]
    fn field_retirement_and_window_teardown() {
        std::env::set_var("EXACT_INK_RICHEDIT", "1");
        let window = Window::fixture([400, 100]).unwrap();
        let hwnd = window.hwnd;
        let mut owner = D3d11::new().unwrap();
        let field = Field {
            id: 1,
            generation: 0,
            rect: [0., 0., 200., 40.],
            size: 16.,
            color: [0, 0, 0, 255],
            selection_colors: None,
            value: "retained",
            placeholder: "",
            selection: [0, 0],
            focused: false,
            multiline: false,
            readonly: false,
        };
        let id = paint(&mut owner, window.clone(), &field).unwrap().unwrap();
        begin();
        end(&mut owner).unwrap();
        assert!(!owner.textures.contains_key(&id));
        assert_eq!(owner.retired.len(), 1);

        paint(&mut owner, window.clone(), &field).unwrap().unwrap();
        let mut replacement = D3d11::new().unwrap();
        let target = replacement.create_target(2, 2).unwrap();
        begin();
        end(&mut replacement).unwrap();
        assert!(replacement.textures.contains_key(&target));
        assert!(FIELDS.with(|f| f.borrow().editors.is_empty()));

        paint(&mut replacement, window.clone(), &field)
            .unwrap()
            .unwrap();
        drop(window);
        assert!(unsafe { IsWindow(Some(hwnd)) }.as_bool());
        clear();
        assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
    }
}
