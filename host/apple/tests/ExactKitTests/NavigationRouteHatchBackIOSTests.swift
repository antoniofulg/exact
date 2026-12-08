#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

/// Regression tests for re-entrant `backAction` observation, whole-header authored Back opt-out,
/// and held-batch split adaptation reconciliation.
final class NavigationRouteHatchBackIOSTests: XCTestCase {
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

    private func resizeSplitWindow(_ window: UIWindow, frame: CGRect, horizontal: UIUserInterfaceSizeClass) {
        window.frame = frame
        window.rootViewController?.view.subviews.first?.frame = window.bounds
        window.traitOverrides.horizontalSizeClass = horizontal
        window.layoutIfNeeded()
    }

    func testBackActionObserverTraitChangeReentryPreservesExactOwnership() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "split navigation bar requires a hosted window scene") }
        let compactFrame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let regularFrame = CGRect(x: 0, y: 0, width: 1100, height: 800)
        let stub = RouteHatchBackStub()
        let session = try boot("SPLIT_BACK_GUARD", in: scene, frame: compactFrame, horizontal: .compact, natives: stub)
        let host = session.presenter.navigationHost
        until("collapsed split root settled") {
            host.split?.list.topViewController?.viewIfLoaded?.window != nil && !host.transitioning
        }
        let columns = try XCTUnwrap(host.split)
        session.presenter.press(try XCTUnwrap(node("open-split-detail")).id)
        until("detail pushed in collapsed split") {
            columns.nested && columns.detailRoutes.count == 1 && columns.list.transitionCoordinator == nil
                && columns.detail.transitionCoordinator == nil && !host.transitioning
        }
        let detail = try XCTUnwrap(columns.detailRoutes.first)
        let testWindow = try XCTUnwrap(window)

        resizeSplitWindow(testWindow, frame: regularFrame, horizontal: .regular)
        until("split expanded before trait re-entry probe") {
            !columns.controller.isCollapsed && !columns.nested && !columns.adapting
                && !host.splitRecordsPending && detail.navigationItem.backAction == nil
        }

        testWindow.overrideUserInterfaceStyle = .light
        testWindow.updateTraitsIfNeeded()
        var traitReentryFired = false
        var sawDeferredProjection = false
        let observer = detail.navigationItem.observe(\.backAction, options: []) { [weak testWindow, weak detail] item, _ in
            guard !traitReentryFired, item.backAction != nil, let testWindow, let detail else { return }
            traitReentryFired = true
            let beforeEpoch = detail.prepareEpoch
            testWindow.overrideUserInterfaceStyle = .dark
            testWindow.updateTraitsIfNeeded()
            if detail.prepareEpoch != beforeEpoch && detail.pendingBackProjection != nil {
                sawDeferredProjection = true
            }
        }
        defer { observer.invalidate() }

        resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
        until("split collapsed with trait re-entry observer") {
            columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending
                && detail.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
        }
        XCTAssertTrue(traitReentryFired)
        XCTAssertTrue(sawDeferredProjection, "observer trait update must have synchronously re-entered prepareRoutes and queued pendingBackProjection")
        XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, false,
                       "synchronous trait-change re-entry during backAction write must not misclassify Exact's action as hatch-owned")
        XCTAssertEqual(detail.projectedBackAction?.owns(detail.navigationItem.backAction), true)

        resizeSplitWindow(testWindow, frame: regularFrame, horizontal: .regular)
        until("split re-expanded clearing Exact backAction") {
            !columns.controller.isCollapsed && !columns.nested && !columns.adapting
                && !host.splitRecordsPending && detail.navigationItem.backAction == nil
        }
        resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
        until("split re-collapsed restoring Exact backAction") {
            columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending
                && detail.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
        }
        XCTAssertEqual(detail.projectedBackAction?.owns(detail.navigationItem.backAction), true)
    }

    func testBackActionObserverNestedProjectBackActionInstallAndClear() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        let session = try boot("NAV_BACK_GUARD", in: scene, frame: CGRect(x: 0, y: 0, width: 393, height: 852), natives: stub)
        let host = session.presenter.navigationHost
        let tabs = try XCTUnwrap(host.tabController)
        session.presenter.press(try XCTUnwrap(node("tab-sessions")).id)
        until("sessions tab selected") { tabs.selectedIndex == 1 && host.primaryNavigation != nil }
        let nav = try XCTUnwrap(tabs.selectedViewController as? UINavigationController)
        session.presenter.press(try XCTUnwrap(node("open-detail")).id)
        until("detail pushed") {
            nav.viewControllers.count == 2 && nav.transitionCoordinator == nil && !host.transitioning
        }
        let detail = try XCTUnwrap(nav.topViewController as? RouteController)

        host.projectBackAction(detail, canGoBack: true, ownsBack: false)
        XCTAssertNil(detail.navigationItem.backAction)
        var nestedClearFired = false
        let clearObserver = detail.navigationItem.observe(\.backAction, options: []) { [weak host, weak detail] item, _ in
            guard !nestedClearFired, item.backAction != nil, let host, let detail else { return }
            nestedClearFired = true
            host.projectBackAction(detail, canGoBack: true, ownsBack: false)
        }
        host.projectBackAction(detail, canGoBack: true, ownsBack: true)
        clearObserver.invalidate()
        XCTAssertTrue(nestedClearFired)
        XCTAssertNil(detail.navigationItem.backAction, "deferred nested clear must remove Exact's newly installed action")
        XCTAssertEqual(detail.projectedBackAction?.active, false)
        XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, false)
        XCTAssertNil(detail.projectedBackAction?.exactAction)

        host.projectBackAction(detail, canGoBack: true, ownsBack: true)
        XCTAssertEqual(detail.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID)
        var nestedInstallFired = false
        let installObserver = detail.navigationItem.observe(\.backAction, options: []) { [weak host, weak detail] item, _ in
            guard !nestedInstallFired, item.backAction == nil, let host, let detail else { return }
            nestedInstallFired = true
            host.projectBackAction(detail, canGoBack: true, ownsBack: true)
        }
        host.projectBackAction(detail, canGoBack: true, ownsBack: false)
        installObserver.invalidate()
        XCTAssertTrue(nestedInstallFired)
        XCTAssertEqual(detail.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID,
                       "deferred nested install must restore Exact's action")
        XCTAssertEqual(detail.projectedBackAction?.active, true)
        XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, false)
        XCTAssertEqual(detail.projectedBackAction?.owns(detail.navigationItem.backAction), true)

        host.projectBackAction(detail, canGoBack: true, ownsBack: false)
        XCTAssertNil(detail.navigationItem.backAction, "Exact must still own and clear the action installed by the deferred pass")
    }

    func testMovingAppearanceNoneBetweenBackButtonAndHeaderPreservesHatchHidesBack() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        var builtRoute = false
        stub.onRoute = { event, controller, _ in
            guard let vc = controller as? RouteController, vc.node.id == 9301, event == .built else { return }
            builtRoute = true
            vc.navigationItem.hidesBackButton = false
        }
        let session = try boot("NAV_BACK_GUARD", in: scene, frame: CGRect(x: 0, y: 0, width: 393, height: 852), natives: stub)
        let host = session.presenter.navigationHost
        let tabs = try XCTUnwrap(host.tabController)
        session.presenter.press(try XCTUnwrap(node("tab-sessions")).id)
        until("sessions tab selected") { tabs.selectedIndex == 1 && host.primaryNavigation != nil }
        let nav = try XCTUnwrap(tabs.selectedViewController as? UINavigationController)
        until("sessions root settled") {
            nav.viewControllers.count == 1 && nav.transitionCoordinator == nil && !host.transitioning
        }

        let panel = try XCTUnwrap(session.presenter.views.values.first { $0.props["id"] == "panel-sessions" })
        let appNode = try XCTUnwrap(node("app"))
        let existingChildren = (host.logicalChildren[panel.id] ?? []).map(Int.init)
        session.presenter.apply(wireBatch([
            ["op": "create", "id": 9301, "kind": "view", "props": ["navigationKey": "move-authored"]],
            ["op": "create", "id": 9302, "kind": "view", "props": ["semanticTag": "header"]],
            ["op": "create", "id": 9303, "kind": "button", "props": ["id": "back"], "handlers": ["press"]],
            ["op": "style", "id": 9303, "style": ["appearance": "none", "written": ["appearance"]]],
            ["op": "create", "id": 9304, "kind": "text", "props": ["text": "Authored Move", "accessibilityRole": "heading"]],
            ["op": "children", "id": 9302, "ids": [9303, 9304]],
            ["op": "children", "id": 9301, "ids": [9302]],
            ["op": "children", "id": Int(panel.id), "ids": existingChildren + [9301]],
            ["op": "props", "id": Int(appNode.id), "set": ["navigationKey": "move-authored"], "clear": []],
        ]))
        until("authored-Back route pushed") {
            (nav.topViewController as? RouteController)?.node.id == 9301 && nav.transitionCoordinator == nil && builtRoute
        }
        let route = try XCTUnwrap(nav.topViewController as? RouteController)
        XCTAssertFalse(route.navigationItem.hidesBackButton)
        XCTAssertNil(route.navigationItem.backAction)

        // Move appearance="none" from the Back button up to the <header>: Back stays authored throughout.
        session.presenter.apply(wireBatch([
            ["op": "style", "id": 9303, "style": ["appearance": "auto", "written": []]],
            ["op": "style", "id": 9302, "style": ["appearance": "none", "written": ["appearance"]]],
        ]))
        until("whole-header opt-out hid bar") { nav.isNavigationBarHidden }
        XCTAssertNil(route.navigationItem.backAction, "moving appearance=none to <header> must not install Exact backAction")
        XCTAssertFalse(route.navigationItem.hidesBackButton)
        XCTAssertEqual(route.projectedHidesBack, true)

        // Move appearance="none" back from <header> to the Back button: .built hidesBackButton = false must survive.
        session.presenter.apply(wireBatch([
            ["op": "style", "id": 9302, "style": ["appearance": "auto", "written": []]],
            ["op": "style", "id": 9303, "style": ["appearance": "none", "written": ["appearance"]]],
        ]))
        until("bar restored after moving appearance=none back to button") { !nav.isNavigationBarHidden }
        XCTAssertFalse(route.navigationItem.hidesBackButton, "moving appearance=none back from <header> to #back must preserve hatch hidesBackButton = false")
        XCTAssertNil(route.navigationItem.backAction)
    }

    func testDisablingBackWithSynchronousAppearanceChangeDeliversSingleChangedHatch() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        var recording = false
        var changedCount = 0
        let session = try boot("NAV_BACK_GUARD", in: scene, frame: CGRect(x: 0, y: 0, width: 393, height: 852), natives: stub)
        let host = session.presenter.navigationHost
        let tabs = try XCTUnwrap(host.tabController)
        session.presenter.press(try XCTUnwrap(node("tab-sessions")).id)
        until("sessions tab selected") { tabs.selectedIndex == 1 && host.primaryNavigation != nil }
        let nav = try XCTUnwrap(tabs.selectedViewController as? UINavigationController)
        session.presenter.press(try XCTUnwrap(node("open-detail")).id)
        until("detail pushed with Exact backAction") {
            nav.viewControllers.count == 2 && nav.transitionCoordinator == nil && !host.transitioning
                && (nav.topViewController as? RouteController)?.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
        }
        let detail = try XCTUnwrap(nav.topViewController as? RouteController)
        let testWindow = try XCTUnwrap(window)
        let toggleDisabled = try XCTUnwrap(node("detail-toggle-disabled"))
        let detailHeader = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)

        // Add a BadgeFace-painted trailing button whose `BarSource` carries `darkScheme` so any stale
        // pre-trait `HeaderShape` on outer `prepareRoutes` would revert the bar item and fire a duplicate hatch.
        let existingHeaderKids = (host.logicalChildren[detailHeader.id] ?? detailHeader.authoredChildNodes.map(\.id)).map(Int.init)
        session.presenter.apply(wireBatch([
            ["op": "create", "id": 9451, "kind": "button", "props": ["testId": "detail-badge-pill"], "handlers": ["press"]],
            ["op": "create", "id": 9452, "kind": "view", "style": [
                "background_color": [[255, 0, 0, 255], [0, 0, 255, 255]],
            ]],
            ["op": "create", "id": 9453, "kind": "text", "props": ["text": "AB"]],
            ["op": "children", "id": 9452, "ids": [9453]],
            ["op": "children", "id": 9451, "ids": [9452]],
            ["op": "children", "id": Int(detailHeader.id), "ids": existingHeaderKids + [9451]],
        ]))
        testWindow.overrideUserInterfaceStyle = .light
        testWindow.updateTraitsIfNeeded()
        until("light-mode BadgeFace trailing item projected") {
            detail.projectedSource?.trailing.contains(where: { $0.contains("AB|") && $0.contains("|false|") }) == true
        }
        var changedActions: [UIAction?] = []
        stub.onRoute = { event, controller, _ in
            guard recording, event == .changed,
                  let vc = controller as? RouteController,
                  vc.node.props["testId"] == "route-detail" else { return }
            changedCount += 1
            changedActions.append(vc.navigationItem.backAction)
        }

        // .prior KVO observer changes appearance before UIKit clears backAction: hatch must wait for
        // the settled nil action, keep the fresh dark BadgeFace, and run exactly once.
        var priorReentryVerified = false
        let priorObserver = detail.navigationItem.observe(\.backAction, options: [.prior]) { [weak testWindow, weak detail] _, change in
            guard change.isPrior, !priorReentryVerified, let testWindow, let detail else { return }
            let beforeEpoch = detail.prepareEpoch
            testWindow.overrideUserInterfaceStyle = .dark
            testWindow.updateTraitsIfNeeded()
            if detail.prepareEpoch != beforeEpoch && detail.pendingBackProjection != nil {
                priorReentryVerified = true
            }
        }
        defer { priorObserver.invalidate() }

        recording = true
        session.presenter.press(toggleDisabled.id)
        until("disabling Back cleared backAction and hid Back button") {
            detail.navigationItem.backAction == nil && detail.navigationItem.hidesBackButton
        }
        priorObserver.invalidate()
        XCTAssertTrue(priorReentryVerified, ".prior observer must have synchronously re-entered prepareRoutes")
        XCTAssertEqual(changedCount, 1, "disabling Back with .prior trait re-entry must deliver routeHatch(.changed) once")
        XCTAssertEqual(changedActions.count, 1)
        let recordedAction = try XCTUnwrap(changedActions.first)
        XCTAssertNil(recordedAction, "routeHatch(.changed) must see the cleared nil backAction, never the stale pre-clear action")
        XCTAssertEqual(detail.projectedSource?.trailing.contains(where: { $0.contains("AB|") && $0.contains("|true|") }), true,
                       "outer prepareRoutes must keep the dark-mode BadgeFace after synchronous trait re-entry")

        // Post-KVO observer toggles back to light mode when re-enabling Back: delivers .changed once with fresh light BadgeFace.
        changedCount = 0
        changedActions = []
        var postReentryVerified = false
        let postObserver = detail.navigationItem.observe(\.backAction, options: []) { [weak testWindow, weak detail] item, _ in
            guard !postReentryVerified, item.backAction != nil, let testWindow, let detail else { return }
            let beforeEpoch = detail.prepareEpoch
            testWindow.overrideUserInterfaceStyle = .light
            testWindow.updateTraitsIfNeeded()
            if detail.prepareEpoch != beforeEpoch && detail.pendingBackProjection != nil {
                postReentryVerified = true
            }
        }
        defer { postObserver.invalidate() }

        session.presenter.press(toggleDisabled.id)
        until("re-enabling Back restored Exact backAction") {
            detail.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID && !detail.navigationItem.hidesBackButton
        }
        XCTAssertTrue(postReentryVerified, "post-KVO observer must have synchronously re-entered prepareRoutes")
        XCTAssertEqual(changedCount, 1, "re-enabling Back with post-KVO trait re-entry must deliver routeHatch(.changed) once")
        XCTAssertEqual(changedActions.first??.identifier, NavigationHost.exactBackActionID)
        XCTAssertEqual(detail.projectedSource?.trailing.contains(where: { $0.contains("AB|") && $0.contains("|false|") }), true,
                       "outer prepareRoutes must keep the light-mode BadgeFace after synchronous trait re-entry")
    }

    func testPriorObserverWriteAndMultiPassOverflowPreserveOwnershipAndConvergence() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "split navigation bar requires a hosted window scene") }
        let compactFrame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let regularFrame = CGRect(x: 0, y: 0, width: 1100, height: 800)
        let stub = RouteHatchBackStub()
        let session = try boot("SPLIT_BACK_GUARD", in: scene, frame: regularFrame, horizontal: .regular, natives: stub)
        let host = session.presenter.navigationHost
        until("expanded split settled") {
            host.split != nil && host.split?.controller.isCollapsed == false && !host.transitioning
        }
        let columns = try XCTUnwrap(host.split)
        session.presenter.press(try XCTUnwrap(node("open-split-detail")).id)
        until("detail shown in expanded split") {
            columns.detailRoutes.count == 1 && !columns.nested && !columns.adapting && !host.transitioning
        }
        let detail = try XCTUnwrap(columns.detailRoutes.first)
        let testWindow = try XCTUnwrap(window)

        // .prior observer writes a custom action before UIKit completes Exact's outer install;
        // Exact's action survives so Exact must retain ownership and clear it on re-expand.
        var priorWroteCustom = false
        let priorWriter = detail.navigationItem.observe(\.backAction, options: [.prior]) { item, change in
            guard change.isPrior, !priorWroteCustom else { return }
            priorWroteCustom = true
            item.backAction = UIAction(title: "PriorCustom") { _ in }
        }
        resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
        until("split collapsed with .prior writer") {
            columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending
                && detail.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
        }
        priorWriter.invalidate()
        XCTAssertTrue(priorWroteCustom)
        XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, false)
        XCTAssertEqual(detail.projectedBackAction?.owns(detail.navigationItem.backAction), true)

        resizeSplitWindow(testWindow, frame: regularFrame, horizontal: .regular)
        until("re-expanding cleared Exact backAction despite .prior write") {
            !columns.controller.isCollapsed && !columns.nested && !columns.adapting && !host.splitRecordsPending
                && detail.navigationItem.backAction == nil
        }

        // Finite observer chain exceeding the 8-pass synchronous cap carries the final clear to the next turn.
        var toggles = 0
        let chainObserver = detail.navigationItem.observe(\.backAction, options: []) { [weak host, weak detail] item, _ in
            guard toggles < 9, let host, let detail else { return }
            toggles += 1
            let wantActive = item.backAction == nil
            host.projectBackAction(detail, canGoBack: true, ownsBack: wantActive)
        }
        host.projectBackAction(detail, canGoBack: true, ownsBack: true)
        XCTAssertEqual(toggles, 9, "observer must have requested the 9th pass synchronously")
        XCTAssertEqual(detail.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID,
                       "the 9th toggle must defer to the next main-queue turn rather than clearing synchronously")
        until("overflow pass converged on next main-queue turn") {
            toggles == 9 && detail.navigationItem.backAction == nil && detail.projectedBackAction?.active == false
        }
        chainObserver.invalidate()

        // A newer no-op split projection must cancel any queued overflow clear before the next turn fires.
        resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
        until("split re-collapsed with Exact backAction") {
            columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending
                && detail.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
        }
        host.projectBackAction(detail, canGoBack: true, ownsBack: false)
        XCTAssertNil(detail.navigationItem.backAction)
        toggles = 0
        let cancelObserver = detail.navigationItem.observe(\.backAction, options: []) { [weak host, weak detail] item, _ in
            guard toggles < 9, let host, let detail else { return }
            toggles += 1
            host.projectBackAction(detail, canGoBack: true, ownsBack: item.backAction == nil)
        }
        host.projectBackAction(detail, canGoBack: true, ownsBack: true)
        cancelObserver.invalidate()
        XCTAssertEqual(toggles, 9)
        XCTAssertNotNil(detail.navigationItem.backAction)
        // Confirming the already-active collapsed split posture advances requestEpoch with no setter write.
        host.syncSplitBack(columns)
        let drained = expectation(description: "main turn drained after cancelled overflow")
        DispatchQueue.main.async { drained.fulfill() }
        wait(for: [drained], timeout: 2)
        XCTAssertEqual(detail.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID,
                       "newer no-op syncSplitBack must cancel the queued overflow clear")
    }

    func testWholeHeaderAndButtonAppearanceNoneWithMultipleHeadingsPreservesAuthoredBack() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        let session = try boot("NAV_BACK_GUARD", in: scene, frame: CGRect(x: 0, y: 0, width: 393, height: 852), natives: stub)
        let host = session.presenter.navigationHost
        let tabs = try XCTUnwrap(host.tabController)
        session.presenter.press(try XCTUnwrap(node("tab-sessions")).id)
        until("sessions tab selected") { tabs.selectedIndex == 1 && host.primaryNavigation != nil }
        let nav = try XCTUnwrap(tabs.selectedViewController as? UINavigationController)
        until("sessions root settled") {
            nav.viewControllers.count == 1 && nav.transitionCoordinator == nil && !host.transitioning
        }

        let panel = try XCTUnwrap(session.presenter.views.values.first { $0.props["id"] == "panel-sessions" })
        let appNode = try XCTUnwrap(node("app"))
        let existingChildren = (host.logicalChildren[panel.id] ?? []).map(Int.init)
        session.presenter.apply(wireBatch([
            ["op": "create", "id": 9401, "kind": "view", "props": ["navigationKey": "multi-heading-authored"]],
            ["op": "create", "id": 9402, "kind": "view", "props": ["semanticTag": "header"]],
            ["op": "style", "id": 9402, "style": ["appearance": "none", "written": ["appearance"]]],
            ["op": "create", "id": 9403, "kind": "button", "props": ["id": "back"], "handlers": ["press"]],
            ["op": "create", "id": 9404, "kind": "text", "props": ["text": "Primary Heading", "accessibilityRole": "heading"]],
            ["op": "children", "id": 9402, "ids": [9403, 9404]],
            ["op": "children", "id": 9401, "ids": [9402]],
            ["op": "children", "id": Int(panel.id), "ids": existingChildren + [9401]],
            ["op": "props", "id": Int(appNode.id), "set": ["navigationKey": "multi-heading-authored"], "clear": []],
        ]))
        until("whole-header appearance=none route pushed") {
            (nav.topViewController as? RouteController)?.node.id == 9401 && nav.transitionCoordinator == nil && !host.transitioning
        }
        let route = try XCTUnwrap(nav.topViewController as? RouteController)
        XCTAssertTrue(nav.isNavigationBarHidden)
        XCTAssertTrue(route.navigationItem.hidesBackButton)
        XCTAssertNil(route.navigationItem.backAction)

        // Add a second heading inside <header appearance="none">: HeaderRule returns nil, but #back stays authored.
        session.presenter.apply(wireBatch([
            ["op": "create", "id": 9405, "kind": "text", "props": ["text": "Secondary Heading", "accessibilityRole": "heading"]],
            ["op": "children", "id": 9402, "ids": [9403, 9404, 9405]],
        ]))
        until("second heading mounted under opted-out header") {
            session.presenter.views[9405]?.superview != nil
        }
        XCTAssertTrue(nav.isNavigationBarHidden)
        XCTAssertTrue(route.navigationItem.hidesBackButton)
        XCTAssertNil(route.navigationItem.backAction)
        XCTAssertEqual(route.projectedSource?.authoredBack, true)

        // Move appearance="none" from <header> onto #back while keeping BOTH headings (both visible and hidden bar):
        // #back's explicit opt-out must still keep authoredBack == true, hidesBackButton == true, backAction == nil.
        session.presenter.apply(wireBatch([
            ["op": "style", "id": 9402, "style": ["appearance": "auto", "written": []]],
            ["op": "style", "id": 9403, "style": ["appearance": "none", "written": ["appearance"]]],
        ]))
        until("two-heading header with button appearance=none synced") {
            !nav.isNavigationBarHidden && route.projectedSource?.bar != .hidden
        }
        XCTAssertEqual(route.projectedSource?.authoredBack, true, "explicit appearance=none on #back must stay authored even with two headings")
        XCTAssertTrue(route.navigationItem.hidesBackButton)
        XCTAssertNil(route.navigationItem.backAction)

        session.presenter.apply(wireBatch([
            ["op": "props", "id": 9401, "set": ["navigationBar": "none"], "clear": []],
        ]))
        until("two-heading route hid bar") { nav.isNavigationBarHidden }
        // Move appearance="none" onto an intermediate wrapper around #back while keeping both headings.
        session.presenter.apply(wireBatch([
            ["op": "style", "id": 9403, "style": ["appearance": "auto", "written": []]],
            ["op": "create", "id": 9406, "kind": "view"],
            ["op": "style", "id": 9406, "style": ["appearance": "none", "written": ["appearance"]]],
            ["op": "children", "id": 9406, "ids": [9403]],
            ["op": "children", "id": 9402, "ids": [9406, 9404, 9405]],
            ["op": "props", "id": 9401, "set": ["navigationBar": "auto"], "clear": []],
        ]))
        until("two-heading ancestor appearance=none synced") {
            !nav.isNavigationBarHidden && session.presenter.views[9406]?.superview != nil
        }
        XCTAssertEqual(route.projectedSource?.authoredBack, true)
        XCTAssertTrue(route.navigationItem.hidesBackButton)
        XCTAssertNil(route.navigationItem.backAction)

        // Single-heading header with #back as a tab inside an appearance="none" tablist must agree across bar visibility flips.
        session.presenter.apply(wireBatch([
            ["op": "create", "id": 9411, "kind": "view", "props": ["navigationKey": "tablist-back-consistency"]],
            ["op": "create", "id": 9412, "kind": "view", "props": ["semanticTag": "header"]],
            ["op": "create", "id": 9413, "kind": "text", "props": ["text": "Segmented Header", "accessibilityRole": "heading"]],
            ["op": "create", "id": 9414, "kind": "view", "props": ["accessibilityRole": "tablist"]],
            ["op": "style", "id": 9414, "style": ["appearance": "none", "written": ["appearance"]]],
            ["op": "create", "id": 9415, "kind": "button", "props": ["id": "back", "accessibilityRole": "tab"], "handlers": ["press"]],
            ["op": "create", "id": 9416, "kind": "text", "props": ["text": "Tab A"]],
            ["op": "children", "id": 9415, "ids": [9416]],
            ["op": "children", "id": 9414, "ids": [9415]],
            ["op": "children", "id": 9412, "ids": [9413, 9414]],
            ["op": "children", "id": 9411, "ids": [9412]],
            ["op": "children", "id": Int(panel.id), "ids": existingChildren + [9401, 9411]],
            ["op": "props", "id": Int(appNode.id), "set": ["navigationKey": "tablist-back-consistency"], "clear": []],
        ]))
        until("tablist-back route pushed with visible bar") {
            (nav.topViewController as? RouteController)?.node.id == 9411 && nav.transitionCoordinator == nil && !host.transitioning
        }
        let tablistRoute = try XCTUnwrap(nav.topViewController as? RouteController)
        XCTAssertEqual(tablistRoute.projectedSource?.authoredBack, false)
        XCTAssertFalse(tablistRoute.navigationItem.hidesBackButton)
        XCTAssertEqual(tablistRoute.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID)

        session.presenter.apply(wireBatch([
            ["op": "props", "id": 9411, "set": ["navigationBar": "none"], "clear": []],
        ]))
        until("tablist-back route hid bar") { nav.isNavigationBarHidden }
        XCTAssertEqual(tablistRoute.projectedSource?.authoredBack, false,
                       "hiding the bar must keep the same authoredBack decision as HeaderShape.init")
        XCTAssertFalse(tablistRoute.navigationItem.hidesBackButton)
        XCTAssertEqual(tablistRoute.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID)
    }

    func testHeldBatchDuringSplitCollapseReconcilesHeaderFamilyAndDisabledBackAtomically() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "split navigation bar requires a hosted window scene") }
        let compactFrame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let regularFrame = CGRect(x: 0, y: 0, width: 1100, height: 800)

        // 1. Held batch adding header font_family during split collapse must initialize titleInk.saved cleanly
        // so removing font_family later restores the original unbranded appearance.
        do {
            let stub = RouteHatchBackStub()
            let session = try boot("SPLIT_BACK_GUARD", in: scene, frame: regularFrame, horizontal: .regular, natives: stub)
            let host = session.presenter.navigationHost
            until("expanded split root settled") {
                host.split != nil && host.split?.controller.isCollapsed == false && !host.transitioning
            }
            let columns = try XCTUnwrap(host.split)
            session.presenter.press(try XCTUnwrap(node("open-split-detail")).id)
            until("detail shown in expanded split") {
                columns.detailRoutes.count == 1 && !columns.nested && !columns.adapting && !host.transitioning
            }
            let detail = try XCTUnwrap(columns.detailRoutes.first)
            let headerNode = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            headerNode.text?.catalog[99] = TextEngine.installedFaces("Georgia")
            XCTAssertFalse(detail.titleInk.hasHeaderFamily)
            XCTAssertNil(detail.navigationItem.standardAppearance)

            let testWindow = try XCTUnwrap(window)
            let previousWillChange = columns.columnsWillChange
            var appliedWhileAdapting = false
            columns.columnsWillChange = {
                previousWillChange()
                guard !appliedWhileAdapting else { return }
                appliedWhileAdapting = true
                XCTAssertTrue(columns.adapting, "batch must apply inside UIKit's split collapse question")
                session.presenter.apply(wireBatch([
                    ["op": "style", "id": Int(headerNode.id), "style": ["font_family": 99, "written": ["font_family"]]],
                ]))
                XCTAssertTrue(host.pendingSync, "font_family batch during collapse must be held for runHeldSync")
                XCTAssertFalse(detail.titleInk.hasHeaderFamily, "held batch must not project header family while adapting")
            }
            resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
            columns.columnsWillChange = previousWillChange
            XCTAssertTrue(appliedWhileAdapting, "collapse must invoke columnsWillChange while adapting")

            until("held font_family and collapsed split settled") {
                columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending && !host.pendingSync
                    && (detail.navigationItem.standardAppearance?.titleTextAttributes[.font] as? UIFont)?.familyName == "Georgia"
            }
            XCTAssertTrue(detail.titleInk.hasHeaderFamily)
            XCTAssertEqual(detail.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID)

            session.presenter.apply(wireBatch([
                ["op": "style", "id": Int(headerNode.id), "style": ["written": []]],
            ]))
            until("removing font_family restored unbranded appearance") {
                !detail.titleInk.hasHeaderFamily && detail.navigationItem.standardAppearance == nil
            }
            XCTAssertNil(detail.navigationItem.standardAppearance,
                         "titleInk.saved must not be poisoned by syncSplitBack before prepareRoutes")
            endCurrentSession()
        }

        // 2. Held batch disabling #back during split collapse must never install backAction or fire a contradictory .changed hatch.
        do {
            let stub = RouteHatchBackStub()
            var recording = false
            var observedDuringCollapse: [(event: RouteHatchEvent, hadBackAction: Bool, hidesBack: Bool)] = []
            stub.onRoute = { event, controller, _ in
                guard recording, let vc = controller as? RouteController, vc.node.props["testId"] == "route-detail" else { return }
                observedDuringCollapse.append((event, vc.navigationItem.backAction != nil, vc.navigationItem.hidesBackButton))
            }
            let session = try boot("SPLIT_BACK_GUARD", in: scene, frame: regularFrame, horizontal: .regular, natives: stub)
            let host = session.presenter.navigationHost
            until("expanded split root 2 settled") {
                host.split != nil && host.split?.controller.isCollapsed == false && !host.transitioning
            }
            let columns = try XCTUnwrap(host.split)
            session.presenter.press(try XCTUnwrap(node("open-split-detail")).id)
            until("detail 2 shown in expanded split") {
                columns.detailRoutes.count == 1 && !columns.nested && !columns.adapting && !host.transitioning
            }
            let detail = try XCTUnwrap(columns.detailRoutes.first)
            let splitBackNode = try XCTUnwrap(node("split-back"))
            let testWindow = try XCTUnwrap(window)

            recording = true
            let previousWillChange = columns.columnsWillChange
            var appliedWhileAdapting = false
            columns.columnsWillChange = {
                previousWillChange()
                guard !appliedWhileAdapting else { return }
                appliedWhileAdapting = true
                XCTAssertTrue(columns.adapting)
                session.presenter.apply(wireBatch([
                    ["op": "props", "id": Int(splitBackNode.id), "set": ["disabled": "true"], "clear": []],
                ]))
                XCTAssertTrue(host.pendingSync)
            }
            resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
            columns.columnsWillChange = previousWillChange
            XCTAssertTrue(appliedWhileAdapting)

            until("held Back disable and collapse settled") {
                columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending && !host.pendingSync
                    && detail.projectedBackAction?.allowed == false
            }
            XCTAssertNil(detail.navigationItem.backAction, "disabled Back must never receive Exact backAction on collapse")
            XCTAssertTrue(detail.navigationItem.hidesBackButton)
            XCTAssertTrue(observedDuringCollapse.contains(where: { $0.event == .changed && !$0.hadBackAction && $0.hidesBack }),
                          "routeHatch(.changed) must run once Back is disabled (\(observedDuringCollapse))")
            XCTAssertFalse(observedDuringCollapse.contains(where: \.hadBackAction),
                           "routeHatch must never observe a premature Exact backAction before runHeldSync reconciles disabled Back")
            endCurrentSession()
        }
    }

    func testRetainedOriginalWrapperAndOverflowHeaderFamilyReapplication() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "split navigation bar requires a hosted window scene") }
        let compactFrame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let regularFrame = CGRect(x: 0, y: 0, width: 1100, height: 800)

        let stub = RouteHatchBackStub()
        var setMenloOnChanged = false
        var changedSeen = false
        stub.onRoute = { event, controller, _ in
            guard setMenloOnChanged, event == .changed,
                  let vc = controller as? RouteController,
                  vc.node.props["testId"] == "route-detail" else { return }
            changedSeen = true
            let custom = UINavigationBarAppearance()
            custom.configureWithDefaultBackground()
            custom.titleTextAttributes = [.font: UIFont(name: "Menlo-Regular", size: 17) ?? UIFont.monospacedSystemFont(ofSize: 17, weight: .regular)]
            vc.navigationItem.standardAppearance = custom
        }
        let session = try boot("SPLIT_BACK_GUARD", in: scene, frame: regularFrame, horizontal: .regular, natives: stub)
        let host = session.presenter.navigationHost
        until("expanded split settled") {
            host.split != nil && host.split?.controller.isCollapsed == false && !host.transitioning
        }
        let columns = try XCTUnwrap(host.split)
        session.presenter.press(try XCTUnwrap(node("open-split-detail")).id)
        until("detail shown in expanded split") {
            columns.detailRoutes.count == 1 && !columns.nested && !columns.adapting && !host.transitioning
        }
        let detail = try XCTUnwrap(columns.detailRoutes.first)
        let headerNode = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
        headerNode.text?.catalog[99] = TextEngine.installedFaces("Georgia")
        session.presenter.apply(wireBatch([
            ["op": "style", "id": Int(headerNode.id), "style": ["font_family": 99, "written": ["font_family"]]],
        ]))
        until("Georgia header family projected") {
            (detail.navigationItem.standardAppearance?.titleTextAttributes[.font] as? UIFont)?.familyName == "Georgia"
        }

        // Deferred 9-pass overflow hatch must reapply the route's authored Georgia header family after hatch writes Menlo.
        setMenloOnChanged = true
        var toggles = 0
        let overflowObserver = detail.navigationItem.observe(\.backAction, options: []) { [weak host, weak detail] item, _ in
            guard toggles < 9, let host, let detail else { return }
            toggles += 1
            host.projectBackAction(detail, canGoBack: true, ownsBack: item.backAction == nil)
        }
        host.projectBackAction(detail, canGoBack: true, ownsBack: true)
        until("overflow hatch ran and reapplied Georgia") {
            toggles == 9 && detail.navigationItem.backAction == nil && changedSeen
        }
        overflowObserver.invalidate()
        setMenloOnChanged = false
        XCTAssertEqual((detail.navigationItem.standardAppearance?.titleTextAttributes[.font] as? UIFont)?.familyName, "Georgia",
                       "overflow deferred hatch must reapply authored header font family after hatch customization")

        // Post-KVO wrapper that retains Exact's original action and reuses exactBackActionID must survive split expansion.
        let testWindow = try XCTUnwrap(window)
        var retainedOriginal: UIAction?
        var wrapped = false
        let wrapperObserver = detail.navigationItem.observe(\.backAction, options: []) { item, _ in
            guard !wrapped, let original = item.backAction else { return }
            wrapped = true
            retainedOriginal = original
            item.backAction = UIAction(title: "Wrapped", identifier: NavigationHost.exactBackActionID) { _ in
                _ = original
            }
        }
        resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
        until("collapsed split installed and observer wrapped backAction") {
            columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending && wrapped
        }
        wrapperObserver.invalidate()
        XCTAssertEqual(detail.navigationItem.backAction?.title, "Wrapped")
        XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, true)

        resizeSplitWindow(testWindow, frame: regularFrame, horizontal: .regular)
        until("expanded split settled") {
            !columns.controller.isCollapsed && !columns.nested && !columns.adapting && !host.splitRecordsPending
        }
        XCTAssertEqual(detail.navigationItem.backAction?.title, "Wrapped",
                       "split expansion must preserve a post-KVO wrapper even when it retains Exact's original action and reuses exactBackActionID")
        withExtendedLifetime(retainedOriginal) {}
    }

    func testHeadingCountRoundTripOnOptedOutTablistBackPreservesHatchClear() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        stub.onRoute = { event, controller, _ in
            guard event == .built, let vc = controller as? RouteController, vc.node.id == 9421 else { return }
            vc.navigationItem.backAction = nil
        }
        let session = try boot("NAV_BACK_GUARD", in: scene, frame: CGRect(x: 0, y: 0, width: 393, height: 852), natives: stub)
        let host = session.presenter.navigationHost
        let tabs = try XCTUnwrap(host.tabController)
        session.presenter.press(try XCTUnwrap(node("tab-sessions")).id)
        until("sessions tab selected") { tabs.selectedIndex == 1 && host.primaryNavigation != nil }
        let nav = try XCTUnwrap(tabs.selectedViewController as? UINavigationController)
        until("sessions root settled") {
            nav.viewControllers.count == 1 && nav.transitionCoordinator == nil && !host.transitioning
        }
        let panel = try XCTUnwrap(session.presenter.views.values.first { $0.props["id"] == "panel-sessions" })
        let appNode = try XCTUnwrap(node("app"))
        let existingChildren = (host.logicalChildren[panel.id] ?? []).map(Int.init)

        session.presenter.apply(wireBatch([
            ["op": "create", "id": 9421, "kind": "view", "props": ["navigationKey": "tablist-heading-roundtrip"]],
            ["op": "create", "id": 9422, "kind": "view", "props": ["semanticTag": "header"]],
            ["op": "create", "id": 9423, "kind": "text", "props": ["text": "Heading One", "accessibilityRole": "heading"]],
            ["op": "create", "id": 9424, "kind": "view", "props": ["accessibilityRole": "tablist"]],
            ["op": "style", "id": 9424, "style": ["appearance": "none", "written": ["appearance"]]],
            ["op": "create", "id": 9425, "kind": "button", "props": ["id": "back", "accessibilityRole": "tab"], "handlers": ["press"]],
            ["op": "create", "id": 9426, "kind": "text", "props": ["text": "Tab A"]],
            ["op": "children", "id": 9425, "ids": [9426]],
            ["op": "children", "id": 9424, "ids": [9425]],
            ["op": "children", "id": 9422, "ids": [9423, 9424]],
            ["op": "children", "id": 9421, "ids": [9422]],
            ["op": "children", "id": Int(panel.id), "ids": existingChildren + [9421]],
            ["op": "props", "id": Int(appNode.id), "set": ["navigationKey": "tablist-heading-roundtrip"], "clear": []],
        ]))
        until("route pushed and .built hatch cleared backAction") {
            (nav.topViewController as? RouteController)?.node.id == 9421 && nav.transitionCoordinator == nil && !host.transitioning
        }
        let route = try XCTUnwrap(nav.topViewController as? RouteController)
        XCTAssertEqual(route.projectedSource?.authoredBack, false)
        XCTAssertNil(route.navigationItem.backAction)

        // Adding a second heading (HeaderRule returns nil) and removing it must keep authoredBack == false and preserve nil backAction.
        session.presenter.apply(wireBatch([
            ["op": "create", "id": 9427, "kind": "text", "props": ["text": "Heading Two", "accessibilityRole": "heading"]],
            ["op": "children", "id": 9422, "ids": [9423, 9427, 9424]],
        ]))
        until("two-heading header settled") { !host.transitioning && route.projectedSource?.title == "" }
        XCTAssertEqual(route.projectedSource?.authoredBack, false,
                       "adding a second heading must not treat a tablist #back as an authored Back control")
        XCTAssertNil(route.navigationItem.backAction)

        session.presenter.apply(wireBatch([
            ["op": "children", "id": 9422, "ids": [9423, 9424]],
        ]))
        until("single-heading header restored") { !host.transitioning && route.projectedSource?.title == "Heading One" }
        XCTAssertEqual(route.projectedSource?.authoredBack, false)
        XCTAssertNil(route.navigationItem.backAction,
                     "heading-count round trip must preserve the .built hatch's explicit nil backAction")

        // A non-role text node with id="back" inside an opted-out header must not set authoredBack.
        session.presenter.apply(wireBatch([
            ["op": "create", "id": 9428, "kind": "text", "props": ["id": "back", "text": "Label Only"]],
            ["op": "style", "id": 9422, "style": ["appearance": "none", "written": ["appearance"]]],
            ["op": "children", "id": 9422, "ids": [9423, 9428]],
        ]))
        until("opted-out header with plain text #back settled") { !host.transitioning && nav.isNavigationBarHidden }
        XCTAssertEqual(route.projectedSource?.authoredBack, false,
                       "plain text id=back inside an opted-out header is not a header role")

        // Opted-out tablist and input type="search" with id="back" on the element itself must stay
        // authoredBack == false across heading-count 1 -> 2 -> 1 transitions (matching HeaderRule
        // omitting kept search/tablist).
        let optedOutControls: [(label: String, nodeID: Int, ops: [[String: Any]])] = [
            ("tablist", 9429, [
                ["op": "create", "id": 9429, "kind": "view", "props": ["id": "back", "accessibilityRole": "tablist"], "handlers": ["press"]],
                ["op": "style", "id": 9429, "style": ["appearance": "none", "written": ["appearance"]]],
                ["op": "create", "id": 9430, "kind": "button", "props": ["accessibilityRole": "tab"], "handlers": ["press"]],
                ["op": "create", "id": 9431, "kind": "text", "props": ["text": "Tab B"]],
                ["op": "children", "id": 9430, "ids": [9431]],
                ["op": "children", "id": 9429, "ids": [9430]],
            ]),
            ("search", 9432, [
                ["op": "create", "id": 9432, "kind": "input", "props": ["id": "back", "type": "search"]],
                ["op": "style", "id": 9432, "style": ["appearance": "none", "written": ["appearance"]]],
            ]),
        ]
        for control in optedOutControls {
            session.presenter.apply(wireBatch(
                [["op": "style", "id": 9422, "style": ["appearance": "auto", "written": []]]]
                + control.ops
                + [["op": "children", "id": 9422, "ids": [9423, control.nodeID]]]
            ))
            until("opted-out \(control.label) #back with one heading settled") { !host.transitioning && !nav.isNavigationBarHidden }
            XCTAssertEqual(route.projectedSource?.authoredBack, false, control.label)
            XCTAssertNil(route.navigationItem.backAction, control.label)

            session.presenter.apply(wireBatch([
                ["op": "children", "id": 9422, "ids": [9423, 9427, control.nodeID]],
            ]))
            until("opted-out \(control.label) #back with two headings settled") { !host.transitioning && route.projectedSource?.title == "" }
            XCTAssertEqual(route.projectedSource?.authoredBack, false,
                           "adding a second heading must keep authoredBack == false for an appearance:none \(control.label) with id=back")
            XCTAssertNil(route.navigationItem.backAction, control.label)

            session.presenter.apply(wireBatch([
                ["op": "children", "id": 9422, "ids": [9423, control.nodeID]],
            ]))
            until("opted-out \(control.label) #back returned to one heading") { !host.transitioning && route.projectedSource?.title == "Heading One" }
            XCTAssertEqual(route.projectedSource?.authoredBack, false, control.label)
            XCTAssertNil(route.navigationItem.backAction,
                         "heading-count 1->2->1 on opted-out \(control.label) #back must preserve .built clear")
        }

        // Whole-header appearance:none with a non-kept tablist or search id="back" must report authoredBack == true.
        for control in optedOutControls {
            session.presenter.apply(wireBatch([
                ["op": "style", "id": 9422, "style": ["appearance": "none", "written": ["appearance"]]],
                ["op": "style", "id": control.nodeID, "style": ["appearance": "auto", "written": []]],
                ["op": "children", "id": 9422, "ids": [9423, control.nodeID]],
            ]))
            XCTAssertTrue(HeaderShape.hasAuthoredBack(of: route.node, back: "back", backIsUIKits: false),
                          "whole-header appearance:none with non-kept \(control.label) id=back must be authoredBack")
        }
    }

    func testPostKVONilClearDuringSplitExpansionAndRouteControllerTitleForwarding() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "split navigation bar requires a hosted window scene") }
        let compactFrame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let regularFrame = CGRect(x: 0, y: 0, width: 1100, height: 800)

        let stub = RouteHatchBackStub()
        var clearObserver: NSKeyValueObservation?
        var observerCleared = false
        stub.onRoute = { event, controller, _ in
            guard event == .built, let vc = controller as? RouteController, vc.node.props["testId"] == "route-detail" else { return }
            clearObserver = vc.navigationItem.observe(\.backAction, options: []) { item, _ in
                guard !observerCleared, item.backAction == nil else { return }
                observerCleared = true
                item.backAction = nil
            }
        }
        let session = try boot("SPLIT_BACK_GUARD", in: scene, frame: compactFrame, horizontal: .compact, natives: stub)
        let host = session.presenter.navigationHost
        until("compact split root settled") {
            host.split != nil && host.split?.controller.isCollapsed == true && !host.transitioning
        }
        let columns = try XCTUnwrap(host.split)
        session.presenter.press(try XCTUnwrap(node("open-split-detail")).id)
        until("compact detail pushed with Exact backAction") {
            columns.detailRoutes.count == 1 && columns.nested && !columns.adapting && !host.transitioning
                && columns.detailRoutes.first?.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
        }
        let detail = try XCTUnwrap(columns.detailRoutes.first)
        let testWindow = try XCTUnwrap(window)

        // Expanding triggers Exact's clearExactBackAction; post-KVO observer explicitly assigns nil again.
        resizeSplitWindow(testWindow, frame: regularFrame, horizontal: .regular)
        until("expanded split cleared backAction and post-KVO observer ran") {
            !columns.controller.isCollapsed && !columns.nested && !columns.adapting && !host.splitRecordsPending && observerCleared
        }
        clearObserver?.invalidate()
        clearObserver = nil
        XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, true,
                       "post-KVO nil-to-nil clear during expansion must be recorded as an explicit override")

        // Re-collapsing must respect the explicit clear instead of reinstalling Exact's backAction.
        resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
        until("re-collapsed split settled") {
            columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending
        }
        XCTAssertNil(detail.navigationItem.backAction,
                     "re-collapsing split must preserve explicit post-KVO nil clear")

        // RouteController.title forwarding must match stock UIViewController across all 7 transitions
        // (including separately constructed equal long heap Strings).
        let stock = UIViewController()
        func runTitleSequence(_ vc: UIViewController) -> [String?] {
            var out: [String?] = []
            vc.title = nil
            vc.navigationItem.title = "Custom"
            vc.title = nil
            out.append(vc.navigationItem.title)
            vc.title = "Route"
            out.append(vc.navigationItem.title)
            vc.navigationItem.title = "Custom"
            vc.title = "Route"
            out.append(vc.navigationItem.title)
            let dyn1 = String(repeating: "L", count: 40)
            let dyn2 = String(repeating: "L", count: 40)
            vc.title = dyn1
            vc.navigationItem.title = "Custom"
            vc.title = dyn2
            out.append(vc.navigationItem.title)
            vc.navigationItem.title = "Custom"
            vc.title = dyn2
            out.append(vc.navigationItem.title)
            vc.title = "Changed"
            out.append(vc.navigationItem.title)
            vc.title = nil
            out.append(vc.navigationItem.title)
            return out
        }
        XCTAssertEqual(runTitleSequence(detail), runTitleSequence(stock),
                       "RouteController.title forwarding must match stock UIViewController")

        // Synchronous KVO ordering on tabBarItem.title and title observers must match stock UIViewController:
        // observers read the newly forwarded navigationItem.title and their own edits are preserved.
        func runObserverSequence(_ vc: UIViewController) -> (seenInTab: String?, finalAfterTab: String?, seenInTitle: String?, finalAfterTitle: String?) {
            vc.title = "Before"
            vc.navigationItem.title = "User"
            var seenInTab: String?
            let tabToken = vc.tabBarItem.observe(\.title, options: [.new]) { _, _ in
                seenInTab = vc.navigationItem.title
                vc.navigationItem.title = "FromTab"
            }
            vc.title = "After"
            tabToken.invalidate()
            let finalAfterTab = vc.navigationItem.title

            var seenInTitle: String?
            let titleToken = vc.observe(\.title, options: [.new]) { _, _ in
                seenInTitle = vc.navigationItem.title
                vc.navigationItem.title = "FromTitle"
            }
            vc.title = "Second"
            titleToken.invalidate()
            let finalAfterTitle = vc.navigationItem.title
            return (seenInTab, finalAfterTab, seenInTitle, finalAfterTitle)
        }
        let stockObs = runObserverSequence(UIViewController())
        let routeObs = runObserverSequence(detail)
        XCTAssertEqual(routeObs.seenInTab, stockObs.seenInTab)
        XCTAssertEqual(routeObs.finalAfterTab, stockObs.finalAfterTab)
        XCTAssertEqual(routeObs.seenInTab, "After")
        XCTAssertEqual(routeObs.finalAfterTab, "FromTab")
        XCTAssertEqual(routeObs.seenInTitle, stockObs.seenInTitle)
        XCTAssertEqual(routeObs.finalAfterTitle, stockObs.finalAfterTitle)
        XCTAssertEqual(routeObs.seenInTitle, "Second")
        XCTAssertEqual(routeObs.finalAfterTitle, "FromTitle")
    }

    func testPriorNilPlusCustomClearAsyncBuiltClearAndPriorHidesBackObserver() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "split navigation bar requires a hosted window scene") }
        let compactFrame = CGRect(x: 0, y: 0, width: 402, height: 874)
        let regularFrame = CGRect(x: 0, y: 0, width: 1100, height: 800)

        // 1. .prior observer writing nil then custom during split expansion clear is overwritten by Exact's outer nil;
        // re-collapsing must still reinstall Exact's backAction.
        do {
            let stub = RouteHatchBackStub()
            let session = try boot("SPLIT_BACK_GUARD", in: scene, frame: compactFrame, horizontal: .compact, natives: stub)
            let host = session.presenter.navigationHost
            until("compact split root settled") {
                host.split != nil && host.split?.controller.isCollapsed == true && !host.transitioning
            }
            let columns = try XCTUnwrap(host.split)
            session.presenter.press(try XCTUnwrap(node("open-split-detail")).id)
            until("compact detail pushed with Exact backAction") {
                columns.detailRoutes.count == 1 && columns.nested && !columns.adapting && !host.transitioning
                    && columns.detailRoutes.first?.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
            }
            let detail = try XCTUnwrap(columns.detailRoutes.first)
            var firedPrior = false
            let priorObserver = detail.navigationItem.observe(\.backAction, options: [.prior]) { item, change in
                guard change.isPrior, !firedPrior else { return }
                firedPrior = true
                item.backAction = nil
                item.backAction = UIAction(title: "PriorCustom") { _ in }
            }
            let testWindow = try XCTUnwrap(window)
            resizeSplitWindow(testWindow, frame: regularFrame, horizontal: .regular)
            until("expanded split cleared backAction over .prior nil+custom") {
                !columns.controller.isCollapsed && !columns.nested && !columns.adapting && !host.splitRecordsPending && firedPrior
            }
            priorObserver.invalidate()
            XCTAssertNil(detail.navigationItem.backAction)
            XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, false,
                           "Exact's outer clear must not be misattributed to a .prior observer writing nil then custom")

            resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
            until("re-collapsed split reinstalled Exact backAction") {
                columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending
                    && detail.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
            }
            endCurrentSession()
        }

        // 2. .built hatch scheduling nil-to-nil clear on next main turn while expanded must survive split collapse.
        do {
            let stub = RouteHatchBackStub()
            var asyncCleared = false
            stub.onRoute = { event, controller, _ in
                guard event == .built, let vc = controller as? RouteController, vc.node.props["testId"] == "route-detail" else { return }
                DispatchQueue.main.async {
                    vc.navigationItem.backAction = nil
                    asyncCleared = true
                }
            }
            let session = try boot("SPLIT_BACK_GUARD", in: scene, frame: regularFrame, horizontal: .regular, natives: stub)
            let host = session.presenter.navigationHost
            until("expanded split root 2 settled") {
                host.split != nil && host.split?.controller.isCollapsed == false && !host.transitioning
            }
            let columns = try XCTUnwrap(host.split)
            session.presenter.press(try XCTUnwrap(node("open-split-detail")).id)
            until("expanded detail built and async clear ran") {
                columns.detailRoutes.count == 1 && !columns.nested && !columns.adapting && !host.transitioning && asyncCleared
            }
            let detail = try XCTUnwrap(columns.detailRoutes.first)
            XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, true,
                           "external nil-to-nil write after .built returned must be tracked for route lifetime")
            let testWindow = try XCTUnwrap(window)
            resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
            until("collapsed split settled after async clear") {
                columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending
            }
            XCTAssertNil(detail.navigationItem.backAction,
                         "split collapse must preserve an explicit nil-to-nil clear performed on a later turn")
            endCurrentSession()
        }

        // 3. .prior hidesBackButton observer switching light -> dark when Back is disabled must deliver a single
        // .changed hatch with hidesBackButton == true and matching projected / projectedSource.
        do {
            let stub = RouteHatchBackStub()
            let session = try boot("NAV_BACK_GUARD", in: scene, frame: CGRect(x: 0, y: 0, width: 393, height: 852), natives: stub)
            let host = session.presenter.navigationHost
            let tabs = try XCTUnwrap(host.tabController)
            session.presenter.press(try XCTUnwrap(node("tab-sessions")).id)
            until("sessions tab selected") { tabs.selectedIndex == 1 && host.primaryNavigation != nil }
            let nav = try XCTUnwrap(tabs.selectedViewController as? UINavigationController)
            session.presenter.press(try XCTUnwrap(node("open-detail")).id)
            until("detail pushed with Exact backAction") {
                nav.viewControllers.count == 2 && nav.transitionCoordinator == nil && !host.transitioning
                    && (nav.topViewController as? RouteController)?.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
            }
            let detail = try XCTUnwrap(nav.topViewController as? RouteController)
            let testWindow = try XCTUnwrap(window)
            let detailHeader = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingHeaderKids = (host.logicalChildren[detailHeader.id] ?? detailHeader.authoredChildNodes.map(\.id)).map(Int.init)
            session.presenter.apply(wireBatch([
                ["op": "create", "id": 9471, "kind": "button", "props": ["testId": "hides-badge-pill"], "handlers": ["press"]],
                ["op": "create", "id": 9472, "kind": "view", "style": [
                    "background_color": [[255, 0, 0, 255], [0, 0, 255, 255]],
                ]],
                ["op": "create", "id": 9473, "kind": "text", "props": ["text": "HB"]],
                ["op": "children", "id": 9472, "ids": [9473]],
                ["op": "children", "id": 9471, "ids": [9472]],
                ["op": "children", "id": Int(detailHeader.id), "ids": existingHeaderKids + [9471]],
            ]))
            testWindow.overrideUserInterfaceStyle = .light
            testWindow.updateTraitsIfNeeded()
            until("light-mode hidesBack detail projected") {
                detail.projectedSource?.trailing.contains(where: { $0.contains("HB|") && $0.contains("|false|") }) == true
            }
            var observedHides: [Bool] = []
            var switchedStyle = false
            let hidesObserver = detail.navigationItem.observe(\.hidesBackButton, options: [.prior]) { _, change in
                guard change.isPrior, !switchedStyle else { return }
                switchedStyle = true
                testWindow.overrideUserInterfaceStyle = .dark
                testWindow.updateTraitsIfNeeded()
            }
            stub.onRoute = { event, controller, _ in
                guard event == .changed, let vc = controller as? RouteController, vc === detail else { return }
                observedHides.append(vc.navigationItem.hidesBackButton)
            }
            session.presenter.press(try XCTUnwrap(node("detail-toggle-disabled")).id)
            until("disabled back and dark traits settled") {
                switchedStyle && detail.navigationItem.hidesBackButton && detail.navigationItem.backAction == nil
                    && detail.projectedSource?.trailing.contains(where: { $0.contains("HB|") && $0.contains("|true|") }) == true
            }
            hidesObserver.invalidate()
            XCTAssertEqual(observedHides, [true],
                           ".prior hidesBackButton appearance switch must deliver one settled .changed hatch")
            XCTAssertEqual(detail.projected?.bar, detail.projectedSource,
                           "final hatch signature must match projectedSource")
            endCurrentSession()
        }
    }

    func testColdHatchReplayBuiltWithSynchronousAppearanceChangeDeliversBuiltOnce() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }
        let stub = RouteHatchBackStub()
        stub.hatchesConnected = false
        let session = try boot("NAV_BACK_GUARD", in: scene, frame: CGRect(x: 0, y: 0, width: 393, height: 852), natives: stub)
        let host = session.presenter.navigationHost
        let tabs = try XCTUnwrap(host.tabController)
        session.presenter.press(try XCTUnwrap(node("tab-sessions")).id)
        until("sessions tab selected before hatch connect") { tabs.selectedIndex == 1 && host.primaryNavigation != nil }
        let nav = try XCTUnwrap(tabs.selectedViewController as? UINavigationController)
        session.presenter.press(try XCTUnwrap(node("open-detail")).id)
        until("detail pushed before hatch connect") {
            nav.viewControllers.count == 2 && nav.transitionCoordinator == nil && !host.transitioning
                && (nav.topViewController as? RouteController)?.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
        }
        let detail = try XCTUnwrap(nav.topViewController as? RouteController)
        let testWindow = try XCTUnwrap(window)
        let detailHeader = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
        detailHeader.text?.catalog[99] = TextEngine.installedFaces("Georgia")
        let existingHeaderKids = (host.logicalChildren[detailHeader.id] ?? detailHeader.authoredChildNodes.map(\.id)).map(Int.init)
        session.presenter.apply(wireBatch([
            ["op": "style", "id": Int(detailHeader.id), "style": ["font_family": 99, "written": ["font_family"]]],
            ["op": "create", "id": 9461, "kind": "button", "props": ["testId": "cold-badge-pill"], "handlers": ["press"]],
            ["op": "create", "id": 9462, "kind": "view", "style": [
                "background_color": [[255, 0, 0, 255], [0, 0, 255, 255]],
            ]],
            ["op": "create", "id": 9463, "kind": "text", "props": ["text": "CD"]],
            ["op": "children", "id": 9462, "ids": [9463]],
            ["op": "children", "id": 9461, "ids": [9462]],
            ["op": "children", "id": Int(detailHeader.id), "ids": existingHeaderKids + [9461]],
        ]))
        testWindow.overrideUserInterfaceStyle = .light
        testWindow.updateTraitsIfNeeded()
        until("light-mode cold detail projected with Georgia") {
            detail.projectedSource?.trailing.contains(where: { $0.contains("CD|") && $0.contains("|false|") }) == true
                && (detail.navigationItem.standardAppearance?.titleTextAttributes[.font] as? UIFont)?.familyName == "Georgia"
        }

        var events: [RouteHatchEvent] = []
        var flippedTraits = false
        let traitObserver = detail.navigationItem.observe(\.backAction, options: []) { _, _ in
            guard !flippedTraits else { return }
            flippedTraits = true
            testWindow.overrideUserInterfaceStyle = .dark
            testWindow.updateTraitsIfNeeded()
        }
        stub.onRoute = { event, controller, _ in
            guard let vc = controller as? RouteController, vc === detail else { return }
            events.append(event)
            if event == .built {
                vc.navigationItem.backAction = nil
                // Overwrite standardAppearance AFTER nested dark-mode .changed returned:
                // outermost hatchRoute must reapply authored Georgia over Menlo.
                let custom = UINavigationBarAppearance()
                custom.configureWithDefaultBackground()
                custom.titleTextAttributes = [.font: UIFont(name: "Menlo-Regular", size: 17) ?? UIFont.monospacedSystemFont(ofSize: 17, weight: .regular)]
                vc.navigationItem.standardAppearance = custom
            }
        }
        stub.hatchesConnected = true
        host.replayHatches()
        traitObserver.invalidate()

        XCTAssertTrue(flippedTraits, "post-KVO observer must have flipped appearance synchronously during .built")
        XCTAssertEqual(events, [.built, .changed],
                       "cold hatch replay with synchronous appearance flip during .built must deliver [.built, .changed], never [.built, .built]")
        XCTAssertNil(detail.navigationItem.backAction)
        XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, true)
        XCTAssertEqual((detail.navigationItem.standardAppearance?.titleTextAttributes[.font] as? UIFont)?.familyName, "Georgia",
                       "outermost .built returning after nested .changed must reapply live authored header font family")
    }

    func testPriorHidesBackReenableAndNestedExternalBackActionClear() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }

        // 1. .prior observer on hidesBackButton re-enabling named Back + switching to dark during Exact's
        // hidesBackButton = true write must settle with hidesBackButton == false, Exact's backAction, and dark traits.
        do {
            let stub = RouteHatchBackStub()
            let session = try boot("NAV_BACK_GUARD", in: scene, frame: CGRect(x: 0, y: 0, width: 393, height: 852), natives: stub)
            let host = session.presenter.navigationHost
            let tabs = try XCTUnwrap(host.tabController)
            session.presenter.press(try XCTUnwrap(node("tab-sessions")).id)
            until("sessions tab selected") { tabs.selectedIndex == 1 && host.primaryNavigation != nil }
            let nav = try XCTUnwrap(tabs.selectedViewController as? UINavigationController)
            session.presenter.press(try XCTUnwrap(node("open-detail")).id)
            until("detail pushed with Exact backAction") {
                nav.viewControllers.count == 2 && nav.transitionCoordinator == nil && !host.transitioning
                    && (nav.topViewController as? RouteController)?.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
            }
            let detail = try XCTUnwrap(nav.topViewController as? RouteController)
            let testWindow = try XCTUnwrap(window)
            let detailHeader = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingHeaderKids = (host.logicalChildren[detailHeader.id] ?? detailHeader.authoredChildNodes.map(\.id)).map(Int.init)
            session.presenter.apply(wireBatch([
                ["op": "create", "id": 9481, "kind": "button", "props": ["testId": "reenable-pill"], "handlers": ["press"]],
                ["op": "create", "id": 9482, "kind": "view", "style": [
                    "background_color": [[255, 0, 0, 255], [0, 0, 255, 255]],
                ]],
                ["op": "create", "id": 9483, "kind": "text", "props": ["text": "RE"]],
                ["op": "children", "id": 9482, "ids": [9483]],
                ["op": "children", "id": 9481, "ids": [9482]],
                ["op": "children", "id": Int(detailHeader.id), "ids": existingHeaderKids + [9481]],
            ]))
            testWindow.overrideUserInterfaceStyle = .light
            testWindow.updateTraitsIfNeeded()
            until("light-mode detail projected before .prior re-enable") {
                detail.projectedSource?.trailing.contains(where: { $0.contains("RE|") && $0.contains("|false|") }) == true
            }
            let toggleID = try XCTUnwrap(node("detail-toggle-disabled")).id
            let backNode = try XCTUnwrap(node("back-detail"))
            var reenabledInPrior = false
            var observedHides: [Bool] = []
            let hidesObserver = detail.navigationItem.observe(\.hidesBackButton, options: [.prior]) { _, change in
                guard change.isPrior, !reenabledInPrior else { return }
                reenabledInPrior = true
                // Synchronously re-enable the named Back control and switch to dark inside `.prior`
                // while Exact's outer `hidesBackButton = true` setter is still in flight.
                session.presenter.apply(wireBatch([
                    ["op": "props", "id": Int(backNode.id), "set": [:], "clear": ["disabled"]],
                ]))
                testWindow.overrideUserInterfaceStyle = .dark
                testWindow.updateTraitsIfNeeded()
            }
            stub.onRoute = { event, controller, _ in
                guard event == .changed, let vc = controller as? RouteController, vc === detail else { return }
                observedHides.append(vc.navigationItem.hidesBackButton)
            }
            session.presenter.press(toggleID)
            until("re-enabled back and dark traits settled") {
                reenabledInPrior
                    && !detail.navigationItem.hidesBackButton
                    && detail.projectedSource?.trailing.contains(where: { $0.contains("RE|") && $0.contains("|true|") }) == true
            }
            hidesObserver.invalidate()
            XCTAssertFalse(detail.navigationItem.hidesBackButton,
                           "re-enabling Back inside .prior hidesBackButton observer must leave Back visible")
            XCTAssertEqual(detail.projectedHidesBack, false)
            XCTAssertEqual(detail.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID)
            XCTAssertEqual(observedHides, [false],
                           "settled hatch must observe hidesBackButton == false after .prior re-enable")
            endCurrentSession()
        }

        // 2. Exact clearExactBackAction invoked inside an enclosing external backAction KVO callback must not
        // misattribute Exact's own clear as a hatch override.
        do {
            let stub = RouteHatchBackStub()
            let compactFrame = CGRect(x: 0, y: 0, width: 402, height: 874)
            let session = try boot("SPLIT_BACK_GUARD", in: scene, frame: compactFrame, horizontal: .compact, natives: stub)
            let host = session.presenter.navigationHost
            until("compact split root settled") {
                host.split != nil && host.split?.controller.isCollapsed == true && !host.transitioning
            }
            let columns = try XCTUnwrap(host.split)
            session.presenter.press(try XCTUnwrap(node("open-split-detail")).id)
            until("compact detail pushed with Exact backAction") {
                columns.detailRoutes.count == 1 && columns.nested && !columns.adapting && !host.transitioning
                    && columns.detailRoutes.first?.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
            }
            let detail = try XCTUnwrap(columns.detailRoutes.first)
            var clearedInsideKVO = false
            let kvoObserver = detail.navigationItem.observe(\.backAction, options: []) { _, _ in
                guard !clearedInsideKVO else { return }
                clearedInsideKVO = true
                _ = host.projectBackAction(detail, canGoBack: true, ownsBack: false)
            }
            // Idempotent re-assignment of Exact's own action triggers post-KVO at kvoDidChangeDepth == 1.
            detail.navigationItem.backAction = detail.navigationItem.backAction
            kvoObserver.invalidate()
            XCTAssertTrue(clearedInsideKVO)
            XCTAssertNil(detail.navigationItem.backAction)
            XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, false,
                           "Exact's clear inside an enclosing external backAction KVO callback must not set overriddenByHatch")
            _ = host.projectBackAction(detail, canGoBack: true, ownsBack: true)
            XCTAssertEqual(detail.navigationItem.backAction?.identifier, NavigationHost.exactBackActionID,
                           "subsequent ownsBack=true must reinstall Exact's backAction")
            endCurrentSession()
        }
    }

    func testHidesBackOverflowDefersContradictoryHatchAndReconcilesLeadingHostedEdge() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation bar requires a hosted window scene") }

        // 1. Alternating Back eligibility 8 times inside a .prior hidesBackButton observer must defer
        // projection and hatch delivery together so .changed never observes contradictory Back state.
        do {
            let stub = RouteHatchBackStub()
            let session = try boot("NAV_BACK_GUARD", in: scene, frame: CGRect(x: 0, y: 0, width: 393, height: 852), natives: stub)
            let host = session.presenter.navigationHost
            let tabs = try XCTUnwrap(host.tabController)
            session.presenter.press(try XCTUnwrap(node("tab-sessions")).id)
            until("sessions tab selected for overflow") { tabs.selectedIndex == 1 && host.primaryNavigation != nil }
            let nav = try XCTUnwrap(tabs.selectedViewController as? UINavigationController)
            session.presenter.press(try XCTUnwrap(node("open-detail")).id)
            until("detail pushed for overflow") {
                nav.viewControllers.count == 2 && nav.transitionCoordinator == nil && !host.transitioning
                    && (nav.topViewController as? RouteController)?.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
            }
            let detail = try XCTUnwrap(nav.topViewController as? RouteController)
            let testWindow = try XCTUnwrap(window)
            let backNode = try XCTUnwrap(node("back-detail"))
            var flips = 0
            var observedPairs: [(canGoBack: Bool, hidesBack: Bool)] = []
            let hidesObserver = detail.navigationItem.observe(\.hidesBackButton, options: [.prior]) { _, change in
                guard change.isPrior, flips < 8 else { return }
                flips += 1
                let disable = flips.isMultiple(of: 2)
                session.presenter.apply(wireBatch([
                    ["op": "props", "id": Int(backNode.id), "set": disable ? ["disabled": "true"] : [:], "clear": disable ? [] : ["disabled"]],
                ]))
                testWindow.overrideUserInterfaceStyle = disable ? .dark : .light
                testWindow.updateTraitsIfNeeded()
            }
            stub.onRoute = { event, controller, _ in
                guard event == .changed, let vc = controller as? RouteController, vc === detail else { return }
                let canGoBack = vc.projectedSource?.canGoBack ?? false
                observedPairs.append((canGoBack, vc.navigationItem.hidesBackButton))
            }
            session.presenter.press(try XCTUnwrap(node("detail-toggle-disabled")).id)
            until("deferred overflow prepare settled with hidden back") {
                flips == 8 && detail.navigationItem.hidesBackButton && detail.projectedSource?.canGoBack == false
                    && !observedPairs.isEmpty
            }
            hidesObserver.invalidate()
            for pair in observedPairs {
                XCTAssertEqual(pair.hidesBack, !pair.canGoBack,
                               "hatch must never observe contradictory canGoBack=\(pair.canGoBack) with hidesBackButton=\(pair.hidesBack)")
            }
            endCurrentSession()
        }

        // 2. routeHatch hiding and revealing Back must immediately reconcile a leading HostedItemView.edge.
        do {
            let stub = RouteHatchBackStub()
            let session = try boot("NAV_BACK_GUARD", in: scene, frame: CGRect(x: 0, y: 0, width: 393, height: 852), natives: stub)
            let host = session.presenter.navigationHost
            let tabs = try XCTUnwrap(host.tabController)
            session.presenter.press(try XCTUnwrap(node("tab-sessions")).id)
            until("sessions tab selected for hosted edge") { tabs.selectedIndex == 1 && host.primaryNavigation != nil }
            let nav = try XCTUnwrap(tabs.selectedViewController as? UINavigationController)
            session.presenter.press(try XCTUnwrap(node("open-detail")).id)
            until("detail pushed for hosted edge") {
                nav.viewControllers.count == 2 && nav.transitionCoordinator == nil && !host.transitioning
            }
            let detail = try XCTUnwrap(nav.topViewController as? RouteController)
            let detailHeader = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let existingKids = (host.logicalChildren[detailHeader.id] ?? detailHeader.authoredChildNodes.map(\.id)).map(Int.init)
            session.presenter.apply(wireBatch([
                ["op": "create", "id": 9491, "kind": "view", "props": ["accessibilityRole": "status", "testId": "leading-readout"], "style": ["width": 60, "height": 22]],
                ["op": "create", "id": 9492, "kind": "text", "props": ["text": "OK"]],
                ["op": "children", "id": 9491, "ids": [9492]],
                ["op": "children", "id": Int(detailHeader.id), "ids": [9491] + existingKids],
            ]))
            session.presenter.apply(wireBatch([
                ["op": "frame", "id": 9491, "x": 0.0, "y": 0.0, "w": 60.0, "h": 22.0],
            ]))
            until("leading hosted status readout installed") {
                (detail.navigationItem.leftBarButtonItems?.first?.customView as? HostedItemView) != nil
            }
            let hosted = try XCTUnwrap(detail.navigationItem.leftBarButtonItems?.first?.customView as? HostedItemView)
            XCTAssertNil(hosted.edge, "leading hosted readout has no edge while Back is visible")

            var wantHidden = true
            var wantSupplement = true
            var hatchCount = 0
            stub.onRoute = { event, controller, _ in
                guard event == .changed, let vc = controller as? RouteController, vc === detail else { return }
                hatchCount += 1
                vc.navigationItem.hidesBackButton = wantHidden
                vc.navigationItem.leftItemsSupplementBackButton = wantSupplement
            }
            // Trigger a .changed hatch via harmless dataset edit; hatch hides Back.
            session.presenter.apply(wireBatch([
                ["op": "props", "id": Int(detail.node.id), "set": ["dataset": "{\"edge\":1}"], "clear": []],
            ]))
            until("first edge hatch ran") { hatchCount == 1 }
            XCTAssertTrue(detail.navigationItem.hidesBackButton)
            XCTAssertEqual(hosted.edge, .leading, "hiding Back in routeHatch must set leading HostedItemView.edge to .leading")
            host.prepareRoutes(nav.stackRoutes.compactMap { $0 as? RouteController }, in: nav)
            XCTAssertEqual(hosted.edge, .leading, "subsequent prepareRoutes must keep .leading edge")

            wantHidden = false
            wantSupplement = false
            session.presenter.apply(wireBatch([
                ["op": "props", "id": Int(detail.node.id), "set": ["dataset": "{\"edge\":2}"], "clear": []],
            ]))
            until("second edge hatch ran") { hatchCount == 2 }
            XCTAssertFalse(detail.navigationItem.hidesBackButton)
            XCTAssertFalse(detail.navigationItem.leftItemsSupplementBackButton)
            XCTAssertEqual(hosted.edge, .leading, "leftItemsSupplementBackButton=false replaces Back so leading readout sits at .leading")

            wantSupplement = true
            session.presenter.apply(wireBatch([
                ["op": "props", "id": Int(detail.node.id), "set": ["dataset": "{\"edge\":3}"], "clear": []],
            ]))
            until("third edge hatch ran") { hatchCount == 3 }
            XCTAssertNil(hosted.edge, "revealing Back with supplement=true must clear leading HostedItemView.edge")

            // 3. .prior and post-KVO hidesBackButton observers re-enabling Back without flipping traits
            // must preserve an explicit nil backAction and deliver zero contradictory .changed callbacks.
            for phasePrior in [true, false] {
                detail.navigationItem.backAction = nil
                XCTAssertEqual(detail.projectedBackAction?.overriddenByHatch, true)
                let backNode = try XCTUnwrap(node("back-detail"))
                var reenabled = false
                var sawContradiction = false
                let token = detail.navigationItem.observe(\.hidesBackButton, options: phasePrior ? [.prior] : []) { _, change in
                    guard !reenabled, (!phasePrior || change.isPrior) else { return }
                    reenabled = true
                    session.presenter.apply(wireBatch([
                        ["op": "props", "id": Int(backNode.id), "set": [:], "clear": ["disabled"]],
                    ]))
                }
                stub.onRoute = { event, controller, _ in
                    guard event == .changed, let vc = controller as? RouteController, vc === detail else { return }
                    if vc.projectedSource?.canGoBack == false || vc.navigationItem.hidesBackButton {
                        sawContradiction = true
                    }
                }
                session.presenter.apply(wireBatch([
                    ["op": "props", "id": Int(backNode.id), "set": ["disabled": "true"], "clear": []],
                ]))
                until("no-trait hidesBackButton re-enable settled (prior=\(phasePrior))") { reenabled && !host.transitioning }
                token.invalidate()
                XCTAssertFalse(sawContradiction, "observer phase prior=\(phasePrior) must not fire contradictory .changed")
                XCTAssertFalse(detail.navigationItem.hidesBackButton)
                XCTAssertNil(detail.navigationItem.backAction, "explicit nil backAction must survive phase prior=\(phasePrior) re-enable")
            }
            endCurrentSession()
        }

        // 4. Expanded first split detail root has no Back item so leading hosted readout gets .leading,
        // and collapsing back restores edge == nil.
        do {
            let compactFrame = CGRect(x: 0, y: 0, width: 402, height: 874)
            let regularFrame = CGRect(x: 0, y: 0, width: 1100, height: 800)
            let session = try boot("SPLIT_BACK_GUARD", in: scene, frame: compactFrame, horizontal: .compact, natives: RouteHatchBackStub())
            let host = session.presenter.navigationHost
            until("compact split root settled for edge") { host.split?.controller.isCollapsed == true && !host.transitioning }
            let columns = try XCTUnwrap(host.split)
            session.presenter.press(try XCTUnwrap(node("open-split-detail")).id)
            until("compact detail pushed for edge") { columns.detailRoutes.count == 1 && columns.nested && !columns.adapting && !host.transitioning }
            let detail = try XCTUnwrap(columns.detailRoutes.first)
            let header = try XCTUnwrap(HeaderShape.bar(of: detail.node)?.header)
            let kids = (host.logicalChildren[header.id] ?? header.authoredChildNodes.map(\.id)).map(Int.init)
            session.presenter.apply(wireBatch([
                ["op": "create", "id": 9495, "kind": "view", "props": ["accessibilityRole": "status"], "style": ["width": 60, "height": 22]],
                ["op": "create", "id": 9496, "kind": "text", "props": ["text": "SP"]],
                ["op": "children", "id": 9495, "ids": [9496]],
                ["op": "children", "id": Int(header.id), "ids": [9495] + kids],
            ]))
            session.presenter.apply(wireBatch([["op": "frame", "id": 9495, "x": 0.0, "y": 0.0, "w": 60.0, "h": 22.0]]))
            until("split leading readout installed") { (detail.navigationItem.leftBarButtonItems?.first?.customView as? HostedItemView) != nil }
            let hosted = try XCTUnwrap(detail.navigationItem.leftBarButtonItems?.first?.customView as? HostedItemView)
            XCTAssertNil(hosted.edge, "collapsed split detail shows Back so leading readout has nil edge")
            let testWindow = try XCTUnwrap(window)
            resizeSplitWindow(testWindow, frame: regularFrame, horizontal: .regular)
            until("expanded split settled for edge") { !columns.controller.isCollapsed && !columns.nested && !columns.adapting && !host.splitRecordsPending && detail.navigationItem.backAction == nil }
            XCTAssertEqual(hosted.edge, .leading, "expanded first split detail has no Back so leading readout sits at .leading")
            resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
            until("re-collapsed split settled for edge") { columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending && detail.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID }
            XCTAssertNil(hosted.edge, "re-collapsed split restores Back so leading readout clears edge")
            endCurrentSession()
        }
    }
}
#endif
