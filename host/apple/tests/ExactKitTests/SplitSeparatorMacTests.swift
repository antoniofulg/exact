// @ref LLP 1115.002 D4 — the bar's list separator stands on the list's divider
// or is not in the bar: it never draws a line off the divider, where AppKit
// puts it when the title and the list's buttons need more room than the
// column, or the items after it more than the detail's pane.
#if os(macOS)
import AppKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

extension SplitMacTests {
    /// The window's owner as ExactMac makes it, whose bar is `.unified` (LLP 1115.002 D2).
    private func composeUnified(_ session: ExactSession, width: CGFloat, sidebar: Bool) throws -> (ExactSidebarController, NSWindow) {
        let columns = compose(ExactView(session: session), width: width, sidebar: sidebar)
        let window = try XCTUnwrap(self.window)
        window.toolbarStyle = .unified
        window.layoutIfNeeded()
        settleBar(session)
        return (columns, window)
    }

    /// `source` without the line `marker` is on and the lines under it.
    private func without(_ marker: String, in source: String) -> String {
        var depth: Int?
        return source.components(separatedBy: "\n").filter { line in
            let indent = line.prefix { $0 == " " }.count
            if let depth, indent > depth { return false }
            depth = line.contains(marker) ? indent : nil
            return depth == nil
        }.joined(separator: "\n")
    }

    /// The app with the book's Notes button replaced by `count` buttons, `tool-0` on; `placement` is Tool 0's `toolbarPlacement`.
    private func tools(_ count: Int, in source: String, placement: String? = nil) -> String {
        let buttons = (0 ..< count).flatMap { index in
            ["button press=count aria-label=\"Tool \(index)\" testId=\"tool-\(index)\"" + (index == 0 ? placement.map { " toolbarPlacement=\"\($0)\"" } ?? "" : ""),
             "  image \"symbol:pencil\""]
        }
        return replacing("button press=openNotes(e.params.id)", with: Array(buttons.dropLast()), in: source) // Notes' image is the last one's
    }

    /// `source` whose list beside a book is `width` points wide.
    private func split(_ width: Int, in source: String) -> String {
        source.replacingOccurrences(of: "testId=\"route-library\"", with: "navigationSplit=\"\(width)\" testId=\"route-library\"")
    }

    private var twoListButtons: String {
        replacing("button press=openAdd", with: [
            "button press=openAdd aria-label=\"Sort\" testId=\"sort\"",
            "  image \"symbol:pencil\"",
            "button press=openAdd aria-label=\"Add Book\" testId=\"add-book\"",
        ], in: app(tabs: false))
    }

    /// The bar reads where AppKit put the separator once the run loop has delivered what moved it.
    private func settleBar(_ session: ExactSession) {
        waitFor("the bar's list separator is placed") { !session.presenter.toolbar.listSeparatorFitPending }
    }

    private func showBook(_ session: ExactSession, in window: NSWindow) throws {
        session.presenter.press(try node("row-a").id)
        window.layoutIfNeeded()
        settleBar(session)
    }

    private func setWidth(_ session: ExactSession, _ window: NSWindow, _ width: CGFloat) {
        window.setContentSize(NSSize(width: width, height: 500))
        window.layoutIfNeeded()
        settleBar(session)
    }

    /// Drags the list's divider `delta` points into the detail's pane, which widens the list on either side of it.
    private func widenList(_ session: ExactSession, _ columns: ExactSidebarController, by delta: CGFloat) throws {
        try dragDivider(columns, at: columns.listDivider, by: columns.splitView.userInterfaceLayoutDirection == .rightToLeft ? -delta : delta)
        settleBar(session)
    }

    /// `x` in the window, in points from the bar's leading edge.
    private func lead(_ x: CGFloat, in window: NSWindow) -> CGFloat {
        window.windowTitlebarLayoutDirection == .rightToLeft ? window.frame.width - x : x
    }

    /// The middle of each separator AppKit drew, in the window: found by its private class name, which only a test may read.
    private func drawnSeparators(in window: NSWindow) -> [CGFloat] {
        window.contentView?.superview?.layoutSubtreeIfNeeded()
        func walk(_ view: NSView) -> [CGFloat] {
            let frame = view.convert(view.bounds, to: nil)
            let own = !view.isHidden && frame.width > 0 && NSStringFromClass(type(of: view)).contains("SeparatorToolbarItem") ? [frame.midX] : []
            return own + view.subviews.flatMap(walk)
        }
        return window.contentView?.superview.map(walk) ?? []
    }

    /// The middle of the divider after arranged subview `index`, in the window, between the two views' facing edges.
    private func dividerMiddle(_ columns: ExactSidebarController, after index: Int) -> CGFloat? {
        let views = columns.splitView.arrangedSubviews
        guard views.indices.contains(index + 1) else { return nil }
        let before = views[index].convert(views[index].bounds, to: nil), after = views[index + 1].convert(views[index + 1].bounds, to: nil)
        guard before.width > 0, after.width > 0 else { return nil }
        return before.maxX <= after.minX ? (before.maxX + after.minX) / 2 : (after.maxX + before.minX) / 2
    }

    /// Every separator AppKit draws stands on a divider, and the list's is in the bar as `inBar` says, or either way for nil.
    private func assertSeparators(_ columns: ExactSidebarController, in window: NSWindow, inBar expected: Bool?,
                                  file: StaticString = #filePath, line: UInt = #line) throws {
        let ids = window.toolbar?.items.map(\.itemIdentifier.rawValue) ?? []
        let inBar = ids.contains(WindowToolbarHost.listSeparatorIdentifier.rawValue)
        if let expected { XCTAssertEqual(inBar, expected, "items \(ids)", file: file, line: line) }
        let list = try XCTUnwrap(dividerMiddle(columns, after: columns.listDivider), file: file, line: line)
        let sidebar = columns.listDivider == 1 && columns.sidebarItem?.isCollapsed == false ? dividerMiddle(columns, after: 0) : nil
        let dividers = [sidebar, inBar ? list : nil].compactMap { $0 }
        let drawn = drawnSeparators(in: window)
        for x in drawn {
            XCTAssertTrue(dividers.contains { abs($0 - x) <= 0.5 }, "a separator at x=\(x) off the dividers \(dividers), items \(ids)", file: file, line: line)
        }
        guard inBar else { return }
        XCTAssertTrue(drawn.contains { abs($0 - list) <= 0.5 }, "no separator on the list's divider at x=\(list), drawn \(drawn)", file: file, line: line)
        // Each item stands on its side of the divider.
        let host = columns.exactView.session.presenter.toolbar, divider = lead(list, in: window)
        let separator = try XCTUnwrap(window.toolbar?.items.firstIndex { $0.itemIdentifier == WindowToolbarHost.listSeparatorIdentifier }, file: file, line: line)
        // A clipped item's element leaves the window, and a navigational item leads the bar.
        for (item, element) in try XCTUnwrap(host.accessibilityElements, file: file, line: line) where !item.isNavigational && (element as? NSView)?.window === window {
            let frame = window.convertFromScreen(try XCTUnwrap(element as? NSAccessibilityProtocol, file: file, line: line).accessibilityFrame())
            let ends = [lead(frame.minX, in: window), lead(frame.maxX, in: window)].sorted()
            let before = try XCTUnwrap(window.toolbar?.items.firstIndex { $0 === item }, file: file, line: line) < separator
            XCTAssertTrue(before ? ends[1] <= divider + 0.5 : ends[0] >= divider - 0.5,
                          "\(item.label) at \(ends) on the wrong side of the divider at \(divider), items \(ids)", file: file, line: line)
        }
    }

    /// The toolbar items of the nodes `testIds` name, in the bar's order.
    private func barItems(_ session: ExactSession, _ testIds: [String]) throws -> [String] {
        let ids = try testIds.map { try XCTUnwrap(session.presenter.toolbar.items[try node($0).id], $0).itemIdentifier.rawValue }
        return (session.presenter.toolbar.toolbar?.items ?? []).map(\.itemIdentifier.rawValue).filter { ids.contains($0) || $0 == WindowToolbarHost.listSeparatorIdentifier.rawValue || $0 == NSToolbarItem.Identifier.space.rawValue }
    }

    /// Where the bar shows the button `testId` names, in points from its leading edge.
    private func barExtent(_ session: ExactSession, _ window: NSWindow, _ testId: String) throws -> ClosedRange<CGFloat> {
        let item = try XCTUnwrap(session.presenter.toolbar.items[try node(testId).id], testId)
        let element = try XCTUnwrap(session.presenter.toolbar.accessibilityElements?.first { $0.item === item }?.element as? NSAccessibilityProtocol, testId)
        let frame = window.convertFromScreen(element.accessibilityFrame())
        let ends = [lead(frame.minX, in: window), lead(frame.maxX, in: window)]
        return ends.min()! ... ends.max()!
    }

    /// The list's divider's middle, in points from the bar's leading edge.
    private func listLead(_ columns: ExactSidebarController, _ window: NSWindow) throws -> CGFloat {
        lead(try XCTUnwrap(dividerMiddle(columns, after: columns.listDivider)), in: window)
    }

