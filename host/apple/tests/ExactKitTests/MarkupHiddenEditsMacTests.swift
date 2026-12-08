// Editing, deletion, Return, maxlength and untracked deferred-blur tests for
// the macOS Markdown editor's hidden source (`MarkupHiddenTests` split).
#if os(macOS)
import AppKit
import XCTest
@testable import ExactKit
@testable import ExactMarkdown

extension MarkupHiddenTests {
    /// A composition over hidden source starts only if its marked text fits
    /// `maxlength` after the deletion it makes: one that does not changes
    /// nothing, neither the text nor the caret.
    func testACompositionThatWouldNotFitMaxlengthChangesNothing() {
        let initial = "a\n# b\nc"
        let (node, f, window) = editor(initial, selection: NSRange(location: 6, length: 0))
        defer { window.close() }
        node.props["maxlength"] = "7"
        XCTAssertTrue(unseen(f).contains(2), "`# ` is hidden while the caret is on `c`")

        // Keeping the hidden `# ` makes 9 units.
        f.setMarkedText("1234567", selectedRange: NSRange(location: 7, length: 0),
                        replacementRange: NSRange(location: 0, length: (initial as NSString).length))
        XCTAssertEqual(f.string, initial, "no visible text is deleted")
        XCTAssertFalse(f.hasMarkedText())
        XCTAssertEqual(f.selectedRange(), NSRange(location: 6, length: 0), "the caret stays")

        // Over the hidden `# ` alone: the caret does not move to compose after it.
        f.setMarkedText("1234567", selectedRange: NSRange(location: 7, length: 0),
                        replacementRange: NSRange(location: 2, length: 2))
        XCTAssertEqual(f.string, initial)
        XCTAssertFalse(f.hasMarkedText())
        XCTAssertEqual(f.selectedRange(), NSRange(location: 6, length: 0))

        // 7 units fit, and commit.
        f.setMarkedText("12345", selectedRange: NSRange(location: 5, length: 0),
                        replacementRange: NSRange(location: 0, length: (initial as NSString).length))
        XCTAssertTrue(f.hasMarkedText())
        f.unmarkText()
        XCTAssertEqual(f.string, "12345# ")

        // A value already over `maxlength` takes no composition that leaves it over,
        // as AppKit's commit would drop it: 9 units to 8 under `maxlength` 7.
        let overlong = "aa\n# b\ncc"
        let (node2, f2, window2) = editor(overlong, selection: NSRange(location: 8, length: 0))
        defer { window2.close() }
        node2.props["maxlength"] = "7"
        f2.setMarkedText("123456", selectedRange: NSRange(location: 6, length: 0),
                         replacementRange: NSRange(location: 0, length: (overlong as NSString).length))
        XCTAssertEqual(f2.string, overlong)
        XCTAssertFalse(f2.hasMarkedText())
        XCTAssertEqual(f2.selectedRange(), NSRange(location: 8, length: 0))
    }

    /// A `beforeinput` handler that lowers `maxlength` during a Markdown
    /// rewrite (paste/typing or composition deletion) blocks the rewrite
    /// against the updated limit before its first edit applies.
    func testBeforeInputLoweringMaxlengthBlocksMarkdownRewrite() {
        let initial = "A [x](u) B"
        let (node, f, window) = editor(initial, selection: NSRange(location: 3, length: 5))
        defer { window.close() }
        presenter.views[node.id] = node
        node.handlers.insert("beforeinput")
        var heard = 0
        presenter.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.props["maxlength"] = "10"
        }
        defer { presenter.fieldSelections.onBeforeInput = nil }

        // Select `x](u)` and paste `xyz`: rewrite wants `A [xyz](u) B` (length 12 > 10).
        XCTAssertFalse(f.shouldChangeText(in: NSRange(location: 3, length: 5), replacementString: "xyz"))
        XCTAssertEqual(heard, 1, "beforeinput ran")
        XCTAssertEqual(f.string, initial, "updated maxlength 10 rejects the rewrite")

