//! A text control's own text, measured by the host's control where that
//! control sets it with a text engine of its own (LLP 1115.001 D8: on
//! Android a field is the platform's `EditText`): the measurer's
//! `field_text` answers for a text control and only for one, and a host
//! that paints its fields answers nothing and is measured as before.
use exact_kernel::*;
use std::{cell::RefCell, rc::Rc};

type Asked = Rc<RefCell<Vec<(FieldKind, Option<ViewId>, String)>>>;

/// A paragraph is 100 by 20; the host's own field, when it has one, sets a
/// text 64 by 30.
struct Hosts {
    asked: Asked,
    own: bool,
}
impl TextMeasurer for Hosts {
    fn measure(&mut self, _: &TextMeasureRequest<'_>) -> TextMetrics {
        TextMetrics {
            width: 100.0,
            height: 20.0,
            pending: false,
            first_baseline: Some(15.0),
        }
    }
    fn field_text(
        &mut self,
        kind: FieldKind,
        stamp: Option<&ParagraphStamp>,
        request: &TextMeasureRequest<'_>,
    ) -> Option<TextMetrics> {
        let text: String = request.runs.iter().map(|run| &*run.text).collect();
        self.asked
            .borrow_mut()
            .push((kind, stamp.map(ParagraphStamp::view), text));
        self.own.then_some(TextMetrics {
            width: 64.0,
            height: 30.0,
            pending: false,
            first_baseline: Some(22.0),
        })
    }
}

/// A field, a text beside it and a textarea, in a root.
fn tree(own: bool) -> (Kernel, Asked) {
    let asked = Asked::default();
    let mut k = Kernel::new(Box::new(Hosts {
        asked: asked.clone(),
        own,
    }));
    let view = |id, node_type| Op::CreateView { id, node_type };
    let prop = |id, prop, value: &str| Op::SetProp {
        id,
        prop,
        value: PropValue::Str(value.into()),
    };
    k.apply(
        0,
        0,
        &[
            view(1, NodeType::View),
            view(2, NodeType::TextInput),
            view(3, NodeType::Text),
            view(4, NodeType::TextInput),
            prop(3, PropId::Text, "beside"),
            prop(4, PropId::SemanticTag, "textarea"),
            Op::SetChildren {
                id: 1,
                children: vec![2, 3, 4],
            },
            Op::AttachRoot { id: 1 },
        ],
    )
    .unwrap();
    k.compute_layout(1, Offer::definite(600.0, 500.0)).unwrap();
    (k, asked)
}

fn size(k: &Kernel, id: u32) -> (f32, f32) {
    let frame = k.node(id).unwrap().frame;
    (frame.width, frame.height)
}

#[test]
fn a_host_whose_field_sets_its_own_text_measures_it_during_layout() {
    let (k, asked) = tree(true);
    // The field's line and its twenty characters are the control's own.
    assert_eq!(size(&k, 2), (64.0, 30.0));
    // A textarea's two measured lines stand for its two rows.
    assert_eq!(size(&k, 4), (64.0, 30.0));
    // The text beside them is a paragraph, measured as any.
    assert_eq!(size(&k, 3).1, 20.0);
    let asked = asked.borrow();
    assert!(asked.contains(&(FieldKind::Field, Some(2), "0".repeat(20))));
    assert!(asked
        .iter()
        .any(|(kind, view, text)| *kind == FieldKind::Textarea
            && *view == Some(4)
            && text.contains('\n')));
    assert!(asked.iter().all(|(_, _, text)| text != "beside"));
}

#[test]
fn a_host_that_paints_its_fields_measures_them_as_paragraphs() {
    let (k, asked) = tree(false);
    assert_eq!(size(&k, 2), (100.0, 20.0));
    assert_eq!(size(&k, 4), (100.0, 20.0));
    assert!(!asked.borrow().is_empty(), "asked, and it answered nothing");
}

