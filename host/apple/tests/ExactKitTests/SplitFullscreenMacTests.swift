// @ref LLP 1115.002 D7.6 — a full-screen route covers the window's content: its box over a list and its
// detail, a sidebar and an inspector, the inert window under it, its ground, Escape, the focus's return, an
// exit, and what the driver reads.
#if os(macOS)
import AppKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

extension SplitMacTests {
    /// The library with a full-screen viewer a book or the library opens: `opaque` writes no background,
    /// `tinted` a translucent one, `locked` says `closedby="none"`.
    private func viewerApp(tabs: Bool, inspector: Bool = false, sidebarOnly: Bool = false, viewerExit: Bool = false,
                           dialogs: Bool = false, viewerEntrance: Bool = false) -> String {
        var source = app(tabs: tabs)
        source = replacing(#"add "/add""#, with: [
            #"add "/add""#, #"viewer "/viewer/:mode""#
        ], in: source)
        source = replacing("action count", with: [
            "action openViewer(mode: string)", #"  nav = push(nav, path("viewer", mode))"#,
            "action closeViewerAndSheet", "  nav = back(back(nav))", "action count"
        ], in: source)
        source = source.replacingOccurrences(of: #"testId="app""#, with: ##"testId="app" background-color="#24364a""##)
        source = source.replacingOccurrences(of: #"testId="route-notes""#, with: #"testId="route-notes" background-color="transparent""#)
        if viewerExit { source = "keyframes fade-out\n  to opacity=0\n\n" + source }
        if viewerEntrance {
            source = "keyframes enter\n  from opacity=0 translate=\"100% 0\"\n  to opacity=1 translate=\"0 0\"\n\n" + source
        }
        // A viewer that covers the window whole runs under its bars (LLP 1123 D4)
        let ignore = sidebarOnly ? #" -exact-safe-area-ignore="container""# : ""
        if sidebarOnly {
            source = source.replacingOccurrences(of: #"testId="app""#, with: #"testId="app" viewport-fit="cover""#)
                .replacingOccurrences(of: #"testId="route-library""#, with: #"testId="route-library" navigationSplit="none""#)
        }
        source = replacing(#"list testId="books""#, with: [
            #"button press=openViewer("opaque") testId="view-library""#, #"  text "View""#,
            #"list testId="books" flex=1 min-height=0"#
        ], in: source)
        func dialog(_ name: String) -> [String] {
            [
                "button commandfor=`\(name)-${e.id}` command=\"show-modal\" testId=\"open-\(name)\"",
                "  text \"Open details\"",
                "dialog id=`\(name)-${e.id}` width=260 testId=\"\(name)\"",
                "  button commandfor=`\(name)-${e.id}` command=\"close\" testId=\"close-\(name)\"",
                "    text \"Close details\"",
            ]
        }
        let book = [
            "text `Shelved ${e.params.id}` testId=`shelf-${e.params.id}`",
            #"button press=openViewer("opaque") testId="view-opaque""#, #"  text "View""#,
            #"button press=openViewer("tinted") testId="view-tinted""#, #"  text "View with tint""#,
            #"button press=openViewer("locked") testId="view-locked""#, #"  text "View with close button""#
        ] + (dialogs ? dialog("book-dialog") : [])
        source = replacing("text `Shelved ${e.params.id}`", with: book, in: source)
        source = replacing(#"text "A form""#, with: [
            #"text "A form""#,
            #"button press=closeViewerAndSheet testId="close-viewer-and-sheet""#, #"  text "Close both""#,
        ], in: source)
        if inspector,
           let route = source.range(of: #"testId=`route-book-${e.params.id}`"#),
           let notes = source.range(of: #"if e.name == "notes""#, range: route.upperBound..<source.endIndex) {
            let opening = source.lineRange(for: route)
            let start = opening.upperBound, end = source.lineRange(for: notes).lowerBound
            let children = source[start..<end].split(separator: "\n")
            let indent = String(children[0].prefix { $0 == " " })
            let row = source[opening].replacingOccurrences(of: "column navigationKey", with: "row navigationKey")
                .replacingOccurrences(of: #" flex-direction="column""#, with: "")
            let body = [indent + "column flex=1 min-width=0"] + children.map { "  " + $0 } + [
                indent + #"aside width=260 testId="book-aside""#,
                indent + #"  input value=query input=search testId="inspector-field""#
            ]
            source.replaceSubrange(opening.lowerBound..<end, with: row + body.joined(separator: "\n") + "\n")
        }
        let exit = viewerExit ? ["    ::view-transition-old", #"      animation="fade-out 300ms linear both""#] : []
        let entrance = viewerEntrance ? ["    ::view-transition-new", #"      animation="enter 300ms linear both""#] : []
        let body = entrance + exit + [
            #"    button id="back" press=back testId="viewer-close" margin-left=280 width=100"#, #"      text "Close""#,
            ##"    box testId="picture" margin-left=280 width=100 height=35 background-color="#2050ff""##,
            #"    input value=query input=search testId="viewer-field" margin-left=280 width=100"#,
            #"    button press=openNotes("a") testId="viewer-notes" margin-left=280 width=100"#, #"      text "Notes""#,
            #"    button press=openAdd testId="viewer-sheet" margin-left=280 width=100"#, #"      text "Open sheet""#
        ] + (tabs ? [#"    button press=pick("stats") testId="viewer-stats""#, #"      text "Switch tab""#] : [])
            + (dialogs ? dialog("viewer-dialog").map { "    " + $0 } : [])
        return replacing(#"if e.name == "notes""#, with: [
            #"if e.name == "viewer""#,
            #"  if e.params.mode == "tinted""#,
            ##"    column navigationKey=`${e.id}` navigationPresentation="fullscreen" position="absolute" inset=0 testId="route-viewer" background-color="#00000055""## + ignore
        ] + body.map { "  " + $0 } + [
            "  else",
            #"    column navigationKey=`${e.id}` navigationPresentation="fullscreen" closedby=(e.params.mode == "locked" ? "none" : "closerequest") position="absolute" inset=0 testId="route-viewer""# + ignore
        ] + body.map { "  " + $0 } + [#"if e.name == "notes""#], in: source)
    }

    private func pressViewerControl(_ id: String, in p: Presenter) throws {
        p.press(try node(id).id)
    }

    private func openViewer(_ opener: String, in p: Presenter, columns: ExactSidebarController, fit: Bool = false) throws -> NodeView {
        try pressViewerControl(opener, in: p)
        settle("the viewer is mounted") { self.has("route-viewer") }
        let viewer = try node("route-viewer")
        waitForCoverBox(viewer, in: columns, fit: fit)
        return viewer
    }

    private func waitForCoverBox(_ route: NodeView, in columns: ExactSidebarController, fit: Bool = false) {
        let view = columns.view
        func expected() -> NSRect { view.convert(fit ? view.bounds : view.safeAreaRect, to: nil) }
        settle("the full-screen route fills the window content") {
            view.window?.layoutIfNeeded()
            let box = route.convert(route.bounds, to: nil), rect = expected()
            return !route.isHiddenOrHasHiddenAncestor && abs(box.minX - rect.minX) < 1 && abs(box.minY - rect.minY) < 1
                && abs(box.width - rect.width) < 1 && abs(box.height - rect.height) < 1
        }
        XCTAssertTrue(route.superview === columns.routeCover?.pane)
    }

    private func closeKey(_ p: Presenter, period: Bool = false, repeatKey: Bool = false) throws -> Bool {
        let window = try XCTUnwrap(self.window)
        let characters = period ? "." : "\u{1b}"
        let event = try XCTUnwrap(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: period ? .command : [],
            timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: characters,
            charactersIgnoringModifiers: characters, isARepeat: repeatKey, keyCode: period ? 47 : 53))
        return p.routeKey(event, focused: true, in: window)
    }

    private func assertViewerClosed(in columns: ExactSidebarController, list: NodeView, detail: NodeView) throws {
        settle("the cover leaves") { !self.has("route-viewer") && columns.routeCover?.isHidden == true }
        let cover = try XCTUnwrap(columns.routeCover)
        XCTAssertTrue(cover.pane.subviews.isEmpty)
        XCTAssertFalse(columns.contentCovered)
        XCTAssertFalse(list.inert)
        XCTAssertFalse(detail.inert)
    }

    private func sample(_ agent: Agent, at point: NSPoint) throws -> [Double] {
        let reply = agent.sample(["points": [[point.x, point.y]], "strict": true])
        return try XCTUnwrap((reply["values"] as? [[Double]])?.first, "\(reply)")
    }

    private func assertAgentCover(_ agent: Agent, _ viewer: NodeView, columns: ExactSidebarController, sidebar: Bool) throws {
        let box = agent.box(viewer), picture = try node("picture")
        let image = agent.box(picture)
        let clip = columns.exactView.session.presenter.viewport.contentView
        let pageEdge = columns.view.convert(clip.bounds, from: clip).minX
        XCTAssertEqual(box.minX, -pageEdge, accuracy: 1)
        XCTAssertEqual(box.width, columns.view.bounds.width, accuracy: 1)
        XCTAssertEqual(image.minX, box.minX + 280, accuracy: 1)
        if sidebar { XCTAssertGreaterThan(pageEdge, 0) }
        let pixel = try sample(agent, at: NSPoint(x: image.midX, y: image.midY))
        XCTAssertGreaterThan(pixel[2], 0.8)
        XCTAssertLessThan(pixel[0], 0.2)
        let file = URL(fileURLWithPath: "../../target/fullscreen-\(UUID()).png")
        defer { try? FileManager.default.removeItem(at: file) }
        let reply = agent.screenshot(["path": file.path])
        XCTAssertNil(reply["error"], "\(reply)")
        let notShown = reply["notShown"] as? [String: Any]
        if sidebar {
            XCTAssertEqual(try XCTUnwrap(notShown?["leftClippedPoints"] as? Double), pageEdge, accuracy: 0.01)
            XCTAssertEqual(notShown?["see"] as? String, "screenshot <png> window")
        } else {
            XCTAssertNil(notShown?["leftClippedPoints"])
        }
        let width = try XCTUnwrap(reply["w"] as? Double), height = try XCTUnwrap(reply["h"] as? Double)
        XCTAssertEqual(width, box.width - pageEdge, accuracy: 1)
        XCTAssertEqual(height, box.height, accuracy: 1)
        let png = try XCTUnwrap(NSBitmapImageRep(data: Data(contentsOf: file)))
        XCTAssertEqual(Double(png.pixelsWide) / Double(png.pixelsHigh), (box.width - pageEdge) / box.height, accuracy: 0.015)
        XCTAssertEqual(png.bitsPerSample, 8)
        func colour(_ x: CGFloat, _ y: CGFloat, _ expected: [Int]) {
            let px = Int(x * CGFloat(png.pixelsWide) / width)
            let py = Int(y * CGFloat(png.pixelsHigh) / height)
            guard (0..<png.pixelsWide).contains(px), (0..<png.pixelsHigh).contains(py) else {
                return XCTFail("layout point \(x), \(y) is outside the PNG")
            }
            var channels = [Int](repeating: 0, count: png.samplesPerPixel)
            png.getPixel(&channels, atX: px, y: py)
            for (channel, value) in zip(channels, expected) {
                XCTAssertEqual(channel, value, accuracy: 3, "pixel at \(x), \(y)")
            }
        }
        colour(image.midX, image.midY, [32, 80, 255])
        colour(image.maxX + 10, image.midY, [36, 54, 74])
    }

    func testAFullscreenRouteCoversTheSplitAndEscapeGivesTheFocusBack() throws {
        let source = replacing(#"testId="viewer-sheet""#, with: [
            #"button press=search("🦊") testId="viewer-shrink""#, #"  text "Shorten text""#,
            #"button press=openAdd testId="viewer-sheet" margin-left=280 width=100"#,
        ], in: viewerApp(tabs: false).replacingOccurrences(of: #"state query = """#, with: #"state query = "abcdef""#))
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let p = session.presenter, view = ExactView(session: session)
        let columns = compose(view, width: 900, sidebar: false)
        let window = try XCTUnwrap(self.window)
        try pressViewerControl("row-a", in: p)
        let list = try node("route-library"), detail = try node("route-book-a")
        let field = try XCTUnwrap(try node("field-a").field)
        XCTAssertTrue(window.makeFirstResponder(field))
        try XCTUnwrap(field.currentEditor() as? NSTextView).setSelectedRange(NSRange(location: 4, length: 2))
        let viewer = try openViewer("view-opaque", in: p, columns: columns)
        for route in [list, detail] {
            XCTAssertTrue(route.window === window)
            XCTAssertFalse(route.isHidden)
            XCTAssertTrue(route.inert)
        }
        XCTAssertTrue(detail.superview === columns.detailPane)
        XCTAssertFalse(p.dialogs.focusOwner(window) === field)
        let agent = Agent(session: session)
        try assertAgentCover(agent, viewer, columns: columns, sidebar: false)
        let picture = try node("picture")
        let point = picture.convert(NSPoint(x: picture.bounds.midX, y: picture.bounds.midY), to: nil)
        XCTAssertTrue(p.hoverAt(point) === picture)
        window.setContentSize(NSSize(width: 1030, height: 540))
        waitForCoverBox(viewer, in: columns)

        let viewerField = try XCTUnwrap(try node("viewer-field").field)
        p.flushKeyViewLoop()
        var stops: [NSView] = []
        var next = p.viewport.nextKeyView
        while let stop = next, stop !== p.viewport, !stops.contains(where: { $0 === stop }) {
            stops.append(stop)
            next = stop.nextKeyView
        }
        XCTAssertTrue(stops.contains { $0 === viewerField })
        XCTAssertFalse(stops.contains { $0 === field })
        XCTAssertTrue(window.makeFirstResponder(viewerField))
        XCTAssertTrue(view.ownsShortcutFocus())
        try pressViewerControl("viewer-shrink", in: p)
        XCTAssertEqual(field.stringValue, "🦊")
        try pressViewerControl("viewer-notes", in: p)
        let notes = try node("route-notes")
        waitForCoverBox(notes, in: columns)
        XCTAssertTrue(viewer.isHidden)
        XCTAssertTrue(list.inert)
        XCTAssertTrue(detail.inert)
        XCTAssertFalse(try closeKey(p, repeatKey: true))
        XCTAssertTrue(try closeKey(p))
        waitForCoverBox(viewer, in: columns)
        XCTAssertTrue(try closeKey(p))
        try assertViewerClosed(in: columns, list: list, detail: detail)
        XCTAssertTrue(p.dialogs.focusOwner(window) === field)
        XCTAssertEqual((field.currentEditor() as? NSTextView)?.selectedRange(), NSRange(location: 2, length: 0))

        _ = try openViewer("view-locked", in: p, columns: columns)
        XCTAssertTrue(try closeKey(p))
        XCTAssertTrue(has("route-viewer"))
        try pressViewerControl("viewer-close", in: p)
        try assertViewerClosed(in: columns, list: list, detail: detail)
        XCTAssertTrue(p.dialogs.focusOwner(window) === field)

        _ = try openViewer("view-opaque", in: p, columns: columns)
        XCTAssertTrue(try closeKey(p, period: true))
        try assertViewerClosed(in: columns, list: list, detail: detail)
        XCTAssertTrue(p.dialogs.focusOwner(window) === field)
    }

    func testTheWindowUnderAFullscreenRouteIsInertWithItsSidebarAndInspector() throws {
        let session = try boot(tabs: true, size: CGSize(width: 1200, height: 500), source: viewerApp(tabs: true, inspector: true))
        let p = session.presenter
        let columns = compose(ExactView(session: session), width: 1200, sidebar: true, window: ExactAgentWindow.self)
        let window = try XCTUnwrap(self.window)
        window.setFrameOrigin(NSPoint(x: -20000, y: -20000))
        window.orderFrontRegardless()
        let agent = Agent(session: session)
        func ax() throws -> [[String: Any]] {
            let tree = try XCTUnwrap(agent.accessibilityElementsTree([:])["ax"] as? [String: Any])
            return try XCTUnwrap(tree["elements"] as? [[String: Any]])
        }
        func exposes(_ name: String, in tree: [[String: Any]]) -> Bool {
            tree.contains { $0["testId"] as? String == name || $0["name"] as? String == name || $0["value"] as? String == name ||
                ($0["native"] as? [String: Any])?["identifier"] as? String == name }
        }
        func splitChildren(_ tree: [[String: Any]]) throws -> [[String]] {
            let split = try XCTUnwrap(tree.firstIndex { $0["role"] as? String == "AXSplitGroup" })
            var descendants: Set<Int> = [split]
            return tree.enumerated().compactMap { index, element in
                guard let parent = element["parent"] as? Int, descendants.contains(parent) else { return nil }
                descendants.insert(index)
                let native = element["native"] as? [String: Any]
                return ["role", "testId", "name", "value"].map { element[$0] as? String ?? "" }
                    + [native?["identifier"] as? String ?? ""]
            }
        }
        let before = try ax()
        let splitBefore = try splitChildren(before)
        XCTAssertTrue(splitBefore.contains { $0.first == "AXSplitter" })
        XCTAssertEqual(columns.detail.saysNothing, SplitDetail.noSelection)
        XCTAssertTrue(exposes(SplitDetail.noSelection, in: before) || exposes("exact.split.empty", in: before))
        XCTAssertTrue(exposes("Places", in: before))
        XCTAssertTrue(exposes("Stats", in: before))
        XCTAssertTrue(window.makeFirstResponder(columns.table))
        _ = try openViewer("view-library", in: p, columns: columns)
        XCTAssertFalse(p.dialogs.focusOwner(window) === columns.table)
        XCTAssertFalse(columns.table.acceptsFirstResponder)
        XCTAssertFalse(columns.table.becomeFirstResponder())
        _ = window.makeFirstResponder(columns.table)
        XCTAssertFalse(p.dialogs.focusOwner(window) === columns.table)
        let emptyCovered = try ax()
        XCTAssertTrue(try splitChildren(emptyCovered).isEmpty)
        XCTAssertFalse(exposes(SplitDetail.noSelection, in: emptyCovered), "\(emptyCovered.filter { $0["value"] as? String == SplitDetail.noSelection })")
        XCTAssertFalse(exposes("exact.split.empty", in: emptyCovered))
        XCTAssertFalse(exposes("Places", in: emptyCovered))
        XCTAssertFalse(exposes("Stats", in: emptyCovered))
        try pressViewerControl("viewer-close", in: p)
        XCTAssertTrue(p.dialogs.focusOwner(window) === columns.table)
        let restored = try ax()
        XCTAssertEqual(try splitChildren(restored), splitBefore)
        XCTAssertTrue(exposes(SplitDetail.noSelection, in: restored) || exposes("exact.split.empty", in: restored))
        XCTAssertTrue(exposes("Places", in: restored))
        XCTAssertTrue(exposes("Stats", in: restored))
        for words in [SplitDetail.noSelection, "Stats"] {
            XCTAssertEqual(restored.filter { $0["value"] as? String == words }.count, before.filter { $0["value"] as? String == words }.count, words)
        }
        try pressViewerControl("row-a", in: p)
        settle("the detail's inline inspector is shown") { columns.inspectorNode?.props["testId"] == "book-aside" }
        let list = try node("route-library"), detail = try node("route-book-a")
        let inspector = try node("inspector-field")
        let field = try XCTUnwrap(inspector.field)
        let inspectorItem = try XCTUnwrap(columns.inspectorItem)
        let live = try ax()
        for name in ["Places", "row-a", "field-a", "inspector-field"] {
            XCTAssertTrue(exposes(name, in: live), name)
        }
        XCTAssertTrue(window.makeFirstResponder(field))
        XCTAssertTrue(p.dialogs.focusOwner(window) === field)
        let firstViewer = try openViewer("view-opaque", in: p, columns: columns)
        try assertAgentCover(agent, firstViewer, columns: columns, sidebar: true)
        XCTAssertTrue(inspector.inert)
        XCTAssertFalse(field.isEnabled)
        XCTAssertFalse(p.dialogs.focusOwner(window) === field)
        try pressViewerControl("viewer-close", in: p)
        try assertViewerClosed(in: columns, list: list, detail: detail)
        XCTAssertTrue(p.dialogs.focusOwner(window) === field, "focus after Close: \(String(describing: window.firstResponder))")

        let viewer = try openViewer("view-opaque", in: p, columns: columns)
        XCTAssertFalse(p.sidebarHost.press(row: 1))
        XCTAssertEqual(columns.table.selectedRow, 0)
        XCTAssertEqual(p.sidebarHost.shown?.selected, 0)
        let proposed = NSRect(x: 1, y: 1, width: 4, height: 80)
        XCTAssertEqual(columns.splitView(columns.splitView, effectiveRect: proposed, forDrawnRect: proposed, ofDividerAt: columns.listDivider), .zero)
        for action in [#selector(ExactSidebarController.toggleSidebar(_:)), #selector(ExactSidebarController.toggleInspector(_:))] {
            let item = NSMenuItem(title: "", action: action, keyEquivalent: "")
            XCTAssertFalse(columns.validateUserInterfaceItem(item))
        }
        columns.toggleSidebar(nil); columns.toggleInspector(nil)
        XCTAssertFalse(columns.collapsed)
        XCTAssertFalse(inspectorItem.isCollapsed)
        let covered = try ax()
        XCTAssertTrue(try splitChildren(covered).isEmpty)
        XCTAssertTrue(exposes("viewer-close", in: covered))
        for name in ["Places", "Stats", "row-a", "field-a", "inspector-field"] {
            XCTAssertFalse(exposes(name, in: covered), name)
        }
        let row = try node("row-b"), table = columns.table
        let divider = columns.splitViewItems[columns.listDivider].viewController.view
        let dividerPoint = NSPoint(x: divider.frame.maxX, y: columns.splitView.bounds.midY)
        let inspectorView = inspectorItem.viewController.view
        let points = [
            row.convert(NSPoint(x: row.bounds.minX + 10, y: row.bounds.midY), to: nil),
            table.convert(NSPoint(x: table.rect(ofRow: 1).midX, y: table.rect(ofRow: 1).midY), to: nil),
            columns.splitView.convert(dividerPoint, to: nil),
            inspectorView.convert(NSPoint(x: inspectorView.bounds.midX, y: inspectorView.bounds.midY), to: nil)
        ]
        let cover = try XCTUnwrap(columns.routeCover)
        for point in points {
            let hit = try XCTUnwrap(columns.view.hitTest(columns.view.superview?.convert(point, from: nil) ?? point))
            XCTAssertTrue(hit.isDescendant(of: cover), "hit \(type(of: hit)) at \(point)")
            let local = viewer.convert(point, from: nil)
            let reply = agent.tap(["id": Int(viewer.id), "at": [Double(local.x), Double(local.y)]])
            XCTAssertNil(reply["error"], "\(reply)")
        }
        XCTAssertEqual(p.sidebarHost.shown?.selected, 0)
        XCTAssertFalse(has("route-book-b"))
        let close = try node("viewer-close")
        let rect = agent.box(close)
        let clip = p.viewport.contentView
        let closePoint = clip.convert(NSPoint(x: rect.midX + clip.bounds.minX, y: rect.midY + clip.bounds.minY), to: nil)
        let hit = columns.view.hitTest(columns.view.superview?.convert(closePoint, from: nil) ?? closePoint)
        XCTAssertTrue(hit?.isDescendant(of: close) == true, "the layout point reaches Close")
        let tapped = agent.tap(["id": Int(close.id), "x": rect.midX, "y": rect.midY])
        XCTAssertNil(tapped["error"], "\(tapped)")
        try assertViewerClosed(in: columns, list: list, detail: detail)
        XCTAssertFalse(inspector.inert)
        XCTAssertTrue(field.isEnabled)
    }

    func testAFullscreenRouteStandsOnThePagesGroundUnlessItPaintsOverThePage() throws {
        var source = viewerApp(tabs: false, viewerEntrance: true)
        source = replacing(#"viewer "/viewer/:mode""#, with: [#"viewer "/viewer/:mode""#, #"tint "/tint""#], in: source)
        source = replacing("action closeViewerAndSheet", with: [
            "action openTint", #"  nav = push(nav, "/tint")"#, "action closeViewerAndSheet",
        ], in: source)
        source = replacing(#"testId="viewer-sheet""#, with: [
            #"button press=openTint testId="viewer-tint""#, #"  text "Tint""#,
            #"button press=openAdd testId="viewer-sheet" margin-left=280 width=100"#,
        ], in: source)
        source = replacing(#"if e.name == "notes""#, with: [
            #"if e.name == "tint""#,
            ##"  column navigationKey=`${e.id}` navigationPresentation="fullscreen" position="absolute" inset=0 testId="route-tint" background-color="#00000055""##,
            #"    button id="back" press=back testId="tint-close""#, #"      text "Back""#,
            #"    button press=openNotes("a") testId="tint-notes""#, #"      text "Notes""#,
            #"if e.name == "notes""#,
        ], in: source)
        source = "keyframes fade-in\n  from opacity=0\n\n" + source
        source = replacing(#"text "Notes on the book""#, with: [
            "::view-transition-new", #"  animation="fade-in 300ms linear both""#, #"text "Notes on the book""#,
        ], in: source)
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let p = session.presenter
        let columns = compose(ExactView(session: session), width: 900, sidebar: false)
        let window = try XCTUnwrap(self.window)
        window.setFrameOrigin(NSPoint(x: -20000, y: -20000))
        window.orderFrontRegardless()
        try pressViewerControl("row-a", in: p)
        let agent = Agent(session: session)
        let orange = agent.box(try node("half-a"))
        let point = NSPoint(x: orange.midX, y: orange.midY)
        let uncovered = try sample(agent, at: point)
        XCTAssertGreaterThan(uncovered[0], 0.8)
        XCTAssertLessThan(uncovered[2], 0.1)

        columns.view.wantsLayer = true
        let clock = try XCTUnwrap(columns.view.layer)
        defer { clock.speed = 1 }
        clock.speed = 0
        let viewer = try openViewer("view-opaque", in: p, columns: columns)
        let cover = try XCTUnwrap(columns.routeCover)
        XCTAssertEqual(p.navigationHost.transitions.held?.arriving, viewer.id)
        XCTAssertTrue(cover.ground.isHidden)
        let layer = try XCTUnwrap(viewer.layer)
        let animation = try XCTUnwrap(layer.animationKeys()?.compactMap { layer.animation(forKey: $0) as? CAAnimationGroup }.first)
        let transform = try XCTUnwrap(animation.animations?.compactMap { $0 as? CAKeyframeAnimation }.first { $0.keyPath == "transform" })
        let start = try XCTUnwrap(transform.values?.first as? NSValue)
        XCTAssertEqual(start.caTransform3DValue.m41, cover.pane.bounds.width, accuracy: 0.5)
        clock.speed = 1
        settle("the viewer's entrance ends") { p.navigationHost.transitions.held == nil }
        XCTAssertFalse(cover.ground.isHidden)
        let ground = try sample(agent, at: point)
        for (component, channel) in zip(ground.prefix(3), [36.0, 54.0, 74.0]) {
            let linear = pow((channel / 255 + 0.055) / 1.055, 2.4)
            XCTAssertEqual(component, linear, accuracy: 0.005)
        }
        try pressViewerControl("viewer-sheet", in: p)
        settle("the modal route is in the attached sheet") { window.attachedSheet != nil && p.dialogs.active?.props["testId"] == "route-add" }
        XCTAssertTrue(try node("route-add").window === window.attachedSheet)
        XCTAssertTrue(viewer.superview === columns.routeCover?.pane)
        XCTAssertFalse(viewer.isHiddenOrHasHiddenAncestor)
        try p.press(node("add-cancel").id, fromNativeMenu: true)
        settle("the sheet closes") { window.attachedSheet == nil && !self.has("route-add") }
        try pressViewerControl("viewer-tint", in: p)
        let tint = try node("route-tint")
        waitForCoverBox(tint, in: columns)
        XCTAssertFalse(viewer.isHidden)
        XCTAssertEqual(columns.routeCover?.ground.isHidden, false)
        let tintedGround = try sample(agent, at: point)
        XCTAssertLessThan(tintedGround[0], ground[0])
        XCTAssertGreaterThan(tintedGround[0], 0.004)
        clock.speed = 0
        try pressViewerControl("tint-notes", in: p)
        let arriving = try node("route-notes")
        XCTAssertEqual(p.navigationHost.transitions.held?.beneath, tint.id)
        XCTAssertFalse(tint.isHidden)
        XCTAssertFalse(viewer.isHidden)
        XCTAssertTrue(arriving.superview === cover.pane)
        clock.speed = 1
        settle("the plain route's entrance ends") { p.navigationHost.transitions.held == nil }
        XCTAssertTrue(viewer.isHidden)
        XCTAssertTrue(p.navigationHost.goBack())
        try pressViewerControl("tint-close", in: p)
        try pressViewerControl("viewer-close", in: p)

        let tintedViewer = try openViewer("view-tinted", in: p, columns: columns)
        settle("the tinted viewer's entrance ends") { p.navigationHost.transitions.held == nil }
        let tinted = try sample(agent, at: point)
        XCTAssertGreaterThan(tinted[0], ground[0] + 0.3)
        XCTAssertLessThan(tinted[0], uncovered[0] - 0.05)
        XCTAssertLessThan(tinted[2], 0.1)

        try pressViewerControl("viewer-tint", in: p)
        waitForCoverBox(try node("route-tint"), in: columns)
        XCTAssertFalse(tintedViewer.isHidden)
        XCTAssertEqual(columns.routeCover?.ground.isHidden, true)
        let twiceTinted = try sample(agent, at: point)
        XCTAssertGreaterThan(twiceTinted[0], tintedGround[0] + 0.08)
        XCTAssertLessThan(twiceTinted[0], tinted[0] - 0.05)
        try pressViewerControl("tint-close", in: p)

        let picture = try node("picture")
        applyImplicitWindowBackground(to: picture, in: p)
        XCTAssertFalse(picture.standsOnSplitGround)
        XCTAssertNotNil(picture.layer?.backgroundColor)

        try pressViewerControl("viewer-notes", in: p)
        let notes = try node("route-notes")
        waitForCoverBox(notes, in: columns)
        settle("the notes entrance ends") { p.navigationHost.transitions.held == nil }
        XCTAssertTrue(notes.wrote("background_color"))
        XCTAssertTrue(tintedViewer.isHidden)
        XCTAssertTrue(picture.standsOnSplitGround)
        XCTAssertNil(picture.layer?.backgroundColor)
        let notesGround = try sample(agent, at: point)
        for (channel, expected) in zip(notesGround, ground) { XCTAssertEqual(channel, expected, accuracy: 0.005) }
        XCTAssertTrue(try closeKey(p))
        XCTAssertFalse(picture.standsOnSplitGround)
        XCTAssertNotNil(picture.layer?.backgroundColor)
    }

    private func applyImplicitWindowBackground(to node: NodeView, in presenter: Presenter) {
        let role: [String: Any] = ["sys": "windowBackgroundColor", "c": [[255, 255, 255, 255], [30, 30, 30, 255]]]
        presenter.apply(wireBatch([["op": "style", "id": node.id, "style": ["background_color": role]]]))
    }

    func testTheCoverBlocksTheSidebarFooterAndAControlBesideTheStack() throws {
        let base = viewerApp(tabs: true)
        let bar = try XCTUnwrap(base.range(of: "      row role=\"tablist\""))
        let tabs = base[bar.lowerBound...].split(separator: "\n").map { "  " + String($0) }
        let source = String(base[..<bar.lowerBound]) + """
              button testId="page-shortcut" tabindex=0 aria-keyshortcuts="Meta+U" press=count
                text "Page action"
              input testId="page-input" aria-label="Page input"
              text `Count ${counted}` testId="shortcut-count"
              nav testId="rail"

        """ + tabs.joined(separator: "\n") + """

                footer testId="foot" height=46
                  button testId="account" tabindex=0 aria-keyshortcuts="Meta+Y" press=count
                    text "Account"

        """
        let session = try boot(tabs: true, size: CGSize(width: 900, height: 500), source: source)
        let p = session.presenter, columns = compose(ExactView(session: session), width: 900, sidebar: true)
        let window = try XCTUnwrap(self.window)
        window.setFrameOrigin(NSPoint(x: -20000, y: -20000))
        window.orderFrontRegardless()
        let footer = try node("account"), page = try node("page-shortcut"), tab = try node("tab-library")
        XCTAssertNil(p.navigationHost.split.pane(holding: footer))
        XCTAssertFalse(p.navigationHost.split.holdsFocus(footer))
        let input = try node("page-input")
        let field = try XCTUnwrap(input.field)
        let controls = [footer, page, input]
        let count = try node("shortcut-count"), agent = Agent(session: session)
        XCTAssertTrue(try node("foot").superview is BlockView)

        func check(covered: Bool) throws {
            p.flushKeyViewLoop()
            var stops: [NSView] = []
            var next = p.viewport.nextKeyView
            while let stop = next, !stops.contains(where: { $0 === stop }) {
                stops.append(stop)
                next = stop.nextKeyView
            }
            let tree = try XCTUnwrap(agent.accessibilityElementsTree([:])["ax"] as? [String: Any])
            let elements = try XCTUnwrap(tree["elements"] as? [[String: Any]])
            for control in controls {
                let name = try XCTUnwrap(control.props["testId"])
                XCTAssertEqual(control.inert, covered, name)
                XCTAssertEqual(stops.contains { $0 === p.keyView(of: control) }, !covered, name)
                XCTAssertEqual(elements.contains { $0["testId"] as? String == name }, !covered, name)
            }
            XCTAssertEqual(field.isEnabled, !covered)
            let reply = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(session.agent("{\"op\":\"tree\"}").utf8)) as? [String: Any])
            let targets = try XCTUnwrap(agent.decorateTree(reply)["nodes"] as? [[String: Any]])
            for target in controls + [tab] {
                let row = try XCTUnwrap(targets.first { $0["id"] as? Int == Int(target.id) })
                XCTAssertEqual(row["inactive"] as? Bool == true, covered, "\(target.props["testId"] ?? "")")
            }
            for (key, code) in [("u", UInt16(32)), ("y", UInt16(16))] {
                let event = try XCTUnwrap(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command,
                    timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: key,
                    charactersIgnoringModifiers: key, isARepeat: false, keyCode: code))
                XCTAssertEqual(p.routeKey(event, focused: true, in: window), !covered)
            }
        }
        try check(covered: false)
        XCTAssertEqual(count.drawnContent, "Count 2")
        _ = try openViewer("view-library", in: p, columns: columns)
        try check(covered: true)
        XCTAssertEqual(count.drawnContent, "Count 2")
        try pressViewerControl("viewer-close", in: p)
        try check(covered: false)
        XCTAssertEqual(count.drawnContent, "Count 4")
    }

    func testDialogsOpenAndCloseInTheDetailAndInTheCover() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: viewerApp(tabs: false, dialogs: true))
        let p = session.presenter, columns = compose(ExactView(session: session), width: 900, sidebar: false)
        let window = try XCTUnwrap(self.window)
        window.setFrameOrigin(NSPoint(x: -20000, y: -20000))
        window.orderFrontRegardless()
        func showDialog(_ name: String, over route: NodeView, in pane: BlockView) throws {
            try pressViewerControl("open-\(name)", in: p)
            let dialog = try node(name)
            var finished = false
            p.dialogs.afterArrivals { finished = true }
            settle("the dialog's opening request has finished") { finished }
            let sheet = try XCTUnwrap(window.attachedSheet, name)
            XCTAssertTrue(dialog.window === sheet)
            XCTAssertFalse(try node("close-\(name)").inert)
            XCTAssertTrue(route.superview === pane)
            XCTAssertFalse(route.isHiddenOrHasHiddenAncestor)
            try pressViewerControl("close-\(name)", in: p)
            settle("the dialog's sheet closes") { window.attachedSheet == nil }
            XCTAssertTrue(route.superview === pane)
            XCTAssertFalse(route.isHiddenOrHasHiddenAncestor)
            XCTAssertFalse(try node("open-\(name)").inert)
        }
        try pressViewerControl("row-a", in: p)
        try showDialog("book-dialog", over: node("route-book-a"), in: columns.detailPane)
        let viewer = try openViewer("view-opaque", in: p, columns: columns)
        try showDialog("viewer-dialog", over: viewer, in: XCTUnwrap(columns.routeCover?.pane))
    }

    func testAPopoverRouteOverTheCoverHasAnEnabledField() throws {
        var source = viewerApp(tabs: false)
        source = replacing(#"viewer "/viewer/:mode""#, with: [#"viewer "/viewer/:mode""#, #"options "/options""#], in: source)
        source = replacing("action closeViewerAndSheet", with: [
            "action openOptions", #"  nav = push(nav, "/options")"#, "action closeViewerAndSheet",
        ], in: source)
        source = replacing(#"testId="viewer-sheet""#, with: [
            #"button id="options-anchor" press=openOptions testId="viewer-options" margin-left=280 width=100"#, #"  text "Options""#,
            #"button press=openAdd testId="viewer-sheet" margin-left=280 width=100"#,
        ], in: source)
        source = replacing(#"if e.name == "notes""#, with: [
            #"if e.name == "options""#,
            #"  column navigationKey=`${e.id}` navigationPresentation="popover" navigationPopoverAnchor="options-anchor" testId="route-options" padding=12"#,
            #"    input value=query input=search testId="options-field" width=200"#,
            #"if e.name == "notes""#,
        ], in: source)
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let p = session.presenter, columns = compose(ExactView(session: session), width: 900, sidebar: false)
        let window = try XCTUnwrap(self.window)
        window.center()
        window.orderFrontRegardless()
        try pressViewerControl("row-a", in: p)
        _ = try openViewer("view-opaque", in: p, columns: columns)
        try pressViewerControl("viewer-options", in: p)
        let shown = try XCTUnwrap(p.navigationHost.routePopover)
        let options = try node("route-options"), input = try node("options-field")
        let field = try XCTUnwrap(input.field)
        XCTAssertTrue(shown.popover.isShown)
        XCTAssertTrue(options.superview === shown.content)
        XCTAssertFalse(input.inert)
        XCTAssertTrue(field.isEnabled)
        XCTAssertFalse(input.accessibilityHiddenWritten)

        // The same presentation uses a sheet when AppKit declines the popover.
        p.navigationHost.declinedPopovers.insert(options.id)
        p.navigationHost.resync()
        settle("the popover route is in the attached sheet") { window.attachedSheet != nil && options.window === window.attachedSheet }
        XCTAssertFalse(input.inert)
        XCTAssertTrue(field.isEnabled)
        XCTAssertFalse(input.accessibilityHiddenWritten)
    }

