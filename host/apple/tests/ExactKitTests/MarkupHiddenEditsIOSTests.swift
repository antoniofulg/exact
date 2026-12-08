// Editing, deletion, Return, maxlength and deferred-blur tests for the iOS
// Markdown editor's hidden source (`MarkupHiddenIOSTests` split).
#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactMarkdown

private typealias Touch = MarkupHiddenTouch
private typealias Event = MarkupHiddenEvent

extension MarkupHiddenIOSTests {
    /// A composition that starts over a selection holding kept source keeps
    /// it: over a hidden `# ` it composes after it, over a link's `[` before
    /// it, and it starts only if its marked text fits `maxlength` after its deletion.
    func testACompositionOverKeptSourceKeepsItAndIsLimitedAsAWhole() {
        // A focusing touch on `# Title`; the app selects the still-hidden `# `; composing starts before the lift.
        let (p, _, f) = field("# Title", focused: false)
        XCTAssertTrue(unseen(f).contains(0), "`# ` starts hidden")
        let finger = Touch(.began, on: f)
        f.touchesBegan([finger], with: Event([finger]))
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 0, 2])
        XCTAssertEqual(f.selectedRange, NSRange(location: 0, length: 2))
        XCTAssertTrue(unseen(f).contains(0), "`# ` stays hidden during the press")
        f.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0))
        XCTAssertEqual(f.text, "# にTitle", "the heading's `# ` is kept")
        XCTAssertNotNil(f.markedTextRange)
        f.unmarkText()
        finger.currentPhase = .ended
        f.touchesEnded([finger], with: Event([finger]))
        waitFor("the press ends") { f.markup?.pressing == false }
        XCTAssertEqual(f.text, "# にTitle")

        // Over a shown link's `[`.
        let (_, _, opener) = field("A[X](u)", focused: true)
        opener.selectedRange = NSRange(location: 1, length: 1)
        opener.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0))
        XCTAssertEqual(opener.text, "Aに[X](u)", "the link's `[` is kept")
        opener.unmarkText()

        // Over a selection holding a hidden destination: 9 units, `maxlength` 9.
        let link = "ab[c](u)d"
        let (_, node, limited) = field(link, focused: true)
        node.props["maxlength"] = "9"
        limited.selectedRange = NSRange(location: 1, length: 7)
        limited.setMarkedText("12345", selectedRange: NSRange(location: 5, length: 0))
        XCTAssertEqual(limited.text, link, "a composition whose whole result is too long changes nothing")
        XCTAssertNil(limited.markedTextRange)
        XCTAssertEqual(limited.selectedRange, NSRange(location: 1, length: 7))
        // A value already over `maxlength` takes no composition that leaves it
        // over, which the platform's own steps would refuse: 9 units to 8 under 5.
        node.props["maxlength"] = "5"
        limited.setMarkedText("1", selectedRange: NSRange(location: 1, length: 0))
        XCTAssertEqual(limited.text, link)
        XCTAssertNil(limited.markedTextRange)
        // 7 units after the deletion, and the marked text fits under 9.
        node.props["maxlength"] = "9"
        limited.setMarkedText("12", selectedRange: NSRange(location: 2, length: 0))
        XCTAssertNotNil(limited.markedTextRange)
        limited.unmarkText()
        XCTAssertEqual(limited.text, "a12[](u)d")
    }

    /// A `beforeinput` handler that lowers `maxlength` during a Markdown
    /// rewrite (delegate replacement or composition deletion) blocks the
    /// rewrite against the updated limit before its first edit applies.
    func testBeforeInputLoweringMaxlengthBlocksMarkdownRewrite() {
        let initial = "A [x](u) B"
        let (p, node, f) = field(initial, focused: true, handlers: ["input", "beforeinput"])
        var heard = 0
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.props["maxlength"] = "10"
        }
        defer { p.fieldSelections.onBeforeInput = nil }

        let target = NSRange(location: 3, length: 5)
        f.selectedRange = target
        XCTAssertFalse(node.textView(f, shouldChangeTextIn: target, replacementText: "xyz"))
        XCTAssertEqual(heard, 1, "beforeinput ran")
        XCTAssertEqual(f.text, initial, "updated maxlength 10 rejects the rewrite")

        node.props["maxlength"] = nil
        heard = 0
        f.selectedRange = target
        f.setMarkedText("xyz", selectedRange: NSRange(location: 3, length: 0))
        XCTAssertEqual(heard, 1, "deleteByComposition beforeinput ran")
        XCTAssertEqual(f.text, initial, "updated maxlength 10 rejects the composition rewrite")
        XCTAssertNil(f.markedTextRange)
    }

    /// `insertText` and `deleteBackward` check `maxlength` on the rewritten
    /// edit before `beforeinput`, recheck `maxlength`, editability and UTF-16
    /// source equality afterwards, and clear stale `inputDetails` on rejection.
    func testInsertTextAndDeleteBackwardCheckMaxlengthBeforeInputAndRecheckAfter() {
        let initial = "A [x](u) B"
        let target = NSRange(location: 3, length: 5) // `x](u)`
        let (p, node, f) = field(initial, focused: true, handlers: ["input", "beforeinput"])
        var heard = 0
        defer { p.fieldSelections.onBeforeInput = nil }

        // Already at maxlength="10": rewritten `A [xyz](u) B` (12 > 10) must be
        // rejected before `beforeinput` even if the handler would raise the limit.
        node.props["maxlength"] = "10"
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.props["maxlength"] = "12"
        }
        f.selectedRange = target
        f.insertText("xyz")
        XCTAssertEqual(heard, 0, "maxlength rejects rewritten insertText before beforeinput")
        XCTAssertEqual(f.text, initial)
        XCTAssertNil(p.fieldSelections.inputDetails[node.id], "no stale inputDetails left behind")

        // No initial limit, `beforeinput` lowers maxlength to 10: rejects and clears `inputDetails`.
        node.props["maxlength"] = nil
        heard = 0
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.props["maxlength"] = "10"
        }
        f.selectedRange = target
        f.insertText("xyz")
        XCTAssertEqual(heard, 1, "beforeinput ran")
        XCTAssertEqual(f.text, initial, "lowered maxlength rejects rewritten insertText")
        XCTAssertNil(p.fieldSelections.inputDetails[node.id], "rejected rewrite clears inputDetails")

        // `beforeinput` setting `isEditable = false` blocks rewritten `insertText` and `deleteBackward`.
        node.props["maxlength"] = nil
        heard = 0
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            f.isEditable = false
        }
        f.selectedRange = target
        f.insertText("y")
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, initial, "non-editable field is not mutated by rewritten insertText")
        XCTAssertNil(p.fieldSelections.inputDetails[node.id])

        f.isEditable = true
        heard = 0
        f.selectedRange = target
        f.deleteBackward()
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, initial, "non-editable field is not mutated by rewritten deleteBackward")
        XCTAssertNil(p.fieldSelections.inputDetails[node.id])

        // `beforeinput` normalizing text to a canonically equivalent UTF-16 sequence cancels saved rewrites.
        f.isEditable = true
        let decomposed = "e\u{0301} [x](u)"
        let composed = "\u{00E9} [x](u)"
        node.writeValue(decomposed, into: f)
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.writeValue(composed, into: f)
        }
        heard = 0
        f.selectedRange = NSRange(location: 4, length: 5)
        f.setMarkedText("a", selectedRange: NSRange(location: 1, length: 0))
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, composed)
        XCTAssertTrue((f.text ?? "").utf16.elementsEqual(composed.utf16), "saved composition deletion must not delete `]`")
        XCTAssertNil(f.markedTextRange)

        node.writeValue(decomposed, into: f)
        heard = 0
        f.selectedRange = NSRange(location: 4, length: 5)
        f.insertText("y")
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, composed)
        XCTAssertTrue((f.text ?? "").utf16.elementsEqual(composed.utf16), "saved insertText rewrite must not delete `]`")
    }

    /// Backspace beside a link's `[` skips empty links and excludes protected
    /// source when a combining mark straddles a preceding destination's `)`.
    func testBackspaceBesideLinkOpenerDoesNotDamageStraddledDestination() {
        let accented = "[x](u)\u{0301}[](v)[b](w)"
        let (_, _, f) = field(accented, focused: true)
        f.selectedRange = NSRange(location: (accented as NSString).range(of: "b").location, length: 0)
        f.deleteBackward()
        XCTAssertEqual(f.text, "[x](u)[](v)[b](w)", "protected `)` of the first link stays intact")
        XCTAssertEqual(f.selectedRange, NSRange(location: 6, length: 0))
    }

    /// A field its `pointerdown` handler detaches before it takes the focus
    /// ends its press: focused again later, it shows its block's marks.
    func testAFieldDetachedByItsPointerdownEndsItsPress() throws {
        let (p, node, f) = field("# Title", focused: false)
        XCTAssertTrue(unseen(f).contains(0))
        node.handlers.insert("pointerdown")
        node.handlers.insert("pointerup")
        node.syncPointerRecognizer()
        let rec = try XCTUnwrap(node.gestureRecognizers?.first { $0 is PointerRecognizer } as? PointerRecognizer)
        let host = try XCTUnwrap(node.superview)
        p.onPointer = { id, kind, _ in
            if id == node.id, kind == .down { node.removeFromSuperview() }
        }
        defer { p.onPointer = nil }

        let tap = Touch(.began, on: f)
        rec.touchesBegan([tap], with: Event([tap]))
        XCTAssertNil(f.window, "`pointerdown` detached the field")
        tap.currentPhase = .ended
        rec.touchesEnded([tap], with: Event([tap]))
        waitForMainQueue()

        host.addSubview(node)
        XCTAssertNotNil(f.window)
        XCTAssertTrue(f.becomeFirstResponder())
        XCTAssertEqual(f.markup?.pressing, false, "the press ended with the detach")
        XCTAssertFalse(unseen(f).contains(0), "focused again, the heading shows its `# `")
    }

    /// A selection a `focus` handler sets during a focusing touch moves with
    /// the value the handler then writes, and the lift keeps it there.
    func testAScriptedSelectionMovesWithAValueWrittenDuringThePress() {
        // Appended after the selection: it stays at 1, inside the hidden `**`.
        var (p, node, f) = field("**bold**", focused: false)
        XCTAssertTrue(unseen(f).contains(0))
        f.touchesBegan([], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 1, 1])
        node.applyTextArea(value: "**bold**!")
        XCTAssertEqual(f.text, "**bold**!")
        XCTAssertEqual(f.selectedRange, NSRange(location: 1, length: 0))
        lift(f)
        XCTAssertEqual(f.selectedRange, NSRange(location: 1, length: 0), "the lift keeps the app's selection")
        f.insertText("X")
        XCTAssertEqual(f.text, "*X*bold**!")

        // Prepended before the selection: it moves from 1 to 2.
        (p, node, f) = field("**bold**", focused: false)
        f.touchesBegan([], with: nil)
        XCTAssertTrue(f.becomeFirstResponder())
        p.fieldSelections.setSelectionRange(["editor", 1, 1])
        node.applyTextArea(value: "A**bold**")
        lift(f)
        XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 0), "the app's selection moved with its text")
    }

    /// Return over a selection that holds hidden source keeps it, in one undo
    /// step, and an emptied quote line goes on as a quote, as it does with
    /// its mark showing.
    func testReturnOverHiddenSourceKeepsItInOneUndoStep() throws {
        let heading = "# Title\n\nTail"
        let (p, _, f) = field(heading, focused: true)
        f.selectedRange = NSRange(location: (heading as NSString).length, length: 0)
        XCTAssertTrue(unseen(f).contains(0))
        f.touchesBegan([], with: nil)
        p.fieldSelections.setSelectionRange(["editor", 0, 3])
        f.insertText("\n")
        XCTAssertEqual(f.text, "# \nitle\n\nTail", "hidden `# ` stays intact")
        XCTAssertEqual(f.selectedRange, NSRange(location: 3, length: 0))
        let manager = try XCTUnwrap(f.undoManager)
        waitFor("return undo group closes") { manager.groupingLevel == 0 }
        manager.undo()
        XCTAssertEqual(f.text, heading, "one undo step restores source")
        lift(f)

        let quote = "> quote\n\nTail"
        let (pq, _, fq) = field(quote, focused: true)
        fq.selectedRange = NSRange(location: (quote as NSString).length, length: 0)
        XCTAssertTrue(unseen(fq).contains(0))
        fq.touchesBegan([], with: nil)
        pq.fieldSelections.setSelectionRange(["editor", 0, 7])
        fq.insertText("\n")
        XCTAssertEqual(fq.text, "> \n> \n\nTail", "hidden `> ` stays and quote continues")
        lift(fq)

        // Plain paragraph crossing a link's closing delimiter: delete selected
        // label text and place the newline after the retained destination.
        let plain = "Text [a link](u)."
        let plainNS = plain as NSString
        let (_, _, fp) = field(plain, focused: true)
        fp.selectedRange = NSRange(location: plainNS.range(of: "k").location, length: 6)
        fp.insertText("\n")
        XCTAssertEqual(fp.text, "Text [a lin](u)\n", "newline lands after retained destination in plain paragraph")
        XCTAssertEqual(fp.selectedRange, NSRange(location: 16, length: 0))
        let plainUndo = try XCTUnwrap(fp.undoManager)
        waitFor("plain paragraph return undo group closes") { plainUndo.groupingLevel == 0 }
        plainUndo.undo()
        XCTAssertEqual(fp.text, plain, "one undo step restores plain paragraph with link")

        // Merged hidden syntax (`**` + `[`) before an unrelated empty link.
        let adjacent = "**a**[](u) tail\n\nOther"
        let (pa, _, fa) = field(adjacent, focused: true)
        fa.selectedRange = NSRange(location: (adjacent as NSString).length, length: 0)
        XCTAssertTrue(unseen(fa).contains(3))
        fa.touchesBegan([], with: nil)
        pa.fieldSelections.setSelectionRange(["editor", 2, 10])
        fa.insertText("\n")
        XCTAssertEqual(fa.text, "**\n**[](u) tail\n\nOther")
        lift(fa)
    }

    /// Focusing an unfocused heading by touch, composing before lifting, and
    /// committing via `unmarkText()` without changing text reveals `# ` and
    /// updates the content-sized measurement.
    @MainActor func testComposingAcrossFocusingTouchReleaseRevealsHeadingAndRemeasures() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let made = ExactApp.shared.makeSession(label: "unmark-reveal-ios")
        defer { made.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 1600)
        let win = UIWindow(frame: bounds)
        made.presenter.viewport.frame = bounds
        win.addSubview(made.presenter.viewport)
        win.makeKeyAndVisible()
        defer { win.endEditing(true); win.isHidden = true }
        XCTAssertNil(made.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)
        let node = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let f = try XCTUnwrap(node.textArea as? TextArea)
        XCTAssertTrue(unseen(f).contains(0), "`# ` starts hidden")
        let unfocusedHeight = node.layoutBounds.height

        let finger = Touch(.began, on: f)
        f.touchesBegan([finger], with: Event([finger]))
        XCTAssertTrue(f.becomeFirstResponder())
        f.selectedRange = NSRange(location: 2, length: 0)
        f.setMarkedText("a", selectedRange: NSRange(location: 1, length: 0))
        XCTAssertNotNil(f.markedTextRange)
        finger.currentPhase = .ended
        f.touchesEnded([finger], with: Event([finger]))
        waitFor("press ends while marked") { f.markup?.pressing == false }
        XCTAssertTrue(unseen(f).contains(0), "`# ` stays hidden while text is marked")

        f.unmarkText()
        XCTAssertNil(f.markedTextRange)
        XCTAssertFalse(unseen(f).contains(0), "`# ` reveals when unmarkText commits without changing text")
        waitFor("content-sized heading grows after unmarkText") { node.layoutBounds.height > unfocusedHeight + 10 }
    }

    /// Switching a pressed lower Markdown textarea to plain text during
    /// `pointerdown` keeps its contact registered so the upper field's deferred
    /// blur waits until release.
    @MainActor func testSwitchingPressedTextareaToPlainDuringPointerdownHoldsUpperDeferredBlur() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let made = ExactApp.shared.makeSession(label: "switch-plain-blur-ios")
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
        let unfocusedHeight = upperNode.layoutBounds.height

        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        waitFor("upper heading wraps") { upperNode.layoutBounds.height > unfocusedHeight + 10 }
        let wrappedHeight = upperNode.layoutBounds.height

        lowerNode.handlers.insert("pointerdown")
        lowerNode.handlers.insert("pointerup")
        lowerNode.syncPointerRecognizer()
        let rec = try XCTUnwrap(lowerNode.gestureRecognizers?.first { $0 is PointerRecognizer } as? PointerRecognizer)
        made.presenter.onPointer = { id, kind, _ in
            if id == lowerNode.id, kind == .down {
                _ = upper.resignFirstResponder()
                lowerNode.props["markup"] = nil
                lowerNode.configureMarkup()
            }
        }
        defer { made.presenter.onPointer = nil }

        let tap = Touch(.began, on: lower)
        rec.touchesBegan([tap], with: Event([tap]))
        XCTAssertNil(lower.markup, "lower textarea switched to plain")
        waitForMainQueue()
        waitForMainQueue()
        XCTAssertEqual(upperNode.layoutBounds.height, wrappedHeight, accuracy: 0.5,
                       "upper field stays expanded while finger is still down on lower textarea")
        XCTAssertFalse(unseen(upper).contains(0))

        tap.currentPhase = .ended
        rec.touchesEnded([tap], with: Event([tap]))
        waitFor("upper field collapses once finger lifts") { abs(upperNode.layoutBounds.height - unfocusedHeight) <= 1 }
        XCTAssertTrue(unseen(upper).contains(0))
    }

    /// A plain `TextField` that takes and then resigns focus while a finger is
    /// still down on it keeps its contact registered so a blurred content-sized
    /// Markdown heading does not collapse before the finger lifts.
    @MainActor func testTextFieldResigningFocusWhilePressedKeepsUpperDeferredBlur() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let made = ExactApp.shared.makeSession(label: "textfield-resign-blur-ios")
        defer { made.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 1600)
        let win = UIWindow(frame: bounds)
        made.presenter.viewport.frame = bounds
        win.addSubview(made.presenter.viewport)
        win.makeKeyAndVisible()
        defer { win.endEditing(true); win.isHidden = true }
        XCTAssertNil(made.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)
        let upperNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let inputNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "input" })
        let plainNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "plain-placeholder" })
        let upper = try XCTUnwrap(upperNode.textArea as? TextArea)
        let input = try XCTUnwrap(inputNode.field as? TextField)
        let plain = try XCTUnwrap(plainNode.textArea as? TextArea)
        let unfocusedHeight = upperNode.layoutBounds.height

        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        waitFor("upper heading wraps") { upperNode.layoutBounds.height > unfocusedHeight + 10 }
        let wrappedHeight = upperNode.layoutBounds.height

        let tap = Touch(.began, on: input)
        input.touchesBegan([tap], with: nil)
        XCTAssertTrue(input.becomeFirstResponder())
        XCTAssertTrue(plain.becomeFirstResponder(), "focus moves off the pressed input while finger stays down")
        waitForMainQueue()
        waitForMainQueue()
        XCTAssertEqual(upperNode.layoutBounds.height, wrappedHeight, accuracy: 0.5,
                       "upper heading stays expanded while finger is still down on the input")
        XCTAssertFalse(unseen(upper).contains(0))

        tap.currentPhase = .ended
        input.touchesEnded([tap], with: nil)
        waitFor("upper heading collapses once the input's finger lifts") { abs(upperNode.layoutBounds.height - unfocusedHeight) <= 1 }
        XCTAssertTrue(unseen(upper).contains(0))
    }

    /// Return over hidden source checks `maxlength` before applying and never
    /// falls through to `super.insertText("\n")` (which would bypass the limit
    /// and corrupt hidden destinations).
    func testReturnAtMaxlengthDoesNotExceedLimitOrCorruptDestination() {
        let (p, node, f) = field("[x](u)", focused: true)
        node.props["maxlength"] = "6"
        f.selectedRange = NSRange(location: 2, length: 4)
        f.insertText("\n")
        XCTAssertEqual(f.text, "[x](u)", "newline past maxlength is rejected and keeps `](u)`")
        XCTAssertEqual(f.selectedRange, NSRange(location: 2, length: 4))
        XCTAssertNil(p.fieldSelections.inputDetails[node.id])

        // `x](u)` -> `[](u)\n` (length 6 <= 6): allowed.
        f.selectedRange = NSRange(location: 1, length: 5)
        f.insertText("\n")
        XCTAssertEqual(f.text, "[](u)\n")
        XCTAssertEqual(f.selectedRange, NSRange(location: 6, length: 0))

        // Indented list item at `maxlength` also rejects cleanly.
        let (_, listNode, fl) = field("    - a", focused: true)
        listNode.props["maxlength"] = "7"
        fl.selectedRange = NSRange(location: 7, length: 0)
        fl.insertText("\n")
        XCTAssertEqual(fl.text, "    - a")
        XCTAssertEqual(fl.selectedRange, NSRange(location: 7, length: 0))
    }

    /// Typing, deleting, and composing recompute the Markdown rewrite and
    /// `maxlength` check from the live selection after `beforeinput` returns.
    func testBeforeInputMovingSelectionRecomputesMarkupKeyInputAndLimit() {
        let initial = "A [x](u) B"
        let (p, node, f) = field(initial, focused: true, handlers: ["input", "beforeinput"])
        var heard = 0
        defer { p.fieldSelections.onBeforeInput = nil }

        // Select `x](u)`, type `y`, handler moves caret to end without changing value.
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            p.fieldSelections.setSelectionRange(["editor", 10, 10])
        }
        f.selectedRange = NSRange(location: 3, length: 5)
        f.insertText("y")
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, "A [x](u) By", "typing uses the moved caret instead of the stale rewrite")
        XCTAssertEqual(f.selectedRange, NSRange(location: 11, length: 0))

        // Same move under `maxlength="10"`: pre-beforeinput rewrite kept length 10,
        // but inserting at the moved end would reach 11 and must be rejected.
        node.writeValue(initial, into: f)
        node.props["maxlength"] = "10"
        heard = 0
        f.selectedRange = NSRange(location: 3, length: 5)
        f.insertText("y")
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, initial, "maxlength recheck rejects insertion at the moved caret")
        XCTAssertEqual(f.selectedRange, NSRange(location: 10, length: 0))
        XCTAssertNil(p.fieldSelections.inputDetails[node.id])

        // Reverse direction: caret at end, `beforeinput` moves selection onto `x](u)` -> destination stays protected.
        node.props["maxlength"] = nil
        heard = 0
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            p.fieldSelections.setSelectionRange(["editor", 3, 8])
        }
        f.selectedRange = NSRange(location: 10, length: 0)
        f.insertText("y")
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, "A [y](u) B", "selection moved onto hidden destination is still rewritten")
        XCTAssertEqual(f.selectedRange, NSRange(location: 4, length: 0))

        // `deleteBackward` when `beforeinput` moves caret from `x](u)` to end deletes `B`.
        node.writeValue(initial, into: f)
        heard = 0
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            p.fieldSelections.setSelectionRange(["editor", 10, 10])
        }
        f.selectedRange = NSRange(location: 3, length: 5)
        f.deleteBackward()
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, "A [x](u) ", "deleteBackward acts on the moved caret")
        XCTAssertEqual(f.selectedRange, NSRange(location: 9, length: 0))

        // `deleteBackward` when `beforeinput` moves caret to offset 8 (right after `](u)`) crosses `](u)` and deletes `x`.
        node.writeValue(initial, into: f)
        heard = 0
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            p.fieldSelections.setSelectionRange(["editor", 8, 8])
        }
        f.selectedRange = NSRange(location: 3, length: 5)
        f.deleteBackward()
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, "A [](u) B", "deleteBackward crosses destination after move")
        XCTAssertEqual(f.selectedRange, NSRange(location: 3, length: 0))

        // `setMarkedText` when `deleteByComposition` moves caret from `x](u)` to end composes at the end.
        node.writeValue(initial, into: f)
        var deletes = 0
        p.fieldSelections.onBeforeInput = { id, _, _, input in
            guard id == node.id, input.inputType == "deleteByComposition" else { return }
            deletes += 1
            p.fieldSelections.setSelectionRange(["editor", 10, 10])
        }
        f.selectedRange = NSRange(location: 3, length: 5)
        f.setMarkedText("a", selectedRange: NSRange(location: 1, length: 0))
        XCTAssertEqual(deletes, 1)
        XCTAssertEqual(f.text, "A [x](u) Ba", "composition lands at moved caret without deleting `x`")
        XCTAssertNotNil(f.markedTextRange)
        f.unmarkText()
    }

    /// With two embedded Exact sessions sharing one `UIWindow`, a `pointerdown`
    /// or editor touch in session B that blurs a focused content-sized heading
    /// in session A keeps A expanded until the finger lifts in B (or B resets).
    @MainActor func testCrossSessionPointerdownInSharedWindowHoldsDeferredBlurUntilLift() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let sessionA = ExactApp.shared.makeSession(label: "shared-window-blur-a")
        let sessionB = ExactApp.shared.makeSession(label: "shared-window-blur-b")
        defer { sessionA.destroy(); sessionB.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 1600)
        let win = UIWindow(frame: bounds)
        sessionA.presenter.viewport.frame = CGRect(x: 0, y: 0, width: 320, height: 800)
        sessionB.presenter.viewport.frame = CGRect(x: 0, y: 800, width: 320, height: 800)
        win.addSubview(sessionA.presenter.viewport)
        win.addSubview(sessionB.presenter.viewport)
        win.makeKeyAndVisible()
        defer { win.endEditing(true); win.isHidden = true }
        let plan = try Data(contentsOf: URL(fileURLWithPath: path))
        XCTAssertNil(sessionA.boot(plan: plan, size: sessionA.presenter.viewport.bounds.size).error)
        XCTAssertNil(sessionB.boot(plan: plan, size: sessionB.presenter.viewport.bounds.size).error)

        let upperNodeA = try XCTUnwrap(sessionA.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let upperA = try XCTUnwrap(upperNodeA.textArea as? TextArea)
        let targetNodeB = try XCTUnwrap(sessionB.presenter.views.values.first { $0.props["testId"] == "markdown-content-after" })
        let inputNodeB = try XCTUnwrap(sessionB.presenter.views.values.first { $0.props["testId"] == "input" })
        let inputB = try XCTUnwrap(inputNodeB.field as? TextField)
        let unfocusedHeight = upperNodeA.layoutBounds.height

        func wrapUpperA() -> CGFloat {
            XCTAssertTrue(upperA.becomeFirstResponder())
            upperA.selectedRange = NSRange(location: 2, length: 0)
            waitFor("session A heading wraps") { upperNodeA.layoutBounds.height > unfocusedHeight + 10 }
            return upperNodeA.layoutBounds.height
        }

        // 1. `pointerdown` on a non-field node in session B transfers focus away from session A.
        var wrappedHeight = wrapUpperA()
        targetNodeB.handlers.insert("pointerdown")
        targetNodeB.handlers.insert("pointerup")
        targetNodeB.syncPointerRecognizer()
        let recB = try XCTUnwrap(targetNodeB.gestureRecognizers?.first { $0 is PointerRecognizer } as? PointerRecognizer)
        sessionB.presenter.onPointer = { id, kind, _ in
            if id == targetNodeB.id, kind == .down { _ = inputB.becomeFirstResponder() }
        }
        defer { sessionB.presenter.onPointer = nil }

        let tap = Touch(.began, on: targetNodeB)
        recB.touchesBegan([tap], with: Event([tap]))
        XCTAssertFalse(upperA.isFirstResponder)
        waitForMainQueue()
        waitForMainQueue()
        XCTAssertEqual(upperNodeA.layoutBounds.height, wrappedHeight, accuracy: 0.5,
                       "session A heading stays expanded while session B's finger is down")
        XCTAssertFalse(unseen(upperA).contains(0))

        tap.currentPhase = .ended
        recB.touchesEnded([tap], with: Event([tap]))
        waitFor("session A heading collapses once session B's finger lifts") {
            abs(upperNodeA.layoutBounds.height - unfocusedHeight) <= 1
        }
        XCTAssertTrue(unseen(upperA).contains(0))

        // 2. A touch in a separate `UIWindow` does not hold session A's blur.
        let sessionC = ExactApp.shared.makeSession(label: "separate-window-blur-c")
        defer { sessionC.destroy() }
        let otherWin = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 800))
        sessionC.presenter.viewport.frame = otherWin.bounds
        otherWin.addSubview(sessionC.presenter.viewport)
        otherWin.isHidden = false
        defer { otherWin.endEditing(true); otherWin.isHidden = true }
        XCTAssertNil(sessionC.boot(plan: plan, size: otherWin.bounds.size).error)
        let inputC = try XCTUnwrap(sessionC.presenter.views.values.first { $0.props["testId"] == "input" }?.field as? TextField)
        wrappedHeight = wrapUpperA()
        let otherTap = Touch(.began, on: inputC)
        inputC.touchesBegan([otherTap], with: nil)
        XCTAssertTrue(upperA.resignFirstResponder())
        waitFor("session A collapses immediately when the only press is in another window") {
            abs(upperNodeA.layoutBounds.height - unfocusedHeight) <= 1
        }
        otherTap.currentPhase = .ended
        inputC.touchesEnded([otherTap], with: nil)
        waitForMainQueue()

        // 3. Destroying session B while it holds a press in the shared window flushes session A.
        wrappedHeight = wrapUpperA()
        let heldTap = Touch(.began, on: inputB)
        inputB.touchesBegan([heldTap], with: nil)
        XCTAssertTrue(inputB.becomeFirstResponder())
        waitForMainQueue()
        XCTAssertEqual(upperNodeA.layoutBounds.height, wrappedHeight, accuracy: 0.5)
        sessionB.destroy()
        waitFor("session A collapses when session B is destroyed") {
            abs(upperNodeA.layoutBounds.height - unfocusedHeight) <= 1
        }
        XCTAssertTrue(unseen(upperA).contains(0))
    }

    /// Delegate `shouldChangeTextIn` recomputes the Markdown rewrite and
    /// `maxlength` check after `beforeinput` returns, and falls back to a plain
    /// native edit when `beforeinput` turns off Markdown or makes the live
    /// rewrite `nil`.
    func testDelegateShouldChangeTextRecomputesRewriteAndFallbackAfterBeforeInput() {
        // 1. Caret moves to another paragraph in `beforeinput`, hiding `**` before replacing `**bold** [x](u)`.
        let twoParagraphs = "**bold** [x](u)\n\nOther"
        let (p, node, f) = field(twoParagraphs, focused: true, handlers: ["input", "beforeinput"])
        f.selectedRange = NSRange(location: 2, length: 0)
        var heard = 0
        defer { p.fieldSelections.onBeforeInput = nil }

        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            p.fieldSelections.setSelectionRange(["editor", 17, 17])
        }
        XCTAssertFalse(node.textView(f, shouldChangeTextIn: NSRange(location: 0, length: 15), replacementText: "Z"))
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, "**Z**[](u)\n\nOther", "both `**` pairs hidden by `beforeinput` stay kept")

        // 2. Caret at end (`# ` hidden); `beforeinput` sets Select All (`0..<8`) so native edit proceeds.
        let heading = "# a\nTail"
        node.writeValue(heading, into: f)
        f.selectedRange = NSRange(location: 8, length: 0)
        XCTAssertTrue(unseen(f).contains(0))
        heard = 0
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            p.fieldSelections.setSelectionRange(["editor", 0, 8])
        }
        XCTAssertTrue(node.textView(f, shouldChangeTextIn: NSRange(location: 0, length: 8), replacementText: "X"))
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, heading)

        // 3. Caret in heading (`# ` shown); `beforeinput` moves caret to end, hiding `# `.
        node.writeValue(heading, into: f)
        f.selectedRange = NSRange(location: 2, length: 0)
        XCTAssertFalse(unseen(f).contains(0))
        heard = 0
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            p.fieldSelections.setSelectionRange(["editor", 8, 8])
        }
        XCTAssertFalse(node.textView(f, shouldChangeTextIn: NSRange(location: 0, length: 4), replacementText: "X"))
        XCTAssertEqual(heard, 1)
        XCTAssertEqual(f.text, "# XTail")

        // 4. `beforeinput` turns off `markup`: plain fallback returns `true` so native edit runs.
        let link = "see [docs](http://x) now"
        node.writeValue(link, into: f)
        f.selectedRange = NSRange(location: 4, length: 16)
        heard = 0
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.props["markup"] = nil
            node.configureMarkup()
        }
        XCTAssertTrue(node.textView(f, shouldChangeTextIn: NSRange(location: 4, length: 16), replacementText: "Z"))
        XCTAssertEqual(heard, 1)
        XCTAssertNil(f.markup)
        XCTAssertEqual(f.text, link)

        // 5. Turning off `markup` while lowering `maxlength` rejects the plain fallback and clears `inputDetails`.
        node.props["markup"] = "markdown"
        node.configureMarkup()
        node.writeValue("a[b](u)", into: f)
        f.selectedRange = NSRange(location: 2, length: 5)
        heard = 0
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.props["markup"] = nil
            node.props["maxlength"] = "4"
            node.configureMarkup()
        }
        XCTAssertFalse(node.textView(f, shouldChangeTextIn: NSRange(location: 2, length: 5), replacementText: "123456"))
        XCTAssertEqual(heard, 1)
        XCTAssertNil(p.fieldSelections.inputDetails[node.id])
    }

    /// Turning off Markdown mode in `beforeinput` lets ordinary `insertText`
    /// and `deleteBackward` fall through to the plain native edit (subject to
    /// `maxlength`).
    func testBeforeInputSwitchingOffMarkupAllowsPlainInsertTextAndDeleteBackward() {
        let (p, node, f) = field("abc", focused: true, handlers: ["input", "beforeinput"])
        f.selectedRange = NSRange(location: 3, length: 0)
        var heard = 0
        defer { p.fieldSelections.onBeforeInput = nil }

        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.props["markup"] = nil
            node.configureMarkup()
        }
        f.insertText("d")
        XCTAssertEqual(heard, 1)
        XCTAssertNil(f.markup)
        XCTAssertEqual(f.text, "abcd", "ordinary typing falls through after `beforeinput` clears markup")

        node.props["markup"] = "markdown"
        node.configureMarkup()
        f.selectedRange = NSRange(location: 4, length: 0)
        heard = 0
        f.deleteBackward()
        XCTAssertEqual(heard, 1)
        XCTAssertNil(f.markup)
        XCTAssertEqual(f.text, "abc", "ordinary Backspace falls through after `beforeinput` clears markup")

        // Lowering `maxlength` alongside clearing `markup` still enforces the limit and clears `inputDetails`.
        node.props["markup"] = "markdown"
        node.configureMarkup()
        f.selectedRange = NSRange(location: 3, length: 0)
        heard = 0
        p.fieldSelections.onBeforeInput = { id, _, _, _ in
            guard id == node.id else { return }
            heard += 1
            node.props["markup"] = nil
            node.props["maxlength"] = "3"
            node.configureMarkup()
        }
        f.insertText("d")
        XCTAssertEqual(heard, 1)
        XCTAssertNil(f.markup)
        XCTAssertEqual(f.text, "abc")
        XCTAssertNil(p.fieldSelections.inputDetails[node.id])
    }

    /// A `deleteByComposition` handler that turns Markdown off leaves a plain
    /// field: the composition replaces the selection natively.
    func testACompositionGoesOnNativelyWhenBeforeInputTurnsMarkdownOff() {
        let (p, node, f) = field("see [docs](http://x) now", focused: true, handlers: ["input", "beforeinput"])
        f.selectedRange = NSRange(location: 4, length: 16)
        var deletes = 0
        p.fieldSelections.onBeforeInput = { id, _, _, input in
            guard id == node.id, input.inputType == "deleteByComposition" else { return }
            deletes += 1
            node.props["markup"] = nil
            node.configureMarkup()
        }
        defer { p.fieldSelections.onBeforeInput = nil }
        f.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0))
        XCTAssertEqual(deletes, 1)
        XCTAssertNil(f.markup)
        XCTAssertEqual(f.text, "see に now")
        let marked = f.markedTextRange.map { NSRange(location: f.offset(from: f.beginningOfDocument, to: $0.start), length: f.offset(from: $0.start, to: $0.end)) }
        XCTAssertEqual(marked, NSRange(location: 4, length: 1))
        f.unmarkText()
    }

    /// An unseen touch end/cancel or detaching/forgetting a `NodeView` with a
    /// `PointerRecognizer` must not permanently wedge deferred Markdown blur
    /// collapses across the `UIWindow`.
    @MainActor func testUnseenTouchEndAndDetachedPointerNodeDoNotWedgeDeferredBlur() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let made = ExactApp.shared.makeSession(label: "unseen-detached-blur")
        defer { made.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 800)
        let win = UIWindow(frame: bounds)
        made.presenter.viewport.frame = bounds
        win.addSubview(made.presenter.viewport)
        win.makeKeyAndVisible()
        defer { win.endEditing(true); win.isHidden = true }
        XCTAssertNil(made.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)

        let upperNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let upper = try XCTUnwrap(upperNode.textArea as? TextArea)
        let targetNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-after" })
        let otherAreaNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized-tall-leading" })
        let otherArea = try XCTUnwrap(otherAreaNode.textArea as? TextArea)
        let unfocusedHeight = upperNode.layoutBounds.height

        func wrapUpper() {
            XCTAssertTrue(upper.becomeFirstResponder())
            upper.selectedRange = NSRange(location: 2, length: 0)
            waitFor("heading wraps") { upperNode.layoutBounds.height > unfocusedHeight + 10 }
        }

        targetNode.handlers.insert("pointerdown")
        targetNode.syncPointerRecognizer()
        let rec = try XCTUnwrap(targetNode.gestureRecognizers?.first { $0 is PointerRecognizer } as? PointerRecognizer)

        // 1. Touch on a pointer node ends unseen (without `touchesEnded`/`touchesCancelled`).
        wrapUpper()
        let unseenTap = Touch(.began, on: targetNode)
        rec.touchesBegan([unseenTap], with: Event([unseenTap]))
        unseenTap.currentPhase = .ended
        XCTAssertTrue(upper.resignFirstResponder())
        waitFor("unseen ended touch on pointer node does not wedge blur") {
            abs(upperNode.layoutBounds.height - unfocusedHeight) <= 1
        }
        XCTAssertTrue(unseen(upper).contains(0))

        // 2. Touch on another `TextArea` (`earlyPressBegan`) cancels unseen.
        wrapUpper()
        let unseenAreaTap = Touch(.began, on: otherArea)
        otherArea.earlyPressBegan(unseenAreaTap)
        unseenAreaTap.currentPhase = .cancelled
        XCTAssertTrue(upper.resignFirstResponder())
        waitFor("unseen cancelled touch on another TextArea does not wedge blur") {
            abs(upperNode.layoutBounds.height - unfocusedHeight) <= 1
        }
        XCTAssertTrue(unseen(upper).contains(0))

        // 3. `pointerdown` blurs `upper` and detaches `targetNode` (`removeFromSuperview`).
        wrapUpper()
        let parent = try XCTUnwrap(targetNode.superview)
        made.presenter.onPointer = { id, kind, _ in
            guard id == targetNode.id, kind == .down else { return }
            _ = upper.resignFirstResponder()
            targetNode.removeFromSuperview()
        }
        defer { made.presenter.onPointer = nil }
        let detachTap = Touch(.began, on: targetNode)
        rec.touchesBegan([detachTap], with: Event([detachTap]))
        XCTAssertFalse(upper.isFirstResponder)
        waitFor("detaching the pressed NodeView releases its hold and collapses blur") {
            abs(upperNode.layoutBounds.height - unfocusedHeight) <= 1
        }
        XCTAssertTrue(unseen(upper).contains(0))

        // 4. `pointerdown` blurs `upper` and calls `forget()` while still in the superview.
        parent.addSubview(targetNode)
        wrapUpper()
        made.presenter.onPointer = { id, kind, _ in
            guard id == targetNode.id, kind == .down else { return }
            _ = upper.resignFirstResponder()
            targetNode.forget()
        }
        let forgetTap = Touch(.began, on: targetNode)
        rec.touchesBegan([forgetTap], with: Event([forgetTap]))
        XCTAssertFalse(upper.isFirstResponder)
        waitFor("forgetting the pressed NodeView releases its hold and collapses blur") {
            abs(upperNode.layoutBounds.height - unfocusedHeight) <= 1
        }
        XCTAssertTrue(unseen(upper).contains(0))
    }

    /// A blur during a touch only the window hears (a native control's, on
    /// a node with no pointer listener) keeps the field's marks and height
    /// past the blur's own check, and collapses on the next turn after the
    /// window hears the lift, with no other interaction.
    @MainActor func testABlurDuringATouchOnlyTheWindowHearsCollapsesAtItsLift() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let made = ExactApp.shared.makeSession(label: "window-touch-blur")
        defer { made.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 800)
        let win = UIWindow(frame: bounds)
        made.presenter.viewport.frame = bounds
        win.addSubview(made.presenter.viewport)
        win.makeKeyAndVisible()
        defer { win.endEditing(true); win.isHidden = true }
        XCTAssertNil(made.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)
        let upperNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let upper = try XCTUnwrap(upperNode.textArea as? TextArea)
        let control = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-after" })
        XCTAssertFalse(control.wantsPointer, "no pointer listener tracks this touch")
        let unfocusedHeight = upperNode.layoutBounds.height
        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        waitFor("heading wraps") { upperNode.layoutBounds.height > unfocusedHeight + 10 }
        let focusedHeight = upperNode.layoutBounds.height

        let finger = Touch(.began, on: control)
        ExactApp.shared.replacements.receive(Event([finger]))
        XCTAssertTrue(upper.resignFirstResponder())
        waitForMainQueue("the blur's deferred check")
        XCTAssertEqual(upperNode.layoutBounds.height, focusedHeight, accuracy: 1, "the blur waits while the finger is down")
        XCTAssertFalse(unseen(upper).contains(0), "the heading's mark still shows")

        finger.currentPhase = .ended
        ExactApp.shared.replacements.receive(Event([finger]))
        waitFor("the lift collapses the field") { abs(upperNode.layoutBounds.height - unfocusedHeight) <= 1 }
        XCTAssertTrue(unseen(upper).contains(0))
    }

    /// A focused field's tap that a menu takes, whose lift only the window
    /// hears, ends the field's press as a lift the field heard would: a caret
    /// moved into another heading then shows that heading's mark.
    @MainActor func testAPressWhoseLiftOnlyTheWindowHearsEnds() {
        let text = "# One\n\n# Two"
        let second = (text as NSString).range(of: "# Two").location
        let (_, _, f) = field(text)
        f.selectedRange = NSRange(location: 3, length: 0)
        XCTAssertTrue(unseen(f).contains(second), "the second heading's mark is hidden")
        let finger = Touch(.began, on: f)
        f.touchesBegan([finger], with: Event([finger]))
        XCTAssertEqual(f.markup?.pressing, true)
        finger.currentPhase = .ended
        ExactApp.shared.replacements.receive(Event([finger]))
        waitFor("the press ends at the window's lift") { f.markup?.pressing == false }
        f.selectedRange = NSRange(location: second + 3, length: 0)
        XCTAssertFalse(unseen(f).contains(second), "the heading the caret entered shows its mark")
    }

    /// In an embedder's ordinary window, a touch on a native control beside
    /// the session's viewport is a press: a blur during it keeps the field's
    /// marks and height until its lift.
    @MainActor func testABlurDuringATouchOnAControlBesideTheViewportWaitsForItsLift() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let made = ExactApp.shared.makeSession(label: "sibling-touch-blur")
        defer { made.destroy() }
        let win = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 860))
        made.presenter.viewport.frame = CGRect(x: 0, y: 0, width: 320, height: 800)
        win.addSubview(made.presenter.viewport)
        let slider = UISlider(frame: CGRect(x: 0, y: 810, width: 320, height: 40))
        win.addSubview(slider)
        win.makeKeyAndVisible()
        defer { win.endEditing(true); win.isHidden = true }
        XCTAssertNil(made.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: made.presenter.viewport.bounds.size).error)
        let upperNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let upper = try XCTUnwrap(upperNode.textArea as? TextArea)
        let contact = try XCTUnwrap(win.gestureRecognizers?.first { $0 is ReplacementContact }, "the window hears its touches")
        let unfocusedHeight = upperNode.layoutBounds.height
        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        waitFor("heading wraps") { upperNode.layoutBounds.height > unfocusedHeight + 10 }
        let focusedHeight = upperNode.layoutBounds.height

        let finger = Touch(.began, on: slider)
        contact.touchesBegan([finger], with: Event([finger]))
        XCTAssertTrue(upper.resignFirstResponder())
        waitForMainQueue("the blur's deferred check")
        XCTAssertFalse(unseen(upper).contains(0), "the heading's mark still shows")
        XCTAssertEqual(upperNode.layoutBounds.height, focusedHeight, accuracy: 1, "the blur waits while the finger is down")

        finger.currentPhase = .ended
        contact.touchesEnded([finger], with: Event([finger]))
        waitFor("the lift collapses the field") { abs(upperNode.layoutBounds.height - unfocusedHeight) <= 1 }
        XCTAssertTrue(unseen(upper).contains(0))
    }

    /// A touch on a shared selection surface is the press of the paragraph
    /// under it: a blur its `pointerdown` makes waits for its lift.
    @MainActor func testABlurFromASelectionSurfacesTouchWaitsForItsLift() throws {
        final class Surface: UIView, @MainActor SharedSelectionSurface {
            weak var owner: NodeView?
            weak var under: NodeView?
            func paragraph(under touch: UITouch) -> NodeView? { under }
        }
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let made = ExactApp.shared.makeSession(label: "surface-touch-blur")
        defer { made.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 800)
        let win = UIWindow(frame: bounds)
        made.presenter.viewport.frame = bounds
        win.addSubview(made.presenter.viewport)
        win.makeKeyAndVisible()
        defer { win.endEditing(true); win.isHidden = true }
        XCTAssertNil(made.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)
        let upperNode = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let upper = try XCTUnwrap(upperNode.textArea as? TextArea)
        let paragraph = try XCTUnwrap(made.presenter.views.values.first { $0.props["testId"] == "markdown-content-after" })
        let container = try XCTUnwrap(sequence(first: paragraph.superview, next: { $0?.superview }).lazy.compactMap { $0 as? NodeView }.first)
        let surface = Surface(frame: container.bounds)
        surface.owner = container
        surface.under = paragraph
        container.addSubview(surface)
        surface.observePointers()
        let rec = try XCTUnwrap(surface.gestureRecognizers?.first { $0 is PointerRecognizer } as? PointerRecognizer)
        paragraph.handlers.insert("pointerdown")
        made.presenter.onPointer = { id, kind, _ in
            if id == paragraph.id, kind == .down { _ = upper.resignFirstResponder() }
        }
        defer { made.presenter.onPointer = nil }
        let unfocusedHeight = upperNode.layoutBounds.height
        XCTAssertTrue(upper.becomeFirstResponder())
        upper.selectedRange = NSRange(location: 2, length: 0)
        waitFor("heading wraps") { upperNode.layoutBounds.height > unfocusedHeight + 10 }
        let focusedHeight = upperNode.layoutBounds.height

        let finger = Touch(.began, on: surface)
        rec.touchesBegan([finger], with: Event([finger]))
        XCTAssertFalse(upper.isFirstResponder, "the paragraph's `pointerdown` blurred the field")
        waitForMainQueue("the blur's deferred check")
        XCTAssertFalse(unseen(upper).contains(0), "the heading's mark still shows")
        XCTAssertEqual(upperNode.layoutBounds.height, focusedHeight, accuracy: 1, "the blur waits while the finger is down")

        finger.currentPhase = .ended
        rec.touchesEnded([finger], with: Event([finger]))
        waitFor("the lift collapses the field") { abs(upperNode.layoutBounds.height - unfocusedHeight) <= 1 }
        XCTAssertTrue(unseen(upper).contains(0))
    }

    /// When the `input` callback of a pre-composition deletion moves the
    /// selection onto another hidden link destination, `setMarkedText`
    /// revalidates the live selection and preserves that hidden source before
    /// inserting marked text.
    func testCompositionDeletionInputMovingSelectionPreservesHiddenSource() {
        let initial = "A [x](u) B [y](v) C"
        let (p, node, f) = field(initial, focused: true)
        f.selectedRange = NSRange(location: 3, length: 5)
        var inputs = 0
        p.onInput = { id, value in
            guard id == node.id else { return }
            inputs += 1
            if inputs == 1 {
                f.selectedRange = (value as NSString).range(of: "y](v)")
            }
        }
        defer { p.onInput = nil }

        f.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0))
        XCTAssertEqual(f.text, "A [](u) B [に](v) C", "both `(u)` and `(v)` are preserved")
        XCTAssertNotNil(f.markedTextRange)
        f.unmarkText()
        XCTAssertEqual(f.text, "A [](u) B [に](v) C")
    }
}
#endif
