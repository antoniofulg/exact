//! `aria-keyshortcuts`, the rule every host keeps (the web's input-glue.js,
//! the Apple hosts' `Shortcuts.swift`): a key whose chord a shown button
//! declares presses that button before the focus's `key` handlers
//! hear it — the web's capture listener at the document — and goes no
//! further, its default prevented. A focused world's canvas is such a
//! focus: it never hears the chord. A button bound to a world's action
//! (`action="buy"`) is pressed as the web's assistive click presses it, a
//! down and an up of that action that moves no focus, then its authored
//! `press` if it has one, as the web's click runs both, so a focused world
//! keeps its held keys and a shortcut and the world's own binding of the
//! same chord never both act (LLP 1132 D11). A disabled button still takes
//! its key and presses nothing, as on the web. None behind the frontmost shown
//! `aria-modal` view (gallery F22); never Enter or Space while the focus is
//! a control those keys activate (onboarding F27); a text field keeps its
//! typing, where only a Control or Meta chord, or Escape, is a shortcut.
//! A key that types no Latin letter (Russian, Greek) also takes the chord
//! of the key the US layout puts where it is ([`physical_key`]), as the
//! web's `physicalKey` and the Mac's ASCII-capable layout do.
use super::*;
use exact_runner::KeyModifiers;
use swash::text::{Codepoint as _, Script};

/// The named keys a chord may end in (input-glue's `shortcutKeys`), beside a
/// single character and F1–F35.
const NAMED: [&str; 14] = [
    "Enter",
    "Tab",
    "Escape",
    "Backspace",
    "Delete",
    "Insert",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Home",
    "End",
    "PageUp",
    "PageDown",
];

/// The physical keys beside the letters whose US-layout characters
/// [`physical_key`] answers, and those characters without and with Shift
/// (input-glue's `usCodes`).
const US_CODES: [&str; 21] = [
    "Backquote",
    "Digit1",
    "Digit2",
    "Digit3",
    "Digit4",
    "Digit5",
    "Digit6",
    "Digit7",
    "Digit8",
    "Digit9",
    "Digit0",
    "Minus",
    "Equal",
    "BracketLeft",
    "BracketRight",
    "Backslash",
    "Semicolon",
    "Quote",
    "Comma",
    "Period",
    "Slash",
];
const US_PLAIN: [&str; 21] = [
    "`", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=", "[", "]", "\\", ";", "'", ",",
    ".", "/",
];
const US_SHIFTED: [&str; 21] = [
    "~", "!", "@", "#", "$", "%", "^", "&", "*", "(", ")", "_", "+", "{", "}", "|", ":", "\"", "<",
    ">", "?",
];
const LETTERS: [&str; 26] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
    "t", "u", "v", "w", "x", "y", "z",
];

