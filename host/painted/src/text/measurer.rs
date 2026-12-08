//! `Measurer`, the kernel's `TextMeasurer` over the shared engine.
use super::*;

impl TextMeasurer for Measurer {
    fn format_time(&mut self, r: &exact_kernel::time::TimeRequest<'_>) -> Option<String> {
        #[cfg(target_os = "android")]
        if let Some(text) = crate::canvas::time::format(r) {
            return Some(text);
        }
        let mut request = *r;
        if r.format.starts_with("date-") || r.format.starts_with("time-") {
            request.utc_offset = crate::zone::offset_minutes_at(r.time_zone, r.datetime);
        }
        exact_kernel::time::english(&request)
    }

    fn button_measure(
        &mut self,
        request: &exact_kernel::ButtonMeasureRequest,
    ) -> Option<exact_kernel::ButtonMeasure> {
        Some(crate::paint::button::measure(
            &mut self.0.borrow_mut(),
            request,
        ))
    }

    fn field_chrome(
        &mut self,
        request: &exact_kernel::FieldChromeRequest,
    ) -> exact_kernel::FieldChrome {
        crate::paint::control::field_chrome(
            request.font.size,
            request.labelled,
            request.control_size,
        )
    }

    /// The shell's own field measures a field it hosts (LLP 1115.001 D8).
    fn field_text(
        &mut self,
        kind: exact_kernel::FieldKind,
        _stamp: Option<&ParagraphStamp>,
        request: &TextMeasureRequest<'_>,
    ) -> Option<TextMetrics> {
        crate::fields::measure(&mut self.0.borrow_mut(), kind, request)
    }

    fn set_language(&mut self, language: &str) {
        let mut engine = self.0.borrow_mut();
        let catalog = engine.catalog.borrow();
        if catalog.locale == language {
            return;
        }
        // Retained paragraphs keep their old catalog for an accepted frame.
        let next = catalog.with_locale(language);
        drop(catalog);
        engine.catalog = Rc::new(RefCell::new(next));
        engine.paragraphs = cache::Cache::default();
        engine.release_held();
    }

    fn measure_identified(
        &mut self,
        stamp: &ParagraphStamp,
        request: &TextMeasureRequest<'_>,
    ) -> TextMetrics {
        self.0.borrow_mut().measure_identified(stamp, request)
    }
    fn height_free(&self) -> bool {
        true
    }
    fn max_content_held(&mut self, stamp: &ParagraphStamp) -> Option<TextMetrics> {
        let mut engine = self.0.borrow_mut();
        let (key, _) = engine.paragraphs.identified(stamp)?;
        engine.paragraphs.intrinsic(key, false)
    }
    fn measure_known(
        &mut self,
        stamp: &ParagraphStamp,
        width: AxisOffer,
        _height: AxisOffer,
    ) -> Option<TextMetrics> {
        // Offers here are width-only: height never changes a paragraph.
        let mut engine = self.0.borrow_mut();
        let (key, spec) = engine.paragraphs.identified(stamp)?;
        Some(engine.measure_for(&spec, width, key))
    }

    /// @ref LLP 1093 D6 — the line boxes of the paragraph the measure built.
    fn lines(
        &mut self,
        stamp: &ParagraphStamp,
        request: &TextMeasureRequest<'_>,
        bottoms: &mut Vec<f32>,
    ) {
        let AxisOffer::Definite(width) = request.width else {
            return;
        };
        let mut engine = self.0.borrow_mut();
        let (key, spec) = engine.identified_spec(stamp, || Spec::from_request(request));
        if !spec.is_empty() {
            bottoms.extend_from_slice(engine.paragraph_for(&spec, Some(width), key).line_bottoms());
        }
    }

    /// @ref LLP 1011.002 D2 — each image's box in the paragraph the
    /// measure built.
    fn inline_boxes(
        &mut self,
        stamp: &ParagraphStamp,
        request: &TextMeasureRequest<'_>,
        origins: &mut Vec<(f32, f32)>,
    ) {
        let AxisOffer::Definite(width) = request.width else {
            return;
        };
        if !request.exclusions.is_empty() {
            return;
        }
        let mut engine = self.0.borrow_mut();
        let (key, spec) = engine.identified_spec(stamp, || Spec::from_request(request));
        if spec.runs.iter().any(|r| r.inline.is_some()) {
            let paragraph = engine.paragraph_for(&spec, Some(width), key);
            engine.inline_box_origins(&paragraph, origins);
        }
    }

    fn measure(&mut self, request: &TextMeasureRequest<'_>) -> TextMetrics {
        let spec = Spec::from_request(request);
        let mut engine = self.0.borrow_mut();
        if let AxisOffer::Definite(width) = request.width {
            if !request.exclusions.is_empty() {
                engine.measures += 1;
                return paragraph_metrics(&engine.paragraph_flow(
                    &spec,
                    width,
                    request.exclusions,
                    None,
                ));
            }
        }
        engine.measure(&spec, request.width)
    }
}