    func testTheFullscreenRoutesAutofocusSurvivesMovingIntoTheCover() throws {
        let source = viewerApp(tabs: false).replacingOccurrences(of: #"testId="viewer-field""#, with: #"testId="viewer-field" autofocus=true"#)
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let p = session.presenter, columns = compose(ExactView(session: session), width: 900, sidebar: false)
        let window = try XCTUnwrap(self.window)
        window.setFrameOrigin(NSPoint(x: -20000, y: -20000))
        window.orderFrontRegardless()
        waitForActivation(session)
        try pressViewerControl("row-a", in: p)
        XCTAssertTrue(window.makeFirstResponder(nil))
        _ = try openViewer("view-opaque", in: p, columns: columns)
        let field = try XCTUnwrap(try node("viewer-field").field)
        XCTAssertTrue(p.dialogs.focusOwner(window) === field)
    }

    func testAMountedDetailCanBecomeFullscreenAndReturnToItsPane() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: viewerApp(tabs: false))
        let p = session.presenter, columns = compose(ExactView(session: session), width: 900, sidebar: false)
        try pressViewerControl("row-a", in: p)
        let detail = try node("route-book-a"), pane = columns.detailPane
        XCTAssertTrue(detail.superview === pane)
        XCTAssertEqual(detail.frame.size, pane.bounds.size)
        p.apply(wireBatch([["op": "props", "id": detail.id, "set": ["navigationPresentation": "fullscreen"]]]))
        waitForCoverBox(detail, in: columns)
        p.apply(wireBatch([["op": "props", "id": detail.id, "clear": ["navigationPresentation"]]]))
        window?.layoutIfNeeded()
        XCTAssertTrue(detail.superview === pane)
        XCTAssertEqual(detail.frame.size, pane.bounds.size)
        XCTAssertTrue(columns.routeCover?.isHidden == true)