/// Physical-key fallback candidates for `name` at `code` with `held`:
/// - `Shift+Digit0..9`: matches `"0".."9"` on `Digit0..Digit9` when Shift is held.
/// - Option/Alt chords outside text fields and `Meta+Alt+*` (when Option yields
///   `"Dead"` or a non-ASCII char, never under Windows/Linux `AltGr`).
/// - Non-Latin, non-Alt characters (`с` on `KeyC`, Greek, Korean `ㅠ` on `KeyB`);
///   Latin letters stay logical so `Control+Z` never double-fires on QWERTZ/AZERTY.
pub(crate) fn physical_keys(
    name: &str,
    code: &str,
    held: KeyModifiers,
    editing: bool,
    alt_graph: bool,
) -> [Option<&'static str>; 2] {
    const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    let mut out = [None, None];
    if held.shift {
        if let Some(&[digit]) = code.strip_prefix("Digit").map(str::as_bytes) {
            if digit.is_ascii_digit() {
                out[0] = Some(DIGITS[usize::from(digit - b'0')]);
            }
        }
    }
    let single_char = {
        let mut chars = name.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Some(c),
            _ => None,
        }
    };
    let single_non_ascii = single_char.is_some_and(|c| !c.is_ascii());
    let option_fallback =
        held.alt && !alt_graph && (!editing || held.meta) && (name == "Dead" || single_non_ascii);
    let non_latin =
        !held.alt && single_char.is_some_and(|c| !c.is_ascii() && c.script() != Script::Latin);
    if option_fallback || non_latin {
        if let Some(&[letter]) = code.strip_prefix("Key").map(str::as_bytes) {
            if letter.is_ascii_uppercase() {
                out[1] = Some(LETTERS[usize::from(letter - b'A')]);
            }
        } else if option_fallback {
            if let Some(&[digit]) = code.strip_prefix("Digit").map(str::as_bytes) {
                if digit.is_ascii_digit() {
                    out[1] = Some(DIGITS[usize::from(digit - b'0')]);
                }
            } else if let Some(at) = US_CODES.iter().position(|&c| c == code) {
                out[1] = Some(if held.shift {
                    US_SHIFTED[at]
                } else {
                    US_PLAIN[at]
                });
            }
        } else if let Some(at) = US_CODES.iter().position(|&c| c == code) {
            out[1] = Some(if held.shift {
                US_SHIFTED[at]
            } else {
                US_PLAIN[at]
            });
        }
    }
    out
}

/// Non-Latin physical fallback (without Alt), shared with editing chords (`chord_key`).
pub(crate) fn physical_key(name: &str, code: &str, held: KeyModifiers) -> Option<&'static str> {
    if held.alt {
        return None;
    }
    physical_keys(name, code, held, false, false)[1]
}

/// Whether one chord as ARIA spells it (`Meta+Shift+K`, `Control+Plus`,
/// `Meta++`, `F13`) is the key `name` (`KeyboardEvent.key`) with exactly the
/// modifiers `held`: the key compared without case, as input-glue does.
pub(crate) fn chord_matches(chord: &str, name: &str, held: KeyModifiers) -> bool {
    let Some(chord) = exact_plan::shortcut::resolve(chord, "Control") else {
        return false;
    };
    let chord = chord.as_ref();
    let mut parts: Vec<&str> = chord.split('+').collect();
    let key = if chord == "+" {
        parts.clear();
        "Plus"
    } else if parts.len() >= 3 && parts[parts.len() - 2..].iter().all(|p| p.is_empty()) {
        parts.truncate(parts.len() - 2);
        "Plus"
    } else {
        parts.pop().unwrap_or("")
    };
    let key = match key {
        "Plus" => "+",
        "Space" => " ",
        k => k,
    };
    let function = key
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=35).contains(&n) && key == format!("F{n}"));
    if key.chars().count() != 1 && !NAMED.contains(&key) && !function {
        return false;
    }
    if !parts
        .iter()
        .all(|p| matches!(*p, "Meta" | "Control" | "Alt" | "Shift"))
    {
        return false;
    }
    let has = |m: &str| parts.contains(&m);
    has("Meta") == held.meta
        && has("Control") == held.ctrl
        && has("Alt") == held.alt
        && has("Shift") == held.shift
        && key.to_lowercase() == name.to_lowercase()
}

