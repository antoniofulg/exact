//! A list's padding along its axis (@ref LLP 1010 §6.9): the padding
//! before the first row and after the last that its host laid out, taken in
//! with the report that carries it, whose anchor is taken on the range the
//! reader was in.
use super::*;

impl Collection {
    /// The padding before the first row and after the last, as the index
    /// has it.
    pub(super) fn padding(&self) -> [f64; 2] {
        [self.index.leading(), self.index.trailing()]
    }
    pub(super) fn set_padding(&mut self, [leading, trailing]: [f64; 2]) {
        self.index.set_leading(leading);
        self.index.set_trailing(trailing);
    }
    /// A report's anchor, where the padding moves to `padding` with it:
    /// taken on the old range, so a followed end the host left where it was
    /// (the padding grew: a rotation's safe area) still follows; or, when
    /// that misses a followed end, on the new one (the host clamped the port
    /// to the end of a range that shrank). On the old range the port is
    /// where the host left it on the page: offsets count from the first
    /// row, which a grown padding before it moved down by as much. The
    /// index takes `padding`.
    ///
    /// `resized`: the port changed size and the reader is not moving it. An
    /// end the last report was at is kept: the host may have clamped the
    /// port to the end of a size it never reported, short of the new end
    /// (UIKit, as the keyboard goes down in two frames between reports).
    /// `first_measured`: the rows the report measures for the first time
    /// (`SizeIndex::capture_report_anchor`).
    pub(super) fn report_anchor(
        &mut self,
        offset: f64,
        port: f64,
        padding: [f64; 2],
        resized: bool,
        first_measured: &[Rc<str>],
    ) -> Result<index::Anchor, InstanceError> {
        let first_measured: Vec<&str> = first_measured.iter().map(|key| &**key).collect();
        let capture = |c: &Self, offset: f64| {
            (c.index)
                .capture_report_anchor(
                    c.anchor_offset(offset, port),
                    port,
                    c.follows(),
                    &first_measured,
                )
                .map_err(index_error)
        };
        let at_end = match &self.geometry {
            Some(g) if resized && self.follows() => {
                index::SizeIndex::follows_end(&capture(self, g.offset)?)
            }
            _ => false,
        };
        let was = self.padding();
        // Before a first report the runner knew no padding to move.
        let delta_padding = if self.geometry.is_some() {
            padding[0] - was[0]
        } else {
            0.0
        };
        let delta_covered = if self.geometry.is_some() {
            self.covered[0] - self.last_covered[0]
        } else {
            0.0
        };
        // Leading D14 claim insets (`covered[0]`) keep the CSS offset where it was rather than
        // shifting rows down as authored CSS padding does (LLP 1123 D14)
        let moved_down = delta_padding - delta_covered;
        let mut anchor = capture(self, offset + moved_down)?;
        if delta_covered != 0.0 && self.follows() && !index::SizeIndex::follows_end(&anchor) {
            let old_end = capture(self, offset + delta_padding)?;
            if index::SizeIndex::follows_end(&old_end) {
                anchor = old_end;
            }
        }
        self.set_padding(padding);
        self.last_covered = self.covered;
        if padding != was && self.follows() && !index::SizeIndex::follows_end(&anchor) {
            let at_new = capture(self, offset)?;
            if index::SizeIndex::follows_end(&at_new) {
                anchor = at_new;
            }
        }
        if at_end && !index::SizeIndex::follows_end(&anchor) {
            anchor = capture(self, self.index.max_offset(port))?;
        }
        Ok(anchor)
    }
}
