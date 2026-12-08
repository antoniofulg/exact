#if os(iOS)
@testable import ExactKit
import ExactCore
import UIKit
import XCTest

/// A box that does not scroll reaches past its laid-out border box (LLP 1123 D13): its view is drawn
/// past it, painting and taking touches there, its children where layout put them, and its layout,
/// geometry and accessibility frame keep the laid-out box.
@MainActor
final class BoxReachIOSTests: XCTestCase {
    private var window: UIWindow?

    override func tearDown() {
        window?.isHidden = true
        window = nil
        super.tearDown()
    }

    func testABoxReachesPastItsBoxAndItsChildrenStayWhereLayoutPutThem() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "reach is drawn in a window") }
        let p = presenter(in: scene)
        let window = try XCTUnwrap(self.window)
        let (box, child) = (try view(p, 2), try view(p, 3))
        let resting = child.convert(child.bounds, to: window)
        p.setReach(2, UIEdgeInsets(top: 47, left: 0, bottom: 0, right: 0))
        XCTAssertEqual(box.frame, CGRect(x: 0, y: 53, width: 300, height: 147), "drawn 47 past its box's top")
        XCTAssertEqual(box.bounds.origin, .zero, "bounds.origin stays zero for native UIKit safe-area propagation")
        XCTAssertEqual(box.laidOutBox, CGRect(x: 0, y: 47, width: 300, height: 100))
        XCTAssertEqual(box.convert(box.laidOutBox, to: window), CGRect(x: 0, y: 100, width: 300, height: 100))
        XCTAssertEqual(child.convert(child.bounds, to: window), resting, "its child where layout put it")
        // The strip paints its background and takes its touches
        XCTAssertEqual(pixel(window, at: CGPoint(x: 150, y: 70)), [51, 102, 153], "its background in the strip")
        XCTAssertTrue(window.hitTest(CGPoint(x: 150, y: 70), with: nil) === box, "a touch in the strip is the box's")
        // Its accessibility frame is its laid-out box
        p.syncAccessibility()
        XCTAssertEqual(box.accessibilityFrame, UIAccessibility.convertToScreenCoordinates(CGRect(x: 0, y: 100, width: 300, height: 100), in: window))
        // A new frame is drawn past by the same reach
        p.apply(wireBatch([["op": "frame", "id": 2, "x": 0.0, "y": 100.0, "w": 300.0, "h": 120.0]]))
        XCTAssertEqual(box.frame, CGRect(x: 0, y: 53, width: 300, height: 167))
        XCTAssertEqual(child.convert(child.bounds, to: window), resting)
        // A flat box takes a view to reach
        XCTAssertTrue(p.flats.isFlat(4), "a plain box with no children is a flat leaf")
        p.setReach(4, UIEdgeInsets(top: 0, left: 0, bottom: 34, right: 0))
        XCTAssertEqual(try view(p, 4).frame, CGRect(x: 0, y: 300, width: 300, height: 134), "promoted and drawn past its foot")
        // Reach back to zero draws the box at its laid-out frame
        p.setReach(2, .zero)
        XCTAssertEqual(box.frame, CGRect(x: 0, y: 100, width: 300, height: 120))
        XCTAssertEqual(box.bounds.origin, .zero)
        // A fractional reach is drawn on the pixel grid, its laid-out box, its content box and its child
        // where the grid drew them
        p.setReach(2, UIEdgeInsets(top: 0.2, left: 0, bottom: 0, right: 0))
        XCTAssertEqual(box.bounds.origin, .zero)
        XCTAssertEqual(box.laidOutBox.size, CGSize(width: 300, height: 120))
        XCTAssertEqual(box.layoutBounds.origin, box.laidOutBox.origin, "the content box pointers read from")
        let moved = child.convert(child.bounds, to: window)
        XCTAssertEqual(moved.minY, resting.minY, accuracy: 0.001, "its child where layout put it")
        XCTAssertEqual(moved.height, resting.height, accuracy: 0.001)
        p.setReach(2, .zero)
        // A box that starts to scroll keeps no reach of its own: its scroll view reaches instead
        p.setReach(2, UIEdgeInsets(top: 47, left: 0, bottom: 0, right: 0))
        p.apply(wireBatch([["op": "style", "id": 2, "style": ["overflow_y": "auto", "background_color": [51, 102, 153, 255]]]]))
        XCTAssertNotNil(box.scrollView)
        XCTAssertEqual(box.frame, CGRect(x: 0, y: 100, width: 300, height: 120), "at its laid-out frame")
        XCTAssertEqual(box.bounds.origin, .zero)
    }

    func testWithdrawingBottomOrRightReachRestoresTheLaidOutFrame() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "reach is drawn in a window") }
        let p = presenter(in: scene), box = try view(p, 2)
        let laidOut = box.frame
        for reach in [UIEdgeInsets(top: 0, left: 0, bottom: 34, right: 0),
                      UIEdgeInsets(top: 0, left: 0, bottom: 0, right: 18)] {
            p.setReach(box.id, reach)
            XCTAssertEqual(box.frame, CGRect(x: laidOut.minX, y: laidOut.minY,
                                             width: laidOut.width + reach.right, height: laidOut.height + reach.bottom))
            XCTAssertEqual(box.bounds.origin, .zero)
            p.setReach(box.id, .zero)
            XCTAssertEqual(box.frame, laidOut)
        }
    }

    /// A text area that reaches keeps its text where layout put it (LLP 1123 D15): its text view fills
    /// the reached frame, and its text container's inset grows by the reach, so the first line stays put.
    func testATextAreaThatReachesKeepsItsTextWhereLayoutPutIt() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "reach is drawn in a window") }
        let p = presenter(in: scene)
        let window = try XCTUnwrap(self.window)
        p.apply(wireBatch([
            ["op": "create", "id": 6, "kind": "textarea", "props": ["value": "Notes"]],
            ["op": "children", "id": 1, "ids": [2, 4, 6]],
            ["op": "frame", "id": 6, "x": 0.0, "y": 200.0, "w": 300.0, "h": 100.0],
        ]))
        let node = try view(p, 6), area = try XCTUnwrap(node.textArea)
        // Its content box 8 points in, as the kernel's `fieldContent` gives a native text control
        node.applyKernelContentBox(CGRect(x: 8, y: 8, width: 284, height: 84), padding: [8, 8, 8, 8])
        window.layoutIfNeeded()
        let first = { area.convert(area.caretRect(for: area.beginningOfDocument), to: window) }
        let resting = first()
        p.setReach(6, UIEdgeInsets(top: 47, left: 12, bottom: 20, right: 0))
        window.layoutIfNeeded()
        XCTAssertEqual(area.convert(area.bounds, to: window), CGRect(x: -12, y: 153, width: 312, height: 167), "the text view fills the reached frame")
        XCTAssertEqual(first().minY, resting.minY, accuracy: 0.5, "the first line where layout put it")
        XCTAssertEqual(first().minX, resting.minX, accuracy: 0.5)
    }

    /// Covering ancestors grow to enclose a reached scroller so UIKit propagates `safeAreaInsets` natively while
    /// painting nothing and taking no touches in their cover-only strip, and keeping `ScrollportHolder` at `laidOutBox`
    /// (LLP 1123 D13).
    func testCoveringAncestorsPropagateSafeAreaWithoutPaintingOrTakingTouchesInCoverStrip() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "safe area requires a window") }
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 300, height: 500)
        let root = UIViewController()
        root.additionalSafeAreaInsets = UIEdgeInsets(top: 60, left: 0, bottom: 0, right: 0)
        window.rootViewController = root
        window.makeKeyAndVisible()
        self.window = window
        root.view.layoutIfNeeded()
        let safeTop = root.view.safeAreaInsets.top
        XCTAssertGreaterThanOrEqual(safeTop, 60)

        let p = Presenter()
        p.viewport.frame = root.view.bounds
        root.view.addSubview(p.viewport)
        // Wrapper (2) has a red background and holds a narrower scroller (3) on the right half plus a scrollport bar (4)
        // so the left half of wrapper's cover strip is bare and tests paint + hit refusal.
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view", "style": ["background_color": [255, 255, 255, 255]]],
            ["op": "create", "id": 2, "kind": "view", "style": ["background_color": [204, 0, 0, 255]]],
            ["op": "create", "id": 3, "kind": "view", "style": ["overflow_y": "scroll", "background_color": [0, 0, 204, 255]]],
            ["op": "create", "id": 4, "kind": "view", "style": ["background_color": [0, 153, 0, 255]]],
            ["op": "children", "id": 3, "ids": [4]],
            ["op": "children", "id": 2, "ids": [3]],
            ["op": "children", "id": 1, "ids": [2]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 500.0],
            ["op": "frame", "id": 2, "x": 0.0, "y": Double(safeTop), "w": 300.0, "h": Double(500 - safeTop)],
            ["op": "frame", "id": 3, "x": 150.0, "y": 0.0, "w": 150.0, "h": Double(500 - safeTop)],
            ["op": "frame", "id": 4, "x": 0.0, "y": 0.0, "w": 150.0, "h": 40.0],
            ["op": "content", "id": 3, "w": 150.0, "h": 1200.0],
        ]))
        ScrollportBars.set([4], in: p)
        let wrapper = try view(p, 2), scroller = try view(p, 3), sv = try XCTUnwrap(scroller.scrollView)
        scroller.setReach(UIEdgeInsets(top: safeTop, left: 0, bottom: 0, right: 0))
        root.view.layoutIfNeeded()

        XCTAssertEqual(wrapper.frame.minY, 0, accuracy: 0.5, "covering ancestor grows to enclose reached scroller")
        XCTAssertEqual(wrapper.bounds.origin, .zero, "covering ancestor keeps bounds.origin at zero")
        XCTAssertEqual(wrapper.laidOutBox, CGRect(x: 0, y: safeTop, width: 300, height: 500 - safeTop))
        XCTAssertEqual(wrapper.convert(wrapper.laidOutBox, to: window), CGRect(x: 0, y: safeTop, width: 300, height: 500 - safeTop))
        XCTAssertEqual(sv.safeAreaInsets.top, safeTop, accuracy: 0.5, "UIKit propagates safeAreaInsets natively into reached scroller")
        XCTAssertEqual(sv.frame, scroller.bounds, "covered scroll view fills its node's bounds at origin zero")
        // Bare left cover strip paints white root (not wrapper's red) and does not hit wrapper
        XCTAssertEqual(pixel(window, at: CGPoint(x: 40, y: safeTop / 2)), [255, 255, 255], "cover strip paints nothing of wrapper")
        XCTAssertFalse(window.hitTest(CGPoint(x: 40, y: safeTop / 2), with: nil) === wrapper, "bare cover strip refuses own hits")
        // Reached scroller strip takes touches on sv
        XCTAssertTrue(window.hitTest(CGPoint(x: 225, y: safeTop / 2), with: nil)?.isDescendant(of: sv) == true, "reached strip hits scroll view")
        // ScrollportHolder stays at laidOutBox (not stretched into the reached strip)
        let holder = try XCTUnwrap(scroller.scrollportHolder)
        XCTAssertEqual(holder.frame, scroller.laidOutBox, "ScrollportHolder stays at laidOutBox")
    }

    /// As a bar above a covering ancestor hides and reveals (layout top moving while reach matches),
    /// the covering ancestor, scroller node, and scroll view keep motionless `(0, 0)` frames and
    /// `bounds.origin == .zero` while sibling bars follow the layout origin and UIKit updates
    /// `safeAreaInsets` natively.
    func testBarMotionKeepsCoveringFramesMotionlessAndMovesOnlySiblingBars() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "safe area requires a window") }
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 300, height: 500)
        let root = UIViewController()
        root.additionalSafeAreaInsets = UIEdgeInsets(top: 82, left: 0, bottom: 0, right: 0)
        window.rootViewController = root
        window.makeKeyAndVisible()
        self.window = window
        root.view.layoutIfNeeded()
        let fullTop = root.view.safeAreaInsets.top

        let p = Presenter()
        p.viewport.frame = root.view.bounds
        root.view.addSubview(p.viewport)
        let barHeight: CGFloat = 60
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "view", "props": ["testId": "bar"]],
            ["op": "create", "id": 3, "kind": "view", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 4, "kind": "view", "style": ["background_color": [0, 128, 0, 255]]],
            ["op": "children", "id": 1, "ids": [2, 3, 4]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": Double(fullTop), "w": 300.0, "h": Double(500 - fullTop)],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 300.0, "h": Double(barHeight)],
            ["op": "frame", "id": 3, "x": 0.0, "y": Double(barHeight), "w": 300.0, "h": Double(500 - fullTop - barHeight)],
            ["op": "frame", "id": 4, "x": 10.0, "y": 10.0, "w": 20.0, "h": 20.0],
            ["op": "content", "id": 3, "w": 300.0, "h": 1200.0],
            ["op": "scrollTerms", "id": 3, "scrollTerms": [
                "reach": [Double(fullTop + barHeight), 0, 0, 0],
                "reserved": [NSNull(), NSNull(), NSNull(), NSNull()], "bandExtra": [Double(barHeight), NSNull(), NSNull(), NSNull()],
                "keyboard": [0, 0, 0, 0], "bandReaches": [true, false, false, false], "container": [true, true, true, true],
            ] as [String: Any]],
        ]))
        root.view.layoutIfNeeded()
        let wrapper = try view(p, 1), siblingBar = try view(p, 2), scroller = try view(p, 3), sv = try XCTUnwrap(scroller.scrollView)
        XCTAssertTrue(p.flats.isFlat(4), "node 4 is a flat leaf sibling")
        XCTAssertEqual(p.flats.leaves[4]?.frame, CGRect(x: 10, y: fullTop + 10, width: 20, height: 20))
        XCTAssertEqual(wrapper.frame, CGRect(x: 0, y: 0, width: 300, height: 500))
        XCTAssertEqual(scroller.frame, CGRect(x: 0, y: 0, width: 300, height: 500))
        XCTAssertEqual(sv.frame, CGRect(x: 0, y: 0, width: 300, height: 500))
        XCTAssertEqual(siblingBar.frame, CGRect(x: 0, y: fullTop, width: 300, height: barHeight))
        XCTAssertEqual(wrapper.bounds.origin, .zero)
        XCTAssertEqual(scroller.bounds.origin, .zero)
        XCTAssertEqual(sv.safeAreaInsets.top, fullTop, accuracy: 0.5)

        // Bar scrolls away partially (33 pt): covering frames stay motionless, only siblingBar moves.
        root.additionalSafeAreaInsets = UIEdgeInsets(top: 33, left: 0, bottom: 0, right: 0)
        root.view.layoutIfNeeded()
        let midTop = root.view.safeAreaInsets.top
        p.apply(wireBatch([
            ["op": "frame", "id": 1, "x": 0.0, "y": Double(midTop), "w": 300.0, "h": Double(500 - midTop)],
            ["op": "frame", "id": 3, "x": 0.0, "y": Double(barHeight), "w": 300.0, "h": Double(500 - midTop - barHeight)],
            ["op": "scrollTerms", "id": 3, "scrollTerms": [
                "reach": [Double(midTop + barHeight), 0, 0, 0],
                "reserved": [NSNull(), NSNull(), NSNull(), NSNull()], "bandExtra": [Double(barHeight), NSNull(), NSNull(), NSNull()],
                "keyboard": [0, 0, 0, 0], "bandReaches": [true, false, false, false], "container": [true, true, true, true],
            ] as [String: Any]],
        ]))
        XCTAssertEqual(wrapper.frame, CGRect(x: 0, y: 0, width: 300, height: 500))
        XCTAssertEqual(scroller.frame, CGRect(x: 0, y: 0, width: 300, height: 500))
        XCTAssertEqual(sv.frame, CGRect(x: 0, y: 0, width: 300, height: 500))
        XCTAssertEqual(siblingBar.frame, CGRect(x: 0, y: midTop, width: 300, height: barHeight))
        XCTAssertEqual(p.flats.leaves[4]?.frame, CGRect(x: 10, y: midTop + 10, width: 20, height: 20))
        XCTAssertEqual(wrapper.bounds.origin, .zero)
        XCTAssertEqual(scroller.bounds.origin, .zero)
        XCTAssertEqual(sv.safeAreaInsets.top, midTop, accuracy: 0.5)
        XCTAssertEqual(sv.adjustedContentInset.top, midTop + barHeight, accuracy: 0.5)
    }

    /// Simultaneous shrinking of a non-scrolling parent box's `reach` and its child scroller's
    /// `scrollTerms.reach` settles once in `syncCovers()` with no stale-cover frame jump or bogus
    /// `contentOffset` shift on a decelerating scroller.
    func testParentBoxReachAndChildScrollerReachSettleTogetherWithoutTransientOffsetJump() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "safe-area propagation requires a window") }
        let window = UIWindow(windowScene: scene)
        window.frame = scene.coordinateSpace.bounds
        let root = UIViewController()
        root.additionalSafeAreaInsets = UIEdgeInsets(top: 82, left: 0, bottom: 0, right: 0)
        window.rootViewController = root
        window.makeKeyAndVisible()
        self.window = window
        root.view.layoutIfNeeded()
        let bounds = root.view.bounds
        let fullTop = root.view.safeAreaInsets.top

        let p = Presenter()
        p.viewport.frame = bounds
        root.view.addSubview(p.viewport)
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "view", "style": ["overflow_y": "scroll"]],
            ["op": "children", "id": 1, "ids": [2]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": Double(fullTop), "w": Double(bounds.width), "h": Double(bounds.height - fullTop)],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": Double(bounds.width), "h": Double(bounds.height - fullTop)],
            ["op": "content", "id": 2, "w": Double(bounds.width), "h": 1200.0],
            ["op": "reach", "id": 1, "reach": [Double(fullTop), 0, 0, 0]],
            ["op": "scrollTerms", "id": 2, "scrollTerms": [
                "reach": [Double(fullTop), 0, 0, 0],
                "reserved": [NSNull(), NSNull(), NSNull(), NSNull()],
                "keyboard": [0, 0, 0, 0], "bandReaches": [true, false, false, false], "container": [true, true, true, true],
            ] as [String: Any]],
        ]))
        root.view.layoutIfNeeded()
        let wrapper = try view(p, 1), scroller = try view(p, 2)
        let moving = MovingScroller(frame: scroller.scrollFrame)
        moving.contentSize = CGSize(width: bounds.width, height: 1200)
        scroller.addSubview(moving)
        scroller.mountNativeScrollView(moving)
        scroller.writeTerms()
        root.view.layoutIfNeeded()

        root.additionalSafeAreaInsets = UIEdgeInsets(top: 40, left: 0, bottom: 0, right: 0)
        root.view.layoutIfNeeded()
        let midTop = root.view.safeAreaInsets.top

        // Set `bounds.origin` directly so UIKit's setter does not quantize the fractional deceleration position
        moving.bounds.origin = CGPoint(x: 0, y: 14.37)
        moving.offsetWrites = 0

        p.apply(wireBatch([
            ["op": "frame", "id": 1, "x": 0.0, "y": Double(midTop), "w": Double(bounds.width), "h": Double(bounds.height - midTop)],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": Double(bounds.width), "h": Double(bounds.height - midTop)],
            ["op": "reach", "id": 1, "reach": [Double(midTop), 0, 0, 0]],
            ["op": "scrollTerms", "id": 2, "scrollTerms": [
                "reach": [Double(midTop), 0, 0, 0],
                "reserved": [NSNull(), NSNull(), NSNull(), NSNull()],
                "keyboard": [0, 0, 0, 0], "bandReaches": [true, false, false, false], "container": [true, true, true, true],
            ] as [String: Any]],
        ]))

        XCTAssertEqual(wrapper.frame, bounds, "parent covering frame stays motionless")
        XCTAssertEqual(scroller.frame, bounds, "child covering frame stays motionless")
        XCTAssertEqual(moving.frame, bounds, "scroll view frame stays motionless")
        XCTAssertEqual(moving.offsetWrites, 0, "no bogus offset write during bar collapse while decelerating")
        XCTAssertEqual(moving.contentOffset.y, 14.37, accuracy: 0.001, "fractional deceleration offset is untouched")
    }

    /// A presenter of its own in a scene window: a root (1), 300 by 400, holding a box (2) 100 points
    /// tall and 100 down, its background `#336699` and its accessibility label "Panel", with a 50-by-30
    /// child (3) 10 points in, a view of its own; and a plain box (4), a flat leaf, the last 100 points.
    private func presenter(in scene: UIWindowScene) -> Presenter {
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 300, height: 400)
        window.makeKeyAndVisible()
        self.window = window
        let p = Presenter()
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "view", "props": ["accessibilityLabel": "Panel", "accessibilityRole": "group"], "style": ["background_color": [51, 102, 153, 255]]],
            ["op": "create", "id": 3, "kind": "view", "props": ["testId": "child"], "style": ["background_color": [255, 255, 255, 255]]],
            ["op": "create", "id": 4, "kind": "view", "style": ["background_color": [0, 0, 0, 255]]],
            ["op": "children", "id": 1, "ids": [2, 4]], ["op": "children", "id": 2, "ids": [3]], ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 400.0],
            ["op": "frame", "id": 2, "x": 0.0, "y": 100.0, "w": 300.0, "h": 100.0],
            ["op": "frame", "id": 3, "x": 10.0, "y": 10.0, "w": 50.0, "h": 30.0],
            ["op": "frame", "id": 4, "x": 0.0, "y": 300.0, "w": 300.0, "h": 100.0],
        ]))
        window.layoutIfNeeded()
        return p
    }

    private func view(_ p: Presenter, _ id: UInt32) throws -> NodeView { try XCTUnwrap(p.views[id], "node \(id)") }

    /// The window's pixel at `point`, red, green and blue.
    private func pixel(_ window: UIWindow, at point: CGPoint) -> [Int] {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let image = UIGraphicsImageRenderer(size: CGSize(width: 1, height: 1), format: format).image { context in
            context.cgContext.translateBy(x: -point.x, y: -point.y)
            window.layer.render(in: context.cgContext)
        }
        guard let data = image.cgImage?.dataProvider?.data, let bytes = CFDataGetBytePtr(data) else { return [] }
        return [Int(bytes[0]), Int(bytes[1]), Int(bytes[2])]
    }
}

private final class MovingScroller: UIScrollView {
    var offsetWrites = 0
    override var isDecelerating: Bool { true }
    override var contentOffset: CGPoint {
        get { super.contentOffset }
        set { offsetWrites += 1; super.contentOffset = newValue }
    }
}
#endif