impl<D: DataSource> Presenter<D> {
    /// The button whose declared chord takes the key `name`, or the one
    /// [`physical_key`] names at `code`, with the modifiers held now, pressed
    /// (a repeat is not a press): true when one took it, and the key goes no
    /// further.
    pub(crate) fn shortcut(&mut self, name: &str, code: &str, repeat: bool, now_ms: f64) -> bool {
        let held = self.modifiers();
        let menu_takes_key = self.live_painted_menu().is_some()
            && (matches!(name, "Escape" | "Tab" | "Enter" | " ")
                || self.back_key(name)
                || !(held.ctrl || held.meta));
        if self.shape_surface_open()
            || menu_takes_key
            || self.composing_field().is_some()
            || self.hosted_composing()
        {
            return false;
        }
        let kernel = self.host.kernel();
        let focus = self.focus.and_then(|id| kernel.node(id));
        let editing = std::iter::successors(focus, |n| n.parent.and_then(|id| kernel.node(id)))
            .any(|n| {
                (n.node_type == NodeType::TextInput && n.props.semantic_element().is_none())
                    || matches!(
                        n.props.str(PropId::AccessibilityRole),
                        Some("textbox" | "searchbox" | "combobox")
                    )
            });
        // Windows/Linux AltGr arrives as Control+Alt without Meta (or AltGraph).
        let alt_graph = name == "AltGraph" || (held.ctrl && held.alt && !held.meta);
        if editing && name != "Escape" && (alt_graph || (!held.meta && !held.ctrl)) {
            return false;
        }
        if !held.meta
            && !held.ctrl
            && !held.alt
            && matches!(
                name,
                "ArrowUp"
                    | "ArrowDown"
                    | "ArrowLeft"
                    | "ArrowRight"
                    | "Home"
                    | "End"
                    | "PageUp"
                    | "PageDown"
            )
        {
            let on_arrow_control =
                std::iter::successors(focus, |n| n.parent.and_then(|id| kernel.node(id))).any(
                    |n| {
                        matches!(
                            exact_kernel::ControlKind::of(n.node_type, n.props),
                            Some(
                                exact_kernel::ControlKind::Range
                                    | exact_kernel::ControlKind::Radio
                                    | exact_kernel::ControlKind::Select
                            )
                        ) || matches!(
                            n.props.str(PropId::AccessibilityRole),
                            Some(
                                "slider"
                                    | "spinbutton"
                                    | "radio"
                                    | "tab"
                                    | "menuitem"
                                    | "menuitemcheckbox"
                                    | "menuitemradio"
                                    | "option"
                                    | "treeitem"
                            )
                        )
                    },
                );
            if on_arrow_control {
                return false;
            }
        }
        let declared = self.shortcut_buttons(name, code);
        // Shown: a box, not hidden or inert by its route or an ancestor.
        let Some(button) = declared.into_iter().find(|&id| {
            self.host.route_visibility(id) == (false, false)
                && !self.host.flying(id)
                && self.box_of(id).is_some()
        }) else {
            return false;
        };
        let disabled = self
            .host
            .kernel()
            .node(button)
            .is_none_or(|n| n.props.bool(PropId::Disabled) == Some(true));
        if !repeat && !disabled {
            self.press_shortcut(button, now_ms);
        }
        true
    }

