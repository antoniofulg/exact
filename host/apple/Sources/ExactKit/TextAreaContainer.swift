// @ref LLP 1045 D5 — a Markdown text area keeps hidden syntax out of layout.
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

/// A text area's TextKit 2 container: TextKit's own rectangle, switching to
/// non-rectangular layout only when a Markdown editor needs it — to widen a
/// line whose first visible cluster or box exceeds the container width so
/// adjacent hidden fillers are not stranded on lines of their own
/// (`MarkdownEditing.leastLineWidth`, matched by `LineBreakPlan.next`), or
/// for vertical tabs and indented tabs whose rectangular TextKit 2 layout
/// disagrees with CoreText. Staying rectangular otherwise keeps TextKit 2's
/// fast path and avoids UIKit TextKit 2's pre-iOS 27 non-rectangular
/// mixed-line-height bug.
package final class TextAreaContainer: NSTextContainer {
    /// The text area's Markdown editor. Without one the container is a plain
    /// rectangle, and TextKit keeps its fast path for it.
    package weak var markup: MarkdownEditing? {
        didSet { syncRectangularLayout() }
    }
    /// Whether `isSimpleRectangularTextContainer` was true at the last sync.
    private var lastSimple = true

    #if canImport(UIKit)
    /// A container in a TextKit 2 stack of its own, for a text view made over
    /// it (UIKit cannot replace a view's container): the view keeps the
    /// layout manager and its content storage.
    package static func stack() -> TextAreaContainer {
        let container = TextAreaContainer(size: CGSize(width: 0, height: CGFloat.greatestFiniteMagnitude))
        container.widthTracksTextView = true
        let layout = NSTextLayoutManager()
        layout.textContainer = container
        NSTextContentStorage().addTextLayoutManager(layout)
        assert(container.textLayoutManager === layout && layout.textContentManager != nil)
        return container
    }
    #endif

    package override var size: CGSize {
        didSet {
            if size != oldValue { lastSimple = isSimpleRectangularTextContainer }
        }
    }

    package override var lineFragmentPadding: CGFloat {
        didSet {
            if lineFragmentPadding != oldValue { lastSimple = isSimpleRectangularTextContainer }
        }
    }

    package override var isSimpleRectangularTextContainer: Bool {
        guard let markup, size.width > 0, size.width.isFinite,
              let storage = (textLayoutManager?.textContentManager as? NSTextContentStorage)?.textStorage,
              storage.length > 0 else { return true }
        let available = size.width - 2 * lineFragmentPadding
        guard available > 0 else { return true }
        return !markup.needsLineWidening(in: storage, line: size.width, available: available)
    }

    /// Invalidate layout when a restyle or editor attach/detach flips the
    /// container between rectangular and non-rectangular layout so untouched
    /// paragraphs do not keep fragments built under the previous mode.
    package func syncRectangularLayout() {
        let simple = isSimpleRectangularTextContainer
        guard simple != lastSimple else { return }
        lastSimple = simple
        if let manager = textLayoutManager {
            manager.invalidateLayout(for: manager.documentRange)
        }
    }

    package override func lineFragmentRect(forProposedRect proposedRect: CGRect, at characterIndex: Int,
                                           writingDirection baseWritingDirection: NSWritingDirection,
                                           remaining remainingRect: UnsafeMutablePointer<CGRect>?) -> CGRect {
        var rect = super.lineFragmentRect(forProposedRect: proposedRect, at: characterIndex,
                                          writingDirection: baseWritingDirection, remaining: remainingRect)
        guard let markup, rect.width > 0,
              let storage = (textLayoutManager?.textContentManager as? NSTextContentStorage)?.textStorage,
              characterIndex >= 0, characterIndex < storage.length else { return rect }
        let least = markup.leastLineWidth(at: characterIndex, in: storage, line: size.width) + 2 * lineFragmentPadding
        guard least > rect.width else { return rect }
        // A right-to-left line starts at the rectangle's right edge, and
        // overflows to the left, as the cluster alone would.
        if baseWritingDirection == .rightToLeft { rect.origin.x -= least - rect.width }
        rect.size.width = least
        return rect
    }
}