/// A content-sized Markdown textarea with no value measures its placeholder,
/// which every host draws as plain text, as unstamped plain field text: `\*`
/// keeps its backslash. Its value, and a fixed-size one's two rows, are the
/// field's own.
#[test]
fn a_markdown_textareas_placeholder_is_measured_as_plain_text() {
    type Seen = Rc<RefCell<Vec<(&'static str, bool, Markup, String)>>>;
    struct Record(Seen);
    impl Record {
        fn note(&self, via: &'static str, stamped: bool, request: &TextMeasureRequest<'_>) {
            let text = request.runs.iter().map(|run| &*run.text).collect();
            self.0
                .borrow_mut()
                .push((via, stamped, request.paragraph.markup, text));
        }
    }
    impl TextMeasurer for Record {
        fn measure(&mut self, request: &TextMeasureRequest<'_>) -> TextMetrics {
            self.note("paragraph", false, request);
            TextMetrics {
                width: 80.0,
                height: 20.0,
                pending: false,
                first_baseline: Some(15.0),
            }
        }
        fn field_text(
            &mut self,
            _: FieldKind,
            stamp: Option<&ParagraphStamp>,
            request: &TextMeasureRequest<'_>,
        ) -> Option<TextMetrics> {
            self.note("field", stamp.is_some(), request);
            Some(TextMetrics {
                width: 60.0,
                height: 24.0,
                pending: false,
                first_baseline: Some(18.0),
            })
        }
    }
    let seen = Seen::default();
    let mut k = Kernel::new(Box::new(Record(seen.clone())));
    let prop = |id, prop, value: &str| Op::SetProp {
        id,
        prop,
        value: PropValue::Str(value.into()),
    };
    let placeholder = r"\* \* \*";
    k.apply(
        0,
        0,
        &[
            Op::CreateView {
                id: 1,
                node_type: NodeType::View,
            },
            Op::CreateView {
                id: 2,
                node_type: NodeType::TextInput,
            },
            prop(2, PropId::SemanticTag, "textarea"),
            prop(2, PropId::Markup, "markdown"),
            prop(2, PropId::Placeholder, placeholder),
            Op::SetStyle {
                id: 2,
                patch: Box::new({
                    let mut s = StyleProps::default();
                    s.field_sizing = FieldSizing::Content;
                    s.mask.set(StyleId::FieldSizing);
                    s
                }),
            },
            Op::CreateView {
                id: 3,
                node_type: NodeType::TextInput,
            },
            prop(3, PropId::SemanticTag, "textarea"),
            prop(3, PropId::Markup, "markdown"),
            Op::SetChildren {
                id: 1,
                children: vec![2, 3],
            },
            Op::AttachRoot { id: 1 },
        ],
    )
    .unwrap();
    k.compute_layout(1, Offer::definite(600.0, 500.0)).unwrap();
    {
        let seen = seen.borrow();
        let asked = |text: &str| -> Vec<_> {
            seen.iter()
                .filter(|(_, _, _, t)| t == text)
                .map(|(via, stamped, markup, _)| (*via, *stamped, *markup))
                .collect()
        };
        let shown = asked(placeholder);
        assert!(!shown.is_empty(), "the placeholder: {seen:?}");
        assert!(
            shown
                .iter()
                .all(|asked| *asked == ("field", false, Markup::None)),
            "the placeholder is unstamped plain field text: {seen:?}"
        );
        let template = asked("00000000000000000000\n00000000000000000000");
        assert!(!template.is_empty(), "the fixed textarea: {seen:?}");
        assert!(
            template
                .iter()
                .all(|asked| *asked == ("field", true, Markup::Markdown)),
            "the fixed textarea's rows are the field's own: {seen:?}"
        );
    }
    assert_eq!(size(&k, 2), (60.0, 24.0));

    seen.borrow_mut().clear();
    k.apply(0, 1, &[prop(2, PropId::Value, "# Heading")])
        .unwrap();
    k.compute_layout(1, Offer::definite(600.0, 500.0)).unwrap();
    assert!(
        seen.borrow()
            .contains(&("field", true, Markup::Markdown, "# Heading".into())),
        "a value is the field's own: {:?}",
        seen.borrow()
    );
    assert_eq!(size(&k, 2), (60.0, 24.0));
}

/// A Markdown textarea's placeholder never routes through `measure_identified`
/// (which on macOS sends 64 KiB plain-text requests to the paragraph region
/// reader, whose source is the node's paragraph rather than the placeholder).
#[test]
fn a_large_markdown_placeholder_does_not_route_through_measure_identified() {
    type Calls = Rc<RefCell<Vec<(&'static str, bool, Markup)>>>;
    struct OnlyMarkdownField(Calls);
    impl TextMeasurer for OnlyMarkdownField {
        fn measure(&mut self, request: &TextMeasureRequest<'_>) -> TextMetrics {
            self.0
                .borrow_mut()
                .push(("measure", false, request.paragraph.markup));
            TextMetrics {
                width: 80.0,
                height: 20.0,
                pending: false,
                first_baseline: Some(15.0),
            }
        }
        fn measure_identified(
            &mut self,
            _: &ParagraphStamp,
            request: &TextMeasureRequest<'_>,
        ) -> TextMetrics {
            self.0
                .borrow_mut()
                .push(("identified", true, request.paragraph.markup));
            TextMetrics {
                width: 80.0,
                height: 20.0,
                pending: false,
                first_baseline: Some(15.0),
            }
        }
        fn field_text(
            &mut self,
            _: FieldKind,
            stamp: Option<&ParagraphStamp>,
            request: &TextMeasureRequest<'_>,
        ) -> Option<TextMetrics> {
            self.0
                .borrow_mut()
                .push(("field", stamp.is_some(), request.paragraph.markup));
            (request.paragraph.markup == Markup::Markdown).then_some(TextMetrics {
                width: 60.0,
                height: 24.0,
                pending: false,
                first_baseline: Some(18.0),
            })
        }
    }
    let calls = Calls::default();
    let mut k = Kernel::new(Box::new(OnlyMarkdownField(calls.clone())));
    let prop = |id, prop, value: &str| Op::SetProp {
        id,
        prop,
        value: PropValue::Str(value.into()),
    };
    let big = "i\n".repeat(32_768);
    k.apply(
        0,
        0,
        &[
            Op::CreateView {
                id: 1,
                node_type: NodeType::View,
            },
            Op::CreateView {
                id: 2,
                node_type: NodeType::TextInput,
            },
            prop(2, PropId::SemanticTag, "textarea"),
            prop(2, PropId::Markup, "markdown"),
            prop(2, PropId::Placeholder, &big),
            Op::SetStyle {
                id: 2,
                patch: Box::new({
                    let mut s = StyleProps::default();
                    s.mask.set(StyleId::FieldSizing);
                    s.mask.set(StyleId::Width);
                    s.field_sizing = FieldSizing::Content;
                    s.width = Dimension::Points(200.0);
                    s
                }),
            },
            Op::SetChildren {
                id: 1,
                children: vec![2],
            },
            Op::AttachRoot { id: 1 },
        ],
    )
    .unwrap();
    k.compute_layout(1, Offer::definite(600.0, 500.0)).unwrap();
    let calls = calls.borrow();
    assert!(
        !calls.iter().any(|(via, _, _)| *via == "identified"),
        "placeholder must not route through measure_identified: {calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|(via, stamped, markup)| *via == "field" && !*stamped && *markup == Markup::None),
        "placeholder asks field_text as unstamped plain text: {calls:?}"
    );
    assert!(
        calls.iter().any(|(via, stamped, markup)| *via == "measure"
            && !*stamped
            && *markup == Markup::None),
        "placeholder falls back to unstamped plain measure: {calls:?}"
    );
}
