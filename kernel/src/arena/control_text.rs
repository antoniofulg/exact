//! The inheritance boundary of a platform field or button. @ref LLP 1104 D4.
use super::*;
use crate::{Appearance, ControlFont, FieldKind};

/// A font's face: the rows that choose its family, size, weight, slant, width
/// and axes. It stops whole at a native control (LLP 1104 D4) and at a
/// readout a bar hosts (LLP 1141.004 D3). A font feature row
/// (`font-variant-numeric`, `font-variant-ligatures`, `font-feature-settings`)
/// is not among them: it applies in whatever face the text is drawn
/// (LLP 1019 D13).
pub(crate) fn face_rows() -> StyleMask {
    let mut rows = StyleMask::EMPTY;
    for id in [
        StyleId::FontFamily,
        StyleId::FontSize,
        StyleId::FontWeight,
        StyleId::FontStyle,
        StyleId::FontStretch,
        StyleId::FontVariationSettings,
        StyleId::FontOpticalSizing,
    ] {
        rows.set(id);
    }
    rows
}

/// Contract has no word-spacing row. All its other UA typography rows stop.
pub(crate) fn stopped_rows() -> StyleMask {
    let mut rows = face_rows();
    for id in [
        StyleId::LineHeight,
        StyleId::LetterSpacing,
        StyleId::TextTransform,
        StyleId::TextIndent,
        StyleId::TextShadow,
        StyleId::TextAlign,
        StyleId::TextColor,
    ] {
        rows.set(id);
    }
    rows
}

pub(super) fn start_rows() -> StyleMask {
    stopped_rows()
        .union(StyleMask::of(StyleId::WhiteSpace))
        .union(StyleMask::of(StyleId::FontVariantLigatures))
        .union(StyleMask::of(StyleId::FontVariantNumeric))
}

fn starting_style(font: &ControlFont) -> StyleProps {
    let mut s = StyleProps::default();
    s.font_family = font.family_id;
    s.font_size = font.size;
    s.font_weight = font.weight;
    s.font_style = font.style;
    s.text_color =
        crate::ColorValue::Role(crate::style::roles::role("FieldText").expect("schema role"));
    // Mark even initial-valued resets: hosts must receive the boundary rather
    // than inherit the ancestor's authored row in their presentation tree.
    s.mask = stopped_rows();
    s
}

// The web reset inherits font/spacing/colour, but all: revert restores these
// four UA rows. This boundary also applies before any environment update.
static WEB_START: std::sync::LazyLock<StyleProps> = std::sync::LazyLock::new(|| {
    let mut start = StyleProps::default();
    for row in [
        StyleId::TextAlign,
        StyleId::TextIndent,
        StyleId::TextShadow,
        StyleId::TextTransform,
    ] {
        start.mask.set(row);
    }
    start
});

static WEB_BUTTON_START: std::sync::LazyLock<StyleProps> = std::sync::LazyLock::new(|| {
    let mut start = WEB_START.clone();
    start.text_align = crate::TextAlign::Center;
    start.white_space = crate::WhiteSpace::Normal;
    start.mask.set(StyleId::WhiteSpace);
    start
});

// A projection's face is still read as painted (LLP 1069.011.000 D1).
// Existing native tabs inherit a title transform from their tablist; do not
// silently change that projection while adding UIButton's typography reset.
fn projected(mut style: StyleProps) -> StyleProps {
    let mut transform = StyleMask::EMPTY;
    transform.set(StyleId::TextTransform);
    style.mask = style.mask.minus(transform);
    style
}
static WEB_PROJECTED_BUTTON_START: std::sync::LazyLock<StyleProps> =
    std::sync::LazyLock::new(|| projected(WEB_BUTTON_START.clone()));

