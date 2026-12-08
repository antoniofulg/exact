// @ref LLP 1123 D15 — iOS/iPadOS split column widths, limits, display mode, split behavior, and
// tab sidebar controls applied to `UISplitViewController` and `UITabBarController.sidebar`.
#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

final class SplitControlsIOSTests: XCTestCase {
    private var window: UIWindow?
    private var session: ExactSession?

    override func tearDown() {
        session?.destroy()
        window?.isHidden = true
        window = nil
        session = nil
        super.tearDown()
    }

    private func boot(size: CGSize = CGSize(width: 1100, height: 800), width: UIUserInterfaceSizeClass = .regular) throws -> ExactSession {
        if ExactEnv.authoredChrome { throw XCTSkip("under the agent's chrome the stack is not split") }
        let plan = try fixturePlan("SPLIT_CONTROLS")
        let session = ExactApp.shared.makeSession(label: "split-controls-\(UUID().uuidString)")
        self.session = session
        let view = ExactView(session: session), host = UIViewController()
        let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene
        let window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: CGRect(origin: .zero, size: size))
        window.frame = CGRect(origin: .zero, size: size)
        window.traitOverrides.horizontalSizeClass = width
        window.rootViewController = host
        window.makeKeyAndVisible()
        host.view.addSubview(view)
        self.window = window
        XCTAssertNil(session.boot(plan: plan, size: window.bounds.size).error)
        view.frame = host.view.bounds
        view.layoutIfNeeded()
        return session
    }

    private func node(_ session: ExactSession, _ testId: String) throws -> NodeView {
        try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == testId }, testId)
    }

    private func tickText(_ session: ExactSession) -> String? {
        session.presenter.views.values.first { $0.props["testId"] == "tick" }?.props["text"]
    }

    private func press(_ session: ExactSession, _ testId: String) throws {
        let target = try node(session, testId)
        session.presenter.press(target.id)
    }

    func testParsersHandleLengthsPercentagesAndEnums() {
        XCTAssertEqual(SplitIOS.parseColumnWidth("320px"), .length(320))
        XCTAssertEqual(SplitIOS.parseColumnWidth("280.5"), .length(280.5))
        XCTAssertEqual(SplitIOS.parseColumnWidth("30%"), .fraction(0.30))
        XCTAssertEqual(SplitIOS.parseColumnWidth("100%"), .fraction(1.0))
        XCTAssertEqual(SplitIOS.parseColumnWidth("auto"), .automatic)
        XCTAssertEqual(SplitIOS.parseColumnWidth("0"), .automatic)
        XCTAssertEqual(SplitIOS.parseColumnWidth("0%"), .automatic)
        XCTAssertEqual(SplitIOS.parseColumnWidth("101%"), .automatic)
        XCTAssertEqual(SplitIOS.parseColumnWidth("-10px"), .automatic)
        XCTAssertEqual(SplitIOS.parseColumnWidth(nil), .automatic)

        XCTAssertEqual(SplitIOS.parseLength("240px"), 240)
        XCTAssertEqual(SplitIOS.parseLength("240"), 240)
        XCTAssertNil(SplitIOS.parseLength("auto"))
        XCTAssertNil(SplitIOS.parseLength("30%"))
        XCTAssertNil(SplitIOS.parseLength("0"))

        XCTAssertEqual(SplitIOS.parseDisplayMode("secondary-only"), .secondaryOnly)
        XCTAssertEqual(SplitIOS.parseDisplayMode("one-beside-secondary"), .oneBesideSecondary)
        XCTAssertEqual(SplitIOS.parseDisplayMode("one-over-secondary"), .oneOverSecondary)
        XCTAssertEqual(SplitIOS.parseDisplayMode("two-beside-secondary"), .twoBesideSecondary)
        XCTAssertEqual(SplitIOS.parseDisplayMode("two-over-secondary"), .twoOverSecondary)
        XCTAssertEqual(SplitIOS.parseDisplayMode("two-displace-secondary"), .twoDisplaceSecondary)
        XCTAssertEqual(SplitIOS.parseDisplayMode("automatic"), .automatic)

        XCTAssertEqual(SplitIOS.parseSplitBehavior("tile"), .tile)
        XCTAssertEqual(SplitIOS.parseSplitBehavior("overlay"), .overlay)
        XCTAssertEqual(SplitIOS.parseSplitBehavior("displace"), .displace)
        XCTAssertEqual(SplitIOS.parseSplitBehavior("automatic"), .automatic)
    }

    func testSplitControlsOwnApplySwapAndRestoreUIKitProperties() throws {
        let session = try boot()
        let nav = session.presenter.navigationHost
        waitFor("split installed") { nav.split != nil }
        let split = try XCTUnwrap(nav.split)
        let svc = split.controller
        let auto = UISplitViewController.automaticDimension

        // Unset controls leave platform defaults and hatch-owned values untouched
        XCTAssertEqual(svc.preferredPrimaryColumnWidth, auto)
        XCTAssertEqual(svc.preferredPrimaryColumnWidthFraction, auto)
        XCTAssertEqual(svc.preferredDisplayMode, .automatic)
        XCTAssertEqual(svc.preferredSplitBehavior, .automatic)
        svc.minimumPrimaryColumnWidth = 215
        try press(session, "bump")
        waitFor("tick 1 applied") { self.tickText(session) == "Tick 1" }
        XCTAssertEqual(svc.minimumPrimaryColumnWidth, 215, "unowned split property stays untouched")

        // Apply absolute lengths, limits, display mode, and split behavior
        try press(session, "apply-lengths")
        waitFor("lengths applied") { svc.preferredPrimaryColumnWidth == 320 }
        XCTAssertEqual(svc.preferredPrimaryColumnWidth, 320)
        XCTAssertEqual(svc.preferredPrimaryColumnWidthFraction, auto)
        XCTAssertEqual(svc.preferredSupplementaryColumnWidth, 260)
        XCTAssertEqual(svc.preferredSupplementaryColumnWidthFraction, auto)
        XCTAssertEqual(svc.minimumPrimaryColumnWidth, 200)
        XCTAssertEqual(svc.maximumPrimaryColumnWidth, 420)
        XCTAssertEqual(svc.minimumSupplementaryColumnWidth, 180)
        XCTAssertEqual(svc.maximumSupplementaryColumnWidth, 360)
        XCTAssertEqual(svc.preferredDisplayMode, .oneOverSecondary)
        XCTAssertEqual(svc.preferredSplitBehavior, .overlay)
        if #available(iOS 26.0, *) {
            XCTAssertEqual(svc.preferredInspectorColumnWidth, 300)
            XCTAssertEqual(svc.preferredInspectorColumnWidthFraction, auto)
            XCTAssertEqual(svc.minimumInspectorColumnWidth, 240)
            XCTAssertEqual(svc.maximumInspectorColumnWidth, 400)
        }

        // Switch widths from lengths to percentages: absolute widths must reset to automaticDimension
        try press(session, "apply-fractions")
        waitFor("fractions applied") { abs(svc.preferredPrimaryColumnWidthFraction - 0.30) < 0.001 }
        XCTAssertEqual(svc.preferredPrimaryColumnWidth, auto)
        XCTAssertEqual(svc.preferredPrimaryColumnWidthFraction, 0.30, accuracy: 0.001)
        XCTAssertEqual(svc.preferredSupplementaryColumnWidth, auto)
        XCTAssertEqual(svc.preferredSupplementaryColumnWidthFraction, 0.25, accuracy: 0.001)
        XCTAssertEqual(svc.preferredDisplayMode, .twoDisplaceSecondary)
        XCTAssertEqual(svc.preferredSplitBehavior, .displace)
        if #available(iOS 26.0, *) {
            XCTAssertEqual(svc.preferredInspectorColumnWidth, auto)
            XCTAssertEqual(svc.preferredInspectorColumnWidthFraction, 0.20, accuracy: 0.001)
        }

        // Setting auto or removing restores all owned properties to UIKit defaults
        try press(session, "clear-split")
        waitFor("split controls restored") { svc.preferredPrimaryColumnWidthFraction == auto }
        XCTAssertEqual(svc.preferredPrimaryColumnWidth, auto)
        XCTAssertEqual(svc.preferredPrimaryColumnWidthFraction, auto)
        XCTAssertEqual(svc.preferredSupplementaryColumnWidth, auto)
        XCTAssertEqual(svc.preferredSupplementaryColumnWidthFraction, auto)
        XCTAssertEqual(svc.minimumPrimaryColumnWidth, auto)
        XCTAssertEqual(svc.maximumPrimaryColumnWidth, auto)
        XCTAssertEqual(svc.minimumSupplementaryColumnWidth, auto)
        XCTAssertEqual(svc.maximumSupplementaryColumnWidth, auto)
        XCTAssertEqual(svc.preferredDisplayMode, .automatic)
        XCTAssertEqual(svc.preferredSplitBehavior, .automatic)
        if #available(iOS 26.0, *) {
            XCTAssertEqual(svc.preferredInspectorColumnWidth, auto)
            XCTAssertEqual(svc.preferredInspectorColumnWidthFraction, auto)
            XCTAssertEqual(svc.minimumInspectorColumnWidth, auto)
            XCTAssertEqual(svc.maximumInspectorColumnWidth, auto)
        }
    }

    func testSidebarControlsOwnApplyRestoreAndRespectPersonWhenUnset() throws {
        guard #available(iOS 18.0, *) else { throw XCTSkip("UITabBarController.sidebar requires iOS 18") }
        let session = try boot()
        let nav = session.presenter.navigationHost
        waitFor("tab controller installed") { nav.tabController != nil }
        let tabs = try XCTUnwrap(nav.tabController)
        let sidebar = tabs.sidebar

        // Unset controls leave UIKit defaults and person/hatch toggles untouched across batches
        XCTAssertEqual(sidebar.preferredLayout, .automatic)
        if #available(iOS 27.0, *) {
            XCTAssertEqual(sidebar.preferredPlacement, .automatic)
        }
        let initialHidden = sidebar.isHidden
        sidebar.isHidden = !initialHidden
        try press(session, "bump")
        waitFor("unrelated batch settled") { self.tickText(session) == "Tick 1" }
        XCTAssertEqual(sidebar.isHidden, !initialHidden, "unset navigationSidebarHidden leaves UIKit/person state alone")
        sidebar.isHidden = initialHidden

        // Apply sidebar controls A
        try press(session, "sidebar-a")
        waitFor("sidebar A applied") { sidebar.preferredLayout == .tile }
        XCTAssertTrue(sidebar.isHidden)
        XCTAssertEqual(sidebar.preferredLayout, .tile)
        if #available(iOS 27.0, *) {
            XCTAssertEqual(sidebar.preferredPlacement, .sidebar)
        }

        // Apply sidebar controls B
        try press(session, "sidebar-b")
        waitFor("sidebar B applied") { sidebar.preferredLayout == .overlap }
        XCTAssertFalse(sidebar.isHidden)
        XCTAssertEqual(sidebar.preferredLayout, .overlap)
        if #available(iOS 27.0, *) {
            XCTAssertEqual(sidebar.preferredPlacement, .tabBar)
        }

        // Clearing restores defaults and releases ownership of isHidden
        try press(session, "clear-sidebar")
        waitFor("sidebar cleared") { sidebar.preferredLayout == .automatic }
        XCTAssertEqual(sidebar.isHidden, initialHidden)
        XCTAssertEqual(sidebar.preferredLayout, .automatic)
        if #available(iOS 27.0, *) {
            XCTAssertEqual(sidebar.preferredPlacement, .automatic)
        }
        sidebar.isHidden = !initialHidden
        try press(session, "bump")
        waitFor("post-clear batch settled") { self.tickText(session) == "Tick 2" }
        XCTAssertEqual(sidebar.isHidden, !initialHidden, "released navigationSidebarHidden lets person toggle stick")
    }
}
#endif
