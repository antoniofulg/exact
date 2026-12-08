#if os(iOS)
import ExactCore
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation
@testable import ExactControls
@testable import ExactCollections
@testable import ExactFlights

/// A batch that only builds, moves or drops a virtualized list's rows (a
/// fling's fills, many a second) skips the route projection; anything the
/// projection reads, or anything outside such rows, runs it.
final class ListRowsIOSTests: XCTestCase {
    func snapshot(_ view: Int, revision: Int) -> [String: Any] {
        ["view": view, "revision": revision, "scrollSequence": 0, "count": 50, "totalExtent": 2000,
         "rows": [["view": view * 10, "root": view * 10, "epoch": 1]]]
    }
    /// 30 holds a header 50, which holds a virtualized list 4 (row 40 > 42),
    /// a virtualized list 1 (row 10 > 11), a tab 70 whose face is 71, and a
    /// virtualized list 5 whose row 80 holds a tablist 81.
    func presenter() -> Presenter {
        let p = Presenter()
        p.apply(wireBatch([
            ["op": "collections", "items": [snapshot(1, revision: 1), snapshot(4, revision: 1), snapshot(5, revision: 1)]],
            ["op": "create", "id": 30, "kind": "view"],
            ["op": "create", "id": 1, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 10, "kind": "view"], ["op": "create", "id": 11, "kind": "view"],
            ["op": "create", "id": 50, "kind": "view", "props": ["semanticTag": "header"]],
            ["op": "create", "id": 4, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 40, "kind": "view"], ["op": "create", "id": 42, "kind": "view"],
            ["op": "children", "id": 10, "ids": [11]], ["op": "children", "id": 1, "ids": [10]],
            ["op": "children", "id": 40, "ids": [42]], ["op": "children", "id": 4, "ids": [40]],
            ["op": "children", "id": 50, "ids": [4]],
            ["op": "create", "id": 70, "kind": "view", "props": ["accessibilityRole": "tab"]], ["op": "create", "id": 71, "kind": "view"],
            ["op": "children", "id": 70, "ids": [71]],
            ["op": "create", "id": 5, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 80, "kind": "view"], ["op": "create", "id": 81, "kind": "view", "props": ["accessibilityRole": "tablist"]],
            ["op": "children", "id": 80, "ids": [81]], ["op": "children", "id": 5, "ids": [80]],
            ["op": "children", "id": 30, "ids": [50, 1, 70, 5]], ["op": "roots", "ids": [30]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 300.0],
        ]))
        return p
    }

    func testRowsBuiltMovedAndDroppedInAVirtualizedListAreOnlyListRows() {
        let p = presenter()
        XCTAssertTrue(p.listHost.owns(1))
        XCTAssertTrue(p.onlyListRows(wireBatch([
            ["op": "create", "id": 20, "kind": "view"], ["op": "create", "id": 21, "kind": "view"],
            ["op": "children", "id": 20, "ids": [21]], ["op": "children", "id": 1, "ids": [10, 20]],
            ["op": "frame", "id": 20, "x": 0.0, "y": 40.0, "w": 300.0, "h": 40.0],
            ["op": "frame", "id": 21, "x": 0.0, "y": 0.0, "w": 300.0, "h": 40.0],
            // A padded row's content box, which layout sends every box with padding or a border
            ["op": "fieldContent", "id": 20, "rect": [16.0, 12.0, 268.0, 28.0], "padding": [12.0, 16.0, 0.0, 16.0]],
            ["op": "content", "id": 1, "w": 300.0, "h": 2000.0],
            ["op": "style", "id": 11, "style": ["opacity": 0.5]],
            ["op": "present", "id": 11, "property": "opacity", "x": 0.5],
            ["op": "destroy", "id": 11],
        ])))
        // A fade outside any list that no tab, header or Back reads, and an
        // op on a node the presenter never made, change nothing it projects.
        XCTAssertTrue(p.onlyListRows(wireBatch([
            ["op": "present", "id": 30, "property": "opacity", "x": 0.0],
            ["op": "frame", "id": 999, "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0],
            ["op": "collections", "items": [snapshot(1, revision: 2)]],
        ])))
    }

    func testWhatTheProjectionReadsOrWhatIsOutsideTheRowsIsNot() {
        let p = presenter()
        for ops: [[String: Any]] in [
            [["op": "props", "id": 1, "set": ["testId": "t"]]],                    // the list's own props
            [["op": "style", "id": 30, "style": ["opacity": 0.5]]],                // outside any list
            [["op": "children", "id": 30, "ids": [1, 50]]],                        // reorders a header
            [["op": "frame", "id": 30, "x": 0.0, "y": 0.0, "w": 300.0, "h": 300.0]],
            [["op": "fieldContent", "id": 30, "rect": [8.0, 8.0, 284.0, 284.0]]],  // outside any list
            [["op": "fieldContent", "id": 42, "rect": [8.0, 8.0, 284.0, 24.0]]],   // a row under a header
            [["op": "present", "id": 71, "property": "opacity", "x": 0.0]],        // a tab's badge fading
            [["op": "style", "id": 42, "style": ["opacity": 0.5]]],                // a row under a header
            [["op": "children", "id": 4, "ids": [40]]],                             // a header's list
            [["op": "props", "id": 11, "set": ["accessibilityRole": "tab"]]],      // a row becoming a tab
            [["op": "style", "id": 80, "style": ["accent_color": [[0, 0, 255, 255]]]]], // a row holding a tablist
            [["op": "create", "id": 60, "kind": "view"]],                           // placed nowhere
            [["op": "create", "id": 61, "kind": "view", "props": ["accessibilityRole": "tablist"]],
             ["op": "children", "id": 10, "ids": [11, 61]]],                          // a tablist placed in a row
            [["op": "roots", "ids": [30]]],
        ] {
            XCTAssertFalse(p.onlyListRows(wireBatch(ops)), "\(ops)")
        }
        XCTAssertTrue(p.onlyListRows(wireBatch([])), "an empty batch changes no projection input")
        // A batch that says the root tabs, with no op: a placement change the views do not carry
        var said = wireBatch([])
        said.rootTabs = [RootTabs(root: 30, tablist: 61, tabs: [11], panels: [40], unsaid: false)]
        XCTAssertFalse(p.onlyListRows(said), "the projection reads the root tabs")
    }

    /// Whether a header button opens a popover is the header rule's to read
    /// (`Invocation`), wherever the popover is: rows that create, rename or
    /// drop what a header button names, a view or a paragraph's run, are no
    /// rows-only batch.
    func testWhatAHeaderButtonNamesIsReadInsideTheRows() throws {
        let p = Presenter()
        p.apply(wireBatch([
            ["op": "collections", "items": [snapshot(4, revision: 1)]],
            ["op": "create", "id": 1, "kind": "view", "props": ["navigationKey": "home"]],
            ["op": "create", "id": 5, "kind": "view", "props": ["navigationKey": "home"]],
            ["op": "create", "id": 2, "kind": "view", "props": ["semanticTag": "header"]],
            ["op": "create", "id": 3, "kind": "button", "props": ["popovertarget": "m"]],
            ["op": "create", "id": 4, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 40, "kind": "view"], ["op": "create", "id": 43, "kind": "view", "props": ["id": "m", "popover": "auto"]],
            ["op": "create", "id": 44, "kind": "text"],
            ["op": "children", "id": 2, "ids": [3]], ["op": "children", "id": 4, "ids": [40, 43, 44]],
            ["op": "children", "id": 5, "ids": [2, 4]], ["op": "children", "id": 1, "ids": [5]], ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 4, "x": 0.0, "y": 0.0, "w": 300.0, "h": 300.0],
        ]))
        XCTAssertTrue(p.onlyListRows(wireBatch([
            ["op": "create", "id": 41, "kind": "view"], ["op": "children", "id": 4, "ids": [40, 41, 43, 44]],
            ["op": "paragraph", "id": 44, "runs": [["id": 46, "parent": 44, "paint": true, "props": ["text": "plain"], "style": [:]]]],
        ])), "a plain row and a plain run")
        for ops: [[String: Any]] in [
            [["op": "create", "id": 42, "kind": "view", "props": ["id": "m", "popover": "auto"]], ["op": "children", "id": 4, "ids": [40, 42, 43]]],
            [["op": "props", "id": 40, "set": ["id": "m"]]],
            [["op": "props", "id": 43, "set": ["id": "other"]]],
            [["op": "destroy", "id": 43], ["op": "children", "id": 4, "ids": [40, 44]]],
            [["op": "paragraph", "id": 44, "runs": [["id": 45, "parent": 44, "paint": true, "props": ["id": "m", "text": "m"], "style": [:]]]]],
        ] {
            XCTAssertFalse(p.onlyListRows(wireBatch(ops)), "\(ops)")
        }
        // A paragraph holding a run the header names, destroyed with that run.
        p.apply(wireBatch([["op": "paragraph", "id": 44, "runs": [["id": 45, "parent": 44, "paint": true, "props": ["id": "m", "text": "m"], "style": [:]]]]]))
        XCTAssertFalse(p.onlyListRows(wireBatch([["op": "destroy", "id": 45], ["op": "destroy", "id": 44], ["op": "children", "id": 4, "ids": [40, 43]]])))
        XCTAssertFalse(p.onlyListRows(wireBatch([["op": "destroy", "id": 44], ["op": "children", "id": 4, "ids": [40, 43]]])))
    }

