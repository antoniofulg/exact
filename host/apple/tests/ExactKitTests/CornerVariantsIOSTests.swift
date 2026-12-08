#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

/// LLP 1123 D8 and D10 over `host/apple/tests/fixtures/corner-variants.contract`: a box's corner variants are what
/// UIKit's `UIView.LayoutRegion` gives a plain view at the box's frame, on the display the test runs on. Each box pads
/// by a variant around a child, so the child's frame shows what the box read.
final class CornerVariantsIOSTests: XCTestCase {
    private var session: ExactSession?

    override func tearDown() {
        session?.destroy()
        session = nil
        super.tearDown()
    }

    func testABoxsCornerVariantsAreUIKitsAtItsFrame() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "the regions are a view's in a scene's window") }
        try compare(in: scene)
    }

    /// The same on the open iPhone Duo, whose corners and camera housing differ from the closed one's.
    func testABoxsCornerVariantsAreUIKitsAtItsFrameOnTheOpenDuo() throws {
        guard let scene = hostedWindowScene(), scene.coordinateSpace.bounds.width > 900 else { throw missing("hinge", "the open Duo's scene") }
        try compare(in: scene)
    }

    private func compare(in scene: UIWindowScene) throws {
        guard #available(iOS 26.0, *) else { throw XCTSkip("UIView.LayoutRegion is iOS 26's") }
        let session = ExactApp.shared.makeSession(label: "corner-variants")
        self.session = session
        let view = ExactView(session: session)
        let host = UIViewController()
        let window = UIWindow(windowScene: scene)
        window.frame = scene.coordinateSpace.bounds
        window.rootViewController = host
        window.makeKeyAndVisible()
        host.view.addSubview(view)
        view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        XCTAssertNil(session.boot(plan: try fixturePlan("CORNER_VARIANTS"), size: window.bounds.size).error)
        view.frame = host.view.bounds
        view.layoutIfNeeded()
        func node(_ testId: String) -> NodeView? { session.presenter.views.values.first { $0.props["testId"] == testId && $0.window != nil } }
        func onScreen(_ view: UIView) -> CGRect { view.convert(view.bounds, to: nil) }
        waitFor("the route fills the window") { node("route").map { onScreen($0).size == window.bounds.size } ?? false }
        let route = try XCTUnwrap(node("route"))
        let controller = try XCTUnwrap(session.presenter.navigationHost.controllers[route.id])
        typealias Region = (UIView.LayoutRegion.AdaptivityAxis?) -> UIView.LayoutRegion
        let margins: Region = { .margins(cornerAdaptation: $0) }
        let safe: Region = { .safeArea(cornerAdaptation: $0) }
        let cases: [(String, Region, Bool)] = [
            ("full", margins, true), ("top", margins, true), ("low", margins, true), ("side", margins, true), ("shifted", margins, true),
            ("safe", safe, true), ("readable", { .readableContent(cornerAdaptation: $0) }, true),
            ("unsafe", margins, false), ("unsafe-low", margins, false),
            ("overhang", safe, true), ("offscreen", safe, true),
        ]
        for (name, region, fromSafeArea) in cases {
            let box = try XCTUnwrap(node(name), name)
            // UIKit's view at the box's frame, in the controller's view as the box is in its owner
            let plain = UIView(frame: controller.view.convert(onScreen(box), from: nil))
            plain.insetsLayoutMarginsFromSafeArea = fromSafeArea
            controller.view.addSubview(plain)
            defer { plain.removeFromSuperview() }
            window.layoutIfNeeded()
            let across = plain.edgeInsets(for: region(.horizontal)), down = plain.edgeInsets(for: region(.vertical))
            let uikit = [down.top, across.right, down.bottom, across.left]
            func read() -> [CGFloat]? {
                guard let child = node("\(name)-inner") else { return nil }
                let (outer, inner) = (onScreen(box), onScreen(child))
                return [inner.minY - outer.minY, outer.maxX - inner.maxX, outer.maxY - inner.maxY, inner.minX - outer.minX]
            }
            // A third of a point is the display's pixel, which each inset rounds to
            waitFor("\(name) reads UIKit's \(uikit)", facts: { "read \(read() ?? []) at \(onScreen(box)), corners \(String(describing: WindowCornersIOS.corners(of: window)))" }) {
                read().map { zip($0, uikit).allSatisfy { abs($0 - $1) < 0.34 } } ?? false
            }
        }
        // The variants differ from the plain regions here, so the comparison is of the adaptation
        let full = try XCTUnwrap(node("full")), inner = try XCTUnwrap(node("full-inner"))
        let plainSides = controller.view.safeAreaInsets.left + UIView().layoutMargins.left
        XCTAssertGreaterThan(onScreen(inner).minX - onScreen(full).minX, plainSides + 1, "the full box's left reads its corner")
        // A fresh window's first `WindowCornersIOS.corners(of:)` read lays out its reader and reports non-zero radii
        let fresh = UIWindow(windowScene: scene)
        fresh.frame = scene.coordinateSpace.bounds
        fresh.rootViewController = UIViewController()
        fresh.makeKeyAndVisible()
        defer { fresh.isHidden = true }
        let first = try XCTUnwrap(WindowCornersIOS.corners(of: fresh))
        XCTAssertTrue(first.radii.contains { $0 > 0 }, "first read reports the window's radii: \(first)")
    }

    /// LLP 1123 D8, D10: presented sheets and popovers adapt corners against their presentation
    /// card's own container-concentric radii rather than the display's corners, while split columns
    /// adapt against the window's corners.
    func testPresentedSheetPopoverAndSplitCornersMatchUIKit() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "presented containers need a hosted window scene") }
        guard #available(iOS 26.0, *) else { throw XCTSkip("UIView.LayoutRegion is iOS 26's") }
        let window = UIWindow(windowScene: scene)
        window.frame = scene.coordinateSpace.bounds
        let root = UIViewController()
        root.view.backgroundColor = .systemBackground
        window.rootViewController = root
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        window.layoutIfNeeded()

        final class NoAdaptPopover: NSObject, UIPopoverPresentationControllerDelegate {
            func adaptivePresentationStyle(for controller: UIPresentationController, traitCollection: UITraitCollection) -> UIModalPresentationStyle { .none }
        }
        let popoverDelegate = NoAdaptPopover()

        func verifyPresented(_ label: String, configure: (UIViewController) -> Void) throws {
            let vc = UIViewController()
            vc.view.backgroundColor = .systemBackground
            configure(vc)
            let presented = expectation(description: "present \(label)")
            root.present(vc, animated: false) { presented.fulfill() }
            wait(for: [presented], timeout: 5)
            window.layoutIfNeeded()
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
            window.layoutIfNeeded()

            let reported = try XCTUnwrap(WindowCornersIOS.corners(for: vc, in: window), label)
            let rect = vc.view.convert(vc.view.bounds, to: window)
            XCTAssertEqual(reported.origin.x, rect.minX, accuracy: 0.5, "\(label) origin.x")
            XCTAssertEqual(reported.origin.y, rect.minY, accuracy: 0.5, "\(label) origin.y")
            XCTAssertEqual(reported.size.width, rect.width, accuracy: 0.5, "\(label) size.width")
            XCTAssertEqual(reported.size.height, rect.height, accuracy: 0.5, "\(label) size.height")

            // Measure plain UIKit's corner-adapted safe area on a top-left subview of the card
            let probe = UIView(frame: CGRect(x: 0, y: 0, width: 100, height: 100))
            vc.view.addSubview(probe)
            window.layoutIfNeeded()
            let scale = window.screen.scale
            let expected = ((reported.radii[0] * (1 - 1 / sqrt(2))) * scale).rounded() / scale
            let uikitLeft = probe.edgeInsets(for: .safeArea(cornerAdaptation: .horizontal)).left
            let uikitTop = probe.edgeInsets(for: .safeArea(cornerAdaptation: .vertical)).top
            XCTAssertEqual(expected, uikitLeft, accuracy: 0.5, "\(label) left adaptation matches UIKit")
            XCTAssertEqual(expected, uikitTop, accuracy: 0.5, "\(label) top adaptation matches UIKit")
            // Reader inside the presented card is recognized as a corner reader
            XCTAssertTrue(vc.view.subviews.contains { WindowCornersIOS.isReader($0) }, "\(label) reader tagged")

            let dismissed = expectation(description: "dismiss \(label)")
            root.dismiss(animated: false) { dismissed.fulfill() }
            wait(for: [dismissed], timeout: 5)
        }

        try verifyPresented("pageSheet-medium") { vc in
            vc.modalPresentationStyle = .pageSheet
            vc.sheetPresentationController?.detents = [.medium(), .large()]
            vc.sheetPresentationController?.selectedDetentIdentifier = .medium
        }
        try verifyPresented("formSheet") { vc in
            vc.modalPresentationStyle = .formSheet
        }
        try verifyPresented("popover") { vc in
            vc.modalPresentationStyle = .popover
            vc.preferredContentSize = CGSize(width: 260, height: 220)
            vc.popoverPresentationController?.sourceView = root.view
            vc.popoverPresentationController?.sourceRect = CGRect(x: 100, y: 100, width: 40, height: 40)
            vc.popoverPresentationController?.delegate = popoverDelegate
        }

        // Unpresented split columns inherit window corners (origin .zero)
        let svc = UISplitViewController(style: .doubleColumn)
        let primary = UIViewController()
        let secondary = UIViewController()
        svc.setViewController(primary, for: .primary)
        svc.setViewController(secondary, for: .secondary)
        window.rootViewController = svc
        window.layoutIfNeeded()
        let winCorners = try XCTUnwrap(WindowCornersIOS.corners(of: window))
        XCTAssertEqual(WindowCornersIOS.corners(for: primary, in: window), winCorners)
        XCTAssertEqual(WindowCornersIOS.corners(for: secondary, in: window), winCorners)
    }
}
#endif
