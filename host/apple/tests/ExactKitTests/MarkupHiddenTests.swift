// A Markdown editor's hidden source: link destinations, by the web editor's
// rules, and the syntax of the blocks the selection does not touch.
// @ref LLP 1045 D1, D5 — the destination takes no space; a caret steps over
// it; deletion, replacement, copy, undo, composition and accessibility keep
// source offsets. No claim about a physical keyboard or a phone's gestures.
import XCTest
import CExact
@testable import ExactKit
@testable import ExactMarkdown

enum MarkupHiddenFixture {
    static let destination = "](t3-citation://v1?text=%E2%80%9CThe%20editor%20draws%20every%20source%20character%E2%80%9D&comment=Why%20three%20lines%3F)"
    static let source = "Ask about [Assistant quote" + destination + " and more."
    /// The destination's start and end.
    static let a = ("Ask about [Assistant quote" as NSString).length, b = a + (destination as NSString).length

    /// A page with each mark the field hides outside the selection's blocks, a
    /// link, and a fence, whose lines stay shown.
    static let page = "# Title\n\n> A quote\n\n**bold** *it* ~~gone~~ `code` [link](https://example.com) \\*\n\n```\nfence\n```\n\nLast"
    static let pageText = page as NSString
    static let quoteEnd = NSMaxRange(pageText.range(of: "A quote")), marksStart = pageText.range(of: "**").location
    /// Selections over `page`: carets at a block's start and at its end, in a
    /// line of marks and after the fence, and a range over two blocks.
    static let pageSelections = [NSRange(location: 0, length: 0), NSRange(location: quoteEnd, length: 0), NSRange(location: marksStart + 10, length: 0),
                                 NSRange(location: pageText.length, length: 0), NSRange(location: 3, length: marksStart + 7)]

    /// The code units the styler hides for `selection` (nil: no block
    /// revealed), less a fence's lines, which the field keeps shown, and each
    /// link's destination, which it hides whatever the selection.
    static func styledHidden(_ text: String, selection: NSRange?) -> IndexSet {
        var source = text, json: UnsafePointer<UInt8>? = nil, count = 0
        let start = UInt32(clamping: selection?.location ?? NSNotFound), end = UInt32(clamping: selection.map(NSMaxRange) ?? NSNotFound)
        let handle = source.withUTF8 { exact_markup_style($0.baseAddress, $0.count, AtomHandle.of(MarkdownAtoms()), start, end, &json, &count) }
        defer { exact_markup_free(handle) }
        guard let json, let object = try? JSONSerialization.jsonObject(with: Data(bytes: json, count: count)) as? [String: [[Any]]] else { return [] }
        var hidden = IndexSet()
        for h in object["h"] ?? [] { hidden.insert(integersIn: (h[0] as? Int ?? 0)..<(h[1] as? Int ?? 0)) }
        for p in object["p"] ?? [] where p[2] as? Int == 6 { hidden.remove(integersIn: (p[0] as? Int ?? 0)..<(p[1] as? Int ?? 0)) }
        for l in object["l"] ?? [] { hidden.insert(integersIn: (l[2] as? Int ?? 0)..<(l[3] as? Int ?? 0)) }
        return hidden
    }
}

#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// The range of each edit a storage processes while this is alive.
final class MarkupHiddenEdits {
    private(set) var ranges: [NSRange] = []
    private var observer: NSObjectProtocol?
    init(_ storage: NSTextStorage) {
        observer = NotificationCenter.default.addObserver(forName: NSTextStorage.didProcessEditingNotification, object: storage, queue: nil) { [weak self] note in
            self?.ranges.append((note.object as! NSTextStorage).editedRange)
        }
    }
    deinit { if let observer { NotificationCenter.default.removeObserver(observer) } }
    /// One edit for each of `blocks`, each within its block.
    func onlyIn(_ blocks: [NSRange]) -> Bool {
        ranges.count == blocks.count && blocks.allSatisfy { block in ranges.contains { $0.length > 0 && NSIntersectionRange($0, block) == $0 } }
    }
}

#if os(macOS)
private let destination = MarkupHiddenFixture.destination
private let source = MarkupHiddenFixture.source
private let a = MarkupHiddenFixture.a
private let b = MarkupHiddenFixture.b
private let page = MarkupHiddenFixture.page
private let pageText = MarkupHiddenFixture.pageText
private let quoteEnd = MarkupHiddenFixture.quoteEnd
private let marksStart = MarkupHiddenFixture.marksStart
private let pageSelections = MarkupHiddenFixture.pageSelections
private typealias Edits = MarkupHiddenEdits
private func styledHidden(_ text: String, selection: NSRange?) -> IndexSet { MarkupHiddenFixture.styledHidden(text, selection: selection) }

final class MarkupHiddenTests: XCTestCase {
    var presenter: Presenter!
    private var session: ExactSession?

    override func setUp() {
        super.setUp()
        ExactMarkdown.install()
    }
    override func tearDown() {
        session?.destroy()
        session = nil
        super.tearDown()
    }