        // Composition over `x](u)` with `beforeinput` (`deleteByComposition`) lowering maxlength to 10.
        node.props["maxlength"] = nil
        heard = 0
        f.setMarkedText("xyz", selectedRange: NSRange(location: 3, length: 0),
                        replacementRange: NSRange(location: 3, length: 5))
        XCTAssertEqual(heard, 1, "deleteByComposition beforeinput ran")
        XCTAssertEqual(f.string, initial, "updated maxlength 10 rejects the composition rewrite")
        XCTAssertFalse(f.hasMarkedText())
    }

    /// A `beforeinput` handler that normalizes the field's text to a
    /// canonically equivalent string with different UTF-16 code units cancels a
    /// saved Markdown rewrite so stale UTF-16 ranges never delete a delimiter.
    func testBeforeInputNormalizingTextCancelsSavedMarkdownRewrite() {
        let decomposed = "e\u{0301} [x](u)"
        let composed = "\u{00E9} [x](u)"
        XCTAssertEqual(decomposed, composed, "Swift String equality treats them as equal")
        XCTAssertNotEqual(decomposed.utf16.count, composed.utf16.count)

        let (node, f, window) = editor(decomposed, selection: NSRange(location: 4, length: 5))
        defer { window.close() }
        presenter.views[node.id] = node
        node.handlers.insert("beforeinput")
        var heard = 0
        presenter.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.writeValue(composed, into: f)
        }
        defer { presenter.fieldSelections.onBeforeInput = nil }

        // Explicit UTF-16 replacement range 4..<9 (`x](u)` in `decomposed`);
        // after normalization to `composed`, offset 4 is `]`.
        f.setMarkedText("a", selectedRange: NSRange(location: 1, length: 0),
                        replacementRange: NSRange(location: 4, length: 5))
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.string, composed, "saved composition deletion must not delete `]`")
        XCTAssertTrue(f.string.utf16.elementsEqual(composed.utf16))
        XCTAssertFalse(f.hasMarkedText())

        // Same normalization during `shouldChangeText` over `x](u)`.
        node.writeValue(decomposed, into: f)
        f.setSelectedRange(NSRange(location: 4, length: 5))
        heard = 0
        XCTAssertFalse(f.shouldChangeText(in: NSRange(location: 4, length: 5), replacementString: "y"))
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.string, composed, "saved replacement must not delete `]`")
        XCTAssertTrue(f.string.utf16.elementsEqual(composed.utf16))
    }

    /// A deletion beside a link's `[` takes the grapheme past it and past
    /// all the source a ranged edit keeps there: hidden runs, merged or not,
    /// and other links' `[`. Hidden here by a press that froze the blocks'
    /// marks while a key moved the caret, or shown in the caret's block.
    func testADeletionBesideALinksBracketSkipsTheKeptSourcePastIt() throws {
        /// Backspace (or Delete) at `caret` in `text` with the first block's marks frozen hidden.
        func delete(_ text: String, at caret: Int, forward: Bool = false) -> String {
            let (_, f, window) = editor(text, selection: NSRange(location: (text as NSString).length, length: 0))
            defer { window.close() }
            XCTAssertTrue(unseen(f).contains((text as NSString).range(of: "[").location), "\(text): the first `[` is hidden")
            f.markup?.pressing = true
            f.handlingKey = true
            f.setSelectedRange(NSRange(location: caret, length: 0))
            f.handlingKey = false
            f.doCommand(by: forward ? #selector(NSResponder.deleteForward(_:)) : #selector(NSResponder.deleteBackward(_:)))
            f.markup?.pressing = false
            return f.string
        }
        // Past the first link's destination to its label.
        XCTAssertEqual(delete("[A](u)[X](v)\n\nTail", at: 7), "[](u)[X](v)\n\nTail")
        // Past a hidden `**` merged with the `[`: nothing is before it.
        XCTAssertEqual(delete("**[a](u)**\n\nTail", at: 3), "**[a](u)**\n\nTail")
        // Forward past a hidden `**` merged with the `[`.
        XCTAssertEqual(delete("[**b**](u)\n\nTail", at: 0, forward: true), "[****](u)\n\nTail")

        // Shown: past a destination and the `[` before it.
        let text = "[](u)[b](v)"
        let (_, f, window) = editor(text, selection: NSRange(location: 6, length: 0))
        defer { window.close() }
        f.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        XCTAssertEqual(f.string, text, "nothing visible is before the second `[`")
        f.setSelectedRange(NSRange(location: 0, length: 0))
        f.doCommand(by: #selector(NSResponder.deleteForward(_:)))
        XCTAssertEqual(f.string, "[](u)[](v)", "past the first link and the second `[`")

        // Past an empty link into a combining mark whose source grapheme straddles
        // the preceding link's `)`: only the combining mark is deleted.
        let accented = "[x](u)\u{0301}[](v)[b](w)"
        let (_, fc, wc) = editor(accented, selection: NSRange(location: (accented as NSString).range(of: "b").location, length: 0))
        defer { wc.close() }
        fc.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        XCTAssertEqual(fc.string, "[x](u)[](v)[b](w)", "protected `)` of the first link stays intact")
        XCTAssertEqual(fc.selectedRange(), NSRange(location: 6, length: 0))

        let stacked = "[x](u)\u{0301}\u{0302}[](v)[b](w)"
        let (_, fs, ws) = editor(stacked, selection: NSRange(location: (stacked as NSString).range(of: "b").location, length: 0))
        defer { ws.close() }
        fs.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        XCTAssertEqual(fs.string, "[x](u)[](v)[b](w)", "stacked combining marks delete together without touching `)`")

        // Past empty links into a task checkbox or an inline atom: outward expansion deletes it whole.
        let taskLine = "- [ ] [](u)[b](v)"
        let (_, ft, wt) = editor(taskLine, selection: NSRange(location: (taskLine as NSString).range(of: "b").location, length: 0))
        defer { wt.close() }
        ft.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        XCTAssertEqual(ft.string, "[](u)[b](v)", "checkbox prefix deleted whole, not left as `- [ ]`")
        XCTAssertEqual(ft.selectedRange(), NSRange(location: 0, length: 0))

        let atomBefore = "[Quote](t3-citation:1)[](u)[b](v)"
        let (na, fa, wa) = editor(atomBefore, selection: NSRange(location: (atomBefore as NSString).range(of: "b").location, length: 0))
        defer { wa.close() }
        na.props["atoms"] = #"[{"name":"citation","link":"t3-citation:"}]"#
        na.props["atomFaces"] = #"[{"source":"[Quote](t3-citation:1)","label":"Quote","icon":"","title":""}]"#
        na.restyleMarkup()
        fa.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        XCTAssertEqual(fa.string, "[](u)[b](v)", "inline atom deleted whole past empty link")
        XCTAssertEqual(fa.selectedRange(), NSRange(location: 0, length: 0))

        let atomAfter = "[](u)[Quote](t3-citation:1)"
        let (nf, ff, wf) = editor(atomAfter, selection: NSRange(location: 0, length: 0))
        defer { wf.close() }
        nf.props["atoms"] = #"[{"name":"citation","link":"t3-citation:"}]"#
        nf.props["atomFaces"] = #"[{"source":"[Quote](t3-citation:1)","label":"Quote","icon":"","title":""}]"#
        nf.restyleMarkup()
        ff.doCommand(by: #selector(NSResponder.deleteForward(_:)))
        XCTAssertEqual(ff.string, "[](u)", "forward delete past empty link deletes inline atom whole")
    }

    /// Return over a selection that holds hidden source keeps it, in one undo
    /// step, and breaks the line as the same selection does with its marks
    /// showing: an emptied quote line goes on as a quote.
    func testReturnOverHiddenSourceKeepsItInOneUndoStep() throws {
        // Return over `0..<end` of `text`, a script's selection while a press
        // begun in `Tail` keeps its `# ` or `> ` hidden: the result and caret;
        // then the result with the mark showing and selected less the mark.
        func returnOver(_ text: String, through end: Int) throws -> (hidden: String, caret: NSRange, shown: String) {
            let (node, f, window) = editor(text, selection: NSRange(location: (text as NSString).length, length: 0))
            defer { window.close() }
            XCTAssertTrue(unseen(f).contains(0), text)
            f.markup?.pressing = true
            _ = node.showSelection(NSRange(location: 0, length: end), scripted: true)
            f.insertNewline(nil)
            let hidden = f.string, caret = f.selectedRange()
            try XCTUnwrap(f.undoManager).undo()
            XCTAssertEqual(f.string, text, "one undo step restores \(text)")
            f.markup?.pressing = false
            f.setSelectedRange(NSRange(location: 2, length: end - 2))
            XCTAssertFalse(unseen(f).contains(0), "the mark shows: \(text)")
            f.insertNewline(nil)
            return (hidden, caret, f.string)
        }
        for (text, end, expected, caret) in [("# Title\n\nTail", 3, "# \nitle\n\nTail", 3), ("> quote\n\nTail", 4, "> \n> ote\n\nTail", 5),
                                             ("> quote\n\nTail", 7, "> \n> \n\nTail", 5)] {
            let result = try returnOver(text, through: end)
            XCTAssertEqual(result.hidden, expected, "the hidden mark stays: \(text) through \(end)")
            XCTAssertEqual(result.caret, NSRange(location: caret, length: 0), "\(text) through \(end)")
            XCTAssertEqual(result.shown, expected, "as with the mark showing: \(text) through \(end)")
        }

        // Plain paragraph crossing a link's closing delimiter: delete selected
        // label text and place the newline after the retained destination.
        let plain = "Text [a link](u)."
        let plainNS = plain as NSString
        let (_, fp, wp) = editor(plain, selection: NSRange(location: plainNS.range(of: "k").location, length: 6))
        defer { wp.close() }
        fp.insertNewline(nil)
        XCTAssertEqual(fp.string, "Text [a lin](u)\n", "newline lands after retained destination in plain paragraph")
        XCTAssertEqual(fp.selectedRange(), NSRange(location: 16, length: 0))
        try XCTUnwrap(fp.undoManager).undo()
        XCTAssertEqual(fp.string, plain, "one undo step restores plain paragraph with link")

        // Selection ending right after `](u)` (period unselected) also breaks after `](u)`.
        fp.setSelectedRange(NSRange(location: plainNS.range(of: "k").location, length: 5))
        fp.insertNewline(nil)
        XCTAssertEqual(fp.string, "Text [a lin](u)\n.", "selection ending at `](u)` breaks after destination")
        XCTAssertEqual(fp.selectedRange(), NSRange(location: 16, length: 0))
        try XCTUnwrap(fp.undoManager).undo()
        XCTAssertEqual(fp.string, plain)

        // Selection covering the whole label through the closing period keeps `[](u)`.
        fp.setSelectedRange(NSRange(location: plainNS.range(of: "a link").location, length: 11))
        fp.insertNewline(nil)
        XCTAssertEqual(fp.string, "Text [](u)\n")
        try XCTUnwrap(fp.undoManager).undo()
        XCTAssertEqual(fp.string, plain)

        let list = "- item [link](u) tail"
        let listNS = list as NSString
        let (_, fl, wl) = editor(list, selection: NSRange(location: listNS.range(of: "nk").location, length: 8))
        defer { wl.close() }
        fl.insertNewline(nil)
        XCTAssertEqual(fl.string, "- item [li](u)\n- ail", "link destination stays and list continues")
        try XCTUnwrap(fl.undoManager).undo()
        XCTAssertEqual(fl.string, list, "one undo step restores list with link")

        // Selecting the whole label through ` t` in a list keeps `[](u)` instead of deleting the link.
        fl.setSelectedRange(NSRange(location: listNS.range(of: "link").location, length: 10))
        fl.insertNewline(nil)
        XCTAssertEqual(fl.string, "- item [](u)\n- ail")
        try XCTUnwrap(fl.undoManager).undo()
        XCTAssertEqual(fl.string, list)

        // Merged hidden syntax (`**` + `[`) before an unrelated empty link must
        // not treat the empty link's destination as enclosing the preceding text.
        let adjacentA = "**a**[](u) tail\n\nOther"
        let (na, fa, wa) = editor(adjacentA, selection: NSRange(location: (adjacentA as NSString).length, length: 0))
        defer { wa.close() }
        XCTAssertTrue(unseen(fa).contains(3), "closing `**` and `[` are hidden while caret is in Other")
        fa.markup?.pressing = true
        _ = na.showSelection(NSRange(location: 2, length: 8), scripted: true) // `a**[](u)`
        fa.insertNewline(nil)
        XCTAssertEqual(fa.string, "**\n**[](u) tail\n\nOther", "empty link stays after the line break")
        try XCTUnwrap(fa.undoManager).undo()
        XCTAssertEqual(fa.string, adjacentA)
        fa.markup?.pressing = false

        let adjacentB = "First\n\n**bold**[](/u) tail"
        let (nb, fb, wb) = editor(adjacentB, selection: NSRange(location: 0, length: 0))
        defer { wb.close() }
        XCTAssertTrue(unseen(fb).contains(13), "block 2's `**` and `[` are hidden while caret is in First")
        fb.markup?.pressing = true
        _ = nb.showSelection(NSRange(location: 9, length: 17), scripted: true) // `bold**[](/u) tail`
        fb.insertNewline(nil)
        XCTAssertEqual(fb.string, "First\n\n**\n**[](/u)", "unrelated empty link stays after the line break")
        try XCTUnwrap(fb.undoManager).undo()
        XCTAssertEqual(fb.string, adjacentB)
        fb.markup?.pressing = false

        // Hidden bold marks inside a link's label still detect the enclosing link's destination.
        let boldLink = "[a**b**](u) tail\n\nOther"
        let (nc, fc, wc) = editor(boldLink, selection: NSRange(location: (boldLink as NSString).length, length: 0))
        defer { wc.close() }
        XCTAssertTrue(unseen(fc).contains(2), "inner `**` is hidden while caret is in Other")
        fc.markup?.pressing = true
        _ = nc.showSelection(NSRange(location: 1, length: 15), scripted: true) // `a**b**](u) tail`
        fc.insertNewline(nil)
        XCTAssertEqual(fc.string, "[****](u)\n\n\nOther", "newline lands after the enclosing link's destination")
        try XCTUnwrap(fc.undoManager).undo()
        XCTAssertEqual(fc.string, boldLink)
        fc.markup?.pressing = false
    }

    /// A press that no editor tracks (a focusable pressable view's, an
    /// untracked Markdown textarea's) holds a deferred blur until its button
    /// comes up, so the upper field's collapse cannot move the pressed view first.
    @MainActor func testAPressNoEditorTracksHoldsADeferredBlurUntilItsUp() throws {
        _ = NSApplication.shared
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let session = ExactApp.shared.makeSession(label: "untracked-press-deferred-blur")
        defer { session.destroy() }
        let bounds = NSRect(x: 0, y: 0, width: 320, height: 1600)
        let window = NSWindow(contentRect: bounds, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = ExactView(session: session)
        defer { window.makeFirstResponder(nil); window.close() }
        XCTAssertNil(session.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)
        let upperNode = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let afterNode = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-after" })
        let lowerNode = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized-tall-leading" })
        let upper = try XCTUnwrap(upperNode.textArea as? TextArea)
        let lower = try XCTUnwrap(lowerNode.textArea as? TextArea)
        window.contentView?.layoutSubtreeIfNeeded()
        let unfocusedHeight = upperNode.layoutBounds.height

        func current(_ type: NSEvent.EventType, at point: NSPoint, number: Int) throws -> NSEvent {
            let event = try XCTUnwrap(NSEvent.mouseEvent(with: type, location: point, modifierFlags: [],
                                                         timestamp: ProcessInfo.processInfo.systemUptime,
                                                         windowNumber: window.windowNumber, context: nil,
                                                         eventNumber: number, clickCount: 1, pressure: 1))
            NSApp.postEvent(event, atStart: true)
            return try XCTUnwrap(NSApp.nextEvent(matching: .any, until: .distantPast, inMode: .default, dequeue: true))
        }
        addTeardownBlock {
            let other = NSEvent.otherEvent(with: .applicationDefined, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0,
                                           context: nil, subtype: 0, data1: 0, data2: 0)!
            NSApp.postEvent(other, atStart: true)
            _ = NSApp.nextEvent(matching: .applicationDefined, until: .distantPast, inMode: .default, dequeue: true)
        }
        /// Focuses the upper field's heading, so it wraps, and returns its height.
        func wrapUpper() -> CGFloat {
            XCTAssertTrue(window.makeFirstResponder(upper))
            upper.setSelectedRange(NSRange(location: 2, length: 0))
            XCTAssertGreaterThan(upperNode.layoutBounds.height, unfocusedHeight + 10, "the focused heading wraps")
            return upperNode.layoutBounds.height
        }
        /// The press `down` blurred the upper field: it stays as it was over
        /// the next turns, and collapses once the window's monitor has seen
        /// the up and the pressed view has had it.
        func holdsUntilUp(_ what: String, _ wrapped: CGFloat, down: NSEvent, number: Int, up: (NSEvent) -> Void) throws {
            XCTAssertFalse(upper.focused, what)
            waitForMainQueue()
            waitForMainQueue()
            XCTAssertEqual(upperNode.layoutBounds.height, wrapped, accuracy: 0.5, "\(what): held while the button is down")
            let release = try current(.leftMouseUp, at: down.locationInWindow, number: number)
            // The monitor runs in `sendEvent`; this window, which never had the down, delivers the up to no view.
            NSApp.sendEvent(release)
            XCTAssertEqual(upperNode.layoutBounds.height, wrapped, accuracy: 0.5, "\(what): held until the view has the up")
            up(release)
            waitFor("\(what): collapses after the up") { abs(upperNode.layoutBounds.height - unfocusedHeight) <= 1 }
        }

        // A focusable pressable view with no `pointer*` handler: its press fires at the point it went down on.
        afterNode.handlers.insert("press")
        afterNode.props["tabIndex"] = "0"
        var presses = 0
        session.presenter.onPress = { id in if id == afterNode.id { presses += 1 } }
        defer { session.presenter.onPress = nil; session.presenter.onPointer = nil }
        var wrapped = wrapUpper()
        var point = afterNode.convert(NSPoint(x: afterNode.bounds.midX, y: afterNode.bounds.midY), to: nil)
        var down = try current(.leftMouseDown, at: point, number: 81)
        afterNode.mouseDown(with: down)
        XCTAssertTrue(afterNode.pressed)
        try holdsUntilUp("a pressable view", wrapped, down: down, number: 81) { afterNode.mouseUp(with: $0) }
        XCTAssertEqual(presses, 1, "the press fires where it went down")

        // An untracked (not selectable) Markdown textarea whose `pointerdown` blurs the upper field.
        lower.isSelectable = false
        lowerNode.handlers.insert("pointerdown")
        lowerNode.handlers.insert("pointerup")
        session.presenter.onPointer = { id, kind, _ in
            if id == lowerNode.id, kind == .down { window.makeFirstResponder(nil) }
        }
        wrapped = wrapUpper()
        point = lowerNode.convert(NSPoint(x: lowerNode.bounds.midX, y: lowerNode.bounds.midY), to: nil)
        down = try current(.leftMouseDown, at: point, number: 82)
        lower.mouseDown(with: down)
        XCTAssertEqual(upperNode.layoutBounds.height, wrapped, accuracy: 0.5, "an untracked press does not end at its down")
        XCTAssertEqual(lower.markup?.pressing, false, "an untracked press is not the editor's")
        try holdsUntilUp("an untracked textarea", wrapped, down: down, number: 82) { lowerNode.mouseUp(with: $0) }

        // An embedded native view taking first responder in `mouseDragged` while Exact tracks no chain.
        final class EmbeddedResponder: NSView { override var acceptsFirstResponder: Bool { true } }
        let embedded = EmbeddedResponder(frame: NSRect(x: 0, y: 0, width: 20, height: 20))
        window.contentView?.addSubview(embedded)
        defer { embedded.removeFromSuperview() }
        wrapped = wrapUpper()
        let drag = try current(.leftMouseDragged, at: point, number: 83)
        XCTAssertTrue(window.makeFirstResponder(embedded))
        try holdsUntilUp("an embedded native view drag", wrapped, down: drag, number: 83) { _ in }
    }

    /// Return and Markdown formatting check the rewritten edit against
    /// `maxlength` before applying it and install the resulting selection only
    /// after the edit succeeds, preventing `NSRangeException` at the limit.
    func testReturnAndFormatAtMaxlengthDoNotCrashOrExceedLimit() throws {
        // Reviewer A's case: `[x](u)` (length 6) with `maxlength="6"`, Return over `](u)` (2..<6).
        let (node, f, window) = editor("[x](u)", selection: NSRange(location: 2, length: 4))
        defer { window.close() }
        presenter.views[node.id] = node
        node.props["maxlength"] = "6"
        f.insertNewline(nil)
        XCTAssertEqual(f.string, "[x](u)", "newline past maxlength is rejected without crashing")
        XCTAssertEqual(f.selectedRange(), NSRange(location: 2, length: 4), "selection stays intact on rejection")
        XCTAssertEqual(f.undoManager?.canUndo, false, "no empty undo step is registered")
        XCTAssertNil(presenter.fieldSelections.inputDetails[node.id], "rejected newline clears inputDetails")

        // Return over `x](u)` (1..<6) deletes `x` and appends `\n` -> `[](u)\n` (length 6 <= 6): allowed.
        f.setSelectedRange(NSRange(location: 1, length: 5))
        f.insertNewline(nil)
        XCTAssertEqual(f.string, "[](u)\n")
        XCTAssertEqual(f.selectedRange(), NSRange(location: 6, length: 0))
        try XCTUnwrap(f.undoManager).undo()
        XCTAssertEqual(f.string, "[x](u)")

        // Indented list continuation at `maxlength` also rejects cleanly instead of setting an out-of-bounds caret.
        let (listNode, fl, wl) = editor("    - a", selection: NSRange(location: 7, length: 0))
        defer { wl.close() }
        presenter.views[listNode.id] = listNode
        listNode.props["maxlength"] = "7"
        fl.insertNewline(nil)
        XCTAssertEqual(fl.string, "    - a")
        XCTAssertEqual(fl.selectedRange(), NSRange(location: 7, length: 0))
        XCTAssertEqual(fl.undoManager?.canUndo, false)

        // Formatting that exceeds `maxlength` returns false without crashing on `setSelectedRange`.
        let (boldNode, fb, wb) = editor("a", selection: NSRange(location: 0, length: 1))
        defer { wb.close() }
        presenter.views[boldNode.id] = boldNode
        boldNode.props["maxlength"] = "2"
        XCTAssertFalse(boldNode.formatMarkup("bold"))
        XCTAssertEqual(fb.string, "a")
        XCTAssertEqual(fb.selectedRange(), NSRange(location: 0, length: 1))
    }

    /// Return that its `beforeinput` turned into nothing (the handler made the
    /// field read-only) leaves no `input` details for a later `input` to take.
    func testAReturnThatChangesNothingLeavesNoInputDetails() {
        let (node, f, window) = editor("- a", selection: NSRange(location: 3, length: 0))
        defer { window.close() }
        presenter.views[node.id] = node
        node.handlers.insert("beforeinput")
        presenter.fieldSelections.onBeforeInput = { id, _, _, _ in if id == node.id { f.isEditable = false } }
        defer { presenter.fieldSelections.onBeforeInput = nil }
        f.insertNewline(nil)
        XCTAssertEqual(f.string, "- a", "a read-only field takes no line break")
        XCTAssertNil(presenter.fieldSelections.inputDetails[node.id], "no `insertLineBreak` is left for a later input")
    }

    /// When `deleteByComposition` `beforeinput` moves the selection without
    /// changing the text, an implicit-range composition uses the live selection.
    func testBeforeInputMovingSelectionRecomputesCompositionRewrite() {
        let initial = "A [x](u) B"
        let (node, f, window) = editor(initial, selection: NSRange(location: 3, length: 5))
        defer { window.close() }
        presenter.views[node.id] = node
        node.handlers.insert("beforeinput")
        var deletes = 0
        presenter.fieldSelections.onBeforeInput = { id, _, _, input in
            guard id == node.id, input.inputType == "deleteByComposition" else { return }
            deletes += 1
            f.setSelectedRange(NSRange(location: 10, length: 0))
        }
        defer { presenter.fieldSelections.onBeforeInput = nil }

        f.setMarkedText("a", selectedRange: NSRange(location: 1, length: 0),
                        replacementRange: NSRange(location: NSNotFound, length: 0))
        XCTAssertEqual(deletes, 1)
        XCTAssertEqual(f.string, "A [x](u) Ba", "composition lands at the moved caret without deleting `x`")
        XCTAssertTrue(f.hasMarkedText())
        f.unmarkText()
    }

    /// `shouldChangeText` recomputes the Markdown rewrite and `maxlength` check
    /// from the live storage and selection after `beforeinput` returns, and
    /// falls back to the plain native edit when `beforeinput` turns Markdown
    /// off or makes the live rewrite `nil` (such as Select All).
    func testShouldChangeTextRecomputesRewriteAndFallbackAfterBeforeInput() {
        // 1. Caret moves to another paragraph in `beforeinput`, hiding `**` before replacing `**bold** [x](u)`.
        let twoParagraphs = "**bold** [x](u)\n\nOther"
        let (node, f, window) = editor(twoParagraphs, selection: NSRange(location: 2, length: 0))
        defer { window.close() }
        presenter.views[node.id] = node
        node.handlers.insert("beforeinput")
        var heard = 0
        defer { presenter.fieldSelections.onBeforeInput = nil }

        presenter.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            f.setSelectedRange(NSRange(location: 17, length: 0))
        }
        XCTAssertFalse(f.shouldChangeText(in: NSRange(location: 0, length: 15), replacementString: "Z"))
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.string, "**Z**[](u)\n\nOther", "both `**` pairs hidden by `beforeinput` stay kept")

        // 2. Caret at end (`# ` hidden); `beforeinput` sets Select All (`0..<8`) so `# ` reveals and native edit replaces all.
        let heading = "# a\nTail"
        node.writeValue(heading, into: f)
        f.setSelectedRange(NSRange(location: 8, length: 0))
        XCTAssertTrue(unseen(f).contains(0))
        heard = 0
        presenter.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            f.setSelectedRange(NSRange(location: 0, length: 8))
        }
        XCTAssertTrue(f.shouldChangeText(in: NSRange(location: 0, length: 8), replacementString: "X"),
                      "Select All from `beforeinput` falls through to native replacement")
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.string, heading, "no stale rewrite mutated storage")

        // 3. Caret in heading (`# ` shown, pre-beforeinput rewrite is nil); `beforeinput` moves caret to end, hiding `# `.
        node.writeValue(heading, into: f)
        f.setSelectedRange(NSRange(location: 2, length: 0))
        XCTAssertFalse(unseen(f).contains(0))
        heard = 0
        presenter.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            f.setSelectedRange(NSRange(location: 8, length: 0))
        }
        XCTAssertFalse(f.shouldChangeText(in: NSRange(location: 0, length: 4), replacementString: "X"),
                       "newly hidden `# ` is rewritten after `beforeinput`")
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.string, "# XTail", "newly hidden `# ` is preserved")

        // 4. `beforeinput` turns off `markup`: falls back to plain edit (`super.shouldChangeText`).
        let link = "see [docs](http://x) now"
        node.writeValue(link, into: f)
        f.setSelectedRange(NSRange(location: 4, length: 16))
        heard = 0
        presenter.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.props["markup"] = nil
            node.configureMarkup()
        }
        XCTAssertTrue(f.shouldChangeText(in: NSRange(location: 4, length: 16), replacementString: "Z"),
                      "turning off Markdown in `beforeinput` allows the plain edit")
        XCTAssertEqual(heard, 1)
        XCTAssertNil(f.markup)
        XCTAssertEqual(f.string, link)

        // 5. Turning off `markup` while lowering `maxlength` rejects the plain fallback and clears `inputDetails`.
        node.props["markup"] = "markdown"
        node.configureMarkup()
        node.writeValue("a[b](u)", into: f)
        f.setSelectedRange(NSRange(location: 2, length: 5))
        heard = 0
        presenter.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.props["markup"] = nil
            node.props["maxlength"] = "4"
            node.configureMarkup()
        }
        XCTAssertFalse(f.shouldChangeText(in: NSRange(location: 2, length: 5), replacementString: "123456"))
        XCTAssertEqual(heard, 1)
        XCTAssertNil(presenter.fieldSelections.inputDetails[node.id])
    }

    /// A `deleteByComposition` handler that turns Markdown off leaves a plain
    /// field: the composition replaces the selection natively.
    func testACompositionGoesOnNativelyWhenBeforeInputTurnsMarkdownOff() {
        let (node, f, window) = editor("see [docs](http://x) now", selection: NSRange(location: 4, length: 16))
        defer { window.close() }
        presenter.views[node.id] = node
        node.handlers.insert("beforeinput")
        var deletes = 0
        presenter.fieldSelections.onBeforeInput = { id, _, _, input in
            guard id == node.id, input.inputType == "deleteByComposition" else { return }
            deletes += 1
            node.props["markup"] = nil
            node.configureMarkup()
        }
        defer { presenter.fieldSelections.onBeforeInput = nil }
        f.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        XCTAssertEqual(deletes, 1)
        XCTAssertNil(f.markup)
        XCTAssertEqual(f.string, "see に now")
        XCTAssertEqual(f.markedRange(), NSRange(location: 4, length: 1))
        f.unmarkText()
    }

    /// When the `input` callback of a pre-composition deletion moves the
    /// selection onto another hidden link destination (or only kept source, or
    /// strictly inside a destination), `setMarkedText` revalidates the live
    /// selection and preserves that hidden source before inserting marked text.
    func testCompositionDeletionInputMovingSelectionPreservesHiddenSource() {
        let initial = "A [x](u) B [y](v) C"
        let (node, f, window) = editor(initial, selection: NSRange(location: 3, length: 5))
        defer { window.close() }
        presenter.views[node.id] = node
        var inputs = 0
        presenter.onInput = { id, value in
            guard id == node.id else { return }
            inputs += 1
            if inputs == 1 {
                let target = (value as NSString).range(of: "y](v)")
                f.setSelectedRange(target)
            }
        }
        defer { presenter.onInput = nil }

        f.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        XCTAssertEqual(f.string, "A [](u) B [に](v) C", "both `(u)` and `(v)` are preserved")
        XCTAssertTrue(f.hasMarkedText())
        f.unmarkText()
        XCTAssertEqual(f.string, "A [](u) B [に](v) C")

        // If `input` selects only kept source (`](v)`), composition lands after it without damaging it.
        node.writeValue(initial, into: f)
        f.setSelectedRange(NSRange(location: 3, length: 5))
        inputs = 0
        presenter.onInput = { id, value in
            guard id == node.id else { return }
            inputs += 1
            if inputs == 1 {
                f.setSelectedRange((value as NSString).range(of: "](v)"))
            }
        }
        f.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        XCTAssertEqual(f.string, "A [](u) B [y](v)に C", "kept destination stays intact and marked text lands after it")
        XCTAssertTrue(f.hasMarkedText())
        f.unmarkText()

        // If `input` makes the field non-editable, composition does not insert marked text.
        node.writeValue(initial, into: f)
        f.setSelectedRange(NSRange(location: 3, length: 5))
        inputs = 0
        presenter.onInput = { id, _ in
            guard id == node.id else { return }
            inputs += 1
            if inputs == 1 { f.isEditable = false }
        }
        f.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        XCTAssertEqual(f.string, "A [](u) B [y](v) C")
        XCTAssertFalse(f.hasMarkedText())
    }
}
#endif