    /// The buttons that declare a chord taking `name` or a physical fallback
    /// at `code`, ordered by topmost open layer then tree order: within the
    /// frontmost shown `aria-modal` view and active modal dialog, letting an
    /// open `popover="auto"` light-dismiss before behind-popover Escape buttons.
    pub(super) fn shortcut_buttons(&mut self, name: &str, code: &str) -> Vec<ViewId> {
        let held = self.modifiers();
        let kernel = self.host.kernel();
        let focus = self.focus.and_then(|id| kernel.node(id));
        let editing = std::iter::successors(focus, |n| n.parent.and_then(|id| kernel.node(id)))
            .any(|n| {
                (n.node_type == NodeType::TextInput && n.props.semantic_element().is_none())
                    || matches!(
                        n.props.str(PropId::AccessibilityRole),
                        Some("textbox" | "searchbox" | "combobox")
                    )
            });
        let alt_graph = name == "AltGraph" || (held.ctrl && held.alt && !held.meta);
        let physical = physical_keys(name, code, held, editing, alt_graph);
        let plain = !(held.meta || held.ctrl || held.alt || held.shift);
        let activates = plain
            && matches!(name, "Enter" | " ")
            && self.focus.is_some_and(|id| {
                kernel.node(id).is_some_and(|n| {
                    n.is_button_element()
                        || (n.props.link().is_some()
                            && (n.node_type == NodeType::Pressable || n.is_inline_run()))
                }) || self
                    .host
                    .runner()
                    .handlers_of(id)
                    .contains(&EventKind::Press)
            });
        let preorder = self.host.preorder();
        // The frontmost shown `aria-modal` view: the last in tree order.
        let modal = preorder.iter().rev().copied().find(|&id| {
            kernel
                .node(id)
                .is_some_and(|n| n.props.bool(PropId::AccessibilityModal) == Some(true))
                && self.host.route_visibility(id) == (false, false)
                && self.display.allows(kernel, id)
        });
        let active_modal = self.alerts.iter().rposition(|a| a.modal);
        let in_aria_modal = |id: ViewId| {
            modal.is_none_or(|m| {
                let mut at = Some(id);
                while let Some(n) = at {
                    if n == m {
                        return true;
                    }
                    at = kernel.node(n).and_then(|n| n.parent);
                }
                false
            })
        };
        let active_popovers: Vec<(usize, exact_kernel::NodeKey, bool)> = self
            .alerts
            .iter()
            .enumerate()
            .filter(|(_, a)| !a.modal)
            .filter_map(|(i, a)| {
                let id = kernel.node_by_key(a.key)?.id;
                let within_dialog = active_modal.is_none_or(|mp| {
                    self.open_holds_key(self.alerts[mp].key, id)
                        || (i > mp && self.alert_stack(a) == Some(exact_kernel::PopoverKind::Hint))
                });
                (within_dialog && in_aria_modal(id))
                    .then(|| (i + 1, a.key, !self.manual_popover(a)))
            })
            .collect();
        let auto_floor = if plain && name == "Escape" {
            active_popovers
                .iter()
                .filter(|&&(_, _, auto)| auto)
                .map(|&(rank, _, _)| rank)
                .max()
                .unwrap_or(0)
        } else {
            0
        };
        let mut ranked: Vec<(usize, ViewId)> = preorder
            .into_iter()
            .filter(|&id| self.alert_allows(id))
            .filter(|&id| {
                kernel.node(id).is_some_and(|n| {
                    n.props
                        .str(PropId::AccessibilityKeyShortcuts)
                        .is_some_and(|chords| {
                            chords.split_whitespace().any(|c| {
                                chord_matches(c, name, held)
                                    || physical
                                        .into_iter()
                                        .flatten()
                                        .any(|p| chord_matches(c, p, held))
                            })
                        })
                        && n.is_button_element()
                })
            })
            .filter(|&id| !(activates && self.focus != Some(id)))
            .filter(|&id| in_aria_modal(id))
            .filter_map(|id| {
                let rank = active_popovers
                    .iter()
                    .filter(|&&(_, key, _)| self.open_holds_key(key, id))
                    .map(|&(rank, _, _)| rank)
                    .max()
                    .unwrap_or(0);
                (auto_floor == 0 || rank >= auto_floor).then_some((rank, id))
            })
            .collect();
        ranked.sort_by_key(|&(rank, _)| std::cmp::Reverse(rank));
        ranked.into_iter().map(|(_, id)| id).collect()
    }

