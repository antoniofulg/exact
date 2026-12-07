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

        var traitReentryFired = false
        let observer = detail.navigationItem.observe(\.backAction, options: []) { [weak testWindow] item, _ in
            guard !traitReentryFired, item.backAction != nil, let testWindow else { return }
            traitReentryFired = true
            testWindow.overrideUserInterfaceStyle = .dark
            testWindow.updateTraitsIfNeeded()
        }
        defer { observer.invalidate() }

        resizeSplitWindow(testWindow, frame: compactFrame, horizontal: .compact)
        until("split collapsed with trait re-entry observer") {
            columns.controller.isCollapsed && columns.nested && !columns.adapting && !host.splitRecordsPending
                && detail.navigationItem.backAction?.identifier == NavigationHost.exactBackActionID
        }
        XCTAssertTrue(traitReentryFired, "app backAction observer must have re-entered appearanceChanged synchronously")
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

        // 1. Install -> synchronous nested clear must leave backAction nil and not latch overriddenByHatch.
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

        // 2. Clear -> synchronous nested install must leave Exact's action owned and clearable.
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
        stub.onRoute = { event, controller, _ in
            guard recording, event == .changed,
                  let vc = controller as? RouteController,
                  vc.node.props["testId"] == "route-detail" else { return }
            changedCount += 1
        }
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

        var traitReentryFired = false
        let observer = detail.navigationItem.observe(\.backAction, options: []) { [weak testWindow] item, _ in
            guard !traitReentryFired, item.backAction == nil, let testWindow else { return }
            traitReentryFired = true
            testWindow.overrideUserInterfaceStyle = .dark
            testWindow.updateTraitsIfNeeded()
        }
        defer { observer.invalidate() }

        recording = true
        session.presenter.press(toggleDisabled.id)
        until("disabling Back cleared backAction and hid Back button") {
            detail.navigationItem.backAction == nil && detail.navigationItem.hidesBackButton
        }
        XCTAssertTrue(traitReentryFired, "app backAction observer must have re-entered appearanceChanged synchronously")
        XCTAssertEqual(changedCount, 1, "one Back eligibility change must deliver routeHatch(.changed) once even with synchronous trait re-entry")
    }

    func testWholeHeaderAppearanceNoneWithMultipleHeadingsPreservesAuthoredBack() throws {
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
        XCTAssertTrue(nav.isNavigationBarHidden, "opted-out header with two headings keeps navigation bar hidden")
        XCTAssertTrue(route.navigationItem.hidesBackButton, "adding a second heading under header appearance=none must keep authored Back hiding system Back")
        XCTAssertNil(route.navigationItem.backAction, "adding a second heading under header appearance=none must not install Exact backAction")
        XCTAssertEqual(route.projectedSource?.authoredBack, true)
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
            XCTAssertFalse(observedDuringCollapse.contains(where: \.hadBackAction),
                           "routeHatch must never observe a premature Exact backAction before runHeldSync reconciles disabled Back")
            endCurrentSession()
        }
    }
}
#endif
