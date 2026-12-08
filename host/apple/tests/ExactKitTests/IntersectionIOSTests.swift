import XCTest
@testable import ExactCore
@testable import ExactKit
@testable import ExactNavigation
#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
@testable import ExactGroupedLists
#endif

#if os(macOS) || os(iOS)
class IntersectionFixture: XCTestCase {
    func plan() throws -> Data {
        #if os(macOS)
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let source = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../../scripts/fixtures/intersect.contract").standardizedFileURL
        let out = dir.appendingPathComponent("app.plan")
        let compiler = Process()
        compiler.executableURL = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_CONTRACT"]))
        compiler.arguments = ["build", source.path, "-o", out.path]
        try compiler.run(); compiler.waitUntilExit()
        XCTAssertEqual(compiler.terminationStatus, 0)
        return try Data(contentsOf: out)
        #else
        return try Data(contentsOf: URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_INTERSECT_PLAN"])))
        #endif
    }
    func exercise() throws {
        #if os(macOS)
        _ = NSApplication.shared
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 400), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        #else
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 400))
        defer { window.isHidden = true }
        #endif
        let session = ExactApp.shared.makeSession(label: "intersect")
        defer { session.destroy() }
        #if os(macOS)
        window.contentView = session.presenter.viewport
        #else
        session.presenter.viewport.frame = window.bounds
        window.addSubview(session.presenter.viewport)
        window.makeKeyAndVisible()
        #endif
        XCTAssertNil(session.boot(plan: try plan(), size: CGSize(width: 400, height: 400)).error)
        func facts(_ name: String) -> String { session.presenter.views.values.first { $0.props["testId"] == name }?.props["text"] ?? "" }
        func until(_ value: String, _ name: String = "facts") {
            let end = Date().addingTimeInterval(20)
            while facts(name) != value, Date() < end {
                RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
            }
            XCTAssertEqual(facts(name), value)
        }
        func scroll(_ top: CGFloat, _ name: String = "port") throws {
            let root = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == name })
            #if os(macOS)
            let scroll = try XCTUnwrap(root.scroll)
            scroll.contentView.scroll(to: CGPoint(x: 0, y: top))
            scroll.reflectScrolledClipView(scroll.contentView)
            root.clipScrolled()
            #else
            let scroll = try XCTUnwrap(root.scrollView)
            scroll.setContentOffset(CGPoint(x: 0, y: top), animated: false)
            root.scrollViewDidScroll(scroll)
            #endif
        }
        let end = Date().addingTimeInterval(20)
        func initialFacts() -> String { session.presenter.views.values.first { $0.props["testId"] == "initial-facts" }?.props["text"] ?? "" }
        while initialFacts() == "0:false:0", Date() < end {
            RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
        }
        XCTAssertEqual(initialFacts(), "1:true:1", "initial observation follows authored scrollTop")
        until("1:false:0")
        try scroll(60)
        until("2:true:0.6")
        try scroll(211)
        until("3:false:0")
        // No scroll handler is declared: geometry reports alone must wake delivery.
        try scroll(60)
        until("4:true:0.6")
        until("1:true:1", "sticky-facts")
        try scroll(201, "sticky-port")
        until("2:false:0", "sticky-facts")
        try scroll(60, "sticky-port")
        until("3:true:1", "sticky-facts")
    }
}
#if os(macOS)
final class IntersectionMacTests: IntersectionFixture {
    func testMountAndNativeScrollWithoutScrollHandler() throws { try exercise() }
}
#else
final class IntersectionIOSTests: IntersectionFixture {
    func testMountAndNativeScrollWithoutScrollHandler() throws { try exercise() }