/// The neutral look's sheet says more on a platform field or button than the
/// reset does (LLP 1115.000 D4 part B; `host/web/neutral.css`), and what it
/// says stops at the control as the reset's rows do: a field's text sits on a
/// line of the look's height (1.25 of its size, so a field is 36 px in every
/// engine) and a button's title on its font's own line, as UIKit lays out a
/// label (the button's minimum height keeps it 36 px for the system font), a
/// field's ink is the design's `FieldText` whatever the page's `color` (LLP
/// 1115 D4, LLP 1121 D9: the label's where the design doesn't override it;
/// motion and press start from it, as the field paints it), and a button's
/// title is the look's weight. Each number is a row of the schema's
/// `metrics`, so a kernel that lays the control out (a host that paints its
/// own, D17) sizes the box the page draws. `[field, button, projected]`.
static NEUTRAL_STARTS: std::sync::LazyLock<[StyleProps; 3]> = std::sync::LazyLock::new(|| {
    use crate::generated::{metric, MetricValue, METRICS};
    let number = |index: usize| match METRICS[index].neutral() {
        MetricValue::Number(n) => n as f32,
        _ => unreachable!("the neutral look has this row"),
    };
    let mut field = WEB_START.clone();
    field.line_height = crate::LineHeight::Number(f64::from(number(metric::CONTROL_LINE_HEIGHT)));
    field.mask.set(StyleId::LineHeight);
    field.text_color =
        crate::ColorValue::Role(crate::style::roles::role("FieldText").expect("schema role"));
    field.mask.set(StyleId::TextColor);
    let titled = |start: &StyleProps| {
        let mut start = start.clone();
        start.line_height = crate::LineHeight::Normal;
        start.mask.set(StyleId::LineHeight);
        // The web's button reset sets font-variant: normal.
        start.mask.set(StyleId::FontVariantLigatures);
        start.mask.set(StyleId::FontVariantNumeric);
        start.font_weight = number(metric::CONTROL_WEIGHT) as u16;
        start.mask.set(StyleId::FontWeight);
        start
    };
    [
        field,
        titled(&WEB_BUTTON_START),
        titled(&WEB_PROJECTED_BUTTON_START),
    ]
});

/// Starting styles derived from the host's `ControlTextStyles` and per-size
/// button/field fonts (LLP 1104 D4; LLP 1069.011.001 D8).
#[derive(Debug, Clone)]
pub(crate) struct ControlStyleStarts {
    pub(crate) field_default: StyleProps,
    pub(crate) field: [StyleProps; 4],
    pub(crate) textarea: StyleProps,
    pub(crate) button: [StyleProps; 4],
    pub(crate) projected_button: [StyleProps; 4],
    /// Non-button native controls on hosts that supply `field_fonts` and size
    /// controls by `-exact-control-size` (macOS AppKit and Material/Android).
    /// Sets only `FontSize` so other inherited rows remain untouched.
    pub(crate) control: [StyleProps; 4],
}

impl ControlStyleStarts {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &StyleProps> {
        std::iter::once(&self.field_default)
            .chain(self.field.iter())
            .chain(std::iter::once(&self.textarea))
            .chain(self.button.iter())
            .chain(self.projected_button.iter())
            .chain(self.control.iter())
    }

    pub(crate) fn colors(&self, m: &mut crate::style::wide::WideMark) {
        use crate::style::wide::Colors;
        for style in self.iter() {
            style.colors(m);
        }
    }
}

/// Neutral look starting styles for sized native single-line fields and
/// non-button controls, built lazily for the committed root font size.
#[derive(Debug, Clone)]
pub(crate) struct NeutralSizedStyles {
    pub(crate) field: [StyleProps; 4],
    pub(crate) control: [StyleProps; 4],
}

impl NeutralSizedStyles {
    fn for_root(root: f32) -> Self {
        debug_assert!(root.is_finite() && root > 0.0);
        let sizes = CONTROL_SIZES;
        let field = sizes.map(|size| {
            let mut style = NEUTRAL_STARTS[0].clone();
            style.font_size = crate::control::neutral_font_rem(size) * root;
            style.mask.set(StyleId::FontSize);
            style
        });
        let control = sizes.map(|size| {
            let mut style = StyleProps::default();
            style.font_size = crate::control::neutral_font_rem(size) * root;
            style.mask.set(StyleId::FontSize);
            style
        });
        Self { field, control }
    }
}

const CONTROL_SIZES: [crate::ControlSize; 4] = [
    crate::ControlSize::Mini,
    crate::ControlSize::Small,
    crate::ControlSize::Medium,
    crate::ControlSize::Large,
];

impl NodeArena {
    /// Native text controls have exactly this predicate (LLP 1104 D1). A
    /// `textfield` is the platform's field too, without a number field's
    /// stepper (LLP 1116.007 D4); only `none` is the author's box.
    pub fn is_native_text_control(&self, slot: u32) -> bool {
        self.node_type(slot) == NodeType::TextInput
            && self.style(slot).appearance != Appearance::None
    }

    /// Native single-line text input (excludes `textarea`).
    pub(crate) fn is_native_single_line_field(&self, slot: u32) -> bool {
        self.is_native_text_control(slot)
            && FieldKind::from_props(self.props(slot)) != FieldKind::Textarea
    }

