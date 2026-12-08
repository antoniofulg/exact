// A Markdown editor's hidden source on UIKit: link destinations and the syntax
// of the blocks the selection does not touch (LLP 1045 D1, D5).
#if os(iOS)
import UIKit
import XCTest
import CExact
@testable import ExactKit
@testable import ExactMarkdown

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

/// A touch as the field is handed it.
final class MarkupHiddenTouch: UITouch {
    var currentPhase: UITouch.Phase
    private let on: UIView?, gestures: [UIGestureRecognizer], point: CGPoint
    init(_ phase: UITouch.Phase, on view: UIView?, gestures: [UIGestureRecognizer] = [], at point: CGPoint = CGPoint(x: 8, y: 8)) {
        currentPhase = phase; on = view; self.gestures = gestures; self.point = point; super.init()
    }
    override var phase: UITouch.Phase { currentPhase }
    override var view: UIView? { on }
    override var window: UIWindow? { on?.window }
    override var gestureRecognizers: [UIGestureRecognizer]? { gestures }
    override func location(in view: UIView?) -> CGPoint {
        guard let on else { return point }
        return on.convert(point, to: view)
    }
}
/// The event a touch arrives in, with every touch of it.
final class MarkupHiddenEvent: UIEvent {
    private let all: Set<UITouch>
    init(_ touches: Set<UITouch>) { all = touches; super.init() }
    override var allTouches: Set<UITouch>? { all }
}
private typealias Touch = MarkupHiddenTouch
private typealias Event = MarkupHiddenEvent
/// A gesture in the state a test gives it, which sends its end to its targets.
private final class Gesture: UIGestureRecognizer {
    var now: UIGestureRecognizer.State
    private var targets: [(target: NSObject, action: Selector)] = []
    init(_ state: UIGestureRecognizer.State) { now = state; super.init(target: nil, action: nil) }
    override var state: UIGestureRecognizer.State { get { now } set { now = newValue } }
    override func addTarget(_ target: Any, action: Selector) { if let target = target as? NSObject { targets.append((target, action)) } }
    override func removeTarget(_ target: Any?, action: Selector?) { targets.removeAll { $0.target === target as AnyObject? && (action == nil || $0.action == action) } }
    func end() {
        now = .ended
        for t in targets { _ = t.target.perform(t.action, with: self) }
    }
}

/// The same on UIKit. A simulator runs it: bun host/apple/build.mjs --test --ios
final class MarkupHiddenIOSTests: XCTestCase {
    private var window: UIWindow!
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

