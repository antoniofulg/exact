#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactCollections

/// LLP 1010 §6.12: a list's rows move as a collection view's batch update
/// moves its cells, each from where it showed, on UIKit's batch spring (a
/// response of 0.3 s, no bounce), when a row leaves with an exit animation
/// or a runner commit moved them (`Batch.rides`); the port takes its new
/// place at once.
final class CollectionRideIOSTests: XCTestCase {
    private var window: UIWindow!
    override func tearDown() { window?.isHidden = true; window = nil; super.tearDown() }
    private func presenter() -> Presenter {
        let p = Presenter()
        let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene
        window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 400))
        window.frame = CGRect(x: 0, y: 0, width: 400, height: 400)
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        window.makeKeyAndVisible()
        return p
    }
    private func rows(_ ids: [Int]) -> [[String: Any]] { ids.map { ["view": $0, "root": $0, "epoch": 1] } }
    private func ride(_ view: UIView) -> CASpringAnimation? {
        (view.layer.animationKeys() ?? []).compactMap { view.layer.animation(forKey: $0) as? CASpringAnimation }.first { $0.keyPath == "position.y" }
    }
    /// A list of three 40-point rows at the end of 2,000 points, its port at that end.
    private func list(_ p: Presenter) throws -> UIScrollView {
        p.apply(wireBatch([["op": "collections", "items": [["view": 1, "revision": 1, "scrollSequence": 0, "count": 50, "totalExtent": 2000, "rows": rows([10, 12, 14]), "correction": NSNull()]]],
            ["op": "create", "id": 1, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 10, "kind": "view"], ["op": "create", "id": 12, "kind": "view"], ["op": "create", "id": 14, "kind": "view"],
            ["op": "children", "id": 1, "ids": [10, 12, 14]], ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 300.0],
            ["op": "frame", "id": 10, "x": 0.0, "y": 1880.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 12, "x": 0.0, "y": 1920.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 14, "x": 0.0, "y": 1960.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 2000.0]]))
        let scroll = try XCTUnwrap(p.views[1]?.scroll)
        p.apply(wireBatch([["op": "collections", "items": [["view": 1, "revision": 2, "scrollSequence": 0, "count": 50, "totalExtent": 2000, "rows": rows([10, 12, 14]),
            "correction": ["scrollSequence": "0", "offset": 1700, "smooth": false]]]]]))
        XCTAssertEqual(scroll.contentOffset.y, 1700, accuracy: 0.5, "at its end")
        return scroll
    }

    /// A row that leaves with an exit animation at a followed end (a deleted
    /// message fading): the rows before it come down over the gap with it, a
    /// row the port's move mounts above them comes down with them, and the
    /// row after it stays where it showed.
    /// End to end on a compiled list (`list-first-edit.contract`): it settles on UIKit's own reports, and the first
    /// edit after that, its first row growing, moves the row below on the batch spring; the list opened again does
    /// the same once it settles anew.
    func testTheFirstEditAfterAListSettlesMovesItsRows() throws {
        let session = ExactApp.shared.makeSession(label: "list-first-edit")
        let p = session.presenter
        let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene
        window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 500))
        window.frame = CGRect(x: 0, y: 0, width: 400, height: 500)
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        window.makeKeyAndVisible()
        defer { session.destroy() }
        XCTAssertNil(session.boot(plan: try fixturePlan("LIST_FIRST_EDIT"), size: window.bounds.size).error)
        func node(_ id: String) -> NodeView? { p.views.values.first { $0.props["testId"] == id } }
        for opening in ["first", "again"] {
            let list = try XCTUnwrap(node("rows"), opening).id
            waitFor("the list settles on UIKit's reports (\(opening))", cap: 10,
                    facts: { "snapshot \(String(describing: p.listHost.entries[list]?.snapshot))" }) {
                p.listHost.entries[list]?.snapshot.live == true
            }
            let wrapper = try XCTUnwrap(p.listHost.entries[list]?.snapshot.rows.first { $0.index == 1 }.flatMap { p.views[$0.view] }, opening)
            p.press(try XCTUnwrap(node("grow")).id)
            waitFor("the row below the grown one rides (\(opening))", cap: 3) { self.ride(wrapper) != nil }
            if opening == "first" {
                p.press(try XCTUnwrap(node("reopen")).id)
                waitFor("the list closes") { node("rows") == nil }
                p.press(try XCTUnwrap(node("reopen")).id)
                waitFor("the list opens again") { node("rows") != nil && node("rows")?.id != list }
            }
        }
    }

    func testARemovalMovesItsRowsFromWhereTheyShowed() throws {
        let p = presenter()
        let scroll = try list(p)
        let leaving = try XCTUnwrap(p.views[12]), seq = String(try XCTUnwrap(p.listHost.entries[1]?.cursor.sequence))
        p.apply(wireBatch([["op": "collections", "items": [["view": 1, "revision": 3, "scrollSequence": 0, "count": 49, "totalExtent": 1960, "rows": rows([8, 10, 14]),
            "correction": ["scrollSequence": seq, "offset": 1660, "smooth": true], "live": true]]],
            ["op": "exit", "id": 12],
            ["op": "create", "id": 8, "kind": "view"],
            ["op": "children", "id": 1, "ids": [8, 10, 14]],
            ["op": "frame", "id": 8, "x": 0.0, "y": 1840.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 14, "x": 0.0, "y": 1920.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 1960.0]]))
        XCTAssertEqual(scroll.contentOffset.y, 1660, accuracy: 0.5, "the port is at the new end at once")
        XCTAssertFalse(p.listHost.animating.contains(1), "the rows move, not the port")
        let above = try XCTUnwrap(ride(try XCTUnwrap(p.views[10])), "the row before it moves")
        XCTAssertTrue(above.isAdditive)
        XCTAssertEqual(try XCTUnwrap(above.fromValue as? CGFloat), -40, accuracy: 0.5, "from 40 points up, where it showed")
        XCTAssertEqual(above.perceptualDuration, 0.3, accuracy: 0.001)
        XCTAssertEqual(above.bounce, 0, accuracy: 0.001)
        XCTAssertEqual(try XCTUnwrap(ride(leaving)?.fromValue as? CGFloat), -40, accuracy: 0.5, "the leaving row comes down with it")
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[8]))?.fromValue as? CGFloat), -40, accuracy: 0.5, "and the row the move mounted above it")
        XCTAssertNil(ride(try XCTUnwrap(p.views[14])), "the row after it stays where it showed")
    }

    /// The same removal while the list is still opening (it has not shown its
    /// settled first rows): the row still leaves with its exit, but the rows
    /// take their places with no ride (LLP 1010 §6.12, "Only a live list").
    func testARemovalBeforeTheListSettlesMovesNoRow() throws {
        let p = presenter()
        _ = try list(p)
        let seq = String(try XCTUnwrap(p.listHost.entries[1]?.cursor.sequence))
        p.apply(wireBatch([["op": "collections", "items": [["view": 1, "revision": 3, "scrollSequence": 0, "count": 49, "totalExtent": 1960, "rows": rows([8, 10, 14]),
            "correction": ["scrollSequence": seq, "offset": 1660, "smooth": false]]]],
            ["op": "exit", "id": 12],
            ["op": "create", "id": 8, "kind": "view"],
            ["op": "children", "id": 1, "ids": [8, 10, 14]],
            ["op": "frame", "id": 8, "x": 0.0, "y": 1840.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 14, "x": 0.0, "y": 1920.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 1960.0]]))
        for id: UInt32 in [8, 10, 14] { XCTAssertNil(ride(try XCTUnwrap(p.views[id])), "row \(id) takes its place") }
    }

    /// A list a batch emptied, then refilled by a runner commit that rode
    /// (its followed end moving smoothly to the new rows): the new rows
    /// showed nowhere, so none rides, and the port keeps the platform's
    /// smooth scroll rather than jumping (LLP 1010 §6.12).
    func testARefilledListRidesNoRowAndKeepsItsSmoothMove() throws {
        let p = presenter()
        _ = try list(p)
        let seq = String(try XCTUnwrap(p.listHost.entries[1]?.cursor.sequence))
        p.apply(wireBatch([["op": "collections", "items": [["view": 1, "revision": 3, "scrollSequence": 0, "count": 0, "totalExtent": 0, "rows": rows([]),
            "correction": ["scrollSequence": seq, "offset": 0, "smooth": false], "live": true]]],
            ["op": "children", "id": 1, "ids": []],
            ["op": "content", "id": 1, "w": 300.0, "h": 0.0]]))
        let seq2 = String(try XCTUnwrap(p.listHost.entries[1]?.cursor.sequence))
        var refilled = wireBatch([["op": "collections", "items": [["view": 1, "revision": 4, "scrollSequence": 0, "count": 15, "totalExtent": 600, "rows": rows([20, 22, 24]),
            "correction": ["scrollSequence": seq2, "offset": 300, "smooth": true], "live": true]]],
            ["op": "create", "id": 20, "kind": "view"], ["op": "create", "id": 22, "kind": "view"], ["op": "create", "id": 24, "kind": "view"],
            ["op": "children", "id": 1, "ids": [20, 22, 24]],
            ["op": "frame", "id": 20, "x": 0.0, "y": 480.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 22, "x": 0.0, "y": 520.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 24, "x": 0.0, "y": 560.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 600.0]])
        refilled.rides = [1]
        p.apply(refilled)
        for id: UInt32 in [20, 22, 24] { XCTAssertNil(ride(try XCTUnwrap(p.views[id])), "row \(id) showed nowhere before") }
        XCTAssertTrue(p.listHost.animating.contains(1) || p.listHost.startOwed.contains(1), "the port moves by the platform's smooth scroll")
    }

    /// A batch that replaces every row the port showed rides no row and keeps its smooth move while the only row it
    /// keeps is out of the port, or in it but hidden: neither says where the new rows showed (LLP 1010 §6.12).
    func testAReplacementKeepingOnlyARowThatDidNotShowRidesNoRow() throws {
        for (y, hidden) in [(100.0, false), (1900.0, true)] {
            let p = presenter()
            _ = try list(p)
            p.apply(wireBatch([["op": "collections", "items": [["view": 1, "revision": 3, "scrollSequence": 0, "count": 50, "totalExtent": 2000, "rows": rows([30, 10, 12, 14]), "correction": NSNull(), "live": true]]],
                ["op": "create", "id": 30, "kind": "view"], ["op": "children", "id": 1, "ids": [30, 10, 12, 14]],
                ["op": "frame", "id": 30, "x": 0.0, "y": y, "w": 300.0, "h": 40.0]]))
            try XCTUnwrap(p.views[30]).isHidden = hidden
            let seq = String(try XCTUnwrap(p.listHost.entries[1]?.cursor.sequence))
            var replaced = wireBatch([["op": "collections", "items": [["view": 1, "revision": 4, "scrollSequence": 0, "count": 60, "totalExtent": 2400, "rows": rows([30, 40, 42, 44]),
                "correction": ["scrollSequence": seq, "offset": 2100, "smooth": true], "live": true]]],
                ["op": "create", "id": 40, "kind": "view"], ["op": "create", "id": 42, "kind": "view"], ["op": "create", "id": 44, "kind": "view"],
                ["op": "children", "id": 1, "ids": [30, 40, 42, 44]],
                ["op": "frame", "id": 40, "x": 0.0, "y": 2280.0, "w": 300.0, "h": 40.0],
                ["op": "frame", "id": 42, "x": 0.0, "y": 2320.0, "w": 300.0, "h": 40.0],
                ["op": "frame", "id": 44, "x": 0.0, "y": 2360.0, "w": 300.0, "h": 40.0],
                ["op": "content", "id": 1, "w": 300.0, "h": 2400.0]])
            replaced.rides = [1]
            p.apply(replaced)
            for id: UInt32 in [40, 42, 44] { XCTAssertNil(ride(try XCTUnwrap(p.views[id])), "row \(id) showed nowhere before (kept row at \(y), hidden \(hidden))") }
            XCTAssertTrue(p.listHost.animating.contains(1) || p.listHost.startOwed.contains(1), "the port moves by the platform's smooth scroll (kept row at \(y), hidden \(hidden))")
        }
    }

    /// A runner commit that grows the last row at a followed end (a receipt
    /// under it): the rows above it go up from where they showed as the port
    /// takes the new end at once. The same move in a batch the runner did not
    /// commit (a resize) takes its place with no motion.
    func testARowThatGrowsMovesTheRowsAboveItOnlyWhenACommitRides() throws {
        let p = presenter()
        let scroll = try list(p)
        let seq = String(try XCTUnwrap(p.listHost.entries[1]?.cursor.sequence))
        var grown = wireBatch([["op": "collections", "items": [["view": 1, "revision": 3, "scrollSequence": 0, "count": 50, "totalExtent": 2020, "rows": rows([10, 12, 14]),
            "correction": ["scrollSequence": seq, "offset": 1720, "smooth": false]]]],
            ["op": "frame", "id": 14, "x": 0.0, "y": 1960.0, "w": 300.0, "h": 60.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 2020.0]])
        grown.rides = [1]
        p.apply(grown)
        XCTAssertEqual(scroll.contentOffset.y, 1720, accuracy: 0.5, "the port is at the new end at once")
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[10]))?.fromValue as? CGFloat), 20, accuracy: 0.5, "the row above goes up from 20 points below")
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[14]))?.fromValue as? CGFloat), 20, accuracy: 0.5, "and the row that grew with it")
        let seq2 = String(try XCTUnwrap(p.listHost.entries[1]?.cursor.sequence))
        for view in [10, 12, 14] { p.views[UInt32(view)]?.layer.removeAllAnimations() }
        p.apply(wireBatch([["op": "collections", "items": [["view": 1, "revision": 4, "scrollSequence": 0, "count": 50, "totalExtent": 2040, "rows": rows([10, 12, 14]),
            "correction": ["scrollSequence": seq2, "offset": 1740, "smooth": false]]]],
            ["op": "frame", "id": 14, "x": 0.0, "y": 1960.0, "w": 300.0, "h": 80.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 2040.0]]))
        XCTAssertEqual(scroll.contentOffset.y, 1740, accuracy: 0.5)
        XCTAssertNil(ride(try XCTUnwrap(p.views[10])), "no commit rode it: no motion")
    }

    /// #2685: a short bottom-aligned list (`flex: 0 1 auto` at the end of a column)
    /// grows upward when rows prepend before its existing rows. The existing rows
    /// stay at the same y on screen even though their frames inside the scroll view
    /// shift downward as the scroll view's own origin moves up; neither existing nor
    /// newly mounted rows should ride a spurious gap.
    func testAShortBottomAlignedListGrowingUpwardRidesNoStationaryRow() throws {
        let p = presenter()
        // Initially two 40 pt rows sit at the bottom of the 400 pt viewport (y = 320..400).
        p.apply(wireBatch([
            ["op": "collections", "items": [["view": 1, "revision": 1, "scrollSequence": 0, "count": 2, "totalExtent": 80, "rows": rows([10, 12]), "correction": NSNull(), "live": true]]],
            ["op": "create", "id": 1, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 10, "kind": "view"], ["op": "create", "id": 12, "kind": "view"],
            ["op": "children", "id": 1, "ids": [10, 12]], ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 320.0, "w": 300.0, "h": 80.0],
            ["op": "frame", "id": 10, "x": 0.0, "y": 0.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 12, "x": 0.0, "y": 40.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 80.0],
        ]))
        // Prepend three 40 pt rows: the scroll view grows upward to y = 200..400 while
        // rows 10 and 12 stay at screen y = 320 and 360 (local y = 120 and 160).
        var prepended = wireBatch([
            ["op": "collections", "items": [["view": 1, "revision": 2, "scrollSequence": 0, "count": 5, "totalExtent": 200, "rows": rows([4, 6, 8, 10, 12]), "correction": NSNull(), "live": true]]],
            ["op": "create", "id": 4, "kind": "view"], ["op": "create", "id": 6, "kind": "view"], ["op": "create", "id": 8, "kind": "view"],
            ["op": "children", "id": 1, "ids": [4, 6, 8, 10, 12]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 200.0, "w": 300.0, "h": 200.0],
            ["op": "frame", "id": 4, "x": 0.0, "y": 0.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 6, "x": 0.0, "y": 40.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 8, "x": 0.0, "y": 80.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 10, "x": 0.0, "y": 120.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 12, "x": 0.0, "y": 160.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 200.0],
        ])
        prepended.rides = [1]
        p.apply(prepended)
        for id: UInt32 in [4, 6, 8, 10, 12] {
            XCTAssertNil(ride(try XCTUnwrap(p.views[id])), "row \(id) must not ride when existing rows did not move on screen")
        }
    }

    /// Expanding rows in the middle of a list (between parting neighbors that kept
    /// their pre-batch order): inserted rows clamp their starting position into
    /// [aboveStart, belowStart] so they never start past either neighbor.
    func testRowsInsertedBetweenPartingNeighborsStayBetweenTheirStartingPositions() throws {
        let p = presenter()
        // Tall parent (200 pt) followed directly by sibling below (40 pt).
        p.apply(wireBatch([
            ["op": "collections", "items": [["view": 1, "revision": 1, "scrollSequence": 0, "count": 2, "totalExtent": 240, "rows": rows([10, 20]), "correction": NSNull(), "live": true]]],
            ["op": "create", "id": 1, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 10, "kind": "view"], ["op": "create", "id": 20, "kind": "view"],
            ["op": "children", "id": 1, "ids": [10, 20]], ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 380.0],
            ["op": "frame", "id": 10, "x": 0.0, "y": 0.0, "w": 300.0, "h": 200.0],
            ["op": "frame", "id": 20, "x": 0.0, "y": 200.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 240.0],
        ]))

        // Insert one 40 pt reply under the 200 pt parent: its top (200) is closer to the
        // shifted sibling (240) than to the parent's top (0), yet it sits inside [0, 200]
        // and stays at 200 without riding across the parent.
        var one = wireBatch([
            ["op": "collections", "items": [["view": 1, "revision": 2, "scrollSequence": 0, "count": 3, "totalExtent": 280, "rows": rows([10, 12, 20]), "correction": NSNull(), "live": true]]],
            ["op": "create", "id": 12, "kind": "view"],
            ["op": "children", "id": 1, "ids": [10, 12, 20]],
            ["op": "frame", "id": 12, "x": 0.0, "y": 200.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 20, "x": 0.0, "y": 240.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 280.0],
        ])
        one.rides = [1]
        p.apply(one)
        XCTAssertNil(ride(try XCTUnwrap(p.views[10])), "stationary parent does not ride")
        XCTAssertNil(ride(try XCTUnwrap(p.views[12])), "inserted reply does not ride down over its parent")
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[20]))?.fromValue as? CGFloat), -40, accuracy: 0.5, "sibling below rides down from where it showed")

        // Insert two more 40 pt replies after row 12 while rows 10 and 12 also shift down
        // by 20 pt (e.g. an earlier row grew): row 12 starts at 200 and row 20 starts at 240,
        // so both inserted rows start at 240 (offsets -20 and -60) rather than crossing row 12
        // or starting past row 20.
        for id: UInt32 in [10, 12, 20] { p.views[id]?.layer.removeAllAnimations() }
        var nested = wireBatch([
            ["op": "collections", "items": [["view": 1, "revision": 3, "scrollSequence": 0, "count": 5, "totalExtent": 380, "rows": rows([10, 12, 14, 16, 20]), "correction": NSNull(), "live": true]]],
            ["op": "create", "id": 14, "kind": "view"], ["op": "create", "id": 16, "kind": "view"],
            ["op": "children", "id": 1, "ids": [10, 12, 14, 16, 20]],
            ["op": "frame", "id": 10, "x": 0.0, "y": 20.0, "w": 300.0, "h": 200.0],
            ["op": "frame", "id": 12, "x": 0.0, "y": 220.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 14, "x": 0.0, "y": 260.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 16, "x": 0.0, "y": 300.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 20, "x": 0.0, "y": 340.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 380.0],
        ])
        nested.rides = [1]
        p.apply(nested)
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[14]))?.fromValue as? CGFloat), -20, accuracy: 0.5, "first inserted row starts at 240, between row 12 (200) and row 20 (240)")
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[16]))?.fromValue as? CGFloat), -60, accuracy: 0.5, "second inserted row starts at 240 without crossing row 12 or starting past row 20")
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[20]))?.fromValue as? CGFloat), -100, accuracy: 0.5, "sibling below rides the full -100 pt")

        // Followed-end insertion: the port shifts down by 80 pt so row 16 (at screen 220)
        // starts at screen 300 (+80) while row 20 stays at screen 340 (0). Row 18 (screen
        // 260) clamps its start to 300 (+40) so row 16 never crosses over it; row 19
        // (screen 300) already sits inside [300, 340] and does not ride.
        for id: UInt32 in [10, 12, 14, 16, 20] { p.views[id]?.layer.removeAllAnimations() }
        let seq = String(try XCTUnwrap(p.listHost.entries[1]?.cursor.sequence))
        var followed = wireBatch([
            ["op": "collections", "items": [["view": 1, "revision": 4, "scrollSequence": 0, "count": 7, "totalExtent": 460, "rows": rows([10, 12, 14, 16, 18, 19, 20]),
                "correction": ["scrollSequence": seq, "offset": 80, "smooth": false], "live": true]]],
            ["op": "create", "id": 18, "kind": "view"], ["op": "create", "id": 19, "kind": "view"],
            ["op": "children", "id": 1, "ids": [10, 12, 14, 16, 18, 19, 20]],
            ["op": "frame", "id": 18, "x": 0.0, "y": 340.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 19, "x": 0.0, "y": 380.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 20, "x": 0.0, "y": 420.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 460.0],
        ])
        followed.rides = [1]
        p.apply(followed)
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[16]))?.fromValue as? CGFloat), 80, accuracy: 0.5, "row above moves up by +80 pt")
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[18]))?.fromValue as? CGFloat), 40, accuracy: 0.5, "first row inserted at followed end starts at row 16's start (300) without crossing it")
        XCTAssertNil(ride(try XCTUnwrap(p.views[19])), "second row inserted at followed end already sits inside [300, 340]")
        XCTAssertNil(ride(try XCTUnwrap(p.views[20])), "row anchored at the end stays put")
    }

    /// When shown neighbors swapped order across the batch (aboveStart > belowStart),
    /// they did not part to open a gap; a row mounted between them falls back to
    /// riding with its nearest shown neighbor instead of clamping.
    func testRowInsertedBetweenSwappedNeighborsFallsBackToNearestAnchor() throws {
        let p = presenter()
        // Before the batch: B (20) at y = 0, A (10) at y = 40.
        p.apply(wireBatch([
            ["op": "collections", "items": [["view": 1, "revision": 1, "scrollSequence": 0, "count": 2, "totalExtent": 80, "rows": rows([20, 10]), "correction": NSNull(), "live": true]]],
            ["op": "create", "id": 1, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 20, "kind": "view"], ["op": "create", "id": 10, "kind": "view"],
            ["op": "children", "id": 1, "ids": [20, 10]], ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 300.0],
            ["op": "frame", "id": 20, "x": 0.0, "y": 0.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 10, "x": 0.0, "y": 40.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 80.0],
        ]))
        // After the batch: A (10) moves to y = 0 (+40), new X (15) mounts at y = 40,
        // and B (20) moves to y = 140 (-140). Since aboveStart (40) > belowStart (0),
        // X falls back to nearest neighbor A and inherits +40.
        var swapped = wireBatch([
            ["op": "collections", "items": [["view": 1, "revision": 2, "scrollSequence": 0, "count": 3, "totalExtent": 180, "rows": rows([10, 15, 20]), "correction": NSNull(), "live": true]]],
            ["op": "create", "id": 15, "kind": "view"],
            ["op": "children", "id": 1, "ids": [10, 15, 20]],
            ["op": "frame", "id": 10, "x": 0.0, "y": 0.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 15, "x": 0.0, "y": 40.0, "w": 300.0, "h": 100.0],
            ["op": "frame", "id": 20, "x": 0.0, "y": 140.0, "w": 300.0, "h": 40.0],
            ["op": "content", "id": 1, "w": 300.0, "h": 180.0],
        ])
        swapped.rides = [1]
        p.apply(swapped)
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[10]))?.fromValue as? CGFloat), 40, accuracy: 0.5, "A moves up by +40 pt")
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[15]))?.fromValue as? CGFloat), 40, accuracy: 0.5, "X falls back to nearest neighbor A (+40 pt) across swapped anchors")
        XCTAssertEqual(try XCTUnwrap(ride(try XCTUnwrap(p.views[20]))?.fromValue as? CGFloat), -140, accuracy: 0.5, "B moves down by -140 pt")
    }
}
#endif