    /// Non-button, non-progress native `Control` that honours
    /// `-exact-control-size` (`select`, `checkbox`, `switch`, `radio`,
    /// `range`, `date`, `time`, `datetime-local`, `file`).
    pub(crate) fn is_native_sized_control(&self, slot: u32) -> bool {
        self.node_type(slot) == NodeType::Control
            && self.style(slot).appearance != Appearance::None
            && matches!(
                crate::ControlKind::of(self.node_type(slot), self.props(slot)),
                Some(
                    crate::ControlKind::Select
                        | crate::ControlKind::Checkbox
                        | crate::ControlKind::Switch
                        | crate::ControlKind::Radio
                        | crate::ControlKind::Range
                        | crate::ControlKind::Date
                        | crate::ControlKind::Time
                        | crate::ControlKind::DateTimeLocal
                        | crate::ControlKind::File
                )
            )
    }

    /// Whether `slot` reads the neutral look's `-exact-control-size` font
    /// start, which follows the committed root font size (`rem`).
    pub(crate) fn neutral_sized_control(&self, slot: u32) -> bool {
        self.control_styles.is_none()
            && crate::style::metrics::column() == crate::style::metrics::Column::Neutral
            && self.style(slot).mask.has(StyleId::ControlSize)
            && (self.is_native_single_line_field(slot) || self.is_native_sized_control(slot))
    }

    /// Whether a non-button native `Control` takes its computed `font-size`
    /// from `env.field_fonts` (hosts with per-size control fonts such as macOS
    /// AppKit and Material/Android; iOS keeps UIKit's stand-in sizing and
    /// Neutral uses root-relative `rem` sizing).
    fn uses_host_control_size_font(&self, slot: u32) -> bool {
        self.env.field_fonts.is_some()
            && !matches!(
                crate::style::metrics::column(),
                crate::style::metrics::Column::Ios | crate::style::metrics::Column::Neutral
            )
            && self.style(slot).mask.has(StyleId::ControlSize)
            && self.is_native_sized_control(slot)
    }

    /// Authored `-exact-control-size` beats an implied (unwritten) `font-size`
    /// such as a grouped-list row's body font, while an authored `font-size`
    /// still wins.
    pub(crate) fn control_size_overrides_implied_font(&self, slot: u32) -> bool {
        let own = self.style(slot);
        own.written.has(StyleId::ControlSize)
            && own.mask.has(StyleId::ControlSize)
            && !own.written.has(StyleId::FontSize)
            && self
                .control_text_start(slot)
                .is_some_and(|start| start.mask.has(StyleId::FontSize))
    }

    fn neutral_sized_styles(&self) -> &NeutralSizedStyles {
        self.neutral_sized_styles
            .get_or_init(|| Rc::new(NeutralSizedStyles::for_root(self.document_style.font_size)))
    }

    pub(crate) fn refresh_control_styles(&mut self) {
        self.neutral_sized_styles = Default::default();
        self.control_styles = self.env.control_text_styles.as_ref().map(|styles| {
            let field_default = starting_style(&styles.field);
            let field = CONTROL_SIZES
                .map(|size| starting_style(styles.field_font(size, self.env.field_fonts.as_ref())));
            let textarea = starting_style(&styles.textarea);
            let button = CONTROL_SIZES.map(|size| {
                let mut button =
                    starting_style(styles.button_font(size, self.env.button_fonts.as_ref()));
                button.text_align = crate::TextAlign::Center;
                button.mask.set(StyleId::WhiteSpace);
                button.text_color = crate::ColorValue::Role(
                    crate::style::roles::role("ButtonText").expect("schema role"),
                );
                button
            });
            let projected_button = std::array::from_fn(|i| projected(button[i].clone()));
            let control = CONTROL_SIZES.map(|size| {
                let mut style = StyleProps::default();
                style.font_size = styles.field_font(size, self.env.field_fonts.as_ref()).size;
                style.mask.set(StyleId::FontSize);
                style
            });
            Box::new(ControlStyleStarts {
                field_default,
                field,
                textarea,
                button,
                projected_button,
                control,
            })
        });
    }

