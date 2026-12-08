#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit

/// `focus(id, preventScroll=bool)` on UIKit: suppresses focus-initiated scroll-into-view
/// (including editing-start reveal) across ancestor scrollers and the page while preserving
/// software keyboard avoidance when the keyboard opens or changes size (expo/exact#2782).
final class FocusPreventScrollIOSTests: XCTestCase {
    private var windows: [UIWindow] = []

    override func tearDown() {
        KeyboardGeometryCoordinatorIOS.shared.resetForTests()
        for w in windows { w.isHidden = true }
        windows = []
        super.tearDown()
    }

    private func presenter(_ ops: [[String: Any]]) -> Presenter {
        let p = Presenter()
        let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene
        let window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 400))
        window.frame = CGRect(x: 0, y: 0, width: 400, height: 400)
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        window.makeKeyAndVisible()
        windows.append(window)
        p.apply(wireBatch(ops))
        return p
    }

    private func node(_ id: Int, _ kind: String, _ props: [String: String] = [:], handlers: [String] = [], x: Double = 0, y: Double = 0, w: Double = 120, h: Double = 44) -> [[String: Any]] {
        [["op": "create", "id": id, "kind": kind, "props": props, "handlers": handlers, "style": ["text_color": [0, 0, 0, 255]]],
         ["op": "frame", "id": id, "x": x, "y": y, "w": w, "h": h]]
    }

    /// `focus(id, preventScroll=true)` focuses an offscreen target without scrolling its
    /// ancestor scroller or the page; software keyboard avoidance when the keyboard opens
    /// and `false`/omitted focus keep their existing behaviour (expo/exact#2782).
    func testFocusPreventScrollKeepsOffscreenStillAndRaisesFieldUnderKeyboard() throws {
        guard hostedWindowScene() != nil else {
            throw missing("scene", "keyboard avoidance reads UIApplication's first responder")
        }
        let p = presenter(
            node(1, "view", ["interactiveWidget": "resizes-visual"], w: 400, h: 1200)
            + node(5, "view", y: 300, w: 200, h: 34)
            + node(4, "input", ["id": "lower", "value": ""], w: 200, h: 34)
            + [["op": "create", "id": 2, "kind": "view", "style": ["overflow_y": "scroll"]],
               ["op": "frame", "id": 2, "x": 0.0, "y": 500.0, "w": 360.0, "h": 150.0],
               ["op": "content", "id": 2, "w": 360.0, "h": 1200.0]]
            + node(3, "textarea", ["id": "far", "value": ""], y: 900, w: 200, h: 34)
            + node(6, "view", ["id": "farBtn", "tabIndex": "0"], y: 950, w: 200, h: 34)
            + [["op": "children", "id": 2, "ids": [3, 6]],
               ["op": "children", "id": 5, "ids": [4]],
               ["op": "children", "id": 1, "ids": [5, 2]],
               ["op": "roots", "ids": [1]]]
        )
        let scroll = try XCTUnwrap(p.views[2]?.scrollView)
        let far = try XCTUnwrap(p.views[3]?.textArea)
        let farBtn = try XCTUnwrap(p.views[6])
        let lower = try XCTUnwrap(p.views[4]?.field)

        var moves = 0
        let obs1 = scroll.observe(\.contentOffset, options: [.new]) { _, change in
            if let point = change.newValue, point != .zero { moves += 1 }
        }
        let obs2 = p.viewport.observe(\.contentOffset, options: [.new]) { _, change in
            if let point = change.newValue, point != .zero { moves += 1 }
        }
        defer { obs1.invalidate(); obs2.invalidate() }

        p.focusElement(["farBtn", true])
        XCTAssertTrue(farBtn.isFirstResponder)
        waitForMainQueue()
        p.focusElement(["far", true])
        XCTAssertTrue(far.isFirstResponder)
        waitForMainQueue()
        XCTAssertEqual(scroll.contentOffset, .zero)
        XCTAssertEqual(p.viewport.contentOffset, .zero)
        XCTAssertEqual(moves, 0, "neither ancestor scroller nor page jumped and restored")
        obs1.invalidate()
        obs2.invalidate()

        p.blurElement([])
        p.viewport.contentOffset = .zero
        p.focusElement(["lower", true])
        XCTAssertTrue(lower.isFirstResponder)
        XCTAssertEqual(p.viewport.contentOffset, .zero)
        p.keyboardTop = 200
        p.setKeyboardInset(200)
        p.revealFocusedEditor()
        XCTAssertGreaterThanOrEqual(p.viewport.contentOffset.y, 134)

        p.blurElement([])
        p.keyboardTop = nil
        p.setKeyboardInset(0)
        scroll.contentOffset = .zero
        p.viewport.contentOffset = .zero
        p.focusElement(["far", false])
        XCTAssertTrue(far.isFirstResponder)
        let revealed = scroll.contentOffset
        XCTAssertGreaterThan(revealed.y, 0)

        p.blurElement([])
        scroll.contentOffset = .zero
        p.viewport.contentOffset = .zero
        p.focusElement(["far"])
        XCTAssertTrue(far.isFirstResponder)
        XCTAssertEqual(scroll.contentOffset, revealed)
    }

    /// With the keyboard already open, `focus(id, preventScroll=true)` skips editing-start
    /// reveal on both `input` and `textarea` (matching painted hosts and the web); a later
    /// keyboard size change still reveals the focused editor, and `preventScroll=false` or
    /// omitted `preventScroll` still reveals on focus (expo/exact#2782).
    func testFocusPreventScrollWithOpenKeyboardSkipsEditingStartReveal() throws {
        guard hostedWindowScene() != nil else {
            throw missing("scene", "keyboard avoidance reads UIApplication's first responder")
        }
        let p = presenter(
            node(1, "view", ["interactiveWidget": "resizes-visual"], w: 400, h: 1200)
            + node(2, "input", ["id": "starter", "value": ""], y: 100, w: 200, h: 34)
            + [["op": "create", "id": 3, "kind": "view", "style": ["overflow_x": "scroll"]],
               ["op": "frame", "id": 3, "x": 0.0, "y": 20.0, "w": 360.0, "h": 60.0],
               ["op": "content", "id": 3, "w": 1400.0, "h": 60.0],
               ["op": "create", "id": 4, "kind": "input", "props": ["id": "hInput", "value": ""], "handlers": [], "style": [:]],
               ["op": "frame", "id": 4, "x": 900.0, "y": 10.0, "w": 200.0, "h": 34.0],
               ["op": "create", "id": 5, "kind": "textarea", "props": ["id": "hArea", "value": ""], "handlers": [], "style": [:]],
               ["op": "frame", "id": 5, "x": 1150.0, "y": 10.0, "w": 200.0, "h": 34.0]]
            + node(6, "input", ["id": "underInput", "value": ""], y: 300, w: 200, h: 34)
            + node(7, "textarea", ["id": "underArea", "value": ""], y: 340, w: 200, h: 34)
            + [["op": "children", "id": 3, "ids": [4, 5]],
               ["op": "children", "id": 1, "ids": [3, 2, 6, 7]],
               ["op": "roots", "ids": [1]]]
        )
        let hScroll = try XCTUnwrap(p.views[3]?.scrollView)
        let hInput = try XCTUnwrap(p.views[4]?.field)
        let hArea = try XCTUnwrap(p.views[5]?.textArea)
        let underInput = try XCTUnwrap(p.views[6]?.field)
        let underArea = try XCTUnwrap(p.views[7]?.textArea)

        p.focusElement(["starter"])
        p.keyboardTop = 200
        p.setKeyboardInset(200)
        p.viewport.contentOffset = .zero
        hScroll.contentOffset = .zero

        var moves = 0
        let obsH = hScroll.observe(\.contentOffset, options: [.new]) { _, change in
            if let pt = change.newValue, pt != .zero { moves += 1 }
        }
        let obsV = p.viewport.observe(\.contentOffset, options: [.new]) { _, change in
            if let pt = change.newValue, pt != .zero { moves += 1 }
        }
        defer { obsH.invalidate(); obsV.invalidate() }

        p.focusElement(["hInput", true])
        XCTAssertTrue(hInput.isFirstResponder)
        waitForMainQueue()
        p.focusElement(["hArea", true])
        XCTAssertTrue(hArea.isFirstResponder)
        waitForMainQueue()
        p.focusElement(["underInput", true])
        XCTAssertTrue(underInput.isFirstResponder)
        waitForMainQueue()
        p.focusElement(["underArea", true])
        XCTAssertTrue(underArea.isFirstResponder)
        waitForMainQueue()
        XCTAssertEqual(hScroll.contentOffset, .zero)
        XCTAssertEqual(p.viewport.contentOffset, .zero)
        XCTAssertEqual(moves, 0, "editing-start reveal must stay skipped when preventScroll=true")
        obsH.invalidate()
        obsV.invalidate()

        // A subsequent keyboard size change still runs keyboard avoidance for the focused editor.
        p.keyboardTop = 180
        p.setKeyboardInset(220)
        p.revealFocusedEditor()
        XCTAssertGreaterThanOrEqual(p.viewport.contentOffset.y, 194)

        p.keyboardTop = 200
        p.setKeyboardInset(200)
        p.viewport.contentOffset = .zero
        p.focusElement(["underInput", false])
        XCTAssertTrue(underInput.isFirstResponder)
        XCTAssertGreaterThanOrEqual(p.viewport.contentOffset.y, 134)

        p.viewport.contentOffset = .zero
        p.focusElement(["underArea", false])
        XCTAssertTrue(underArea.isFirstResponder)
        XCTAssertGreaterThanOrEqual(p.viewport.contentOffset.y, 174)

        p.viewport.contentOffset = .zero
        p.focusElement(["underInput"])
        XCTAssertTrue(underInput.isFirstResponder)
        XCTAssertGreaterThanOrEqual(p.viewport.contentOffset.y, 134)

        p.viewport.contentOffset = .zero
        hScroll.contentOffset = .zero
        p.focusElement(["hInput", false])
        XCTAssertTrue(hInput.isFirstResponder)
        XCTAssertGreaterThan(hScroll.contentOffset.x, 500)

        hScroll.contentOffset = .zero
        p.focusElement(["hArea", false])
        XCTAssertTrue(hArea.isFirstResponder)
        XCTAssertGreaterThan(hScroll.contentOffset.x, 700)
    }
}
#endif
