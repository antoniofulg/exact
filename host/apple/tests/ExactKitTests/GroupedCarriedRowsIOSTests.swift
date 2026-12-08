#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactGroupedLists

/// A custom row stays in its cell through what changes no row: a box moved
/// outside a batch, and a batch's far frames.
final class GroupedCarriedRowsIOSTests: GroupedListFixture {
    func testScrollingACustomRowReconcilesMenusOnTheNextEmptyBatch() throws {
        let otherRows = Array(30..<65)
        let model = GroupedListModel(style: "inset-grouped", sections: [
            .init(view: 2, header: nil, footer: nil, rows: [Row(view: 10, custom: true, pressable: true)]),
            .init(view: 3, header: nil, footer: nil, rows: otherRows.map { Row(view: UInt32($0), title: "Other") }),
        ])
        var ops: [[String: Any]] = [
            ["op": "create", "id": 100, "kind": "view"],
            ["op": "create", "id": 1, "kind": "list", "props": ["listStyle": "inset-grouped"]],
            ["op": "create", "id": 2, "kind": "view", "props": ["semanticTag": "section", "id": "section"], "handlers": ["contextmenu"]],
            ["op": "create", "id": 3, "kind": "view", "props": ["semanticTag": "section"]],
            ["op": "create", "id": 4, "kind": "view"], ["op": "create", "id": 5, "kind": "view"],
            ["op": "create", "id": 10, "kind": "button", "handlers": ["press"]],
            ["op": "create", "id": 11, "kind": "text", "props": ["text": "Milk"]],
            ["op": "create", "id": 12, "kind": "button", "props": ["href": "https://example.org"], "handlers": ["press"]],
            ["op": "create", "id": 101, "kind": "button", "props": ["popovertarget": "menu", "accessibilityLabelledBy": "section"]],
            ["op": "create", "id": 102, "kind": "view", "props": ["popover": "auto", "accessibilityRole": "menu", "id": "menu"]],
            ["op": "create", "id": 103, "kind": "button", "handlers": ["press"]],
            ["op": "create", "id": 104, "kind": "text", "props": ["text": "Action"]],
        ]
        ops += otherRows.map { ["op": "create", "id": $0, "kind": "button", "handlers": ["press"]] }
        ops += [
            ["op": "children", "id": 100, "ids": [1, 101, 102]], ["op": "children", "id": 1, "ids": [2, 3]],
            ["op": "children", "id": 2, "ids": [4]], ["op": "children", "id": 3, "ids": [5]],
            ["op": "children", "id": 4, "ids": [10]], ["op": "children", "id": 5, "ids": otherRows],
            ["op": "children", "id": 10, "ids": [11, 12]], ["op": "children", "id": 102, "ids": [103]],
            ["op": "children", "id": 103, "ids": [104]], ["op": "roots", "ids": [100]],
            ["op": "frame", "id": 100, "x": 0.0, "y": 0.0, "w": 400.0, "h": 480.0],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 150.0],
            ["op": "frame", "id": 10, "x": 0.0, "y": 0.0, "w": 350.0, "h": 55.0],
            ["op": "frame", "id": 101, "x": 0.0, "y": 0.0, "w": 100.0, "h": 44.0],
        ]
        ExactGroupedLists.install()
        func mounted() throws -> (Presenter, UIWindow, GroupedListView) {
            let p = Presenter(), window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 480))
            host(p).model = { $0 == 1 ? model : nil }
            let controller = UIViewController()
            window.rootViewController = controller
            window.makeKeyAndVisible()
            controller.view.addSubview(p.viewport)
            p.viewport.frame = window.bounds
            p.apply(wireBatch(ops))
            let group = try list(p)
            group.collection.layoutIfNeeded()
            return (p, window, group)
        }
        let (actual, actualWindow, actualGroup) = try mounted()
        let (oracle, oracleWindow, oracleGroup) = try mounted()
        defer { actual.reset(); oracle.reset(); actualWindow.isHidden = true; oracleWindow.isHidden = true }
        func emptyBatch() {
            actual.apply(wireBatch([]))
            oracle.apply(wireBatch([]))
            oracle.menus.sync()
            oracle.menus.updateKeptMenu()
        }
        func menuLabel(_ p: Presenter) -> String? {
            p.views[101]?.subviews.compactMap { $0 as? MenuButton }.first?.accessibilityLabel
        }
        func hasLinkMenu(_ p: Presenter) -> Bool {
            p.views[12]?.interactions.contains { ($0 as? UIContextMenuInteraction)?.delegate === p.menus.context } == true
        }
        emptyBatch()
        XCTAssertNotNil(actualGroup.carried[10])
        let beforeScroll = actual.menus.kept.syncCount
        emptyBatch()
        XCTAssertEqual(actual.menus.kept.syncCount, beforeScroll, "the carried row is idle before scrolling")

        for carried in [false, true] {
            for group in [actualGroup, oracleGroup] {
                let scroll = group.collection
                scroll.contentOffset.y = carried ? -scroll.adjustedContentInset.top : scroll.contentSize.height - scroll.bounds.height
                scroll.layoutIfNeeded()
                XCTAssertEqual(group.carried[10] != nil, carried)
            }
            emptyBatch()
            XCTAssertEqual(menuLabel(actual), menuLabel(oracle), "menu label with row carried = \(carried)")
            XCTAssertEqual(hasLinkMenu(actual), hasLinkMenu(oracle), "link interaction with row carried = \(carried)")
            if !carried {
                XCTAssertEqual(menuLabel(actual), "Milk")
                XCTAssertFalse(hasLinkMenu(actual), "the section's authored context menu owns the link again")
            }
            let settled = actual.menus.kept.syncCount
            emptyBatch()
            XCTAssertEqual(actual.menus.kept.syncCount, settled, "an idle batch after scrolling skips")
        }
    }

    /// A box moved outside a batch, as a sheet's bar moving its route's edge while the list
    /// scrolls moves the list (`placeEdge`), leaves the rows in their cells and the authored
    /// sections hidden: sent home, each showed its cell empty and the sections over it for a frame.
    func testABoxMovedOutsideABatchLeavesTheRowsInTheirCells() throws {
        let p = presenter { self.model(custom: true) }
        let row = try XCTUnwrap(p.views[21]), section = try XCTUnwrap(p.views[3])
        let shown = try cell(p, 21)
        XCTAssertTrue(row.superview === shown.contentView)
        p.applyGeometry(wireBatch([["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 402.0, "h": 800.0]]).ops[0])
        XCTAssertTrue(row.superview === shown.contentView, "the list's box moved, not the row's")
        XCTAssertTrue(section.isHidden, "its authored section stays hidden under the native list")
        p.applyGeometry(wireBatch([["op": "frame", "id": 21, "x": 16.0, "y": 60.0, "w": 354.0, "h": 61.0]]).ops[0])
        XCTAssertTrue(row.superview === shown.contentView, "the row's own box is placed in its cell")
        XCTAssertEqual(row.frame, CGRect(x: 16, y: 0, width: 354, height: 61))
    }

    /// A route's column UIKit resizes (a fold, the split's divider) gives its route a new block and
    /// each row a new box and content box in one batch. None changes what a row reads at home, so
    /// the rows stay in their cells, where an animation UIKit has open moves them; a row sent home
    /// is placed at once at its new size while its column still moves.
    func testANewBlockAndARowsNewContentBoxLeaveTheRowsInTheirCells() throws {
        let p = presenter { self.model(custom: true) }
        let row = try XCTUnwrap(p.views[21])
        let shown = try cell(p, 21)
        let resize = wireBatch([["op": "block", "id": 1, "w": 402.0, "h": 874.0, "x": 0.0, "y": 0.0],
                                ["op": "frame", "id": 21, "x": 16.0, "y": 60.0, "w": 340.0, "h": 61.0],
                                ["op": "fieldContent", "id": 21, "rect": [16.0, 0.0, 308.0, 61.0]]])
        host(p).prepare(resize.ops)
        XCTAssertTrue(row.superview === shown.contentView, "a block and a content box are geometry its cell takes")
        p.apply(resize)
        XCTAssertTrue(row.superview === (try cell(p, 21)).contentView, "applied, the row is still in a cell")
        XCTAssertEqual(row.frame.width, 340, accuracy: 0.5, "at its new width")
        host(p).prepare(wireBatch([["op": "style", "id": 21, "style": ["opacity": 0.5]]]).ops)
        XCTAssertFalse(row.superview === shown.contentView, "another op on the row still takes it home")
    }

    /// An ancestor's `present` or `animations` op (a sliding drawer stage) moves no
    /// row out of its cell, so carried rows stay mounted across every frame of the drag.
    func testAnAncestorsPresentAndAnimationsOpsLeaveCarriedRowsInTheirCells() throws {
        let p = presenter { self.model(custom: true) }
        let row = try XCTUnwrap(p.views[21])
        let shown = try cell(p, 21)
        XCTAssertTrue(row.superview === shown.contentView)
        host(p).prepare(wireBatch([
            ["op": "present", "id": 1, "property": "translate", "x": 40.0, "y": 0.0],
            ["op": "animations", "id": 1, "animations": []],
        ]).ops)
        XCTAssertTrue(row.superview === shown.contentView, "present and animations on an ancestor leave rows carried")
        host(p).prepare(wireBatch([["op": "style", "id": 1, "style": ["opacity": 0.5]]]).ops)
        XCTAssertFalse(row.superview === shown.contentView, "a style op on an ancestor still restores carried rows")
    }

    /// `scrollTerms` and its per-node owner/reach/terms kin keep carried rows in their cells,
    /// skip quiet remounts and navigation/segments/menus passes, while `scrollportBars` stays
    /// non-geometry and ancestor style ops still restore carried rows.
    func testScrollTermsAndReachOpsLeaveCarriedRowsInCellsAndSkipUnchangedPasses() throws {
        let p = presenter { self.model(custom: true) }
        let row = try XCTUnwrap(p.views[21]), section = try XCTUnwrap(p.views[3])
        let shown = try cell(p, 21)
        let h = host(p)
        let beforeRestore = h.testRestoreCalls
        let beforeSendHome = h.testSendHomeCalls
        let beforeMounts = h.testMountCalls
        let beforeMenus = p.menus.kept.syncCount

        let terms: [String: Any] = [
            "reach": [0.0, 0.0, 0.0, 0.0],
            "reserved": [NSNull(), NSNull(), NSNull(), NSNull()],
            "keyboard": [0.0, 0.0, 0.0, 0.0],
            "bandReaches": [false, false, false, false],
            "container": [false, false, false, false],
        ]
        let scrollTermsBatch = wireBatch([["op": "scrollTerms", "id": 1, "scrollTerms": terms]])
        let classified = p.classifyListRows(scrollTermsBatch)
        XCTAssertTrue(classified.rowsOnly, "scrollTerms alone is not a navigation/segments input")
        XCTAssertTrue(classified.skipsMenus, "scrollTerms alone is not a menus input")

        p.apply(scrollTermsBatch)
        XCTAssertTrue(row.superview === shown.contentView, "scrollTerms keeps carried rows in their cells")
        XCTAssertTrue(section.isHidden, "scrollTerms keeps authored sections hidden")
        XCTAssertEqual(h.testRestoreCalls, beforeRestore, "scrollTerms must not restore carried rows")
        XCTAssertEqual(h.testSendHomeCalls, beforeSendHome, "scrollTerms must not send carried rows home")
        XCTAssertEqual(h.testMountCalls, beforeMounts, "unchanged grouped list skips quiet remount")
        XCTAssertEqual(p.menus.kept.syncCount, beforeMenus, "menus pass skips when its inputs did not change")

        let kinBatch = wireBatch([
            ["op": "reach", "id": 1, "reach": [0.0, 0.0, 0.0, 0.0]],
            ["op": "holderReach", "id": 1, "reach": [0.0, 0.0, 0.0, 0.0]],
            ["op": "rootOffset", "id": 1, "offset": [0.0, 0.0, 0.0, 0.0]],
            ["op": "ownerCleared", "id": 1, "cleared": [0.0, 0.0, 0.0, 0.0]],
            ["op": "edgeScrollers", "id": 1, "edges": [NSNull(), NSNull()]],
            ["op": "ownerWrites", "id": 1, "additional": [0.0, 0.0, 0.0, 0.0], "padding": [0.0, 0.0, 0.0, 0.0]],
            ["op": "nativeTerms", "id": 21, "scrollTerms": terms],
        ])
        h.prepare(kinBatch.ops)
        XCTAssertTrue(row.superview === shown.contentView, "reach/owner/terms kin ops keep carried rows in their cells")
        XCTAssertEqual(h.testRestoreCalls, beforeRestore)
        XCTAssertEqual(h.testSendHomeCalls, beforeSendHome)

        let scrollportOp = wireBatch([["op": "scrollportBars", "id": 0, "bars": []]]).ops[0]
        XCTAssertFalse(scrollportOp.isGeometry, "scrollportBars reparents children and is not geometry-only")

        h.prepare(wireBatch([["op": "style", "id": 1, "style": ["opacity": 0.5]]]).ops)
        XCTAssertGreaterThan(h.testRestoreCalls, beforeRestore, "a style op on an ancestor still restores carried rows")
    }
}
#endif