    func field(_ text: String = MarkupHiddenFixture.source, focused: Bool = true, handlers: [String] = ["input"]) -> (Presenter, NodeView, TextArea) {
        // The styler reads the node's fonts from its session's text engine.
        let made = ExactApp.shared.makeSession(label: "markup-hidden")
        session = made
        let p = made.presenter
        window = UIWindow(frame: CGRect(x: 0, y: 0, width: 600, height: 400))
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        window.makeKeyAndVisible()
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "textarea", "props": ["id": "editor", "value": text, "markup": "markdown"], "handlers": handlers],
            ["op": "children", "id": 1, "ids": [2]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 600.0, "h": 400.0],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 560.0, "h": 380.0],
        ]))
        let node = p.views[2]!, f = node.textArea as! TextArea
        if focused { XCTAssertTrue(f.becomeFirstResponder()) }
        node.restyleMarkup()
        return (p, node, f)
    }

    private func x(_ f: TextArea, _ p: Int) -> CGFloat { f.caretRect(for: f.position(from: f.beginningOfDocument, offset: p)!).minX }

    /// The code units `f` lays out with no width, its line breaks aside.
    func unseen(_ f: TextArea) -> IndexSet {
        let text = f.text as NSString
        var out = IndexSet()
        for i in 0..<text.length where text.character(at: i) != 10 {
            let start = f.position(from: f.beginningOfDocument, offset: i)!, end = f.position(from: start, offset: 1)!
            if f.firstRect(for: f.textRange(from: start, to: end)!).width < 0.5 { out.insert(i) }
        }
        return out
    }

    func testTheFieldLaysOutWithNoWidthWhatTheStylerHides() {
        let (_, _, f) = field(page)
        for selection in pageSelections {
            f.selectedRange = selection
            XCTAssertEqual(unseen(f), MarkupHiddenFixture.styledHidden(page, selection: f.selectedRange), "selection \(selection)")
        }
        XCTAssertTrue(f.resignFirstResponder())
        XCTAssertEqual(unseen(f), MarkupHiddenFixture.styledHidden(page, selection: nil), "no focus")
    }

    func testTheBlocksTheSelectionTouchesShowTheirMarksDimmed() {
        let quote = pageText.range(of: ">").location
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: 3, length: quote)
        let alpha = { (at: Int) in (f.textStorage.attribute(.foregroundColor, at: at, effectiveRange: nil) as? UIColor)?.cgColor.alpha ?? 1 }
        XCTAssertFalse(unseen(f).contains(0))
        XCTAssertFalse(unseen(f).contains(quote))
        XCTAssertLessThan(alpha(0), 0.5)
        XCTAssertLessThan(alpha(quote), 0.5)
        XCTAssertTrue(unseen(f).contains(marksStart), "a block the selection does not touch")
        f.selectedRange = NSRange(location: quoteEnd, length: 0)
        XCTAssertFalse(unseen(f).contains(quote), "a caret at a block's end touches it")
        XCTAssertTrue(unseen(f).contains(0))
    }

    func testAFieldWithoutFocusShowsNoMark() {
        let (_, _, f) = field(page, focused: false)
        XCTAssertTrue(unseen(f).contains(0), "a selection at the start of the text shows no block")
        XCTAssertTrue(f.becomeFirstResponder())
        XCTAssertFalse(unseen(f).contains(0), "the caret's block shows its marks")
        XCTAssertTrue(f.resignFirstResponder())
        XCTAssertTrue(unseen(f).contains(0), "nor once the focus leaves")
    }

    /// The field's runs of attributes over its whole text.
    private func attributeRuns(_ f: TextArea) -> [(NSRange, NSDictionary)] {
        var out: [(NSRange, NSDictionary)] = []
        f.textStorage.enumerateAttributes(in: NSRange(location: 0, length: f.textStorage.length)) { attributes, range, _ in
            out.append((range, attributes as NSDictionary))
        }
        return out
    }

    func testAMovedSelectionLeavesTheAttributesAWholeRestyleDraws() {
        let (_, node, f) = field(page)
        for from in pageSelections {
            for to in pageSelections where to != from {
                XCTAssertTrue(f.resignFirstResponder())
                XCTAssertTrue(f.becomeFirstResponder())
                f.selectedRange = from
                f.selectedRange = to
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
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: marksStart + 10, length: 0)
        var edited: [NSRange] = []
        let observer = NotificationCenter.default.addObserver(forName: NSTextStorage.didProcessEditingNotification, object: f.textStorage, queue: nil) { note in
            edited.append((note.object as! NSTextStorage).editedRange)
        }
        defer { NotificationCenter.default.removeObserver(observer) }
        f.selectedRange = NSRange(location: marksStart + 12, length: 0)
        XCTAssertEqual(edited, [], "a move within a block")
        f.selectedRange = NSRange(location: 2, length: 0)
        let within = { (r: NSRange, block: NSRange) in r.length > 0 && NSIntersectionRange(r, block) == r }
        XCTAssertEqual(edited.count, 2, "a move between two blocks: \(edited)")
        XCTAssertEqual(edited.filter { within($0, title) }.count, 1, "the block the caret enters: \(edited)")
        XCTAssertEqual(edited.filter { within($0, marks) }.count, 1, "the block the caret leaves: \(edited)")
    }

    /// The press of a tap that ends on `f`, as UIKit sends it.
    func lift(_ f: TextArea) {
        f.touchesLeft([Touch(.ended, on: f)], nil)
        waitFor("the press's end") { f.markup?.pressing == false }
    }

    func testAPressThatMovesTheCaretRewritesOnlyTheBlocksWhoseMarksChange() {
        let title = pageText.lineRange(for: NSRange(location: 0, length: 0)), marks = pageText.lineRange(for: NSRange(location: marksStart, length: 0))
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: marksStart + 10, length: 0)
        let edited = Edits(f.textStorage)
        f.touchesBegan([], with: nil)
        f.selectedRange = NSRange(location: 2, length: 0)
        XCTAssertEqual(edited.ranges, [], "nothing restyles during the press")
        lift(f)
        XCTAssertTrue(edited.onlyIn([title, marks]), "the blocks the caret enters and leaves: \(edited.ranges)")
    }

    func testAPressThatFocusesTheFieldRewritesOnlyTheBlockItsCaretEnters() {
        let title = pageText.lineRange(for: NSRange(location: 0, length: 0))
        let (_, _, f) = field(page, focused: false)
        let edited = Edits(f.textStorage)
        f.touchesBegan([], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        f.selectedRange = NSRange(location: 2, length: 0)
        XCTAssertEqual(edited.ranges, [], "nothing restyles during the press")
        lift(f)
        XCTAssertTrue(edited.onlyIn([title]), "\(edited.ranges)")
    }

    func testAPressLeavesTheAttributesAWholeRestyleDraws() {
        let (_, node, f) = field(page, focused: false)
        for from in pageSelections {
            for to in pageSelections where to != from {
                _ = f.resignFirstResponder()
                f.touchesBegan([], with: nil)
                XCTAssertTrue(f.becomeFirstResponder())
                f.selectedRange = from
                lift(f)
                f.touchesBegan([], with: nil)
                f.selectedRange = to
                lift(f)
                let pressed = attributeRuns(f)
                node.restyleMarkup()
                let whole = attributeRuns(f)
                XCTAssertEqual(pressed.map(\.0), whole.map(\.0), "\(from) to \(to)")
                for (a, b) in zip(pressed, whole) { XCTAssertEqual(a.1, b.1, "\(from) to \(to), at \(a.0)") }
            }
        }
    }

    func testTheValueUndoAndCopyStayTheSource() throws {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
        f.insertText("!")
        XCTAssertEqual(f.text, page + "!")
        let manager = try XCTUnwrap(f.undoManager)
        waitFor("the typing's undo group to close") { manager.groupingLevel == 0 }
        manager.undo()
        XCTAssertEqual(f.text, page)
        let copied = NSRange(location: 3, length: marksStart + 7)
        // What `copy(_:)` writes; this host cannot read the pasteboard.
        XCTAssertEqual(try XCTUnwrap(f.markup).copyRange(copied, in: f.textStorage), copied)
    }

    func testEnteringABlockKeepsTheCaretsPlaceInTheSource() {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
        let quote = pageText.range(of: ">").location
        XCTAssertTrue(unseen(f).contains(quote))
        f.selectedRange = NSRange(location: quote, length: 0)
        XCTAssertEqual(f.selectedRange, NSRange(location: quote, length: 0), "before the quote's mark, as it shows")
        XCTAssertFalse(unseen(f).contains(quote))
    }

    // A touch's caret is placed by UIKit's text interaction, which a test
    // cannot drive: the touch's begin and end reach the field, and the caret
    // where UIKit's hit test puts the touch is placed between them.
    func testATouchLandsAfterTheHiddenMarksItMeets() throws {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
        let heading = f.caretRect(for: f.beginningOfDocument)
        let landed = try XCTUnwrap(f.closestPosition(to: CGPoint(x: heading.minX + 1, y: heading.midY)))
        XCTAssertLessThanOrEqual(f.offset(from: f.beginningOfDocument, to: landed), 2)
        f.touchesBegan([], with: nil)
        f.selectedTextRange = f.textRange(from: landed, to: landed)
        XCTAssertTrue(unseen(f).contains(0), "the layout the touch began on stays while it lasts")
        f.touchesEnded([], with: nil)
        waitFor("the touch's end to restyle") { !unseen(f).contains(0) }
        XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 0), "after the heading's mark")
    }

    // A hardware key's Shift-arrow cannot be sent in a test: each step is
    // the selection change it makes, the anchor kept and the end one further.
    func testASelectionGrownFromItsAnchorKeepsItAsBlocksShowTheirMarks() {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: quoteEnd, length: 0)
        for _ in 0..<4 {
            let grown = NSRange(location: quoteEnd, length: f.selectedRange.length + 1)
            f.selectedRange = grown
            XCTAssertEqual(f.selectedRange, grown, "the anchor and the end stay")
        }
        XCTAssertFalse(unseen(f).contains(marksStart), "the block the selection reaches shows its marks")
    }

    func testVoiceOverReadsABlockWithHiddenMarksAsItsText() {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
        XCTAssertEqual(f.accessibilityValue, "Title\n\nA quote\n\nbold it gone code link *\n\n```\nfence\n```\n\nLast")
    }

    func testShowingABlocksMarksMovesNothingAboveItNorChangesALinesHeight() throws {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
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
        f.selectedRange = NSRange(location: marksStart + 10, length: 0)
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
        let (_, node, f) = field(line, focused: false)
        let engine = try XCTUnwrap(node.text)
        let base = Run(text: "", size: PageFacts.defaultRootFontSize, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        let measured = NSMutableAttributedString()
        for run in MarkupRuns.editor(line, base: base, atoms: MarkdownAtoms(), width: nil, font: { engine.font($0) }) {
            measured.append(NSAttributedString(string: run.text, attributes: [.font: engine.font(run)]))
        }
        XCTAssertEqual(measured.size().width, x(f, (line as NSString).length) - x(f, 0), accuracy: 1)
    }

    // The touches are UIKit's to make: each test hands the field the ones
    // it would see, and a gesture's end as UIKit sends it to its targets.
    func testATouchLastsUntilTheLastFingerOnTheFieldLifts() {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
        XCTAssertTrue(f.isMultipleTouchEnabled)
        f.touchesBegan([], with: nil)
        let first = Touch(.ended, on: f), second = Touch(.stationary, on: f)
        f.touchesLeft([first], Event([first, second]))
        waitForMainQueue()
        XCTAssertEqual(f.markup?.pressing, true, "a second finger is still down")
        let last = Touch(.ended, on: f)
        f.touchesLeft([last], Event([last]))
        waitFor("the last finger's lift to end the touch") { f.markup?.pressing == false }
    }

    func testATouchAGestureTookLastsUntilTheGestureEnds() {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
        let loupe = Gesture(.began)
        f.touchesBegan([], with: nil)
        f.touchesLeft([Touch(.cancelled, on: f, gestures: [loupe])], nil)
        waitForMainQueue()
        XCTAssertEqual(f.markup?.pressing, true, "the gesture still tracks the finger")
        f.selectedTextRange = f.textRange(from: f.beginningOfDocument, to: f.beginningOfDocument)
        XCTAssertTrue(unseen(f).contains(0), "a caret it moves keeps the layout the touch began on")
        loupe.end()
        waitFor("the gesture's end to restyle") { !unseen(f).contains(0) }
        XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 0), "after the heading's mark")
    }

    func testATouchAGestureTookWithItsFingerStillDownLastsUntilTheGestureEnds() {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
        let loupe = Gesture(.changed), taken = Touch(.moved, on: f, gestures: [loupe])
        f.touchesBegan([], with: nil)
        f.touchesLeft([taken], Event([taken]))
        waitForMainQueue()
        XCTAssertEqual(f.markup?.pressing, true, "the gesture still tracks the finger")
        loupe.end()
        waitFor("the gesture's end to end the touch") { f.markup?.pressing == false }
    }

    func testAGestureOnAnotherViewDoesNotHoldTheFieldsTouch() {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
        let scroll = Gesture(.changed), elsewhere = Touch(.moved, on: UIView(), gestures: [scroll])
        let tap = Touch(.ended, on: f)
        f.touchesBegan([], with: nil)
        f.touchesLeft([tap], Event([tap, elsewhere]))
        waitFor("the tap's lift to end the touch while the other view scrolls") { f.markup?.pressing == false }
    }

    func testTheDestinationTakesNoSpace() throws {
        let (_, _, f) = field()
        XCTAssertEqual(f.text, source)
        let manager = try XCTUnwrap(f.textLayoutManager, "still TextKit 2")
        manager.ensureLayout(for: manager.documentRange)
        var lines = 0
        manager.enumerateTextLayoutFragments(from: manager.documentRange.location, options: [.ensuresLayout]) { lines += $0.textLineFragments.count; return true }
        XCTAssertEqual(lines, 1)
        let x = { (p: Int) in f.caretRect(for: f.position(from: f.beginningOfDocument, offset: p)!).minX }
        XCTAssertEqual(x(a), x(b), accuracy: 0.5)
        XCTAssertEqual(f.accessibilityValue, "Ask about [Assistant quote and more.")
    }

    func testACaretInTheDestinationSitsAfterItAndStepsOverIt() {
        let (_, _, f) = field()
        f.selectedRange = NSRange(location: b, length: 0)
        f.selectedRange = NSRange(location: a + 4, length: 0)
        XCTAssertEqual(f.selectedRange, NSRange(location: b, length: 0), "placed in it, after it")
        // UIKit's one step left from the end lands inside: on over the letter.
        f.selectedRange = NSRange(location: b - 1, length: 0)
        XCTAssertEqual(f.selectedRange, NSRange(location: a - 1, length: 0))
        f.selectedRange = NSRange(location: a - 5, length: 9)
        XCTAssertEqual(f.selectedRange, NSRange(location: a - 5, length: b - a + 5), "a range takes the destination whole")
    }

    func testDeletingOrReplacingAWholeLinkKeepsItsBracketAndDestination() {
        let (_, _, f) = field("see [docs](http://x) now")
        f.selectedRange = NSRange(location: 4, length: 16)
        f.deleteBackward()
        XCTAssertEqual(f.text, "see [](http://x) now")
        let (_, _, g) = field("see [docs](http://x) now")
        g.selectedRange = NSRange(location: 4, length: 16)
        g.insertText("Z")
        XCTAssertEqual(g.text, "see [Z](http://x) now")
    }

    func testBackspaceBesideALinksBracketTakesTheGraphemeBeforeIt() {
        let (_, _, f) = field("see [docs](x)")
        f.selectedRange = NSRange(location: 5, length: 0)
        f.deleteBackward()
        XCTAssertEqual(f.text, "see[docs](x)")
        XCTAssertEqual(f.selectedRange, NSRange(location: 3, length: 0))
    }

    func testACompositionOverADestinationKeepsItAndComposes() {
        let (_, _, f) = field()
        f.selectedRange = NSRange(location: a - 3, length: b - a + 4)
        f.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0))
        XCTAssertNotNil(f.markedTextRange, "the composition goes on")
        f.unmarkText()
        XCTAssertEqual(f.text, "Ask about [Assistant quに" + destination + "and more.")
    }

    func testBackspaceAfterTheLinkDeletesTheLabelsLastLetter() throws {
        let (_, _, f) = field()
        f.selectedRange = NSRange(location: b, length: 0)
        f.deleteBackward()
        XCTAssertEqual(f.text, source.replacingOccurrences(of: "quote]", with: "quot]"))
        f.insertText("e")
        XCTAssertEqual(f.text, source, "typing goes back into the label")
        // A selection across it deletes only what is shown.
        f.selectedRange = NSRange(location: a - 3, length: b - a + 4)
        f.deleteBackward()
        XCTAssertEqual(f.text, "Ask about [Assistant qu" + destination + "and more.")
        let manager = try XCTUnwrap(f.undoManager)
        let deadline = Date().addingTimeInterval(2)
        while manager.groupingLevel > 0 && Date() < deadline { RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05)) }
        manager.undo()
        XCTAssertEqual(f.text, source, "the editor's edit undoes as the native one would")
    }

    func testHiddenOpenersAfterSpacesWrapAtWordBoundaries() throws {
        func drawnLines(_ text: String, width: CGFloat, size: CGFloat) throws -> [String] {
            let (p, _, f) = field(text, focused: false)
            p.apply(wireBatch([
                ["op": "style", "id": 2, "style": ["font_size": Double(size), "written": ["font_size"]]],
                ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": Double(width), "h": 400.0],
            ]))
            let manager = try XCTUnwrap(f.textLayoutManager)
            manager.ensureLayout(for: manager.documentRange)
            var out: [String] = []
            manager.enumerateTextLayoutFragments(from: manager.documentRange.location, options: [.ensuresLayout]) { fragment in
                guard let para = fragment.textElement as? NSTextParagraph else { return true }
                let s = para.attributedString.string as NSString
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
        XCTAssertEqual(try drawnLines(words, width: 100, size: 12),
                       try drawnLines(wordsPlain, width: 100, size: 12))

        let glued = try drawnLines("aa un**believ**able **bold**.", width: 85, size: 14)
        XCTAssertTrue(glued.contains { $0.contains("unbelievable") }, "mid-word syntax must not split word: \(glued)")
        XCTAssertTrue(glued.contains { $0.contains("bold.") }, "punctuation after closer must not split: \(glued)")
    }

    func testCopyAtABlockBoundaryDoesNotTakeTheNextBlocksHiddenSyntax() throws {
        let cases: [(String, NSRange)] = [
            ("one\n# Title", NSRange(location: 0, length: 4)),
            ("First\n# Heading", NSRange(location: 0, length: 6)),
            ("# Title\n**bold**", NSRange(location: 0, length: 8)),
            ("First\n\n> A quote", NSRange(location: 0, length: 7)),
            ("**bold**\nNext", NSRange(location: 8, length: 5)),
        ]
        for (text, sel) in cases {
            let (_, _, f) = field(text)
            f.selectedRange = sel
            XCTAssertEqual(try XCTUnwrap(f.markup).copyRange(sel, in: f.textStorage), sel, "copy \(sel) in \(text.debugDescription)")
        }
    }

    func testAPressOnHiddenSyntaxCanonicalizesPastItRegardlessOfPriorCaret() throws {
        for hit in [0, 1, 2] {
            let (_, _, f) = field("# Title")
            f.selectedRange = NSRange(location: 0, length: 0)
            XCTAssertTrue(f.resignFirstResponder())
            XCTAssertTrue(unseen(f).contains(0))
            f.touchesBegan([], with: nil)
            XCTAssertTrue(f.becomeFirstResponder())
            f.selectedRange = NSRange(location: hit, length: 0)
            lift(f)
            XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 0), "hit \(hit) lands before T")
            f.insertText("X")
            XCTAssertEqual(f.text, "# XTitle", "hit \(hit) types before T")
        }
    }

    func testAnUnfocusedEditorKeepsAnAtomsCheckedSelection() throws {
        let cite = "[Quote](t3-citation:1)"
        let text = "# Heading\n\nAsk " + cite + " now"
        let atomRange = (text as NSString).range(of: cite)
        let (_, node, f) = field(text)
        node.applyProps(set: [
            "atoms": #"[{"name":"citation","link":"t3-citation:"}]"#,
            "atomFaces": #"[{"source":"[Quote](t3-citation:1)","label":"A quote","icon":"","title":""}]"#,
            "atomStyles": ##"{"citation":[[47,"#ffffff"]],"citation:checked":[[226,"#ff0000"],[225,2],[227,-2],[47,"#ffffff"]]}"##,
        ], clear: [])
        f.selectedRange = atomRange
        node.restyleMarkup()
        XCTAssertTrue(f.resignFirstResponder())
        XCTAssertTrue(unseen(f).contains(0), "unfocused editor hides `# `")
        let atom = try XCTUnwrap(f.textStorage.attribute(.markupAtom, at: atomRange.location, effectiveRange: nil) as? MarkupAtom)
        XCTAssertTrue(atom.selected)
        XCTAssertTrue(atom.exact, "exact atom selection keeps its :checked outline while unfocused")
    }

    func testLoupeEndingWhileASecondFingerIsDownKeepsThePressAlive() {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
        let loupe = Gesture(.began)
        let fingerA = Touch(.cancelled, on: f, gestures: [loupe])
        let fingerB = Touch(.stationary, on: f)
        f.touchesBegan([fingerA], with: nil)
        f.touchesLeft([fingerA], Event([fingerA]))
        f.touchesBegan([fingerB], with: nil)
        loupe.end()
        waitForMainQueue()
        XCTAssertEqual(f.markup?.pressing, true, "finger B is still down after the loupe ends")
        f.touchesLeft([fingerB], Event([fingerB]))
        waitFor("lifting finger B ends the press") { f.markup?.pressing == false }
    }

    func testGestureTakeoverDuringMultiTouchDoesNotLeavePressingStuck() {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
        let loupe = Gesture(.changed)
        let first = Touch(.moved, on: f, gestures: [loupe])
        let second = Touch(.stationary, on: f)
        f.touchesBegan([first, second], with: nil)
        // Finger 1 is taken by `loupe` while finger 2 stays stationary.
        f.touchesLeft([first], Event([first, second]))
        waitForMainQueue()
        XCTAssertEqual(f.markup?.pressing, true)
        // Finger 2 lifts while UIKit still reports finger 1 as `.moved` under `loupe`.
        f.touchesLeft([second], Event([first, second]))
        waitForMainQueue()
        XCTAssertEqual(f.markup?.pressing, true, "still held by loupe")
        loupe.end()
        waitFor("ending the gesture clears pressing") { f.markup?.pressing == false }
        f.selectedRange = NSRange(location: 2, length: 0)
        XCTAssertFalse(unseen(f).contains(0), "selection changes restyle normally afterwards")
    }

    func testARapidSecondTapIsNotEndedByTheFirstTapsQueuedTurn() {
        let (_, _, f) = field(page)
        f.selectedRange = NSRange(location: pageText.length, length: 0)
        let tap1 = Touch(.ended, on: f)
        f.touchesBegan([tap1], with: nil)
        f.touchesLeft([tap1], Event([tap1]))
        // Tap 2 begins before tap 1's queued async press-end runs.
        let tap2 = Touch(.began, on: f)
        f.touchesBegan([tap2], with: nil)
        waitForMainQueue()
        XCTAssertEqual(f.markup?.pressing, true, "tap 1's async turn must not end tap 2")
        f.touchesLeft([tap2], Event([tap2]))
        waitFor("tap 2's lift ends the press") { f.markup?.pressing == false }
    }

    func testRestyleDuringTouchKeepsPrePressRevealFrozenUntilRelease() throws {
        let (_, node, f) = field(page, focused: false)
        XCTAssertTrue(unseen(f).contains(0), "unfocused heading starts hidden")
        f.touchesBegan([], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        f.selectedRange = NSRange(location: 2, length: 0)
        // A focus or select handler restyling mid-touch must keep pre-press reveal frozen.
        node.style["text_color"] = .string("#224466")
        node.styleTextArea()
        XCTAssertTrue(unseen(f).contains(0), "heading stays hidden until touch ends")
        lift(f)
        XCTAssertFalse(unseen(f).contains(0), "heading reveals once touch ends")
    }

    func testFocusHandlerScriptedSelectionAtZeroSurvivesTouch() throws {
        let (p, _, f) = field("# Heading", focused: false)
        XCTAssertTrue(unseen(f).contains(0))
        f.touchesBegan([], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 0, 0])
        XCTAssertEqual(f.selectedRange, NSRange(location: 0, length: 0))
        // UIKit places the tap's caret in the middle of `# Heading` before lift.
        f.selectedRange = NSRange(location: 5, length: 0)
        lift(f)
        XCTAssertEqual(f.selectedRange, NSRange(location: 0, length: 0), "touch end preserves scripted offset 0")
        XCTAssertFalse(unseen(f).contains(0))
        f.insertText("X")
        XCTAssertEqual(f.text, "X# Heading")
    }

    func testFocusingDragSelectionOverridesFocusHandlerScriptedSelection() throws {
        let (p, _, f) = field("# Heading", focused: false)
        f.touchesBegan([], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 0, 0])
        // A non-collapsed drag during the focusing press keeps what the person selected.
        f.selectedRange = NSRange(location: 2, length: 4)
        lift(f)
        XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 4))
    }

    func testFocusingLoupeCaretDragOverridesFocusHandlerScriptedSelection() throws {
        let (p, _, f) = field("# Heading\n\nSecond", focused: false)
        // Case 1: loupe gesture takes over and drags collapsed caret through positions.
        let loupe = Gesture(.began)
        f.touchesBegan([], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 0, 0])
        f.touchesLeft([Touch(.cancelled, on: f, gestures: [loupe])], nil)
        f.selectedRange = NSRange(location: 5, length: 0)
        f.selectedRange = NSRange(location: 8, length: 0)
        loupe.end()
        waitFor("loupe drag ends") { f.markup?.pressing == false }
        XCTAssertEqual(f.selectedRange, NSRange(location: 8, length: 0), "loupe caret drag overrides focus handler selection")

        // Case 2: loupe takes over and makes a single collapsed caret move.
        XCTAssertTrue(f.resignFirstResponder())
        let loupe2 = Gesture(.began)
        f.touchesBegan([], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 0, 0])
        f.touchesLeft([Touch(.cancelled, on: f, gestures: [loupe2])], nil)
        f.selectedRange = NSRange(location: 5, length: 0)
        loupe2.end()
        waitFor("single-move loupe ends") { f.markup?.pressing == false }
        XCTAssertEqual(f.selectedRange, NSRange(location: 5, length: 0), "single caret move under loupe overrides focus handler selection")

        // Case 3: repeated collapsed caret moves during a focusing press clear saved selection even before cancellation.
        XCTAssertTrue(f.resignFirstResponder())
        f.touchesBegan([], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 0, 0])
        f.selectedRange = NSRange(location: 5, length: 0)
        f.selectedRange = NSRange(location: 8, length: 0)
        lift(f)
        XCTAssertEqual(f.selectedRange, NSRange(location: 8, length: 0), "repeated collapsed caret drag overrides focus handler selection")
    }

    func testAlreadyFocusedTapOverridesScriptedSelectionDuringPress() throws {
        let (p, _, f) = field("# Heading", focused: true)
        f.touchesBegan([], with: nil)
        p.fieldSelections.setSelectionRange(["editor", 0, 0])
        f.selectedRange = NSRange(location: 5, length: 0)
        lift(f)
        XCTAssertEqual(f.selectedRange, NSRange(location: 5, length: 0), "a tap on an already-focused field keeps the tapped offset")
    }

    func testFocusHandlerScriptedCaretInsideHiddenDestinationRestoresPlacedOffset() throws {
        let (p, _, f) = field("[a](url)", focused: false)
        f.touchesBegan([], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 5, 5])
        XCTAssertEqual(f.selectedRange, NSRange(location: 8, length: 0), "editor accepts offset after hidden destination")
        f.selectedRange = NSRange(location: 1, length: 0)
        lift(f)
        XCTAssertEqual(f.selectedRange, NSRange(location: 8, length: 0), "press end restores placed offset 8, not raw 5")
    }

    func testFocusHandlerBackwardScriptedSelectionPreservesDirectionAfterTouch() throws {
        let (p, node, f) = field("# Heading", focused: false)
        f.touchesBegan([], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 2, 5, "backward"])
        XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 3))
        f.selectedRange = NSRange(location: 7, length: 0)
        lift(f)
        XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 3))
        XCTAssertEqual(p.fieldSelections.current(node).direction, "backward", "restored selection preserves backward direction")
    }

    func testRapidSecondTapSupersedesFocusHandlerScriptedSelectionWhileMultiTouchPreservesIt() throws {
        let (p, _, f) = field("# Heading", focused: false)
        let tap1 = Touch(.began, on: f)
        f.touchesBegan([tap1], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 0, 0])
        f.touchesLeft([tap1], Event([tap1]))
        let tap2 = Touch(.began, on: f)
        f.touchesBegan([tap2], with: nil)
        f.selectedRange = NSRange(location: 5, length: 0)
        f.touchesLeft([tap2], Event([tap2]))
        waitFor("second tap ends") { f.markup?.pressing == false }
        XCTAssertEqual(f.selectedRange, NSRange(location: 5, length: 0), "new tap supersedes pending focusing press selection")

        XCTAssertTrue(f.resignFirstResponder())
        let finger1 = Touch(.stationary, on: f)
        f.touchesBegan([finger1], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 0, 0])
        let finger2 = Touch(.began, on: f)
        f.touchesBegan([finger2], with: nil)
        f.selectedRange = NSRange(location: 5, length: 0)
        f.touchesLeft([finger1], Event([finger1, finger2]))
        f.touchesLeft([finger2], Event([finger2]))
        waitFor("multi-touch focusing press ends") { f.markup?.pressing == false }
        XCTAssertEqual(f.selectedRange, NSRange(location: 0, length: 0), "additional finger in the same focusing press keeps scripted selection")
    }

    /// Freezing the editor's reveal in `PointerRecognizer` before dispatching
    /// `pointerdown` prevents a `pointerdown` handler from shifting `bold`
    /// before UIKit places the tap, and releases the freeze on completion or
    /// cancellation even when the text view never receives the touch.
    func testPointerDownHandlerCannotShiftMarkdownLayoutBeforeTap() throws {
        let text = "# Title\n\nA **bold** word", ns = text as NSString
        let boldB = ns.range(of: "bold").location
        let (p, node, f) = field(text, focused: true, handlers: ["input", "pointerdown", "pointerup"])
        f.selectedRange = NSRange(location: 2, length: 0)
        let rec = try XCTUnwrap(node.gestureRecognizers?.first { $0 is PointerRecognizer } as? PointerRecognizer)

        func rect(of offset: Int) -> CGRect {
            let start = f.position(from: f.beginningOfDocument, offset: offset)!
            let end = f.position(from: start, offset: 1)!
            return f.firstRect(for: f.textRange(from: start, to: end)!)
        }

        let bBefore = rect(of: boldB)
        XCTAssertTrue(unseen(f).contains(boldB - 1), "`*` hidden before press")

        var pointerDowns = 0
        p.onPointer = { _, kind, _ in
            guard kind == .down else { return }
            pointerDowns += 1
            p.fieldSelections.setSelectionRange(["editor", boldB + 1, boldB + 1])
        }

        // Case 1: normal tap delivered to PointerRecognizer then TextArea.
        let t1 = Touch(.began, on: f, at: CGPoint(x: bBefore.midX, y: bBefore.midY))
        rec.touchesBegan([t1], with: Event([t1]))
        XCTAssertEqual(pointerDowns, 1)
        XCTAssertEqual(f.markup?.pressing, true, "PointerRecognizer freezes reveal before pointerdown")
        XCTAssertTrue(unseen(f).contains(boldB - 1), "`**` stays hidden after pointerdown")
        XCTAssertEqual(rect(of: boldB).minX, bBefore.minX, accuracy: 0.5, "`b` does not shift before UIKit places the tap")
        f.touchesBegan([t1], with: Event([t1]))
        f.selectedRange = NSRange(location: boldB, length: 0)
        XCTAssertTrue(unseen(f).contains(boldB - 1), "`**` stays hidden until finger lifts")
        t1.currentPhase = .ended
        rec.touchesEnded([t1], with: Event([t1]))
        f.touchesLeft([t1], Event([t1]))
        waitFor("tap ends and reveals bold") { f.markup?.pressing == false }
        XCTAssertFalse(unseen(f).contains(boldB - 1), "`**` reveals after lift")
        XCTAssertEqual(f.selectedRange, NSRange(location: boldB, length: 0), "user tap wins over pointerdown selection")

        // Case 2: TextArea never receives the touch; PointerRecognizer touchesEnded thaws.
        f.selectedRange = NSRange(location: 2, length: 0)
        XCTAssertTrue(unseen(f).contains(boldB - 1))
        let t2 = Touch(.began, on: f, at: CGPoint(x: bBefore.midX, y: bBefore.midY))
        rec.touchesBegan([t2], with: Event([t2]))
        XCTAssertEqual(f.markup?.pressing, true)
        XCTAssertTrue(unseen(f).contains(boldB - 1))
        t2.currentPhase = .ended
        rec.touchesEnded([t2], with: Event([t2]))
        waitFor("unreceived touch ends via PointerRecognizer") { f.markup?.pressing == false }
        XCTAssertFalse(unseen(f).contains(boldB - 1), "`**` reveals when early press ends")

        // Case 3: TextArea never receives the touch; PointerRecognizer touchesCancelled thaws.
        f.selectedRange = NSRange(location: 2, length: 0)
        XCTAssertTrue(unseen(f).contains(boldB - 1))
        let t3 = Touch(.began, on: f, at: CGPoint(x: bBefore.midX, y: bBefore.midY))
        rec.touchesBegan([t3], with: Event([t3]))
        XCTAssertEqual(f.markup?.pressing, true)
        t3.currentPhase = .cancelled
        rec.touchesCancelled([t3], with: Event([t3]))
        waitFor("cancelled unreceived touch thaws") { f.markup?.pressing == false }
        XCTAssertFalse(unseen(f).contains(boldB - 1))

        // Case 4: TextArea never receives the touch; PointerRecognizer reset thaws.
        f.selectedRange = NSRange(location: 2, length: 0)
        XCTAssertTrue(unseen(f).contains(boldB - 1))
        let t4 = Touch(.began, on: f, at: CGPoint(x: bBefore.midX, y: bBefore.midY))
        rec.touchesBegan([t4], with: Event([t4]))
        XCTAssertEqual(f.markup?.pressing, true)
        rec.reset()
        waitFor("reset unreceived touch thaws") { f.markup?.pressing == false }
        XCTAssertFalse(unseen(f).contains(boldB - 1))
    }

    /// Reviewer A #1: a focus handler placing the caret between the opening
    /// stars of `**bold**` during a focusing press must let hardware typing
    /// insert at that accepted offset (`*X*bold**`) rather than redirecting
    /// past both stars (`**Xbold**`).
    func testTypingAtScriptedCaretInsideHiddenSyntaxWhilePressingInsertsAtAcceptedOffset() throws {
        let (p, _, f) = field("**bold**", focused: false)
        XCTAssertTrue(unseen(f).contains(0))
        let touch = Touch(.began, on: f)
        f.touchesBegan([touch], with: Event([touch]))
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 1, 1])
        XCTAssertEqual(f.selectedRange, NSRange(location: 1, length: 0), "editor accepts scripted offset 1 between opening stars")
        XCTAssertTrue(unseen(f).contains(0), "reveal stays frozen before finger lifts")
        f.insertText("X")
        XCTAssertEqual(f.text, "*X*bold**", "typing inserts at the accepted source offset, not past both stars")
        touch.currentPhase = .ended
        f.touchesLeft([touch], Event([touch]))
        waitFor("press ends after typing") { f.markup?.pressing == false }
        XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 0), "lifting finger after typing keeps caret after X")
        XCTAssertFalse(unseen(f).contains(0), "marks reveal once finger lifts")
    }

    /// Reviewer A #4: when `PointerRecognizer` freezes a touch that the text
    /// view never receives, removing the pointer handler while a selection
    /// gesture tracks that touch must keep reveal frozen until the gesture ends.
    func testRemovingPointerHandlerDuringActiveSelectionGestureKeepsRevealFrozen() throws {
        let text = "# Title\n\nA **bold** word", ns = text as NSString
        let boldMark = ns.range(of: "**").location
        let (_, node, f) = field(text, focused: true, handlers: ["input", "pointerdown", "pointerup"])
        f.selectedRange = NSRange(location: 2, length: 0)
        let rec = try XCTUnwrap(node.gestureRecognizers?.first { $0 is PointerRecognizer } as? PointerRecognizer)
        XCTAssertTrue(unseen(f).contains(boldMark), "`**` starts hidden while caret is in heading")

        let handle = Gesture(.changed)
        let touch = Touch(.moved, on: f, gestures: [handle])
        rec.touchesBegan([touch], with: Event([touch]))
        XCTAssertEqual(f.markup?.pressing, true)

        // Selection handle drags into `**bold**` without `TextArea` ever seeing `touchesBegan` or `touchesLeft`.
        f.selectedRange = NSRange(location: boldMark + 3, length: 0)
        XCTAssertTrue(unseen(f).contains(boldMark), "`**` stays hidden while handle moves")

        // Removing the pointer handlers detaches `PointerRecognizer` mid-gesture.
        node.handlers.remove("pointerdown")
        node.handlers.remove("pointerup")
        node.syncPointerRecognizer()
        waitForMainQueue()
        XCTAssertEqual(f.markup?.pressing, true, "active selection gesture on departing touch keeps reveal frozen")
        XCTAssertTrue(unseen(f).contains(boldMark), "`**` must stay hidden while selection handle is still dragging")

        handle.end()
        waitFor("selection handle gesture ends and reveals bold") { f.markup?.pressing == false }
        XCTAssertFalse(unseen(f).contains(boldMark), "`**` reveals once selection gesture ends")
    }

    /// Tapping a lower content-sized Markdown field while an upper wrapped
    /// heading is focused must defer the upper field's blur collapse until the
    /// tap finishes so the lower field stays in place for caret placement.
    @MainActor func testTappingLowerFieldBelowWrappedHeadingDoesNotShiftTargetBeforePlacement() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let made = ExactApp.shared.makeSession(label: "stacked-blur-tap-ios")
        defer { made.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 1600)
        let win = UIWindow(frame: bounds)
        made.presenter.viewport.frame = bounds
        win.addSubview(made.presenter.viewport)
        win.makeKeyAndVisible()
        defer { win.endEditing(true); win.isHidden = true }
        XCTAssertNil(made.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)

        let upperNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let lowerNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized-tall-leading" })
        let upper = try XCTUnwrap(upperNode.textArea as? TextArea)
        let lower = try XCTUnwrap(lowerNode.textArea as? TextArea)

        let unfocusedUpperHeight = upperNode.layoutBounds.height
        let unfocusedLowerY = lowerNode.frame.minY

        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        let pushedLowerY = lowerNode.frame.minY
        XCTAssertGreaterThan(pushedLowerY, unfocusedLowerY + 10, "upper heading wraps and pushes lower field down")

        let tap = Touch(.began, on: lower)
        lower.touchesBegan([tap], with: Event([tap]))
        XCTAssertTrue(lower.becomeFirstResponder())
        XCTAssertEqual(lowerNode.frame.minY, pushedLowerY, accuracy: 0.5,
                       "lower field stays in place during blur while tap is active")

        tap.currentPhase = .ended
        lower.touchesLeft([tap], Event([tap]))
        waitFor("tap ends and upper field collapses") { lower.markup?.pressing == false && upper.markup?.pressing == false }
        XCTAssertTrue(unseen(upper).contains(0), "upper field hides `# ` once tap ends")
        XCTAssertEqual(upperNode.layoutBounds.height, unfocusedUpperHeight, accuracy: 1.0)
        XCTAssertEqual(lowerNode.frame.minY, unfocusedLowerY, accuracy: 1.0)
    }

    /// Reviewer A #2 & Reviewer B #1: tapping a plain `TextArea` (with or without
    /// a `pointerdown` handler that focuses it, including when a gesture takes
    /// the touch) or a `TextField` while a content-sized Markdown heading is
    /// focused must defer the Markdown field's blur collapse until release.
    @MainActor func testTappingPlainTextAreaOrTextFieldBelowWrappedHeadingDefersBlurCollapse() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let made = ExactApp.shared.makeSession(label: "stacked-blur-plain-ios")
        defer { made.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 1600)
        let win = UIWindow(frame: bounds)
        made.presenter.viewport.frame = bounds
        win.addSubview(made.presenter.viewport)
        win.makeKeyAndVisible()
        defer { win.endEditing(true); win.isHidden = true }
        XCTAssertNil(made.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)

        let upperNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let plainNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "plain-placeholder" })
        let inputNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "input" })
        let upper = try XCTUnwrap(upperNode.textArea as? TextArea)
        let plain = try XCTUnwrap(plainNode.textArea as? TextArea)
        let input = try XCTUnwrap(inputNode.field as? TextField)
        XCTAssertNil(plain.markup)

        let unfocusedUpperHeight = upperNode.layoutBounds.height
        let unfocusedPlainY = plainNode.frame.minY

        // 1. Direct touch on plain TextArea below wrapped Markdown heading (no PointerRecognizer).
        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        let wrappedUpperHeight = upperNode.layoutBounds.height
        let pushedPlainY = plainNode.frame.minY
        XCTAssertGreaterThan(pushedPlainY, unfocusedPlainY + 10)

        let tap1 = Touch(.began, on: plain)
        plain.touchesBegan([tap1], with: Event([tap1]))
        XCTAssertTrue(plain.becomeFirstResponder())
        XCTAssertEqual(plainNode.frame.minY, pushedPlainY, accuracy: 0.5,
                       "plain TextArea stays in place during blur while touch is down")
        tap1.currentPhase = .ended
        plain.touchesEnded([tap1], with: Event([tap1]))
        waitFor("plain TextArea tap ends and upper collapses") { upper.markup?.pressing == false }
        XCTAssertTrue(unseen(upper).contains(0))
        XCTAssertEqual(upperNode.layoutBounds.height, unfocusedUpperHeight, accuracy: 1.0)
        XCTAssertEqual(plainNode.frame.minY, unfocusedPlainY, accuracy: 1.0)

        // 2. Plain TextArea whose `pointerdown` handler focuses it, with a taking gesture holding the touch.
        plainNode.handlers.insert("pointerdown")
        plainNode.handlers.insert("pointerup")
        plainNode.syncPointerRecognizer()
        let rec = try XCTUnwrap(plainNode.gestureRecognizers?.first { $0 is PointerRecognizer } as? PointerRecognizer)
        made.presenter.onPointer = { id, kind, _ in
            if id == plainNode.id, kind == .down { _ = plain.becomeFirstResponder() }
        }
        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        XCTAssertEqual(plainNode.frame.minY, pushedPlainY, accuracy: 0.5)

        let handle = Gesture(.changed)
        let tap2 = Touch(.began, on: plain, gestures: [handle])
        rec.touchesBegan([tap2], with: Event([tap2]))
        XCTAssertTrue(plain.isFirstResponder, "pointerdown focused plain TextArea")
        XCTAssertEqual(plainNode.frame.minY, pushedPlainY, accuracy: 0.5,
                       "plain TextArea does not shift upward when pointerdown focuses it")
        tap2.currentPhase = .cancelled
        rec.touchesCancelled([tap2], with: Event([tap2]))
        waitForMainQueue()
        XCTAssertEqual(plainNode.frame.minY, pushedPlainY, accuracy: 0.5,
                       "active gesture on plain TextArea keeps blur collapse deferred")
        handle.end()
        waitFor("gesture ends and upper collapses") { upper.markup?.pressing == false }
        XCTAssertEqual(upperNode.layoutBounds.height, unfocusedUpperHeight, accuracy: 1.0)
        XCTAssertEqual(plainNode.frame.minY, unfocusedPlainY, accuracy: 1.0)
        made.presenter.onPointer = nil

        // 3. Direct touch on a `TextField` (`input`) while wrapped Markdown heading is focused.
        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        XCTAssertEqual(upperNode.layoutBounds.height, wrappedUpperHeight, accuracy: 0.5)
        let tap3 = Touch(.began, on: input)
        input.touchesBegan([tap3], with: nil)
        XCTAssertTrue(input.becomeFirstResponder())
        XCTAssertEqual(upperNode.layoutBounds.height, wrappedUpperHeight, accuracy: 0.5,
                       "upper Markdown heading stays wrapped while TextField touch is active")
        tap3.currentPhase = .ended
        input.touchesEnded([tap3], with: nil)
        waitFor("TextField touch ends and upper collapses") { upper.markup?.pressing == false }
        XCTAssertEqual(upperNode.layoutBounds.height, unfocusedUpperHeight, accuracy: 1.0)

        // 4. `PointerRecognizer` on a non-field sibling button whose `pointerdown` focuses `plain`.
        let buttonNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "install-runtime-font" })
        buttonNode.handlers.insert("pointerdown")
        buttonNode.handlers.insert("pointerup")
        buttonNode.syncPointerRecognizer()
        let buttonRec = try XCTUnwrap(buttonNode.gestureRecognizers?.first { $0 is PointerRecognizer } as? PointerRecognizer)
        made.presenter.onPointer = { id, kind, _ in
            if id == buttonNode.id, kind == .down { _ = plain.becomeFirstResponder() }
        }
        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        XCTAssertEqual(plainNode.frame.minY, pushedPlainY, accuracy: 0.5)
        let tap4 = Touch(.began, on: buttonNode)
        buttonRec.touchesBegan([tap4], with: Event([tap4]))
        XCTAssertTrue(plain.isFirstResponder)
        XCTAssertEqual(plainNode.frame.minY, pushedPlainY, accuracy: 0.5,
                       "non-field PointerRecognizer contact defers blur collapse until release")
        tap4.currentPhase = .ended
        buttonRec.touchesEnded([tap4], with: Event([tap4]))
        waitFor("button PointerRecognizer touch ends and upper collapses") { upper.markup?.pressing == false }
        XCTAssertEqual(upperNode.layoutBounds.height, unfocusedUpperHeight, accuracy: 1.0)
        XCTAssertEqual(plainNode.frame.minY, unfocusedPlainY, accuracy: 1.0)
        made.presenter.onPointer = nil
    }

    /// Reviewer A #3 (iOS): an app value update arriving during a press carries
    /// the frozen reveal through the same text edit for both drawing and measurement.
    func testAppValueUpdateDuringPressCarriesFrozenRevealForDrawingAndMeasurement() throws {
        let initial = "# H\n\n**bold**"
        let updated = "# Hxy\n\n**bold**"
        let (_, node, f) = field(initial, focused: true)
        f.selectedRange = NSRange(location: 5, length: 0)
        let markup = try XCTUnwrap(f.markup)
        let boldBefore = (initial as NSString).range(of: "**").location
        XCTAssertTrue(unseen(f).contains(0))
        XCTAssertFalse(unseen(f).contains(boldBefore))

        markup.pressing = true
        node.applyTextArea(value: updated)
        XCTAssertEqual(f.text, updated)
        XCTAssertEqual(f.selectedRange, NSRange(location: 7, length: 0))
        let boldAfter = (updated as NSString).range(of: "**").location
        XCTAssertTrue(unseen(f).contains(0), "`# ` stays hidden after value update during press")
        XCTAssertFalse(unseen(f).contains(boldAfter), "`**` stays revealed after value update during press")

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
        let expectedRuns = MarkupRuns.editor(updated,
                                             base: Run(text: "", size: PageFacts.defaultRootFontSize, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0),
                                             atoms: MarkdownAtoms(), width: nil, reveal: NSRange(location: 7, length: 0),
                                             font: { engine.font($0) })
        let expectedSpec = Spec(runs: expectedRuns, align: 0, lineClamp: 0, color: [0, 0, 0, 255],
                                overflowWrap: 1, direction: 0, whiteSpace: 1,
                                strut: Run(text: "", size: PageFacts.defaultRootFontSize, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0))
        let expectedP = engine.paragraph(expectedSpec, width: .greatestFiniteMagnitude)
        XCTAssertEqual(measuredWidth, expectedP.width, accuracy: 0.5)
        markup.pressing = false
    }

    /// Reviewer B #2 (iOS): press placement steps past adjacent hidden syntax,
    /// task checkboxes, and inline atoms.
    func testPressPlacementStepsPastHiddenSyntaxTaskPrefixAndAtomCombinations() throws {
        for (text, targetWord, tapOffset) in [
            ("First\n\n> - [ ] task", "task", 7),
            ("First\n\n- [ ] **bold**", "bold", 7),
            ("First\n\n> - [ ] **bold**", "bold", 7),
        ] {
            let (_, _, f) = field(text, focused: true)
            f.selectedRange = NSRange(location: 0, length: 0)
            let markup = try XCTUnwrap(f.markup)
            let expected = (text as NSString).range(of: targetWord).location
            XCTAssertEqual(markup.place(NSRange(location: tapOffset, length: 0), from: NSRange(location: 0, length: 0), in: f.textStorage, press: true),
                           NSRange(location: expected, length: 0), text)
        }
        let atomText = "First\n\n[Quote](t3-citation:1)**bold**"
        let (_, atomNode, atomField) = field(atomText, focused: true)
        atomNode.props["atoms"] = #"[{"name":"citation","link":"t3-citation:"}]"#
        atomNode.props["atomFaces"] = #"[{"source":"[Quote](t3-citation:1)","label":"Quote","icon":"","title":""}]"#
        atomField.selectedRange = NSRange(location: 0, length: 0)
        atomNode.restyleMarkup()
        let atomMarkup = try XCTUnwrap(atomField.markup)
        let boldStart = (atomText as NSString).range(of: "bold").location
        XCTAssertEqual(atomMarkup.place(NSRange(location: 8, length: 0), from: NSRange(location: 0, length: 0), in: atomField.textStorage, press: true),
                       NSRange(location: boldStart, length: 0), "press inside atom before hidden `**` lands at `bold`")
    }

    /// `maxlength` validates the complete rewritten length before applying any
    /// part of a Markdown rewrite.
    func testMaxlengthRejectedWholeBufferReplacementPreservesSource() {
        let initial = "a\n# b\nc"
        let (_, node, f) = field(initial, focused: true)
        node.props["maxlength"] = "7"
        f.selectedRange = NSRange(location: 6, length: 0)
        XCTAssertTrue(unseen(f).contains(2))

        XCTAssertFalse(node.textView(f, shouldChangeTextIn: NSRange(location: 0, length: (initial as NSString).length), replacementText: "1234567"))
        XCTAssertEqual(f.text, initial, "rejected replacement leaves source intact")
        XCTAssertEqual(f.selectedRange, NSRange(location: 6, length: 0))

        XCTAssertFalse(node.textView(f, shouldChangeTextIn: NSRange(location: 0, length: (initial as NSString).length), replacementText: "12345"))
        XCTAssertEqual(f.text, "12345# ", "allowed rewritten length 7 applies and preserves `# `")
        XCTAssertEqual(f.selectedRange, NSRange(location: 5, length: 0))
    }

    /// Pressing a focused content-sized Markdown heading whose `pointerdown`
    /// handler blurs it keeps the field's own contact registered and defers
    /// collapse until the touch or taking gesture ends.
    @MainActor func testPointerDownBlurOnFocusedWrappedHeadingDefersCollapseUntilRelease() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let made = ExactApp.shared.makeSession(label: "self-blur-collapse-ios")
        defer { made.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 1600)
        let win = UIWindow(frame: bounds)
        made.presenter.viewport.frame = bounds
        win.addSubview(made.presenter.viewport)
        win.makeKeyAndVisible()
        defer { win.endEditing(true); win.isHidden = true }
        XCTAssertNil(made.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)

        let upperNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let upper = try XCTUnwrap(upperNode.textArea as? TextArea)
        upperNode.handlers.insert("pointerdown")
        upperNode.handlers.insert("pointerup")
        upperNode.syncPointerRecognizer()
        let rec = try XCTUnwrap(upperNode.gestureRecognizers?.first { $0 is PointerRecognizer } as? PointerRecognizer)

        let unfocusedHeight = upperNode.layoutBounds.height
        made.presenter.onPointer = { id, kind, _ in
            if id == upperNode.id, kind == .down { _ = upper.resignFirstResponder() }
        }

        // Case 1: `pointerdown` blurs the focused heading; heading stays wrapped until touch lifts.
        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        let wrappedHeight = upperNode.layoutBounds.height
        XCTAssertGreaterThan(wrappedHeight, unfocusedHeight + 10)

        let tap1 = Touch(.began, on: upper)
        rec.touchesBegan([tap1], with: Event([tap1]))
        XCTAssertFalse(upper.isFirstResponder, "pointerdown blurred the heading")
        waitForMainQueue()
        XCTAssertEqual(upperNode.layoutBounds.height, wrappedHeight, accuracy: 0.5,
                       "heading must not collapse underneath its own active touch")
        XCTAssertFalse(unseen(upper).contains(0), "`# ` stays revealed while finger is down")

        tap1.currentPhase = .ended
        rec.touchesEnded([tap1], with: Event([tap1]))
        waitFor("own touch ends and blurred heading collapses") { upper.markup?.pressing == false }
        XCTAssertTrue(unseen(upper).contains(0), "`# ` hides once touch ends")
        XCTAssertEqual(upperNode.layoutBounds.height, unfocusedHeight, accuracy: 1.0)

        // Case 2: touch delivered to view and taken by an active gesture; collapse waits for gesture end.
        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        XCTAssertEqual(upperNode.layoutBounds.height, wrappedHeight, accuracy: 0.5)

        let gesture = Gesture(.changed)
        let tap2 = Touch(.began, on: upper, gestures: [gesture])
        rec.touchesBegan([tap2], with: Event([tap2]))
        upper.touchesBegan([tap2], with: Event([tap2]))
        XCTAssertFalse(upper.isFirstResponder)
        tap2.currentPhase = .cancelled
        rec.touchesCancelled([tap2], with: Event([tap2]))
        upper.touchesCancelled([tap2], with: Event([tap2]))
        waitForMainQueue()
        XCTAssertEqual(upperNode.layoutBounds.height, wrappedHeight, accuracy: 0.5,
                       "heading stays wrapped while a gesture holds its touch")

        gesture.end()
        waitFor("taking gesture ends and blurred heading collapses") { upper.markup?.pressing == false }
        XCTAssertTrue(unseen(upper).contains(0))
        XCTAssertEqual(upperNode.layoutBounds.height, unfocusedHeight, accuracy: 1.0)
        made.presenter.onPointer = nil
    }

    private final class HardwareKey: UIKey {
        var code = UIKeyboardHIDUsage.keyboardUpArrow
        var mods = UIKeyModifierFlags.command
        var text = UIKeyCommand.inputUpArrow
        override var keyCode: UIKeyboardHIDUsage { code }
        override var modifierFlags: UIKeyModifierFlags { mods }
        override var characters: String { text }
        override var charactersIgnoringModifiers: String { text }
    }
    private final class HardwarePress: UIPress {
        let k = HardwareKey()
        override var key: UIKey? { k }
    }

    /// A hardware-key caret move during an active iOS touch keeps its requested
    /// source offset (`0`, before `# `) through release rather than getting
    /// pointer placement (`2`).
    func testHardwareKeyMoveDuringTouchPreservesSourceOffsetThroughRelease() {
        let text = "# H\n\nTail"
        let (_, _, f) = field(text, focused: true)
        f.selectedRange = NSRange(location: 5, length: 0)
        XCTAssertTrue(unseen(f).contains(0), "`# ` starts hidden while caret is in Tail")

        let finger = Touch(.began, on: f)
        f.touchesBegan([finger], with: Event([finger]))
        XCTAssertEqual(f.markup?.pressing, true)

        let cmdUp = HardwarePress()
        let pressEvent = UIPressesEvent()
        f.pressesBegan([cmdUp], with: pressEvent)
        // UIKit requests source offset 0 for Command-Up while the key is down.
        f.selectedRange = NSRange(location: 0, length: 0)
        f.pressesEnded([cmdUp], with: pressEvent)
        XCTAssertEqual(f.selectedRange, NSRange(location: 0, length: 0),
                       "Command-Up during a touch keeps source offset 0 rather than pointer-placing to 2")

        finger.currentPhase = .ended
        f.touchesEnded([finger], with: Event([finger]))
        waitFor("touch release reveals heading without moving keyboard caret") { f.markup?.pressing == false }
        XCTAssertEqual(f.selectedRange, NSRange(location: 0, length: 0),
                       "lifting the finger preserves the keyboard-placed offset 0")
        XCTAssertFalse(unseen(f).contains(0), "`# ` reveals after finger lifts")

        // After a keyboard move during a touch, a subsequent touch/gesture move onto hidden syntax still gets pointer placement.
        f.selectedRange = NSRange(location: 5, length: 0)
        XCTAssertTrue(unseen(f).contains(0))
        let finger2 = Touch(.began, on: f)
        f.touchesBegan([finger2], with: Event([finger2]))
        let cmdUp2 = HardwarePress()
        f.pressesBegan([cmdUp2], with: pressEvent)
        f.selectedRange = NSRange(location: 0, length: 0)
        f.pressesEnded([cmdUp2], with: pressEvent)
        XCTAssertEqual(f.selectedRange, NSRange(location: 0, length: 0))
        f.selectedRange = NSRange(location: 1, length: 0)
        XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 0),
                       "touch placement after key release still steps past `# `")
        finger2.currentPhase = .ended
        f.touchesEnded([finger2], with: Event([finger2]))
        waitFor("second touch ends") { f.markup?.pressing == false }
        XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 0))

        // Holding a pure modifier key (Shift) during a touch does not suppress pointer placement.
        f.selectedRange = NSRange(location: 5, length: 0)
        let finger3 = Touch(.began, on: f)
        f.touchesBegan([finger3], with: Event([finger3]))
        let shiftPress = HardwarePress()
        shiftPress.k.code = .keyboardLeftShift
        shiftPress.k.mods = .shift
        shiftPress.k.text = ""
        f.pressesBegan([shiftPress], with: pressEvent)
        f.selectedRange = NSRange(location: 0, length: 0)
        XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 0),
                       "modifier-only key press does not treat a touch selection as keyboard-driven")
        f.pressesEnded([shiftPress], with: pressEvent)
        finger3.currentPhase = .ended
        f.touchesEnded([finger3], with: Event([finger3]))
        waitFor("third touch ends") { f.markup?.pressing == false }
    }
}
#endif
