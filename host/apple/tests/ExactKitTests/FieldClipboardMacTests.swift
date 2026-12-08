#if os(macOS)
import AppKit
import XCTest
@testable import ExactKit
@testable import ExactImages

/// #125 on AppKit: ⌘V, ⌘C and ⌘X in a textarea or an input — the Edit
/// menu's paste:, copy: and cut: through the responder chain — are DOM's
/// `paste`, `copy` and `cut` at the nearest handler, before the editor's
/// own, which an action's `preventDefault()` cancels.
final class FieldClipboardMacTests: XCTestCase {
    private var window: NSWindow!
    private var heard: [String] = []
    private var saved: String?
    private var touchedGeneral = false

    override func tearDown() {
        window?.close(); window = nil
        if touchedGeneral {
            touchedGeneral = false
            NSPasteboard.general.clearContents()
            if let saved { NSPasteboard.general.setString(saved, forType: .string) }
            saved = nil
        }
    }

    private func saveGeneralPasteboard() {
        guard !touchedGeneral else { return }
        touchedGeneral = true
        saved = NSPasteboard.general.string(forType: .string)
    }

    private func presenter(textarea: [String], box: [String] = []) -> Presenter {
        _ = NSApplication.shared
        let p = Presenter()
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 300), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = p.viewport
        // An action that prevents a paste of "BLOCK" stands in for one calling preventDefault().
        p.onClipboard = { [unowned self, unowned p] id, kind, text in
            heard.append("\(id):\(kind):\(text)")
            if text == "BLOCK" { p.defaultPrevented = true }
        }
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view", "handlers": box],
            ["op": "create", "id": 2, "kind": "textarea", "props": ["id": "editor", "value": "hello"], "handlers": ["input"] + textarea],
            ["op": "create", "id": 3, "kind": "input", "props": ["id": "line", "value": "hello"], "handlers": ["input"]],
            ["op": "children", "id": 1, "ids": [2, 3]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 300.0, "h": 80.0],
            ["op": "frame", "id": 3, "x": 0.0, "y": 100.0, "w": 300.0, "h": 24.0],
        ]))
        return p
    }

    private func pasteboard(_ text: String) {
        saveGeneralPasteboard()
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    func testATextareasEditActionsAreItsClipboardEventsFirst() throws {
        let p = presenter(textarea: ["paste", "copy", "cut"])
        let editor = try XCTUnwrap(p.views[2]?.textArea)
        XCTAssertTrue(window.makeFirstResponder(editor))
        editor.setSelectedRange(NSRange(location: 5, length: 0))
        pasteboard(" world")
        XCTAssertTrue(editor.tryToPerform(#selector(NSText.paste(_:)), with: nil))
        XCTAssertEqual(editor.string, "hello world", "an unprevented paste is the editor's")
        editor.setSelectedRange(NSRange(location: 0, length: 5))
        XCTAssertTrue(editor.tryToPerform(#selector(NSText.copy(_:)), with: nil))
        XCTAssertEqual(NSPasteboard.general.string(forType: .string), "hello")
        XCTAssertTrue(editor.tryToPerform(#selector(NSText.cut(_:)), with: nil))
        XCTAssertEqual(editor.string, " world")
        XCTAssertEqual(heard, ["2:34: world", "2:32:", "2:33:"], "a cut's own copy is no second event")
        pasteboard("BLOCK")
        XCTAssertTrue(editor.tryToPerform(#selector(NSText.paste(_:)), with: nil))
        XCTAssertEqual(editor.string, " world", "a prevented paste inserts nothing")
        XCTAssertEqual(heard.last, "2:34:BLOCK")
    }

    func testAnInputsEditorFiresAtAnAncestorsHandler() throws {
        let p = presenter(textarea: [], box: ["paste"])
        let field = try XCTUnwrap(p.views[3]?.field)
        XCTAssertTrue(window.makeFirstResponder(field))
        let editor = try XCTUnwrap(field.currentEditor() as? NSTextView)
        XCTAssertTrue(editor is FieldEditor, "the session's editor, which says what the window's does not")
        editor.setSelectedRange(NSRange(location: 5, length: 0))
        pasteboard("BLOCK")
        XCTAssertTrue(editor.tryToPerform(#selector(NSText.paste(_:)), with: nil))
        XCTAssertEqual(editor.string, "hello")
        pasteboard("!")
        XCTAssertTrue(editor.tryToPerform(#selector(NSText.paste(_:)), with: nil))
        XCTAssertEqual(editor.string, "hello!")
        XCTAssertEqual(heard, ["1:34:BLOCK", "1:34:!"])
        // No copy handler: the editor's own copy, no event.
        editor.selectAll(nil)
        XCTAssertTrue(editor.tryToPerform(#selector(NSText.copy(_:)), with: nil))
        XCTAssertEqual(heard.count, 2)
    }

    /// A field nobody hears edits in the session's editor too (it tells
    /// its node of marked text, `FieldCompositionMacTests`), and its edit
    /// actions are the editor's own: no event, nothing prevented.
    func testAFieldNobodyHearsFiresNothingFromItsEditor() throws {
        let p = presenter(textarea: [])
        let field = try XCTUnwrap(p.views[3]?.field)
        XCTAssertTrue(window.makeFirstResponder(field))
        let editor = try XCTUnwrap(field.currentEditor() as? NSTextView)
        XCTAssertTrue(editor is FieldEditor)
        editor.setSelectedRange(NSRange(location: 5, length: 0))
        pasteboard("BLOCK")
        XCTAssertTrue(editor.tryToPerform(#selector(NSText.paste(_:)), with: nil))
        XCTAssertEqual(editor.string, "helloBLOCK", "the paste nobody hears is the editor's")
        editor.selectAll(nil)
        XCTAssertTrue(editor.tryToPerform(#selector(NSText.copy(_:)), with: nil))
        XCTAssertEqual(NSPasteboard.general.string(forType: .string), "helloBLOCK")
        XCTAssertTrue(heard.isEmpty)
    }

    private func png() -> Data {
        NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 2, pixelsHigh: 2, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                         colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!.representation(using: .png, properties: [:])!
    }
    private func item(_ action: Selector) -> NSMenuItem { NSMenuItem(title: "", action: action, keyEquivalent: "") }

    /// Paste and Match Style (`pasteAsPlainText:`) is a `paste`, as Chrome
    /// fires it, which `preventDefault()` cancels as it does a paste's.
    func testPasteAndMatchStyleIsAPaste() throws {
        let p = presenter(textarea: [], box: ["paste"])
        let editor = try XCTUnwrap(p.views[2]?.textArea)
        XCTAssertTrue(window.makeFirstResponder(editor))
        editor.setSelectedRange(NSRange(location: 5, length: 0))
        pasteboard(" world")
        XCTAssertTrue(editor.tryToPerform(#selector(NSTextView.pasteAsPlainText(_:)), with: nil))
        XCTAssertEqual(editor.string, "hello world")
        pasteboard("BLOCK")
        XCTAssertTrue(editor.tryToPerform(#selector(NSTextView.pasteAsPlainText(_:)), with: nil))
        XCTAssertEqual(editor.string, "hello world")
        let field = try XCTUnwrap(p.views[3]?.field)
        XCTAssertTrue(window.makeFirstResponder(field))
        let line = try XCTUnwrap(field.currentEditor() as? NSTextView)
        line.setSelectedRange(NSRange(location: 5, length: 0))
        pasteboard("!")
        XCTAssertTrue(line.tryToPerform(#selector(NSTextView.pasteAsPlainText(_:)), with: nil))
        XCTAssertEqual(line.string, "hello!")
        XCTAssertEqual(heard, ["1:34: world", "1:34:BLOCK", "1:34:!"])
    }

    /// Image data alone on the pasteboard: Paste and Paste and Match Style
    /// are enabled in a field with a `paste` handler above it, which hears
    /// the paste and inserts nothing, as Chrome's Paste is enabled for
    /// `clipboardData.files`; a field nobody hears keeps AppKit's answer.
    func testImageDataAloneEnablesPasteOnlyWhereAPasteIsHeard() throws {
        let p = presenter(textarea: ["paste"])
        let editor = try XCTUnwrap(p.views[2]?.textArea)
        XCTAssertTrue(window.makeFirstResponder(editor))
        saveGeneralPasteboard()
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setData(png(), forType: .png)
        XCTAssertTrue(editor.validateMenuItem(item(#selector(NSText.paste(_:)))))
        XCTAssertTrue(editor.validateMenuItem(item(#selector(NSTextView.pasteAsPlainText(_:)))))
        XCTAssertTrue(editor.tryToPerform(#selector(NSText.paste(_:)), with: nil))
        XCTAssertEqual(heard, ["2:34:"], "heard (a presenter with no session mints no file)")
        XCTAssertEqual(editor.string, "hello", "and nothing inserted")
        let field = try XCTUnwrap(p.views[3]?.field)
        XCTAssertTrue(window.makeFirstResponder(field))
        let line = try XCTUnwrap(field.currentEditor() as? NSTextView)
        XCTAssertFalse(line.validateMenuItem(item(#selector(NSText.paste(_:)))), "no handler: AppKit's")
    }

    /// Validating Edit ▸ Paste (`holdsFiles`) checks declared types alone and never
    /// fetches promised pasteboard data (#3476).
    func testHoldsFilesReadsNoPromisedPasteboardData() {
        final class SpyProvider: NSObject, NSPasteboardItemDataProvider {
            var provided: [String] = []
            func pasteboard(_ pasteboard: NSPasteboard?, item: NSPasteboardItem, provideDataForType type: NSPasteboard.PasteboardType) {
                provided.append(type.rawValue)
            }
        }
        let board = NSPasteboard(name: .init("exact-test-holds-files-\(UUID().uuidString)"))
        defer { board.releaseGlobally() }
        let cases: [(NSPasteboard.PasteboardType, Bool)] = [
            (.URL, false), (.string, false), (.fileURL, true), (.png, true), (.tiff, true),
        ]
        for (type, expected) in cases {
            let spy = SpyProvider()
            let item = NSPasteboardItem()
            XCTAssertTrue(item.setDataProvider(spy, forTypes: [type]))
            board.clearContents()
            XCTAssertTrue(board.writeObjects([item]))
            XCTAssertEqual(NodeView.holdsFiles(board), expected, type.rawValue)
            XCTAssertEqual(spy.provided, [], "\(type.rawValue) must not materialize promised data")
        }
        XCTAssertFalse(touchedGeneral, "private-board test must not touch NSPasteboard.general")
    }

    /// The macOS agent driver's file paste on a private pasteboard reaches an
    /// `editable="false"` input listening for `paste` (preserving `origin/main`).
    func testDriverFilePasteReachesReadOnlyInputPasteListener() throws {
        _ = NSApplication.shared
        let session = ExactApp.shared.makeSession(label: "readonly-driver-paste")
        defer { session.destroy() }
        XCTAssertNil(session.boot(size: CGSize(width: 400, height: 300)).error)
        let view = ExactView(session: session)
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 300), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        let p = session.presenter
        var received: [(UInt32, UInt32, String)] = []
        p.onClipboard = { id, kind, payload in received.append((id, kind, payload)) }
        session.apply(wireBatch([
            ["op": "create", "id": 9201, "kind": "view", "handlers": []],
            ["op": "create", "id": 9202, "kind": "input", "props": ["id": "line", "value": "hello", "editable": "false"], "handlers": ["paste"]],
            ["op": "children", "id": 9201, "ids": [9202]],
            ["op": "roots", "ids": [9201]],
            ["op": "frame", "id": 9201, "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0],
            ["op": "frame", "id": 9202, "x": 0.0, "y": 20.0, "w": 300.0, "h": 24.0],
        ]))
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("exact-mac-paste-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appendingPathComponent("tint.png")
        try png().write(to: file)
        let reply = Agent(session: session).type(["id": 9202, "clipboard": "paste", "files": [file.path]])
        XCTAssertNil(reply["error"], "unexpected driver error: \(reply)")
        XCTAssertEqual(reply["delivery"] as? String, "recognized")
        XCTAssertEqual(received.count, 1, "read-only input listening for paste must receive ABI 57: \(received)")
        XCTAssertEqual(received.first?.0, 9202)
        XCTAssertEqual(received.first?.1, 57)
        XCTAssertEqual(received.first?.2, #"[["doc:/1/tint.png"],""]"#)
        XCTAssertEqual(p.views[9202]?.field?.stringValue, "hello")
        XCTAssertFalse(touchedGeneral, "driver private-board test must not touch NSPasteboard.general")
    }

    /// Pasting a file URL whose parent directory was removed journals the failed mint and skips
    /// dispatch when no files or text survive, while preserving surviving text or sibling files.
    func testPastingFileURLWithRemovedParentLogsAndSkipsEmptyDispatch() throws {
        _ = NSApplication.shared
        let session = ExactApp.shared.makeSession(label: "removed-parent-paste")
        defer { session.destroy() }
        XCTAssertNil(session.boot(size: CGSize(width: 400, height: 300)).error)
        let p = session.presenter
        var received: [(UInt32, UInt32, String)] = []
        p.onClipboard = { id, kind, payload in received.append((id, kind, payload)) }
        session.apply(wireBatch([
            ["op": "create", "id": 9211, "kind": "view", "handlers": ["paste"]],
            ["op": "roots", "ids": [9211]],
            ["op": "frame", "id": 9211, "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0],
        ]))
        let node = try XCTUnwrap(p.views[9211])
        let base = FileManager.default.temporaryDirectory.appendingPathComponent("exact-mac-gone-paste-\(UUID().uuidString)", isDirectory: true)
        let removedDir = base.appendingPathComponent("gone", isDirectory: true)
        let keepDir = base.appendingPathComponent("keep", isDirectory: true)
        try FileManager.default.createDirectory(at: removedDir, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: keepDir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: base) }
        let goneFile = removedDir.appendingPathComponent("gone.txt")
        let goodFile = keepDir.appendingPathComponent("good.txt")
        try Data("x".utf8).write(to: goneFile)
        try Data("ok".utf8).write(to: goodFile)
        try FileManager.default.removeItem(at: removedDir)

        let board = NSPasteboard(name: .init("exact-test-gone-paste-\(UUID().uuidString)"))
        defer { board.releaseGlobally() }

        // Removed parent with no text: journals failed mint and refusal, dispatches nothing.
        board.clearContents()
        XCTAssertTrue(board.writeObjects([goneFile as NSURL]))
        node.sendPaste(text: nil, board: board)
        XCTAssertTrue(received.isEmpty, "failed file-only paste must not fall back to kind 34: \(received)")
        let journal = session.agent(#"{"op":"logs","since":0}"#)
        XCTAssertTrue(journal.contains("gone.txt could not be read"), journal)
        XCTAssertTrue(journal.contains("paste: no file could be opened"), journal)

        // Removed parent with surviving plain text: delivers kind 34 with that text.
        node.sendPaste(text: "caption", board: board)
        XCTAssertEqual(received.count, 1)
        XCTAssertEqual(received.first?.0, 9211)
        XCTAssertEqual(received.first?.1, 34)
        XCTAssertEqual(received.first?.2, "caption")

        // Removed parent alongside a valid file: delivers kind 57 with only the surviving file.
        received = []
        board.clearContents()
        XCTAssertTrue(board.writeObjects([goneFile as NSURL, goodFile as NSURL]))
        node.sendPaste(text: nil, board: board)
        XCTAssertEqual(received.count, 1)
        XCTAssertEqual(received.first?.0, 9211)
        XCTAssertEqual(received.first?.1, 57)
        let payload = try XCTUnwrap(received.first?.2)
        XCTAssertTrue(payload.hasPrefix(#"[["doc:/"#) && payload.hasSuffix(#"/good.txt"],""]"#), payload)
        XCTAssertFalse(payload.contains("gone.txt"), payload)

        // Image data that does not decode, with no text: journaled, dispatches nothing.
        received = []
        board.clearContents()
        board.setData(Data("not a tiff".utf8), forType: .tiff)
        node.sendPaste(text: nil, board: board)
        XCTAssertTrue(received.isEmpty, "an undecodable image is not an empty text paste: \(received)")
        XCTAssertTrue(session.agent(#"{"op":"logs","since":0}"#).contains("paste: image.png could not be read"))
        XCTAssertFalse(touchedGeneral, "private-board test must not touch NSPasteboard.general")
    }

    func testASheetWithNothingFocusedHearsTheRootsEditActions() throws {
        let page = """
        component App
          state edits = 0
          action edited
            edits = edits + 1
          view
            column copy=edited cut=edited paste=edited testId="root"
              button commandfor="sheet" command="show-modal" testId="open"
                text "Open"
              dialog id="sheet" width=300 padding=20
                input testId="field" placeholder="Title" width=240 height=24
                button commandfor="sheet" command="close" testId="close"
                  text "Close"

        """
        let f = try SheetFixture(page: page)
        defer { f.close() }
        try f.press("open")
        let sheet = try XCTUnwrap(f.window.attachedSheet)
        XCTAssertTrue(sheet.makeFirstResponder(nil))
        let chain = sequence(first: sheet as NSResponder, next: \.nextResponder)
        let edits = try XCTUnwrap(chain.compactMap { $0 as? RootEdits }.first, "the sheet joins the root responder")
        let root = try f.node("root")
        var events: [UInt32] = []
        f.presenter.onClipboard = { id, kind, _ in XCTAssertEqual(id, root.id); events.append(kind) }
        pasteboard("from the sheet")
        for action in [#selector(NSText.copy(_:)), #selector(NSText.cut(_:)), #selector(NSText.paste(_:)), #selector(NSTextView.pasteAsPlainText(_:))] {
            XCTAssertTrue(edits.validateMenuItem(item(action)))
            XCTAssertTrue(sheet.tryToPerform(action, with: nil))
        }
        XCTAssertEqual(events, [32, 33, 34, 34])
        XCTAssertTrue(sheet.makeFirstResponder(try XCTUnwrap(f.node("field").field)))
        XCTAssertFalse(edits.validateMenuItem(item(#selector(NSText.paste(_:)))), "the field editor handles its own paste")
        try f.press("close")
        XCTAssertFalse(sequence(first: sheet as NSResponder, next: \.nextResponder).contains { $0 === edits })
    }

    /// With nothing focused the DOM sends a cut, copy or paste to `<body>`:
    /// the root's handler hears it, and Edit's item is enabled while it does.
    func testWithNothingFocusedTheRootHearsAPaste() throws {
        let p = presenter(textarea: [], box: ["paste"])
        let edits = RootEdits()
        edits.presenter = p
        edits.join(window)
        XCTAssertTrue(window.makeFirstResponder(nil))
        XCTAssertTrue(edits.validateMenuItem(item(#selector(NSText.paste(_:)))))
        XCTAssertFalse(edits.validateMenuItem(item(#selector(NSText.copy(_:)))), "no copy handler")
        pasteboard("x")
        XCTAssertTrue(window.tryToPerform(#selector(NSText.paste(_:)), with: nil), "after the window in its responder chain")
        XCTAssertEqual(heard, ["1:34:x"])
        XCTAssertTrue(window.makeFirstResponder(try XCTUnwrap(p.views[2]?.textArea)))
        XCTAssertFalse(edits.validateMenuItem(item(#selector(NSText.paste(_:)))), "a focused node's own")
        edits.leave(window)
        XCTAssertNil(window.nextResponder)
    }

    /// The menu's `item`, enabled or not as AppKit validates it at `target`.
    private func enabled(_ action: Selector, at target: AnyObject) -> Bool {
        let menu = NSMenu(), item = menu.addItem(withTitle: "", action: action, keyEquivalent: "")
        item.target = target
        menu.update()
        return item.isEnabled
    }

    /// Edit ▸ Copy at a focused node is enabled only while text is selected
    /// or a `copy` handler at the node or above hears it, as an `NSTextView`
    /// dims it with nothing selected.
    func testCopyAtAFocusedNodeWantsASelectionOrAHearer() throws {
        let p = presenter(textarea: [])
        p.apply(wireBatch([
            ["op": "create", "id": 4, "kind": "text", "props": ["text": "Alpha"]],
            ["op": "children", "id": 1, "ids": [2, 3, 4]],
            ["op": "frame", "id": 4, "x": 0.0, "y": 140.0, "w": 300.0, "h": 20.0],
        ]))
        let paragraph = try XCTUnwrap(p.views[4]), box = try XCTUnwrap(p.views[1])
        let copy = #selector(NSText.copy(_:))
        XCTAssertFalse(enabled(copy, at: paragraph), "nothing selected and no handler")
        box.handlers = ["copy"]
        XCTAssertTrue(enabled(copy, at: paragraph), "an ancestor hears it")
        box.handlers = []
        p.selection.selectAll()
        XCTAssertEqual(p.selection.selectedText(), "Alpha")
        XCTAssertTrue(enabled(copy, at: paragraph), "text is selected")
    }

    /// The session's view answers Copy the same way, where its first root's
    /// handler stands for the focused node's.
    func testTheSessionViewsCopyWantsASelectionOrARootsHandler() throws {
        _ = NSApplication.shared
        let session = ExactApp.shared.makeSession(label: "copy-validation")
        defer { session.destroy() }
        let view = ExactView(session: session)
        let copy = #selector(NSText.copy(_:))
        XCTAssertFalse(enabled(copy, at: view), "an empty page")
        session.presenter.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "text", "props": ["text": "Alpha"]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 20.0],
        ]))
        XCTAssertFalse(enabled(copy, at: view), "nothing selected")
        session.presenter.selection.selectAll()
        XCTAssertTrue(enabled(copy, at: view), "text is selected")
    }
}
#endif