        let viewer = try openViewer("view-tinted", in: p, columns: columns)
        p.apply(wireBatch([["op": "props", "id": detail.id, "set": ["navigationPresentation": "fullscreen"]]]))
        waitForCoverBox(detail, in: columns)
        let cover = try XCTUnwrap(columns.routeCover)
        XCTAssertEqual(cover.pane.subviews.compactMap { ($0 as? NodeView)?.id }, [detail.id, viewer.id])
    }

    func testFocusReturnsWhenTheFullscreenRouteAndItsSheetCloseTogether() throws {
        let source = viewerApp(tabs: false, dialogs: true).replacingOccurrences(
            of: #"commandfor=`viewer-dialog-${e.id}` command="close" testId="close-viewer-dialog""#,
            with: #"press=back testId="close-viewer-dialog""#)
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let p = session.presenter, columns = compose(ExactView(session: session), width: 900, sidebar: false)
        let window = try XCTUnwrap(self.window)
        window.setFrameOrigin(NSPoint(x: -20000, y: -20000))
        window.orderFrontRegardless()
        try pressViewerControl("row-a", in: p)
        let field = try XCTUnwrap(try node("field-a").field)
        XCTAssertTrue(window.makeFirstResponder(field))
        for (open, sheet, close) in [("viewer-sheet", "route-add", "close-viewer-and-sheet"),
                                     ("open-viewer-dialog", "viewer-dialog", "close-viewer-dialog")] {
            _ = try openViewer("view-opaque", in: p, columns: columns)
            let viewerField = try XCTUnwrap(try node("viewer-field").field)
            XCTAssertTrue(window.makeFirstResponder(viewerField))
            try pressViewerControl(open, in: p)
            settle("\(sheet) is in the attached sheet") { window.attachedSheet != nil && p.dialogs.active?.props["testId"] == sheet }
            try pressViewerControl(close, in: p)
            settle("both presentations close") { window.attachedSheet == nil && p.dialogs.active == nil && !self.has("route-viewer") }
            XCTAssertTrue(p.dialogs.focusOwner(window) === field, sheet)
        }
    }

    func testAFullscreenRoutesExitPlaysInTheCoverOverALiveWindow() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: viewerApp(tabs: false, viewerExit: true))
        let p = session.presenter
        let columns = compose(ExactView(session: session), width: 900, sidebar: false)
        try pressViewerControl("row-a", in: p)
        let list = try node("route-library"), detail = try node("route-book-a"), row = try node("row-b")
        let viewer = try openViewer("view-opaque", in: p, columns: columns)
        let cover = try XCTUnwrap(columns.routeCover), layer = try XCTUnwrap(viewer.layer)
        XCTAssertFalse(cover.ground.isHidden)
        layer.speed = 0
        defer { layer.speed = 1 }

        try pressViewerControl("viewer-close", in: p)
        settle("the viewer exits") { p.navigationHost.transitions.exiting == viewer.id }
        XCTAssertTrue(p.isLeaving(viewer))
        XCTAssertTrue(viewer.superview === cover.pane)
        XCTAssertFalse(cover.isHidden)
        XCTAssertTrue(cover.ground.isHidden)
        XCTAssertFalse(cover.blocksInput)
        let point = row.convert(NSPoint(x: row.bounds.midX, y: row.bounds.midY), to: nil)
        let hit = columns.view.hitTest(columns.view.superview?.convert(point, from: nil) ?? point)
        XCTAssertTrue(hit?.isDescendant(of: list) == true)

        layer.speed = 1
        try assertViewerClosed(in: columns, list: list, detail: detail)
        XCTAssertFalse(p.isLeaving(viewer))
    }

    func testPresenterResetClearsTheCoverAndLetsItReopen() throws {
        let size = CGSize(width: 900, height: 500)
        let session = try boot(tabs: false, size: size, source: viewerApp(tabs: false, viewerExit: true))
        let p = session.presenter, columns = compose(ExactView(session: session), width: size.width, sidebar: false)
        let plan = try XCTUnwrap(session.bootedPlan)
        try pressViewerControl("row-a", in: p)
        let viewer = try openViewer("view-opaque", in: p, columns: columns)
        let cover = try XCTUnwrap(columns.routeCover)

        func resetAndOpen() throws -> NodeView {
            p.reset()
            p.applying = false
            XCTAssertTrue(cover.pane.subviews.isEmpty)
            XCTAssertTrue(cover.isHidden)
            XCTAssertFalse(columns.contentCovered)
            XCTAssertNil(p.navigationHost.transitions.exiting)
            XCTAssertNil(session.boot(plan: plan, size: size).error)
            try pressViewerControl("row-a", in: p)
            return try openViewer("view-opaque", in: p, columns: columns)
        }

        p.applying = true
        p.navigationHost.cover.project([viewer])
        XCTAssertFalse(p.afterBatchWork.isEmpty)
        let leaving = try resetAndOpen()
        let layer = try XCTUnwrap(leaving.layer)
        layer.speed = 0
        defer { layer.speed = 1 }
        try pressViewerControl("viewer-close", in: p)
        settle("the restarted viewer exits") { p.navigationHost.transitions.exiting == leaving.id }
        XCTAssertTrue(leaving.superview === cover.pane)
        p.applying = true
        _ = try resetAndOpen()
        XCTAssertFalse(p.isLeaving(leaving))
    }

    func testAFullscreenRouteCoversASidebarOnlyWindowWholeUnderViewportFitCover() throws {
        let session = try boot(tabs: true, size: CGSize(width: 900, height: 500), source: viewerApp(tabs: true, sidebarOnly: true))
        let p = session.presenter, view = ExactView(session: session)
        let columns = compose(view, width: 900, sidebar: true)
        XCTAssertEqual(view.viewportFit, "cover")
        XCTAssertFalse(columns.splits)
        let viewer = try openViewer("view-library", in: p, columns: columns, fit: true)
        XCTAssertTrue(p.navigationHost.split.agentRoot === columns.view)
        try assertAgentCover(Agent(session: session), viewer, columns: columns, sidebar: true)
        let picture = try node("picture")
        applyImplicitWindowBackground(to: picture, in: p)
        XCTAssertTrue(picture.standsOnSplitGround)
        XCTAssertNil(picture.layer?.backgroundColor)

        try pressViewerControl("viewer-stats", in: p)
        let stats = try node("route-stats")
        let cover = try XCTUnwrap(columns.routeCover)
        XCTAssertTrue(cover.isHidden)
        XCTAssertTrue(cover.pane.subviews.isEmpty)
        XCTAssertFalse(columns.contentCovered)
        XCTAssertFalse(stats.inert)
        XCTAssertFalse(stats.isHiddenOrHasHiddenAncestor)
        XCTAssertTrue(p.sidebarHost.press(row: 0))
        waitForCoverBox(viewer, in: columns, fit: true)
        XCTAssertTrue(columns.contentCovered)

        columns.release()
        XCTAssertFalse(p.navigationHost.cover.holds(viewer))
        XCTAssertTrue(columns.routeCover?.isHidden == true)
        XCTAssertTrue(columns.routeCover?.pane.subviews.isEmpty == true)
    }
}
#endif