    /// `name`, or in a Control or Meta chord the key [`physical_key`] names
    /// at `code`: the key an editing chord is, so Control+C copies on a
    /// Russian layout as it does in Windows' own fields and a browser's.
    pub(super) fn chord_key<'a>(&self, name: &'a str, code: &str) -> &'a str {
        let held = self.modifiers();
        (held.ctrl || held.meta)
            .then(|| physical_key(name, code, held))
            .flatten()
            .unwrap_or(name)
    }

    /// Press `button` as its shortcut does: a control's assistive down and
    /// up, then its authored `press`, as the web's click runs both.
    pub(super) fn press_shortcut(&mut self, button: ViewId, now_ms: f64) {
        self.note_press(button);
        if self.control_target(button) == Some(button) {
            let (x, y, _, _) = self.rect_of(button).unwrap_or_default();
            for phase in ["down", "up"] {
                let contact = crate::surfaces::controls::ASSISTIVE_CONTACT;
                self.control_input(button, phase, x, y, contact, now_ms);
            }
            // Then its authored `press`, as the web's click runs both.
            if self
                .host
                .runner()
                .handlers_of(button)
                .contains(&EventKind::Press)
            {
                self.activate_with(button, now_ms, false);
            }
        } else {
            self.activate_with(button, now_ms, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{chord_matches, physical_key, physical_keys};
    use crate::presenter::{PainterChoice, Presenter};
    use exact_kernel::PropId;
    use exact_runner::KeyModifiers;

    fn held(meta: bool, ctrl: bool, alt: bool, shift: bool) -> KeyModifiers {
        KeyModifiers {
            meta,
            ctrl,
            alt,
            shift,
        }
    }

    #[test]
    fn chords_are_arias_spelling_matched_as_the_web_matches_them() {
        let none = held(false, false, false, false);
        assert!(chord_matches(
            "Control+V",
            "v",
            held(false, true, false, false)
        ));
        assert!(!chord_matches("Control+V", "v", none));
        assert!(!chord_matches(
            "Control+V",
            "v",
            held(false, true, false, true)
        ));
        assert!(chord_matches(
            "Meta++",
            "+",
            held(true, false, false, false)
        ));
        assert!(chord_matches(
            "Control+Plus",
            "+",
            held(false, true, false, false)
        ));
        assert!(chord_matches("+", "+", none));
        assert!(chord_matches("F13", "F13", none));
        assert!(chord_matches("F24", "F24", none));
        assert!(!chord_matches("F36", "F36", none));
        assert!(chord_matches(
            "Shift+ArrowDown",
            "ArrowDown",
            held(false, false, false, true)
        ));
        assert!(chord_matches("Space", " ", none));
        assert!(!chord_matches("Hyper+K", "k", none));
        assert!(!chord_matches("Volume", "Volume", none));
    }

    #[test]
    fn a_key_that_types_no_latin_letter_is_also_its_us_key() {
        let none = held(false, false, false, false);
        let control = held(false, true, false, false);
        let shift = held(false, false, false, true);
        // Russian, Greek and Korean 2-Set letters, with and without Shift.
        assert_eq!(physical_key("с", "KeyC", control), Some("c"));
        assert_eq!(
            physical_key("С", "KeyC", held(false, true, false, true)),
            Some("c")
        );
        assert_eq!(physical_key("ψ", "KeyC", none), Some("c"));
        assert_eq!(physical_key("ㅠ", "KeyB", none), Some("b"));
        // Russian's punctuation keys: Ж and ж where the US layout has : and ;.
        assert_eq!(physical_key("ж", "Semicolon", none), Some(";"));
        assert_eq!(physical_key("Ж", "Semicolon", shift), Some(":"));
        assert_eq!(physical_key("Э", "Quote", shift), Some("\""));
        // A Latin letter is the key wherever it is: AZERTY's a on KeyQ,
        // German's ö on Semicolon, AZERTY's é on Digit2.
        assert_eq!(physical_key("a", "KeyQ", control), None);
        assert_eq!(physical_key("ö", "Semicolon", control), None);
        assert_eq!(physical_key("é", "Digit2", none), None);
        // Alt's characters stay their own, and so do keys off the US rows.
        assert_eq!(
            physical_key("с", "KeyC", held(false, true, true, false)),
            None
        );
        assert_eq!(physical_key("с", "Numpad1", control), None);
        assert_eq!(physical_key("сс", "KeyC", control), None);
        assert_eq!(physical_key("Enter", "Enter", control), None);
    }

    #[test]
    fn physical_keys_handles_shift_digits_and_option_chords_without_breaking_altgr() {
        let shift = held(false, false, false, true);
        let alt = held(false, false, true, false);
        let meta_alt = held(true, false, true, false);
        let ctrl_alt = held(false, true, true, false);
        assert_eq!(
            physical_keys("!", "Digit1", shift, false, false)[0],
            Some("1")
        );
        assert_eq!(
            physical_keys("!", "Digit1", held(false, true, false, true), true, false)[0],
            Some("1")
        );
        // Option/Alt non-ASCII and Dead match outside fields and under Meta+Alt.
        assert_eq!(physical_keys("ç", "KeyC", alt, false, false)[1], Some("c"));
        assert_eq!(
            physical_keys("Dead", "KeyE", alt, false, false)[1],
            Some("e")
        );
        assert_eq!(
            physical_keys("˚", "KeyK", meta_alt, true, false)[1],
            Some("k")
        );
        assert_eq!(physical_keys("ç", "KeyC", alt, true, false)[1], None);
        // Windows/Linux AltGr never triggers Option fallback.
        assert_eq!(physical_keys("€", "KeyE", ctrl_alt, true, true)[1], None);
    }

    #[test]
    fn shortcut_rules_cover_controls_altgr_ime_popovers_and_modal_escape() {
        let plan = contract::compile(
            r#"component App
  state log = ""
  state text = ""
  state slider = 50
  action hit(what: string)
    log = `${log}${what};`
  action edit(v: string)
    text = v
  action slide(v: number)
    slider = v
  action openAuto
    showPopover("auto")
  action openManual
    showPopover("manual")
  action openModal
    showModal("dlg")
  view
    column width=320
      input value=text input=edit testId="field" height=24
      input type="range" value=slider min=0 max=100 input=slide testId="range" height=24
      button "PageK" aria-keyshortcuts="Control+K" press=hit("page-k") testId="page-k" height=20
      button "PageEsc" aria-keyshortcuts="Escape" press=hit("page-esc") testId="page-esc" height=20
      button "ShiftOne" aria-keyshortcuts="Shift+1" press=hit("shift-1") testId="shift-1" height=20
      button "AltC" aria-keyshortcuts="Alt+c" press=hit("alt-c") testId="alt-c" height=20
      button "AltGrC" aria-keyshortcuts="Control+Alt+c" press=hit("altgr-c") testId="altgr-c" height=20
      button "Right" aria-keyshortcuts="ArrowRight" press=hit("arrow-r") testId="arrow-r" height=20
      button "OpenAuto" press=openAuto testId="open-auto" height=20
      button "OpenManual" press=openManual testId="open-manual" height=20
      button "OpenModal" press=openModal testId="open-modal" height=20
      column id="auto" popover="auto" role="dialog" width=120 height=60
        button "AutoK" aria-keyshortcuts="Control+K" press=hit("auto-k") testId="auto-k" height=20
      column id="manual" popover="manual" role="dialog" width=120 height=60
        button "ManualK" aria-keyshortcuts="Control+K" press=hit("manual-k") testId="manual-k" height=20
      dialog id="dlg" width=200 height=80
        button "DlgEsc" aria-keyshortcuts="Escape" press=hit("dlg-esc") testId="dlg-esc" height=20
      text log testId="log" height=20
"#,
        )
        .unwrap();
        let (mut p, boot_error) = Presenter::boot_with_fixture_fonts(
            &plan.encode(),
            (),
            (320.0, 600.0),
            1.0,
            std::path::PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(boot_error.is_none(), "{boot_error:?}");
        p.serve_overlays();
        p.frame();
        let named = |p: &Presenter<()>, id: &str| {
            let k = p.host().kernel();
            k.node_by_key(k.find_by_test_id(id)[0]).unwrap().id
        };
        let log = |p: &Presenter<()>| {
            let k = p.host().kernel();
            let id = k.node_by_key(k.find_by_test_id("log")[0]).unwrap().id;
            k.node(id)
                .unwrap()
                .props
                .str(PropId::Text)
                .unwrap_or("")
                .to_string()
        };
        // Shift+1 via physical Digit1 and Alt+c via non-ASCII ç outside a text field.
        p.hold_modifier("ShiftLeft", true);
        p.key_down_with("!", "Digit1", false, 2.0);
        p.hold_modifier("ShiftLeft", false);
        p.hold_modifier("AltLeft", true);
        p.key_down_with("ç", "KeyC", false, 5.0);
        p.hold_modifier("AltLeft", false);
        assert_eq!(log(&p), "shift-1;alt-c;");

        // Range slider keeps ArrowRight; AltGr (Control+Alt) stays blocked in text field.
        let range = named(&p, "range");
        p.set_focus(Some(range), 6.0);
        p.key_down_with("ArrowRight", "ArrowRight", false, 7.0);
        assert_eq!(log(&p), "shift-1;alt-c;");

        let field = named(&p, "field");
        p.set_focus(Some(field), 7.5);
        p.hold_modifier("ControlLeft", true);
        p.hold_modifier("AltLeft", true);
        p.key_down_with("c", "KeyC", false, 10.0);
        p.hold_modifier("AltLeft", false);
        p.hold_modifier("ControlLeft", false);
        assert_eq!(
            log(&p),
            "shift-1;alt-c;",
            "AltGr stays with focused text field"
        );

        // IME composition blocks shortcuts (including Escape).
        let target = p.ime_target().expect("focused field is an IME target");
        assert!(p.ime_begin(target));
        p.ime_preedit("한", None);
        p.key_down_with("Escape", "Escape", false, 14.0);
        assert_eq!(
            log(&p),
            "shift-1;alt-c;",
            "composition blocks Escape shortcut"
        );
        p.ime_end();

        // Open manual popover: its Control+K beats page; manual alone does not block page Escape.
        let page_k = named(&p, "page-k");
        p.set_focus(Some(page_k), 15.0);
        p.tap(named(&p, "open-manual")).unwrap();
        p.run_commands(|| ());
        p.frame();
        p.hold_modifier("ControlLeft", true);
        p.key_down_with("k", "KeyK", false, 17.0);
        p.hold_modifier("ControlLeft", false);
        p.key_down_with("Escape", "Escape", false, 18.0);
        assert_eq!(log(&p), "shift-1;alt-c;manual-k;page-esc;");

        // Open auto popover above manual: auto's Control+K outranks manual; Escape light-dismisses auto.
        p.tap(named(&p, "open-auto")).unwrap();
        p.run_commands(|| ());
        p.frame();
        p.hold_modifier("ControlLeft", true);
        p.key_down_with("k", "KeyK", false, 20.0);
        p.hold_modifier("ControlLeft", false);
        assert_eq!(log(&p), "shift-1;alt-c;manual-k;page-esc;auto-k;");

        // Escape light-dismisses the open auto popover instead of firing page-esc behind it.
        p.key_down_with("Escape", "Escape", false, 22.0);
        p.frame();
        assert_eq!(log(&p), "shift-1;alt-c;manual-k;page-esc;auto-k;");
        // Now only manual popover remains: Control+K falls back to manual and Escape reaches page-esc.
        p.hold_modifier("ControlLeft", true);
        p.key_down_with("k", "KeyK", false, 22.5);
        p.hold_modifier("ControlLeft", false);
        p.key_down_with("Escape", "Escape", false, 23.0);
        assert_eq!(
            log(&p),
            "shift-1;alt-c;manual-k;page-esc;auto-k;manual-k;page-esc;"
        );

        // Modal dialog: hardware Escape reaches the dialog's Escape shortcut before alert_key closes it.
        p.tap(named(&p, "open-modal")).unwrap();
        p.run_commands(|| ());
        p.frame();
        p.key_down_with("Escape", "Escape", false, 24.0);
        assert_eq!(
            log(&p),
            "shift-1;alt-c;manual-k;page-esc;auto-k;manual-k;page-esc;dlg-esc;"
        );
    }
}