    pub(crate) fn control_font(&self, slot: u32) -> Option<&ControlFont> {
        let styles = self.env.control_text_styles.as_ref()?;
        if self.is_native_button(slot) {
            return Some(styles.button_font(
                self.style(slot).control_size,
                self.env.button_fonts.as_ref(),
            ));
        }
        if self.is_native_text_control(slot) {
            return Some(
                if FieldKind::from_props(self.props(slot)) == FieldKind::Textarea {
                    &styles.textarea
                } else if self.style(slot).mask.has(StyleId::ControlSize) {
                    styles.field_font(self.style(slot).control_size, self.env.field_fonts.as_ref())
                } else {
                    &styles.field
                },
            );
        }
        if self.uses_host_control_size_font(slot) {
            return Some(
                styles.field_font(self.style(slot).control_size, self.env.field_fonts.as_ref()),
            );
        }
        None
    }

    /// The stopped rows' starting values, with no authored overrides.
    pub(crate) fn control_text_start(&self, slot: u32) -> Option<&StyleProps> {
        if self.is_native_button(slot) {
            let projected = matches!(
                self.props(slot).str(crate::PropId::AccessibilityRole),
                Some("tab" | "menuitem" | "menuitemcheckbox" | "menuitemradio")
            );
            let index = self.control_size_index(slot);
            return Some(match self.control_styles.as_deref() {
                Some(styles) if projected => &styles.projected_button[index],
                Some(styles) => &styles.button[index],
                None if crate::style::metrics::column()
                    == crate::style::metrics::Column::Neutral =>
                {
                    &NEUTRAL_STARTS[if projected { 2 } else { 1 }]
                }
                None if projected => &*WEB_PROJECTED_BUTTON_START,
                None => &*WEB_BUTTON_START,
            });
        }
        if self.is_native_text_control(slot) {
            let textarea = FieldKind::from_props(self.props(slot)) == FieldKind::Textarea;
            let sized = self.style(slot).mask.has(StyleId::ControlSize);
            let index = self.control_size_index(slot);
            return Some(match self.control_styles.as_deref() {
                Some(styles) if textarea => &styles.textarea,
                Some(styles) if sized => &styles.field[index],
                Some(styles) => &styles.field_default,
                None if !textarea && self.neutral_sized_control(slot) => {
                    &self.neutral_sized_styles().field[index]
                }
                None if crate::style::metrics::column()
                    == crate::style::metrics::Column::Neutral =>
                {
                    &NEUTRAL_STARTS[0]
                }
                None => &*WEB_START,
            });
        }
        if self.uses_host_control_size_font(slot) {
            let styles = self.control_styles.as_deref()?;
            return Some(&styles.control[self.control_size_index(slot)]);
        }
        if self.neutral_sized_control(slot) {
            return Some(&self.neutral_sized_styles().control[self.control_size_index(slot)]);
        }
        None
    }

    fn control_size_index(&self, slot: u32) -> usize {
        match self.style(slot).control_size {
            crate::ControlSize::Mini => 0,
            crate::ControlSize::Small => 1,
            crate::ControlSize::Medium => 2,
            crate::ControlSize::Large => 3,
        }
    }

    /// Content box in the field's local frame, including no chrome/padding/border.
    /// None before layout, for hidden nodes, and for bare/non-field nodes.
    pub fn field_content_rect(&self, slot: u32) -> Option<Frame> {
        self.is_native_text_control(slot)
            .then(|| self.field_content.get(&slot).copied())
            .flatten()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{ButtonFonts, ControlTextStyles, FontStyle};

    #[test]
    fn control_mask_matches_web_neutral_and_native_styles() {
        let font = ControlFont {
            family: "system-ui".into(),
            family_id: 1,
            size: 18.0,
            weight: 600,
            style: FontStyle::Normal,
        };
        let mut arena = NodeArena::new();
        arena.set_env(Env {
            control_text_styles: Some(ControlTextStyles {
                field: font.clone(),
                textarea: font.clone(),
                button: font.clone(),
            }),
            button_fonts: Some(ButtonFonts {
                mini: Some(font.clone()),
                small: Some(font.clone()),
                medium: Some(font.clone()),
                large: Some(font),
            }),
            ..Env::default()
        });
        let neutral_sized = NeutralSizedStyles::for_root(crate::style::relative::MEDIUM);
        let built = [
            &*WEB_START,
            &*WEB_BUTTON_START,
            &*WEB_PROJECTED_BUTTON_START,
        ]
        .into_iter()
        .chain(NEUTRAL_STARTS.iter())
        .chain(neutral_sized.field.iter())
        .chain(neutral_sized.control.iter())
        .chain(arena.control_styles.as_ref().unwrap().iter())
        .fold(StyleMask::EMPTY, |mask, style| mask.union(style.mask));
        assert_eq!(
            start_rows().intersect(StyleMask::INHERITED),
            built.intersect(StyleMask::INHERITED),
        );
    }
}
