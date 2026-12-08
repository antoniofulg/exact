#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactMarkdown

/// #125 on UIKit: a text view's or text field's paste:, copy: and cut: (the
/// edit menu, a hardware keyboard's ⌘V, ⌘C, ⌘X) are DOM's `paste`, `copy`
/// and `cut` at the nearest handler, before the editor's own, which an
/// action's `preventDefault()` cancels. A simulator runs it:
///   bun host/apple/build.mjs --test --ios
/// The paste-variant case runs in an app host so it can read its own pasteboard.
/// Other paste cases carry the driver's text instead.
final class FieldClipboardIOSTests: XCTestCase {
    private var window: UIWindow!
    private var heard: [String] = []

    override func tearDown() { window = nil }

    private func presenter() -> Presenter {
        let p = Presenter()
        window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 300))
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        window.makeKeyAndVisible()
        // An action that prevents a paste of "BLOCK" or any cut stands in for one calling preventDefault().
        p.onClipboard = { [unowned self, unowned p] id, kind, text in
            heard.append("\(id):\(kind):\(text)")
            if text == "BLOCK" || (id == 1 && kind == 33) { p.defaultPrevented = true }
        }
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view", "handlers": ["paste", "cut"]],
            ["op": "create", "id": 2, "kind": "textarea", "props": ["id": "editor", "value": "hello"], "handlers": ["input", "copy", "cut"]],
            ["op": "create", "id": 3, "kind": "input", "props": ["id": "line", "value": "hello"], "handlers": ["input"]],
            ["op": "children", "id": 1, "ids": [2, 3]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 300.0, "h": 80.0],
            ["op": "frame", "id": 3, "x": 0.0, "y": 100.0, "w": 300.0, "h": 30.0],
        ]))
        return p
    }

    func testNoClipboardHandlersSkipsAncestryAndChangesAreSeenImmediately() throws {
        let p = presenter()
        let root = try XCTUnwrap(p.views[1]), editor = try XCTUnwrap(p.views[2])
        root.handlers = []; editor.handlers = []
        let copy = #selector(NodeView.copy(_:)), paste = #selector(NodeView.paste(_:))
        let before = p.clipboardAncestryWalks
        for _ in 0..<100 {
            XCTAssertFalse(root.canPerformAction(copy, withSender: nil))
            XCTAssertFalse(root.canPerformAction(paste, withSender: nil))
        }
        XCTAssertEqual(p.clipboardAncestryWalks, before)
        root.handlers = ["paste"]
        XCTAssertTrue(root.canPerformAction(paste, withSender: nil))
        XCTAssertEqual(editor.clipboardHearer(paste)?.node.id, root.id)
        root.props["disabled"] = "true"
        XCTAssertNil(editor.clipboardHearer(paste))
        root.props.removeValue(forKey: "disabled")
        XCTAssertEqual(editor.clipboardHearer(paste)?.node.id, root.id)
        root.handlers = []
        let walked = p.clipboardAncestryWalks
        XCTAssertNil(editor.clipboardHearer(paste))
        XCTAssertEqual(p.clipboardAncestryWalks, walked)
        root.handlers = ["paste"]
        root.recycle()
        XCTAssertEqual(p.clipboardHandlerCount, 0)
        root.handlers = ["paste"]
        XCTAssertEqual(p.clipboardHandlerCount, 1)
        XCTAssertTrue(root.canPerformAction(paste, withSender: nil))
        root.recycle()
        XCTAssertEqual(p.clipboardHandlerCount, 0)
        root.handlers = ["copy"]
        XCTAssertEqual(p.clipboardHandlerCount, 1)
        XCTAssertTrue(root.canPerformAction(copy, withSender: nil))
        let other = Presenter()
        root.presenter = other
        XCTAssertEqual(p.clipboardHandlerCount, 0); XCTAssertEqual(other.clipboardHandlerCount, 1)
        root.presenter = p
        XCTAssertEqual(p.clipboardHandlerCount, 1); XCTAssertEqual(other.clipboardHandlerCount, 0)
        p.reset()
        XCTAssertEqual(p.clipboardHandlerCount, 0)
    }

    func testATextViewsCutIsItsEventThenItsOwn() throws {
        let p = presenter()
        let editor = try XCTUnwrap(p.views[2]?.textArea)
        XCTAssertTrue(editor.becomeFirstResponder())
        editor.selectedRange = NSRange(location: 0, length: 2)
        editor.copy(nil)
        editor.cut(nil)
        XCTAssertEqual(editor.text, "llo", "an unprevented cut is the editor's")
        XCTAssertEqual(heard, ["2:32:", "2:33:"], "a cut's own copy is no second event")
    }

    func testATextFieldHearsAnAncestorAndAPreventedEditIsSkipped() throws {
        let p = presenter()
        let node = try XCTUnwrap(p.views[3])
        let field = try XCTUnwrap(node.field)
        XCTAssertTrue(field.becomeFirstResponder())
        field.selectedTextRange = field.textRange(from: field.beginningOfDocument, to: field.endOfDocument)
        field.cut(nil)
        XCTAssertEqual(field.text, "hello", "the ancestor's cut prevented it")
        XCTAssertTrue(node.fieldClipboard(#selector(NodeView.paste(_:)), text: "BLOCK"))
        XCTAssertFalse(node.fieldClipboard(#selector(NodeView.paste(_:)), text: "!"))
        XCTAssertEqual(heard, ["1:33:", "1:34:BLOCK", "1:34:!"])
    }

    /// A node no one hears declines the edit menu's copy, cut and paste,
    /// and one sent anyway is dropped, never forwarded to UIView (which
    /// implements none: a field's Cut, empty, raised doesNotRecognizeSelector).
    func testAnUnheardEditIsDeclinedAndNeverForwarded() throws {
        let p = presenter()
        let line = try XCTUnwrap(p.views[3]), editor = try XCTUnwrap(p.views[2]), root = try XCTUnwrap(p.views[1])
        for action in [#selector(NodeView.copy(_:)), #selector(NodeView.cut(_:)), #selector(NodeView.paste(_:))] {
            XCTAssertEqual(root.canPerformAction(action, withSender: nil), action != #selector(NodeView.copy(_:)), "the root hears paste and cut, not copy")
            // A field's or text area's edits are its editor's, not the node's.
            XCTAssertFalse(line.canPerformAction(action, withSender: nil))
            XCTAssertFalse(editor.canPerformAction(action, withSender: nil))
        }
        line.copy(nil)
        line.cut(nil)
        root.copy(nil)
        XCTAssertEqual(heard, [], "an unheard copy is no event and no crash")
    }

    /// With nothing focused the session's view is the first responder: the
    /// edit menu's cut, copy and paste go to the first root's handlers, as
    /// the DOM's go to `<body>`, and a hardware key to its `key` handlers.
    func testWithNothingFocusedTheRootHearsTheEditMenuAndKeys() throws {
        let session = ExactApp.shared.makeSession(label: "root-edits")
        defer { session.destroy() }
        XCTAssertNil(session.boot(size: CGSize(width: 390, height: 844)).error)
        let view = ExactView(session: session)
        window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
        window.addSubview(view)
        window.makeKeyAndVisible()
        let p = session.presenter
        session.apply(wireBatch([
            ["op": "create", "id": 9001, "kind": "view", "props": [:], "handlers": ["cut", "key"]],
            ["op": "roots", "ids": [9001]],
            ["op": "frame", "id": 9001, "x": 0.0, "y": 0.0, "w": 390.0, "h": 844.0],
        ]))
        p.onClipboard = { [unowned self] id, kind, text in heard.append("\(id):\(kind):\(text)") }
        var keys: [String] = []
        p.onKey = { id, press in keys.append("\(id) \(press.chord)") }
        XCTAssertTrue(p.keyRoot === p.views[9001])
        XCTAssertTrue(view.becomeFirstResponder())
        XCTAssertTrue(view.canPerformAction(#selector(UIResponderStandardEditActions.cut(_:)), withSender: nil))
        XCTAssertFalse(view.canPerformAction(#selector(UIResponderStandardEditActions.copy(_:)), withSender: nil), "no copy handler")
        view.cut(nil)
        XCTAssertEqual(heard, ["9001:33:"])
        XCTAssertFalse(p.keyDown(at: p.keyRoot, "a"))
        XCTAssertEqual(keys, ["9001 a"])
    }

    func testMarkdownMatchStyleDropsSourceAttributesAndDeliversOnePaste() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "pasteboard reads need an app identity") }
        ExactMarkdown.install()
        let p = presenter()
        defer { UIPasteboard.general.items = [] }
        p.apply(wireBatch([["op": "props", "id": 2, "set": ["markup": "markdown", "value": ""]]]))
        let editor = try XCTUnwrap(p.views[2]?.textArea)
        XCTAssertNil(editor.pasteDelegate)
        XCTAssertFalse(editor.allowsEditingTextAttributes)
        XCTAssertTrue(editor.becomeFirstResponder())
        let rich = NSAttributedString(string: "Bold", attributes: [.font: UIFont.boldSystemFont(ofSize: 31), .foregroundColor: UIColor.magenta])
        let data = try rich.data(from: NSRange(location: 0, length: rich.length), documentAttributes: [.documentType: NSAttributedString.DocumentType.rtf])
        UIPasteboard.general.items = [["public.rtf": data, "public.utf8-plain-text": Data("Bold".utf8)]]
        let inserted = expectation(description: "the markdown editor inserted the paste")
        var pastedAttributes: [NSAttributedString.Key: Any] = [:]
        p.onInput = { id, _ in
            if id == 2 {
                pastedAttributes = editor.textStorage.attributes(at: 0, effectiveRange: nil)
                inserted.fulfill()
            }
        }
        editor.pasteAndMatchStyle(nil)
        wait(for: [inserted], timeout: 5)
        XCTAssertEqual(editor.text, "Bold")
        XCTAssertEqual(heard, ["1:34:Bold"])
        XCTAssertFalse((pastedAttributes[.font] as? UIFont)?.fontDescriptor.symbolicTraits.contains(.traitBold) ?? false)
        XCTAssertNotEqual(pastedAttributes[.foregroundColor] as? UIColor, .magenta)

        let richEditor = UITextView(frame: editor.frame)
        richEditor.allowsEditingTextAttributes = true
        window.addSubview(richEditor)
        XCTAssertTrue(richEditor.becomeFirstResponder())
        let richInserted = expectation(forNotification: UITextView.textDidChangeNotification, object: richEditor)
        richEditor.paste(nil)
        wait(for: [richInserted], timeout: 5)
        let font = try XCTUnwrap(richEditor.textStorage.attribute(.font, at: 0, effectiveRange: nil) as? UIFont)
        XCTAssertTrue(font.fontDescriptor.symbolicTraits.contains(.traitBold), "the same payload carries rich text")
        XCTAssertEqual(richEditor.textStorage.attribute(.foregroundColor, at: 0, effectiveRange: nil) as? UIColor, .magenta)
    }

    /// Paste offers URLs from `hasURLs` alone and separates web URLs from file URLs
    /// only when the person actually pastes, so a web URL delivers no file attachment
    /// while a file URL and an image mint `doc:` handles.
    func testPastedWebURLFileURLAndImageReachListener() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "pasteboard reads need an app identity") }
        let p = presenter()
        defer { UIPasteboard.general.items = [] }
        let paste = #selector(UIResponderStandardEditActions.paste(_:))
        let match = #selector(UIResponderStandardEditActions.pasteAndMatchStyle(_:))

        // Web URL written via `url`: offers Paste, carries no files, pastes its URL text.
        UIPasteboard.general.items = []
        UIPasteboard.general.url = URL(string: "https://example.com/")!
        XCTAssertTrue(NodeView.pasteClaim(UIPasteboard.general).urls.isEmpty)
        XCTAssertNil(NodeView.pasteClaim(UIPasteboard.general).png)
        for id: UInt32 in [2, 3] {
            let node = try XCTUnwrap(p.views[id])
            let editor = try XCTUnwrap((node.textArea as UIResponder?) ?? node.field)
            XCTAssertTrue(editor.becomeFirstResponder())
            XCTAssertTrue(editor.canPerformAction(paste, withSender: nil))
            XCTAssertTrue(editor.canPerformAction(match, withSender: nil))
            heard = []
            let inserted = expectation(description: "the editor inserted the web URL")
            p.onInput = { changed, _ in if changed == id { inserted.fulfill() } }
            editor.paste(nil)
            wait(for: [inserted], timeout: 5)
            p.onInput = nil
            XCTAssertEqual(heard, ["1:34:https://example.com/"])
            XCTAssertTrue((node.textArea?.text ?? node.field?.text ?? "").contains("https://example.com/"))
        }

        // Bare `public.url` web URL (no plain-text representation): offers Paste, delivers
        // ABI 34 with empty text and no files, and UIKit inserts the URL asynchronously.
        p.apply(wireBatch([
            ["op": "props", "id": 2, "set": ["value": "hello"]],
            ["op": "props", "id": 3, "set": ["value": "hello"]],
        ]))
        UIPasteboard.general.items = [["public.url": Data("https://example.com/".utf8)]]
        XCTAssertTrue(UIPasteboard.general.hasURLs)
        XCTAssertNil(UIPasteboard.general.string)
        XCTAssertTrue(NodeView.pasteClaim(UIPasteboard.general).urls.isEmpty)
        for id: UInt32 in [2, 3] {
            let node = try XCTUnwrap(p.views[id])
            let editor = try XCTUnwrap((node.textArea as UIResponder?) ?? node.field)
            XCTAssertTrue(editor.becomeFirstResponder())
            XCTAssertTrue(editor.canPerformAction(paste, withSender: nil))
            XCTAssertTrue(editor.canPerformAction(match, withSender: nil))
            heard = []
            let inserted = expectation(description: "the editor inserted the bare public.url")
            p.onInput = { changed, _ in if changed == id { inserted.fulfill() } }
            editor.paste(nil)
            XCTAssertEqual(heard, ["1:34:"])
            wait(for: [inserted], timeout: 5)
            p.onInput = nil
            XCTAssertEqual(heard, ["1:34:"])
            XCTAssertTrue((node.textArea?.text ?? node.field?.text ?? "").contains("https://example.com/"))
        }

        // File URL and image pasted in a session mint `doc:` handles (ABI 57) on editable
        // fields, and are rejected without minting handles or dispatching events on read-only
        // or disabled fields.
        let session = ExactApp.shared.makeSession(label: "paste-files")
        defer { session.destroy() }
        XCTAssertNil(session.boot(size: CGSize(width: 390, height: 844)).error)
        let sessionView = ExactView(session: session)
        final class RedirectingEmbedder: UIViewController {
            var redirectTarget: Any?
            override func target(forAction action: Selector, withSender sender: Any?) -> Any? {
                if [
                    #selector(UIResponderStandardEditActions.paste(_:)),
                    #selector(UIResponderStandardEditActions.pasteAndMatchStyle(_:)),
                ].contains(action), let redirectTarget {
                    return redirectTarget
                }
                return super.target(forAction: action, withSender: sender)
            }
        }
        final class PasteCommandHandler: NSObject {
            var calls: [(Selector, ObjectIdentifier?)] = []
            var onPaste: ((Any?) -> Void)?
            @objc func paste(_ sender: Any?) {
                calls.append((#selector(UIResponderStandardEditActions.paste(_:)), (sender as AnyObject?).map(ObjectIdentifier.init)))
                onPaste?(sender)
            }
            @objc func pasteAndMatchStyle(_ sender: Any?) {
                calls.append((#selector(UIResponderStandardEditActions.pasteAndMatchStyle(_:)), (sender as AnyObject?).map(ObjectIdentifier.init)))
            }
        }
        let embedder = RedirectingEmbedder()
        let sessionWindow = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
        embedder.view.frame = sessionWindow.bounds
        sessionView.frame = embedder.view.bounds
        embedder.view.addSubview(sessionView)
        sessionWindow.rootViewController = embedder
        sessionWindow.makeKeyAndVisible()
        let sp = session.presenter
        var sessionHeard: [(UInt32, UInt32, String)] = []
        sp.onClipboard = { id, kind, payload in sessionHeard.append((id, kind, payload)) }
        session.apply(wireBatch([
            ["op": "create", "id": 9101, "kind": "view", "handlers": ["paste"]],
            ["op": "create", "id": 9102, "kind": "textarea", "props": ["id": "editor", "value": ""], "handlers": ["input"]],
            ["op": "create", "id": 9103, "kind": "input", "props": ["id": "line", "value": "hello"], "handlers": ["input"]],
            ["op": "children", "id": 9101, "ids": [9102, 9103]],
            ["op": "roots", "ids": [9101]],
            ["op": "frame", "id": 9101, "x": 0.0, "y": 0.0, "w": 390.0, "h": 200.0],
            ["op": "frame", "id": 9102, "x": 0.0, "y": 0.0, "w": 300.0, "h": 80.0],
            ["op": "frame", "id": 9103, "x": 0.0, "y": 100.0, "w": 300.0, "h": 30.0],
        ]))
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("exact-paste-\(UUID().uuidString).txt")
        try Data("hello".utf8).write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        let rejectedFile = FileManager.default.temporaryDirectory.appendingPathComponent("exact-paste-rejected-\(UUID().uuidString).txt")
        try Data("blocked".utf8).write(to: rejectedFile)
        defer { try? FileManager.default.removeItem(at: rejectedFile) }
        let image = UIGraphicsImageRenderer(size: CGSize(width: 2, height: 2)).image { $0.fill(CGRect(x: 0, y: 0, width: 2, height: 2)) }
        let png = try XCTUnwrap(image.pngData())
        let sessionParent = try XCTUnwrap(sp.views[9101])
        let sessionArea = try XCTUnwrap(sp.views[9102]?.textArea)
        let sessionField = try XCTUnwrap(sp.views[9103]?.field)
        let sessionFieldNode = try XCTUnwrap(sp.views[9103])

        // Read-only single-line field whose parent listens for `paste`: web links stay on the
        // field (no insertion), while files and images route up the responder chain to the
        // parent (`target(forAction:withSender:)`), including `UIPasteboard.urls = [file]`.
        session.apply(wireBatch([
            ["op": "props", "id": 9102, "set": ["editable": "false"]],
            ["op": "props", "id": 9103, "set": ["editable": "false"]],
        ]))
        XCTAssertTrue(sessionField.becomeFirstResponder())
        UIPasteboard.general.items = []
        UIPasteboard.general.url = URL(string: "https://example.com/")!
        sessionHeard = []
        let webTarget = try XCTUnwrap(sessionField.target(forAction: paste, withSender: nil) as? UIResponder)
        XCTAssertTrue(webTarget === sessionField, "read-only field handles web link paste itself")
        webTarget.paste(nil)
        waitForMainQueue()
        XCTAssertEqual(sessionHeard.map { "\($0.0):\($0.1):\($0.2)" }, ["9101:34:https://example.com/"])
        XCTAssertEqual(sessionField.text, "hello")

        // `mintDocument` reuses `doc:/1/` for the same file URL, while each pasted image writes
        // to a fresh folder and mints the next sequential handle (`doc:/2/`, `doc:/3/`).
        for (label, directParent, expectedPrefix, seed) in [
            ("file URL", false, #"[["doc:/1/"#, { UIPasteboard.general.items = []; UIPasteboard.general.urls = [file] }),
            ("file URL via setObjects", true, #"[["doc:/1/"#, { UIPasteboard.general.items = []; UIPasteboard.general.setObjects([file as NSURL]) }),
            ("image", true, #"[["doc:/2/"#, { UIPasteboard.general.items = []; UIPasteboard.general.image = image }),
            ("image and text", true, #"[["doc:/3/"#, { UIPasteboard.general.items = [["public.png": png, "public.utf8-plain-text": Data("hi".utf8)]] }),
        ] {
            seed()
            sessionHeard = []
            let target = try XCTUnwrap(sessionField.target(forAction: paste, withSender: nil) as? UIResponder, "parent must receive \(label)")
            if directParent {
                XCTAssertTrue(target === sessionParent, "read-only field declines \(label) directly to parent")
            }
            target.paste(nil)
            waitForMainQueue()
            XCTAssertEqual(sessionHeard.count, 1, "parent hears \(label) once: \(sessionHeard)")
            XCTAssertEqual(sessionHeard.first?.0, 9101, "parent node receives \(label)")
            XCTAssertEqual(sessionHeard.first?.1, 57, "parent receives ClipboardEvent.files for \(label)")
            XCTAssertTrue(sessionHeard.first?.2.hasPrefix(expectedPrefix) == true, "expected \(expectedPrefix) for \(label): \(sessionHeard)")
            XCTAssertEqual(sessionField.text, "hello", "read-only field text unchanged for \(label)")
        }

        // `pasteAndMatchStyle` has no parent NodeView target (matching `origin/main`), so a file URL
        // through `target(forAction:)` dispatches nothing and mints no handle.
        UIPasteboard.general.items = []
        UIPasteboard.general.urls = [rejectedFile]
        sessionHeard = []
        if let matchTarget = sessionField.target(forAction: match, withSender: nil) as? UIResponder {
            matchTarget.pasteAndMatchStyle(nil)
        }
        waitForMainQueue()
        XCTAssertTrue(sessionHeard.isEmpty, "pasteAndMatchStyle does not dispatch file URL to parent: \(sessionHeard)")

        // When both the read-only field and its parent listen for `paste`, a web link reaches the
        // field while a file URL (`UIPasteboard.urls = [file]`) still routes to the parent.
        sessionFieldNode.handlers = ["input", "paste"]
        UIPasteboard.general.items = []
        UIPasteboard.general.url = URL(string: "https://example.com/")!
        sessionHeard = []
        try XCTUnwrap(sessionField.target(forAction: paste, withSender: nil) as? UIResponder).paste(nil)
        waitForMainQueue()
        XCTAssertEqual(sessionHeard.map { "\($0.0):\($0.1):\($0.2)" }, ["9103:34:https://example.com/"])
        UIPasteboard.general.items = []
        UIPasteboard.general.urls = [file]
        sessionHeard = []
        try XCTUnwrap(sessionField.target(forAction: paste, withSender: nil) as? UIResponder).paste(nil)
        waitForMainQueue()
        XCTAssertEqual(sessionHeard.count, 1, "parent receives file when both field and parent listen: \(sessionHeard)")
        XCTAssertEqual(sessionHeard.first?.0, 9101)
        XCTAssertEqual(sessionHeard.first?.1, 57)
        XCTAssertTrue(sessionHeard.first?.2.hasPrefix(#"[["doc:/1/"#) == true, "reused handle for \(file.lastPathComponent): \(sessionHeard)")

        // Read-only TextArea declines all pastes in `canPerformAction`, so UIKit routes directly to parent.
        XCTAssertTrue(sessionArea.becomeFirstResponder())
        UIPasteboard.general.items = []
        UIPasteboard.general.urls = [file]
        let areaTarget = try XCTUnwrap(sessionArea.target(forAction: paste, withSender: nil) as? UIResponder)
        XCTAssertTrue(areaTarget === sessionParent)
        sessionHeard = []
        areaTarget.paste(nil)
        waitForMainQueue()
        XCTAssertEqual(sessionHeard.count, 1)
        XCTAssertEqual(sessionHeard.first?.0, 9101)
        XCTAssertEqual(sessionHeard.first?.1, 57)
        XCTAssertTrue(sessionHeard.first?.2.hasPrefix(#"[["doc:/1/"#) == true)

        // When only the read-only field listens (no ancestor listener), a web link still reaches
        // the field, while files and images dispatch no event and mint zero `doc:` handles.
        sessionParent.handlers = []
        sessionFieldNode.handlers = ["input", "paste"]
        XCTAssertTrue(sessionField.becomeFirstResponder())
        UIPasteboard.general.items = []
        UIPasteboard.general.url = URL(string: "https://example.com/")!
        sessionHeard = []
        try XCTUnwrap(sessionField.target(forAction: paste, withSender: nil) as? UIResponder).paste(nil)
        waitForMainQueue()
        XCTAssertEqual(sessionHeard.map { "\($0.0):\($0.1):\($0.2)" }, ["9103:34:https://example.com/"])
        XCTAssertEqual(sessionField.text, "hello")

        for (label, nilTarget, seed) in [
            ("file URL", false, { UIPasteboard.general.items = []; UIPasteboard.general.urls = [rejectedFile] }),
            ("file URL via setObjects", true, { UIPasteboard.general.items = []; UIPasteboard.general.setObjects([rejectedFile as NSURL]) }),
            ("image", true, { UIPasteboard.general.items = []; UIPasteboard.general.image = image }),
            ("image and text", true, { UIPasteboard.general.items = [["public.png": png, "public.utf8-plain-text": Data("hi".utf8)]] }),
        ] {
            seed()
            sessionHeard = []
            let target = sessionField.target(forAction: paste, withSender: nil) as? UIResponder
            if nilTarget {
                XCTAssertNil(target, "read-only field with no parent listener must have nil target for \(label)")
            } else {
                target?.paste(nil)
            }
            sessionField.paste(nil)
            sessionField.pasteAndMatchStyle(nil)
            waitForMainQueue()
            XCTAssertTrue(sessionHeard.isEmpty, "read-only field alone must refuse \(label) without dispatching: \(sessionHeard)")
            XCTAssertEqual(sessionField.text, "hello", "read-only field text unchanged for \(label)")
        }

        // Embedder redirection up the responder chain: forwarding a file URL (`board.urls = [file]`)
        // from a read-only field delivers the original selector and sender to a non-UIResponder
        // NSObject command handler, refuses a self-redirect without trapping or looping, and stops
        // a re-entrant proxy cycle, minting zero `doc:` handles.
        UIPasteboard.general.items = []
        UIPasteboard.general.urls = [rejectedFile]
        let commandHandler = PasteCommandHandler()
        let pasteSender = NSObject()
        let matchSender = NSObject()
        embedder.redirectTarget = commandHandler
        sessionHeard = []
        sessionField.paste(pasteSender)
        sessionField.pasteAndMatchStyle(matchSender)
        waitForMainQueue()
        XCTAssertEqual(commandHandler.calls.map(\.0), [paste, match], "NSObject command handler receives both paste selectors")
        XCTAssertEqual(commandHandler.calls.map(\.1), [ObjectIdentifier(pasteSender), ObjectIdentifier(matchSender)], "original sender is forwarded")
        XCTAssertTrue(sessionHeard.isEmpty, "embedder-handled file URL dispatches no Exact event: \(sessionHeard)")
        XCTAssertEqual(sessionField.text, "hello")

        let proxyHandler = PasteCommandHandler()
        proxyHandler.onPaste = { [weak sessionField] sender in sessionField?.paste(sender) }
        embedder.redirectTarget = proxyHandler
        sessionHeard = []
        sessionField.paste(pasteSender)
        waitForMainQueue()
        XCTAssertEqual(proxyHandler.calls.map(\.0), [paste], "re-entrant proxy runs once without looping")
        XCTAssertTrue(sessionHeard.isEmpty, "re-entrant proxy dispatches no Exact event: \(sessionHeard)")

        embedder.redirectTarget = sessionField
        sessionHeard = []
        sessionField.paste(pasteSender)
        sessionField.pasteAndMatchStyle(matchSender)
        waitForMainQueue()
        XCTAssertTrue(sessionHeard.isEmpty, "self-redirected paste refuses attachment without trapping: \(sessionHeard)")
        XCTAssertEqual(sessionField.text, "hello")
        embedder.redirectTarget = nil

        // The agent driver's private-board file paste still reaches a read-only input listening for `paste`.
        sessionHeard = []
        let driverReply = Agent(session: session).type(["id": 9103, "clipboard": "paste", "files": [file.path]])
        XCTAssertNil(driverReply["error"], "unexpected iOS driver error: \(driverReply)")
        XCTAssertEqual(driverReply["delivery"] as? String, "recognized")
        XCTAssertEqual(sessionHeard.count, 1, "iOS driver file paste reaches read-only input: \(sessionHeard)")
        XCTAssertEqual(sessionHeard.first?.0, 9103)
        XCTAssertEqual(sessionHeard.first?.1, 57)
        XCTAssertTrue(sessionHeard.first?.2.hasPrefix(#"[["doc:/1/"#) == true, "iOS driver file handle: \(sessionHeard)")
        XCTAssertEqual(sessionField.text, "hello")

        // Disabled field with no ancestor listener also refuses attachments without minting handles.
        session.apply(wireBatch([["op": "props", "id": 9103, "set": ["editable": "true", "disabled": "true"]]]))
        UIPasteboard.general.items = []
        UIPasteboard.general.urls = [rejectedFile]
        XCTAssertFalse(sessionField.canPerformAction(paste, withSender: nil), "disabled field declines file URL")
        XCTAssertFalse(sessionField.canPerformAction(match, withSender: nil), "disabled field declines file URL, Match Style")
        XCTAssertNil(sessionField.target(forAction: paste, withSender: nil))
        sessionHeard = []
        sessionField.paste(nil)
        waitForMainQueue()
        XCTAssertTrue(sessionHeard.isEmpty, "disabled field must refuse file URL without dispatching")

        // Restoring editability mints `doc:/4/` for `rejectedFile` and `doc:/5/` for a new image,
        // proving none of the rejected read-only/disabled pastes minted a handle.
        sessionParent.handlers = ["paste"]
        sessionFieldNode.handlers = ["input"]
        session.apply(wireBatch([
            ["op": "props", "id": 9102, "set": ["editable": "true"], "clear": ["disabled"]],
            ["op": "props", "id": 9103, "set": ["editable": "true"], "clear": ["disabled"]],
        ]))
        UIPasteboard.general.items = []
        UIPasteboard.general.urls = [rejectedFile]
        let fileClaim = NodeView.pasteClaim(UIPasteboard.general)
        XCTAssertEqual(fileClaim.urls.map(\.standardizedFileURL), [rejectedFile.standardizedFileURL])
        XCTAssertNil(fileClaim.png)
        sessionHeard = []
        sessionArea.paste(nil)
        XCTAssertEqual(sessionHeard.count, 1)
        XCTAssertEqual(sessionHeard.first?.0, 9101)
        XCTAssertEqual(sessionHeard.first?.1, 57, "a pasted file arrives as ClipboardEvent.files")
        XCTAssertTrue(sessionHeard.first?.2.hasPrefix(#"[["doc:/4/"#) == true, "first fresh handle after rejected pastes: \(sessionHeard)")

        UIPasteboard.general.items = []
        UIPasteboard.general.image = image
        let imageClaim = NodeView.pasteClaim(UIPasteboard.general)
        XCTAssertTrue(imageClaim.urls.isEmpty)
        XCTAssertNotNil(imageClaim.png)
        sessionHeard = []
        sessionArea.paste(nil)
        XCTAssertEqual(sessionHeard.count, 1)
        XCTAssertEqual(sessionHeard.first?.0, 9101)
        XCTAssertEqual(sessionHeard.first?.1, 57, "a pasted image arrives as ClipboardEvent.files")
        XCTAssertTrue(sessionHeard.first?.2.hasPrefix(#"[["doc:/5/"#) == true, "next sequential handle: \(sessionHeard)")
        _ = sessionWindow
    }

    /// Both edit-menu variants deliver one paste before the editor inserts text.
    /// A listener can also receive an image or file URL the plain editor cannot insert.
    func testUIKitPasteVariantsDeliverThePasteEventAndAcceptFiles() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "pasteboard reads need an app identity") }
        let p = presenter()
        defer { UIPasteboard.general.items = [] }
        let image = UIGraphicsImageRenderer(size: CGSize(width: 2, height: 2)).image { $0.fill(CGRect(x: 0, y: 0, width: 2, height: 2)) }
        let paste = #selector(UIResponderStandardEditActions.paste(_:))
        let match = #selector(UIResponderStandardEditActions.pasteAndMatchStyle(_:))
        for id: UInt32 in [2, 3] {
            let node = try XCTUnwrap(p.views[id])
            let editor = try XCTUnwrap((node.textArea as UIResponder?) ?? node.field)
            XCTAssertTrue(editor.becomeFirstResponder())
            UIPasteboard.general.items = []
            UIPasteboard.general.image = image
            XCTAssertTrue(editor.canPerformAction(paste, withSender: nil), "Paste accepts images at a listener")
            XCTAssertTrue(editor.canPerformAction(match, withSender: nil), "Match Style accepts images at a listener")
            heard = []
            editor.pasteAndMatchStyle(nil)
            XCTAssertEqual(heard, ["1:34:"], "one paste even when there is no insertable text")
            XCTAssertEqual(node.textArea?.text ?? node.field?.text, "hello")
            UIPasteboard.general.items = []
            UIPasteboard.general.urls = [URL(fileURLWithPath: "/tmp/pasted-file")]
            XCTAssertTrue(editor.canPerformAction(paste, withSender: nil), "file URL")
            XCTAssertTrue(editor.canPerformAction(match, withSender: nil), "file URL, Match Style")
            UIPasteboard.general.items = []
            UIPasteboard.general.string = "plain"
            heard = []
            let inserted = expectation(description: "the editor inserted the paste")
            p.onInput = { changed, _ in if changed == id { inserted.fulfill() } }
            editor.pasteAndMatchStyle(nil)
            wait(for: [inserted], timeout: 5)
            p.onInput = nil
            XCTAssertEqual(heard, ["1:34:plain"])
            XCTAssertTrue((node.textArea?.text ?? node.field?.text ?? "").contains("plain"))
            UIPasteboard.general.string = "BLOCK"
            heard = []
            let before = node.textArea?.text ?? node.field?.text
            editor.pasteAndMatchStyle(nil)
            XCTAssertEqual(heard, ["1:34:BLOCK"])
            XCTAssertEqual(node.textArea?.text ?? node.field?.text, before, "preventDefault cancels insertion")
        }
        p.views[1]?.handlers = []
        UIPasteboard.general.items = []
        UIPasteboard.general.image = image
        for id: UInt32 in [2, 3] {
            let node = try XCTUnwrap(p.views[id])
            let editor = try XCTUnwrap((node.textArea as UIResponder?) ?? node.field)
            XCTAssertFalse(editor.canPerformAction(paste, withSender: nil), "unheard image")
            XCTAssertFalse(editor.canPerformAction(match, withSender: nil), "unheard image, Match Style")
        }
        p.views[1]?.handlers = ["paste"]
        p.apply(wireBatch([["op": "props", "id": 2, "set": ["editable": "false"]],
                           ["op": "props", "id": 3, "set": ["editable": "false"]]]))
        for id: UInt32 in [2, 3] {
            let node = try XCTUnwrap(p.views[id])
            let editor = try XCTUnwrap((node.textArea as UIResponder?) ?? node.field)
            XCTAssertFalse(editor.canPerformAction(paste, withSender: nil), "read-only image")
            XCTAssertFalse(editor.canPerformAction(match, withSender: nil), "read-only image, Match Style")
        }
        UIPasteboard.general.items = []
        UIPasteboard.general.url = URL(string: "https://example.com/")!
        let readOnlyArea = try XCTUnwrap(p.views[2]?.textArea)
        let readOnlyField = try XCTUnwrap(p.views[3]?.field)
        XCTAssertFalse(readOnlyArea.canPerformAction(paste, withSender: nil), "read-only textarea web link")
        XCTAssertFalse(readOnlyArea.canPerformAction(match, withSender: nil), "read-only textarea web link, Match Style")
        XCTAssertTrue(readOnlyField.becomeFirstResponder())
        XCTAssertTrue(readOnlyField.canPerformAction(paste, withSender: nil), "read-only field keeps UIKit Paste for a web link")
        XCTAssertTrue(readOnlyField.canPerformAction(match, withSender: nil), "read-only field keeps UIKit Match Style for a web link")
        heard = []
        let fieldBefore = readOnlyField.text
        readOnlyField.paste(nil)
        waitForMainQueue()
        XCTAssertEqual(heard, ["1:34:https://example.com/"])
        XCTAssertEqual(readOnlyField.text, fieldBefore, "read-only field still blocks insertion")

        // Read-only field declines declared attachments (image+text, public.file-url) in menu
        // validation so UIKit resolves Paste directly to the parent, and forwards `urls = [file]`
        // to the parent at paste time (or drops it when no ancestor listens).
        let png = try XCTUnwrap(image.pngData())
        let parent = try XCTUnwrap(p.views[1])
        UIPasteboard.general.items = [["public.png": png, "public.utf8-plain-text": Data("hi".utf8)]]
        XCTAssertFalse(readOnlyField.canPerformAction(paste, withSender: nil), "read-only field declines image+text")
        XCTAssertFalse(readOnlyField.canPerformAction(match, withSender: nil), "read-only field declines image+text, Match Style")
        XCTAssertTrue((readOnlyField.target(forAction: paste, withSender: nil) as? UIResponder) === parent)
        UIPasteboard.general.items = []
        UIPasteboard.general.setObjects([URL(fileURLWithPath: "/tmp/pasted-file") as NSURL])
        XCTAssertFalse(readOnlyField.canPerformAction(paste, withSender: nil), "read-only field declines public.file-url")
        XCTAssertFalse(readOnlyField.canPerformAction(match, withSender: nil), "read-only field declines public.file-url, Match Style")
        XCTAssertTrue((readOnlyField.target(forAction: paste, withSender: nil) as? UIResponder) === parent)
        UIPasteboard.general.items = []
        UIPasteboard.general.urls = [URL(fileURLWithPath: "/tmp/pasted-file")]
        heard = []
        try XCTUnwrap(readOnlyField.target(forAction: paste, withSender: nil) as? UIResponder).paste(nil)
        waitForMainQueue()
        XCTAssertEqual(heard.count, 1, "parent receives file URL routed from read-only field: \(heard)")
        XCTAssertTrue(heard.first?.hasPrefix("1:") == true, "delivered to parent: \(heard)")
        XCTAssertEqual(readOnlyField.text, fieldBefore, "read-only field blocks file URL insertion")
        parent.handlers = []
        p.views[3]?.handlers = ["input", "paste"]
        heard = []
        try XCTUnwrap(readOnlyField.target(forAction: paste, withSender: nil) as? UIResponder).paste(nil)
        waitForMainQueue()
        XCTAssertEqual(heard, [], "read-only field with no ancestor listener rejects file URL on paste")
        XCTAssertEqual(readOnlyField.text, fieldBefore, "read-only field blocks file URL insertion")
    }

    /// A `UIPasteboard` wrapper over a real uniquely named board that records
    /// every member read, separating content reads from metadata queries.
    private final class RecordingPasteboard: UIPasteboard, @unchecked Sendable {
        let backing: UIPasteboard
        var metadataReads: [String] = []
        var valueReads: [String] = []

        init(_ backing: UIPasteboard) {
            self.backing = backing
            super.init()
        }

        func resetReads() { metadataReads = []; valueReads = [] }

        override var numberOfItems: Int { metadataReads.append("numberOfItems"); return backing.numberOfItems }
        override var changeCount: Int { metadataReads.append("changeCount"); return backing.changeCount }
        override var hasStrings: Bool { metadataReads.append("hasStrings"); return backing.hasStrings }
        override var hasURLs: Bool { metadataReads.append("hasURLs"); return backing.hasURLs }
        override var hasImages: Bool { metadataReads.append("hasImages"); return backing.hasImages }
        override var hasColors: Bool { metadataReads.append("hasColors"); return backing.hasColors }
        override var types: [String] { metadataReads.append("types"); return backing.types }
        override func types(forItemSet itemSet: IndexSet?) -> [[String]]? {
            metadataReads.append("types(forItemSet:)"); return backing.types(forItemSet: itemSet)
        }
        override func contains(pasteboardTypes: [String]) -> Bool {
            metadataReads.append("contains(pasteboardTypes:)"); return backing.contains(pasteboardTypes: pasteboardTypes)
        }
        override func contains(pasteboardTypes: [String], inItemSet itemSet: IndexSet?) -> Bool {
            metadataReads.append("contains(pasteboardTypes:inItemSet:)"); return backing.contains(pasteboardTypes: pasteboardTypes, inItemSet: itemSet)
        }
        override func itemSet(withPasteboardTypes pasteboardTypes: [String]) -> IndexSet? {
            metadataReads.append("itemSet(withPasteboardTypes:)"); return backing.itemSet(withPasteboardTypes: pasteboardTypes)
        }
        override var itemProviders: [NSItemProvider] {
            get { valueReads.append("itemProviders"); return backing.itemProviders }
            set { backing.itemProviders = newValue }
        }
        override var items: [[String: Any]] {
            get { valueReads.append("items"); return backing.items }
            set { backing.items = newValue }
        }
        override var string: String? {
            get { valueReads.append("string"); return backing.string }
            set { backing.string = newValue }
        }
        override var strings: [String]? {
            get { valueReads.append("strings"); return backing.strings }
            set { backing.strings = newValue }
        }
        override var url: URL? {
            get { valueReads.append("url"); return backing.url }
            set { backing.url = newValue }
        }
        override var urls: [URL]? {
            get { valueReads.append("urls"); return backing.urls }
            set { backing.urls = newValue }
        }
        override var image: UIImage? {
            get { valueReads.append("image"); return backing.image }
            set { backing.image = newValue }
        }
        override var images: [UIImage]? {
            get { valueReads.append("images"); return backing.images }
            set { backing.images = newValue }
        }
        override var color: UIColor? {
            get { valueReads.append("color"); return backing.color }
            set { backing.color = newValue }
        }
        override var colors: [UIColor]? {
            get { valueReads.append("colors"); return backing.colors }
            set { backing.colors = newValue }
        }
        override func value(forPasteboardType pasteboardType: String) -> Any? {
            valueReads.append("value(forPasteboardType:)"); return backing.value(forPasteboardType: pasteboardType)
        }
        override func values(forPasteboardType pasteboardType: String, inItemSet itemSet: IndexSet?) -> [Any]? {
            valueReads.append("values(forPasteboardType:inItemSet:)"); return backing.values(forPasteboardType: pasteboardType, inItemSet: itemSet)
        }
        override func data(forPasteboardType pasteboardType: String) -> Data? {
            valueReads.append("data(forPasteboardType:)"); return backing.data(forPasteboardType: pasteboardType)
        }
        override func data(forPasteboardType pasteboardType: String, inItemSet itemSet: IndexSet?) -> [Data]? {
            valueReads.append("data(forPasteboardType:inItemSet:)"); return backing.data(forPasteboardType: pasteboardType, inItemSet: itemSet)
        }
    }

    /// Opening the edit menu (`canPerformAction`) on a mounted field with a `paste`
    /// listener must read no pasteboard value for any content kind; only metadata
    /// queries documented as alert-free are permitted (#3476).
    func testOpeningEditMenuReadsNoPasteboardContent() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "pasteboard reads need an app identity") }
        let p = presenter()
        let backing = UIPasteboard.withUniqueName()
        defer { UIPasteboard.remove(withName: backing.name) }
        let board = RecordingPasteboard(backing)
        let textAreaNode = try XCTUnwrap(p.views[2])
        let textFieldNode = try XCTUnwrap(p.views[3])
        let textArea = try XCTUnwrap(textAreaNode.textArea as? TextArea)
        let textField = try XCTUnwrap(textFieldNode.field as? TextField)
        textArea.pasteboard = board
        textField.pasteboard = board
        let image = UIGraphicsImageRenderer(size: CGSize(width: 2, height: 2)).image { $0.fill(CGRect(x: 0, y: 0, width: 2, height: 2)) }
        let png = try XCTUnwrap(image.pngData())

        let cases: [(String, Bool, () -> Void)] = [
            ("web URL", true, { backing.items = []; backing.url = URL(string: "https://example.com/")! }),
            ("bare public.url web URL", true, { backing.items = [["public.url": Data("https://example.com/".utf8)]] }),
            ("file URL", true, { backing.items = []; backing.urls = [URL(fileURLWithPath: "/tmp/pasted-file")] }),
            ("file URL via setObjects", true, { backing.items = []; backing.setObjects([URL(fileURLWithPath: "/tmp/pasted-file") as NSURL]) }),
            ("image", true, { backing.items = []; backing.image = image }),
            ("image and text", true, { backing.items = [["public.png": png, "public.utf8-plain-text": Data("hi".utf8)]] }),
            ("string", false, { backing.items = []; backing.string = "hello" }),
            ("empty", false, { backing.items = [] }),
        ]
        let actions = [#selector(UIResponderStandardEditActions.paste(_:)), #selector(UIResponderStandardEditActions.pasteAndMatchStyle(_:))]
        for (label, expectsFileOffer, seed) in cases {
            seed()
            for (node, editor) in [(textAreaNode, textArea as UIResponder), (textFieldNode, textField as UIResponder)] {
                XCTAssertTrue(editor.becomeFirstResponder())
                for action in actions {
                    board.resetReads()
                    let can = editor.canPerformAction(action, withSender: nil)
                    XCTAssertFalse(board.metadataReads.isEmpty, "\(label) via \(NSStringFromSelector(action)) on \(type(of: editor))")
                    XCTAssertTrue(Set(board.metadataReads).isSubset(of: ["hasImages", "hasURLs"]), "\(label) metadata reads: \(board.metadataReads)")
                    XCTAssertEqual(board.valueReads, [], "\(label) via \(NSStringFromSelector(action)) on \(type(of: editor))")
                    XCTAssertEqual(node.pastesFiles(action, on: board), expectsFileOffer, "\(label) via \(NSStringFromSelector(action))")
                    XCTAssertEqual(board.valueReads, [], "\(label) pastesFiles via \(NSStringFromSelector(action))")
                    if expectsFileOffer {
                        XCTAssertTrue(can, "\(label) via \(NSStringFromSelector(action)) on \(type(of: editor))")
                    }
                }
            }
        }

        // Read-only editors never read pasteboard values: TextArea delegates straight to UIKit,
        // and TextField queries only alert-free metadata to decline declared attachments.
        p.apply(wireBatch([["op": "props", "id": 2, "set": ["editable": "false"]],
                           ["op": "props", "id": 3, "set": ["editable": "false"]]]))
        let allowedReadOnlyMetadata: Set<String> = ["hasImages", "hasURLs", "types(forItemSet:)"]
        for (label, _, seed) in cases {
            seed()
            XCTAssertTrue(textArea.becomeFirstResponder())
            for action in actions {
                board.resetReads()
                _ = textArea.canPerformAction(action, withSender: nil)
                XCTAssertEqual(board.metadataReads, [], "read-only TextArea \(label)")
                XCTAssertEqual(board.valueReads, [], "read-only TextArea \(label)")
            }
            XCTAssertTrue(textField.becomeFirstResponder())
            for action in actions {
                board.resetReads()
                _ = textField.canPerformAction(action, withSender: nil)
                XCTAssertTrue(Set(board.metadataReads).isSubset(of: allowedReadOnlyMetadata), "read-only TextField \(label): \(board.metadataReads)")
                XCTAssertEqual(board.valueReads, [], "read-only TextField \(label)")
            }
        }
        // Disabled editors touch neither values nor metadata.
        p.apply(wireBatch([["op": "props", "id": 2, "set": ["editable": "true", "disabled": "true"]],
                           ["op": "props", "id": 3, "set": ["editable": "true", "disabled": "true"]]]))
        backing.items = []
        backing.url = URL(string: "https://example.com/")!
        for editor: UIResponder in [textArea, textField] {
            for action in actions {
                board.resetReads()
                _ = editor.canPerformAction(action, withSender: nil)
                XCTAssertEqual(board.metadataReads, [])
                XCTAssertEqual(board.valueReads, [])
            }
        }
        p.apply(wireBatch([["op": "props", "id": 2, "set": ["editable": "true"], "clear": ["disabled"]],
                           ["op": "props", "id": 3, "set": ["editable": "true"], "clear": ["disabled"]]]))

        // Without a `paste` listener, validating the edit menu touches neither values nor metadata.
        p.views[1]?.handlers = []
        backing.items = []
        backing.url = URL(string: "https://example.com/")!
        for editor: UIResponder in [textArea, textField] {
            XCTAssertTrue(editor.becomeFirstResponder())
            for action in actions {
                board.resetReads()
                _ = editor.canPerformAction(action, withSender: nil)
                XCTAssertEqual(board.metadataReads, [])
                XCTAssertEqual(board.valueReads, [])
            }
        }
    }
}
#endif
