#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

/// Regression tests for superseded deferred `backAction` KVO validation, zero-size hosted readout
/// invalidation during projection, chained `writePriorSafe` recovery, nested same-source in-flight
/// sweep retry, kept bar-button title KVO guards, nested `replacesRoutes` preservation, `searchField`
/// liveness guards, weak-keyed `stackPrepareRevisions`, and UIKit KVO ordering invariants.
final class NavigationRouteHatchReentryIOSTests: XCTestCase {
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

    private func boot(_ fixture: String, in scene: UIWindowScene, frame: CGRect,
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

    func testSupersededDeferredBackKVODropsStalePendingAndPreservesOverride() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }

        // 1. Clearing an app action on a live root whose .prior observer prepares [predecessor, root] on nav2
        //    then supersedes nav2 with [] must NOT install exact.navigation.back on the live root.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let nav2 = host.makeNavigation(first: nil)
            root.navigationItem.backAction = UIAction(title: "AppRoot", identifier: .init("app.root")) { _ in }
            var ranPrior = false
            let obs = root.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
                guard change.isPrior, !ranPrior else { return }
                ranPrior = true
                host.prepareRoutes([detail, root], in: nav2, replacesRoutes: true)
                host.prepareRoutes([], in: nav2, replacesRoutes: true)
            }
            root.navigationItem.backAction = nil
            obs.invalidate()
            XCTAssertTrue(ranPrior)
            XCTAssertNil(root.navigationItem.backAction,
                         "superseded destination must drop stale pendingBackProjection instead of installing exact.navigation.back on live root")
            host.retireStack(nav2)
            _ = session
            endCurrentSession()
        }

        // 2. Superseded nav2, popped route, and transient canGoBack flip during detail.backAction = nil
        //    must all preserve detail.projectedBackAction.overriddenByHatch == true.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let nav2 = host.makeNavigation(first: nil)
            var ranPrior = false
            let obs = detail.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
                guard change.isPrior, !ranPrior else { return }
                ranPrior = true
                host.prepareRoutes([detail], in: nav2, replacesRoutes: true)
                host.prepareRoutes([], in: nav2, replacesRoutes: true)
            }
            detail.navigationItem.backAction = nil
            obs.invalidate()
            XCTAssertTrue(ranPrior)
            XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, true,
                           "superseded deferredPrepare must not run stale pendingBackProjection and wipe overriddenByHatch")
            host.prepareRoutes([root, detail], in: nav)
            XCTAssertNil(detail.navigationItem.backAction,
                         "subsequent projection on nav must continue respecting app nil override")
            host.retireStack(nav2)
            _ = session
            endCurrentSession()
        }

        // 3. Transient canGoBack flip true -> false -> true inside .prior of detail.backAction = nil.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let backIDProp = try XCTUnwrap(host.backName)
            let authoredBackID = 980_101, authoredBackTextID = 980_102
            let origChildren = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            var canGoBackStates: [Bool] = [detail.projectedBackAction?.allowed ?? false]
            var ranPrior = false
            let obs = detail.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
                guard change.isPrior, !ranPrior else { return }
                ranPrior = true
                // Temporarily author an opted-out Back control (`id == backName` + `appearance="none"` makes canGoBack false), prepare, then remove it.
                session.presenter.apply(wireBatch([
                    ["op": "create", "id": authoredBackID, "kind": "button", "props": ["id": backIDProp, "testId": "temp-back"], "handlers": ["press"],
                     "style": ["appearance": "none", "written": ["appearance"]]],
                    ["op": "create", "id": authoredBackTextID, "kind": "text", "props": ["text": "Back"]],
                    ["op": "children", "id": authoredBackID, "ids": [authoredBackTextID]],
                    ["op": "children", "id": Int(header.id), "ids": [authoredBackID] + origChildren],
                ]))
                canGoBackStates.append(!host.authoredBack(of: detail, shape: nil))
                host.prepareRoutes([root, detail], in: nav)
                session.presenter.apply(wireBatch([
                    ["op": "children", "id": Int(header.id), "ids": origChildren],
                ]))
                canGoBackStates.append(!host.authoredBack(of: detail, shape: nil))
            }
            detail.navigationItem.backAction = nil
            obs.invalidate()
            XCTAssertTrue(ranPrior)
            XCTAssertEqual(canGoBackStates, [true, false, true],
                           "Case 3 must genuinely flip canGoBack true -> false -> true")
            XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, true,
                           "valid deferredPrepare replay must evaluate live canGoBack without double-flipping allowed via stale pending")
            XCTAssertNil(detail.navigationItem.backAction, "transient canGoBack flip must not clobber app nil override")
            endCurrentSession()
        }
    }

    func testHostedReadoutZeroSizeDuringProjectionIsRemovedAndNotSwallowed() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
        let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
        let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
        let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
        let readoutID = 980_201, readoutTextID = 980_202, trailingBtnID = 980_203, trailingTextID = 980_204
        session.presenter.apply(wireBatch([
            ["op": "create", "id": readoutID, "kind": "view", "props": ["accessibilityRole": "status", "testId": "lead-zero"], "style": ["width": 60, "height": 22]],
            ["op": "create", "id": readoutTextID, "kind": "text", "props": ["text": "OK"]],
            ["op": "children", "id": readoutID, "ids": [readoutTextID]],
            ["op": "create", "id": trailingBtnID, "kind": "button", "props": ["testId": "trail-act"], "handlers": ["press"]],
            ["op": "create", "id": trailingTextID, "kind": "text", "props": ["text": "Act"]],
            ["op": "children", "id": trailingBtnID, "ids": [trailingTextID]],
            ["op": "children", "id": Int(header.id), "ids": [readoutID] + existingKids + [trailingBtnID]],
        ]))
        session.presenter.apply(wireBatch([["op": "frame", "id": readoutID, "x": 0.0, "y": 0.0, "w": 60.0, "h": 22.0]]))
        until("leading readout and trailing button installed") {
            (detail.navigationItem.leftBarButtonItems?.first?.customView as? HostedItemView) != nil
                && detail.barItemsMade[UInt32(trailingBtnID)] != nil
        }
        let trailingItem = try XCTUnwrap(detail.barItemsMade[UInt32(trailingBtnID)]?.bar)
        XCTAssertEqual(trailingItem.title, "Act")
        // Force a full projection (change trailing title + disabled) while an isEnabled observer shrinks the leading readout to 0x0.
        var shrank = false
        let obs = trailingItem.observe(\.isEnabled, options: [.new]) { _, _ in
            guard !shrank else { return }
            shrank = true
            session.presenter.apply(wireBatch([["op": "frame", "id": readoutID, "x": 0.0, "y": 0.0, "w": 0.0, "h": 0.0]]))
        }
        session.presenter.apply(wireBatch([
            ["op": "props", "id": trailingTextID, "set": ["text": "Act2"], "clear": []],
            ["op": "props", "id": trailingBtnID, "set": ["disabled": "true"], "clear": []],
        ]))
        detail.projectedSource = nil
        detail.projectedFaces = nil
        host.prepareRoutes([root, detail], in: nav)
        obs.invalidate()
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
        host.appearanceChanged()
        XCTAssertTrue(shrank)
        let leftHasHosted = (detail.navigationItem.leftBarButtonItems ?? []).contains { $0.customView is HostedItemView }
        XCTAssertFalse(leftHasHosted, "zero-size leading hosted readout invalidated during full projection must be removed from leftBarButtonItems")
    }

    func testWritePriorSafeChainedRecoveryAdvancesToNewestHeading() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
        let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
        let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
        let heading = try XCTUnwrap(header.authoredChildNodes.first { $0.isHeading })
        detail.projectedSource = nil
        detail.projectedFaces = nil
        session.presenter.apply(wireBatch([
            ["op": "props", "id": Int(heading.id), "set": ["text": "Outer"], "clear": []],
        ]))
        detail.projectedSource = nil
        detail.projectedFaces = nil
        detail.navigationItem.title = "Before"
        var stage = 0
        var obsDepth = 0
        let obs = detail.navigationItem.observe(\.title, options: [.prior]) { _, change in
            if change.isPrior {
                obsDepth += 1
                guard obsDepth == 1 else { return }
                if stage == 0 {
                    stage = 1
                    session.presenter.apply(wireBatch([
                        ["op": "props", "id": Int(heading.id), "set": ["text": "Nested"], "clear": []],
                    ]))
                } else if stage == 1 {
                    stage = 2
                    session.presenter.apply(wireBatch([
                        ["op": "props", "id": Int(heading.id), "set": ["text": "Newest"], "clear": []],
                    ]))
                }
            } else {
                obsDepth = max(0, obsDepth - 1)
            }
        }
        host.prepareRoutes([root, detail], in: nav)
        obs.invalidate()
        XCTAssertEqual(stage, 2, "observer must have advanced through both original and recovery setters")
        XCTAssertEqual(detail.navigationItem.title, "Newest", "recovery setter must not clobber Newest with Nested")
        XCTAssertEqual(detail.projectedSource?.title, "Newest")
    }

    func testNestedSameSourceInFlightAbortStillRunsTitleInkAndRouteHatch() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
        let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
        let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
        let heading = try XCTUnwrap(header.authoredChildNodes.first { $0.isHeading })

        var hatchedTitles: [String] = []
        var firedStep2Reentry = false
        var obs: NSKeyValueObservation?
        stub.onRoute = { event, controller, _ in
            guard event == .changed, let vc = controller as? RouteController, vc === detail else { return }
            hatchedTitles.append(vc.navigationItem.title ?? "")
            guard vc.navigationItem.title == "Step1" else { return }
            obs = detail.navigationItem.observe(\.title, options: [.new]) { _, _ in
                guard !firedStep2Reentry, detail.navigationItem.title == "Step2" else { return }
                firedStep2Reentry = true
                host.appearanceChanged()
            }
            session.presenter.apply(wireBatch([
                ["op": "props", "id": Int(heading.id), "set": ["text": "Step2"], "clear": []],
                ["op": "props", "id": Int(detail.node.id), "set": ["navigationBar": "transparent"], "clear": []],
            ]))
            host.appearanceChanged()
        }
        session.presenter.apply(wireBatch([
            ["op": "props", "id": Int(heading.id), "set": ["text": "Step1"], "clear": []],
        ]))
        detail.projectedSource = nil
        detail.projectedFaces = nil
        detail.projected = nil
        host.prepareRoutes([root, detail], in: nav)
        obs?.invalidate()
        stub.onRoute = nil
        XCTAssertTrue(firedStep2Reentry)
        XCTAssertEqual(detail.navigationItem.title, "Step2")
        XCTAssertEqual(detail.projectedSource?.title, "Step2")
        XCTAssertEqual(detail.projected?.bar.title, "Step2", "authoritative sweep must retry and hatch Step2 after nested inFlight abort")
        XCTAssertTrue(hatchedTitles.contains("Step2"), "routeHatch(.changed) must fire for Step2 (\(hatchedTitles))")
        XCTAssertNotNil(detail.navigationItem.scrollEdgeAppearance, "titleInk must run for transparent Step2 after nested inFlight abort")
    }

    func testKeptBarButtonTitleObserverPreservesNestedTitleEnabledAndTestId() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        for usePrior in [false, true] {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let btnID = 980_301, btnTextID = 980_302
            session.presenter.apply(wireBatch([
                ["op": "create", "id": btnID, "kind": "button", "props": ["testId": "edit-id"], "handlers": ["press"]],
                ["op": "create", "id": btnTextID, "kind": "text", "props": ["text": "Edit"]],
                ["op": "children", "id": btnID, "ids": [btnTextID]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [btnID]],
            ]))
            let kept = try XCTUnwrap(detail.barItemsMade[UInt32(btnID)]?.bar)
            XCTAssertEqual(kept.title, "Edit")
            var reentered = false
            let options: NSKeyValueObservingOptions = usePrior ? [.prior] : [.new]
            let obs = kept.observe(\.title, options: options) { _, change in
                guard !reentered else { return }
                if usePrior { guard change.isPrior else { return } }
                reentered = true
                session.presenter.apply(wireBatch([
                    ["op": "props", "id": btnTextID, "set": ["text": "Done"], "clear": []],
                    ["op": "props", "id": btnID, "set": ["testId": "done-id"], "clear": ["disabled"]],
                ]))
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([
                ["op": "props", "id": btnTextID, "set": ["text": "Save"], "clear": []],
                ["op": "props", "id": btnID, "set": ["disabled": "true", "testId": "save-id"], "clear": []],
            ]))
            detail.projectedSource = nil
            detail.projectedFaces = nil
            host.prepareRoutes([root, detail], in: nav)
            obs.invalidate()
            XCTAssertTrue(reentered, "usePrior=\(usePrior): title observer must run")
            XCTAssertEqual(kept.title, "Done", "usePrior=\(usePrior): nested title must survive outer kept-item write")
            XCTAssertTrue(kept.isEnabled, "usePrior=\(usePrior): nested enabled state must survive stale outer configure")
            XCTAssertEqual(kept.accessibilityIdentifier, "done-id", "usePrior=\(usePrior): nested testId must survive stale outer configure")
            endCurrentSession()
        }
    }

    func testNestedNonReplacingPreparePreservesReplacesRoutesAndSearchRetireGuardsPlacement() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }

        // 1. Nested non-replacing prepareRoutes during a replacesRoutes: true pass preserves deferred hatch.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let nav2 = host.makeNavigation(first: nil)
            var rootHatchedOnNav2 = false
            var nestedRan = false
            stub.onRoute = { event, controller, _ in
                guard event == .changed else { return }
                if controller === detail, !nestedRan {
                    nestedRan = true
                    host.prepareRoutes([root, detail], in: nav2)
                } else if controller === root, root.projected?.navigation == ObjectIdentifier(nav2) {
                    rootHatchedOnNav2 = true
                }
            }
            var ranPrior = false
            let obs = root.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
                guard change.isPrior, !ranPrior else { return }
                ranPrior = true
                host.prepareRoutes([root, detail], in: nav2, replacesRoutes: true)
            }
            root.navigationItem.backAction = UIAction(title: "KeepReplace", identifier: .init("app.keep")) { _ in }
            obs.invalidate()
            stub.onRoute = nil
            XCTAssertTrue(ranPrior && nestedRan)
            XCTAssertTrue(rootHatchedOnNav2, "nested non-replacing prepareRoutes must not downgrade replacesRoutes to false and drop root's deferred hatch")
            host.retireStack(nav2)
            _ = session
            endCurrentSession()
        }

        // 2. searchController observer retiring stack and choosing .automatic must not be overwritten with .integratedButton.
        if #available(iOS 26.0, *) {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let searchID = 980_401
            var retiredInSearch = false
            let obs = detail.navigationItem.observe(\.searchController, options: []) { _, _ in
                guard !retiredInSearch else { return }
                retiredInSearch = true
                if host.primaryNavigation === nav { host.primaryNavigation = nil }
                host.tabStacks.removeValue(forKey: host.tabPanels[1])
                host.retireStack(nav)
                detail.navigationItem.preferredSearchBarPlacement = .automatic
            }
            session.presenter.apply(wireBatch([
                ["op": "create", "id": searchID, "kind": "input", "props": ["type": "search", "placeholder": "Find", "searchStyle": "minimized"]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [searchID]],
            ]))
            obs.invalidate()
            XCTAssertTrue(retiredInSearch)
            XCTAssertEqual(detail.navigationItem.preferredSearchBarPlacement, .automatic,
                           "searchField must not write .integratedButton after searchController observer retired the stack")
            endCurrentSession()
        }
    }

    func testPlainTabRetirementReleasesStackPrepareRevisionAndUIKitKVOOrderHolds() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        let (session, host, _, _) = try pushNavBackDetail(in: scene, natives: stub)

        // 1. PlainTab containers must not leak keys in stackPrepareRevisions after deallocation.
        autoreleasepool {
            for _ in 0..<16 {
                let plain = PlainTab()
                plain.host = host
                host.prepareRoutes([], in: plain)
            }
        }
        let livePlainCount = host.stackPrepareRevisions.keyEnumerator().allObjects.filter { $0 is PlainTab }.count
        XCTAssertEqual(livePlainCount, 0, "deallocated PlainTab instances must leave zero entries in stackPrepareRevisions")

        // 2. Foundation KVO delivery order contract on UINavigationItem (FIFO .prior, LIFO post-set).
        let item = UINavigationItem(title: "Start")
        var events: [String] = []
        let obsA = item.observe(\.title, options: [.prior]) { _, c in events.append(c.isPrior ? "A.prior" : "A.post") }
        let obsB = item.observe(\.title, options: [.prior]) { _, c in events.append(c.isPrior ? "B.prior" : "B.post") }
        item.title = "End"
        obsA.invalidate()
        obsB.invalidate()
        XCTAssertEqual(events, ["A.prior", "B.prior", "B.post", "A.post"],
                       "backAction and writePriorSafe rely on Foundation FIFO .prior / LIFO post-set delivery order")
        _ = session
    }

    func testDirectNavMutationInsideDetailHatchBumpsStackRevisionAndDropsStaleDeferredReplay() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
        let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
        var rootChangedAfterRemoval = 0
        var installedDetailOnly = false
        defer { stub.onRoute = nil }
        stub.onRoute = { event, controller, _ in
            guard let vc = controller as? RouteController else { return }
            if vc === detail, !installedDetailOnly {
                installedDetailOnly = true
                nav.setViewControllers([detail], animated: false)
            } else if vc === root, installedDetailOnly, event == .changed {
                rootChangedAfterRemoval += 1
            }
        }
        var ranPrior = false
        let obs = root.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
            guard change.isPrior, !ranPrior else { return }
            ranPrior = true
            detail.projected = nil
            host.prepareRoutes([root, detail], in: nav, replacesRoutes: true)
        }
        root.navigationItem.backAction = UIAction(title: "Trigger") { _ in }
        obs.invalidate()
        XCTAssertTrue(ranPrior)
        XCTAssertTrue(installedDetailOnly)
        XCTAssertEqual(nav.viewControllers.count, 1)
        XCTAssertTrue(nav.topViewController === detail)
        XCTAssertEqual(rootChangedAfterRemoval, 0, "removed root must not receive a stale .changed hatch from deferred replay")
        XCTAssertFalse(detail.pushed, "sole remaining controller must not be marked pushed=true by stale deferred replay")
        _ = session
    }

    func testWritePriorSafeOverflowOnKeptBarItemTitleEnabledAndAccessibilityIDRepairsOnSweep2() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        // 1. Kept bar item .title 4-attempt overflow repairs on sweep 2 without losing item identity.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let btnID = 981_001, textID = 981_002
            session.presenter.apply(wireBatch([
                ["op": "create", "id": btnID, "kind": "button", "props": ["testId": "kept-overflow"], "handlers": ["press"]],
                ["op": "create", "id": textID, "kind": "text", "props": ["text": "N0"]],
                ["op": "children", "id": btnID, "ids": [textID]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [btnID]],
            ]))
            host.prepareRoutes([root, detail], in: nav)
            let kept = try XCTUnwrap(detail.barItemsMade[UInt32(btnID)]?.bar)
            XCTAssertEqual(kept.title, "N0")
            var stage = 0
            let obs = kept.observe(\.title, options: [.prior]) { _, change in
                guard change.isPrior, stage < 4 else { return }
                stage += 1
                session.presenter.apply(wireBatch([["op": "props", "id": textID, "set": ["text": "N\(stage + 1)"]]]))
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([["op": "props", "id": textID, "set": ["text": "N1"]]]))
            host.prepareRoutes([root, detail], in: nav)
            obs.invalidate()
            XCTAssertEqual(stage, 4)
            XCTAssertTrue(detail.barItemsMade[UInt32(btnID)]?.bar === kept, "kept item instance must be preserved across overflow repair")
            XCTAssertEqual(kept.title, "N5", "sweep 2 must bypass barItemMade cache to repair overflowed title")
            endCurrentSession()
        }
        // 2. Kept bar item .isEnabled 4-attempt overflow repairs on sweep 2.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let btnID = 981_011, textID = 981_012
            session.presenter.apply(wireBatch([
                ["op": "create", "id": btnID, "kind": "button", "props": ["testId": "kept-en-overflow"], "handlers": ["press"]],
                ["op": "create", "id": textID, "kind": "text", "props": ["text": "Act"]],
                ["op": "children", "id": btnID, "ids": [textID]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [btnID]],
            ]))
            host.prepareRoutes([root, detail], in: nav)
            let kept = try XCTUnwrap(detail.barItemsMade[UInt32(btnID)]?.bar)
            var stage = 0
            let obs = kept.observe(\.isEnabled, options: [.prior]) { _, change in
                guard change.isPrior, stage < 4 else { return }
                stage += 1
                let disabled = stage % 2 == 0
                session.presenter.apply(wireBatch([["op": "props", "id": btnID,
                                                    "set": disabled ? ["disabled": "true"] : [:],
                                                    "clear": disabled ? [] : ["disabled"]]]))
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([["op": "props", "id": btnID, "set": ["disabled": "true"]]]))
            host.prepareRoutes([root, detail], in: nav)
            obs.invalidate()
            XCTAssertEqual(stage, 4)
            XCTAssertFalse(kept.isEnabled, "sweep 2 must repair overflowed isEnabled on kept bar item")
            endCurrentSession()
        }
        // 3. Kept bar item .accessibilityIdentifier .prior reentry preserves newer testId.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let btnID = 981_021, textID = 981_022
            session.presenter.apply(wireBatch([
                ["op": "create", "id": btnID, "kind": "button", "props": ["testId": "InitID"], "handlers": ["press"]],
                ["op": "create", "id": textID, "kind": "text", "props": ["text": "Tag"]],
                ["op": "children", "id": btnID, "ids": [textID]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [btnID]],
            ]))
            host.prepareRoutes([root, detail], in: nav)
            let kept = try XCTUnwrap(detail.barItemsMade[UInt32(btnID)]?.bar)
            var flipped = false
            let obs = kept.observe(\.accessibilityIdentifier, options: [.prior]) { _, change in
                guard change.isPrior, !flipped else { return }
                flipped = true
                session.presenter.apply(wireBatch([["op": "props", "id": btnID, "set": ["testId": "NewID"]]]))
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([["op": "props", "id": btnID, "set": ["testId": "OldID"]]]))
            host.prepareRoutes([root, detail], in: nav)
            obs.invalidate()
            XCTAssertTrue(flipped)
            XCTAssertEqual(kept.accessibilityIdentifier, "NewID",
                           "outer accessibilityIdentifier write must not clobber newer testId from .prior observer")
            endCurrentSession()
        }
    }

    func testHostedActionableDropButtonPriorObserverProtectedAcrossEnableFullProjectAndOverflow() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
        let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
        let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
        let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
        let btnID = 981_101, textID = 981_102
        session.presenter.apply(wireBatch([
            ["op": "create", "id": btnID, "kind": "button", "props": ["testId": "drop-act"], "handlers": ["press", "drop"],
             "style": ["width": 44, "height": 28]],
            ["op": "create", "id": textID, "kind": "text", "props": ["text": "Drop"]],
            ["op": "children", "id": btnID, "ids": [textID]],
            ["op": "children", "id": Int(header.id), "ids": existingKids + [btnID]],
            ["op": "frame", "id": btnID, "x": 0.0, "y": 0.0, "w": 44.0, "h": 28.0],
        ]))
        host.prepareRoutes([root, detail], in: nav)
        let hostedItem = try XCTUnwrap(detail.navigationItem.rightBarButtonItems?.first { $0.accessibilityIdentifier == "drop-act" })
        XCTAssertNotNil(hostedItem.kvoDepths, "hosted bar items must track KVO depth via BarItemKVODepths")
        // 1. Disabled-only toggle (.enable path) with .prior observer clearing disabled.
        do {
            var reentered = false
            let obs = hostedItem.observe(\.isEnabled, options: [.prior]) { _, change in
                guard change.isPrior, !reentered else { return }
                reentered = true
                session.presenter.apply(wireBatch([["op": "props", "id": btnID, "clear": ["disabled"]]]))
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([["op": "props", "id": btnID, "set": ["disabled": "true"]]]))
            host.prepareRoutes([root, detail], in: nav)
            obs.invalidate()
            XCTAssertTrue(reentered)
            XCTAssertTrue(hostedItem.isEnabled, "enable() path on hosted drop button must preserve .prior re-enable")
        }
        // 2. Full project() path (title + disabled changed together) with .prior observer re-enabling and renaming.
        do {
            var reentered = false
            let obs = hostedItem.observe(\.isEnabled, options: [.prior]) { _, change in
                guard change.isPrior, !reentered else { return }
                reentered = true
                session.presenter.apply(wireBatch([
                    ["op": "props", "id": btnID, "clear": ["disabled"]],
                    ["op": "props", "id": textID, "set": ["text": "DropLive"]],
                ]))
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([
                ["op": "props", "id": btnID, "set": ["disabled": "true"]],
                ["op": "props", "id": textID, "set": ["text": "DropStale"]],
            ]))
            host.prepareRoutes([root, detail], in: nav)
            obs.invalidate()
            XCTAssertTrue(reentered)
            XCTAssertTrue(hostedItem.isEnabled, "full project() on hosted drop button must preserve .prior re-enable")
            XCTAssertEqual(hostedItem.accessibilityLabel, "DropLive",
                           "full project() on hosted drop button must preserve newer label from .prior observer")
        }
        // 3. 4-attempt overflow on hosted drop button isEnabled repairs on sweep 2.
        do {
            var stage = 0
            let obs = hostedItem.observe(\.isEnabled, options: [.prior]) { _, change in
                guard change.isPrior, stage < 4 else { return }
                stage += 1
                let disabled = stage % 2 == 0
                session.presenter.apply(wireBatch([["op": "props", "id": btnID,
                                                    "set": disabled ? ["disabled": "true"] : [:],
                                                    "clear": disabled ? [] : ["disabled"]]]))
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([["op": "props", "id": btnID, "set": ["disabled": "true"]]]))
            host.prepareRoutes([root, detail], in: nav)
            obs.invalidate()
            XCTAssertEqual(stage, 4)
            XCTAssertFalse(hostedItem.isEnabled, "hosted drop button overflow must invalidate cache and repair on sweep 2")
        }
        _ = session
    }

    func testSearchFieldPlacementRetireAndSearchControllerKVOStaySynced() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        // 1. Retiring stack during searchBarPlacementAllowsExternalIntegration observer must not overwrite native searchController.
        if #available(iOS 26.0, *) {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let searchID = 981_201
            let nativeSC = UISearchController(searchResultsController: nil)
            var retiredInPlacement = false
            let obs = detail.navigationItem.observe(\.searchBarPlacementAllowsExternalIntegration, options: []) { _, _ in
                guard !retiredInPlacement else { return }
                retiredInPlacement = true
                if host.primaryNavigation === nav { host.primaryNavigation = nil }
                host.tabStacks.removeValue(forKey: host.tabPanels[1])
                host.retireStack(nav)
                detail.navigationItem.searchController = nativeSC
            }
            session.presenter.apply(wireBatch([
                ["op": "create", "id": searchID, "kind": "input", "props": ["type": "search", "placeholder": "Find"]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [searchID]],
            ]))
            obs.invalidate()
            XCTAssertTrue(retiredInPlacement)
            XCTAssertTrue(detail.navigationItem.searchController === nativeSC,
                          "searchField must stop before assigning searchController when placement observer retired stack")
            endCurrentSession()
        }
        // 2. .prior searchController observer calling prepareRoutes during attach and detachSearch() keeps route.search synced.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let searchID = 981_211
            var attachReentries = 0
            let attachObs = detail.navigationItem.observe(\.searchController, options: [.prior]) { _, change in
                guard change.isPrior, attachReentries < 16 else { return }
                attachReentries += 1
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([
                ["op": "create", "id": searchID, "kind": "input", "props": ["type": "search", "placeholder": "Find"]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [searchID]],
            ]))
            attachObs.invalidate()
            XCTAssertGreaterThan(attachReentries, 0)
            XCTAssertLessThan(attachReentries, 8, "unchanged .prior refresh must coalesce without deep synchronous recursion")
            let attached = try XCTUnwrap(detail.search)
            XCTAssertTrue(detail.navigationItem.searchController === attached.controller,
                          "attach .prior reentry must keep navigationItem.searchController identical to route.search.controller")
            XCTAssertTrue(detail.definesPresentationContext,
                          "recovered searchField attach must still set definesPresentationContext")
            // Custom routeHatch searchController override must survive subsequent unchanged prepareRoutes.
            let customSC = UISearchController(searchResultsController: nil)
            detail.navigationItem.searchController = customSC
            host.prepareRoutes([root, detail], in: nav)
            XCTAssertTrue(detail.navigationItem.searchController === customSC,
                          "unchanged prepareRoutes must preserve hatch-installed navigationItem.searchController")
            // Restore Exact's searchController so detachSearch() clears it and verifies post-set observer hatch override preservation.
            detail.navigationItem.searchController = attached.controller
            let hatchAfterDetachSC = UISearchController(searchResultsController: nil)
            var detachReentered = false
            let detachObs = detail.navigationItem.observe(\.searchController, options: [.new]) { _, _ in
                guard !detachReentered else { return }
                detachReentered = true
                host.prepareRoutes([root, detail], in: nav)
                detail.navigationItem.searchController = hatchAfterDetachSC
            }
            detail.detachSearch()
            detachObs.invalidate()
            XCTAssertTrue(detachReentered)
            XCTAssertNotNil(detail.search, "detachSearch() must not wipe replacement search attached in observer")
            XCTAssertTrue(detail.navigationItem.searchController === hatchAfterDetachSC,
                          "detachSearch() must preserve custom searchController installed by replacement observer/hatch")
            endCurrentSession()
        }
    }

    func testDirectNavMutationAfterDeferredBackPrepareDropsRemovedRouteAndRefreshesLiveSibling() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        // 1. .prior observer prepares [root, detail] (replacesRoutes=true), then directly installs [detail] before returning.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            nav.setViewControllers([root], animated: false)
            host.prepareRoutes([root], in: nav)
            var rootHatches = 0
            stub.onRoute = { _, controller, _ in
                if controller === root { rootHatches += 1 }
            }
            let sentinel = UIAction(title: "Ext") { _ in }
            var ranPrior = false
            let obs = root.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
                guard change.isPrior, !ranPrior else { return }
                ranPrior = true
                host.prepareRoutes([root, detail], in: nav, replacesRoutes: true)
                nav.setViewControllers([detail], animated: false)
                host.prepareRoutes([detail], in: nav)
            }
            root.navigationItem.backAction = sentinel
            obs.invalidate()
            stub.onRoute = nil
            XCTAssertTrue(ranPrior)
            XCTAssertEqual(rootHatches, 0, "removed root must not receive a stale hatch from deferred replacesRoutes replay")
            XCTAssertFalse(detail.pushed, "sole installed detail must keep pushed=false after direct nav replacement")
            _ = session
            endCurrentSession()
        }
        // 2. 3-route stack [r0, c, r2]: r2's hatch swaps r0->r0b while c is in backAction KVO; c must still replay.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, c) = try pushNavBackDetail(in: scene, natives: stub)
            let r0 = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let r2 = try XCTUnwrap(host.controllers.values.first(where: { $0 !== r0 && $0 !== c }))
            let r0b = RouteController(r0.node); r0b.host = host
            r2.navigationController?.setViewControllers([], animated: false)
            nav.setViewControllers([r0, c, r2], animated: false)
            host.prepareRoutes([r0, c, r2], in: nav)
            var swapped = false
            var cHatchesAfterUnwind = 0
            stub.onRoute = { _, controller, _ in
                if controller === r2, !swapped {
                    swapped = true
                    nav.setViewControllers([r0b, c, r2], animated: false)
                } else if controller === c, swapped {
                    cHatchesAfterUnwind += 1
                }
            }
            let sentinel = UIAction(title: "Ext3") { _ in }
            var ranPrior = false
            let obs = c.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
                guard change.isPrior, !ranPrior else { return }
                ranPrior = true
                c.node.props["dataset"] = "c-v2"
                r2.node.props["dataset"] = "r2-v2"
                host.prepareRoutes([r0, c, r2], in: nav)
            }
            c.navigationItem.backAction = sentinel
            obs.invalidate()
            stub.onRoute = nil
            XCTAssertTrue(ranPrior)
            XCTAssertTrue(swapped)
            XCTAssertGreaterThan(cHatchesAfterUnwind, 0,
                                 "live sibling c must refresh deferredPrepare revision on sweep 2 and replay after KVO unwinds")
            nav.setViewControllers([r0, c], animated: false)
            _ = session
            endCurrentSession()
        }
        // 3. Valid deferred header hatch followed by no-op projectBackAction during backAction KVO must still hatch on unwind.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let btnID = 982_401, textID = 982_402
            var detailHatches = 0
            stub.onRoute = { _, controller, _ in
                if controller === detail { detailHatches += 1 }
            }
            let sentinel = UIAction(title: "NoopKeep") { _ in }
            var ranPrior = false
            let obs = detail.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
                guard change.isPrior, !ranPrior else { return }
                ranPrior = true
                session.presenter.apply(wireBatch([
                    ["op": "create", "id": textID, "kind": "text", "props": ["text": "AfterNoop"]],
                    ["op": "create", "id": btnID, "kind": "button", "props": ["testId": "noop-btn"], "handlers": ["press"]],
                    ["op": "children", "id": btnID, "ids": [textID]],
                    ["op": "children", "id": Int(header.id), "ids": existingKids + [btnID]],
                ]))
                host.prepareRoutes([root, detail], in: nav)
                host.projectBackAction(detail, canGoBack: true, ownsBack: true)
            }
            detail.navigationItem.backAction = sentinel
            obs.invalidate()
            stub.onRoute = nil
            XCTAssertTrue(ranPrior)
            XCTAssertGreaterThan(detailHatches, 0,
                                 "no-op projectBackAction during backAction KVO must not discard a valid deferred header hatch")
            _ = session
            endCurrentSession()
        }
    }

    func testAccessibilityLabelPriorObserverUpdatesBothStandardAndHostedBarItems() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        // 1. Standard bar button item: accessibilityLabel .prior observer renames and disables button.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let btnID = 982_101
            let textID = 982_102
            session.presenter.apply(wireBatch([
                ["op": "create", "id": textID, "kind": "text", "props": ["text": "Edit"]],
                ["op": "create", "id": btnID, "kind": "button", "props": ["testId": "std-lbl-btn"], "handlers": ["press"]],
                ["op": "children", "id": btnID, "ids": [textID]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [btnID]],
            ]))
            host.prepareRoutes([root, detail], in: nav)
            let item = try XCTUnwrap(detail.barItemsMade[UInt32(btnID)]?.bar)
            var reentered = false
            let obs = item.observe(\.accessibilityLabel, options: [.prior]) { _, change in
                guard change.isPrior, !reentered else { return }
                reentered = true
                session.presenter.apply(wireBatch([
                    ["op": "props", "id": textID, "set": ["text": "Locked"]],
                    ["op": "props", "id": btnID, "set": ["disabled": "true"]],
                ]))
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([["op": "props", "id": textID, "set": ["text": "Save"]]]))
            host.prepareRoutes([root, detail], in: nav)
            obs.invalidate()
            XCTAssertTrue(reentered)
            XCTAssertEqual(item.accessibilityLabel, "Locked",
                           "standard item accessibilityLabel .prior observer must preserve newer label")
            XCTAssertFalse(item.isEnabled,
                           "standard item accessibilityLabel .prior observer must preserve disabled state")
            _ = session
            endCurrentSession()
        }
        // 2. Hosted drop button item: accessibilityLabel .prior observer renames and disables button.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let btnID = 982_201
            let textID = 982_202
            session.presenter.apply(wireBatch([
                ["op": "create", "id": btnID, "kind": "button", "props": ["testId": "hosted-lbl-btn"], "handlers": ["press", "drop"],
                 "style": ["width": 44, "height": 28]],
                ["op": "create", "id": textID, "kind": "text", "props": ["text": "Drop1"]],
                ["op": "children", "id": btnID, "ids": [textID]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [btnID]],
                ["op": "frame", "id": btnID, "x": 0.0, "y": 0.0, "w": 44.0, "h": 28.0],
            ]))
            host.prepareRoutes([root, detail], in: nav)
            let hostedItem = try XCTUnwrap(detail.navigationItem.rightBarButtonItems?.first { $0.accessibilityIdentifier == "hosted-lbl-btn" })
            var reentered = false
            let obs = hostedItem.observe(\.accessibilityLabel, options: [.prior]) { _, change in
                guard change.isPrior, !reentered else { return }
                reentered = true
                session.presenter.apply(wireBatch([
                    ["op": "props", "id": textID, "set": ["text": "DropLocked"]],
                    ["op": "props", "id": btnID, "set": ["disabled": "true"]],
                ]))
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([["op": "props", "id": textID, "set": ["text": "Drop2"]]]))
            host.prepareRoutes([root, detail], in: nav)
            obs.invalidate()
            XCTAssertTrue(reentered)
            XCTAssertEqual(hostedItem.accessibilityLabel, "DropLocked",
                           "hosted item accessibilityLabel .prior observer must preserve newer label")
            XCTAssertFalse(hostedItem.isEnabled,
                           "hosted item accessibilityLabel .prior observer must preserve disabled state")
            _ = session
            endCurrentSession()
        }
    }

    func testStandaloneProjectBackActionSupersedesStaleDeferredPrepareDuringBackActionKVO() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        let (session, host, _, detail) = try pushNavBackDetail(in: scene, natives: stub)
        let nav2 = UINavigationController()
        host.registerStack(nav2)
        let exactAction = try XCTUnwrap(detail.navigationItem.backAction)
        XCTAssertEqual(exactAction.identifier, NavigationHost.exactBackActionID)
        var ranPrior = false
        let obs = detail.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
            guard change.isPrior, !ranPrior else { return }
            ranPrior = true
            host.prepareRoutes([detail], in: nav2, replacesRoutes: true)
            host.prepareRoutes([], in: nav2, replacesRoutes: true)
            host.projectBackAction(detail, canGoBack: true, ownsBack: false)
        }
        detail.navigationItem.backAction = exactAction
        obs.invalidate()
        XCTAssertTrue(ranPrior)
        XCTAssertNil(detail.navigationItem.backAction,
                     "standalone projectBackAction after superseded deferredPrepare must clear Exact's backAction")
        XCTAssertEqual(detail.projectedBackAction?.active, false,
                       "standalone projectBackAction after superseded deferredPrepare must update projectedBackAction.active")
        host.retireStack(nav2)
        _ = session
    }

    func testSearchPlacementPriorCoalescingDeferredSearchHatchAndBaselineDivergence() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        // 1. iOS 26 .prior searchBarPlacementAllowsExternalIntegration observer refreshing same routes coalesces without recursion.
        if #available(iOS 26.0, *) {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let searchID = 983_101
            var placementCalls = 0
            let obs = detail.navigationItem.observe(\.searchBarPlacementAllowsExternalIntegration, options: [.prior]) { _, change in
                guard change.isPrior, placementCalls < 12 else { return }
                placementCalls += 1
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([
                ["op": "create", "id": searchID, "kind": "input", "props": ["type": "search", "placeholder": "Find"]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [searchID]],
            ]))
            obs.invalidate()
            XCTAssertGreaterThan(placementCalls, 0)
            XCTAssertLessThan(placementCalls, 6, ".prior placement refresh must coalesce without deep nested placement writes")
            XCTAssertNotNil(detail.search)
            _ = session
            endCurrentSession()
        }
        // 2. .prior searchController observer calling prepareRoutes defers routeHatch until outer setter commits on attach & detach.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let searchID = 983_201
            let customAttachSC = UISearchController(searchResultsController: nil)
            var installCustomOnAttach = true
            stub.onRoute = { _, controller, _ in
                if controller === detail, installCustomOnAttach {
                    installCustomOnAttach = false
                    detail.navigationItem.searchController = customAttachSC
                }
            }
            var attachPriorHit = false
            let attachObs = detail.navigationItem.observe(\.searchController, options: [.prior]) { _, change in
                guard change.isPrior, !attachPriorHit else { return }
                attachPriorHit = true
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([
                ["op": "create", "id": searchID, "kind": "input", "props": ["type": "search", "placeholder": "Find"]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [searchID]],
            ]))
            attachObs.invalidate()
            XCTAssertTrue(attachPriorHit)
            XCTAssertTrue(detail.navigationItem.searchController === customAttachSC,
                          "routeHatch custom searchController must run after outer attach setter commits")
            // Restore Exact's searchController, then remove search field while .prior observer calls prepareRoutes.
            let exactSC = try XCTUnwrap(detail.search?.controller)
            detail.navigationItem.searchController = exactSC
            let customDetachSC = UISearchController(searchResultsController: nil)
            var installCustomOnDetach = true
            stub.onRoute = { _, controller, _ in
                if controller === detail, installCustomOnDetach {
                    installCustomOnDetach = false
                    detail.navigationItem.searchController = customDetachSC
                }
            }
            var detachPriorHit = false
            let detachObs = detail.navigationItem.observe(\.searchController, options: [.prior]) { _, change in
                guard change.isPrior, !detachPriorHit else { return }
                detachPriorHit = true
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([
                ["op": "children", "id": Int(header.id), "ids": existingKids],
            ]))
            detachObs.invalidate()
            stub.onRoute = nil
            XCTAssertTrue(detachPriorHit)
            XCTAssertTrue(detail.navigationItem.searchController === customDetachSC,
                          "routeHatch custom searchController must run after outer detach setter commits")
            _ = session
            endCurrentSession()
        }
        // 3. Divergent stack after observed root leaves during .prior backAction still reprojects sole detail to pushed=false, backAction=nil;
        //    and deallocated weak baseline slot [old, root] must not falsely match [root].
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            nav.setViewControllers([root], animated: false)
            host.prepareRoutes([root], in: nav)
            var ranPrior = false
            let obs = root.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
                guard change.isPrior, !ranPrior else { return }
                ranPrior = true
                host.prepareRoutes([root, detail], in: nav, replacesRoutes: true)
                nav.setViewControllers([detail], animated: false)
            }
            root.navigationItem.backAction = UIAction(title: "Div") { _ in }
            obs.invalidate()
            XCTAssertTrue(ranPrior)
            XCTAssertFalse(detail.pushed, "divergent live stack [detail] must be reprojected to pushed=false even after watched root left")
            XCTAssertNil(detail.navigationItem.backAction, "sole installed detail must clear Exact backAction after divergent replay")
            // Weak baseline slot deallocation check: [old, root] -> defer [detail, root] -> install [root] and release old.
            var oldRoute: RouteController? = RouteController(detail.node)
            oldRoute?.host = host
            nav.setViewControllers([oldRoute!, root], animated: false)
            host.prepareRoutes([oldRoute!, root], in: nav)
            var ranWeak = false
            let weakObs = root.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
                guard change.isPrior, !ranWeak else { return }
                ranWeak = true
                host.prepareRoutes([detail, root], in: nav, replacesRoutes: true)
                autoreleasepool {
                    nav.setViewControllers([root], animated: false)
                    oldRoute = nil
                }
            }
            root.navigationItem.backAction = UIAction(title: "WeakSlot") { _ in }
            weakObs.invalidate()
            XCTAssertTrue(ranWeak)
            XCTAssertFalse(root.pushed, "deallocated weak baseline slot must not falsely match [root] and replay [detail, root]")
            _ = session
            endCurrentSession()
        }
        // 4. Standalone projectBackAction after direct removal from deferredPrepare stack still executes;
        //    and accessibilityValue post-set observer updating kept button preserves newest accessibilityLabel.
        do {
            let stub = RouteHatchBackStub()
            let (session, host, nav, detail) = try pushNavBackDetail(in: scene, natives: stub)
            let root = try XCTUnwrap(nav.stackRoutes.first as? RouteController)
            let nav2 = UINavigationController()
            host.registerStack(nav2)
            nav2.setViewControllers([detail], animated: false)
            let exactAction = try XCTUnwrap(detail.navigationItem.backAction)
            var ranStandalone = false
            let obs = detail.navigationItem.observe(\.backAction, options: [.prior]) { _, change in
                guard change.isPrior, !ranStandalone else { return }
                ranStandalone = true
                host.prepareRoutes([detail], in: nav2, replacesRoutes: false)
                nav2.setViewControllers([], animated: false)
                host.projectBackAction(detail, canGoBack: true, ownsBack: false)
            }
            detail.navigationItem.backAction = exactAction
            obs.invalidate()
            XCTAssertTrue(ranStandalone)
            XCTAssertNil(detail.navigationItem.backAction, "pending projectBackAction must fall through when route left deferredPrepare stack")
            host.retireStack(nav2)
            nav.setViewControllers([root, detail], animated: false)
            host.prepareRoutes([root, detail], in: nav)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            let btnID = 983_301, textID = 983_302
            session.presenter.apply(wireBatch([
                ["op": "create", "id": textID, "kind": "text", "props": ["text": "Initial"]],
                ["op": "create", "id": btnID, "kind": "button", "props": ["testId": "val-btn", "ariaPressed": "false"], "handlers": ["press"]],
                ["op": "children", "id": btnID, "ids": [textID]],
                ["op": "children", "id": Int(header.id), "ids": existingKids + [btnID]],
            ]))
            host.prepareRoutes([root, detail], in: nav)
            let item = try XCTUnwrap(detail.barItemsMade[UInt32(btnID)]?.bar)
            var valReentered = false
            let valObs = item.observe(\.accessibilityValue, options: [.new]) { _, _ in
                guard !valReentered else { return }
                valReentered = true
                session.presenter.apply(wireBatch([
                    ["op": "props", "id": textID, "set": ["text": "Newest"]],
                    ["op": "props", "id": btnID, "set": ["ariaPressed": "true"]],
                ]))
                host.prepareRoutes([root, detail], in: nav)
            }
            session.presenter.apply(wireBatch([
                ["op": "props", "id": textID, "set": ["text": "Middle"]],
                ["op": "props", "id": btnID, "set": ["ariaPressed": "mixed"]],
            ]))
            host.prepareRoutes([root, detail], in: nav)
            valObs.invalidate()
            XCTAssertTrue(valReentered)
            XCTAssertEqual(item.accessibilityLabel, "Newest",
                           "accessibilityValue post-set observer must not be overwritten by stale outer accessibilityLabel")
            _ = session
            endCurrentSession()
        }
    }
}
#endif