    /// The issue's window: at the list's 200-point minimum the title alone
    /// reaches past the divider, so a space stands in for the separator;
    /// widened, the separator is back on its divider.
    func testANarrowedListTakesTheSeparatorOutAndWideningPutsItBack() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500))
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        let add = try node("add-book"), count = try node("count-a")
        XCTAssertEqual(columns.listColumnWidth, 320, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: true)

        setWidth(session, window, 521)
        XCTAssertEqual(columns.listColumnWidth, 200, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: false)
        XCTAssertEqual(try barItems(session, ["add-book", "notes-a", "count-a"]), [
            "exact.command.\(add.id)", NSToolbarItem.Identifier.space.rawValue, "exact.command.\(try node("notes-a").id)", "exact.command.\(count.id)",
        ])
        let header = session.presenter.toolbar.summary["header"] as? [String: Any]
        XCTAssertEqual((header?["beside"] as? [String: Any])?["separator"] as? Bool, false)
        XCTAssertEqual(session.presenter.toolbar.activate(count), true, "the detail's button still presses from the bar")

        setWidth(session, window, 900)
        XCTAssertEqual(columns.listColumnWidth, 320, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertFalse(window.toolbar?.items.contains { $0.itemIdentifier == .space } ?? true)
        #if DEBUG
        XCTAssertEqual(ShadowCheck.mismatches, [])
        #endif
    }

    /// Two buttons and the title overfill the 320-point column: the second
    /// moves just past the divider, the first stays over the list's column,
    /// and the separator stands between them. Dragged, the divider takes them
    /// back as it reaches each, wherever the drag started.
    func testTheListsLastButtonsMovePastTheDividerUntilTheSeparatorStandsOnIt() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: twoListButtons)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        let separator = WindowToolbarHost.listSeparatorIdentifier.rawValue, space = NSToolbarItem.Identifier.space.rawValue
        let sort = "exact.command.\(try node("sort").id)", add = "exact.command.\(try node("add-book").id)"
        let notes = "exact.command.\(try node("notes-a").id)", count = "exact.command.\(try node("count-a").id)"
        XCTAssertEqual(columns.listColumnWidth, 320, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["sort", "add-book", "notes-a", "count-a"]), [sort, separator, add, space, notes, count])
        let divider = try listLead(columns, window)
        XCTAssertLessThanOrEqual(try barExtent(session, window, "sort").upperBound, divider, "Sort stays over the list's column")
        let moved = try barExtent(session, window, "add-book")
        XCTAssertGreaterThan(moved.lowerBound, divider)
        XCTAssertLessThan(moved.lowerBound, divider + 10, "Add Book stands just past the divider")
        XCTAssertLessThan(moved.upperBound, try barExtent(session, window, "notes-a").lowerBound)

        try widenList(session, columns, by: 259)
        XCTAssertEqual(columns.listColumnWidth, 579, accuracy: 2)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["sort", "add-book", "notes-a", "count-a"]), [sort, add, separator, notes, count])

        // The bar is read after the drag has reached the separator, not before.
        try widenList(session, columns, by: -190)
        XCTAssertEqual(columns.listColumnWidth, 389, accuracy: 2)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["sort", "add-book", "notes-a", "count-a"]), [sort, add, separator, notes, count])
        XCTAssertLessThanOrEqual(try barExtent(session, window, "add-book").upperBound, try listLead(columns, window))

        try widenList(session, columns, by: -169)
        XCTAssertEqual(columns.listColumnWidth, 220, accuracy: 2)
        try assertSeparators(columns, in: window, inBar: false)

        try widenList(session, columns, by: 80)
        XCTAssertEqual(columns.listColumnWidth, 300, accuracy: 2)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["sort", "add-book", "notes-a", "count-a"]), [sort, separator, add, space, notes, count])

        try doubleClickDivider(columns, at: columns.listDivider)
        settleBar(session)
        XCTAssertEqual(columns.listColumnWidth, 320, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["sort", "add-book", "notes-a", "count-a"]), [sort, separator, add, space, notes, count])
    }

    /// With no item beside it the separator places nothing: it is never in the
    /// bar, and nothing is drawn off the divider at the list's minimum.
    func testASeparatorWithNoItemBesideItIsLeftOut() throws {
        let source = ["testId=\"add-book\"", "testId=\"search\"", "testId=`notes-", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) }
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        try assertSeparators(columns, in: window, inBar: false)
        setWidth(session, window, 521)
        XCTAssertEqual(columns.listColumnWidth, 200, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: false)
    }

    /// Only the detail's button borders the separator, and its place is read from that button's.
    func testTheSeparatorIsReadFromTheDetailsButtonAlone() throws {
        let source = ["testId=\"add-book\"", "testId=\"search\"", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) }
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        try assertSeparators(columns, in: window, inBar: true)
        setWidth(session, window, 521)
        try assertSeparators(columns, in: window, inBar: false)
        setWidth(session, window, 900)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// Back and Forward for a push inside the detail lead the bar, ahead of
    /// the title, which then reaches past a 320-point column alone: the
    /// separator is out until the divider reaches it, and is read again as
    /// what the bar holds changes.
    func testBackInTheDetailReadsTheSeparatorAgain() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500))
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        let separator = WindowToolbarHost.listSeparatorIdentifier.rawValue, space = NSToolbarItem.Identifier.space.rawValue
        let add = "exact.command.\(try node("add-book").id)"
        try assertSeparators(columns, in: window, inBar: true)
        session.presenter.press(try node("notes-a").id)
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)
        XCTAssertEqual(try barItems(session, ["add-book"]), [space, add])
        try widenList(session, columns, by: 100)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["add-book"]), [separator, add])
        session.presenter.navigation.goBack()
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["add-book"]), [add, separator])
        try widenList(session, columns, by: -100)
        try assertSeparators(columns, in: window, inBar: false)
    }

    /// Beside a sidebar the list's section begins at the sidebar's divider,
    /// and at the list's minimum the title fits there alone; collapsing the
    /// sidebar moves where the section begins, and the separator is read again.
    func testTheSidebarMovesWhereTheListsSeparatorIsRead() throws {
        let session = try boot(tabs: true, size: CGSize(width: 1100, height: 500))
        let (columns, window) = try composeUnified(session, width: 1100, sidebar: true)
        try showBook(session, in: window)
        let separator = WindowToolbarHost.listSeparatorIdentifier.rawValue, space = NSToolbarItem.Identifier.space.rawValue
        let add = "exact.command.\(try node("add-book").id)"
        XCTAssertEqual(columns.listColumnWidth, 320, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["add-book"]), [add, separator])

        setWidth(session, window, columns.sidebarWidth + 200 + 320 + 1)
        XCTAssertEqual(columns.listColumnWidth, 200, accuracy: 2)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["add-book"]), [separator, add, space])
        setWidth(session, window, 1100)
        XCTAssertEqual(columns.listColumnWidth, 320, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["add-book"]), [add, separator])

        // Collapsed, the window's buttons and the sidebar's lead the list's section.
        columns.sidebarItem?.isCollapsed = true
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["add-book"]), [separator, add, space])
        try widenList(session, columns, by: 100)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["add-book"]), [add, separator])
        columns.sidebarItem?.isCollapsed = false
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["add-book"]), [add, separator])
    }

    /// The window's chrome is part of what places the separator: with the title hidden, the list's button fits in 200 points.
    func testAHiddenTitleLetsTheSeparatorReachA200PointColumn() throws {
        let source = without("testId=\"search\"", in: app(tabs: false))
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        setWidth(session, window, 521)
        XCTAssertEqual(columns.listColumnWidth, 200, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: false)
        window.titleVisibility = .hidden
        XCTAssertTrue(session.presenter.toolbar.listSeparatorFitPending, "hiding the title asks for a fit")
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
        window.titleVisibility = .visible
        XCTAssertTrue(session.presenter.toolbar.listSeparatorFitPending, "showing the title asks for a fit")
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)
    }

    /// The detail's buttons overflow the bar, whose overflow button AppKit
    /// lists after the items: the separator is still read, and taken out at the
    /// list's minimum.
    func testTheSeparatorIsReadWhileTheBarOverflows() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: tools(8, in: app(tabs: false)))
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        try assertSeparators(columns, in: window, inBar: true)
        setWidth(session, window, 521)
        XCTAssertEqual(columns.listColumnWidth, 200, accuracy: 1)
        let toolbar = try XCTUnwrap(window.toolbar)
        XCTAssertLessThan(toolbar.visibleItems?.count ?? 0, toolbar.items.count, "the bar overflows")
        XCTAssertNotNil(session.presenter.toolbar.accessibilityElements)
        try assertSeparators(columns, in: window, inBar: false)
        setWidth(session, window, 900)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// The detail's buttons need more room than its pane, and AppKit would put
    /// the separator short of the divider, over the list: it is out until the
    /// divider moves back far enough for them.
    func testTheDetailsButtonsPushTheSeparatorOutShortOfTheDivider() throws {
        let source = split(579, in: tools(10, in: app(tabs: false)))
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        XCTAssertEqual(columns.listColumnWidth, 579, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: false)
        try widenList(session, columns, by: -190)
        XCTAssertEqual(columns.listColumnWidth, 389, accuracy: 2)
        try assertSeparators(columns, in: window, inBar: true)
        try widenList(session, columns, by: 190)
        try assertSeparators(columns, in: window, inBar: false)
    }

    /// The same with Tool 0 leading the bar, ahead of the title: the
    /// separator is read from Tool 1, which AppKit lays out against it.
    func testANavigationalDetailButtonIsNotTheSeparatorsNeighbour() throws {
        let source = split(579, in: tools(10, in: app(tabs: false), placement: "navigation"))
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        try assertSeparators(columns, in: window, inBar: false)
        try widenList(session, columns, by: -190)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// The items after the separator begin past a flexible space, which AppKit
    /// keeps at its least while they push the separator short of the divider.
    func testTheSeparatorIsReadPastAFlexibleSpace() throws {
        let source = split(579, in: ["testId=`notes-", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) })
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        try assertSeparators(columns, in: window, inBar: true)
        for index in 0 ..< 4 {
            let item = NSToolbarItem(itemIdentifier: .init("app.item.\(index)"))
            item.label = "App Item \(index)"
            item.title = "Application Item \(index)"
            session.presenter.toolbar.addAppItem(item)
        }
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)
        setWidth(session, window, 1300)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// The list's buttons the bar clips take no room: the separator is read
    /// from the last one shown, from a window opened at the list's minimum and
    /// from one narrowed to it.
    func testClippedListButtonsLeaveTheSeparatorReadFromTheShownOnes() throws {
        let buttons = [("sort", "Sort Books"), ("filter", "Filter Books"), ("add-book", "Add New Book")].flatMap {
            ["button press=openAdd testId=\"\($0.0)\"", "  text \"\($0.1)\""]
        }
        let source = without("testId=`count-", in: without("image \"symbol:add\"", in: replacing("button press=openAdd", with: buttons, in: app(tabs: false))))
        let session = try boot(tabs: false, size: CGSize(width: 521, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 521, sidebar: false)
        try showBook(session, in: window)
        XCTAssertEqual(columns.listColumnWidth, 200, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: false)
        setWidth(session, window, 900)
        try assertSeparators(columns, in: window, inBar: true)
        setWidth(session, window, 521)
        try assertSeparators(columns, in: window, inBar: false)
    }

    /// An open search field crowds the detail's buttons, and the separator is
    /// out while it is edited; once its editing ends, AppKit closes it and the
    /// separator is back.
    func testSearchingTakesTheSeparatorOutWhileTheFieldCrowdsTheDetail() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: split(579, in: tools(3, in: app(tabs: false))))
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        let field = try XCTUnwrap(session.presenter.toolbar.search.item?.searchField)
        XCTAssertTrue(field.isHiddenOrHasHiddenAncestor, "the search item is a button")
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertTrue(session.presenter.toolbar.search.focus())
        waitFor("the search field opens") { !field.isHiddenOrHasHiddenAncestor }
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)
        window.makeFirstResponder(nil)
        waitFor("the search field closes") { field.isHiddenOrHasHiddenAncestor }
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// The detail's readout shortens, and its pane has room for its items
    /// again: the separator is back. Every shown item's width is part of what
    /// the measurements were made of, and here the list has no buttons.
    func testAShorterDetailItemPutsTheSeparatorBack() throws {
        let readout = "text `${counted > 0 ? \"1\" : \"Exported every selected book to the shared library\"}` role=\"status\" testId=\"readout\""
        let count = "button press=count aria-label=\"Count\" aria-keyshortcuts=\"Meta+N\" testId=`count-${e.params.id}`"
        let source = split(579, in: replacing("testId=`count-", with: [readout, count],
                                             in: ["testId=`notes-", "testId=\"add-book\""].reduce(app(tabs: false)) { without($1, in: $0) }))
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        XCTAssertNotNil(session.presenter.toolbar.items[try node("readout").id], "the readout is the bar's")
        try assertSeparators(columns, in: window, inBar: false)
        session.presenter.press(try node("count-a").id)
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// A present while the fit lays the bar out composes the arrangement the
    /// fit has put in, not the one before it: three titled list buttons beside
    /// a detail with none, the window widened from the list's minimum and
    /// narrowed again a step at a time.
    func testAPresentDuringTheFitComposesTheFitsArrangement() throws {
        let buttons = (0 ..< 3).flatMap { ["button press=count aria-label=\"list\($0)\" testId=\"list\($0)\"", "  text \"Filter \($0)\""] }
        let source = split(579, in: replacing("testId=\"add-book\"", with: buttons,
                                             in: ["type=\"search\"", "testId=`count-", "testId=`notes-", "image \"symbol:add\""].reduce(app(tabs: false)) { without($1, in: $0) }))
        let session = try boot(tabs: false, size: CGSize(width: 521, height: 500), source: source)
        // Each step turns the run loop as a live resize does, without waiting for the bar.
        func turn(_ count: Int) {
            for _ in 0 ..< count {
                RunLoop.main.perform {}
                RunLoop.main.run(mode: .default, before: Date())
            }
        }
        let columns = compose(ExactView(session: session), width: 521, sidebar: false)
        let window = try XCTUnwrap(self.window)
        window.toolbarStyle = .unified
        window.layoutIfNeeded()
        turn(30)
        session.presenter.press(try node("row-a").id)
        window.layoutIfNeeded()
        turn(30)
        for width in Array(stride(from: 520, through: 1200, by: 16)) + Array(stride(from: 1247, through: 527, by: -27)) {
            window.setContentSize(NSSize(width: width, height: 500))
            window.contentView?.superview?.layoutSubtreeIfNeeded()
            turn(10)
        }
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: nil)
        #if DEBUG
        XCTAssertEqual(ShadowCheck.mismatches, [])
        #endif
    }

    /// An item the app added widens and narrows: the bar is read again each time.
    func testAnAppItemThatChangesItsWidthIsReadAgain() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: split(579, in: without("type=\"search\"", in: app(tabs: false))))
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        let button = NSButton(title: "OK", target: nil, action: nil)
        button.sizeToFit()
        let item = NSToolbarItem(itemIdentifier: .init("app.state"))
        item.label = "State"
        item.view = button
        session.presenter.toolbar.addAppItem(item)
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
        let host = session.presenter.toolbar
        button.title = "Deliver the selected books to the local library now"
        button.sizeToFit()
        XCTAssertTrue(host.listSeparatorFitPending, "the view's new width asks for a fit")
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)
        button.title = "OK"
        button.sizeToFit()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
        let titled = NSToolbarItem(itemIdentifier: .init("app.titled"))
        titled.label = "Titled"
        titled.title = "Go"
        host.addAppItem(titled)
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
        titled.title = "Deliver the selected books"
        XCTAssertTrue(host.listSeparatorFitPending, "the item's new title asks for a fit")
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: nil)
    }

    /// A list button placed in the navigation area leads the bar wherever it
    /// was declared: the list's other buttons are still laid out against the
    /// separator, and the last moves past the divider.
    func testANavigationalListButtonLeavesTheOthersBesideTheSeparator() throws {
        let buttons = [("sort", ""), ("add-book", ""), ("home", " toolbarPlacement=\"navigation\"")].flatMap {
            ["button press=count aria-label=\"\($0.0)\" testId=\"\($0.0)\"\($0.1)", "  image \"symbol:pencil\""]
        }
        let source = split(350, in: replacing("testId=\"add-book\"", with: buttons,
                                             in: ["type=\"search\"", "image \"symbol:add\""].reduce(app(tabs: false)) { without($1, in: $0) }))
        let session = try boot(tabs: false, size: CGSize(width: 1100, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 1100, sidebar: false)
        try showBook(session, in: window)
        XCTAssertEqual(columns.listColumnWidth, 350, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: true)
        let separator = WindowToolbarHost.listSeparatorIdentifier.rawValue, space = NSToolbarItem.Identifier.space.rawValue
        let id = { (testId: String) in "exact.command.\(try self.node(testId).id)" }
        XCTAssertEqual(try barItems(session, ["sort", "add-book", "notes-a", "count-a"]),
                       [try id("sort"), separator, try id("add-book"), space, try id("notes-a"), try id("count-a")])
    }

    /// A fit of a bar that has not changed moves none of its items, though
    /// AppKit settles the padding of the items beside the space over later turns.
    func testAFitOfAnUnchangedBarMovesNothing() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: split(579, in: tools(10, in: app(tabs: false))))
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        try assertSeparators(columns, in: window, inBar: false)
        var moves = 0
        let center = NotificationCenter.default
        let added = center.addObserver(forName: NSToolbar.willAddItemNotification, object: window.toolbar, queue: nil) { _ in moves += 1 }
        let removed = center.addObserver(forName: NSToolbar.didRemoveItemNotification, object: window.toolbar, queue: nil) { _ in moves += 1 }
        defer { [added, removed].forEach(center.removeObserver) }
        // AppKit settles the padding of the items beside the space within these turns: their widths go from 44 and 40 to 40 and 36 (macOS 27).
        for _ in 0 ..< 4 {
            waitForMainQueue("AppKit settles the padding beside the space")
            session.presenter.toolbar.fitListSeparator()
            settleBar(session)
        }
        XCTAssertEqual(moves, 0)
        try assertSeparators(columns, in: window, inBar: false)
    }

    /// The search field is open from the start, with room for it beside the
    /// separator. Edited, it takes the separator's room; once its editing
    /// ends, the separator is back.
    func testAnOpenSearchFieldGivesTheSeparatorBackOnceItsEditingEnds() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: split(579, in: app(tabs: false)))
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        let field = try XCTUnwrap(session.presenter.toolbar.search.item?.searchField)
        XCTAssertFalse(field.isHiddenOrHasHiddenAncestor, "the search field is open")
        try assertSeparators(columns, in: window, inBar: true)
        let item = try XCTUnwrap(session.presenter.toolbar.search.item)
        XCTAssertLessThan(field.frame.width, item.preferredWidthForSearchField)
        XCTAssertTrue(session.presenter.toolbar.search.focus())
        waitFor("the search field opens to its preferred width") { field.currentEditor() != nil && field.frame.width >= item.preferredWidthForSearchField }
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)
        window.makeFirstResponder(nil)
        waitFor("the search field's search ends") { field.currentEditor() == nil && field.frame.width < item.preferredWidthForSearchField }
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// The search field alone follows the separator, past a flexible space,
    /// beside a list with no buttons: the separator keeps the field over the
    /// detail's pane. Opened wide, the field leaves the separator room that
    /// no frame reads, and the title, unread, might push it; once the field
    /// fills the pane the separator is read on its divider, and it stays
    /// there as the window widens again.
    func testASearchFieldAloneAfterTheSeparatorKeepsItOverTheDetail() throws {
        let source = split(579, in: ["testId=\"add-book\"", "testId=`notes-", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) })
        let session = try boot(tabs: false, size: CGSize(width: 1400, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 1400, sidebar: false)
        try showBook(session, in: window)
        XCTAssertEqual(columns.listColumnWidth, 579, accuracy: 1)
        let field = try XCTUnwrap(session.presenter.toolbar.search.item?.searchField)
        try assertSeparators(columns, in: window, inBar: nil)
        setWidth(session, window, 900)
        XCTAssertFalse(field.isHiddenOrHasHiddenAncestor, "the search field is open")
        try assertSeparators(columns, in: window, inBar: true)
        setWidth(session, window, 1400)
        try assertSeparators(columns, in: window, inBar: true)
        setWidth(session, window, 900)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// An app's group gains parts: the bar is read again, and the detail's
    /// items that now need more than the pane take the separator out.
    func testAnAppGroupThatGainsPartsIsReadAgain() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: split(579, in: without("type=\"search\"", in: app(tabs: false))))
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        func part(_ index: Int) -> NSToolbarItem {
            let item = NSToolbarItem(itemIdentifier: .init("app.part.\(index)"))
            item.label = "Part \(index)"
            item.image = NSImage(systemSymbolName: "pencil", accessibilityDescription: nil)
            return item
        }
        let group = NSToolbarItemGroup(itemIdentifier: .init("app.group"))
        group.label = "Parts"
        group.subitems = [part(0)]
        let host = session.presenter.toolbar
        host.addAppItem(group)
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
        group.subitems = (0 ..< 8).map(part)
        XCTAssertTrue(host.listSeparatorFitPending, "the group's new parts ask for a fit")
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)
        group.subitems = [part(0)]
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// The list's heading moves ahead of its button, which so stops leading
    /// the bar: the separator is composed again, and the button moves past the
    /// divider of a 280-point column, where the title alone fits.
    func testAButtonThatStopsLeadingTheBarCanMovePastTheDivider() throws {
        let heading = "text \"Library\" role=\"heading\" aria-level=1 flex=1"
        let source = split(280, in: replacing("type=\"search\"", with: ["if counted == 0", "  \(heading) testId=\"heading-after\""],
                                             in: replacing("testId=\"title-library\"", with: ["if counted > 0", "  \(heading) testId=\"heading-before\""], in: app(tabs: false))))
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        XCTAssertEqual(columns.listColumnWidth, 280, accuracy: 1)
        let add = try XCTUnwrap(session.presenter.toolbar.items[try node("add-book").id])
        XCTAssertTrue(add.isNavigational, "Add Book before the heading leads the bar")
        try assertSeparators(columns, in: window, inBar: false)
        session.presenter.press(try node("count-a").id)
        window.layoutIfNeeded()
        settleBar(session)
        XCTAssertFalse(add.isNavigational)
        try assertSeparators(columns, in: window, inBar: true)
        let separator = WindowToolbarHost.listSeparatorIdentifier.rawValue, space = NSToolbarItem.Identifier.space.rawValue
        XCTAssertEqual(try barItems(session, ["add-book", "notes-a"]), [separator, add.itemIdentifier.rawValue, space, "exact.command.\(try node("notes-a").id)"])
    }

    /// An app's item that is hidden takes no room and says nothing of where
    /// the separator stands: the item after it is read.
    func testAHiddenAppItemIsPassedOver() throws {
        guard #available(macOS 15, *) else { throw XCTSkip("NSToolbarItem.isHidden is macOS 15's") }
        let source = ["type=\"search\"", "testId=`notes-", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) }
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        let host = session.presenter.toolbar
        let items = (0 ..< 2).map { index in
            let item = NSToolbarItem(itemIdentifier: .init("app.button.\(index)"))
            item.label = "Button \(index)"
            item.image = NSImage(systemSymbolName: "pencil", accessibilityDescription: nil)
            host.addAppItem(item)
            return item
        }
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
        items[0].isHidden = true
        XCTAssertTrue(host.listSeparatorFitPending, "hiding the item asks for a fit")
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// An app's item after the separator moves to lead the bar, ahead of the
    /// title, which then pushes the separator past a 320-point column's
    /// divider: the bar is composed and read again.
    func testAnAppItemThatMovesToLeadTheBarIsComposedAgain() throws {
        let source = ["type=\"search\"", "testId=`notes-", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) }
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        let item = NSToolbarItem(itemIdentifier: .init("app.leading"))
        item.label = "Leading"
        item.image = NSImage(systemSymbolName: "pencil", accessibilityDescription: nil)
        session.presenter.toolbar.addAppItem(item)
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
        item.isNavigational = true
        waitForMainQueue("the bar is composed again")
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: nil)
    }

    /// A reading off the divider rules that placement out at that divider and width, however it rounds.
    func testAReadingOffTheDividerRulesItsPlacementOut() {
        let divider: CGFloat = 300.3, width: CGFloat = 1200
        var separator = ListSeparator(composed: [WindowToolbarHost.listSeparatorIdentifier], run: 0 ..< 0, spaced: false)
        XCTAssertEqual(separator.placement(divider: divider, width: width), 0)
        separator.record(.short(lead: (divider - ListSeparator.tolerance).nextDown), kept: 0, divider: divider, width: width)
        XCTAssertNil(separator.placement(divider: divider, width: width))
    }

    /// Every item after the separator clipped rules its placement out until the
    /// detail's pane or the window is wider. A separator no item reads is tried
    /// again once the items after it fill the pane, and stands on the divider once
    /// the items before it are found to fit there.
    func testACrowdedOrUnreadPlacementIsTriedAgainOnceItCanBeRead() {
        let divider: CGFloat = 320.5
        var crowded = ListSeparator(composed: [WindowToolbarHost.listSeparatorIdentifier, .init("detail")], run: 0 ..< 0, spaced: true)
        crowded.record(.crowded, kept: 0, divider: divider, width: 619)
        XCTAssertNil(crowded.placement(divider: divider, width: 619))
        XCTAssertNil(crowded.placement(divider: divider + 40, width: 619))
        XCTAssertEqual(crowded.placement(divider: divider - 40, width: 619), 0, "a wider detail pane retries crowded")
        XCTAssertEqual(crowded.placement(divider: 569.5, width: 890), 0, "a wider window retries crowded even at the same detail pane")
        XCTAssertEqual(crowded.placement(divider: divider, width: 1200), 0)
        // A failed accessibility reread rules out its placement at `(divider, width)` until either moves.
        var unreadable = ListSeparator(composed: [.init("a"), .init("b"), WindowToolbarHost.listSeparatorIdentifier], run: 0 ..< 2, spaced: false)
        unreadable.recordUnreadable(kept: 2, divider: 319.5, width: 640)
        XCTAssertEqual(unreadable.placement(divider: 319.5, width: 640), 1)
        unreadable.recordUnreadable(kept: 1, divider: 319.5, width: 640)
        unreadable.recordUnreadable(kept: 0, divider: 319.5, width: 640)
        XCTAssertNil(unreadable.placement(divider: 319.5, width: 640))
        XCTAssertEqual(unreadable.placement(divider: 320.5, width: 640), 2, "moving the divider retries unreadable placements")
        XCTAssertEqual(unreadable.placement(divider: 319.5, width: 641), 2, "resizing the window retries unreadable placements")
        var unread = ListSeparator(composed: [WindowToolbarHost.listSeparatorIdentifier, .flexibleSpace, .init("detail")], run: 0 ..< 0, spaced: false)
        // The items after it begin 700 points along, so they take 500 of a 1,200-point bar.
        XCTAssertFalse(unread.record(.unread(after: 700), kept: 0, divider: divider, width: 1200))
        XCTAssertNil(unread.placement(divider: divider, width: 1200))
        XCTAssertNil(unread.placement(divider: divider + 40, width: 1200), "a wider column leaves the title unread")
        XCTAssertEqual(unread.placement(divider: divider, width: 820), 0, "the items after it fill the pane")
        XCTAssertTrue(unread.record(.on, kept: 0, divider: divider, width: 820))
        XCTAssertEqual(unread.placement(divider: divider, width: 1200), 0, "the items before it fit")
        XCTAssertTrue(unread.record(.unread(after: 700), kept: 0, divider: divider, width: 1200))
        XCTAssertNil(unread.placement(divider: divider - 20, width: 1200), "nor are they found to fit before a narrower column")

        // A retried unread placement that reads a smaller room replaces the stale bound and
        // retries once the divider reaches the recorded `after` lead, without retrying below it.
        var retried = ListSeparator(composed: [WindowToolbarHost.listSeparatorIdentifier, .flexibleSpace, .init("search")], run: 0 ..< 0, spaced: false)
        XCTAssertFalse(retried.record(.unread(after: 1054.5), kept: 0, divider: 320.5, width: 1400, visibleAfter: [.init("search")]))
        XCTAssertNil(retried.placement(divider: 400.5, width: 1400), "dragging the divider below `after` in a wide window does not retry")
        XCTAssertEqual(retried.placement(divider: 200.5, width: 521), 0, "narrowing into the recorded room retries")
        XCTAssertFalse(retried.record(.unread(after: 256.5), kept: 0, divider: 200.5, width: 521, visibleAfter: [.init("search")]))
        XCTAssertNil(retried.placement(divider: 200.5, width: 521))
        XCTAssertEqual(retried.placement(divider: 320.5, width: 641), 0, "widening the divider past the compressed `after` retries")
        XCTAssertTrue(retried.record(.on, kept: 0, divider: 320.5, width: 641))

        // Overflow pruning invalidates room bounds only when a visible item after the separator leaves the bar.
        let t0 = NSToolbarItem.Identifier("tool-0"), t1 = NSToolbarItem.Identifier("tool-1")
        var pruned = ListSeparator(composed: [WindowToolbarHost.listSeparatorIdentifier, t0, t1], run: 0 ..< 0, spaced: true)
        XCTAssertFalse(pruned.record(.short(lead: 442.5), kept: 0, divider: 579.5, width: 900, visibleAfter: [t0, t1]))
        XCTAssertNil(pruned.placement(divider: 579.5, width: 900))
        pruned.pruneVisible([t0, t1, .init("extra")])
        XCTAssertNil(pruned.placement(divider: 579.5, width: 900), "a superset keeps the room bound")
        pruned.pruneVisible([t0])
        XCTAssertEqual(pruned.placement(divider: 337.5, width: 658), 0, "an item entering overflow invalidates the room bound")

        // Neither `.short` nor `.on` with `recordFits: false` caches `fits`, so a later `.unread` does not accept a stray separator.
        var noFits = ListSeparator(composed: [WindowToolbarHost.listSeparatorIdentifier, .flexibleSpace, .init("search")], run: 0 ..< 0, spaced: false)
        XCTAssertFalse(noFits.record(.short(lead: 256.5), kept: 0, divider: 320.5, width: 641, visibleAfter: [.init("search")]))
        XCTAssertFalse(noFits.fits(kept: 0, divider: 320.5), "`.short` never caches `fits`")
        XCTAssertFalse(noFits.record(.unread(after: 1054.5), kept: 0, divider: 320.5, width: 1400, visibleAfter: [.init("search")]))
        var overflowOn = ListSeparator(composed: [WindowToolbarHost.listSeparatorIdentifier, .flexibleSpace, .init("detail")], run: 0 ..< 0, spaced: false)
        XCTAssertTrue(overflowOn.record(.on, kept: 0, divider: 256.5, width: 780, visibleAfter: [.init("detail")], recordFits: false))
        XCTAssertFalse(overflowOn.fits(kept: 0, divider: 256.5), "`.on` with overflowed leading items never caches `fits`")
        XCTAssertFalse(overflowOn.record(.unread(after: 800), kept: 0, divider: 256.5, width: 1400, visibleAfter: [.init("detail")]))
    }

    /// Narrowing a search-only split whose separator was unread replaces the
    /// stale unread bound instead of trapping, and widening the divider past
    /// the compressed search field restores the separator.
    func testNarrowingAndWideningASearchOnlySplitRestoresTheSeparator() throws {
        let base = ["testId=\"add-book\"", "testId=`notes-", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) }
        do {
            let session = try boot(tabs: false, size: CGSize(width: 1100, height: 500), source: split(200, in: base))
            let (columns, window) = try composeUnified(session, width: 1100, sidebar: false)
            try showBook(session, in: window)
            setWidth(session, window, 545)
            try assertSeparators(columns, in: window, inBar: false)
            window.close(); self.window = nil; session.destroy()
        }
        do {
            let session = try boot(tabs: false, size: CGSize(width: 1400, height: 500), source: base)
            let (columns, window) = try composeUnified(session, width: 1400, sidebar: false)
            try showBook(session, in: window)
            setWidth(session, window, 521)
            XCTAssertEqual(columns.listColumnWidth, 200, accuracy: 1)
            try assertSeparators(columns, in: window, inBar: false)
            setWidth(session, window, 641)
            XCTAssertEqual(columns.listColumnWidth, 320, accuracy: 1)
            try assertSeparators(columns, in: window, inBar: true)
            window.close(); self.window = nil; session.destroy()
        }
        do {
            let session = try boot(tabs: false, size: CGSize(width: 521, height: 500), source: base)
            let (columns, window) = try composeUnified(session, width: 521, sidebar: false)
            try showBook(session, in: window)
            XCTAssertEqual(columns.listColumnWidth, 200, accuracy: 1)
            try assertSeparators(columns, in: window, inBar: false)
            setWidth(session, window, 641)
            XCTAssertEqual(columns.listColumnWidth, 320, accuracy: 1)
            try assertSeparators(columns, in: window, inBar: true)
        }
    }

    /// On a reread turn, when Round 1 rules out the old arrangement and Round 2
    /// applies a new one whose accessibility children lag by a turn, the new
    /// arrangement gets its own reread turn instead of dropping the separator.
    func testARereadThatAppliesANewPlacementGivesItATurnToBeRead() throws {
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: twoListButtons)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        try widenList(session, columns, by: 259)
        let host = session.presenter.toolbar
        XCTAssertEqual(host.listSeparator?.kept, 2)
        // Narrow the list column back to 320 while keeping `kept = 2` installed, as before a reread turn.
        host.listSeparatorFitPending = true
        columns.splitView.setPosition(320, ofDividerAt: columns.listDivider)
        window.contentView?.superview?.layoutSubtreeIfNeeded()
        waitForMainQueue("AppKit updates accessibility children at 320")
        host.listSeparatorFitPending = false
        host.listSeparator?.basis = nil
        var reads = 0
        let shouldReread = host.placeListSeparator(rereading: true) { window in
            reads += 1
            // Round 1 reads `kept = 2` off the divider; after Round 2 mutates to `kept = 1`, simulate a 1-turn AX lag.
            return reads == 1 ? host.itemExtents(in: window) : nil
        }
        XCTAssertEqual(reads, 2)
        XCTAssertTrue(shouldReread, "a newly applied arrangement asks for its own reread turn")
        XCTAssertEqual(host.listSeparator?.kept, 1, "the separator stays in place for that turn")
        // On that reread turn, AppKit's accessibility children match and `kept = 1` settles on the divider.
        waitForMainQueue("AppKit updates accessibility children for kept = 1")
        XCTAssertFalse(host.placeListSeparator(rereading: true))
        try assertSeparators(columns, in: window, inBar: true)
        let separator = WindowToolbarHost.listSeparatorIdentifier.rawValue, space = NSToolbarItem.Identifier.space.rawValue
        XCTAssertEqual(try barItems(session, ["sort", "add-book", "notes-a", "count-a"]), [
            "exact.command.\(try node("sort").id)", separator, "exact.command.\(try node("add-book").id)", space,
            "exact.command.\(try node("notes-a").id)", "exact.command.\(try node("count-a").id)",
        ])
    }

    /// A list header's tab group followed by a flexible space keeps the
    /// separator on the divider and stays over the list, even with no detail
    /// buttons; narrowing past the group takes the separator out and widening
    /// puts both back.
    func testAListHeadersTabGroupStaysOverTheListBesideTheSeparator() throws {
        let tabs = [
            "row role=\"tablist\" aria-label=\"Filter\" testId=\"filter-tabs\"",
            "  button role=\"tab\" aria-selected=(counted == 0) press=count testId=\"tab-all\"",
            "    text \"All\"",
            "  button role=\"tab\" aria-selected=(counted > 0) press=count testId=\"tab-unread\"",
            "    text \"Unread\"",
        ]
        let source = split(579, in: replacing("testId=\"add-book\"", with: tabs,
                                             in: ["type=\"search\"", "testId=`notes-", "testId=`count-", "image \"symbol:add\""].reduce(app(tabs: false)) { without($1, in: $0) }))
        let session = try boot(tabs: false, size: CGSize(width: 1400, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 1400, sidebar: false)
        try showBook(session, in: window)
        XCTAssertEqual(columns.listColumnWidth, 579, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: true)
        let group = try XCTUnwrap(session.presenter.toolbar.segments.item)
        func groupExtent() throws -> ClosedRange<CGFloat> {
            let element = try XCTUnwrap(session.presenter.toolbar.accessibilityElements?.first { $0.item === group }?.element as? NSAccessibilityProtocol)
            let frame = window.convertFromScreen(element.accessibilityFrame())
            let ends = [lead(frame.minX, in: window), lead(frame.maxX, in: window)]
            return ends.min()! ... ends.max()!
        }
        XCTAssertLessThanOrEqual(try groupExtent().upperBound, try listLead(columns, window), "the tab group stays over the list")

        setWidth(session, window, 521)
        XCTAssertEqual(columns.listColumnWidth, 200, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: false)

        setWidth(session, window, 1400)
        XCTAssertEqual(columns.listColumnWidth, 579, accuracy: 1)
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertLessThanOrEqual(try groupExtent().upperBound, try listLead(columns, window))
    }

    /// An `NSSearchToolbarItem` added through `ExactToolbar.add` has a nil
    /// `view`: opening its search field refits the separator, and ending
    /// editing puts the separator back.
    func testAnAppSearchItemRefitsTheSeparatorWhenItOpensAndCloses() throws {
        let source = split(579, in: tools(3, in: without("type=\"search\"", in: app(tabs: false))))
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        let item = NSSearchToolbarItem(itemIdentifier: .init("app.search"))
        session.presenter.toolbar.addAppItem(item)
        window.layoutIfNeeded()
        settleBar(session)
        XCTAssertTrue(item.searchField.isHiddenOrHasHiddenAncestor, "the app search item starts as a button")
        try assertSeparators(columns, in: window, inBar: true)
        item.beginSearchInteraction()
        waitFor("the app search field opens") { !item.searchField.isHiddenOrHasHiddenAncestor }
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)
        window.makeFirstResponder(nil)
        waitFor("the app search field closes") { item.searchField.isHiddenOrHasHiddenAncestor }
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// In display modes that show labels (`.iconAndLabel` and `.labelOnly`),
    /// changing an item's `label` or the bar's `displayMode` refits the separator.
    func testChangingADisplayedLabelRefitsTheSeparator() throws {
        let source = split(579, in: without("type=\"search\"", in: app(tabs: false)))
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        let toolbar = try XCTUnwrap(window.toolbar), host = session.presenter.toolbar
        let item = NSToolbarItem(itemIdentifier: .init("app.labeled"))
        item.label = "Go"
        item.image = NSImage(systemSymbolName: "pencil", accessibilityDescription: nil)
        host.addAppItem(item)
        toolbar.displayMode = .iconAndLabel
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)

        item.label = "Deliver the selected books to the local library"
        XCTAssertTrue(host.listSeparatorFitPending, "changing a displayed label asks for a fit")
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)

        // Switching back to `.iconOnly` hides labels and restores the separator without changing `item.label`.
        toolbar.displayMode = .iconOnly
        XCTAssertTrue(host.listSeparatorFitPending, "changing displayMode asks for a fit")
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)

        // Showing labels again takes the separator back out until the label shortens.
        toolbar.displayMode = .iconAndLabel
        XCTAssertTrue(host.listSeparatorFitPending)
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)
        item.label = "Go"
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// When detail buttons enter the overflow menu, cached room requirements
    /// measured before they overflowed are invalidated so a fitting separator
    /// returns with both list buttons before it.
    func testOverflowingDetailButtonsRestoreAFittingSeparator() throws {
        let source = split(579, in: tools(10, in: without("type=\"search\"", in: twoListButtons)))
        let session = try boot(tabs: false, size: CGSize(width: 1400, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 1400, sidebar: false)
        try showBook(session, in: window)
        try assertSeparators(columns, in: window, inBar: true)

        setWidth(session, window, 900)
        try assertSeparators(columns, in: window, inBar: false)

        setWidth(session, window, 658)
        let toolbar = try XCTUnwrap(window.toolbar)
        XCTAssertLessThan(toolbar.visibleItems?.count ?? 0, toolbar.items.count, "detail buttons entered overflow")
        try assertSeparators(columns, in: window, inBar: true)
        XCTAssertEqual(try barItems(session, ["sort", "add-book"]), [
            "exact.command.\(try node("sort").id)", "exact.command.\(try node("add-book").id)",
            WindowToolbarHost.listSeparatorIdentifier.rawValue,
        ])

        setWidth(session, window, 900)
        try assertSeparators(columns, in: window, inBar: false)
        setWidth(session, window, 1400)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// Updating the detail heading in a crowded 8-list-button split at 640 pt
    /// settles without oscillating, and a failed accessibility reread retains
    /// its failed placement across turns until the divider, width, or basis changes.
    func testATitleChangeAndFailedRereadDoNotOscillate() throws {
        do {
            let listButtons = (0 ..< 8).flatMap { index in
                ["button press=count aria-label=\"List \(index)\" testId=\"list-\(index)\"", "  image \"symbol:pencil\""]
            }
            let base = without("type=\"search\"", in: without("image \"symbol:add\"", in: replacing("button press=openAdd", with: listButtons, in: app(tabs: false))))
            let source = split(450, in: base.replacingOccurrences(of: "text `About ${e.params.id}`", with: "text `About ${e.params.id} ${counted > 0 ? \"Updated Heading\" : \"\"}`"))
            let session = try boot(tabs: false, size: CGSize(width: 1400, height: 500), source: source)
            let (columns, window) = try composeUnified(session, width: 1400, sidebar: false)
            try showBook(session, in: window)
            setWidth(session, window, 640)
            var removals = 0
            let obs = NotificationCenter.default.addObserver(forName: NSToolbar.didRemoveItemNotification, object: window.toolbar, queue: nil) { _ in removals += 1 }
            defer { NotificationCenter.default.removeObserver(obs) }
            session.presenter.press(try node("count-a").id)
            window.layoutIfNeeded()
            settleBar(session)
            let rtl = window.windowTitlebarLayoutDirection == .rightToLeft
            // In RTL `applyOrder` re-inserts the whole list section on each placement step (`9 + 8 + ... + 1 = 45`).
            XCTAssertLessThanOrEqual(removals, rtl ? 50 : 10, "toolbar settled without oscillating")
            try assertSeparators(columns, in: window, inBar: nil)
            let afterSettle = removals
            session.presenter.toolbar.fitListSeparator()
            settleBar(session)
            XCTAssertEqual(removals, afterSettle, "a follow-up fit moves nothing")
            window.close(); self.window = nil; session.destroy()
        }
        do {
            let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: twoListButtons)
            let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
            try showBook(session, in: window)
            let host = session.presenter.toolbar
            var removals = 0
            let obs = NotificationCenter.default.addObserver(forName: NSToolbar.didRemoveItemNotification, object: window.toolbar, queue: nil) { _ in removals += 1 }
            defer { NotificationCenter.default.removeObserver(obs) }
            // Simulate accessibility failing whenever the separator is installed (`kept != nil`), while succeeding for `.space` (`kept == nil`).
            let unreadWhenKept: (NSWindow) -> [NSToolbarItem.Identifier: ClosedRange<CGFloat>]? = { w in
                host.listSeparator?.kept == nil ? host.itemExtents(in: w) : nil
            }
            host.listSeparator?.basis = nil
            // Each candidate placement (2, 1, 0) gets at most one reread, then stays ruled out at this `(divider, width)`.
            for _ in 0 ..< 12 {
                if host.placeListSeparator(rereading: false, readExtents: unreadWhenKept) {
                    XCTAssertFalse(host.placeListSeparator(rereading: true, readExtents: unreadWhenKept))
                }
            }
            XCTAssertNil(host.listSeparator?.kept)
            let settledRemovals = removals
            let rtl = window.windowTitlebarLayoutDirection == .rightToLeft
            XCTAssertLessThanOrEqual(settledRemovals, rtl ? 12 : 4)
            XCTAssertFalse(host.placeListSeparator(rereading: false, readExtents: unreadWhenKept))
            XCTAssertEqual(removals, settledRemovals, "no placement is retried once unreadable at this divider and width")
            // Widening the window clears the unreadable set and restores the separator.
            setWidth(session, window, 1100)
            try assertSeparators(columns, in: window, inBar: true)
        }
    }

    /// Adding a long alternate label in `possibleLabels` widens the item when
    /// labels are displayed, and refits the separator.
    func testChangingPossibleLabelsRefitsTheSeparator() throws {
        let source = split(579, in: without("type=\"search\"", in: app(tabs: false)))
        let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
        try showBook(session, in: window)
        let toolbar = try XCTUnwrap(window.toolbar), host = session.presenter.toolbar
        let item = NSToolbarItem(itemIdentifier: .init("app.possible"))
        item.label = "Go"
        item.image = NSImage(systemSymbolName: "pencil", accessibilityDescription: nil)
        host.addAppItem(item)
        toolbar.displayMode = .iconAndLabel
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)

        item.possibleLabels = ["Go", "Deliver the selected books to the local library"]
        XCTAssertTrue(host.listSeparatorFitPending, "changing possibleLabels asks for a fit")
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)

        toolbar.displayMode = .iconOnly
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)

        toolbar.displayMode = .iconAndLabel
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: false)

        item.possibleLabels = ["Go"]
        XCTAssertTrue(host.listSeparatorFitPending)
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// When a low-priority detail item directly after the separator enters
    /// overflow while the following item stays visible against the separator,
    /// the separator is read from that visible neighbor and stays on its divider.
    func testALowPriorityOverflowedDetailItemLeavesTheSeparatorOnItsDivider() throws {
        let source = split(300, in: ["type=\"search\"", "testId=`notes-", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) })
        let session = try boot(tabs: false, size: CGSize(width: 1100, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 1100, sidebar: false)
        try showBook(session, in: window)
        let host = session.presenter.toolbar
        let low = NSToolbarItem(itemIdentifier: .init("app.low"))
        low.label = "Low"
        low.title = "Very Wide Low Priority Detail Action"
        low.visibilityPriority = .low
        host.addAppItem(low)
        let edit = NSToolbarItem(itemIdentifier: .init("app.edit"))
        edit.label = "Edit"
        edit.title = "Edit"
        edit.visibilityPriority = .high
        host.addAppItem(edit)
        for index in 0 ..< 6 {
            let extra = NSToolbarItem(itemIdentifier: .init("app.extra.\(index)"))
            extra.label = "Extra \(index)"
            extra.title = "Action Item \(index)"
            extra.visibilityPriority = .high
            host.addAppItem(extra)
        }
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)

        setWidth(session, window, 950)
        let visible = Set((window.toolbar?.visibleItems ?? []).map(\.itemIdentifier))
        XCTAssertFalse(visible.contains(low.itemIdentifier), "low-priority item overflowed")
        XCTAssertTrue(visible.contains(edit.itemIdentifier), "Edit stayed visible directly after the separator")
        try assertSeparators(columns, in: window, inBar: true)

        setWidth(session, window, 1100)
        try assertSeparators(columns, in: window, inBar: true)
    }

    /// When the only overflowed item is a custom-view item with no overflow menu
    /// entry (`menuFormRepresentation = nil` or an empty menu item, so AppKit omits
    /// its overflow indicator), `accessibilityElements` still pairs every visible
    /// item, syncs `testId`, and keeps a fitting separator on its divider.
    func testAnOverflowedCustomViewWithoutMenuEntryKeepsAccessibilityAndSeparator() throws {
        let spaces: Set<NSToolbarItem.Identifier> = [.space, .flexibleSpace, .sidebarTrackingSeparator, WindowToolbarHost.listSeparatorIdentifier]
        for menuForm: NSMenuItem? in [nil, NSMenuItem(title: "", action: nil, keyEquivalent: "")] {
            let source = split(300, in: without("type=\"search\"", in: tools(4, in: app(tabs: false))))
            let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
            let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
            try showBook(session, in: window)
            let host = session.presenter.toolbar
            let button = NSButton(title: "Custom Status Indicator", target: nil, action: nil)
            button.sizeToFit()
            let custom = NSToolbarItem(itemIdentifier: .init("app.custom"))
            custom.view = button
            custom.menuFormRepresentation = menuForm
            custom.visibilityPriority = .low
            host.addAppItem(custom)
            window.layoutIfNeeded()
            settleBar(session)
            try assertSeparators(columns, in: window, inBar: true)

            setWidth(session, window, 660)
            let toolbar = try XCTUnwrap(window.toolbar)
            let visible = toolbar.visibleItems ?? []
            let overflowed = toolbar.items.filter { !spaces.contains($0.itemIdentifier) && $0.isShownInBar && !visible.contains($0) }
            XCTAssertEqual(overflowed.map(\.itemIdentifier), [custom.itemIdentifier], "only the custom-view item overflowed")
            let children = host.accessibilityRoot?.accessibilityChildren() ?? []
            XCTAssertFalse(children.last is NSPopUpButtonCell, "AppKit omitted the overflow indicator")
            let elements = try XCTUnwrap(host.accessibilityElements)
            let tool0 = try XCTUnwrap(host.items[try node("tool-0").id])
            let tool0Element = try XCTUnwrap(elements.first { $0.item === tool0 }?.element as? NSAccessibilityProtocol)
            XCTAssertEqual(tool0Element.accessibilityIdentifier(), "tool-0", "visible buttons keep synced testId")
            try assertSeparators(columns, in: window, inBar: true)
            window.close(); self.window = nil; session.destroy()
        }
    }

    /// A clipped item before the separator bounds only `past` (never detail room),
    /// and a clipped item after the separator retries when the window widens even
    /// while the detail pane stays at its 320-point minimum (`521 -> 890`).
    func testWideningFrom521To890RestoresTheSeparatorAfterBeforeAndAfterClips() throws {
        do {
            let listReadout = "text \"Currently showing all library collections here\" role=\"status\" testId=\"list-readout\""
            let base = ["type=\"search\"", "testId=`notes-", "testId=`count-", "image \"symbol:add\""].reduce(app(tabs: false)) { without($1, in: $0) }
            let source = split(579, in: replacing("button press=openAdd", with: [listReadout], in: base))
            let session = try boot(tabs: false, size: CGSize(width: 521, height: 500), source: source)
            let (columns, window) = try composeUnified(session, width: 521, sidebar: false)
            try showBook(session, in: window)
            let item = try XCTUnwrap(session.presenter.toolbar.items[try node("list-readout").id])
            XCTAssertGreaterThan(item.view?.frame.width ?? 0, 200)
            try assertSeparators(columns, in: window, inBar: false)
            setWidth(session, window, 890)
            XCTAssertEqual(columns.listColumnWidth, 569, accuracy: 2)
            try assertSeparators(columns, in: window, inBar: true)
            window.close(); self.window = nil; session.destroy()
        }
        do {
            let detailReadout = "text \"Ready to export selected library items now\" role=\"status\" testId=\"detail-readout\""
            let base = ["type=\"search\"", "testId=\"add-book\"", "testId=`notes-", "image \"symbol:delete\""].reduce(app(tabs: false)) { without($1, in: $0) }
            let source = split(579, in: replacing("testId=`count-", with: [detailReadout], in: base))
            let session = try boot(tabs: false, size: CGSize(width: 521, height: 500), source: source)
            let (columns, window) = try composeUnified(session, width: 521, sidebar: false)
            try showBook(session, in: window)
            let item = try XCTUnwrap(session.presenter.toolbar.items[try node("detail-readout").id])
            XCTAssertGreaterThan(item.view?.frame.width ?? 0, 220)
            XCTAssertLessThan(item.view?.frame.width ?? 999, 310)
            try assertSeparators(columns, in: window, inBar: false)
            setWidth(session, window, 890)
            XCTAssertEqual(columns.listColumnWidth, 569, accuracy: 2)
            try assertSeparators(columns, in: window, inBar: true)
        }
    }

    /// A `.flexibleSpace` or `.space` dropped from `toolbar.visibleItems` takes
    /// 0 points, not `ListSeparator.spaceWidth` (8 pt): a separator standing 4–8 pt
    /// past its divider is classified as `.past`, never `.on` or `.short`.
    func testClippedSpacesDoNotCountAsSpaceWidth() throws {
        for splitWidth in [248, 252] {
            let source = split(splitWidth, in: ["testId=\"add-book\"", "type=\"search\"", "testId=`notes-", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) })
            let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
            let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
            try showBook(session, in: window)
            let host = session.presenter.toolbar
            host.addAppItem(NSToolbarItem(itemIdentifier: .flexibleSpace))
            for index in 0 ..< 8 {
                let item = NSToolbarItem(itemIdentifier: .init("app.clip.\(index)"))
                item.label = "App \(index)"
                item.title = "Action \(index)"
                item.visibilityPriority = .high
                host.addAppItem(item)
            }
            window.layoutIfNeeded()
            settleBar(session)
            for width: CGFloat in [700, 704, 708] {
                setWidth(session, window, width)
                try assertSeparators(columns, in: window, inBar: false)
            }
            XCTAssertNil(host.listSeparator?.measured[0].fits, "clipped flexible space never caches fits")
            XCTAssertGreaterThan(host.listSeparator?.measured[0].past ?? 0, CGFloat(splitWidth) + ListSeparator.tolerance,
                                 "separator past divider is classified as `.past`, not `.short`")
            setWidth(session, window, 1400)
            try assertSeparators(columns, in: window, inBar: false)
            window.close(); self.window = nil; session.destroy()
        }
    }

    /// Neither `.short`, nor an `.on` reading while a navigational/leading item is
    /// overflowed, nor a clipped separator records `measured[kept].fits`: widening
    /// afterward never accepts a stray separator off its divider.
    func testFalseFitsIsNeverCachedFromOverflowOrClippedSeparator() throws {
        // Case 1a: pushed detail route puts `historyItem` (`isNavigational = true`) in the bar;
        // at width 780 with `.flexibleSpace` and 8 high-priority app buttons, AppKit overflows
        // `historyItem`, shifting the title left; widening to 1400 brings it back and must not
        // accept the stray separator at 351.5.
        for splitWidth in [256, 320] {
            let source = split(splitWidth, in: ["testId=\"add-book\"", "type=\"search\"", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) })
            let session = try boot(tabs: false, size: CGSize(width: 780, height: 500), source: source)
            let (columns, window) = try composeUnified(session, width: 780, sidebar: false)
            try showBook(session, in: window)
            session.presenter.press(try node("notes-a").id)
            window.layoutIfNeeded()
            settleBar(session)
            let host = session.presenter.toolbar
            host.addAppItem(NSToolbarItem(itemIdentifier: .flexibleSpace))
            for index in 0 ..< 8 {
                let item = NSToolbarItem(itemIdentifier: .init("app.nav.\(index)"))
                item.label = "Nav \(index)"
                item.title = "Action \(index)"
                item.visibilityPriority = .high
                host.addAppItem(item)
            }
            window.layoutIfNeeded()
            settleBar(session)
            XCTAssertFalse((window.toolbar?.visibleItems ?? []).contains { $0.itemIdentifier == WindowToolbarHost.historyIdentifier },
                           "historyItem overflowed at width 780")
            XCTAssertNil(host.listSeparator?.measured[0].fits, "overflowed historyItem must not cache fits")
            try assertSeparators(columns, in: window, inBar: nil)
            setWidth(session, window, 1400)
            try assertSeparators(columns, in: window, inBar: false)
            window.close(); self.window = nil; session.destroy()
        }

        // Case 1b: pushed detail route at `navigationSplit="320"` with search + 1 app button while
        // searching at width 641 overflows `historyItem` and reads `.short`; widening to 1400
        // while still searching must not accept a stray separator at 351.5.
        do {
            let source = split(320, in: ["testId=\"add-book\"", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) })
            let session = try boot(tabs: false, size: CGSize(width: 1400, height: 500), source: source)
            let (columns, window) = try composeUnified(session, width: 1400, sidebar: false)
            try showBook(session, in: window)
            session.presenter.press(try node("notes-a").id)
            window.layoutIfNeeded()
            settleBar(session)
            let host = session.presenter.toolbar
            let extra = NSToolbarItem(itemIdentifier: .init("app.nav.one"))
            extra.label = "Extra"
            extra.image = NSImage(systemSymbolName: "pencil", accessibilityDescription: nil)
            host.addAppItem(extra)
            window.layoutIfNeeded()
            settleBar(session)
            let field = try XCTUnwrap(host.search.item?.searchField)
            XCTAssertTrue(host.search.focus())
            waitFor("search field opens") { !field.isHiddenOrHasHiddenAncestor }
            settleBar(session)
            setWidth(session, window, 641)
            XCTAssertNil(host.listSeparator?.measured[0].fits, "`.short` must not cache fits")
            try assertSeparators(columns, in: window, inBar: false)
            setWidth(session, window, 1400)
            try assertSeparators(columns, in: window, inBar: false)
            window.makeFirstResponder(nil)
            window.close(); self.window = nil; session.destroy()
        }

        // Case 2: an expanded search field at width 521 drops the separator itself from
        // `toolbar.visibleItems`; widening to 1400 while still searching must not accept a
        // stray separator at 256.5 off the 200.5 divider.
        for preferredWidth: CGFloat in [304, 350] {
            let source = split(200, in: ["testId=\"add-book\"", "testId=`notes-", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) })
            let session = try boot(tabs: false, size: CGSize(width: 1400, height: 500), source: source)
            let (columns, window) = try composeUnified(session, width: 1400, sidebar: false)
            try showBook(session, in: window)
            let host = session.presenter.toolbar
            let searchItem = try XCTUnwrap(host.search.item)
            searchItem.preferredWidthForSearchField = preferredWidth
            window.layoutIfNeeded()
            settleBar(session)
            XCTAssertTrue(host.search.focus())
            waitFor("header search field opens") { !searchItem.searchField.isHiddenOrHasHiddenAncestor }
            settleBar(session)
            setWidth(session, window, 521)
            XCTAssertNil(host.listSeparator?.measured[0].fits, "clipped separator must not cache fits")
            try assertSeparators(columns, in: window, inBar: false)
            setWidth(session, window, 1400)
            try assertSeparators(columns, in: window, inBar: false)
            window.makeFirstResponder(nil)
            window.close(); self.window = nil; session.destroy()
        }
    }

    /// Hiding and re-showing the toolbar neither mutates its order nor marks
    /// placements unreadable, and re-showing refits the separator without resizing.
    func testHidingAndShowingTheToolbarPreservesAndRefitsTheSeparator() throws {
        // Without list buttons (`run.count == 0`): hiding and showing keeps the separator.
        do {
            let source = ["testId=\"add-book\"", "type=\"search\""].reduce(app(tabs: false)) { without($1, in: $0) }
            let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
            let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
            try showBook(session, in: window)
            let toolbar = try XCTUnwrap(window.toolbar), host = session.presenter.toolbar
            try assertSeparators(columns, in: window, inBar: true)

            toolbar.isVisible = false
            waitForMainQueue("toolbar hides")
            settleBar(session)
            waitForMainQueue("no reread marks hidden toolbar unreadable")
            settleBar(session)
            XCTAssertNil(host.listSeparator?.unreadable, "hiding the toolbar does not mark placements unreadable")
            XCTAssertTrue(host.order.contains(WindowToolbarHost.listSeparatorIdentifier), "hiding the toolbar does not remove the separator")

            toolbar.isVisible = true
            XCTAssertTrue(host.listSeparatorFitPending, "showing the toolbar schedules a fit")
            settleBar(session)
            try assertSeparators(columns, in: window, inBar: true)
            window.close(); self.window = nil; session.destroy()
        }

        // With a list button (`run.count == 1`): hiding and showing keeps the button before the separator,
        // and resizing while hidden is refit on reveal.
        do {
            let source = without("type=\"search\"", in: app(tabs: false))
            let session = try boot(tabs: false, size: CGSize(width: 900, height: 500), source: source)
            let (columns, window) = try composeUnified(session, width: 900, sidebar: false)
            try showBook(session, in: window)
            let toolbar = try XCTUnwrap(window.toolbar), host = session.presenter.toolbar
            try assertSeparators(columns, in: window, inBar: true)
            XCTAssertEqual(host.listSeparator?.kept, 1)

            toolbar.isVisible = false
            waitForMainQueue("toolbar hides")
            settleBar(session)
            waitForMainQueue("hidden toolbar stays untouched")
            settleBar(session)
            XCTAssertNil(host.listSeparator?.unreadable)
            XCTAssertEqual(host.listSeparator?.kept, 1)

            toolbar.isVisible = true
            XCTAssertTrue(host.listSeparatorFitPending, "showing the toolbar schedules a fit")
            settleBar(session)
            try assertSeparators(columns, in: window, inBar: true)
            XCTAssertEqual(host.listSeparator?.kept, 1, "Add Book stays before the separator after reveal")

            // Resizing to 521 while hidden, then revealing, removes the separator; widening back while hidden, then revealing, restores it.
            toolbar.isVisible = false
            waitForMainQueue("toolbar hides before narrow")
            setWidth(session, window, 521)
            toolbar.isVisible = true
            settleBar(session)
            try assertSeparators(columns, in: window, inBar: false)

            toolbar.isVisible = false
            waitForMainQueue("toolbar hides before widen")
            setWidth(session, window, 900)
            toolbar.isVisible = true
            settleBar(session)
            try assertSeparators(columns, in: window, inBar: true)
            XCTAssertEqual(host.listSeparator?.kept, 1)
        }
    }

    /// Changing an app-added item's `visibilityPriority` changes which items
    /// overflow and refits the separator so it never stands off its divider.
    func testChangingVisibilityPriorityRefitsTheSeparator() throws {
        let source = split(300, in: ["type=\"search\"", "testId=`notes-", "testId=`count-"].reduce(app(tabs: false)) { without($1, in: $0) })
        let session = try boot(tabs: false, size: CGSize(width: 950, height: 500), source: source)
        let (columns, window) = try composeUnified(session, width: 950, sidebar: false)
        try showBook(session, in: window)
        let host = session.presenter.toolbar
        let low = NSToolbarItem(itemIdentifier: .init("app.prio.low"))
        low.label = "Low"
        low.title = "Very Wide Low Priority Detail Action"
        low.visibilityPriority = .low
        host.addAppItem(low)
        let edit = NSToolbarItem(itemIdentifier: .init("app.prio.edit"))
        edit.label = "Edit"
        edit.title = "Edit"
        edit.visibilityPriority = .high
        host.addAppItem(edit)
        for index in 0 ..< 6 {
            let extra = NSToolbarItem(itemIdentifier: .init("app.prio.extra.\(index)"))
            extra.label = "Extra \(index)"
            extra.title = "Action Item \(index)"
            extra.visibilityPriority = .high
            host.addAppItem(extra)
        }
        window.layoutIfNeeded()
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)

        low.visibilityPriority = .high
        XCTAssertTrue(host.listSeparatorFitPending, "changing visibilityPriority schedules a fit")
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: nil)

        low.visibilityPriority = .low
        XCTAssertTrue(host.listSeparatorFitPending)
        settleBar(session)
        try assertSeparators(columns, in: window, inBar: true)
    }
}
#endif
