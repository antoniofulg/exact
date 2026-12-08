import CoreText
import Foundation
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

/// CSS extents size the line; the platform baseline positions its glyphs.
/// Aggregating these separately keeps a run's native baseline from adding
/// to another run's layout descent.
package struct TextLineBox: Sendable {
    package private(set) var above: CGFloat = 0
    package private(set) var below: CGFloat = 0
    package private(set) var baseline: CGFloat = 0
    private var aboveExplicit = false
    private var belowExplicit = false
    package var height: CGFloat { above + below }
    package var explicit: Bool { aboveExplicit || belowExplicit }

    package init() {}

    /// A box of these extents: an image in the text (LLP 1011.002).
    package init(above: CGFloat, below: CGFloat) {
        self.above = max(0, above); self.below = max(0, below); baseline = self.above
    }

    /// `scale`: the device pixels a point the box rounds to (`CSSLineBox`).
    /// When `textKit` is set with normal line-height, match TextKit 2:
    /// unrounded metrics on UIKit (`UIFont.lineHeight`) and whole points
    /// (`scale: 1`) on AppKit.
    package init(_ font: CTFont, height: CGFloat?, scale: CGFloat = 1, baselineOffset: CGFloat = 0, textKit: Bool = false) {
        #if canImport(UIKit)
        if textKit, height == nil {
            let gap = CTFontGetLeading(font)
            above = CTFontGetAscent(font) + gap / 2
            below = CTFontGetDescent(font) + gap / 2
        } else {
            (above, below) = CSSLineBox.extents(font, height: height, scale: scale)
        }
        #else
        (above, below) = CSSLineBox.extents(font, height: height, scale: textKit && height == nil ? 1 : scale)
        #endif
        aboveExplicit = height != nil; belowExplicit = aboveExplicit
        if height == nil, baselineOffset != 0 {
            above = max(0, above + baselineOffset)
            below = max(0, below - baselineOffset)
        }
        #if canImport(UIKit)
        baseline = height == nil ? max(0, CTFontGetAscent(font) + baselineOffset) : above
        #else
        baseline = above
        #endif
    }

    package mutating func include(_ other: TextLineBox) {
        if other.above > above { above = other.above; aboveExplicit = other.aboveExplicit }
        else if other.above == above { aboveExplicit = aboveExplicit && other.aboveExplicit }
        if other.below > below { below = other.below; belowExplicit = other.belowExplicit }
        else if other.below == below { belowExplicit = belowExplicit && other.belowExplicit }
        baseline = max(baseline, other.baseline)
    }

    /// An inline box with a computed height keeps its extents. A normal one
    /// includes the fallback face. CoreText may coalesce differently sized boxes.
    package static func paragraph(_ line: CTLine, strut: TextLineBox, scale: CGFloat,
                                  authored: (CFRange) -> [TextLineBox]) -> TextLineBox {
        var box = strut
        for run in CTLineGetGlyphRuns(line) as! [CTRun] {
            let boxes = authored(CTRunGetStringRange(run))
            for explicit in boxes where explicit.explicit { box.include(explicit) }
            if boxes.isEmpty && strut.explicit { continue }
            if !boxes.isEmpty && boxes.allSatisfy(\.explicit) { continue }
            let attributes = CTRunGetAttributes(run) as NSDictionary
            let font = attributes[kCTFontAttributeName] as! CTFont
            let shift = (attributes[NSAttributedString.Key.baselineOffset] as? NSNumber).map { CGFloat($0.doubleValue) } ?? 0
            box.include(TextLineBox(font, height: nil, scale: scale, baselineOffset: shift))
        }
        return box
    }
}

/// CSS line boxes use the face's metrics, rounded to device pixels.
/// The Mac passes its window's backing scale (`TextEngine.lineScale`).
/// Headless sessions and UIKit use whole points (LLP 1008 §3).
/// UIKit positions glyphs on a normal line at the face's unrounded ascent.
package enum CSSLineBox {
    /// A text advance as the browser's layout holds it: rounded up to its
    /// 1/64 px layout unit, never to a whole point (a chip's width).
    package static func layoutWidth(_ width: CGFloat) -> CGFloat { ceil(width * 64) / 64 }

    /// Round a CGFloat width upward into `Float` so `f32` conversion never
    /// truncates below `CSSLineBox.layoutWidth` (LLP 1156.008.001 A1).
    package static func ceilFloatWidth(_ width: CGFloat) -> Float {
        let d = Double(width), f = Float(d)
        return Double(f) < d ? f.nextUp : f
    }

    /// A `normal` paragraph's height: its line boxes' sum up to a whole device pixel.
    package static func normalHeight(_ height: CGFloat, scale: CGFloat = 1) -> CGFloat {
        let scale = max(1, scale)
        return ceil(height * scale) / scale
    }

    /// The content area (an inline background's extent) above and below the baseline.
    package static func content(_ font: CTFont, scale: CGFloat = 1) -> (CGFloat, CGFloat) {
        let scale = max(1, scale)
        let (ascent, descent) = devicePixels(font, scale: scale)
        return (ascent / scale, descent / scale)
    }

    /// The font's ascent and descent rounded to whole device pixels, as
    /// Chrome rounds them (`SkScalarRoundToInt` of the zoomed font's).
    private static func devicePixels(_ font: CTFont, scale: CGFloat) -> (CGFloat, CGFloat) {
        return ((CTFontGetAscent(font) * scale).rounded(), (CTFontGetDescent(font) * scale).rounded())
    }

    /// Above and below the baseline: `line-height: normal` when `height` is
    /// nil, else the computed line height, its half-leading floored to a
    /// device pixel.
    package static func extents(_ font: CTFont, height: CGFloat?, scale: CGFloat = 1) -> (CGFloat, CGFloat) {
        let scale = max(1, scale)
        let (ascent, descent) = devicePixels(font, scale: scale)
        guard let height else {
            let gap = (CTFontGetLeading(font) * scale).rounded()
            return ((ascent + floor(gap / 2)) / scale, (descent + ceil(gap / 2)) / scale)
        }
        guard height.isFinite else { return (ascent / scale, descent / scale) }
        let above = (ascent + floor((height * scale - ascent - descent) / 2)) / scale
        return (above, height - above)
    }
}