    /// A scroll view's content is rows too (a sequencer's step strips redraw
    /// eight times a second), unless the projection reads it or into it.
    func testAScrollViewsContentIsRows() {
        let p = Presenter()
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "scroll"], ["op": "create", "id": 20, "kind": "view"], ["op": "create", "id": 21, "kind": "view"],
            ["op": "create", "id": 3, "kind": "view", "props": ["semanticTag": "header"]],
            ["op": "create", "id": 4, "kind": "scroll"], ["op": "create", "id": 40, "kind": "view"],
            ["op": "create", "id": 5, "kind": "scroll"], ["op": "create", "id": 50, "kind": "view", "props": ["accessibilityRole": "tablist"]],
            ["op": "children", "id": 20, "ids": [21]], ["op": "children", "id": 2, "ids": [20]],
            ["op": "children", "id": 4, "ids": [40]], ["op": "children", "id": 3, "ids": [4]],
            ["op": "children", "id": 5, "ids": [50]],
            ["op": "children", "id": 1, "ids": [3, 2, 5]], ["op": "roots", "ids": [1]],
        ]))
        XCTAssertTrue(p.onlyListRows(wireBatch([
            ["op": "create", "id": 22, "kind": "view"], ["op": "children", "id": 20, "ids": [21, 22]],
            ["op": "frame", "id": 22, "x": 0.0, "y": 0.0, "w": 6.0, "h": 6.0],
            ["op": "style", "id": 21, "style": ["opacity": 0.4]],
            ["op": "animations", "id": 21, "specs": []],
            ["op": "destroy", "id": 22],
        ])))
        for ops: [[String: Any]] in [
            [["op": "style", "id": 40, "style": ["opacity": 0.5]]],   // a scroll in a header
            [["op": "style", "id": 50, "style": ["opacity": 0.5]]],   // a scroll holding a tablist
            [["op": "animations", "id": 1, "specs": []]],            // outside every scroll
        ] {
            XCTAssertFalse(p.onlyListRows(wireBatch(ops)), "\(ops)")
        }
    }

    /// The gate itself: a rows batch asks no sync, anything else does.
    func testOnlyARowsBatchSkipsTheProjection() {
        let p = presenter()
        let before = p.navigationHost.syncCalls
        p.apply(wireBatch([["op": "style", "id": 11, "style": ["opacity": 0.5]]]))
        XCTAssertEqual(p.navigationHost.syncCalls, before, "rows only")
        p.apply(wireBatch([["op": "style", "id": 30, "style": ["opacity": 0.5]]]))
        XCTAssertEqual(p.navigationHost.syncCalls, before + 1, "outside the rows")
    }

    func testFlatWrapperFillsSkipNavigationWhileABarChangeStillSyncs() throws {
        let p = presenter()
        defer { p.reset() }
        let scroll = try XCTUnwrap(p.views[1]?.scroll)
        let before = p.navigationHost.syncCalls
        var owed = 0
        var dependencies: ListRowDependencies?
        for row in 200..<220 {
            scroll.contentOffset.y = CGFloat((row - 200) * 40)
            if p.navigationHost.syncOwed { owed += 1 }
            p.apply(wireBatch([
                ["op": "create", "id": row, "kind": "view"],
                ["op": "children", "id": 1, "ids": [10, row]],
                ["op": "layoutHits", "id": row, "boxes": [[NSNull(), [0, 0, 300, 40], row + 1000]]],
                ["op": "frame", "id": row, "x": 0, "y": (row - 200) * 40, "w": 300, "h": 40],
                ["op": "content", "id": 1, "w": 300, "h": 2000],
            ]))
            XCTAssertNotNil(p.views[UInt32(row)]?.layoutHits)
            if let dependencies { XCTAssertTrue(p.listRowDependencies === dependencies) }
            else { dependencies = try XCTUnwrap(p.listRowDependencies) }
        }
        let syncs = p.navigationHost.syncCalls - before
        print("LANE L flat fills=20 navigation_syncs=\(syncs) sync_owed=\(owed)")
        XCTAssertEqual(owed, 0)
        XCTAssertEqual(syncs, 0)
        p.apply(wireBatch([["op": "props", "id": 50, "set": ["text": "Updated bar"]]]))
        XCTAssertEqual(p.navigationHost.syncCalls, before + syncs + 1, "bar changes sync in their own batch")
        XCTAssertNil(p.listRowDependencies, "a bar change invalidates the projection inputs")
    }

    func testBenchmarkNamedScrollerKeepsOneDependencyBuildAcrossFlatFills() throws {
        let p = presenter()
        defer { p.reset() }
        p.apply(wireBatch([
            ["op": "props", "id": 30, "set": ["navigationKey": "collection", "navigationScroll": "content-3"]],
            ["op": "props", "id": 1, "set": ["id": "content-3", "testId": "product-grid"]],
        ]))
        let syncs = p.navigationHost.syncCalls, builds = p.listRowDependencyBuilds
        // Supply the projection's resolved name without a UIKit scene.
        p.listRowDependencies = ListRowDependencies(p, routeTargets: ["content-3"])
        var rows: [[String: Any]] = [["view": 10, "root": 10, "epoch": 1, "index": 0, "size": 40, "measured": true]]
        var wrappers = [10], previousRoot = 10
        // The benchmark's first fill: ten creates, five child lists, four
        // paragraphs, three flat regions, content, frames, ranks, snapshot.
        for fill in 0..<20 {
            let root = 500 + fill * 20, wrapper = root + 14
            let ids = [root, root + 3, root + 4, root + 5, root + 7,
                       root + 9, root + 10, root + 11, root + 13, wrapper]
            let kinds = ["view", "button", "image", "text", "text", "button", "image", "text", "text", "view"]
            var ops: [[String: Any]] = zip(ids, kinds).map { id, kind in
                var op: [String: Any] = ["op": "create", "id": id, "kind": kind]
                if id == root + 5 || id == root + 11 {
                    op["style"] = ["overflow_x": "hidden", "overflow_y": "hidden", "line_clamp": 2]
                }
                return op
            }
            wrappers.append(wrapper)
            for (parent, children) in [(root, [root + 3, root + 9]),
                                       (root + 3, [root + 4, root + 5, root + 7]),
                                       (root + 9, [root + 10, root + 11, root + 13]),
                                       (wrapper, [root]), (1, wrappers)] {
                ops.append(["op": "children", "id": parent, "ids": children])
            }
            for id in [root + 5, root + 7, root + 11, root + 13] {
                ops.append(["op": "paragraph", "id": id, "runs": [
                    ["id": id + 10000, "parent": id, "paint": true, "props": ["text": "Product \(fill)"], "style": [:]],
                ]])
            }
            for (id, box) in [(root + 9, root + 12), (root + 3, root + 6), (root, root + 1)] {
                ops.append(["op": "layoutHits", "id": id, "boxes": [[NSNull(), [0, 0, 300, 40], box]]])
            }
            ops.append(["op": "content", "id": 1, "w": 300, "h": 2000])
            for id in [previousRoot, root, root + 3, root + 4, root + 5, root + 7,
                       root + 9, root + 10, root + 11, root + 13, wrapper] {
                ops.append(["op": "frame", "id": id, "x": 0, "y": 0, "w": 300, "h": 40])
                if id == root + 5 || id == root + 11 { ops.append(["op": "content", "id": id, "w": 300, "h": 40]) }
            }
            for id in [root + 7, root + 4, root + 5, root + 3, root + 13,
                       root + 10, root + 11, root + 9, root, wrapper] {
                ops.append(["op": "rank", "id": id, "rank": 0])
            }
            rows.append(["view": wrapper, "root": root, "epoch": 1, "index": fill + 1, "size": 40, "measured": true])
            ops.append(["op": "collections", "items": [["view": 1, "revision": fill + 2, "scrollSequence": 0,
                                                       "totalExtent": 2000, "count": 50, "rows": rows],
                                                      snapshot(4, revision: 1), snapshot(5, revision: 1)]])
            p.apply(wireBatch(ops))
            p.apply(wireBatch([]))
            XCTAssertEqual(p.views[UInt32(root + 5)]?.accessibilityLabel, "Product \(fill)")
            XCTAssertNotNil(p.views[UInt32(root)]?.layoutHits)
            XCTAssertNil(p.views[UInt32(root + 5)]?.scroll, "hidden overflow clips without making a scroller")
            previousRoot = root
        }
        let last = 500 + 19 * 20
        var retire: [[String: Any]] = [last + 14, last, last + 3, last + 4, last + 5,
                                       last + 7, last + 9, last + 10, last + 11, last + 13].map {
            ["op": "destroy", "id": $0]
        }
        retire += [
            ["op": "create", "id": 9900, "kind": "view"],
            ["op": "children", "id": 1, "ids": Array(wrappers.dropLast()) + [9900]],
            ["op": "frame", "id": last - 20, "x": 0, "y": 0, "w": 300, "h": 40],
            ["op": "frame", "id": 9900, "x": 0, "y": 800, "w": 300, "h": 1200],
            ["op": "rank", "id": 9900, "rank": 0],
            ["op": "collections", "items": [["view": 1, "revision": 22, "scrollSequence": 0,
                                              "totalExtent": 2000, "count": 50, "rows": Array(rows.dropLast())],
                                             snapshot(4, revision: 1), snapshot(5, revision: 1)]],
        ]
        p.apply(wireBatch(retire))
        print("LANE L benchmark fills=20 navigation_syncs=\(p.navigationHost.syncCalls - syncs) dependency_builds=\(p.listRowDependencyBuilds - builds)")
        XCTAssertEqual(p.navigationHost.syncCalls - syncs, 0)
        XCTAssertEqual(p.listRowDependencyBuilds - builds, 1)
        XCTAssertEqual(p.listHost.entries[1]?.snapshot.rows.count, 20)
        for op: [String: Any] in [
            ["op": "props", "id": 1, "set": ["id": "other"]],
            ["op": "children", "id": 1, "ids": [10, 50]],
            ["op": "frame", "id": 1, "x": 0, "y": 0, "w": 300, "h": 200],
            ["op": "rank", "id": 1, "rank": 2],
            ["op": "props", "id": 50, "set": ["text": "Updated bar"]],
            ["op": "props", "id": 70, "set": ["accessibilityLabel": "Updated tab"]],
            ["op": "props", "id": 30, "set": ["navigationKey": "other"]],
        ] {
            XCTAssertFalse(p.onlyListRows(wireBatch([op])))
        }
        let nested = wireBatch([["op": "style", "id": last - 20 + 5, "style": ["overflow_y": "auto"]]])
        XCTAssertTrue(p.onlyListRows(nested))
        XCTAssertFalse(p.onlyRowFill(nested), "a real nested scroller still needs the page passes")
        p.apply(wireBatch([["op": "props", "id": 50, "set": ["text": "Updated bar"]]]))
        XCTAssertEqual(p.navigationHost.syncCalls - syncs, 1, "a bar change syncs in its own batch")
        XCTAssertNil(p.listRowDependencies)
    }

    func testFlatRegionWithdrawalAndPromotionStayWithinTheirRows() {
        let p = presenter()
        defer { p.reset() }
        XCTAssertTrue(p.onlyListRows(wireBatch([
            ["op": "layoutHits", "id": 11, "boxes": [[NSNull(), [0, 0, 20, 20], 99]]],
            ["op": "layoutHitsWithdrawn", "id": 11, "ids": [99]],
            ["op": "create", "id": 99, "kind": "view"],
            ["op": "layoutPromote", "id": 99, "parent": 10, "frame": [0, 0, 20, 20], "children": []],
        ])))
        XCTAssertFalse(p.onlyListRows(wireBatch([["op": "layoutHits", "id": 50, "boxes": []]])), "a header is still projected")
        XCTAssertTrue(p.onlyListRows(wireBatch([["op": "style", "id": 11, "style": ["opacity": 0.5]]])))
        p.apply(wireBatch([["op": "props", "id": 11, "set": ["semanticTag": "header"]]]))
        XCTAssertFalse(p.onlyListRows(wireBatch([["op": "style", "id": 11, "style": ["opacity": 1]]])), "cached ancestry follows a new header")
    }

    func testARowFillOrdersMaterialWithoutRestoringAnUncapturedScroller() throws {
        let p = presenter()
        defer { p.reset() }
        p.apply(wireBatch([
            ["op": "props", "id": 50, "set": ["backgroundMaterial": "regular"]],
            ["op": "create", "id": 300, "kind": "scroll", "props": ["scrollFollowEnd": "true"], "style": ["overflow_y": "scroll"]],
            ["op": "children", "id": 30, "ids": [50, 1, 70, 5, 300]],
            ["op": "frame", "id": 300, "x": 0, "y": 0, "w": 300, "h": 100],
            ["op": "content", "id": 300, "w": 300, "h": 1000],
        ]))
        let scroll = try XCTUnwrap(p.views[300]?.scroll)
        let header = try XCTUnwrap(p.views[50]), material = try XCTUnwrap(header.materialView)
        let background = header.glassSlot ?? material
        XCTAssertTrue(p.materialNodes.contains(50))
        header.bringSubviewToFront(background)
        scroll.contentOffset.y = 200
        let fill = wireBatch([
            ["op": "create", "id": 200, "kind": "view"],
            ["op": "children", "id": 1, "ids": [10, 200]],
            ["op": "layoutHits", "id": 200, "boxes": [[NSNull(), [0, 0, 300, 40], 1200]]],
            ["op": "frame", "id": 200, "x": 0, "y": 40, "w": 300, "h": 40],
            ["op": "fieldContent", "id": 200, "rect": [12, 8, 276, 24], "padding": [8, 12, 8, 12]],
        ])
        XCTAssertTrue(p.onlyListRows(fill))
        XCTAssertTrue(p.onlyRowFill(fill), "a padded row is a row fill")
        // The list's own content box reaches no projection input, but the page passes read the port
        let port = wireBatch([["op": "fieldContent", "id": 1, "rect": [0, 8, 300, 284], "padding": [8, 0, 8, 0]]])
        XCTAssertTrue(p.onlyListRows(port))
        XCTAssertFalse(p.onlyRowFill(port))
        let before = p.navigationHost.syncCalls
        p.apply(fill)
        XCTAssertEqual(scroll.contentOffset.y, 200, accuracy: 0.5)
        XCTAssertTrue(header.subviews.first === background, "material still goes behind its content")
        XCTAssertEqual(p.navigationHost.syncCalls, before)
    }

    func testARowFillStillFlushesAPendingAuthoredOffset() throws {
        let p = presenter()
        defer { p.reset() }
        p.apply(wireBatch([
            ["op": "create", "id": 300, "kind": "scroll", "style": ["overflow_y": "scroll"]],
            ["op": "children", "id": 30, "ids": [50, 1, 70, 5, 300]],
            ["op": "frame", "id": 300, "x": 0, "y": 0, "w": 300, "h": 100],
            ["op": "content", "id": 300, "w": 300, "h": 2000],
        ]))
        let node = try XCTUnwrap(p.views[300]), scroll = try XCTUnwrap(node.scroll)
        node.pendingScrollTop = 80
        let before = p.navigationHost.syncCalls
        p.apply(wireBatch([
            ["op": "create", "id": 200, "kind": "view"],
            ["op": "children", "id": 1, "ids": [10, 200]],
            ["op": "frame", "id": 200, "x": 0, "y": 40, "w": 300, "h": 40],
        ]))
        XCTAssertEqual(scroll.contentOffset.y, 80, accuracy: 0.5)
        XCTAssertNil(node.pendingScrollTop)
        XCTAssertFalse(p.pendingScrolls.contains(300))
        XCTAssertEqual(p.navigationHost.syncCalls, before)
    }

    func testARowsBatchFollowsAReplacedPhysicalScrollBackend() throws {
        for snapshotsOnly in [false, true] {
            let p = presenter()
            defer { p.reset() }
            p.viewport.frame = CGRect(x: 0, y: 0, width: 300, height: 300)
            p.apply(wireBatch([["op": "frame", "id": 30, "x": 0, "y": 0, "w": 300, "h": 300]]))
            let list = try XCTUnwrap(p.views[1]), original = try XCTUnwrap(list.scroll)
            XCTAssertTrue(p.navigationHost.scrollsToTopSelection === original)
            let replacement = UIScrollView(frame: original.frame)
            replacement.contentSize = original.contentSize
            list.addSubview(replacement)
            list.mountNativeScrollView(replacement)
            if snapshotsOnly {
                p.apply(wireBatch([["op": "collections", "items": [snapshot(1, revision: 2), snapshot(4, revision: 2), snapshot(5, revision: 2)]]]))
            } else {
                p.apply(wireBatch([
                    ["op": "create", "id": 200, "kind": "view"],
                    ["op": "children", "id": 1, "ids": [10, 200]],
                    ["op": "frame", "id": 200, "x": 0, "y": 40, "w": 300, "h": 40],
                ]))
            }
            XCTAssertTrue(p.navigationHost.scrollsToTopSelection === replacement)
            XCTAssertTrue(replacement.scrollsToTop)
            XCTAssertFalse(original.scrollsToTop)
        }
    }

    func testFlatShopRowsDoNotSyncNavigationDuringCollectionScroll() throws {
        let session = ExactApp.shared.makeSession(label: "flat-fill-navigation")
        session.runtime.setLaunchModes(flatNodes: true)
        session.clock = 0
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 240))
        let host = UIViewController(), view = ExactView(session: session)
        window.rootViewController = host
        window.makeKeyAndVisible()
        host.view.addSubview(view)
        view.frame = window.bounds
        defer { session.destroy(); window.isHidden = true }
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_LAYOUT_ONLY_ROW_PLAN"])
        XCTAssertNil(session.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: window.bounds.size).error)
        view.layoutIfNeeded()
        let p = session.presenter
        p.listHost.settle()
        session.drainFill()
        let list = try XCTUnwrap(p.views.values.first { $0.props["testId"] == "list" })
        let scroll = try XCTUnwrap(list.scroll)
        let before = p.navigationHost.syncCalls
        var hits = 0, owed = 0
        session.onApplyForTests = { batch in
            hits += batch.ops.filter { $0.op == .layoutHits }.count
            if p.navigationHost.syncOwed { owed += 1 }
        }
        for y in [300, 600, 900, 1200, 900, 600, 300, 0] {
            scroll.contentOffset.y = CGFloat(y)
            p.listHost.settle()
            session.drainFill()
        }
        session.onApplyForTests = nil
        let syncs = p.navigationHost.syncCalls - before
        print("LANE L shop scroll layout_hits=\(hits) navigation_syncs=\(syncs) sync_owed=\(owed)")
        XCTAssertGreaterThan(hits, 0, "the scroll builds rows with omitted wrappers")
        XCTAssertEqual(owed, 0)
        XCTAssertEqual(syncs, 0)
    }

    /// Duo Lab's Images in small: a route's header over the list it names as
    /// its scroller, of padded rows holding a picture and a caption. Every batch
    /// the list's travel makes is rows-only, so the scroll runs no navigation
    /// sync. The batches are layout's own, not listed ops, so an op layout comes
    /// to send such rows (a padded box's `fieldContent` was one) shows here.
    func testImageRowsUnderARouteHeaderDoNotSyncNavigationWhileScrolling() throws {
        let session = ExactApp.shared.makeSession(label: "image-rows-navigation")
        session.clock = 0
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 700))
        let host = UIViewController(), view = ExactView(session: session)
        window.rootViewController = host
        window.makeKeyAndVisible()
        host.view.addSubview(view)
        view.frame = window.bounds
        defer { session.destroy(); window.isHidden = true }
        XCTAssertNil(session.boot(plan: try fixturePlan("IMAGE_ROWS_ROUTE"), size: window.bounds.size).error)
        view.layoutIfNeeded()
        let p = session.presenter
        p.listHost.settle()
        session.drainFill()
        let list = try XCTUnwrap(p.views.values.first { $0.props["testId"] == "image-rows" })
        let scroll = try XCTUnwrap(list.scroll)
        let entry = try XCTUnwrap(p.listHost.entries[list.id])
        XCTAssertNotNil(p.navigationHost.primaryNavigation, "the route is UIKit's")
        XCTAssertTrue(p.navigationHost.scrollsToTopSelection === scroll, "the route names the list as its scroller")
        let syncs = p.navigationHost.syncCalls, rows = entry.rowsAdded
        var kinds = Set<String>()
        session.onApplyForTests = { batch in kinds.formUnion(batch.ops.map { "\($0.op)" }) }
        for y in stride(from: 300, through: 6000, by: 300) {
            scroll.contentOffset.y = CGFloat(y)
            p.listHost.settle()
            session.drainFill()
        }
        session.onApplyForTests = nil
        XCTAssertGreaterThan(entry.rowsAdded - rows, 10, "the scroll built the rows it passed")
        XCTAssertTrue(kinds.contains("fieldContent"), "padded rows carry their content boxes")
        XCTAssertEqual(p.navigationHost.syncCalls - syncs, 0, "the scroll's batches carried \(kinds.sorted())")
        XCTAssertFalse(p.navigationHost.syncScheduled, "nor is one left for a later turn")
    }

    /// A batch that changes a list's rows configures the controls of the
    /// rows it builds, and leaves those of the rows it keeps as they were;
    /// a row it moves under a box that says it is unavailable takes that.
    func testARowsBatchLeavesTheControlsOfTheRowsItKeeps() throws {
        let p = Presenter()
        func row(_ id: Int, y: Double) -> [[String: Any]] {
            [["op": "create", "id": id, "kind": "view"],
             ["op": "create", "id": id + 1, "kind": "control", "props": ["type": "checkbox", "accessibilityLabel": "Done \(id)"]],
             ["op": "children", "id": id, "ids": [id + 1]],
             ["op": "frame", "id": id, "x": 0.0, "y": y, "w": 300.0, "h": 48.0],
             ["op": "frame", "id": id + 1, "x": 16.0, "y": 13.0, "w": 22.0, "h": 22.0]]
        }
        p.apply(wireBatch([
            ["op": "collections", "items": [["view": 1, "revision": 1, "scrollSequence": 0, "count": 50, "totalExtent": 2400,
                                              "rows": [["view": 10, "root": 10, "epoch": 1]]]]],
            ["op": "create", "id": 30, "kind": "view"],
            ["op": "create", "id": 1, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 40, "kind": "view", "props": ["accessibilityDisabled": "true"]],
        ] + row(10, y: 0) + [
            ["op": "children", "id": 1, "ids": [10]], ["op": "children", "id": 30, "ids": [1, 40]], ["op": "roots", "ids": [30]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 300.0],
        ]))
        let kept = try XCTUnwrap(p.controls.controls[11] as? ExactCheckbox)
        XCTAssertEqual(kept.accessibilityLabel, "Done 10")
        kept.accessibilityLabel = "as the last sync left it"

        p.apply(wireBatch(row(20, y: 48) + [["op": "children", "id": 1, "ids": [10, 20]],
                                            ["op": "content", "id": 1, "w": 300.0, "h": 2400.0]]))
        XCTAssertEqual(try XCTUnwrap(p.controls.controls[21]).accessibilityLabel, "Done 20", "a new row's control is configured")
        XCTAssertEqual(kept.accessibilityLabel, "as the last sync left it", "a kept row's control is not configured again")
        XCTAssertFalse(kept.ariaUnavailable)

        p.apply(wireBatch([["op": "children", "id": 1, "ids": [20]], ["op": "children", "id": 40, "ids": [10]]]))
        XCTAssertTrue(kept.ariaUnavailable, "a row moved under an unavailable box takes it")
        XCTAssertEqual(kept.accessibilityLabel, "Done 10")
    }

    /// A button update inside a list row keeps the presenter on the row-only
    /// fast path when `controlReads` names only controls inside list rows.
    func testRowButtonUpdateStaysOnListRowFastPath() throws {
        let p = Presenter()
        p.apply(wireBatch([
            ["op": "collections", "items": [["view": 1, "revision": 1, "scrollSequence": 0, "count": 50, "totalExtent": 2400,
                                              "rows": [["view": 10, "root": 10, "epoch": 1]]]]],
            ["op": "create", "id": 30, "kind": "view"],
            ["op": "create", "id": 1, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 10, "kind": "view"],
            ["op": "create", "id": 11, "kind": "control", "props": ["type": "button", "buttonStyle": "gray"]],
            ["op": "children", "id": 10, "ids": [11]],
            ["op": "children", "id": 1, "ids": [10]],
            ["op": "children", "id": 30, "ids": [1]],
            ["op": "roots", "ids": [30]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 300.0],
            ["op": "frame", "id": 10, "x": 0.0, "y": 0.0, "w": 300.0, "h": 48.0],
            ["op": "frame", "id": 11, "x": 16.0, "y": 8.0, "w": 72.0, "h": 32.0],
        ]))
        let syncsBefore = p.navigationHost.syncCalls
        var batch = wireBatch([
            ["op": "props", "id": 11, "props": ["buttonStyle": "filled"]],
        ])
        batch.controls = true
        batch.controlReads = [11: ControlRead(face: #"{"title":"♥ 4","style":"filled"}"#.data(using: .utf8))]
        XCTAssertTrue(p.onlyListRows(batch), "control update inside a list row stays on the list-row fast path")
        p.apply(batch)
        XCTAssertEqual(p.navigationHost.syncCalls, syncsBefore, "row button update must not trigger navigation sync")
    }

    /// A list row-fill batch on a page with dialogs and a segmented control
    /// skips `menus.sync()` and `segments.sync()` when the rows hold no menu,
    /// dialog, invoker, context menu or link; introducing or modifying any of
    /// those, or having an active presentation open, runs `menus.sync()`.
    func testRowFillSkipsMenusAndSegmentsUnlessRowOrPresentationTouchesMenus() {
        let p = Presenter()
        let segHost = p.segments as? SegmentHost
        p.apply(wireBatch([
            ["op": "collections", "items": [snapshot(1, revision: 1)]],
            ["op": "create", "id": 30, "kind": "view"],
            // Page dialogs + invoker + segmented control outside the list
            ["op": "create", "id": 40, "kind": "button", "props": ["commandfor": "dlg-1", "command": "show-modal"]],
            ["op": "create", "id": 41, "kind": "view", "props": ["semanticTag": "dialog", "id": "dlg-1"]],
            ["op": "create", "id": 50, "kind": "view", "props": ["accessibilityRole": "tablist"]],
            ["op": "create", "id": 51, "kind": "button", "props": ["accessibilityRole": "tab"], "handlers": ["press"]],
            ["op": "create", "id": 52, "kind": "button", "props": ["accessibilityRole": "tab"], "handlers": ["press"]],
            ["op": "children", "id": 50, "ids": [51, 52]],
            // Virtualized list with a plain row
            ["op": "create", "id": 1, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 10, "kind": "view"],
            ["op": "create", "id": 11, "kind": "text", "props": ["text": "Row 0"]],
            ["op": "children", "id": 10, "ids": [11]],
            ["op": "children", "id": 1, "ids": [10]],
            ["op": "children", "id": 30, "ids": [40, 41, 50, 1]],
            ["op": "roots", "ids": [30]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 300.0],
        ]))

        // 1. Plain row-fill batch skips both `menus.sync()` and `segments.sync()`.
        let menusBefore = p.menus.kept.syncCount
        let segmentsBefore = segHost?.syncCount ?? 0
        p.apply(wireBatch([
            ["op": "create", "id": 20, "kind": "view"],
            ["op": "create", "id": 21, "kind": "text", "props": ["text": "Row 1"]],
            ["op": "children", "id": 20, "ids": [21]],
            ["op": "children", "id": 1, "ids": [10, 20]],
            ["op": "frame", "id": 20, "x": 0.0, "y": 50.0, "w": 300.0, "h": 50.0],
        ]))
        XCTAssertEqual(p.menus.kept.syncCount, menusBefore, "plain row fill skips MenuHost.sync")
        XCTAssertEqual(segHost?.syncCount ?? 0, segmentsBefore, "plain row fill skips SegmentHost.sync")

        // 2. Adding a row carrying a `contextPopover` runs `menus.sync()`; editing a plain
        //    sibling row skips it, while editing or removing the menu row itself runs it (#3287).
        p.apply(wireBatch([
            ["op": "create", "id": 22, "kind": "view", "props": ["contextPopover": "ctx-1"]],
            ["op": "children", "id": 1, "ids": [10, 20, 22]],
        ]))
        XCTAssertEqual(p.menus.kept.syncCount, menusBefore + 1, "new contextPopover row triggers MenuHost.sync")
        XCTAssertEqual(segHost?.syncCount ?? 0, segmentsBefore, "segments still skipped on row fill")

        p.apply(wireBatch([["op": "props", "id": 11, "props": ["text": "Row 0 edited"]]]))
        XCTAssertEqual(p.menus.kept.syncCount, menusBefore + 1, "plain sibling row skips MenuHost.sync")

        p.apply(wireBatch([["op": "props", "id": 22, "set": ["accessibilityLabel": "Menu row"]]]))
        XCTAssertEqual(p.menus.kept.syncCount, menusBefore + 2, "editing menu row itself runs MenuHost.sync")

        p.apply(wireBatch([
            ["op": "children", "id": 1, "ids": [10, 20]],
            ["op": "destroy", "id": 22],
        ]))
        let afterRemove = p.menus.kept.syncCount
        XCTAssertEqual(afterRemove, menusBefore + 3, "removing menu row runs MenuHost.sync")
        p.apply(wireBatch([["op": "props", "id": 11, "props": ["text": "Row 0 clean again"]]]))
        XCTAssertEqual(p.menus.kept.syncCount, afterRemove, "plain row stays skipped after removal")

        // 3. A row carrying a `commandfor` invoker or shadowing an invoked dialog id runs `menus.sync()`.
        p.apply(wireBatch([
            ["op": "create", "id": 23, "kind": "button", "props": ["commandfor": "dlg-1", "command": "show-modal"]],
            ["op": "children", "id": 1, "ids": [10, 20, 23]],
        ]))
        XCTAssertEqual(p.menus.kept.syncCount, afterRemove + 1, "row invoker triggers MenuHost.sync")
        p.apply(wireBatch([
            ["op": "children", "id": 1, "ids": [10, 20]],
            ["op": "destroy", "id": 23],
        ]))

        // 4. An active kept menu keeps `menus.sync()` running during row fills.
        let beforeActive = p.menus.kept.syncCount
        p.menus.kept.keeps = true
        p.apply(wireBatch([
            ["op": "props", "id": 11, "props": ["text": "Row 0 while menu open"]],
        ]))
        XCTAssertEqual(p.menus.kept.syncCount, beforeActive + 1, "active kept menu forces MenuHost.sync")
        p.menus.kept.keeps = false

        // 5. A row paragraph with an inline link triggers `menus.sync()`.
        let beforeLink = p.menus.kept.syncCount
        p.apply(wireBatch([
            ["op": "paragraph", "id": 11, "runs": [["id": 90, "parent": 11, "paint": true,
              "props": ["text": "Expo", "href": "https://expo.dev"], "style": [:]]]],
        ]))
        XCTAssertEqual(p.menus.kept.syncCount, beforeLink + 1, "inline link in row triggers MenuHost.sync")
    }

    private func hostedPresenter(height: CGFloat = 600) -> (Presenter, UIWindow, UIViewController) {
        let p = Presenter()
        let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene
        let window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: height))
        window.frame = CGRect(x: 0, y: 0, width: 400, height: height)
        let host = UIViewController()
        window.rootViewController = host
        window.makeKeyAndVisible()
        host.view.addSubview(p.viewport)
        p.viewport.frame = window.bounds
        return (p, window, host)
    }

    private func flatRedStyle() -> [String: Any] {
        ["width": 10.0, "height": 10.0,
         "background_color": [[0, 0, 0, 0], [255, 0, 0, 255]],
         "border_radius_top_left": 2.0, "border_radius_top_right": 6.0]
    }

    private func labelButton(_ id: Int, textID: Int, _ label: String, props: [String: Any], handlers: [String] = []) -> [[String: Any]] {
        [["op": "create", "id": id, "kind": "button", "props": props, "handlers": handlers],
         ["op": "create", "id": textID, "kind": "text", "props": ["text": label]],
         ["op": "children", "id": id, "ids": [textID]]]
    }

    /// Issue #3189: 150 mounted menus across 20 empty batches with no op between
    /// them run `MenuHost.sync()` at most once (the first empty batch pays the
    /// post-ops sync; the remaining 19 skip), while metadata batches and active
    /// or pending menu state still sync.
    func testEmptyBatchSkipsMenusOnIdlePageAndSyncsMetadataOrInFlightState() throws {
        let (p, window, _) = hostedPresenter(height: 800)
        defer { p.reset(); window.isHidden = true }

        var ops: [[String: Any]] = [
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "list"],
            ["op": "create", "id": 3, "kind": "control", "props": ["type": "button", "popovertarget": "menu-0"]],
            ["op": "create", "id": 4, "kind": "button", "props": ["commandfor": "confirm-1", "command": "show-modal"]],
            ["op": "create", "id": 5, "kind": "view", "props": ["semanticTag": "dialog", "id": "confirm-1", "accessibilityRole": "alertdialog"]],
            ["op": "create", "id": 8, "kind": "view", "props": ["contextPopover": "menu-0"]],
        ] + labelButton(6, textID: 7, "Delete", props: ["commandfor": "confirm-1", "command": "close"], handlers: ["press"])
          + [["op": "children", "id": 5, "ids": [6]]]
        var listChildren: [Int] = []
        for n in 0..<150 {
            let b = 1000 + n * 10, name = "menu-\(n)"
            listChildren.append(b)
            ops += [
                ["op": "create", "id": b, "kind": "view"],
                ["op": "create", "id": b + 1, "kind": "text", "props": ["text": "Row \(n)"]],
                ["op": "create", "id": b + 4, "kind": "view", "props": ["id": name, "popover": "auto", "accessibilityRole": "menu"]],
            ] + labelButton(b + 2, textID: b + 3, "More", props: ["popovertarget": name, "testId": "more-\(n)"])
              + labelButton(b + 5, textID: b + 6, "Edit", props: ["popovertarget": name, "popovertargetaction": "hide"], handlers: ["press"])
              + labelButton(b + 7, textID: b + 8, "Delete", props: ["popovertarget": name, "popovertargetaction": "hide"], handlers: ["press"])
              + [["op": "children", "id": b + 4, "ids": [b + 5, b + 7]], ["op": "children", "id": b, "ids": [b + 1, b + 2, b + 4]]]
        }
        ops += [
            ["op": "children", "id": 2, "ids": listChildren],
            ["op": "children", "id": 1, "ids": [2, 3, 4, 5, 8]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 800.0],
            ["op": "frame", "id": 8, "x": 0.0, "y": 0.0, "w": 120.0, "h": 44.0],
        ]
        p.apply(wireBatch(ops))

        // 1. Twenty empty batches with no op between them: at most one sync total,
        // and 0 syncs / nil pass.menus after the first empty batch pays the mount.
        let beforeAll = p.menus.kept.syncCount
        ApplyProfile.begin()
        p.apply(wireBatch([]))
        let afterFirst = p.menus.kept.syncCount
        let firstProfile = ApplyProfile.end()
        ApplyProfile.begin()
        for _ in 0..<19 { p.apply(wireBatch([])) }
        let tailProfile = ApplyProfile.end()
        let totalSyncs = p.menus.kept.syncCount - beforeAll
        let tailSyncs = p.menus.kept.syncCount - afterFirst
        let totalMs = (firstProfile["pass.menus"] ?? 0) + (tailProfile["pass.menus"] ?? 0)
        let tailMs = tailProfile["pass.menus"] ?? 0
        XCTAssertLessThanOrEqual(totalSyncs, 1, "20 empty batches must sync at most once (got \(totalSyncs), pass.menus=\(String(format: "%.2f", totalMs)) ms)")
        XCTAssertEqual(tailSyncs, 0, "19 idle empty batches after the first must skip MenuHost.sync (got \(tailSyncs), pass.menus=\(String(format: "%.2f", tailMs)) ms)")
        XCTAssertNil(tailProfile["pass.menus"], "idle empty batches must spend 0 ms in pass.menus")

        var emptyReads = wireBatch([]); emptyReads.controlReads = [:]
        p.apply(emptyReads)
        XCTAssertEqual(p.menus.kept.syncCount, afterFirst, "empty controlReads map skips MenuHost.sync")

        p.menus.focus.setAside(untilTouch: true)
        XCTAssertFalse(p.menus.needsBatchSync)
        ApplyProfile.begin()
        for _ in 0..<20 { p.apply(wireBatch([])) }
        XCTAssertNil(ApplyProfile.end()["pass.menus"], "a bar touch without a presentation leaves menus idle")
        XCTAssertEqual(p.menus.kept.syncCount, afterFirst)
        p.menus.focus.touched()

        // 2. Empty batches carrying menu-relevant metadata still sync, and settle after one trailing empty batch.
        let metadataBatches: [(String, Batch)] = [
            ("non-empty controlReads", { var b = wireBatch([]); b.controlReads = [3: ControlRead(face: #"{"title":"Updated"}"#.data(using: .utf8))]; return b }()),
            ("controls=true fallback", { var b = wireBatch([]); b.controls = true; return b }()),
            ("rootTabs", { var b = wireBatch([]); b.rootTabs = [RootTabs(root: 1, tablist: 2, tabs: [], panels: [], unsaid: false)]; return b }()),
            ("segmentGroups", { var b = wireBatch([]); b.segmentGroups = [SegmentGroup(id: 2, kind: nil, members: [])]; return b }()),
            ("facts=true", { var b = wireBatch([]); b.facts = true; return b }()),
            ("splitChanged=true", { var b = wireBatch([]); b.splitChanged = true; return b }()),
        ]
        for (name, batch) in metadataBatches {
            let before = p.menus.kept.syncCount
            p.apply(batch)
            XCTAssertEqual(p.menus.kept.syncCount, before + 1, "\(name) still runs MenuHost.sync")
            p.apply(wireBatch([])) // pays post-metadata owed sync
            let settled = p.menus.kept.syncCount
            p.apply(wireBatch([]))
            XCTAssertEqual(p.menus.kept.syncCount, settled, "second idle empty batch after \(name) skips")
        }

        func checkIdle(_ after: String) {
            p.apply(wireBatch([]))
            let settled = p.menus.kept.syncCount
            p.apply(wireBatch([]))
            XCTAssertEqual(p.menus.kept.syncCount, settled, "idle after \(after)")
        }

        var before = p.menus.kept.syncCount
        p.menus.kept.keeps = true; p.apply(wireBatch([]))
        XCTAssertEqual(p.menus.kept.syncCount, before + 1, "active kept menu syncs on empty batch")
        p.menus.kept.keeps = false
        checkIdle("kept menu")

        p.menus.pendingConfirmations.append(MenuHost.PendingConfirmation(try XCTUnwrap(p.views[5]), p.views[4], modal: true))
        before = p.menus.kept.syncCount; p.apply(wireBatch([]))
        XCTAssertEqual(p.menus.kept.syncCount, before + 1, "pending confirmation syncs on empty batch")
        p.menus.pendingConfirmations.removeAll()
        checkIdle("pending confirmation")

        p.menus.touchObserver = nil
        before = p.menus.kept.syncCount; p.apply(wireBatch([]))
        XCTAssertEqual(p.menus.kept.syncCount, before + 1, "missing touchObserver syncs on empty batch")
        XCTAssertNotNil(p.menus.touchObserver)
        checkIdle("touch observer installation")

        if !ExactEnv.agentPaints {
            let inter = try XCTUnwrap(p.views[8]?.interactions.compactMap { $0 as? UIContextMenuInteraction }.first)
            let cfg = try XCTUnwrap(p.menus.context.contextMenuInteraction(inter, configurationForMenuAtLocation: .zero))
            before = p.menus.kept.syncCount; p.apply(wireBatch([]))
            XCTAssertEqual(p.menus.kept.syncCount, before + 1, "open context menu syncs on empty batch")
            p.menus.context.contextMenuInteraction(inter, willEndFor: cfg, animator: nil)
            checkIdle("context menu dismissal")
        }
    }

    /// Plain row moves, bulk reparenting, sibling edits beside an `aria-labelledby`
    /// target, and 150 `aria-labelledby` children on an idle empty batch keep
    /// `origin/main`'s `#2895` row-skip and O(1) idle cost.
    func testRowEditsAndMovesKeepMainPerformance() throws {
        let (p, window, _) = hostedPresenter()
        defer { p.reset(); window.isHidden = true }

        var ops: [[String: Any]] = [
            ["op": "collections", "items": [snapshot(5001, revision: 1), snapshot(5101, revision: 1)]],
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 10, "kind": "scroll"],
            ["op": "create", "id": 11, "kind": "view"], ["op": "create", "id": 12, "kind": "view"],
            ["op": "create", "id": 13, "kind": "text", "props": ["text": "Mover"]],
            ["op": "children", "id": 11, "ids": [13]],
            ["op": "create", "id": 20, "kind": "scroll"],
            ["op": "create", "id": 5200, "kind": "view"],
            // Virtualized lists inside `popover=auto` and under an `aria-labelledby` section.
            ["op": "create", "id": 5000, "kind": "view", "props": ["id": "pop-list", "popover": "auto"]],
            ["op": "create", "id": 5001, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 5002, "kind": "view"], ["op": "create", "id": 5003, "kind": "text", "props": ["text": "PopRow"]],
            ["op": "children", "id": 5002, "ids": [5003]], ["op": "children", "id": 5001, "ids": [5002]],
            ["op": "children", "id": 5000, "ids": [5001]],
            ["op": "create", "id": 5100, "kind": "view", "props": ["id": "lbl-sec"]],
            ["op": "create", "id": 5101, "kind": "list", "style": ["overflow_y": "scroll"]],
            ["op": "create", "id": 5102, "kind": "view"], ["op": "create", "id": 5103, "kind": "text", "props": ["text": "SecRow"]],
            ["op": "children", "id": 5102, "ids": [5103]], ["op": "children", "id": 5101, "ids": [5102]],
            ["op": "children", "id": 5100, "ids": [5101]],
            ["op": "create", "id": 5105, "kind": "button", "props": ["popovertarget": "m-0", "accessibilityLabelledBy": "lbl-sec"]],
            // Scroll view holding one referenced label row and one unrelated sibling text row (Round 12 #3).
            ["op": "create", "id": 5300, "kind": "scroll"],
            ["op": "create", "id": 5301, "kind": "text", "props": ["id": "lbl-row", "text": "Ref"]],
            ["op": "create", "id": 5302, "kind": "text", "props": ["text": "Sib-0"]],
            ["op": "children", "id": 5300, "ids": [5301, 5302]],
            ["op": "create", "id": 5305, "kind": "button", "props": ["popovertarget": "m-0", "accessibilityLabelledBy": "lbl-row"]],
            // Button with 150 `aria-labelledby` text children (Round 12 #2).
            ["op": "create", "id": 5400, "kind": "button", "props": ["popovertarget": "m-0"]],
        ]
        var rootKids = [10, 20, 5000, 5100, 5105, 5200, 5300, 5305, 5400], s1Kids = [11, 12], plainKids: [Int] = [], labelledKids: [Int] = []
        for n in 0..<150 {
            let popID = 1000 + n * 2, invID = popID + 1, rowID = 3000 + n, plainID = 6000 + n, lblID = 7000 + n
            rootKids += [popID, invID]; s1Kids.append(rowID); plainKids.append(plainID); labelledKids.append(lblID)
            ops += [
                ["op": "create", "id": popID, "kind": "view", "props": ["id": "m-\(n)", "popover": "auto", "accessibilityRole": "menu"]],
                ["op": "create", "id": invID, "kind": "button", "props": ["popovertarget": "m-\(n)"]],
                ["op": "create", "id": rowID, "kind": "view"],
                ["op": "create", "id": plainID, "kind": "text", "props": ["text": "Plain \(n)"]],
                ["op": "create", "id": lblID, "kind": "text", "props": ["text": "Part \(n)", "accessibilityLabelledBy": "lbl-row"]],
            ]
        }
        ops += [
            ["op": "children", "id": 10, "ids": s1Kids],
            ["op": "children", "id": 5200, "ids": plainKids],
            ["op": "children", "id": 5400, "ids": labelledKids],
            ["op": "children", "id": 1, "ids": rootKids], ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 600.0],
        ]
        p.apply(wireBatch(ops))

        // 1. Twenty moves of a plain text node between rows in a menu-free scroll view run 0 menu syncs.
        let beforeMoves = p.menus.kept.syncCount
        for i in 0..<20 {
            let (src, dst) = i.isMultiple(of: 2) ? (11, 12) : (12, 11)
            p.apply(wireBatch([["op": "children", "id": src, "ids": []], ["op": "children", "id": dst, "ids": [13]]]))
        }
        XCTAssertEqual(p.menus.kept.syncCount, beforeMoves, "plain text moves in a menu-free scroll view must skip MenuHost.sync")

        // 2. Bulk moves of 150 rows and 150 plain texts into a menu-free scroll view run 0 menu syncs.
        p.apply(wireBatch([["op": "children", "id": 10, "ids": [11, 12]], ["op": "children", "id": 20, "ids": (0..<150).map { 3000 + $0 }]]))
        p.apply(wireBatch([["op": "children", "id": 20, "ids": (0..<150).map { 3000 + $0 } + plainKids]]))
        XCTAssertEqual(p.menus.kept.syncCount, beforeMoves, "bulk plain moves into a menu-free scroll view must skip MenuHost.sync")

        // 3. Plain row-fill updates inside `popover=auto` and 20 sibling row edits beside a referenced label run 0 menu syncs.
        p.apply(wireBatch([["op": "props", "id": 5003, "set": ["text": "PopRow2"]]]))
        for i in 1...20 {
            p.apply(wireBatch([["op": "props", "id": 5302, "set": ["text": "Sib-\(i)"]]]))
        }
        XCTAssertEqual(p.menus.kept.syncCount, beforeMoves, "row fills under popover=auto or beside a referenced label must skip MenuHost.sync")
        // A row of a list inside an invoker's `aria-labelledby` target is part of its title (#3287).
        p.apply(wireBatch([["op": "props", "id": 5103, "set": ["text": "SecRow2"]]]))
        XCTAssertEqual(p.menus.kept.syncCount, beforeMoves + 1, "a row under a menu label target runs MenuHost.sync")
        if !ExactEnv.agentPaints {
            XCTAssertEqual(p.views[5105]?.subviews.compactMap { $0 as? MenuButton }.first?.accessibilityLabel, "SecRow2")
        }
        // 4. First empty batch reconciles the row edits once; the next 20 empty batches skip (including with 150 aria-labelledby children).
        p.apply(wireBatch([]))
        XCTAssertEqual(p.menus.kept.syncCount, beforeMoves + 2, "first empty batch after row fills reconciles once")
        let settled = p.menus.kept.syncCount
        ApplyProfile.begin()
        for _ in 0..<20 { p.apply(wireBatch([])) }
        let idleProfile = ApplyProfile.end()
        XCTAssertEqual(p.menus.kept.syncCount, settled, "idle empty batches after settling skip MenuHost.sync")
        XCTAssertNil(idleProfile["pass.menus"])

        p.menus.focus.setAside(untilTouch: true)
        XCTAssertTrue(p.menus.focus.suspended)
        for i in 1...10 {
            p.apply(wireBatch([["op": "props", "id": 5302, "set": ["text": "While focus is aside \(i)"]]]))
        }
        XCTAssertEqual(p.menus.kept.syncCount, settled, "focus set aside leaves clean row fills on the fast path")
        p.apply(wireBatch([]))
        XCTAssertEqual(p.menus.kept.syncCount, settled + 1, "the first empty batch reconciles row edits")
        p.apply(wireBatch([]))
        XCTAssertEqual(p.menus.kept.syncCount, settled + 1, "subsequent batches skip while focus waits for a page touch")
        p.menus.focus.touched()
    }

    private struct MenuStateSnapshot: Equatable {
        struct Invoker: Equatable {
            let id: UInt32, overlayKind: String, enabled: Bool, notEnabled: Bool
            let label: String?, identifier: String?, hasMenu: Bool, heading: String?, popoverID: UInt32?, order: Int
        }
        struct Native: Equatable { let id: UInt32, showsMenu: Bool, hasMenu: Bool, shape: String?, popoverID: UInt32?, enabled: Bool }
        struct Context: Equatable { let id: UInt32, hasExactInteraction: Bool, plainRecognizerEnabled: Bool? }
        let invokers: [Invoker], natives: [Native], contexts: [Context], hiddenPopovers: [UInt32: Bool]
        let keptKeeps: Bool, keptPopover: UInt32?, keptOpener: UInt32?, keptShape: [String]
    }

    private func normalizedShape(_ shape: [String]) -> [String] {
        shape.map { entry in
            let parts = entry.split(separator: "|", maxSplits: 1, omittingEmptySubsequences: false)
            guard parts.count == 2, let dot = parts[0].firstIndex(of: ".") else { return entry }
            return "\(parts[0][..<dot])|\(parts[1])"
        }
    }

    private func menuSnapshot(
        _ p: Presenter, invokers: [UInt32], natives: [UInt32], contexts: [UInt32], popovers: [UInt32]
    ) -> MenuStateSnapshot {
        let inv = invokers.map { id -> MenuStateSnapshot.Invoker in
            let v = p.views[id]
            let menuBtn = v?.subviews.compactMap { $0 as? MenuButton }.first
            let btn = menuBtn ?? v?.subviews.compactMap { $0 as? InvokerButton }.first
            let kind = v == nil ? "missing" : (menuBtn != nil ? "menu" : (btn != nil ? "confirmation" : "none"))
            let heading = (btn?.menu?.children.first as? UIMenu)?.title ?? btn?.menu?.title
            return .init(id: id, overlayKind: kind, enabled: btn?.isEnabled ?? false,
                         notEnabled: btn?.accessibilityTraits.contains(.notEnabled) ?? false,
                         label: btn?.accessibilityLabel, identifier: btn?.accessibilityIdentifier,
                         hasMenu: btn?.menu != nil, heading: heading, popoverID: menuBtn?.popover?.id,
                         order: btn?.preferredMenuElementOrder.rawValue ?? 0)
        }
        let nat = natives.map { id -> MenuStateSnapshot.Native in
            let b = p.controls.controls[id] as? NativeButtonIOS
            return .init(id: id, showsMenu: b?.showsMenuAsPrimaryAction ?? false, hasMenu: b?.menu != nil,
                         shape: b?.menuShape, popoverID: b?.popover?.id, enabled: b?.isEnabled ?? false)
        }
        let ctx = contexts.map { id -> MenuStateSnapshot.Context in
            let v = p.views[id]
            let has = v?.interactions.contains { ($0 as? UIContextMenuInteraction)?.delegate === p.menus.context } ?? false
            return .init(id: id, hasExactInteraction: has, plainRecognizerEnabled: v?.contextRecognizer?.isEnabled)
        }
        let hidden = Dictionary(uniqueKeysWithValues: popovers.map { ($0, p.views[$0]?.isHidden ?? true) })
        return MenuStateSnapshot(
            invokers: inv, natives: nat, contexts: ctx, hiddenPopovers: hidden,
            keptKeeps: p.menus.kept.keeps, keptPopover: p.menus.kept.popover?.id,
            keptOpener: p.menus.kept.opener?.id, keptShape: normalizedShape(p.menus.kept.shape)
        )
    }

    private func menuItemSummary(_ elements: [UIMenuElement]) -> [String] {
        elements.map { el in
            if let a = el as? UIAction {
                return "\(a.title)|d=\(a.attributes.contains(.disabled))|s=\(a.state.rawValue)|k=\(a.attributes.contains(.keepsMenuPresented))"
            }
            if let m = el as? UIMenu { return "\(m.title)[\(menuItemSummary(m.children).joined(separator: ","))]" }
            return "?"
        }
    }

    // One-sided empty-batch menu gate (LLP 1075.003 §3.5, LLP 1021 D3, pushed 469c7197):
    // in doubt, sync. Any batch with ops, row fills, flights, or between-batch UIKit
    // transitions leaves a sync owed, so the next empty batch matches an always-sync oracle
    // and subsequent idle empty batches skip in O(1).
    func testEmptyBatchSkipMatchesAlwaysSyncOracleAcrossEdgeCasesAndGeneratedSequences() throws {
        if ExactEnv.agentPaints { throw XCTSkip("UIKit menus are disabled while agent paints") }

        func initialOps(keepsMenuPresented: Bool) -> [[String: Any]] {
            var popKeptProps: [String: String] = ["id": "pop-kept", "popover": "auto", "accessibilityRole": "menu"]
            if keepsMenuPresented { popKeptProps["keepsMenuPresented"] = "true" }
            return [
                ["op": "create", "id": 1, "kind": "view"],
                ["op": "create", "id": 12, "kind": "view", "props": popKeptProps],
                ["op": "create", "id": 20, "kind": "view", "props": ["contextPopover": "pop-prev"]],
                ["op": "create", "id": 21, "kind": "button", "props": ["popovertarget": "pop-prev", "accessibilityLabelledBy": "lbl-s"]],
                ["op": "create", "id": 22, "kind": "view", "props": ["id": "pop-prev", "popover": "auto"]],
                ["op": "create", "id": 25, "kind": "text", "props": ["text": "Preview", "contextPreview": "true"]],
                ["op": "create", "id": 26, "kind": "view", "style": flatRedStyle()],
                ["op": "frame", "id": 26, "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0],
                ["op": "create", "id": 30, "kind": "control", "props": ["type": "button", "popovertarget": "pop-kept"]],
                ["op": "create", "id": 40, "kind": "scroll"], ["op": "create", "id": 41, "kind": "text"],
                ["op": "paragraph", "id": 41, "runs": [["id": 42, "parent": 41, "paint": true, "props": ["id": "blk", "text": "Blocker"], "style": [:]]]],
                ["op": "create", "id": 43, "kind": "view", "props": ["id": "lbl-s"]], ["op": "create", "id": 44, "kind": "text", "props": ["text": "Before"]],
                ["op": "children", "id": 43, "ids": [44]], ["op": "children", "id": 40, "ids": [41, 43]],
                ["op": "create", "id": 50, "kind": "scroll"], ["op": "create", "id": 51, "kind": "view"],
                ["op": "create", "id": 52, "kind": "view"], ["op": "create", "id": 53, "kind": "text", "props": ["text": "Plain"]],
                ["op": "children", "id": 51, "ids": [53]], ["op": "children", "id": 50, "ids": [51, 52]],
                ["op": "create", "id": 60, "kind": "view", "handlers": ["contextmenu"]],
                ["op": "create", "id": 61, "kind": "view"], ["op": "create", "id": 65, "kind": "view"],
                ["op": "create", "id": 70, "kind": "view", "props": ["id": "pop-content", "popover": "auto"]],
                ["op": "create", "id": 71, "kind": "text", "props": ["text": "Content"]],
                ["op": "children", "id": 70, "ids": [71]],
                ["op": "create", "id": 82, "kind": "view", "props": ["id": "pop-sec", "popover": "auto"]],
                ["op": "create", "id": 83, "kind": "scroll", "props": ["accessibilityRole": "group"]],
                ["op": "create", "id": 90, "kind": "view", "props": ["id": "lbl-outer", "hatch": "arrangement-test"]],
                ["op": "create", "id": 91, "kind": "scroll"],
                ["op": "create", "id": 92, "kind": "view"],
                ["op": "create", "id": 93, "kind": "text", "props": ["text": "Before"]],
                ["op": "children", "id": 92, "ids": [93]],
                ["op": "children", "id": 91, "ids": [92]],
                ["op": "create", "id": 95, "kind": "view"],
                ["op": "children", "id": 90, "ids": [91, 95]],
                ["op": "create", "id": 94, "kind": "button", "props": ["popovertarget": "pop-kept", "accessibilityLabelledBy": "lbl-outer"]],
                // Shared-element flight fixture under a contextmenu + aria-disabled ancestor (Round 12 #1).
                ["op": "create", "id": 100, "kind": "view", "props": ["accessibilityDisabled": "true", "testId": "flight-anc"], "handlers": ["contextmenu"]],
                ["op": "create", "id": 101, "kind": "view", "props": ["testId": "flight-box"]],
            ] + labelButton(10, textID: 11, "Dual", props: ["popovertarget": "pop-kept", "contextPopover": "pop-kept"])
              + labelButton(13, textID: 14, "Alpha", props: [:], handlers: ["press"])
              + labelButton(15, textID: 16, "Beta", props: [:], handlers: ["press"])
              + labelButton(23, textID: 24, "Run", props: ["popovertarget": "pop-prev", "popovertargetaction": "hide"], handlers: ["press"])
              + labelButton(35, textID: 36, "Fallback", props: ["commandfor": "blk", "command": "show-popover", "popovertarget": "pop-kept"])
              + labelButton(62, textID: 63, "Expo", props: ["href": "https://expo.dev"])
              + labelButton(64, textID: 66, "FixedExpo", props: ["href": "https://expo.dev", "fixedHost": "cb:65:65"])
              + labelButton(80, textID: 81, "SecMenu", props: ["popovertarget": "pop-sec"])
              + labelButton(84, textID: 85, "Pick", props: [:], handlers: ["press"])
              + labelButton(102, textID: 103, "FlyLink", props: ["href": "https://expo.dev", "testId": "fly-link"])
              + labelButton(104, textID: 105, "FlyMenu", props: ["popovertarget": "pop-kept", "testId": "fly-menu"]) + [
                ["op": "children", "id": 12, "ids": [13, 15]], ["op": "children", "id": 22, "ids": [23, 25, 26]],
                ["op": "children", "id": 61, "ids": [62]], ["op": "children", "id": 65, "ids": [64]],
                ["op": "children", "id": 60, "ids": [61, 65]],
                ["op": "children", "id": 83, "ids": [84]], ["op": "children", "id": 82, "ids": [83]],
                ["op": "children", "id": 101, "ids": [102, 104]], ["op": "children", "id": 100, "ids": [101]],
                ["op": "children", "id": 1, "ids": [10, 12, 20, 21, 22, 30, 35, 40, 50, 60, 70, 80, 82, 90, 94, 100]], ["op": "roots", "ids": [1]],
                ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 600.0],
                ["op": "frame", "id": 10, "x": 0.0, "y": 0.0, "w": 100.0, "h": 44.0],
                ["op": "frame", "id": 20, "x": 0.0, "y": 50.0, "w": 100.0, "h": 44.0],
                ["op": "frame", "id": 21, "x": 0.0, "y": 100.0, "w": 100.0, "h": 44.0],
                ["op": "frame", "id": 22, "x": 0.0, "y": 0.0, "w": 200.0, "h": 120.0],
                ["op": "frame", "id": 25, "x": 0.0, "y": 0.0, "w": 180.0, "h": 40.0],
                ["op": "frame", "id": 30, "x": 120.0, "y": 0.0, "w": 100.0, "h": 44.0],
                ["op": "frame", "id": 35, "x": 240.0, "y": 0.0, "w": 100.0, "h": 44.0],
                ["op": "frame", "id": 65, "x": 0.0, "y": 200.0, "w": 120.0, "h": 44.0],
                ["op": "frame", "id": 80, "x": 0.0, "y": 260.0, "w": 100.0, "h": 44.0],
                ["op": "frame", "id": 94, "x": 120.0, "y": 260.0, "w": 100.0, "h": 44.0],
                ["op": "frame", "id": 100, "x": 0.0, "y": 320.0, "w": 240.0, "h": 80.0],
                ["op": "frame", "id": 101, "x": 0.0, "y": 0.0, "w": 240.0, "h": 80.0],
                ["op": "frame", "id": 102, "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0],
                ["op": "frame", "id": 104, "x": 110.0, "y": 0.0, "w": 100.0, "h": 40.0],
            ]
        }

        let invokers: [UInt32] = [10, 21, 35, 80, 94, 104], natives: [UInt32] = [30]
        let contexts: [UInt32] = [10, 20, 62, 64, 102], popovers: [UInt32] = [12, 22, 70, 82]
        let (seedA, wa, hostA) = hostedPresenter(), (seedO, wo, hostO) = hostedPresenter()
        seedA.viewport.removeFromSuperview(); seedO.viewport.removeFromSuperview()
        defer { wa.isHidden = true; wo.isHidden = true }
        func makePair(keepsMenuPresented: Bool = true) -> (Presenter, Presenter) {
            let ops = initialOps(keepsMenuPresented: keepsMenuPresented)
            let a = Presenter(), o = Presenter()
            hostA.view.addSubview(a.viewport); a.viewport.frame = wa.bounds
            hostO.view.addSubview(o.viewport); o.viewport.frame = wo.bounds
            a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
            return (a, o)
        }
        func verify(_ actual: Presenter, _ oracle: Presenter, _ label: String, file: StaticString = #filePath, line: UInt = #line) {
            oracle.menus.sync(); oracle.menus.updateKeptMenu()
            XCTAssertEqual(
                menuSnapshot(actual, invokers: invokers, natives: natives, contexts: contexts, popovers: popovers),
                menuSnapshot(oracle, invokers: invokers, natives: natives, contexts: contexts, popovers: popovers),
                "diverged from always-sync oracle at \(label)", file: file, line: line
            )
        }
        func withIdlePair(
            keepsMenuPresented: Bool = true,
            _ body: (Presenter, Presenter, ([[String: Any]]) -> Void) throws -> Void,
            file: StaticString = #filePath, line: UInt = #line
        ) throws {
            let (actual, oracle) = makePair(keepsMenuPresented: keepsMenuPresented)
            defer {
                actual.reset(); oracle.reset()
                actual.viewport.removeFromSuperview(); oracle.viewport.removeFromSuperview()
            }
            // First empty batch pays the post-mount sync; the second must skip.
            actual.apply(wireBatch([])); oracle.apply(wireBatch([]))
            let before = actual.menus.kept.syncCount
            actual.apply(wireBatch([])); oracle.apply(wireBatch([]))
            XCTAssertEqual(actual.menus.kept.syncCount, before, "idle empty batch must skip MenuHost.sync", file: file, line: line)
            try body(actual, oracle) { ops in actual.apply(wireBatch(ops)); oracle.apply(wireBatch(ops)) }
        }
        func hasExactContext(_ p: Presenter, _ id: UInt32) -> Bool {
            p.views[id]?.interactions.contains { ($0 as? UIContextMenuInteraction)?.delegate === p.menus.context } == true
        }

        if #available(iOS 27.1, *) {
            try withIdlePair { actual, oracle, applyBoth in
                let button = try XCTUnwrap(actual.views[94]?.subviews.compactMap { $0 as? MenuButton }.first)
                XCTAssertEqual(button.accessibilityLabel, "Before")
                for install in [true, false] {
                    for p in [actual, oracle] {
                        XCTAssertTrue(p.arrangements.set(90, controller: install ? UIArrangementViewController() : nil))
                    }
                    applyBoth([])
                    verify(actual, oracle, "arrangement \(install ? "installation" : "removal") between batches")
                    if !install { XCTAssertEqual(button.accessibilityLabel, "Before") }
                    let settled = actual.menus.kept.syncCount
                    applyBoth([])
                    XCTAssertEqual(actual.menus.kept.syncCount, settled, "the arrangement is stable")
                }
            }
        }

        // 1. Round 9 #1: abandoned long-press config on dual-trigger button, then visible `keepsMenuPresented` pull-down + rename.
        try withIdlePair { actual, oracle, applyBoth in
            for p in [actual, oracle] {
                let dual = try XCTUnwrap(p.views[10])
                let ctx = try XCTUnwrap(dual.interactions.compactMap { $0 as? UIContextMenuInteraction }.first { $0.delegate === p.menus.context })
                autoreleasepool { _ = p.menus.context.contextMenuInteraction(ctx, configurationForMenuAtLocation: .zero) }
                let btn = try XCTUnwrap(dual.subviews.compactMap { $0 as? MenuButton }.first)
                let inter = try XCTUnwrap(btn.contextMenuInteraction)
                let cfg = try XCTUnwrap(btn.contextMenuInteraction(inter, configurationForMenuAtLocation: .zero))
                _ = p.menus.items(of: try XCTUnwrap(p.views[12]), opener: dual)
                btn.contextMenuInteraction(inter, willDisplayMenuFor: cfg, animator: nil)
            }
            applyBoth([]); verify(actual, oracle, "dual-trigger empty batch while pull-down visible")
            applyBoth([["op": "props", "id": 14, "set": ["text": "Renamed"]], ["op": "props", "id": 15, "set": ["disabled": "true"]]])
            applyBoth([]); verify(actual, oracle, "dual-trigger visible pull-down after rename and disable")
            XCTAssertTrue(actual.menus.kept.shape.contains { $0.contains("Renamed") }, "visible pull-down must rebuild with renamed item")
            for p in [actual, oracle] { p.views[10]?.subviews.compactMap { $0 as? MenuButton }.first?.dismissMenu() }
            applyBoth([]); verify(actual, oracle, "dual-trigger after pull-down dismiss")
        }

        // 2. Round 10 #1: retarget configuring MenuButton to content popover -> next empty batch drops overlay, following skips.
        try withIdlePair { actual, oracle, applyBoth in
            for p in [actual, oracle] {
                let btn = try XCTUnwrap(p.views[10]?.subviews.compactMap { $0 as? MenuButton }.first)
                let inter = try XCTUnwrap(btn.contextMenuInteraction)
                _ = try XCTUnwrap(btn.contextMenuInteraction(inter, configurationForMenuAtLocation: .zero))
            }
            applyBoth([["op": "props", "id": 10, "set": ["popovertarget": "pop-content"]]])
            applyBoth([])
            XCTAssertFalse(try XCTUnwrap(actual.views[10]).subviews.contains { $0 is MenuButton }, "empty batch after retarget drops stale MenuButton")
            verify(actual, oracle, "retarget configuring button after next empty batch")
            let settled = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, settled, "second empty batch after retarget skips")
        }

        // 3. Round 8 #1: preview row cleared while lifted, empty batch while open, then dismissed -> next empty batch drops overlay.
        try withIdlePair { actual, oracle, applyBoth in
            let ctxA = try XCTUnwrap(actual.views[20]?.interactions.compactMap { $0 as? UIContextMenuInteraction }.first)
            let ctxO = try XCTUnwrap(oracle.views[20]?.interactions.compactMap { $0 as? UIContextMenuInteraction }.first)
            let previewCfgA = try XCTUnwrap(actual.menus.context.contextMenuInteraction(ctxA, configurationForMenuAtLocation: .zero))
            let previewCfgO = try XCTUnwrap(oracle.menus.context.contextMenuInteraction(ctxO, configurationForMenuAtLocation: .zero))
            _ = actual.menus.context.lift(try XCTUnwrap(actual.menus.context.open))
            _ = oracle.menus.context.lift(try XCTUnwrap(oracle.menus.context.open))
            applyBoth([["op": "props", "id": 25, "clear": ["contextPreview"]]])
            applyBoth([]); verify(actual, oracle, "preview cleared while lifted and still open")
            actual.menus.context.contextMenuInteraction(ctxA, willEndFor: previewCfgA, animator: nil)
            oracle.menus.context.contextMenuInteraction(ctxO, willEndFor: previewCfgO, animator: nil)
            let before = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, before + 1, "restored preview row must sync on empty batch")
            verify(actual, oracle, "preview row restored on empty batch")
            XCTAssertFalse(try XCTUnwrap(actual.views[21]).subviews.contains { $0 is MenuButton })
        }

        // 4. Round 5 #1: dark-mode flat-leaf promotion inside popover between idle empty batches.
        try withIdlePair { actual, oracle, applyBoth in
            for p in [actual, oracle] {
                let pop = try XCTUnwrap(p.views[22])
                pop.overrideUserInterfaceStyle = .dark; pop.updateTraitsIfNeeded()
                p.flats.appearanceChanged(22); p.flats.flush()
            }
            let before = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, before + 1, "flat-leaf promotion inside popover must sync on empty batch")
            verify(actual, oracle, "dark-mode flat-leaf promotion inside popover")
        }

        // 5. Round 8 #2a/b/c, Round 10 #2, Round 11 #1/#2: row-fill batches reconcile on the next empty batch, then skip.
        try withIdlePair { actual, oracle, applyBoth in
            XCTAssertFalse(try XCTUnwrap(actual.views[35]).subviews.contains { $0 is MenuButton })
            applyBoth([["op": "paragraph", "id": 41, "runs": [["id": 42, "parent": 41, "paint": true, "props": ["text": "Plain"], "style": [:]]]]])
            applyBoth([])
            XCTAssertTrue(try XCTUnwrap(actual.views[35]).subviews.contains { $0 is MenuButton })
            verify(actual, oracle, "rowsOnly removed inline commandfor blocker after empty batch")
        }
        try withIdlePair { actual, oracle, applyBoth in
            XCTAssertFalse(hasExactContext(actual, 62))
            applyBoth([["op": "children", "id": 52, "ids": [61]]])
            applyBoth([])
            XCTAssertTrue(hasExactContext(actual, 62))
            verify(actual, oracle, "rowsOnly moved plain link out of contextmenu after empty batch")
        }
        try withIdlePair { actual, oracle, applyBoth in
            XCTAssertTrue(try XCTUnwrap(actual.views[64]).superview is FixedHolder)
            XCTAssertFalse(hasExactContext(actual, 64))
            applyBoth([["op": "children", "id": 52, "ids": [65]]])
            applyBoth([])
            XCTAssertTrue(hasExactContext(actual, 64))
            verify(actual, oracle, "rowsOnly moved FixedHolder link out of contextmenu after empty batch")
        }
        try withIdlePair { actual, oracle, applyBoth in
            applyBoth([["op": "children", "id": 22, "ids": [23]]])
            applyBoth([])
            applyBoth([["op": "props", "id": 44, "set": ["text": "After"]]])
            applyBoth([])
            XCTAssertEqual(actual.views[21]?.subviews.compactMap { $0 as? MenuButton }.first?.accessibilityLabel, "After")
            verify(actual, oracle, "rowsOnly updated aria-labelledby text inside scroll after empty batch")
            applyBoth([["op": "props", "id": 93, "set": ["text": "After"]]])
            applyBoth([])
            XCTAssertEqual(actual.views[94]?.subviews.compactMap { $0 as? MenuButton }.first?.accessibilityLabel, "After")
            verify(actual, oracle, "rowsOnly updated text in scroll under aria-labelledby container after empty batch")
        }
        try withIdlePair { actual, oracle, applyBoth in
            XCTAssertTrue(try XCTUnwrap(actual.views[80]).subviews.contains { $0 is MenuButton })
            applyBoth([["op": "create", "id": 86, "kind": "text", "props": ["text": "NotAButton"]], ["op": "children", "id": 83, "ids": [84, 86]]])
            applyBoth([])
            XCTAssertFalse(try XCTUnwrap(actual.views[80]).subviews.contains { $0 is MenuButton })
            verify(actual, oracle, "added text row to scroll role=group after empty batch")
            applyBoth([["op": "children", "id": 83, "ids": [84]]])
            applyBoth([])
            XCTAssertTrue(try XCTUnwrap(actual.views[80]).subviews.contains { $0 is MenuButton })
            verify(actual, oracle, "removed text row from scroll role=group after empty batch")
            applyBoth([["op": "children", "id": 83, "ids": []]])
            applyBoth([])
            XCTAssertFalse(try XCTUnwrap(actual.views[80]).subviews.contains { $0 is MenuButton })
            verify(actual, oracle, "emptied scroll role=group after empty batch")
        }

        // 6. Round 12 #1: shared-element flight lifts link + menu button out from under contextmenu + aria-disabled="true",
        // a batch during flight installs link interaction & clears .notEnabled, then landing between batches reconciles on the next empty batch.
        try withIdlePair { actual, oracle, applyBoth in
            XCTAssertFalse(hasExactContext(actual, 102), "link under contextmenu starts without its own interaction")
            XCTAssertTrue(try XCTUnwrap(actual.views[104]?.subviews.compactMap { $0 as? MenuButton }.first).accessibilityTraits.contains(.notEnabled))
            var flightA: Flight?, flightO: Flight?
            for (isActual, p) in [(true, actual), (false, oracle)] {
                let box = try XCTUnwrap(p.views[101])
                let f = Flight(id: box.id, source: FlightSource(rect: box.convert(box.bounds, to: nil), radius: 0))
                p.flights[box.id] = f
                p.flightsBatchApplied()
                XCTAssertTrue(p.isFlying(box))
                if isActual { flightA = f } else { flightO = f }
            }
            // Empty batch during flight sees lifted subtree without ancestor -> installs link interaction & clears .notEnabled.
            applyBoth([])
            XCTAssertTrue(hasExactContext(actual, 102), "during flight link gains its own interaction")
            XCTAssertFalse(try XCTUnwrap(actual.views[104]?.subviews.compactMap { $0 as? MenuButton }.first).accessibilityTraits.contains(.notEnabled))
            verify(actual, oracle, "during shared-element flight")
            // Flight lands between batches (as crossFlights completion / landInside does).
            actual.landFlight(try XCTUnwrap(flightA))
            oracle.landFlight(try XCTUnwrap(flightO))
            let beforeLand = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, beforeLand + 1, "empty batch after flight landing must run MenuHost.sync")
            XCTAssertFalse(hasExactContext(actual, 102), "after landing link interaction must be removed")
            XCTAssertTrue(try XCTUnwrap(actual.views[104]?.subviews.compactMap { $0 as? MenuButton }.first).accessibilityTraits.contains(.notEnabled),
                          "after landing button overlay must restore .notEnabled")
            verify(actual, oracle, "empty batch after shared-element flight landing")
            let settled = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, settled, "second empty batch after flight landing skips")
        }

        // 7. Between-batch native button rebuild/retire/restore, NodeView.removeInteraction (§3.5), MenuButton dismissal, and pure .present batch.
        try withIdlePair { actual, oracle, applyBoth in
            for p in [actual, oracle] { p.controls.controls.removeValue(forKey: 30)?.removeFromSuperview(); p.controls.sync(contents: false) }
            var before = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, before + 1, "rebuilt native menu button syncs on empty batch")
            verify(actual, oracle, "rebuilt native menu button")

            for p in [actual, oracle] { try XCTUnwrap(p.views[12]).container.addSubview(try XCTUnwrap(p.views[30])) }
            before = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, before + 1, "retired native menu button syncs on empty batch")
            verify(actual, oracle, "retired native menu button")

            for p in [actual, oracle] { try XCTUnwrap(p.views[1]).container.addSubview(try XCTUnwrap(p.views[30])) }
            before = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, before + 1, "restored native menu button syncs on empty batch")
            verify(actual, oracle, "restored native menu button")

            let afterRestore = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, afterRestore, "interaction detachment starts from idle")
            for p in [actual, oracle] {
                if let s = p.views[20], let inter = s.interactions.compactMap({ $0 as? UIContextMenuInteraction }).first { s.removeInteraction(inter) }
            }
            before = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, before + 1, "removed NodeView interaction syncs on empty batch")
            verify(actual, oracle, "removed NodeView context-menu interaction")

            applyBoth([["op": "children", "id": 22, "ids": [23]]]); applyBoth([])
            let mbA = try XCTUnwrap(actual.views[21]?.subviews.compactMap { $0 as? MenuButton }.first)
            let mbO = try XCTUnwrap(oracle.views[21]?.subviews.compactMap { $0 as? MenuButton }.first)
            let mcA = try XCTUnwrap(mbA.contextMenuInteraction(try XCTUnwrap(mbA.contextMenuInteraction), configurationForMenuAtLocation: .zero))
            let mcO = try XCTUnwrap(mbO.contextMenuInteraction(try XCTUnwrap(mbO.contextMenuInteraction), configurationForMenuAtLocation: .zero))
            applyBoth([["op": "props", "id": 25, "clear": ["contextPreview"]], ["op": "children", "id": 22, "ids": [23, 25]]])
            applyBoth([]) // empty batch while configuring still keeps overlay and keeps syncOwed true
            verify(actual, oracle, "pop-prev non-menu while MenuButton still configuring")
            mbA.contextMenuInteraction(try XCTUnwrap(mbA.contextMenuInteraction), willEndFor: mcA, animator: nil)
            mbO.contextMenuInteraction(try XCTUnwrap(mbO.contextMenuInteraction), willEndFor: mcO, animator: nil)
            before = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, before + 1, "MenuButton dismissal syncs on empty batch")
            verify(actual, oracle, "MenuButton dismissal drops stale overlay")
            XCTAssertFalse(try XCTUnwrap(actual.views[21]).subviews.contains { $0 is MenuButton })

            // Pure `.present` batch (applyPresentOnly) and `.collections`-only batch (applySnapshots) each leave syncOwed true for next empty batch.
            applyBoth([])
            let idleBeforePresent = actual.menus.kept.syncCount
            applyBoth([["op": "present", "id": 53, "property": "opacity", "x": 0.5]])
            XCTAssertEqual(actual.menus.kept.syncCount, idleBeforePresent, "applyPresentOnly skips menus during motion tick")
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, idleBeforePresent + 1, "empty batch after applyPresentOnly pays owed sync once")
            let settledAfterPresent = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, settledAfterPresent, "second empty batch after applyPresentOnly skips")

            applyBoth([["op": "collections", "items": [snapshot(50, revision: 2)]]])
            XCTAssertEqual(actual.menus.kept.syncCount, settledAfterPresent, "applySnapshots skips menus during snapshot batch")
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, settledAfterPresent + 1, "empty batch after applySnapshots pays owed sync once")
            let settledAfterSnap = actual.menus.kept.syncCount
            applyBoth([])
            XCTAssertEqual(actual.menus.kept.syncCount, settledAfterSnap, "second empty batch after applySnapshots skips")
        }

        // 8. Generated differential loop: 4 deterministic seeds x 45 steps = 180 steps
        // covering ops, row fills, flights, gestures, and empty batches, compared after the
        // next empty batch following each step.
        var skippedEmptyBatches = 0, skippedPlainSeeds = 0
        for seed in UInt64(1)...4 {
            let keeps = seed <= 2
            let (a, o) = makePair(keepsMenuPresented: keeps)
            defer { a.reset(); o.reset(); a.viewport.removeFromSuperview(); o.viewport.removeFromSuperview() }
            var rng = seed &* 0x9E37_79B9_7F4A_7C15 &+ 1
            func next(_ upper: Int) -> Int {
                rng = rng &* 6364136223846793005 &+ 1442695040888963407
                return Int((rng >> 33) % UInt64(upper))
            }
            var plainIn52 = false, linkInScroll = false, fixedInScroll = false, pop22Extra = true, item15Disabled = false, dualOnContent = false, secHasText = false
            var nextSecTextID = 8600
            var openMenuBtnA: (MenuButton, UIContextMenuConfiguration)?, openMenuBtnO: (MenuButton, UIContextMenuConfiguration)?
            var openCtxA: (UIContextMenuInteraction, UIContextMenuConfiguration)?, openCtxO: (UIContextMenuInteraction, UIContextMenuConfiguration)?
            var activeFlightA: Flight?, activeFlightO: Flight?

            func children52() -> [Int] { (plainIn52 ? [53] : []) + (linkInScroll ? [61] : []) + (fixedInScroll ? [65] : []) }
            func children60() -> [Int] { (linkInScroll ? [] : [61]) + (fixedInScroll ? [] : [65]) }

            for step in 0..<45 {
                switch next(18) {
                case 0, 1, 2, 3, 4:
                    let before = a.menus.kept.syncCount
                    a.apply(wireBatch([])); o.apply(wireBatch([]))
                    if a.menus.kept.syncCount == before {
                        skippedEmptyBatches += 1
                        if !keeps { skippedPlainSeeds += 1 }
                    }
                    verify(a, o, "seed \(seed) step \(step) empty")
                    continue
                case 5:
                    let ops: [[String: Any]] = [
                        ["op": "props", "id": 14, "set": ["text": "Item-\(seed)-\(step)"]],
                        ["op": "props", "id": 13, "set": ["accessibilityChecked": step.isMultiple(of: 2) ? "true" : "false"]],
                    ]
                    a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
                case 6:
                    item15Disabled.toggle()
                    let ops: [[String: Any]] = [
                        ["op": "props", "id": 15, item15Disabled ? "set" : "clear": item15Disabled ? ["disabled": "true"] : ["disabled"]],
                        ["op": "props", "id": 44, "set": ["text": "Lbl-\(step)"]],
                    ]
                    a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
                case 7:
                    plainIn52.toggle()
                    let ops: [[String: Any]] = plainIn52
                        ? [["op": "children", "id": 51, "ids": []], ["op": "children", "id": 52, "ids": children52()]]
                        : [["op": "children", "id": 52, "ids": children52()], ["op": "children", "id": 51, "ids": [53]]]
                    a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
                case 8:
                    linkInScroll.toggle()
                    let ops: [[String: Any]] = [["op": "children", "id": 60, "ids": children60()], ["op": "children", "id": 52, "ids": children52()]]
                    a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
                case 9:
                    fixedInScroll.toggle()
                    let ops: [[String: Any]] = [["op": "children", "id": 60, "ids": children60()], ["op": "children", "id": 52, "ids": children52()]]
                    a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
                case 10:
                    if let (ba, ca) = openMenuBtnA, let (bo, co) = openMenuBtnO {
                        if let ia = ba.contextMenuInteraction { ba.contextMenuInteraction(ia, willEndFor: ca, animator: nil) }
                        if let io = bo.contextMenuInteraction { bo.contextMenuInteraction(io, willEndFor: co, animator: nil) }
                        openMenuBtnA = nil; openMenuBtnO = nil
                    } else if !dualOnContent, let da = a.views[10], let do_ = o.views[10],
                              let ba = da.subviews.compactMap({ $0 as? MenuButton }).first,
                              let bo = do_.subviews.compactMap({ $0 as? MenuButton }).first,
                              let ia = ba.contextMenuInteraction, let io = bo.contextMenuInteraction,
                              let ca = ba.contextMenuInteraction(ia, configurationForMenuAtLocation: .zero),
                              let co = bo.contextMenuInteraction(io, configurationForMenuAtLocation: .zero) {
                        _ = a.menus.items(of: try XCTUnwrap(a.views[12]), opener: da)
                        _ = o.menus.items(of: try XCTUnwrap(o.views[12]), opener: do_)
                        ba.contextMenuInteraction(ia, willDisplayMenuFor: ca, animator: nil)
                        bo.contextMenuInteraction(io, willDisplayMenuFor: co, animator: nil)
                        openMenuBtnA = (ba, ca); openMenuBtnO = (bo, co)
                    }
                case 11:
                    if let (ia, ca) = openCtxA, let (io, co) = openCtxO {
                        a.menus.context.contextMenuInteraction(ia, willEndFor: ca, animator: nil)
                        o.menus.context.contextMenuInteraction(io, willEndFor: co, animator: nil)
                        openCtxA = nil; openCtxO = nil
                    } else if step.isMultiple(of: 2) {
                        for p in [a, o] {
                            if let dual = p.views[10], let ctx = dual.interactions.compactMap({ $0 as? UIContextMenuInteraction }).first(where: { $0.delegate === p.menus.context }) {
                                autoreleasepool { _ = p.menus.context.contextMenuInteraction(ctx, configurationForMenuAtLocation: .zero) }
                            }
                        }
                    } else if let sa = a.views[20], let so = o.views[20],
                              let ia = sa.interactions.compactMap({ $0 as? UIContextMenuInteraction }).first(where: { $0.delegate === a.menus.context }),
                              let io = so.interactions.compactMap({ $0 as? UIContextMenuInteraction }).first(where: { $0.delegate === o.menus.context }),
                              let ca = a.menus.context.contextMenuInteraction(ia, configurationForMenuAtLocation: .zero),
                              let co = o.menus.context.contextMenuInteraction(io, configurationForMenuAtLocation: .zero) {
                        openCtxA = (ia, ca); openCtxO = (io, co)
                    }
                case 12:
                    for p in [a, o] {
                        if step.isMultiple(of: 2) {
                            if let s = p.views[20], let inter = s.interactions.compactMap({ $0 as? UIContextMenuInteraction }).first(where: { $0.delegate === p.menus.context }) {
                                s.removeInteraction(inter)
                            }
                        } else {
                            p.controls.controls.removeValue(forKey: 30)?.removeFromSuperview(); p.controls.sync(contents: false)
                        }
                    }
                case 13:
                    if !dualOnContent {
                        for p in [a, o] {
                            if let b = p.views[10]?.subviews.compactMap({ $0 as? MenuButton }).first, let inter = b.contextMenuInteraction {
                                _ = b.contextMenuInteraction(inter, configurationForMenuAtLocation: .zero)
                            }
                        }
                        openMenuBtnA = nil; openMenuBtnO = nil
                    }
                    dualOnContent.toggle()
                    let ops: [[String: Any]] = [["op": "props", "id": 10, "set": ["popovertarget": dualOnContent ? "pop-content" : "pop-kept"]]]
                    a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
                case 14:
                    secHasText.toggle()
                    let ops: [[String: Any]]
                    if secHasText {
                        nextSecTextID += 1
                        ops = [["op": "create", "id": nextSecTextID, "kind": "text", "props": ["text": "Note-\(step)"]],
                               ["op": "children", "id": 83, "ids": [84, nextSecTextID]]]
                    } else {
                        ops = [["op": "children", "id": 83, "ids": [84]]]
                    }
                    a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
                case 15:
                    let ops: [[String: Any]] = [["op": "props", "id": 93, "set": ["text": "Outer-\(seed)-\(step)"]]]
                    a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
                case 16:
                    // Flight lift or landing (between batches or via .land op).
                    if let fa = activeFlightA, let fo = activeFlightO {
                        if step.isMultiple(of: 2) {
                            a.landFlight(fa); o.landFlight(fo)
                        } else {
                            let ops: [[String: Any]] = [["op": "land", "id": 101]]
                            a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
                        }
                        activeFlightA = nil; activeFlightO = nil
                    } else if let ba = a.views[101], let bo = o.views[101] {
                        let fa = Flight(id: ba.id, source: FlightSource(rect: ba.convert(ba.bounds, to: nil), radius: 0))
                        let fo = Flight(id: bo.id, source: FlightSource(rect: bo.convert(bo.bounds, to: nil), radius: 0))
                        a.flights[ba.id] = fa; o.flights[bo.id] = fo
                        a.flightsBatchApplied(); o.flightsBatchApplied()
                        activeFlightA = fa; activeFlightO = fo
                    }
                default:
                    if step.isMultiple(of: 2) {
                        let ops: [[String: Any]] = [["op": "present", "id": 53, "property": "opacity", "x": Double(step % 10) / 10.0]]
                        a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
                    } else {
                        pop22Extra.toggle()
                        let ops: [[String: Any]] = [["op": "children", "id": 22, "ids": pop22Extra ? [23, 25] : [23]]]
                        a.apply(wireBatch(ops)); o.apply(wireBatch(ops))
                    }
                }
                // Compare after the next empty batch following each step.
                a.apply(wireBatch([])); o.apply(wireBatch([]))
                verify(a, o, "seed \(seed) step \(step) after empty batch")
            }
            if let fa = activeFlightA, let fo = activeFlightO {
                a.landFlight(fa); o.landFlight(fo)
                a.apply(wireBatch([])); o.apply(wireBatch([]))
                verify(a, o, "seed \(seed) final flight landing")
            }
            let itemsA = menuItemSummary(a.menus.items(of: try XCTUnwrap(a.views[12]), opener: a.views[10]))
            let itemsO = menuItemSummary(o.menus.items(of: try XCTUnwrap(o.views[12]), opener: o.views[10]))
            XCTAssertEqual(itemsA, itemsO, "seed \(seed) final menu items diverged")
        }
        XCTAssertGreaterThan(skippedEmptyBatches, 0, "idle empty batches in generated sequences should skip MenuHost.sync")
        XCTAssertGreaterThan(skippedPlainSeeds, 0, "plain-menu seeds should skip empty batches across generated steps")
    }
}
#endif
