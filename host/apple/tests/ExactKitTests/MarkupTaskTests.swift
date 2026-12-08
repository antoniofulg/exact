// Interactive task checkboxes in Apple's Markdown editor (LLP 1045 D5/D6, #2418).
import XCTest
@testable import ExactKit
@testable import ExactMarkdown
#if os(macOS)
import AppKit

final class MarkupTaskTests: XCTestCase {
    override func setUp() {
        super.setUp()
        ExactMarkdown.install()
    }

    private func makeEditor(_ source: String) -> (NodeView, TextArea, NSWindow, Presenter, ExactSession) {
        _ = NSApplication.shared
        let presenter = Presenter()
        let session = ExactApp.shared.makeSession(label: "markup-task-mac")
        presenter.session = session
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 500, height: 300), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = presenter.viewport
        presenter.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "textarea", "props": ["id": "editor", "value": source, "markup": "markdown"], "handlers": ["input", "select", "selectionchange"]],
            ["op": "children", "id": 1, "ids": [2]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 500.0, "h": 300.0],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 460.0, "h": 240.0],
        ]))
        let node = presenter.views[2]!
        let field = node.textArea as! TextArea
        field.layoutSubtreeIfNeeded()
        field.atomsChanged()
        field.undoManager?.removeAllActions()
        return (node, field, window, presenter, session)
    }

    func testTaskCheckboxesRenderAndToggleWithoutStealingFocusOrSelection() throws {
        let source = "- [ ] Buy milk\n- [x] Walk [dog](https://example.com)\n  - [ ] Nested"
        let (node, f, window, presenter, session) = makeEditor(source)
        defer { window.close(); session.destroy() }
        var inputs: [String] = []
        presenter.onInput = { _, value in inputs.append(value) }

        let storage = try XCTUnwrap(f.textStorage)
        let runs = storage.taskRuns
        XCTAssertEqual(runs.count, 3)
        XCTAssertEqual(runs.map(\.task.checked), [false, true, false])
        XCTAssertEqual(runs.map(\.task.spokenName), ["Buy milk", "Walk dog", "Nested"])
        // Without the focus, a link's `[` is hidden syntax too.
        XCTAssertEqual(f.accessibilityValue(), "Buy milk\nWalk dog\nNested")

        // Completed task text is dimmed relative to unchecked task text.
        let uncheckedPos = (source as NSString).range(of: "Buy").location
        let checkedPos = (source as NSString).range(of: "Walk").location
        let uncheckedAlpha = (storage.attribute(.foregroundColor, at: uncheckedPos, effectiveRange: nil) as? NSColor)?.alphaComponent ?? 1
        let checkedAlpha = (storage.attribute(.foregroundColor, at: checkedPos, effectiveRange: nil) as? NSColor)?.alphaComponent ?? 1
        XCTAssertLessThan(checkedAlpha, uncheckedAlpha)

        // Checkboxes have layout frames and interactive VoiceOver checkbox elements.
        let frames = f.taskFrames()
        XCTAssertEqual(frames.count, 3)
        XCTAssertEqual(f.taskElements.count, 3)
        let firstElement = f.taskElements[0]
        XCTAssertEqual(firstElement.accessibilityRole(), .checkBox)
        XCTAssertEqual(firstElement.accessibilityLabel(), "Buy milk")
        XCTAssertEqual(firstElement.accessibilityValue() as? Int, 0)
        let hit = frames[0].frame
        XCTAssertTrue(f.atomHit(f.convert(NSPoint(x: hit.midX, y: hit.midY), to: f.superview)) is AtomCatcher)

        // Clicking a checkbox while unfocused toggles via standard `input` without stealing focus.
        let clickPoint = f.convert(NSPoint(x: hit.midX, y: hit.midY), to: nil)
        let down = try XCTUnwrap(NSEvent.mouseEvent(with: .leftMouseDown, location: clickPoint, modifierFlags: [], timestamp: 0,
                                                    windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        XCTAssertTrue(f.pressTask(with: down))
        XCTAssertFalse(window.firstResponder === f, "toggling unfocused editor keeps it unfocused")
        XCTAssertEqual(f.string, "- [x] Buy milk\n- [x] Walk [dog](https://example.com)\n  - [ ] Nested")
        XCTAssertEqual(inputs.count, 1)
        f.atomsChanged()
        XCTAssertTrue(f.taskElements[0] === firstElement, "element identity is preserved across toggle")
        XCTAssertEqual(firstElement.accessibilityValue() as? Int, 1)

        // Undo restores the unchecked task in one native step.
        XCTAssertTrue(f.undoManager?.canUndo == true)
        f.undoManager?.undo()
        XCTAssertEqual(f.string, source)

        // While focused on line 3, toggling line 1 keeps the caret on line 3.
        XCTAssertTrue(window.makeFirstResponder(f))
        let nestedEnd = (f.string as NSString).length
        f.setSelectedRange(NSRange(location: nestedEnd, length: 0))
        XCTAssertTrue(firstElement.accessibilityPerformPress())
        XCTAssertEqual(f.string, "- [x] Buy milk\n- [x] Walk [dog](https://example.com)\n  - [ ] Nested")
        XCTAssertEqual(f.selectedRange(), NSRange(location: nestedEnd, length: 0))

        // Read-only or disabled editors refuse toggling.
        f.isEditable = false
        XCTAssertFalse(f.toggleTask(frames[0].range))
        XCTAssertEqual(f.string, "- [x] Buy milk\n- [x] Walk [dog](https://example.com)\n  - [ ] Nested")
        f.isEditable = true
        node.props["disabled"] = "true"
        XCTAssertFalse(f.toggleTask(frames[0].range))
    }

    func testTaskCaretNavigationBackspaceAndCopyStayAtomic() throws {
        let source = "First\n- [ ] Second"
        let (_, f, window, _, session) = makeEditor(source)
        defer { window.close(); session.destroy() }
        let storage = try XCTUnwrap(f.textStorage)
        let markup = try XCTUnwrap(f.markup)
        let task = try XCTUnwrap(storage.taskRange(at: 6))
        XCTAssertEqual(task, NSRange(location: 6, length: 6))

        // Caret at start or middle of `- [ ] ` lands at start of "Second" (12).
        XCTAssertEqual(markup.place(NSRange(location: 6, length: 0), from: NSRange(location: 5, length: 0), in: storage, press: false), NSRange(location: 12, length: 0))
        XCTAssertEqual(markup.place(NSRange(location: 8, length: 0), from: NSRange(location: 15, length: 0), in: storage, press: false), NSRange(location: 12, length: 0))
        // Stepping backward from start of "Second" (12) crosses the checkbox to end of "First" (5).
        XCTAssertEqual(markup.place(NSRange(location: 11, length: 0), from: NSRange(location: 12, length: 0), in: storage, press: false), NSRange(location: 5, length: 0))

        // Typing inside the task prefix inserts at the start of task text instead of breaking syntax.
        let typed = try XCTUnwrap(markup.rewrite(NSRange(location: 7, length: 0), with: "X", selection: NSRange(location: 7, length: 0), in: storage))
        XCTAssertEqual(typed.edits.first?.range, NSRange(location: 12, length: 0))
        XCTAssertEqual(typed.caret, 13)

        // Backspace at start of "Second" (12) removes the entire `- [ ] ` prefix in one undo step.
        XCTAssertTrue(window.makeFirstResponder(f))
        f.setSelectedRange(NSRange(location: 12, length: 0))
        f.deleteBackward(nil)
        XCTAssertEqual(f.string, "First\nSecond")
        XCTAssertEqual(f.selectedRange(), NSRange(location: 6, length: 0))
        f.undoManager?.undo()
        XCTAssertEqual(f.string, source)

        // Copy of a partial task prefix expands to the full prefix; copying content alone keeps content.
        XCTAssertEqual(markup.copyRange(NSRange(location: 8, length: 6), in: storage), NSRange(location: 6, length: 8))
        XCTAssertEqual(markup.copyRange(NSRange(location: 12, length: 6), in: storage), NSRange(location: 12, length: 6))
    }

    func testTaskEditorRunsMeasureCheckboxBox() throws {
        let base = Run(text: "", size: 16, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        let runs = MarkupRuns.editor("- [ ] Buy milk", base: base, atoms: MarkdownAtoms(), width: 300) { r in
            NSFont.systemFont(ofSize: r.size)
        }
        let box = try XCTUnwrap(runs.first?.box)
        let expected = TaskBoxAttachment.bounds(for: NSFont.systemFont(ofSize: 16))
        XCTAssertEqual(box.width, expected.width, accuracy: 0.5)
        XCTAssertEqual(box.height, expected.height, accuracy: 0.5)
        XCTAssertEqual(runs.last?.text, "Buy milk")
    }
}
#elseif os(iOS)
import UIKit

final class MarkupTaskTests: XCTestCase {
    private var window: UIWindow!

    override func setUp() {
        super.setUp()
        ExactMarkdown.install()
    }

    private func makeEditor(_ source: String) -> (NodeView, TextArea, Presenter, ExactSession) {
        let presenter = Presenter()
        let session = ExactApp.shared.makeSession(label: "markup-task-ios")
        presenter.session = session
        window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 320))
        presenter.viewport.frame = window.bounds
        window.addSubview(presenter.viewport)
        window.makeKeyAndVisible()
        presenter.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "textarea", "props": ["id": "editor", "value": source, "markup": "markdown"], "handlers": ["input", "select", "selectionchange"]],
            ["op": "children", "id": 1, "ids": [2]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 320.0],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 360.0, "h": 240.0],
        ]))
        let node = presenter.views[2]!
        let field = node.textArea as! TextArea
        field.layoutIfNeeded()
        field.atomsChanged()
        field.undoManager?.removeAllActions()
        return (node, field, presenter, session)
    }

    func testIOSTaskCheckboxesRenderToggleAndExposeVoiceOverToggleButton() throws {
        let source = "- [ ] Buy milk\n- [x] Walk dog"
        let (node, f, presenter, session) = makeEditor(source)
        defer { session.destroy() }
        var inputs: [String] = []
        presenter.onInput = { _, value in inputs.append(value) }

        XCTAssertEqual(f.textStorage.taskRuns.count, 2)
        let frames = f.taskFrames()
        XCTAssertEqual(frames.count, 2)
        XCTAssertEqual(f.taskElements.count, 2)
        let first = f.taskElements[0]
        XCTAssertEqual(first.accessibilityLabel, "Buy milk")
        XCTAssertEqual(first.accessibilityValue, "0")
        XCTAssertTrue(first.accessibilityTraits.contains(.toggleButton))
        XCTAssertTrue(node.accessibilityElements?.contains { $0 as AnyObject === first } == true)

        // Expanded touch target hits the checkbox, but does not swallow taps far into the task text.
        XCTAssertEqual(f.task(at: CGPoint(x: frames[0].frame.midX, y: frames[0].frame.midY))?.range, frames[0].range)
        XCTAssertNil(f.task(at: CGPoint(x: frames[0].frame.maxX + 40, y: frames[0].frame.midY)))

        // Toggling while unfocused updates source via standard `input` without popping keyboard focus.
        XCTAssertTrue(first.accessibilityActivate())
        XCTAssertFalse(f.isFirstResponder)
        XCTAssertEqual(f.text, "- [x] Buy milk\n- [x] Walk dog")
        XCTAssertEqual(inputs.count, 1)
        f.atomsChanged()
        XCTAssertTrue(f.taskElements[0] === first)
        XCTAssertEqual(first.accessibilityValue, "1")

        // Focusing at the end of line 2 and toggling line 1 preserves selection on line 2.
        XCTAssertTrue(f.becomeFirstResponder())
        let end = (f.text as NSString).length
        f.selectedRange = NSRange(location: end, length: 0)
        XCTAssertTrue(f.toggleTask(frames[0].range))
        XCTAssertEqual(f.text, "- [ ] Buy milk\n- [x] Walk dog")
        XCTAssertEqual(f.selectedRange, NSRange(location: end, length: 0))

        // Backspace at the start of "Buy milk" removes the whole `- [ ] ` prefix.
        f.selectedRange = NSRange(location: 6, length: 0)
        f.deleteBackward()
        XCTAssertEqual(f.text, "Buy milk\n- [x] Walk dog")
        XCTAssertEqual(f.selectedRange, NSRange(location: 0, length: 0))
    }
}
#endif
