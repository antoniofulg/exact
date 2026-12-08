#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

/// Regression tests for `prepareRoutes` re-entrancy validation, retired stack sweep cleanup,
/// 41-change finite `hidesBackButton` convergence, split-detail/list-root projection carry,
/// `BackActionWriteTracker` `.prior` clear preservation, and `HostedItemView` edge updates.
final class NavigationRouteHatchConvergenceIOSTests: XCTestCase {
    private var window: UIWindow?
    private var session: ExactSession?

    override func tearDown() {
        endCurrentSession()
        UIView.setAnimationsEnabled(true)
        super.tearDown()
    }

    private func endCurrentSession() {
        session?.destroy()
        session = nil
        window?.isHidden = true
        window?.rootViewController = nil
        window?.windowScene = nil
        window = nil
    }

    private func until(_ what: String, _ seconds: Double = 8, file: StaticString = #filePath, line: UInt = #line, _ done: () -> Bool) {
        let deadline = Date().addingTimeInterval(seconds)
        while !done(), Date() < deadline { RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.01)) }
        XCTAssertTrue(done(), what, file: file, line: line)
    }

    private func node(_ testId: String) -> NodeView? {
        session?.presenter.views.values.first { $0.props["testId"] == testId }
    }

    private func boot(_ fixture: String, in scene: UIWindowScene, frame: CGRect, horizontal: UIUserInterfaceSizeClass? = nil,
                      natives: (any NativeModuleHosting)? = nil) throws -> ExactSession {
        let plan = try fixturePlan(fixture)
        let previousMake = NativeModuleLink.make
        defer { NativeModuleLink.make = previousMake }
        if let natives { NativeModuleLink.make = { natives } }
        let session = ExactApp.shared.makeSession(label: fixture)
        self.session = session
        let view = ExactView(session: session)
        let host = UIViewController()
        let window = UIWindow(windowScene: scene)
        window.frame = frame
        if let horizontal { window.traitOverrides.horizontalSizeClass = horizontal }
        window.rootViewController = host
        window.makeKeyAndVisible()
        host.view.addSubview(view)
        self.window = window
        XCTAssertNil(session.boot(plan: plan, size: window.bounds.size).error)
        view.frame = host.view.bounds
        view.layoutIfNeeded()
        if session.firstDrawMs == nil { session.firstDrawMs = ExactEnv.wall() }
        return session
    }

    private func pushNavBackDetail(in scene: UIWindowScene, natives: RouteHatchBackStub) throws -> (ExactSession, NavigationHost, UINavigationController, RouteController) {
        let session = try boot("NAV_BACK_GUARD", in: scene, frame: CGRect(x: 0, y: 0, width: 393, height: 852), natives: natives)
        let host = session.presenter.navigationHost
        let tabs = try XCTUnwrap(host.tabController)
        session.presenter.press(try XCTUnwrap(node("tab-sessions")).id)
        until("sessions tab selected") { tabs.selectedIndex == 1 && host.primaryNavigation != nil }
        let nav = try XCTUnwrap(tabs.selectedViewController as? UINavigationController)
        session.presenter.press(try XCTUnwrap(node("open-detail")).id)
        until("detail pushed") { nav.stackRoutes.count == 2 && nav.transitionCoordinator == nil && !host.transitioning }
        let detail = try XCTUnwrap(nav.stackRoutes.last as? RouteController)
        return (session, host, nav, detail)
    }

    func testTitleObserverRemovingPredecessorNeverDeliversStaleBackHatch() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        var snapshots: [(count: Int, pushed: Bool, hasExactBack: Bool)] = []
        let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
        let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
        stub.onRoute = { event, controller, _ in
            guard event == .changed, let vc = controller as? RouteController, vc === detail else { return }
            snapshots.append((
                nav.viewControllers.count,
                vc.pushed,
                vc.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
            ))
        }
        // Trigger a normal header retitle on detail while root is initially beneath it.
        detail.projectedSource = nil
        detail.projectedFaces = nil
        detail.navigationItem.title = "BeforeRetitle"
        var removedPredecessor = false
        let obs = detail.navigationItem.observe(\.title, options: [.new]) { _, _ in
            guard !removedPredecessor else { return }
            removedPredecessor = true
            nav.setViewControllers([detail], animated: false)
        }
        host.prepareRoutes([root, detail], in: nav)
        obs.invalidate()
        stub.onRoute = nil

        XCTAssertTrue(removedPredecessor, "title observer must fire during retitle")
        XCTAssertFalse(snapshots.isEmpty, "detail must receive a .changed hatch after reconciliation")
        for snap in snapshots {
            XCTAssertFalse(snap.count == 1 && (snap.pushed || snap.hasExactBack),
                           "no .changed hatch may observe stale pushed/backAction on a single-route stack (\(snap))")
        }
        let last = try XCTUnwrap(snapshots.last)
        XCTAssertEqual(last.count, 1)
        XCTAssertFalse(last.pushed)
        XCTAssertFalse(last.hasExactBack)
        _ = session
    }

    func testFiniteFortyOneChangeHidesBackObserverConvergesConsistentBackBeforeHatch() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        var hatchSnapshots: [(canGoBack: Bool?, hides: Bool, hasAction: Bool, defers: Int)] = []
        stub.onRoute = { event, controller, _ in
            guard event == .changed, let vc = controller as? RouteController,
                  vc.node.props["testId"] == "route-detail" else { return }
            hatchSnapshots.append((
                vc.projectedSource?.canGoBack,
                vc.navigationItem.hidesBackButton,
                vc.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID,
                vc.hidesBackDeferCount
            ))
        }
        let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
        let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
        let backNode = try XCTUnwrap(node("back-detail"))
        session.presenter.apply(wireBatch([
            ["op": "props", "id": Int(backNode.id), "set": ["disabled": "true"], "clear": []],
        ]))
        detail.navigationItem.hidesBackButton = false
        hatchSnapshots.removeAll()
        detail.projectedSource = nil
        detail.projectedHidesBack = nil
        var changes = 0
        let obs = detail.navigationItem.observe(\.hidesBackButton, options: []) { _, _ in
            guard changes < 41 else { return }
            changes += 1
            let setDisabled = (changes % 2 == 0)
            session.presenter.apply(wireBatch([
                ["op": "props", "id": Int(backNode.id),
                 "set": setDisabled ? ["disabled": "true"] : [:],
                 "clear": setDisabled ? [] : ["disabled"]],
            ]))
        }
        host.prepareRoutes([root, detail], in: nav)
        until("finite 41-change hidesBackButton observer converged") {
            changes == 41 && !hatchSnapshots.isEmpty && detail.projectedSource?.canGoBack == true
        }
        obs.invalidate()
        XCTAssertEqual(changes, 41)
        XCTAssertEqual(detail.hidesBackDeferCount, 0)
        XCTAssertFalse(detail.navigationItem.hidesBackButton, "enabled Back after 41 changes must not stay hidden")
        XCTAssertEqual(detail.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID)
        let last = try XCTUnwrap(hatchSnapshots.last)
        XCTAssertEqual(last.canGoBack, true)
        XCTAssertFalse(last.hides, "final .changed hatch must see hidesBackButton == false")
        XCTAssertTrue(last.hasAction, "final .changed hatch must see Exact backAction")
        XCTAssertEqual(last.defers, 0, "converged 41-change observer must reset hidesBackDeferCount before hatch")
    }

    func testRetireStackClearsPendingSweepContinuationAndProjectBackEndSkipsProjection() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
        let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)

        // 1. Retiring a stack with a queued sweep continuation clears prepareSweeps and never clobbers live routes.
        let panelID = host.tabPanels[1]
        let originalChildIDs = host.logicalChildren[panelID] ?? (session.presenter.views[panelID]?.childNodes.map(\.id) ?? [])
        var extraNodeIDs: [UInt32] = []
        var ops: [[String: Any]] = []
        for idx in 0..<8 {
            let routeID = 910_100 + idx * 10
            extraNodeIDs.append(UInt32(routeID))
            ops += [
                ["op": "create", "id": routeID, "kind": "view", "props": ["navigationKey": "retire-extra-\(idx)"]],
                ["op": "create", "id": routeID + 1, "kind": "view", "props": ["semanticTag": "header"]],
                ["op": "create", "id": routeID + 2, "kind": "text", "props": ["text": "Retire \(idx)", "accessibilityRole": "heading"]],
                ["op": "children", "id": routeID + 1, "ids": [routeID + 2]],
                ["op": "children", "id": routeID, "ids": [routeID + 1]],
            ]
        }
        var updatedIDs = originalChildIDs.map(Int.init)
        if let topPos = updatedIDs.firstIndex(of: Int(detail.node.id)) {
            updatedIDs.insert(contentsOf: extraNodeIDs.map(Int.init), at: topPos)
        } else {
            updatedIDs += extraNodeIDs.map(Int.init)
        }
        ops.append(["op": "children", "id": Int(panelID), "ids": updatedIDs])
        session.presenter.apply(wireBatch(ops))
        until("extra routes live") { extraNodeIDs.allSatisfy { host.controllers[$0] != nil } && !host.transitioning }
        let extras = try extraNodeIDs.map { try XCTUnwrap(host.controllers[$0]) }
        for extra in extras {
            extra.pushed = false
            extra.projectedSource = nil
            extra.projected = nil
        }
        nav.setViewControllers([root, detail], animated: false)
        var cursor = 0
        var trigger: RouteController = detail
        var nestedPrepareRan = false
        stub.onRoute = { event, controller, _ in
            guard event == .changed, let vc = controller as? RouteController, vc === trigger, cursor < extras.count else { return }
            let next = extras[cursor]
            cursor += 1
            trigger = next
            var current = nav.stackRoutes.compactMap { $0 as? RouteController }
            current.append(next)
            nav.setViewControllers(current, animated: false)
            if !nestedPrepareRan {
                nestedPrepareRan = true
                host.prepareRoutes(current, in: nav)
            }
        }
        detail.projectedSource = nil
        detail.projected = nil
        host.prepareRoutes([root, detail], in: nav)
        stub.onRoute = nil
        let sweepState = host.prepareSweeps[ObjectIdentifier(nav)]
        XCTAssertEqual(sweepState?.totalDefers, 1, "nested authoritative prepareRoutes must only enqueue one continuation per turn")
        let sourceBeforeRetire = detail.projectedSource?.bar
        XCTAssertEqual(sourceBeforeRetire, .header)
        var hatchedAfterRetire = 0
        stub.onRoute = { event, controller, _ in
            if event == .changed, controller === detail { hatchedAfterRetire += 1 }
        }
        if host.primaryNavigation === nav { host.primaryNavigation = nil }
        host.tabStacks.removeValue(forKey: panelID)
        host.retireStack(nav)
        XCTAssertNil(host.prepareSweeps[ObjectIdentifier(nav)], "retireStack must remove prepareSweeps entry")
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        stub.onRoute = nil
        XCTAssertEqual(hatchedAfterRetire, 0, "retired stack continuation must not re-hatch routes")
        XCTAssertEqual(detail.projectedSource?.bar, .header,
                       "retired stack continuation must not clobber live route projectedSource")

        // 2. Ending a route inside projectBack's backButtonTitle observer skips project(...) and coverLifted.
        endCurrentSession()
        let stub2 = RouteHatchBackStub()
        let (session2, host2, nav2, detail2) = try pushNavBackDetail(in: scene, natives: stub2)
        let root2 = try XCTUnwrap(nav2.stackRoutes.first as? RouteController)
        let detailHeader = try XCTUnwrap(detail2.lifted)
        detail2.projectedSource = nil
        detail2.backHistory = BackHistory(authored: "Stale", heading: nil, head: nil, fillFromHeading: false)
        detail2.navigationItem.backButtonTitle = "Stale"
        var endedInObserver = false
        let backTitleObs = detail2.navigationItem.observe(\.backButtonTitle, options: []) { _, _ in
            guard !endedInObserver else { return }
            endedInObserver = true
            let panel = session2.presenter.views.values.first { $0.props["id"] == "panel-sessions" }
            let app = session2.presenter.views.values.first { $0.props["testId"] == "app" }
            if let panel, let app, let rootID = (host2.logicalChildren[panel.id] ?? []).first {
                session2.presenter.apply(wireBatch([
                    ["op": "children", "id": Int(panel.id), "ids": [Int(rootID)]],
                    ["op": "props", "id": Int(app.id), "set": ["navigationKey": "sessions"], "clear": []],
                ]))
            }
        }
        host2.prepareRoutes([root2, detail2], in: nav2)
        backTitleObs.invalidate()
        XCTAssertTrue(endedInObserver)
        XCTAssertTrue(detail2.ended)
        XCTAssertFalse(detailHeader.isHidden, "ended route must not have its header re-hidden by project()")
        XCTAssertNil(detail2.lifted, "ended route must not have lifted re-assigned after projectBack")
        XCTAssertNil(detail2.projectedSource, "ended route must not overwrite projectedSource after projectBack")
    }

    func testSplitIncomingNilPreservedAcrossAppearanceChangedAndLiveListRootSwapReconcilesDetail() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "split bar requires a hosted window scene") }
        let compactFrame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let session = try boot("SPLIT_BACK", in: scene, frame: compactFrame, horizontal: .compact, natives: nil)
        let host = session.presenter.navigationHost
        until("compact split root") { host.split?.controller.isCollapsed == true && !host.transitioning }
        let columns = try XCTUnwrap(host.split)
        session.presenter.press(try XCTUnwrap(node("row-a")).id)
        until("book-a pushed") { columns.detailRoutes.count == 1 && columns.nested && !columns.adapting && !host.transitioning }
        let listRoot = try XCTUnwrap(columns.list.stackRoutes.first as? RouteController)
        let d1 = try XCTUnwrap(columns.detailRoutes.first)

        // 1. Calling appearanceChanged() inside a backButtonTitle observer during .incoming(nil) keeps Back title cleared.
        let outgoingBackTitle = try XCTUnwrap(listRoot.navigationItem.backButtonTitle)
        XCTAssertFalse(outgoingBackTitle.isEmpty)
        var refreshedAppearance = false
        let titleObs = listRoot.navigationItem.observe(\.backButtonTitle, options: []) { _, _ in
            guard !refreshedAppearance else { return }
            refreshedAppearance = true
            host.appearanceChanged()
        }
        host.prepareRoutes([listRoot], in: columns.list, splitDetail: .incoming(nil))
        titleObs.invalidate()
        XCTAssertTrue(refreshedAppearance)
        XCTAssertNotEqual(listRoot.navigationItem.backButtonTitle, outgoingBackTitle,
                          "nested appearanceChanged() must carry .incoming(nil) instead of restoring outgoing detail Back title")

        // 2. Swapping columns.list root from L1 to L2 (navigationSplitRestore="none") inside KVO reconciles d1 via syncSplitBack & nested prepareRoutes.
        let l2Node = NodeView(id: 920_001, kind: "view", presenter: session.presenter)
        l2Node.props["navigationKey"] = "list-root-2"
        l2Node.props["navigationSplitRestore"] = "none"
        let l2 = RouteController(l2Node)
        d1.projectedBackAction = nil
        d1.navigationItem.backAction = nil
        var swapped = false
        let swapObs = d1.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
            guard change.isPrior, !swapped else { return }
            swapped = true
            columns.list.setViewControllers([l2], animated: false)
            host.prepareRoutes([d1], in: columns.detail, splitListRoot: l2)
        }
        host.syncSplitBack(columns)
        swapObs.invalidate()
        XCTAssertTrue(swapped)
        XCTAssertTrue(host.routerOwnsBack(at: 0, in: columns))
        XCTAssertEqual(d1.projectedBackAction?.active, true, "swapped list root L2 must activate Exact Back on d1")
        XCTAssertEqual(d1.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID)
        _ = session
    }

    func testBackActionPriorClearPreservesOverrideAndHostedItemCustomViewAndRootBackActionEdges() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        let (_, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
        let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)

        // 1. Explicit navigationItem.backAction = nil with a .prior observer calling projectBackAction(ownsBack: false) keeps overriddenByHatch == true.
        XCTAssertEqual(detail.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID)
        var clearedInPrior = false
        let priorObs = detail.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
            guard change.isPrior, !clearedInPrior else { return }
            clearedInPrior = true
            host.projectBackAction(detail, canGoBack: true, ownsBack: false)
        }
        detail.navigationItem.backAction = nil
        priorObs.invalidate()
        XCTAssertTrue(clearedInPrior)
        XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, true,
                       "explicit external nil write must mark overriddenByHatch even when .prior ran ownsBack: false")
        host.projectBackAction(detail, canGoBack: true, ownsBack: true)
        XCTAssertNil(detail.navigationItem.backAction,
                     "subsequent ownsBack: true must respect the app's explicit nil override")

        // 2. Custom stock backAction on a stack root clears .leading on the adjacent leading HostedItemView.
        let leadHosted = HostedItemView(node: root.node, parent: root.node)
        let leadItem = UIBarButtonItem(customView: leadHosted)
        root.navigationItem.leftBarButtonItems = [leadItem]
        root.navigationItem.hidesBackButton = false
        root.navigationItem.leftItemsSupplementBackButton = true
        root.navigationItem.backAction = nil
        root.reconcileHostedBarEdges()
        XCTAssertEqual(leadHosted.edge, .leading, "root without backAction gives leading hosted item .leading edge")
        root.navigationItem.backAction = UIAction(title: "Up") { _ in }
        root.reconcileHostedBarEdges()
        XCTAssertNil(leadHosted.edge, "root with custom stock backAction must clear .leading on adjacent hosted item")

        // 3. Replacing barButtonItem.customView detaches the former HostedItemView's edge, closure, and owner.
        let oldHosted = HostedItemView(node: detail.node, parent: detail.node)
        let newHosted = HostedItemView(node: detail.node, parent: detail.node)
        let rightItem = UIBarButtonItem(customView: oldHosted)
        detail.navigationItem.rightBarButtonItems = [rightItem]
        detail.reconcileHostedBarEdges()
        XCTAssertEqual(oldHosted.edge, .trailing)
        XCTAssertTrue(oldHosted.reconcileEdgeOwner === detail)
        XCTAssertNotNil(oldHosted.reconcileEdge)
        rightItem.customView = newHosted
        XCTAssertNil(oldHosted.edge, "replaced HostedItemView must clear its edge")
        XCTAssertNil(oldHosted.reconcileEdge, "replaced HostedItemView must clear its reconcileEdge closure")
        XCTAssertNil(oldHosted.reconcileEdgeOwner, "replaced HostedItemView must clear its reconcileEdgeOwner")
        XCTAssertEqual(newHosted.edge, .trailing, "replacement HostedItemView must claim .trailing edge")
        XCTAssertTrue(newHosted.reconcileEdgeOwner === detail)
    }
}
#endif