    func editor(_ text: String = MarkupHiddenFixture.source, selection: NSRange, focused: Bool = true) -> (NodeView, TextArea, NSWindow) {
        _ = NSApplication.shared
        presenter = Presenter()
        // The styler reads the node's fonts from its session's text engine.
        session = ExactApp.shared.makeSession(label: "markup-hidden")
        presenter.session = session
        let node = NodeView(id: 3, kind: "textarea", presenter: presenter)
        node.frame = NSRect(x: 0, y: 0, width: 500, height: 300)
        node.makeTextArea()
        node.props["markup"] = "markdown"
        node.props["value"] = text
        node.handlers = ["input"]
        node.applyTextArea(value: node.props["value"])
        node.layoutTextArea()
        let window = NSWindow(contentRect: node.frame, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = node
        let f = node.textArea as! TextArea
        if focused { window.makeFirstResponder(f) }
        f.setSelectedRange(selection)
        node.restyleMarkup()
        f.undoManager?.removeAllActions()
        return (node, f, window)
    }

    /// The code units `f` lays out with no width, its line breaks aside.
    func unseen(_ f: TextArea) -> IndexSet {
        let text = f.string as NSString
        var out = IndexSet()
        for i in 0..<text.length where text.character(at: i) != 10
            && f.firstRect(forCharacterRange: NSRange(location: i, length: 1), actualRange: nil).width < 0.5 { out.insert(i) }
        return out
    }

    func testTheFieldLaysOutWithNoWidthWhatTheStylerHides() {
        let (_, f, window) = editor(page, selection: NSRange(location: 0, length: 0))
        defer { window.close() }
        for selection in pageSelections {
            f.setSelectedRange(selection)
            XCTAssertEqual(unseen(f), styledHidden(page, selection: f.selectedRange()), "selection \(selection)")
        }
        window.makeFirstResponder(nil)
        XCTAssertEqual(unseen(f), styledHidden(page, selection: nil), "no focus")
    }

    func testTheBlocksTheSelectionTouchesShowTheirMarksDimmed() {
        let quote = pageText.range(of: ">").location
        let (_, f, window) = editor(page, selection: NSRange(location: 3, length: quote + 3 - 3))
        defer { window.close() }
        let alpha = { (at: Int) in (f.textStorage!.attribute(.foregroundColor, at: at, effectiveRange: nil) as? NSColor)?.alphaComponent ?? 1 }
        XCTAssertFalse(unseen(f).contains(0))
        XCTAssertFalse(unseen(f).contains(quote))
        XCTAssertLessThan(alpha(0), 0.5)
        XCTAssertLessThan(alpha(quote), 0.5)
        XCTAssertTrue(unseen(f).contains(marksStart), "a block the selection does not touch")
        f.setSelectedRange(NSRange(location: quoteEnd, length: 0))
        XCTAssertFalse(unseen(f).contains(quote), "a caret at a block's end touches it")
        XCTAssertTrue(unseen(f).contains(0))
    }

    func testAFieldWithoutFocusShowsNoMark() {
        let (_, f, window) = editor(page, selection: NSRange(location: 0, length: 0), focused: false)
        defer { window.close() }
        XCTAssertTrue(unseen(f).contains(0), "a selection at the start of the text shows no block")
        window.makeFirstResponder(f)
        XCTAssertFalse(unseen(f).contains(0), "the caret's block shows its marks")
        window.makeFirstResponder(nil)
        XCTAssertTrue(unseen(f).contains(0), "nor once the focus leaves")
    }

    func testAPressThatFocusedTheFieldAndNeverReachedItEndsAfterATurn() throws {
        let (_, f, window) = editor(page, selection: NSRange(location: pageText.length, length: 0))
        defer { window.close() }
        f.focusedByPress()
        XCTAssertEqual(f.markup?.pressing, true)
        waitFor("the press its mouseDown never began to end") { f.markup?.pressing == false }
        f.setSelectedRange(NSRange(location: 0, length: 0))
        XCTAssertFalse(unseen(f).contains(0), "an arrow's move shows the block it enters")
    }

    /// The field's runs of attributes over its whole text.
    private func attributeRuns(_ f: TextArea) -> [(NSRange, NSDictionary)] {
        var out: [(NSRange, NSDictionary)] = []
        f.textStorage!.enumerateAttributes(in: NSRange(location: 0, length: f.textStorage!.length)) { attributes, range, _ in
            out.append((range, attributes as NSDictionary))
        }
        return out
    }

    func testAMovedSelectionLeavesTheAttributesAWholeRestyleDraws() {
        let (node, f, window) = editor(page, selection: NSRange(location: 0, length: 0))
        defer { window.close() }
        for from in pageSelections {
            for to in pageSelections where to != from {
                window.makeFirstResponder(nil)
                window.makeFirstResponder(f)
                f.setSelectedRange(from)
                f.setSelectedRange(to)
                let moved = attributeRuns(f)
                node.restyleMarkup()
                let whole = attributeRuns(f)
                XCTAssertEqual(moved.map(\.0), whole.map(\.0), "\(from) to \(to)")
                for (a, b) in zip(moved, whole) { XCTAssertEqual(a.1, b.1, "\(from) to \(to), at \(a.0)") }
            }
        }
    }

    func testAMovedSelectionRewritesOnlyTheBlocksWhoseMarksChange() {
        let title = pageText.lineRange(for: NSRange(location: 0, length: 0)), marks = pageText.lineRange(for: NSRange(location: marksStart, length: 0))
        let (_, f, window) = editor(page, selection: NSRange(location: marksStart + 10, length: 0))
        defer { window.close() }
        var edited: [NSRange] = []
        let observer = NotificationCenter.default.addObserver(forName: NSTextStorage.didProcessEditingNotification, object: f.textStorage, queue: nil) { note in
            edited.append((note.object as! NSTextStorage).editedRange)
        }
        defer { NotificationCenter.default.removeObserver(observer) }
        f.setSelectedRange(NSRange(location: marksStart + 12, length: 0))
        XCTAssertEqual(edited, [], "a move within a block")
        f.setSelectedRange(NSRange(location: 2, length: 0))
        let within = { (r: NSRange, block: NSRange) in r.length > 0 && NSIntersectionRange(r, block) == r }
        XCTAssertEqual(edited.count, 2, "a move between two blocks: \(edited)")
        XCTAssertEqual(edited.filter { within($0, title) }.count, 1, "the block the caret enters: \(edited)")
        XCTAssertEqual(edited.filter { within($0, marks) }.count, 1, "the block the caret leaves: \(edited)")
    }

    /// A click in the middle of `f`.
    private func click(_ f: TextArea, _ window: NSWindow) throws -> NSEvent {
        let at = f.convert(NSPoint(x: f.visibleRect.midX, y: f.visibleRect.midY), to: nil)
        return try XCTUnwrap(NSEvent.mouseEvent(with: .leftMouseDown, location: at, modifierFlags: [], timestamp: 0,
                                                windowNumber: window.windowNumber, context: nil, eventNumber: 9, clickCount: 1, pressure: 1))
    }
    /// `click` as AppKit begins it: the current event while the window gives
    /// `f` its focus. A posted event can come back with its place read from
    /// the screen's top, which is the window's here.
    private func currentClick(_ f: TextArea, _ window: NSWindow) throws -> NSEvent {
        let screen = try XCTUnwrap(NSScreen.screens.first)
        window.setFrameTopLeftPoint(NSPoint(x: screen.frame.minX, y: screen.frame.maxY))
        let posted = try click(f, window)
        NSApp.postEvent(posted, atStart: true)
        let event = try XCTUnwrap(NSApp.nextEvent(matching: .leftMouseDown, until: .distantPast, inMode: .default, dequeue: true))
        XCTAssertEqual(event.locationInWindow, posted.locationInWindow)
        addTeardownBlock {
            let other = NSEvent.otherEvent(with: .applicationDefined, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0,
                                           context: nil, subtype: 0, data1: 0, data2: 0)!
            NSApp.postEvent(other, atStart: true)
            _ = NSApp.nextEvent(matching: .applicationDefined, until: .distantPast, inMode: .default, dequeue: true)
        }
        return event
    }

    func testAPressThatMovesTheCaretRewritesOnlyTheBlocksWhoseMarksChange() throws {
        let title = pageText.lineRange(for: NSRange(location: 0, length: 0)), marks = pageText.lineRange(for: NSRange(location: marksStart, length: 0))
        let (_, f, window) = editor(page, selection: NSRange(location: marksStart + 10, length: 0))
        defer { window.close() }
        let press = try click(f, window), edited = Edits(f.textStorage!)
        f.markup?.pressing = true
        f.setSelectedRange(NSRange(location: 2, length: 0))
        XCTAssertEqual(edited.ranges, [], "nothing restyles during the press")
        f.pressEnded(press)
        XCTAssertTrue(edited.onlyIn([title, marks]), "the blocks the caret enters and leaves: \(edited.ranges)")
    }

    func testAPressThatFocusesTheFieldRewritesOnlyTheBlockItsCaretEnters() throws {
        let title = pageText.lineRange(for: NSRange(location: 0, length: 0))
        let (node, f, window) = editor(page, selection: NSRange(location: 2, length: 0), focused: false)
        defer { window.close() }
        let press = try currentClick(f, window)
        var edited = Edits(f.textStorage!)
        window.makeFirstResponder(f)
        XCTAssertEqual(f.markup?.pressing, true)
        XCTAssertEqual(edited.ranges, [], "nothing restyles during the press")
        f.pressEnded(press)
        XCTAssertTrue(edited.onlyIn([title]), "a press that reached the field: \(edited.ranges)")
        let pressed = attributeRuns(f)
        node.restyleMarkup()
        let whole = attributeRuns(f)
        XCTAssertEqual(pressed.map(\.0), whole.map(\.0))
        for (a, b) in zip(pressed, whole) { XCTAssertEqual(a.1, b.1, "at \(a.0)") }
        window.makeFirstResponder(nil)
        edited = Edits(f.textStorage!)
        window.makeFirstResponder(f)
        waitFor("the press its mouseDown never began to end") { f.markup?.pressing == false }
        XCTAssertTrue(edited.onlyIn([title]), "a press that never reached it: \(edited.ranges)")
    }

    func testAPressLeavesTheAttributesAWholeRestyleDraws() throws {
        let (node, f, window) = editor(page, selection: NSRange(location: 0, length: 0))
        defer { window.close() }
        let press = try click(f, window)
        for from in pageSelections {
            for to in pageSelections where to != from {
                window.makeFirstResponder(nil)
                window.makeFirstResponder(f)
                for selection in [from, to] {
                    f.markup?.pressing = true
                    f.setSelectedRange(selection)
                    f.pressEnded(press)
                }
                let pressed = attributeRuns(f)
                node.restyleMarkup()
                let whole = attributeRuns(f)
                XCTAssertEqual(pressed.map(\.0), whole.map(\.0), "\(from) to \(to)")
                for (a, b) in zip(pressed, whole) { XCTAssertEqual(a.1, b.1, "\(from) to \(to), at \(a.0)") }
            }
        }
    }

    func testTheValueUndoAndCopyStayTheSource() throws {
        let (_, f, window) = editor(page, selection: NSRange(location: pageText.length, length: 0))
        defer { window.close() }
        f.insertText("!", replacementRange: f.selectedRange())
        XCTAssertEqual(f.string, page + "!")
        try XCTUnwrap(f.undoManager).undo()
        XCTAssertEqual(f.string, page)
        let copied = NSRange(location: 3, length: marksStart + 7)
        f.setSelectedRange(copied)
        f.copy(nil)
        XCTAssertEqual(NSPasteboard.general.string(forType: .string), pageText.substring(with: copied))
    }

    func testEnteringABlockKeepsTheCaretsPlaceInTheSource() {
        let (_, f, window) = editor(page, selection: NSRange(location: pageText.length, length: 0))
        defer { window.close() }
        let quote = pageText.range(of: ">").location
        XCTAssertTrue(unseen(f).contains(quote))
        f.setSelectedRange(NSRange(location: quote, length: 0))
        XCTAssertEqual(f.selectedRange(), NSRange(location: quote, length: 0), "before the quote's mark, as it shows")
        XCTAssertFalse(unseen(f).contains(quote))
    }

    func testAPressLandsAfterTheHiddenMarksItMeets() throws {
        let (node, f, window) = editor(page, selection: NSRange(location: pageText.length, length: 0))
        defer { window.close() }
        // Where AppKit's hit test puts a press at the heading's start, where
        // its hidden `# ` and its text begin, placed as during a press.
        let manager = try XCTUnwrap(f.textLayoutManager), markup = try XCTUnwrap(f.markup)
        var heading = CGRect.null
        manager.enumerateTextLayoutFragments(from: manager.documentRange.location, options: [.ensuresLayout]) { heading = $0.layoutFragmentFrame; return false }
        let origin = f.textContainerOrigin
        let landed = f.characterIndexForInsertion(at: NSPoint(x: origin.x + heading.minX + 1, y: origin.y + heading.midY))
        XCTAssertLessThanOrEqual(landed, 2)
        markup.pressing = true
        f.setSelectedRange(NSRange(location: landed, length: 0))
        markup.pressing = false
        node.restyleMarkup()
        XCTAssertEqual(f.selectedRange(), NSRange(location: 2, length: 0), "after the heading's mark")
        XCTAssertFalse(unseen(f).contains(0), "the pressed block shows its marks")
    }

    func testShiftArrowsGrowASelectionFromItsAnchorAsBlocksShowTheirMarks() {
        let (_, f, window) = editor(page, selection: NSRange(location: quoteEnd, length: 0))
        defer { window.close() }
        var end = quoteEnd
        for _ in 0..<4 {
            f.doCommand(by: #selector(NSResponder.moveRightAndModifySelection(_:)))
            XCTAssertEqual(f.selectedRange().location, quoteEnd, "the anchor stays")
            XCTAssertGreaterThan(NSMaxRange(f.selectedRange()), end)
            end = NSMaxRange(f.selectedRange())
        }
        XCTAssertFalse(unseen(f).contains(marksStart), "the block the selection reaches shows its marks")
        for _ in 0..<8 where f.selectedRange().length > 0 {
            f.doCommand(by: #selector(NSResponder.moveLeftAndModifySelection(_:)))
            XCTAssertEqual(f.selectedRange().location, quoteEnd, "the anchor stays")
        }
        f.doCommand(by: #selector(NSResponder.moveLeftAndModifySelection(_:)))
        XCTAssertEqual(f.selectedRange(), NSRange(location: quoteEnd - 1, length: 1))
    }

    func testVoiceOverReadsABlockWithHiddenMarksAsItsText() {
        let (_, f, window) = editor(page, selection: NSRange(location: pageText.length, length: 0))
        defer { window.close() }
        XCTAssertEqual(f.accessibilityValue(), "Title\n\nA quote\n\nbold it gone code link *\n\n```\nfence\n```\n\nLast")
    }

    func testShowingABlocksMarksMovesNothingAboveItNorChangesALinesHeight() throws {
        let (_, f, window) = editor(page, selection: NSRange(location: pageText.length, length: 0))
        defer { window.close() }
        let manager = try XCTUnwrap(f.textLayoutManager)
        func lines() -> [CGRect] {
            var out: [CGRect] = []
            manager.enumerateTextLayoutFragments(from: manager.documentRange.location, options: [.ensuresLayout]) { fragment in
                for line in fragment.textLineFragments { out.append(line.typographicBounds.offsetBy(dx: 0, dy: fragment.layoutFragmentFrame.minY)) }
                return true
            }
            return out
        }
        let before = lines()
        f.setSelectedRange(NSRange(location: marksStart + 10, length: 0))
        XCTAssertFalse(unseen(f).contains(marksStart), "the line of marks shows them")
        let after = lines()
        XCTAssertEqual(before.count, after.count)
        for (old, new) in zip(before, after) {
            XCTAssertEqual(old.minY, new.minY, accuracy: 0.01)
            XCTAssertEqual(old.height, new.height, accuracy: 0.01)
        }
    }

    func testTheFieldIsMeasuredAsItIsDrawnWithNoMarkShown() throws {
        let line = "# Title **bold** *it* ~~gone~~ `code` [link](https://example.com) \\*"
        let (node, f, window) = editor(line, selection: NSRange(location: 0, length: 0), focused: false)
        defer { window.close() }
        let engine = try XCTUnwrap(node.text)
        let base = Run(text: "", size: PageFacts.defaultRootFontSize, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        let measured = NSMutableAttributedString()
        for run in MarkupRuns.editor(line, base: base, atoms: MarkdownAtoms(), width: nil, font: { engine.font($0) }) {
            measured.append(NSAttributedString(string: run.text, attributes: [.font: engine.font(run)]))
        }
        let x = { (p: Int) in f.firstRect(forCharacterRange: NSRange(location: p, length: 0), actualRange: nil).minX }
        XCTAssertEqual(measured.size().width, x((line as NSString).length) - x(0), accuracy: 1)
    }

    func testTheDestinationTakesNoSpaceAndTheSourceStays() throws {
        let (_, f, window) = editor(selection: NSRange(location: 0, length: 0))
        defer { window.close() }
        XCTAssertEqual(f.string, source)
        let manager = try XCTUnwrap(f.textLayoutManager, "still TextKit 2")
        manager.ensureLayout(for: manager.documentRange)
        var lines = 0
        manager.enumerateTextLayoutFragments(from: manager.documentRange.location, options: [.ensuresLayout]) { lines += $0.textLineFragments.count; return true }
        XCTAssertEqual(lines, 1, "the destination is out of layout")
        let x = { (p: Int) in f.firstRect(forCharacterRange: NSRange(location: p, length: 0), actualRange: nil).minX }
        XCTAssertEqual(x(a), x(b), accuracy: 0.5)
        XCTAssertGreaterThan(x(b + 1), x(b))
        // Typed text never takes the hidden mark from the parenthesis before it.
        f.setSelectedRange(NSRange(location: b, length: 0))
        XCTAssertNil(f.typingAttributes[.markupHidden])
    }

    func testACaretStepsOverTheDestinationAndSitsAfterIt() {
        let (_, f, window) = editor(selection: NSRange(location: b, length: 0))
        defer { window.close() }
        f.doCommand(by: #selector(NSResponder.moveLeft(_:)))
        XCTAssertEqual(f.selectedRange(), NSRange(location: a - 1, length: 0), "one visible letter left")
        f.doCommand(by: #selector(NSResponder.moveRight(_:)))
        XCTAssertEqual(f.selectedRange(), NSRange(location: b, length: 0), "the label's end sits after the link")
        f.doCommand(by: #selector(NSResponder.moveRight(_:)))
        XCTAssertEqual(f.selectedRange(), NSRange(location: b + 1, length: 0))
        f.setSelectedRange(NSRange(location: b, length: 0))
        f.doCommand(by: #selector(NSResponder.moveWordLeft(_:)))
        XCTAssertEqual(f.selectedRange(), NSRange(location: a - 5, length: 0), "the label's last word")
        f.setSelectedRange(NSRange(location: b, length: 0))
        f.doCommand(by: #selector(NSResponder.moveLeftAndModifySelection(_:)))
        XCTAssertEqual(f.selectedRange(), NSRange(location: a - 1, length: b - a + 1), "a selection takes the letter too")
    }

    func testBackspaceAfterTheLinkDeletesTheLabelsLastLetterAsOneStep() throws {
        let (_, f, window) = editor(selection: NSRange(location: b, length: 0))
        defer { window.close() }
        f.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        let deleted = source.replacingOccurrences(of: "quote]", with: "quot]")
        XCTAssertEqual(f.string, deleted)
        XCTAssertEqual(f.selectedRange(), NSRange(location: a - 1, length: 0), "typing goes back into the label")
        f.breakUndoCoalescing()
        let manager = try XCTUnwrap(f.undoManager)
        manager.undo()
        XCTAssertEqual(f.string, source)
        manager.redo()
        XCTAssertEqual(f.string, deleted)
        f.setSelectedRange(NSRange(location: a - 1, length: 0))
        f.insertText("e", replacementRange: f.selectedRange())
        XCTAssertEqual(f.string, source)
    }

    func testDeletingAcrossTheDestinationKeepsItAndUndoesInOneStep() throws {
        let (_, f, window) = editor(selection: NSRange(location: a - 3, length: b - a + 4))
        defer { window.close() }
        var changes: [String] = []
        presenter.onInput = { _, value in changes.append(value) }
        f.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        let kept = "Ask about [Assistant qu" + destination + "and more."
        XCTAssertEqual(f.string, kept, "only the visible letters go")
        XCTAssertEqual(f.selectedRange(), NSRange(location: a - 3, length: 0))
        XCTAssertEqual(changes, [kept])
        try XCTUnwrap(f.undoManager).undo()
        XCTAssertEqual(f.string, source)
        // Typing over a selection of the destination alone lands after it.
        f.setSelectedRange(NSRange(location: a, length: b - a))
        f.insertText("!", replacementRange: f.selectedRange())
        XCTAssertEqual(f.string, "Ask about [Assistant quote" + destination + "! and more.")
    }

    func testDeletingOrReplacingAWholeLinkKeepsItsBracketAndDestination() throws {
        let link = "see [docs](http://x) now"
        let (_, f, window) = editor(link, selection: NSRange(location: 4, length: 16))
        defer { window.close() }
        f.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        XCTAssertEqual(f.string, "see [](http://x) now", "as the web editor leaves it")
        try XCTUnwrap(f.undoManager).undo()
        XCTAssertEqual(f.string, link)
        f.setSelectedRange(NSRange(location: 4, length: 16))
        f.insertText("Z", replacementRange: f.selectedRange())
        XCTAssertEqual(f.string, "see [Z](http://x) now")
        // Two links side by side: each keeps its own `[` and destination.
        let (_, g, other) = editor("[a](b)[c](d)", selection: NSRange(location: 1, length: 8))
        defer { other.close() }
        g.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        XCTAssertEqual(g.string, "[](b)[](d)")
    }

    func testDeletingBesideALinksBracketTakesTheGraphemePastIt() throws {
        let (_, f, window) = editor("see [docs](x)", selection: NSRange(location: 5, length: 0))
        defer { window.close() }
        f.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        XCTAssertEqual(f.string, "see[docs](x)", "Backspace after the `[` takes the space before it")
        XCTAssertEqual(f.selectedRange(), NSRange(location: 3, length: 0))
        try XCTUnwrap(f.undoManager).undo()
        XCTAssertEqual(f.string, "see [docs](x)")
        f.setSelectedRange(NSRange(location: 4, length: 0))
        f.doCommand(by: #selector(NSResponder.deleteForward(_:)))
        XCTAssertEqual(f.string, "see [ocs](x)", "Delete before the `[` takes the letter after it")
        XCTAssertEqual(f.selectedRange(), NSRange(location: 4, length: 0))
    }

    func testCopyOfALabelTakesItsBracketAndDestination() {
        let (_, f, window) = editor("x [a](b) y", selection: NSRange(location: 3, length: 1))
        defer { window.close() }
        f.copy(nil)
        XCTAssertEqual(NSPasteboard.general.string(forType: .string), "[a](b)")
    }

    func testACompositionOverADestinationKeepsItAndComposes() {
        let (_, f, window) = editor(selection: NSRange(location: a - 3, length: b - a + 4))
        defer { window.close() }
        f.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        XCTAssertTrue(f.hasMarkedText(), "the composition goes on")
        f.unmarkText()
        XCTAssertEqual(f.string, "Ask about [Assistant quに" + destination + "and more.")
    }

    func testCopyTakesTheDestinationAtTheSelectionsEdge() {
        let (_, f, window) = editor(selection: NSRange(location: a - 5, length: 5))
        defer { window.close() }
        f.copy(nil)
        XCTAssertEqual(NSPasteboard.general.string(forType: .string), "quote" + destination)
    }

    func testAccessibilityReadsTheTextWithoutTheDestination() {
        let (_, f, window) = editor(selection: NSRange(location: 0, length: 0))
        defer { window.close() }
        XCTAssertEqual(f.accessibilityValue(), "Ask about [Assistant quote and more.")
        XCTAssertEqual(f.accessibilityString(for: NSRange(location: a - 5, length: b - a + 14)), "quote and more")
        XCTAssertEqual(f.accessibilityAttributedString(for: NSRange(location: a - 5, length: b - a + 9))?.string, "quote and")
    }

    func testComposedTextBesideTheDestinationIsShown() {
        let (node, f, window) = editor(selection: NSRange(location: b, length: 0))
        defer { window.close() }
        f.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        XCTAssertNil(f.textStorage?.attribute(.markupHidden, at: b, effectiveRange: nil), "the composing text is drawn")
        f.unmarkText()
        node.restyleMarkup()
        XCTAssertEqual(f.string, "Ask about [Assistant quote" + destination + "に and more.")
        XCTAssertNotNil(f.textStorage?.attribute(.markupHidden, at: a, effectiveRange: nil))
        XCTAssertNil(f.textStorage?.attribute(.markupHidden, at: b, effectiveRange: nil))
    }

    /// The click that ends at `point` in `window`, or a further one of it.
    private func click(_ point: NSPoint, in window: NSWindow, count: Int) throws -> NSEvent {
        try XCTUnwrap(NSEvent.mouseEvent(with: .leftMouseDown, location: point, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber,
                                         context: nil, eventNumber: 0, clickCount: count, pressure: 1))
    }

    // AppKit's tracking of a press cannot run in a test: the first click is
    // the selection it places and its end; the second, where it lands.
    func testADoubleClickSelectsTheWordTheFirstClickWasOn() throws {
        let text = "First\n\nA **bold** word", b = (text as NSString).range(of: "bold").location
        let (_, f, window) = editor(text, selection: NSRange(location: 2, length: 0))
        defer { window.close() }
        let markup = try XCTUnwrap(f.markup)
        XCTAssertTrue(unseen(f).contains(b - 1))
        let letter = f.firstRect(forCharacterRange: NSRange(location: b, length: 1), actualRange: nil)
        let point = window.convertPoint(fromScreen: NSPoint(x: letter.midX, y: letter.midY))
        markup.pressing = true
        f.setSelectedRange(NSRange(location: b, length: 0))
        f.pressEnded(try click(point, in: window, count: 1))
        XCTAssertFalse(unseen(f).contains(b - 1), "the clicked block shows its marks")
        let under = { (event: NSEvent) in f.characterIndex(for: window.convertPoint(toScreen: event.locationInWindow)) }
        XCTAssertNotEqual(under(try click(point, in: window, count: 2)), b, "the marks moved the word from under the pointer")
        XCTAssertEqual(under(f.landing(try click(point, in: window, count: 2))), b)
        XCTAssertEqual(under(f.landing(try click(point, in: window, count: 3))), b, "and a triple click's")
    }

    func testStaleClickOriginDoesNotWarpALaterDoubleClick() throws {
        let text = "First\n\nA **bold** word", b = (text as NSString).range(of: "bold").location
        let (node, f, window) = editor(text, selection: NSRange(location: 2, length: 0))
        defer { window.close() }
        let markup = try XCTUnwrap(f.markup)
        let letter = f.firstRect(forCharacterRange: NSRange(location: b, length: 1), actualRange: nil)
        let point = window.convertPoint(fromScreen: NSPoint(x: letter.midX, y: letter.midY))
        func clickAt(timestamp: TimeInterval, count: Int, windowNumber: Int = window.windowNumber) throws -> NSEvent {
            try XCTUnwrap(NSEvent.mouseEvent(with: .leftMouseDown, location: point, modifierFlags: [], timestamp: timestamp,
                                             windowNumber: windowNumber, context: nil, eventNumber: 0, clickCount: count, pressure: 1))
        }
        func armClick(at timestamp: TimeInterval) throws {
            f.setSelectedRange(NSRange(location: 2, length: 0))
            markup.pressing = true
            f.setSelectedRange(NSRange(location: b, length: 0))
            f.pressEnded(try clickAt(timestamp: timestamp, count: 1))
        }

        // Stale timestamp past doubleClickInterval leaves the click untouched.
        try armClick(at: 10.0)
        let late = try clickAt(timestamp: 10.0 + NSEvent.doubleClickInterval + 0.5, count: 2)
        XCTAssertEqual(f.landing(late).locationInWindow, late.locationInWindow, "expired click interval")

        // Different window number leaves the click untouched.
        let otherWindow = try clickAt(timestamp: 10.05, count: 2, windowNumber: window.windowNumber + 99)
        XCTAssertEqual(f.landing(otherWindow).locationInWindow, otherWindow.locationInWindow, "other window")

        // Resign + non-delivered focus click clears `clicked` so click 2 is not warped.
        window.makeFirstResponder(nil)
        window.makeFirstResponder(f)
        f.focusedByPress()
        let afterBlur = try clickAt(timestamp: 10.06, count: 2)
        XCTAssertEqual(f.landing(afterBlur).locationInWindow, afterBlur.locationInWindow, "cleared across blur/focus click")
        waitFor("focus press to end") { f.markup?.pressing == false }

        // A text change clears `clicked`.
        try armClick(at: 20.0)
        f.insertText("x", replacementRange: NSRange(location: 0, length: 0))
        node.textDidChange(Notification(name: NSText.didChangeNotification, object: f))
        let afterEdit = try clickAt(timestamp: 20.05, count: 2)
        XCTAssertEqual(f.landing(afterEdit).locationInWindow, afterEdit.locationInWindow, "cleared after text edit")
    }

    func testAnEarlierUndeliveredFocusClickDoesNotEndANewerPress() throws {
        let (_, f, window) = editor(page, selection: NSRange(location: pageText.length, length: 0))
        defer { window.close() }
        f.focusedByPress()
        var pressingAfterFirstTurn: Bool?
        DispatchQueue.main.async { pressingAfterFirstTurn = f.markup?.pressing }
        f.focusedByPress()
        waitFor("the newer focus press to end") { f.markup?.pressing == false }
        XCTAssertEqual(pressingAfterFirstTurn, true, "press1's queued turn must not clear press2")
    }

    func testHiddenOpenersAfterSpacesWrapAtWordBoundaries() throws {
        func drawnLines(_ text: String, width: CGFloat, size: CGFloat) throws -> [String] {
            let (node, f, window) = editor(text, selection: NSRange(location: 0, length: 0), focused: false)
            defer { window.close() }
            node.style["font_size"] = .number(Double(size))
            node.frame = NSRect(x: 0, y: 0, width: width, height: 400)
            node.styleTextArea()
            let manager = try XCTUnwrap(f.textLayoutManager)
            manager.ensureLayout(for: manager.documentRange)
            var out: [String] = []
            manager.enumerateTextLayoutFragments(from: manager.documentRange.location, options: [.ensuresLayout]) { fragment in
                guard let p = fragment.textElement as? NSTextParagraph else { return true }
                let s = p.attributedString.string as NSString
                for line in fragment.textLineFragments {
                    let raw = s.substring(with: line.characterRange)
                    out.append(raw.replacingOccurrences(of: "\u{2060}", with: "").replacingOccurrences(of: "\u{200B}", with: ""))
                }
                return true
            }
            return out
        }
        let stress = "Some **bold**, *italic* and `code` with [a link](https://example.com)."
        let stressPlain = "Some bold, italic and code with a link."
        let gotStress = try drawnLines(stress, width: 100, size: 14)
        XCTAssertFalse(gotStress.contains { $0.hasSuffix("itali") }, "must not split 'italic' mid-word: \(gotStress)")
        XCTAssertEqual(gotStress.joined(), stressPlain)
        XCTAssertTrue(gotStress.dropLast().allSatisfy { $0.hasSuffix(" ") }, "every wrap falls at a space: \(gotStress)")

        let links = "Some [bold](https://example.com), [italic](https://example.com) and [code](https://example.com) with [a link](https://example.com)."
        XCTAssertEqual(try drawnLines(links, width: 100, size: 14),
                       try drawnLines(stressPlain, width: 100, size: 14),
                       "hidden link openers after spaces wrap identically to plain text")

        let words = "alpha **beta** **gamma** **delta** **epsilon** **zeta** omega"
        let wordsPlain = "alpha beta gamma delta epsilon zeta omega"
        let gotWords = try drawnLines(words, width: 100, size: 12)
        let plainWords = try drawnLines(wordsPlain, width: 100, size: 12)
        XCTAssertEqual(gotWords, plainWords, "TextKit 2 wraps formatted words identically to shown text")

        // CoreText TextEngine over MarkupRuns.editor matches plain-text wrapping too.
        let (node, _, window) = editor(words, selection: NSRange(location: 0, length: 0), focused: false)
        defer { window.close() }
        let engine = try XCTUnwrap(node.text)
        let base = Run(text: "", size: 12, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        let editorRuns = MarkupRuns.editor(words, base: base, atoms: MarkdownAtoms(), width: 100, reveal: nil, font: { engine.font($0) })
        let editorSpec = Spec(runs: editorRuns, align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0, direction: 0, whiteSpace: 1, strut: base)
        var plainBase = base; plainBase.text = wordsPlain
        let plainSpec = Spec(runs: [plainBase], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0, direction: 0, whiteSpace: 1, strut: base)
        let editorPara = engine.paragraph(editorSpec, width: 100)
        let plainPara = engine.paragraph(plainSpec, width: 100)
        XCTAssertEqual(editorPara.lines.count, plainPara.lines.count, "CoreText editor measure breaks at word boundaries")
        XCTAssertEqual(editorPara.height, plainPara.height, accuracy: 0.5)

        // Mid-word syntax and punctuation stay glued (no break inside `unbelievable` or before `.`).
        let glued = try drawnLines("aa un**believ**able **bold**.", width: 85, size: 14)
        XCTAssertTrue(glued.contains { $0.contains("unbelievable") }, "mid-word syntax must not split word: \(glued)")
        XCTAssertTrue(glued.contains { $0.contains("bold.") }, "punctuation after closer must not split: \(glued)")

        // Visible-text breaks after hyphens and between ideographs survive hidden marks.
        XCTAssertEqual(try drawnLines("甲**乙**丙", width: 22, size: 16), ["甲", "乙", "丙"])
        XCTAssertEqual(try drawnLines("pre-**formatted**", width: 70, size: 14), ["pre-", "formatted"])
        XCTAssertEqual(try drawnLines("[pre-](https://example.com)formatted", width: 70, size: 14), ["pre-", "formatted"])
    }

    func testFocusHandlerScriptedSelectionAtZeroSurvivesFocusClick() throws {
        let (node, f, window) = editor("# Heading", selection: NSRange(location: 5, length: 0), focused: false)
        defer { window.close() }
        node.props["id"] = "editor"
        presenter.views[node.id] = node
        XCTAssertTrue(unseen(f).contains(0))
        let press = try currentClick(f, window)
        // Simulate a focus click whose `focus` handler calls `setSelectionRange("editor", 0, 0)`.
        window.makeFirstResponder(f)
        XCTAssertEqual(f.markup?.pressing, true)
        presenter.fieldSelections.setSelectionRange(["editor", 0, 0])
        XCTAssertEqual(f.selectedRange(), NSRange(location: 0, length: 0), "scripted offset 0 stays at 0 while pressing")
        // `fields.pressing` restores the scripted selection after tracking, before `pressEnded`.
        presenter.fieldSelections.pressing(node, press) {
            f.setSelectedRange(NSRange(location: 5, length: 0))
        }
        XCTAssertEqual(f.selectedRange(), NSRange(location: 0, length: 0), "restored scripted offset stays at 0")
        f.pressEnded(press)
        XCTAssertEqual(f.selectedRange(), NSRange(location: 0, length: 0), "pressEnded preserves scripted offset 0")
        XCTAssertFalse(unseen(f).contains(0), "heading marks show after press end")
        f.insertText("X", replacementRange: f.selectedRange())
        XCTAssertEqual(f.string, "X# Heading", "typing goes before `#`")
    }

    func testRestyleDuringPressKeepsPrePressRevealFrozenUntilRelease() throws {
        let (node, f, window) = editor(page, selection: NSRange(location: pageText.length, length: 0))
        defer { window.close() }
        XCTAssertTrue(unseen(f).contains(0), "heading starts hidden while caret is on Last")
        let press = try currentClick(f, window)
        f.markup?.pressing = true
        // Dragging into the heading moves live selection, then a style/ink update restyles mid-press.
        f.setSelectedRange(NSRange(location: 3, length: 2))
        node.style["text_color"] = .string("#224466")
        node.styleTextArea()
        XCTAssertTrue(unseen(f).contains(0), "style pass during press must not reveal heading before release")
        f.pressEnded(press)
        XCTAssertFalse(unseen(f).contains(0), "heading reveals once press ends")
    }

    func testCopyAtABlockBoundaryDoesNotTakeTheNextBlocksHiddenSyntax() {
        let cases: [(String, NSRange, String)] = [
            ("one\n# Title", NSRange(location: 0, length: 4), "one\n"),
            ("First\n# Heading", NSRange(location: 0, length: 6), "First\n"),
            ("# Title\n**bold**", NSRange(location: 0, length: 8), "# Title\n"),
            ("First\n\n> A quote", NSRange(location: 0, length: 7), "First\n\n"),
            ("**bold**\nNext", NSRange(location: 8, length: 5), "\nNext"),
        ]
        for (text, sel, expected) in cases {
            let (_, f, window) = editor(text, selection: sel)
            defer { window.close() }
            f.copy(nil)
            XCTAssertEqual(NSPasteboard.general.string(forType: .string), expected, "copy \(sel) in \(text.debugDescription)")
        }
    }

    func testAPressOnHiddenSyntaxCanonicalizesPastItRegardlessOfPriorCaret() throws {
        // Caret left at 0 in `# Title`, blurred, then pressed with hits at 0, 1, or 2.
        for hit in [0, 1, 2] {
            let (_, f, window) = editor("# Title", selection: NSRange(location: 0, length: 0))
            defer { window.close() }
            window.makeFirstResponder(nil)
            XCTAssertTrue(unseen(f).contains(0))
            let press = try currentClick(f, window)
            window.makeFirstResponder(f)
            XCTAssertEqual(f.markup?.pressing, true)
            XCTAssertTrue(unseen(f).contains(0), "focus click keeps `# ` hidden until release")
            f.setSelectedRange(NSRange(location: hit, length: 0))
            f.pressEnded(press)
            XCTAssertEqual(f.selectedRange(), NSRange(location: 2, length: 0), "hit \(hit) lands before T, never before # or after T")
            f.insertText("X", replacementRange: f.selectedRange())
            XCTAssertEqual(f.string, "# XTitle", "hit \(hit) types before T")
        }
        // Caret left at `T` on line 2, blurred, then pressed at `#` (hit 6 or 7): stays before `T`, never jumps to line 1.
        for hit in [6, 7] {
            let (_, f, window) = editor("First\n# Title", selection: NSRange(location: 8, length: 0))
            defer { window.close() }
            window.makeFirstResponder(nil)
            let press = try currentClick(f, window)
            window.makeFirstResponder(f)
            XCTAssertEqual(f.markup?.pressing, true)
            f.setSelectedRange(NSRange(location: hit, length: 0))
            f.pressEnded(press)
            XCTAssertEqual(f.selectedRange(), NSRange(location: 8, length: 0), "hit \(hit) stays before T")
        }
    }

    func testCollapsingSelectAllOnTwoThousandHeadingsRestylesInOneEdit() {
        let big = (0..<2_000).map { "# Heading \($0)" }.joined(separator: "\n\n")
        let (node, f, window) = editor(big, selection: NSRange(location: 0, length: (big as NSString).length))
        defer { window.close() }
        let edited = Edits(f.textStorage!)
        f.setSelectedRange(NSRange(location: 2, length: 0))
        XCTAssertEqual(edited.ranges.count, 1, "document-wide collapse falls back to one edit: \(edited.ranges.count)")
        XCTAssertEqual(edited.ranges.first, NSRange(location: 0, length: f.textStorage!.length))
        let collapsed = attributeRuns(f)
        node.restyleMarkup()
        let whole = attributeRuns(f)
        XCTAssertEqual(collapsed.map(\.0), whole.map(\.0))
        for (a, b) in zip(collapsed, whole) { XCTAssertEqual(a.1, b.1, "at \(a.0)") }
    }

    func testAnUnfocusedEditorKeepsAnAtomsCheckedSelection() throws {
        let cite = "[Quote](t3-citation:1)"
        let text = "# Heading\n\nAsk " + cite + " now"
        let atomRange = (text as NSString).range(of: cite)
        let (node, f, window) = editor(text, selection: atomRange)
        defer { window.close() }
        node.applyProps(set: [
            "atoms": #"[{"name":"citation","link":"t3-citation:"}]"#,
            "atomFaces": #"[{"source":"[Quote](t3-citation:1)","label":"A quote","icon":"","title":""}]"#,
            "atomStyles": ##"{"citation":[[47,"#ffffff"]],"citation:checked":[[226,"#ff0000"],[225,2],[227,-2],[47,"#ffffff"]]}"##,
        ], clear: [])
        node.restyleMarkup()
        window.makeFirstResponder(nil)
        XCTAssertTrue(unseen(f).contains(0), "unfocused editor hides the heading's `# `")
        let atom = try XCTUnwrap(f.textStorage?.attribute(.markupAtom, at: atomRange.location, effectiveRange: nil) as? MarkupAtom)
        XCTAssertTrue(atom.selected, "exact atom selection stays selected while unfocused")
        XCTAssertTrue(atom.exact, "exact atom selection keeps its :checked outline while unfocused")
    }

    /// A click on an inline atom pill goes through `AtomCatcher`, which must
    /// freeze its owning editor's reveal before dispatching `pointerdown`
    /// (so a handler moving selection cannot shift the pill out from under the
    /// hit test, and selecting the pill does not reveal marks on mouse-down),
    /// then thaw on mouse-up or cancellation.
    func testAtomCatcherFreezesRevealBeforePointerDownAndThawsOnUpOrCancel() throws {
        let cite = "[Quote](t3-citation:1)"
        let text = "# Title\n\nA **bold** " + cite + " end"
        let ns = text as NSString
        let boldMark = ns.range(of: "**").location
        let atomRange = ns.range(of: cite)
        let (node, f, window) = editor(text, selection: NSRange(location: 2, length: 0))
        defer { window.close() }
        node.handlers.insert("pointerdown")
        node.handlers.insert("pointerup")
        node.applyProps(set: [
            "atoms": #"[{"name":"citation","link":"t3-citation:"}]"#,
            "atomFaces": #"[{"source":"[Quote](t3-citation:1)","label":"A quote","icon":"","title":""}]"#,
        ], clear: [])
        node.restyleMarkup()
        f.layoutSubtreeIfNeeded()
        XCTAssertTrue(unseen(f).contains(boldMark), "`**` starts hidden while caret is in heading")

        let hit = try XCTUnwrap(f.atomFrames().first)
        let catcher = try XCTUnwrap(f.atomHit(f.convert(NSPoint(x: hit.frame.minX + 2, y: hit.frame.midY), to: f.superview)))
        XCTAssertTrue(catcher is AtomCatcher)
        let point = f.convert(NSPoint(x: hit.frame.minX + 2, y: hit.frame.midY), to: nil)
        func mouse(_ type: NSEvent.EventType, number: Int) throws -> NSEvent {
            try XCTUnwrap(NSEvent.mouseEvent(with: type, location: point, modifierFlags: [],
                                             timestamp: ProcessInfo.processInfo.systemUptime,
                                             windowNumber: window.windowNumber, context: nil,
                                             eventNumber: number, clickCount: 1, pressure: 1))
        }

        // Case 1: holding mouse on the pill selects it without revealing `**` until mouse-up.
        catcher.mouseDown(with: try mouse(.leftMouseDown, number: 201))
        XCTAssertEqual(f.selectedRange(), atomRange)
        XCTAssertEqual(f.markup?.pressing, true, "AtomCatcher freezes reveal while mouse is held")
        XCTAssertTrue(unseen(f).contains(boldMark), "`**` stays hidden on mouse-down")
        catcher.mouseUp(with: try mouse(.leftMouseUp, number: 201))
        XCTAssertEqual(f.markup?.pressing, false, "mouse-up thaws")
        XCTAssertFalse(unseen(f).contains(boldMark), "`**` reveals on mouse-up")

        // Case 2: a `pointerdown` handler moving selection into `**bold**` must
        // not shift the pill before `pressAtom` hit-tests the original point.
        f.setSelectedRange(NSRange(location: 2, length: 0))
        XCTAssertTrue(unseen(f).contains(boldMark))
        presenter.onPointer = { [weak self] _, kind, _ in
            guard kind == .down, let self else { return }
            self.presenter.fieldSelections.setSelectionRange(["editor", boldMark + 3, boldMark + 3])
        }
        catcher.mouseDown(with: try mouse(.leftMouseDown, number: 202))
        XCTAssertEqual(f.selectedRange(), atomRange, "pill stays under original point so pressAtom still hits it")
        XCTAssertTrue(unseen(f).contains(boldMark), "`**` stays hidden while held")
        catcher.mouseUp(with: try mouse(.leftMouseUp, number: 202))
        XCTAssertEqual(f.markup?.pressing, false)
        XCTAssertFalse(unseen(f).contains(boldMark))

        // Case 3: cancellation (`systemCancel` and `endPresses`) thaws the freeze.
        presenter.onPointer = nil
        f.setSelectedRange(NSRange(location: 2, length: 0))
        XCTAssertTrue(unseen(f).contains(boldMark))
        catcher.mouseDown(with: try mouse(.leftMouseDown, number: 203))
        XCTAssertEqual(f.markup?.pressing, true)
        XCTAssertTrue(unseen(f).contains(boldMark))
        presenter.mouseLayoutPan.systemCancel()
        XCTAssertEqual(f.markup?.pressing, false, "systemCancel thaws AtomCatcher press")
        XCTAssertFalse(unseen(f).contains(boldMark))

        f.setSelectedRange(NSRange(location: 2, length: 0))
        catcher.mouseDown(with: try mouse(.leftMouseDown, number: 204))
        XCTAssertEqual(f.markup?.pressing, true)
        XCTAssertTrue(unseen(f).contains(boldMark))
        presenter.endPresses(in: window)
        XCTAssertEqual(f.markup?.pressing, false, "endPresses thaws AtomCatcher press")
        XCTAssertFalse(unseen(f).contains(boldMark))
    }

    /// A scripted caret placed inside hidden syntax while reveal is frozen
    /// must type at that accepted offset rather than redirecting past the
    /// syntax, while collapsed insertion inside a link destination still
    /// redirects past the destination.
    func testTypingAtScriptedCaretInsideHiddenSyntaxWhilePressingInsertsAtAcceptedOffset() throws {
        let (node, f, window) = editor("**bold**", selection: NSRange(location: 4, length: 0), focused: false)
        defer { window.close() }
        node.props["id"] = "editor"
        presenter.views[node.id] = node
        XCTAssertTrue(unseen(f).contains(0))
        let press = try currentClick(f, window)
        window.makeFirstResponder(f)
        XCTAssertEqual(f.markup?.pressing, true)
        presenter.fieldSelections.setSelectionRange(["editor", 1, 1])
        XCTAssertEqual(f.selectedRange(), NSRange(location: 1, length: 0))
        XCTAssertTrue(unseen(f).contains(0), "reveal stays frozen while pressing")
        let storage = try XCTUnwrap(f.textStorage)
        let markup = try XCTUnwrap(f.markup)
        XCTAssertNil(markup.rewrite(NSRange(location: 1, length: 0), with: "X", selection: NSRange(location: 1, length: 0), in: storage),
                     "collapsed insertion inside ordinary hidden syntax must not redirect past the stars")
        f.insertText("X", replacementRange: f.selectedRange())
        XCTAssertEqual(f.string, "*X*bold**")
        f.pressEnded(press)
        XCTAssertEqual(f.selectedRange(), NSRange(location: 2, length: 0), "releasing after typing keeps caret after X")
        XCTAssertFalse(unseen(f).contains(0), "marks reveal once press ends")

        // Collapsed insertion inside a hidden link destination still redirects past it.
        let (_, linkField, linkWindow) = editor("see [a](https://example.com) end", selection: NSRange(location: 0, length: 0))
        defer { linkWindow.close() }
        let linkStorage = try XCTUnwrap(linkField.textStorage)
        let linkMarkup = try XCTUnwrap(linkField.markup)
        let dest = ("see [a](https://example.com) end" as NSString).range(of: "](https://example.com)")
        let rewritten = try XCTUnwrap(linkMarkup.rewrite(NSRange(location: dest.location + 3, length: 0), with: "X",
                                                         selection: NSRange(location: dest.location + 3, length: 0), in: linkStorage))
        XCTAssertEqual(rewritten.edits.first?.range, NSRange(location: NSMaxRange(dest), length: 0))
    }

    /// Stacking two content-sized Markdown fields where blurring the upper
    /// field collapses a wrapped heading must not shift the lower field upward
    /// before AppKit hit-tests a click on the lower field's first line.
    @MainActor func testClickingLowerFieldBelowWrappedHeadingDoesNotShiftTargetBeforeHitTest() throws {
        _ = NSApplication.shared
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let session = ExactApp.shared.makeSession(label: "stacked-blur-click")
        defer { session.destroy() }
        let bounds = NSRect(x: 0, y: 0, width: 320, height: 1600)
        let window = NSWindow(contentRect: bounds, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = ExactView(session: session)
        defer { window.makeFirstResponder(nil); window.close() }
        XCTAssertNil(session.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)
        let upperNode = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let lowerNode = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized-tall-leading" })
        let upper = try XCTUnwrap(upperNode.textArea as? TextArea)
        let lower = try XCTUnwrap(lowerNode.textArea as? TextArea)
        window.contentView?.layoutSubtreeIfNeeded()

        let unfocusedUpperHeight = upperNode.layoutBounds.height
        let unfocusedLowerY = lowerNode.frame.minY

        // Focus the heading in the upper field so `# ` wraps it to 2 lines and pushes the lower field down.
        XCTAssertTrue(window.makeFirstResponder(upper))
        upper.setSelectedRange(NSRange(location: 2, length: 0))
        let wrappedUpperHeight = upperNode.layoutBounds.height
        let pushedLowerY = lowerNode.frame.minY
        XCTAssertGreaterThan(wrappedUpperHeight, unfocusedUpperHeight + 10, "upper heading wraps while focused")
        XCTAssertGreaterThan(pushedLowerY, unfocusedLowerY + 10, "lower field is pushed down")

        // Pick a window point over "heading" on line 1 of the lower field while the upper field is wrapped.
        let headingRange = (lower.string as NSString).range(of: "heading")
        let firstLineRect = lower.firstRect(forCharacterRange: NSRange(location: headingRange.location, length: 1), actualRange: nil)
        let screenPoint = NSPoint(x: firstLineRect.midX, y: firstLineRect.midY)
        let windowPoint = window.convertPoint(fromScreen: screenPoint)
        let expectedChar = lower.characterIndex(for: screenPoint)
        XCTAssertTrue(NSLocationInRange(expectedChar, headingRange), "point hits line 1 heading before click")

        let clickEvent = try XCTUnwrap(NSEvent.mouseEvent(with: .leftMouseDown, location: windowPoint, modifierFlags: [],
                                                          timestamp: ProcessInfo.processInfo.systemUptime,
                                                          windowNumber: window.windowNumber, context: nil,
                                                          eventNumber: 77, clickCount: 1, pressure: 1))
        NSApp.postEvent(clickEvent, atStart: true)
        let current = try XCTUnwrap(NSApp.nextEvent(matching: .leftMouseDown, until: .distantPast, inMode: .default, dequeue: true))
        addTeardownBlock {
            let other = NSEvent.otherEvent(with: .applicationDefined, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0,
                                           context: nil, subtype: 0, data1: 0, data2: 0)!
            NSApp.postEvent(other, atStart: true)
            _ = NSApp.nextEvent(matching: .applicationDefined, until: .distantPast, inMode: .default, dequeue: true)
        }

        // Simulate AppKit focusing the clicked lower field before calling its `mouseDown`.
        XCTAssertTrue(window.makeFirstResponder(lower))
        XCTAssertEqual(lowerNode.frame.minY, pushedLowerY, accuracy: 0.5,
                       "lower field must not shift upward during blur before mouseDown hit-tests it")
        let hitAfterFocus = lower.characterIndex(for: window.convertPoint(toScreen: current.locationInWindow))
        XCTAssertEqual(hitAfterFocus, expectedChar, "click still lands on line 1 heading, not line 2")

        // Finish the click on the lower field: upper field collapses and hides `# `, and double-click still maps to line 1.
        lower.setSelectedRange(NSRange(location: hitAfterFocus, length: 0))
        lower.pressEnded(current)
        XCTAssertEqual(upper.markup?.pressing, false, "upper field thaws after lower press ends")
        XCTAssertTrue(unseen(upper).contains(0), "upper field hides `# ` once press ends")
        XCTAssertEqual(upperNode.layoutBounds.height, unfocusedUpperHeight, accuracy: 1.0, "upper field collapses back to 1 line")
        XCTAssertEqual(lowerNode.frame.minY, unfocusedLowerY, accuracy: 1.0, "lower field moves up after release")

        let doubleClick = try XCTUnwrap(NSEvent.mouseEvent(with: .leftMouseDown, location: current.locationInWindow, modifierFlags: [],
                                                           timestamp: current.timestamp + 0.05,
                                                           windowNumber: window.windowNumber, context: nil,
                                                           eventNumber: 78, clickCount: 2, pressure: 1))
        let landed = lower.landing(doubleClick)
        let hitOnDoubleClick = lower.characterIndex(for: window.convertPoint(toScreen: landed.locationInWindow))
        XCTAssertEqual(hitOnDoubleClick, expectedChar, "double-click landing compensates for upper blur reflow too")

        // Undelivered focus click (no `mouseDown` arrives): both fields thaw on the next turn.
        let reset = try XCTUnwrap(NSEvent.otherEvent(with: .applicationDefined, location: .zero, modifierFlags: [], timestamp: 0,
                                                     windowNumber: 0, context: nil, subtype: 0, data1: 0, data2: 0))
        NSApp.postEvent(reset, atStart: true)
        _ = NSApp.nextEvent(matching: .applicationDefined, until: .distantPast, inMode: .default, dequeue: true)
        XCTAssertTrue(window.makeFirstResponder(upper))
        upper.setSelectedRange(NSRange(location: 2, length: 0))
        XCTAssertEqual(lowerNode.frame.minY, pushedLowerY, accuracy: 0.5)
        NSApp.postEvent(clickEvent, atStart: true)
        _ = try XCTUnwrap(NSApp.nextEvent(matching: .leftMouseDown, until: .distantPast, inMode: .default, dequeue: true))
        XCTAssertTrue(window.makeFirstResponder(lower))
        XCTAssertEqual(lowerNode.frame.minY, pushedLowerY, accuracy: 0.5, "deferred during undelivered focus click")
        waitFor("undelivered focus click thaws lower and upper") {
            lower.markup?.pressing == false && upper.markup?.pressing == false
        }
        XCTAssertEqual(upperNode.layoutBounds.height, unfocusedUpperHeight, accuracy: 1.0)
        XCTAssertEqual(lowerNode.frame.minY, unfocusedLowerY, accuracy: 1.0)
    }

    /// Reviewer A #1: starting macOS composition with an explicit replacementRange
    /// that crosses hidden source outside the caret's block must preserve hidden
    /// source (only deleting visible parts) and compose at the resulting caret.
    func testCompositionWithExplicitReplacementRangePreservesHiddenSource() {
        let text = "# Old\n\nTail"
        let (_, f, window) = editor(text, selection: NSRange(location: 7, length: 0))
        defer { window.close() }
        XCTAssertTrue(unseen(f).contains(0), "`# ` is hidden while caret is in Tail")
        f.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0),
                        replacementRange: NSRange(location: 0, length: (text as NSString).length))
        XCTAssertTrue(f.hasMarkedText(), "composition runs at the rewritten caret")
        f.unmarkText()
        XCTAssertEqual(f.string, "# に", "explicit full-buffer composition from Tail keeps `# `")

        // Explicit replacementRange covering ONLY hidden syntax preserves it and composes after it.
        let (_, f2, window2) = editor(text, selection: NSRange(location: 7, length: 0))
        defer { window2.close() }
        f2.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0),
                         replacementRange: NSRange(location: 0, length: 2))
        XCTAssertTrue(f2.hasMarkedText())
        f2.unmarkText()
        XCTAssertEqual(f2.string, "# にOld\n\nTail", "composition over hidden-only range keeps `# `")
    }

    /// Reviewer A #3: an app value update arriving during a press must carry
    /// the frozen reveal through the same text edit so the pressed block stays
    /// revealed (and hidden blocks stay hidden) in both drawing and measurement.
    func testAppValueUpdateDuringPressCarriesFrozenRevealForDrawingAndMeasurement() throws {
        let initial = "# H\n\n**bold**"
        let updated = "# Hxy\n\n**bold**"
        let (node, f, window) = editor(initial, selection: NSRange(location: 5, length: 0))
        defer { window.close() }
        let markup = try XCTUnwrap(f.markup)
        let boldBefore = (initial as NSString).range(of: "**").location
        XCTAssertTrue(unseen(f).contains(0), "`# ` starts hidden")
        XCTAssertFalse(unseen(f).contains(boldBefore), "`**` starts revealed")

        markup.pressing = true
        node.applyTextArea(value: updated)
        XCTAssertEqual(f.string, updated)
        XCTAssertEqual(f.selectedRange(), NSRange(location: 7, length: 0), "live caret carried from 5 to 7")
        let boldAfter = (updated as NSString).range(of: "**").location
        XCTAssertTrue(unseen(f).contains(0), "`# ` stays hidden after value update during press")
        XCTAssertFalse(unseen(f).contains(boldAfter), "`**` stays revealed after value update during press")

        // Measurement must agree with the carried frozen reveal (`**` shown, `# ` hidden).
        let engine = try XCTUnwrap(node.text)
        var text = updated
        let measuredWidth: CGFloat = text.withUTF8 { bytes in
            var run = ExactTextRun()
            run.text = bytes.baseAddress; run.len = bytes.count
            run.font_size = Float(PageFacts.defaultRootFontSize); run.font_weight = 400; run.font_stretch = 100
            var strut = run; strut.text = nil; strut.len = 0
            return withUnsafePointer(to: &run) { ptr in
                var req = ExactMeasureRequest()
                req.view = node.id; req.runs = ptr; req.count = 1; req.strut = strut
                req.width = -1; req.height = -1; req.white_space = 1; req.markup = 2
                return CGFloat(engine.measure(req).width)
            }
        }
        let expectedWidth = MarkupRuns.editor(updated,
                                              base: Run(text: "", size: PageFacts.defaultRootFontSize, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0),
                                              atoms: MarkdownAtoms(), width: nil, reveal: NSRange(location: 7, length: 0),
                                              font: { engine.font($0) })
        let expectedSpec = Spec(runs: expectedWidth, align: 0, lineClamp: 0, color: [0, 0, 0, 255],
                                overflowWrap: 1, direction: 0, whiteSpace: 1,
                                strut: Run(text: "", size: PageFacts.defaultRootFontSize, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0))
        let expectedP = engine.paragraph(expectedSpec, width: .greatestFiniteMagnitude)
        XCTAssertEqual(measuredWidth, expectedP.width, accuracy: 0.5,
                       "measurement during press uses carried frozen reveal offset 7")
        markup.pressing = false
    }

    /// Reviewer B #2: press placement across adjacent hidden syntax, task
    /// checkbox prefixes, and inline atoms must land after all contiguous
    /// non-visible prefixes rather than stopping inside a task box or before `**`.
    func testPressPlacementStepsPastHiddenSyntaxTaskPrefixAndAtomCombinations() throws {
        // 1. `> - [ ] task`: hidden `> ` followed by task `- [ ] `.
        do {
            let text = "First\n\n> - [ ] task"
            let (_, f, window) = editor(text, selection: NSRange(location: 0, length: 0))
            defer { window.close() }
            let storage = try XCTUnwrap(f.textStorage), markup = try XCTUnwrap(f.markup)
            let taskWord = (text as NSString).range(of: "task").location
            XCTAssertEqual(markup.place(NSRange(location: 7, length: 0), from: NSRange(location: 0, length: 0), in: storage, press: true),
                           NSRange(location: taskWord, length: 0), "press on hidden `> ` before task box lands at `task`")
        }
        // 2. `- [ ] **bold**`: task `- [ ] ` followed by hidden `**`.
        do {
            let text = "First\n\n- [ ] **bold**"
            let (_, f, window) = editor(text, selection: NSRange(location: 0, length: 0))
            defer { window.close() }
            let storage = try XCTUnwrap(f.textStorage), markup = try XCTUnwrap(f.markup)
            let boldWord = (text as NSString).range(of: "bold").location
            XCTAssertEqual(markup.place(NSRange(location: 7, length: 0), from: NSRange(location: 0, length: 0), in: storage, press: true),
                           NSRange(location: boldWord, length: 0), "press on task box before hidden `**` lands at `bold`")
        }
        // 3. `> - [ ] **bold**`: hidden `> `, task `- [ ] `, and hidden `**`.
        do {
            let text = "First\n\n> - [ ] **bold**"
            let (_, f, window) = editor(text, selection: NSRange(location: 0, length: 0))
            defer { window.close() }
            let storage = try XCTUnwrap(f.textStorage), markup = try XCTUnwrap(f.markup)
            let boldWord = (text as NSString).range(of: "bold").location
            XCTAssertEqual(markup.place(NSRange(location: 7, length: 0), from: NSRange(location: 0, length: 0), in: storage, press: true),
                           NSRange(location: boldWord, length: 0), "press on `> ` before task + `**` lands at `bold`")
        }
        // 4. `[Quote](t3-citation:1)**bold**`: press inside atom followed by hidden `**`.
        do {
            let text = "First\n\n[Quote](t3-citation:1)**bold**"
            let (node, f, window) = editor(text, selection: NSRange(location: 0, length: 0))
            defer { window.close() }
            node.props["atoms"] = #"[{"name":"citation","link":"t3-citation:"}]"#
            node.props["atomFaces"] = #"[{"source":"[Quote](t3-citation:1)","label":"Quote","icon":"","title":""}]"#
            node.restyleMarkup()
            let storage = try XCTUnwrap(f.textStorage), markup = try XCTUnwrap(f.markup)
            let boldWord = (text as NSString).range(of: "bold").location
            XCTAssertEqual(markup.place(NSRange(location: 8, length: 0), from: NSRange(location: 0, length: 0), in: storage, press: true),
                           NSRange(location: boldWord, length: 0), "press inside atom before hidden `**` lands at `bold`")
        }
    }

    /// A rewrite rejected by `maxlength` leaves the entire source and caret
    /// intact rather than deleting a trailing part before failing the insertion.
    func testMaxlengthRejectedWholeBufferReplacementPreservesSource() throws {
        let initial = "a\n# b\nc"
        let (node, f, window) = editor(initial, selection: NSRange(location: 6, length: 0))
        defer { window.close() }
        node.props["maxlength"] = "7"
        XCTAssertTrue(unseen(f).contains(2), "`# ` is hidden while caret is on `c`")

        // Replacing all 7 code units with 7 code units would keep `# ` (9 total > 7): reject whole edit.
        f.insertText("1234567", replacementRange: NSRange(location: 0, length: (initial as NSString).length))
        XCTAssertEqual(f.string, initial, "rejected replacement must not partially delete `b\\nc`")
        XCTAssertEqual(f.selectedRange(), NSRange(location: 6, length: 0), "caret stays intact after rejected replacement")

        // A replacement whose complete rewritten length fits `maxlength` succeeds and keeps `# `.
        f.insertText("12345", replacementRange: NSRange(location: 0, length: (initial as NSString).length))
        XCTAssertEqual(f.string, "12345# ", "complete rewritten length 7 fits maxlength 7")
        XCTAssertEqual(f.selectedRange(), NSRange(location: 5, length: 0))

        // An over-long authored value may still shrink via a multi-part rewrite (9 -> 8).
        let overlong = "aa\n# b\ncc"
        let (node2, f2, window2) = editor(overlong, selection: NSRange(location: 8, length: 0))
        defer { window2.close() }
        node2.props["maxlength"] = "7"
        f2.insertText("123456", replacementRange: NSRange(location: 0, length: (overlong as NSString).length))
        XCTAssertEqual(f2.string, "123456# ", "shrinking rewrite (9 -> 8) applies completely")
        XCTAssertEqual(f2.selectedRange(), NSRange(location: 6, length: 0))
    }

    /// An empty explicit-range IME replacement over a protected link `[` opener
    /// leaves source intact rather than deleting the adjacent character.
    func testEmptyExplicitIMEReplacementOverLinkOpenerPreservesAdjacentCharacter() {
        let initial = "A[X](u)"
        let (_, f, window) = editor(initial, selection: NSRange(location: 2, length: 0))
        defer { window.close() }
        f.setMarkedText("", selectedRange: NSRange(location: 0, length: 0),
                        replacementRange: NSRange(location: 1, length: 1))
        XCTAssertEqual(f.string, initial, "empty IME replacement on `[` must not delete `A`")
        XCTAssertFalse(f.hasMarkedText())

        // Non-command empty replacement on `{1, 1}` also keeps `A` intact.
        f.insertText("", replacementRange: NSRange(location: 1, length: 1))
        XCTAssertEqual(f.string, initial, "ordinary empty replacement on `[` must not delete `A`")

        // Directional Backspace and Forward Delete commands still step past `[`.
        f.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        XCTAssertEqual(f.string, "[X](u)", "Backspace after `[` deletes `A`")
        let (_, f2, window2) = editor(initial, selection: NSRange(location: 1, length: 0))
        defer { window2.close() }
        f2.doCommand(by: #selector(NSResponder.deleteForward(_:)))
        XCTAssertEqual(f2.string, "A[](u)", "Delete before `[` deletes `X`")
    }

    /// A keyboard navigation command during an active press keeps its source
    /// offset (`0`, before `# `) through release rather than pointer-placing.
    func testHardwareKeyMoveDuringPressPreservesSourceOffsetThroughRelease() throws {
        let (_, f, window) = editor("# H\n\nTail", selection: NSRange(location: 5, length: 0))
        defer { window.close() }
        XCTAssertTrue(unseen(f).contains(0))
        let press = try click(NSPoint(x: 10, y: 10), in: window, count: 1)
        f.markup?.pressing = true
        f.doCommand(by: #selector(NSResponder.moveToBeginningOfDocument(_:)))
        XCTAssertEqual(f.selectedRange(), NSRange(location: 0, length: 0), "Command-Up keeps source offset 0 during press")
        f.pressEnded(press)
        XCTAssertEqual(f.selectedRange(), NSRange(location: 0, length: 0), "press release preserves keyboard-placed offset 0")
        XCTAssertFalse(unseen(f).contains(0), "`# ` reveals after release")
    }
}
#endif
