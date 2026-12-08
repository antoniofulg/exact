#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

/// Plain UIKit scrollers keep the reader's content still when a box above
/// the port changes size or is inserted, as CSS scroll anchoring does in
/// Chrome (#138 X23d).
final class ScrollAnchoringIOSTests: XCTestCase {
    private var window: UIWindow!

    /// A 200-point scroller: a 48-point header (id 2), then twenty 30-point
    /// rows (ids 10…29), scrolled to `top`.
    private func fixture(top: CGFloat) -> (Presenter, UIScrollView) {
        let p = Presenter()
        window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 400))
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        window.makeKeyAndVisible()
        var ops: [[String: Any]] = [
            ["op": "create", "id": 1, "kind": "view", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 2, "kind": "view", "props": ["id": "header"], "style": ["height": 48.0]],
        ]
        // A prop keeps each row a view, not a flat leaf (LLP 1068 §6.1).
        for i in 0..<20 { ops.append(["op": "create", "id": 10 + i, "kind": "view", "props": ["id": "r\(i)"], "style": ["height": 30.0]]) }
        ops += [
            ["op": "children", "id": 1, "ids": [2] + Array(10..<30)],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 200.0],
        ]
        p.apply(wireBatch(ops + rows(header: 48)))
        let sv = p.views[1]!.scroll!
        sv.contentOffset = CGPoint(x: 0, y: top)
        return (p, sv)
    }
    private func rows(header: Double, inserted: Double = 0) -> [[String: Any]] {
        var ops: [[String: Any]] = [["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 300.0, "h": header]]
        for i in 0..<20 { ops.append(["op": "frame", "id": 10 + i, "x": 0.0, "y": header + inserted + Double(30 * i), "w": 300.0, "h": 30.0]) }
        ops.append(["op": "content", "id": 1, "w": 300.0, "h": header + inserted + 600])
        return ops
    }

    /// A scroller's place along its sideways axis is the reader's, as CSS keeps `scrollLeft` through a layout: a
    /// frame the batch passes through that leaves it less range (a strip framed wider for a moment as an iPhone Duo
    /// unfolds) clamps nothing once the batch ends; a shorter range the batch ends with does, and an inset the host
    /// sets keeps the offset as UIKit does.
    func testAFrameABatchPassesThroughLeavesASidewaysScrollerItsPlace() throws {
        let p = Presenter()
        window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 400))
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        window.makeKeyAndVisible()
        defer { p.reset(); window.isHidden = true }
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view", "style": ["overflow_x": "scroll", "overflow_y": "hidden"]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 100.0],
            ["op": "content", "id": 1, "w": 600.0, "h": 100.0],
        ]))
        let sv = try XCTUnwrap(p.views[1]?.scroll)
        func frame(_ w: Double) -> [String: Any] { ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": w, "h": 100.0] }
        sv.contentOffset.x = 296
        sv.frame.size.width = 356
        XCTAssertEqual(sv.contentOffset.x, 244, accuracy: 0.5, "UIKit clamps the offset to the range a wider frame leaves")
        sv.frame.size.width = 300
        sv.contentOffset.x = 296
        p.apply(wireBatch([frame(356), frame(300)]))
        XCTAssertEqual(sv.contentOffset.x, 296, accuracy: 0.5, "a width the batch passes through clamps nothing")
        p.apply(wireBatch([frame(356)]))
        XCTAssertEqual(sv.contentOffset.x, 244, accuracy: 0.5, "a batch that ends wider clamps it, as CSS does")
        // The place stays until the scroller shows it: a window turning lays a strip out over several batches
        p.apply(wireBatch([frame(330)]))
        XCTAssertEqual(sv.contentOffset.x, 270, accuracy: 0.5, "a later batch shows as much of the place as its range allows")
        p.apply(wireBatch([frame(300)]))
        XCTAssertEqual(sv.contentOffset.x, 296, accuracy: 0.5, "and the place once the range gives it back")
        p.apply(wireBatch([frame(356)]))
        sv.contentOffset.x = 200
        p.apply(wireBatch([frame(300)]))
        XCTAssertEqual(sv.contentOffset.x, 200, accuracy: 0.5, "the reader's scroll after a clamp is a place of its own")
        // An inset the host sets keeps the offset, as UIKit does (`reachScroll`)
        let node = try XCTUnwrap(p.views[1])
        sv.contentOffset.x = 100
        sv.contentInset.left += 24
        node.keepScrollLeft()
        XCTAssertEqual(sv.contentOffset.x, 100, accuracy: 0.5, "an inset the host set leaves the offset where it was")
        sv.contentInset.left -= 24
        sv.contentOffset.x = 0
        sv.contentInset.left += 24
        sv.contentOffset.x = -24
        node.keepScrollLeft()
        XCTAssertEqual(sv.contentOffset.x, -24, accuracy: 0.5, "one at its start stays at its new start")
        sv.contentInset.left -= 24
        // A write after a clamp is a place of its own, which stays
        sv.contentOffset.x = 296
        sv.frame.size.width = 356
        sv.frame.size.width = 300
        sv.contentOffset.x = 270
        node.keepScrollLeft()
        XCTAssertEqual(sv.contentOffset.x, 270, accuracy: 0.5, "the host's write after the clamp")

        p.apply(wireBatch([["op": "style", "id": 1, "style": ["overflow_x": "hidden", "overflow_y": "auto"]],
                           ["op": "props", "id": 1, "set": ["scrollLeft": "296"]]]))
        XCTAssertEqual(sv.contentOffset.x, 296, accuracy: 0.5)
        p.apply(wireBatch([frame(356), frame(300)]))
        XCTAssertEqual(sv.contentOffset.x, 296, accuracy: 0.5, "the script's place survives the passed-through width on hidden x")
    }

    func testScrollLayoutBoxCachesUntilItsAncestryOrDisplayChanges() throws {
        let (p, _) = fixture(top: 200)
        defer { p.reset(); window.isHidden = true }
        let node = try XCTUnwrap(p.views[1])
        XCTAssertTrue(node.hasLayoutBox)
        let walks = NodeView.scrollLayoutWalksForTests
        for _ in 0..<120 { XCTAssertTrue(node.hasLayoutBox) }
        XCTAssertEqual(NodeView.scrollLayoutWalksForTests, walks)
        let parent = NodeView(id: 100, kind: "view", presenter: p)
        parent.style = ["display": .string("none")]
        parent.addSubview(p.viewport)
        XCTAssertFalse(node.hasLayoutBox, "moving an ancestor invalidates descendants")
        parent.style = [:]
        XCTAssertTrue(node.hasLayoutBox, "a direct ancestor style write invalidates descendants")
        p.apply(wireBatch([["op": "style", "id": 1, "style": ["display": "none"]]]))
        XCTAssertFalse(node.hasLayoutBox)
        p.apply(wireBatch([["op": "style", "id": 1, "style": ["display": "block"]]]))
        XCTAssertTrue(node.hasLayoutBox)
        window.addSubview(p.viewport)
        XCTAssertTrue(node.hasLayoutBox)
    }

    func testAFoldAboveThePortLeavesTheContentStill() {
        let (p, sv) = fixture(top: 200)
        p.apply(wireBatch([["op": "style", "id": 2, "style": ["height": 0.0]]] + rows(header: 0)))
        XCTAssertEqual(sv.contentOffset.y, 152)
    }

    func testRetiringNavigationRestoresTheReaderBeforeDeliveringCovers() {
        for followEnd in [false, true] {
            let (p, sv) = fixture(top: 200)
            p.apply(wireBatch([["op": "props", "id": 1, "set": ["scrollFollowEnd": String(followEnd)]]]))
            sv.contentOffset.y = 200
            // The retired navigation had covered the header before this batch.
            p.navigationHost.covers = [2: .whole]
            p.navigationHost.delivered = p.navigationHost.covers
            var deliveries = 0
            p.onCovers = { changes in
                deliveries += 1
                XCTAssertFalse(p.applying)
                XCTAssertEqual(changes.count, 1)
                XCTAssertEqual(changes.first?.0, 2)
                XCTAssertNil(changes.first?.1)
                XCTAssertEqual(sv.contentOffset.y, 152, accuracy: 0.5)
                p.apply(wireBatch(self.rows(header: 0, inserted: 60)))
            }
            // Retirement runs while the batch still holds its scroll captures.
            p.onViewportFit = { p.navigationHost.reset() }
            defer { p.onViewportFit = nil; p.onCovers = nil; p.reset() }
            p.apply(wireBatch([["op": "props", "id": 1, "set": ["viewportFit": "cover"]]] + rows(header: 0)))
            XCTAssertEqual(deliveries, 1)
            XCTAssertEqual(sv.contentOffset.y, 212, accuracy: 0.5, "followEnd=\(followEnd)")
        }
    }

    func testAReplacementCoverWinsOverTheRetiredNavigationsCover() {
        let (p, _) = fixture(top: 200)
        let replacement = HostCover.inset(top: 20, bottom: 0)
        p.navigationHost.covers = [2: .whole]
        p.navigationHost.delivered = p.navigationHost.covers
        var deliveries: [[(UInt32, HostCover?)]] = []
        p.onCovers = { changes in
            XCTAssertFalse(p.applying)
            deliveries.append(changes)
        }
        p.onViewportFit = {
            p.navigationHost.reset()
            p.navigationHost.covers = [2: replacement]
        }
        defer { p.onViewportFit = nil; p.onCovers = nil; p.reset() }
        p.apply(wireBatch([["op": "props", "id": 1, "set": ["viewportFit": "cover"]]]))
        XCTAssertEqual(deliveries.count, 1)
        XCTAssertEqual(deliveries.first?.count, 1)
        XCTAssertEqual(deliveries.first?.first?.0, 2)
        XCTAssertEqual(deliveries.first?.first?.1, replacement)
        p.navigationHost.reset()
        XCTAssertEqual(deliveries.count, 2, "outside a batch, retirement delivers immediately")
        XCTAssertNil(deliveries.last?.first?.1)
    }

    func testRowsInsertedAboveThePortLeaveTheContentStill() {
        let (p, sv) = fixture(top: 200)
        var ops: [[String: Any]] = []
        for i in 0..<5 { ops.append(["op": "create", "id": 50 + i, "kind": "view", "props": ["id": "n\(i)"], "style": ["height": 40.0]]) }
        ops.append(["op": "children", "id": 1, "ids": [2] + Array(50..<55) + Array(10..<30)])
        for i in 0..<5 { ops.append(["op": "frame", "id": 50 + i, "x": 0.0, "y": 48.0 + Double(40 * i), "w": 300.0, "h": 40.0]) }
        p.apply(wireBatch(ops + rows(header: 48, inserted: 200)))
        XCTAssertEqual(sv.contentOffset.y, 400)
    }

    func testAtTheStartNothingIsAnchored() {
        let (p, sv) = fixture(top: 0)
        p.apply(wireBatch([["op": "style", "id": 2, "style": ["height": 100.0]]] + rows(header: 100)))
        XCTAssertEqual(sv.contentOffset.y, 0)
    }

    func testALayoutChangeOnTheAnchorSuppressesTheAdjustment() {
        let (p, sv) = fixture(top: 200)
        p.apply(wireBatch([["op": "style", "id": 2, "style": ["height": 0.0]], ["op": "style", "id": 15, "style": ["height": 31.0]]] + rows(header: 0)))
        XCTAssertEqual(sv.contentOffset.y, 200)
    }

    func testSettingOrClearingPopoverSuppressesTheSameBatchsAnchorCorrection() {
        for clearing in [false, true] {
            let (p, sv) = fixture(top: 200)
            if clearing { p.apply(wireBatch([["op": "props", "id": 2, "set": ["popover": "manual"]]])) }
            sv.contentOffset.y = 200
            let prop: [String: Any] = clearing
                ? ["op": "props", "id": 2, "clear": ["popover"]]
                : ["op": "props", "id": 2, "set": ["popover": "manual"]]
            p.apply(wireBatch([prop] + rows(header: 0)))
            XCTAssertEqual(sv.contentOffset.y, 200, clearing ? "back into flow" : "out of flow")
        }
    }

    func testAnExplicitScrollTopWins() {
        let (p, sv) = fixture(top: 200)
        p.apply(wireBatch([["op": "style", "id": 2, "style": ["height": 0.0]], ["op": "props", "id": 1, "set": ["scrollTop": "100"]]] + rows(header: 0)))
        XCTAssertEqual(sv.contentOffset.y, 100)
    }

    func testPresentedTransformsDoNotMoveTheScrollOffset() {
        for (property, x, y) in [("translate", 0.0, 20.0), ("scale", 1.0, 1.5), ("rotate", 10.0, 0.0)] {
            let (p, sv) = fixture(top: 200)
            p.apply(wireBatch([["op": "present", "id": 15, "property": property, "x": x, "y": y]]))
            XCTAssertEqual(sv.contentOffset.y, 200, "changing the anchor's \(property) suppresses anchoring")
        }
    }

    func testUnchangedAndUnrelatedPresentationDoesNotSuppressAnchoring() {
        for (id, property, x, y) in [(15, "translate", 0.0, 0.0), (15, "scale", 1.0, 1.0), (15, "rotate", 0.0, 0.0),
                                     (15, "opacity", 0.5, 0.0), (17, "translate", 20.0, 0.0)] {
            let (p, sv) = fixture(top: 200)
            p.apply(wireBatch([["op": "present", "id": id, "property": property, "x": x, "y": y],
                               ["op": "style", "id": 2, "style": ["height": 0.0]]] + rows(header: 0)))
            XCTAssertEqual(sv.contentOffset.y, 152, "\(property) on \(id) leaves the fold above anchored")
        }
    }

    func testPresentedTransformOnTheAnchorsAncestorSuppressesAnchoring() {
        let (p, sv) = fixture(top: 200)
        p.apply(wireBatch([["op": "create", "id": 100, "kind": "view", "props": ["id": "child"]],
                           ["op": "children", "id": 15, "ids": [100]],
                           ["op": "frame", "id": 100, "x": 0.0, "y": 3.0, "w": 100.0, "h": 20.0]]))
        p.apply(wireBatch([["op": "present", "id": 15, "property": "translate", "y": 20.0]]))
        XCTAssertEqual(sv.contentOffset.y, 200)
    }

    /// A list's `scrollTop` written outside its mounted rows reports from
    /// its scroll callback, and the session applies the batch that answers
    /// at once, inside this batch's restore. Here the first authored scroll
    /// applies that batch; the follow-end scrollers the restore reaches in
    /// any order among the authored ones keep where their readers left them.
    func testABatchAppliedFromAnAuthoredScrollKeepsTheOtherScrollersPlaces() {
        let p = Presenter()
        window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 400))
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        window.makeKeyAndVisible()
        let authored = Array(2..<7), followers = Array(10..<16)
        var ops: [[String: Any]] = [["op": "create", "id": 1, "kind": "view"]]
        for id in authored + followers {
            ops.append(["op": "create", "id": id, "kind": "view", "style": ["overflow_y": "scroll"],
                        "props": ["scrollFollowEnd": String(followers.contains(id))]])
        }
        ops += [
            ["op": "children", "id": 1, "ids": authored + followers],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 400.0],
        ]
        for id in authored + followers {
            ops.append(["op": "frame", "id": id, "x": 0.0, "y": 0.0, "w": 400.0, "h": 100.0])
            ops.append(["op": "content", "id": id, "w": 400.0, "h": 1000.0])
        }
        p.apply(wireBatch(ops))
        defer { p.onScrolled = nil; p.reset() }
        for id in followers { p.views[UInt32(id)]!.scroll!.contentOffset.y = 200 }
        var nested = false
        p.onScrolled = { id, _, top in
            guard let id, authored.contains(Int(id)), abs(top - 500) < 0.5, !nested else { return }
            nested = true
            XCTAssertTrue(p.applying)
            p.apply(wireBatch([["op": "props", "id": 1, "set": ["id": "root"]]]))
        }
        p.apply(wireBatch(authored.map { ["op": "props", "id": $0, "set": ["scrollTop": "500"]] }))
        XCTAssertTrue(nested)
        for id in authored { XCTAssertEqual(p.views[UInt32(id)]!.scroll!.contentOffset.y, 500, "authored \(id)") }
        for id in followers { XCTAssertEqual(p.views[UInt32(id)]!.scroll!.contentOffset.y, 200, "follower \(id)") }
    }

    /// While `scrollsItself` is true (including the drag-lift frame `isDragging` alone and a UIKit
    /// `isScrollAnimating` animation such as status-bar tap scroll-to-top), neither `restoreScrollAnchor`
    /// nor `scrollFollowEnd`'s `restoreScrollPosition` calls `setContentOffset` or clamps rubber-band
    /// overscroll.
    func testLiveDragLiftAndScrollAnimationSkipSetContentOffsetAndPreserveOverscroll() throws {
        final class MovingScroll: ScrollView {
            var fakeDragging = false
            var fakeAnimating = false
            var setOffsetCalls = 0
            override var isDragging: Bool { fakeDragging }
            @available(iOS 17.4, tvOS 17.4, *)
            override var isScrollAnimating: Bool { fakeAnimating }
            override func setContentOffset(_ contentOffset: CGPoint, animated: Bool) {
                setOffsetCalls += 1
                super.setContentOffset(contentOffset, animated: animated)
            }
        }

        let (p, _) = fixture(top: 200)
        let node = try XCTUnwrap(p.views[1])
        let old = try XCTUnwrap(node.scroll)
        let moving = MovingScroll(frame: old.frame)
        moving.contentSize = old.contentSize
        moving.holdChildren()
        for sub in old.content?.subviews ?? [] { moving.content?.addSubview(sub) }
        old.removeFromSuperview()
        node.addSubview(moving)
        node.scroll = moving

        // Plain scroller under lift frame (`isDragging` only) shifts directly without calling `setContentOffset`
        moving.fakeDragging = true
        moving.contentOffset.y = 200
        moving.setOffsetCalls = 0
        p.apply(wireBatch([["op": "style", "id": 2, "style": ["height": 0.0]]] + rows(header: 0)))
        XCTAssertEqual(moving.setOffsetCalls, 0, "dragging lift frame must not call setContentOffset")
        XCTAssertEqual(moving.contentOffset.y, 152, accuracy: 0.5, "anchor shift still preserves reading position")

        // `scrollFollowEnd` under lift frame (`isDragging` only) defers end follow and keeps rubber-band overscroll
        p.apply(wireBatch([["op": "props", "id": 1, "set": ["scrollFollowEnd": "true"]]]))
        moving.contentOffset.y = 400
        moving.setOffsetCalls = 0
        p.apply(wireBatch([["op": "style", "id": 2, "style": ["height": 100.0]]] + rows(header: 100)))
        XCTAssertEqual(moving.setOffsetCalls, 0, "scrollFollowEnd under isDragging must not call setContentOffset")
        XCTAssertEqual(moving.contentOffset.y, 400, accuracy: 0.5, "scrollFollowEnd defers end follow until interaction ends")

        moving.bounds.origin.y = -30
        moving.setOffsetCalls = 0
        p.apply(wireBatch([["op": "props", "id": 2, "set": ["aria-label": "Header"]]]))
        XCTAssertEqual(moving.setOffsetCalls, 0, "top rubber band under isDragging does not call setContentOffset")
        XCTAssertEqual(moving.contentOffset.y, -30, accuracy: 0.5, "top rubber band is not clamped")

        if #available(iOS 17.4, tvOS 17.4, *) {
            moving.fakeDragging = false
            moving.fakeAnimating = true
            moving.contentOffset.y = 500
            moving.setOffsetCalls = 0
            p.apply(wireBatch([["op": "style", "id": 2, "style": ["height": 148.0]]] + rows(header: 148)))
            XCTAssertEqual(moving.setOffsetCalls, 0, "scrollFollowEnd under isScrollAnimating must not cancel scroll-to-top")
            XCTAssertEqual(moving.contentOffset.y, 500, accuracy: 0.5)
        }
    }

    /// A band/chrome-only `OwnerBlocks.tell()` update (where the owner's containing block did not
    /// resize, e.g. UIKit's navigation bar retracting or expanding during a scroll) must not run
    /// CSS scroll anchoring to shift `contentOffset` against live safe-area-padded layout — doing
    /// so feeds straight back into UIKit's scroll-coupled bar observer and locks `CA::Transaction`.
    /// When the owner's containing block actually resizes, scroll anchoring remains active.
    func testBandOnlyOwnerUpdateSuppressesScrollAnchoringWhileResizedOwnerKeepsIt() throws {
        let (p, sv) = fixture(top: 200)
        defer { p.reset(); window.isHidden = true }

        // Band-only update (`resizedOwners: []`): content shifts +58 pt as safe-area top grows,
        // without changing any authored style key on the scroller's ancestors.
        p.owners.applyFromOwners(resizedOwners: []) {
            p.apply(wireBatch(rows(header: 106)))
        }
        XCTAssertEqual(sv.contentOffset.y, 200, accuracy: 0.5, "band-only owner update must not counter-scroll")

        // Band-only update on an unrelated resized owner ID still suppresses anchoring for owner 1.
        p.owners.applyFromOwners(resizedOwners: [999]) {
            p.apply(wireBatch(rows(header: 48)))
        }
        XCTAssertEqual(sv.contentOffset.y, 200, accuracy: 0.5, "unrelated resized owner still suppresses anchoring")

        // Actual resize of owner 1 keeps CSS scroll anchoring active.
        p.owners.applyFromOwners(resizedOwners: [1]) {
            p.apply(wireBatch(rows(header: 106)))
        }
        XCTAssertEqual(sv.contentOffset.y, 258, accuracy: 0.5, "resized owner keeps scroll anchoring")

        // Ordinary non-owner batch keeps CSS scroll anchoring active.
        p.apply(wireBatch(rows(header: 48)))
        XCTAssertEqual(sv.contentOffset.y, 200, accuracy: 0.5, "non-owner batch keeps scroll anchoring")
    }

    /// A `scrollFollowEnd` scroller scrolled mid-list suppresses reading-anchor shifts during a
    /// band-only owner update, while one resting at the end still stays pinned to the end.
    func testBandOnlyOwnerUpdateSuppressesFollowEndMidListAnchoringWhileKeepingEndPinning() throws {
        let (p, sv) = fixture(top: 200)
        defer { p.reset(); window.isHidden = true }
        p.apply(wireBatch([["op": "props", "id": 1, "set": ["scrollFollowEnd": "true"]]]))

        // Mid-list: band-only shift leaves contentOffset alone.
        sv.contentOffset.y = 200
        p.owners.applyFromOwners(resizedOwners: []) {
            p.apply(wireBatch(rows(header: 106)))
        }
        XCTAssertEqual(sv.contentOffset.y, 200, accuracy: 0.5, "mid-list follow-end skips reading anchor on band-only update")

        // At end: end-pinning still tracks the grown content maximum.
        let endBefore = sv.contentSize.height - sv.bounds.height
        sv.contentOffset.y = endBefore
        p.owners.applyFromOwners(resizedOwners: []) {
            p.apply(wireBatch(rows(header: 156)))
        }
        XCTAssertEqual(sv.contentOffset.y, endBefore + 50, accuracy: 0.5, "at-end follow-end stays pinned at end")
    }
}
#endif