    func testPushedPageScrollDeliversLeaveAndEnterWithoutLoadingAnOffscreenMarker() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "a pushed route requires UIKit containment") }
        let session = ExactApp.shared.makeSession(label: "intersect-route")
        defer { session.destroy() }
        let host = UIViewController(), window = UIWindow(windowScene: scene)
        window.frame = window.screen.bounds; window.rootViewController = host; window.makeKeyAndVisible()
        defer { window.isHidden = true }
        let view = ExactView(session: session)
        host.view.addSubview(view)
        XCTAssertNil(session.boot(plan: try fixturePlan("INTERSECT_ROUTE"), size: window.bounds.size).error)
        view.frame = host.view.bounds; view.layoutIfNeeded()
        let p = session.presenter
        func node(_ name: String) throws -> NodeView {
            try XCTUnwrap(p.views.values.first { $0.props["testId"] == name })
        }
        func facts(_ name: String) -> String { p.views.values.first { $0.props["testId"] == name }?.props["text"] ?? "" }
        waitFor("home appears") { p.navigationHost.activeRoute != nil && !p.navigationHost.inTransition }
        p.press(try node("open").id)
        waitFor("the pushed page appears") { p.navigationHost.activeRoute?.pushed == true && !p.navigationHost.inTransition }
        let route = try XCTUnwrap(p.navigationHost.activeRoute)
        let scroll = try XCTUnwrap(route.contentViewport, "the route's native page scrolls")
        waitFor("initial observations") { facts("route-facts") == "1:true" && facts("marker-facts") == "1:false" }
        scroll.setContentOffset(CGPoint(x: 0, y: 500), animated: false)
        waitFor("scrolling alone leaves the target") { facts("route-facts") == "2:false" }
        XCTAssertEqual(facts("marker-facts"), "1:false")
        scroll.setContentOffset(.zero, animated: false)
        waitFor("scrolling alone reenters the target") { facts("route-facts") == "3:true" }
        XCTAssertEqual(facts("marker-facts"), "1:false")
        scroll.setContentOffset(CGPoint(x: 0, y: 1500), animated: false)
        waitFor("the paging marker enters once") { facts("marker-facts") == "2:true" }
        scroll.setContentOffset(.zero, animated: false)
        waitFor("the paging marker leaves once") { facts("marker-facts") == "3:false" }
        p.press(try node("open-list").id)
        waitFor("the virtual list appears") { facts("list-facts") == "true:false" && !p.navigationHost.inTransition }
        let list = try XCTUnwrap(try node("virtual-list").scrollView)
        list.setContentOffset(CGPoint(x: 0, y: 250), animated: false)
        waitFor("a preloaded list row enters as the first leaves") { facts("list-facts") == "false:true" }
        list.setContentOffset(.zero, animated: false)
        waitFor("list rows return to their initial visibility") { facts("list-facts") == "true:false" }
    }

    func testUnrelatedScrollerCoalescesInMailboxWhileAnotherScrollerHasIntersectHandler() throws {
        let session = ExactApp.shared.makeSession(label: "intersect-scoped-mailbox")
        defer { session.destroy() }
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 400))
        defer { window.isHidden = true }
        let p = session.presenter
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        window.makeKeyAndVisible()
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view", "style": [:]],
            ["op": "create", "id": 2, "kind": "view", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 3, "kind": "view", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 4, "kind": "view", "handlers": ["intersect"], "style": [:]],
            ["op": "create", "id": 5, "kind": "view", "style": [:]],
            ["op": "children", "id": 1, "ids": [2, 3]],
            ["op": "children", "id": 2, "ids": [4]],
            ["op": "children", "id": 3, "ids": [5]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 400.0],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 200.0, "h": 400.0],
            ["op": "frame", "id": 3, "x": 200.0, "y": 0.0, "w": 200.0, "h": 400.0],
            ["op": "frame", "id": 4, "x": 0.0, "y": 0.0, "w": 200.0, "h": 800.0],
            ["op": "frame", "id": 5, "x": 0.0, "y": 0.0, "w": 200.0, "h": 800.0],
        ]))
        XCTAssertTrue(p.intersectionsMove(in: 2), "scroller containing an intersect target observes")
        XCTAssertFalse(p.intersectionsMove(in: 3), "sibling scroller without intersect targets stays coalesced")
        XCTAssertTrue(p.intersectionsMove(in: nil), "page scroll still observes while any intersect target exists")

        Owner.shared.sync {
            Owner.shared.callMain {
                let postsBefore = Owner.shared.postedJobsForTests
                for step in 1...60 {
                    p.onScrolled?(3, 0, Double(step))
                }
                XCTAssertEqual(Owner.shared.postedJobsForTests, postsBefore, "unrelated scroller wakes no owner job")
                XCTAssertEqual(Owner.shared.pendingScrollsForTests, 1, "unrelated scroller offsets coalesce in one mailbox slot")

                p.onScrolled?(2, 0, 10)
                XCTAssertEqual(Owner.shared.postedJobsForTests, postsBefore + 1, "scroller containing an intersect target posts immediately")
            }
        }
        Owner.shared.sync {}

        // Reparenting the intersect target invalidates ScrollMembership and transfers observation.
        p.apply(wireBatch([
            ["op": "children", "id": 2, "ids": []],
            ["op": "children", "id": 3, "ids": [4, 5]],
        ]))
        XCTAssertFalse(p.intersectionsMove(in: 2))
        XCTAssertTrue(p.intersectionsMove(in: 3))

        // Destroying the intersect target restores coalescing for every scroller and page scroll.
        p.apply(wireBatch([
            ["op": "children", "id": 3, "ids": [5]],
            ["op": "destroy", "id": 4],
        ]))
        XCTAssertFalse(p.intersectionsMove(in: 3))
        XCTAssertFalse(p.intersectionsMove(in: nil))
    }

    func testGroupedListObservesIntersectionsWhenRowIsHomeOrInDetachedCell() throws {
        ExactGroupedLists.install()
        let otherRows = Array(30..<65)
        let model = GroupedListModel(style: "inset-grouped", sections: [
            .init(view: 2, header: nil, footer: nil, rows: [.init(view: 10, custom: true, pressable: true)]),
            .init(view: 3, header: nil, footer: nil, rows: otherRows.map { .init(view: UInt32($0), title: "Other") }),
        ])
        let p = Presenter()
        let groupedHost = try XCTUnwrap(p.groupedLists as? GroupedListHost)
        groupedHost.model = { $0 == 1 ? model : nil }
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 480))
        let controller = UIViewController()
        window.rootViewController = controller
        window.makeKeyAndVisible()
        defer { p.reset(); window.isHidden = true }
        controller.view.addSubview(p.viewport)
        p.viewport.frame = window.bounds

        var ops: [[String: Any]] = [
            ["op": "create", "id": 100, "kind": "view"],
            ["op": "create", "id": 1, "kind": "list", "props": ["listStyle": "inset-grouped"], "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 101, "kind": "view", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 102, "kind": "view"],
            ["op": "create", "id": 2, "kind": "view", "props": ["semanticTag": "section"]],
            ["op": "create", "id": 3, "kind": "view", "props": ["semanticTag": "section"]],
            ["op": "create", "id": 4, "kind": "view"],
            ["op": "create", "id": 5, "kind": "view"],
            ["op": "create", "id": 10, "kind": "button", "handlers": ["press"]],
            ["op": "create", "id": 11, "kind": "view", "handlers": ["intersect"]],
        ]
        ops += otherRows.map { ["op": "create", "id": $0, "kind": "button", "handlers": ["press"]] }
        ops += [
            ["op": "children", "id": 100, "ids": [1, 101]],
            ["op": "children", "id": 101, "ids": [102]],
            ["op": "children", "id": 1, "ids": [2, 3]],
            ["op": "children", "id": 2, "ids": [4]],
            ["op": "children", "id": 3, "ids": [5]],
            ["op": "children", "id": 4, "ids": [10]],
            ["op": "children", "id": 5, "ids": otherRows],
            ["op": "children", "id": 10, "ids": [11]],
            ["op": "roots", "ids": [100]],
            ["op": "frame", "id": 100, "x": 0.0, "y": 0.0, "w": 400.0, "h": 480.0],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 150.0],
            ["op": "frame", "id": 10, "x": 0.0, "y": 0.0, "w": 350.0, "h": 55.0],
            ["op": "frame", "id": 11, "x": 0.0, "y": 0.0, "w": 350.0, "h": 20.0],
            ["op": "frame", "id": 101, "x": 0.0, "y": 200.0, "w": 400.0, "h": 200.0],
            ["op": "frame", "id": 102, "x": 0.0, "y": 0.0, "w": 400.0, "h": 600.0],
        ]
        p.apply(wireBatch(ops))
        let group = try XCTUnwrap(groupedHost.lists[1])
        group.collection.layoutIfNeeded()
        let row = try XCTUnwrap(p.views[10])
        let sentinel = try XCTUnwrap(p.views[11])

        // 1. Carried into a visible cell inside the collection view.
        XCTAssertNotNil(group.carried[10])
        XCTAssertTrue(p.intersectionsMove(in: 1), "grouped list observes while intersect descendant is in a visible cell")
        XCTAssertFalse(p.intersectionsMove(in: 101), "unrelated sibling scroller stays coalesced")

        // 2. Scrolled off-screen: sendHome moves the row under the hidden authored scroll view.
        group.collection.contentOffset.y = group.collection.contentSize.height - group.collection.bounds.height
        group.collection.layoutIfNeeded()
        XCTAssertNil(group.carried[10])
        XCTAssertFalse(sentinel.isDescendant(of: group.collection))
        XCTAssertTrue(p.intersectionsMove(in: 1), "grouped list still observes after sendHome moves an off-screen intersect row home")
        XCTAssertFalse(p.intersectionsMove(in: 101))

        // 3. Carried into a detached cell before UIKit attaches it to the collection view.
        let detached = GroupedCell()
        group.collectionView(group.collection, willDisplay: detached, forItemAt: IndexPath(item: 0, section: 0))
        XCTAssertNil(detached.superview)
        XCTAssertTrue(row.superview === detached.contentView)
        XCTAssertNotNil(group.carried[10])
        XCTAssertFalse(sentinel.isDescendant(of: group.collection))
        XCTAssertTrue(p.intersectionsMove(in: 1), "grouped list observes while row is carried in a detached cell")
        XCTAssertFalse(p.intersectionsMove(in: 101))

        group.sendHome(row)
        XCTAssertTrue(p.intersectionsMove(in: 1))
    }
}
#endif
#endif
