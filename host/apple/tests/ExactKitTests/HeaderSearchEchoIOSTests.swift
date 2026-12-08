#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

/// What typing costs the navigation (#3290). The projection reads a route's content only down to the route's own
/// children and what it watches, such as the nodes it finds by id, and takes a key's echo into its bar's search field
/// directly (`BarSearch.valueWritten`): keys typed in the bar's search or in a field of the page, which the page shows
/// as they arrive, project nothing. A change to the bar, alone or in a key's own batch, projects as before.
final class HeaderSearchEchoIOSTests: XCTestCase {
    func testKeysProjectOnlyTheBarChangesTheyCarry() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "UIKit presents a search only in a scene") }
        let plan = try fixturePlan("HEADER_SEARCH_PUSHED")
        let session = ExactApp.shared.makeSession(label: "header-search-echo")
        let view = ExactView(session: session), host = UIViewController()
        let window = UIWindow(windowScene: scene)
        window.rootViewController = host
        window.makeKeyAndVisible()
        defer { window.endEditing(true); window.isHidden = true; session.destroy() }
        host.view.addSubview(view)
        XCTAssertNil(session.boot(plan: plan, size: window.bounds.size).error)
        view.frame = host.view.bounds
        view.layoutIfNeeded()
        let p = session.presenter, agent = Agent(session: session)
        let settled = { !session.ownerInFlight && !agent.nativeInFlight() }
        let node = { (testId: String) in p.views.values.first { $0.props["testId"] == testId } }
        waitFor("the stack shows home") { p.navigationHost.primaryNavigation?.topViewController is RouteController && settled() }
        let nav = try XCTUnwrap(p.navigationHost.primaryNavigation), home = try XCTUnwrap(nav.topViewController)
        var syncs = p.navigationHost.syncCalls
        p.press(try XCTUnwrap(node("open-find")).id)
        let route = { nav.topViewController as? RouteController }
        waitFor("the find route shows its search") {
            route()?.search?.field?.props["testId"] == "find-search" && nav.transitionCoordinator == nil && settled()
        }
        XCTAssertGreaterThan(p.navigationHost.syncCalls, syncs, "the push projects")
        let controller = try XCTUnwrap(route()), search = try XCTUnwrap(controller.search), field = try XCTUnwrap(search.field)
        let note = try XCTUnwrap(node("find-note")), noteEditor = try XCTUnwrap(note.field)

        // The route's header is read whole, its own children for what each is, its props and style, and the column its
        // search controls (`aria-controls`) for what it is; nothing below.
        let shown = try XCTUnwrap(node("find-heard")), results = try XCTUnwrap(p.views.values.first { $0.props["id"] == "find-results" })
        let page = try XCTUnwrap(controller.node.childNodes.first { note.isDescendant(of: $0) })
        let heading = try XCTUnwrap(p.views.values.first { $0.isHeading && $0.isDescendant(of: controller.node) })
        let projects = { (ops: [[String: Any]]) -> Bool in
            defer { p.listRowDependencies = nil }
            return !p.onlyListRows(wireBatch(ops))
        }
        let box: [String: Any] = ["op": "frame", "x": 0.0, "y": 0.0, "w": 9.0, "h": 9.0]
        XCTAssertTrue(shown.isDescendant(of: results))
        XCTAssertFalse(projects([["op": "props", "id": shown.id, "set": ["text": "x"]], box.merging(["id": shown.id]) { $1 }]),
                       "a text in the column the search controls")
        XCTAssertTrue(projects([["op": "props", "id": results.id, "set": ["id": "x"]]]), "the column the search controls")
        XCTAssertFalse(projects([["op": "children", "id": results.id, "ids": [shown.id]]]), "the children of the column the search controls")
        XCTAssertFalse(projects([box.merging(["id": page.id]) { $1 }]), "the route's own child's box")
        XCTAssertTrue(projects([["op": "style", "id": page.id, "style": ["display": "none"]]]), "the route's own child's style")
        XCTAssertTrue(projects([["op": "props", "id": page.id, "set": ["testId": "x"]]]), "the route's own child's props")
        XCTAssertTrue(projects([["op": "props", "id": heading.id, "set": ["text": "x"]]]), "the header")
        XCTAssertTrue(projects([["op": "props", "id": shown.id, "set": ["semanticTag": "header"]]]), "a header below")

        /// Types `text` a key at a time into the editor `editor` answers for each key, awaiting each key's echo in
        /// `authored` and, when `showsQuery`, in the page's text that shows what the search hears and the note that comes
        /// and goes with each key beside it.
        func type(_ text: String, into authored: NodeView, _ editor: () -> UITextField, showsQuery: Bool) -> Projections {
            projections(in: session, by: showsQuery ? [authored, shown] : [authored]) {
                var typed = authored.props["value"] ?? ""
                for key in text {
                    editor().insertText(String(key))
                    typed.append(key)
                    waitFor("the app echoes \(typed.debugDescription)") {
                        authored.props["value"] == typed
                            && (!showsQuery || (shown.props["text"] == typed && (node("find-odd") != nil) == !typed.count.isMultiple(of: 2)))
                    }
                }
            }
        }

        XCTAssertTrue(noteEditor.becomeFirstResponder())
        waitForRest("the page's field takes the keys", in: scene, settled: settled)
        var run = type("lunch", into: note, { noteEditor }, showsQuery: false)
        XCTAssertEqual(run.count, 0, "a page field's echoes project nothing: \(run.batches)")

        // A person's edit in the closed bar, as a paste makes it, which the page shows: the bar hides on scroll by the
        // text it shows, whether the app's echo writes it, which the bar takes directly, or the app hears the person's
        // draft without writing the field's value.
        let bar = search.controller.searchBar, hides = { controller.navigationItem.hidesSearchBarWhenScrolling }
        func edit(_ text: String, echoed: Bool = true) -> Projections {
            projections(in: session, by: [field, shown]) {
                bar.text = text
                search.searchBar(bar, textDidChange: text)
                waitFor("the app hears \(text.debugDescription)") {
                    (shown.props["text"] ?? "") == text && (!echoed || field.props["value"] == text)
                }
            }
        }
        XCTAssertTrue(hides(), "the closed, empty bar hides on scroll")
        run = edit("now")
        XCTAssertEqual(run.count, 0, "the closed bar's echo projects nothing: \(run.batches)")
        XCTAssertFalse(hides(), "the bar with text stays as the page scrolls")
        run = edit("")
        XCTAssertEqual(run.count, 0, "the closed bar's emptied echo projects nothing: \(run.batches)")
        XCTAssertTrue(hides(), "the emptied bar hides on scroll again")
        p.press(try XCTUnwrap(node("find-draft")).id)
        waitFor("the search keeps the person's drafts") { node("find-drafting") != nil && settled() }
        run = edit("draft", echoed: false)
        XCTAssertEqual(run.count, 0, "a draft the page shows projects nothing: \(run.batches)")
        XCTAssertEqual(field.props["value"] ?? "", "", "the app keeps its value")
        XCTAssertFalse(hides(), "the bar with a draft stays as the page scrolls")
        run = edit("", echoed: false)
        XCTAssertEqual(run.count, 0, "an emptied draft projects nothing: \(run.batches)")
        XCTAssertTrue(hides(), "the bar emptied of its draft hides on scroll again")
        p.press(try XCTUnwrap(node("find-drafting")).id)
        waitFor("the search echoes again") { node("find-draft") != nil && settled() }

        // Opened before it is bound: where the bar shows the search as a button (the folded iPhone Duo), UIKit makes
        // the field that takes the keys as the search opens.
        search.controller.isActive = true
        waitFor("the search presentation settles") {
            !search.presenting && search.controller.transitionCoordinator == nil && settled()
        }
        let editor = { search.bindEditor() }
        if !editor().isFirstResponder { XCTAssertTrue(editor().becomeFirstResponder()) }
        waitForRest("the search's field takes the keys", in: scene, settled: settled)
        run = type("chicken", into: field, editor, showsQuery: true)
        XCTAssertEqual(run.count, 0, "the echoes project nothing: \(run.batches)")
        XCTAssertEqual(bar.text, "chicken")

        /// Replaces the bar's text in one edit, as a paste does.
        func replace(with text: String, value: String? = nil) -> Projections {
            projections(in: session, by: [field]) {
                editor().selectAll(nil)
                editor().insertText(text)
                waitFor("the app hears \(text.debugDescription)") { field.props["value"] == (value ?? text) }
            }
        }
        run = replace(with: "upper", value: "UPPER")
        XCTAssertEqual(run.count, 0, "the app's own value reaches the bar directly: \(run.batches)")
        XCTAssertEqual(bar.text, "UPPER")
        run = replace(with: "reset", value: "")
        XCTAssertEqual(run.count, 0, "the app's clearing value reaches the bar directly: \(run.batches)")
        XCTAssertEqual(bar.text, "")
        XCTAssertGreaterThan(replace(with: "retitle").count, 0)
        XCTAssertEqual(controller.navigationItem.title, "Found")
        XCTAssertGreaterThan(replace(with: "rehint").count, 0)
        XCTAssertEqual(bar.placeholder, "Search more")
        let item = { controller.navigationItem.rightBarButtonItems?.first { $0.accessibilityIdentifier == "find-add" } }
        XCTAssertGreaterThan(replace(with: "add").count, 0)
        XCTAssertNotNil(item(), "the item shows")
        XCTAssertEqual(bar.text, "add")
        // The item is named by the search, which a label reads by its `aria-label`, never its value
        waitForRest("the item settles in the bar", in: scene, settled: settled)
        run = type("ed", into: field, editor, showsQuery: true)
        XCTAssertEqual(run.count, 0, "the echoes of a search an item is named by project nothing: \(run.batches)")
        XCTAssertEqual(bar.text, "added")
        XCTAssertEqual(item()?.accessibilityLabel, "Search find")
        // The search's box projects nothing either: a label naming the search does not read it. A popover anchored to the
        // search reads it, which its route finds by the search's id (`navigationPopoverAnchor`), as these dependencies do
        let searchBox = [box.merging(["id": field.id]) { $1 }]
        XCTAssertFalse(projects(searchBox), "the box of a search an item is named by")
        p.listRowDependencies = ListRowDependencies(p, routeTargets: ["find-query"])
        XCTAssertTrue(projects(searchBox), "the box of a search a popover is anchored to")
        // An item the route names reads the words of all the route holds (`referencedLabel`): the route is read whole
        let add = try XCTUnwrap(node("find-add")), label = { item()?.accessibilityLabel ?? "" }
        p.apply(wireBatch([["op": "props", "id": controller.node.id, "set": ["id": "find-route"]],
                           ["op": "props", "id": add.id, "set": ["accessibilityLabelledBy": "find-route"]]]))
        XCTAssertTrue(label().contains("added") && !label().contains("Saved"), label())
        let saved = [["op": "props", "id": shown.id, "set": ["text": "Saved"]] as [String: Any]]
        XCTAssertTrue(projects(saved), "a text in a route an item names")
        p.apply(wireBatch(saved))
        XCTAssertTrue(label().contains("Saved"), "the item's label reads the route's new words: \(label())")
        p.apply(wireBatch([["op": "props", "id": controller.node.id, "clear": ["id"]],
                           ["op": "props", "id": add.id, "set": ["accessibilityLabelledBy": "find-query"]],
                           ["op": "props", "id": shown.id, "set": ["text": "added"]]]))
        XCTAssertEqual(label(), "Search find")
        XCTAssertGreaterThan(replace(with: "dim").count, 0)
        XCTAssertEqual(item()?.isEnabled, false, "the item dims")
        XCTAssertGreaterThan(replace(with: "drop").count, 0)
        XCTAssertNil(item(), "the item goes")

        /// Applies the app's `op` on the field, and answers how many projections its batch ran.
        func write(_ op: [String: Any]) -> Int {
            let before = p.navigationHost.syncCalls
            p.apply(wireBatch([op.merging(["op": "props", "id": field.id]) { mine, _ in mine }]))
            return p.navigationHost.syncCalls - before
        }
        XCTAssertGreaterThan(write(["set": ["value": "both", "placeholder": "Find"]]), 0, "a value beside another prop projects")
        XCTAssertEqual(bar.placeholder, "Find")
        XCTAssertGreaterThan(write(["clear": ["placeholder"]]), 0, "a cleared prop projects")
        XCTAssertEqual(bar.placeholder ?? "", "")

        /// Presses the page's button `testId`, awaits `done`, and answers how many projections ran.
        func press(_ testId: String, until what: String, _ done: () -> Bool) throws -> Int {
            let before = p.navigationHost.syncCalls
            p.press(try XCTUnwrap(node(testId)).id)
            waitFor(what) { done() && settled() }
            waitForMainQueue("the turn after the press")
            return p.navigationHost.syncCalls - before
        }
        XCTAssertGreaterThan(try press("find-lock", until: "the field is disabled") { field.disabled }, 0)
        XCTAssertGreaterThan(try press("find-hide", until: "the bar gives its search up") { controller.search == nil }, 0)
        XCTAssertNil(controller.navigationItem.searchController, "a hidden field has no search in the bar")
        XCTAssertGreaterThan(try press("find-swap", until: "the bar searches with the new field") {
            controller.search?.field?.props["testId"] == "find-swapped"
        }, 0)
        XCTAssertNotNil(controller.navigationItem.searchController)

        syncs = p.navigationHost.syncCalls
        nav.popViewController(animated: false)
        waitFor("the router removes the find route") {
            nav.topViewController === home && nav.transitionCoordinator == nil && settled()
                && !p.views.values.contains { $0.props["testId"] == "find-swapped" }
        }
        XCTAssertGreaterThan(p.navigationHost.syncCalls, syncs, "the pop projects")
    }

    /// A field's echo projects nothing where the field sits in a list that is no row port, as a form's fields do, or in
    /// a scroller's row that also holds a tablist: the projection reads the tablist and what holds it, and a route's own
    /// child for what it is. The column a search controls takes any children that hold nothing the projection watches,
    /// after those that do, which keep their places. Past `RowWatch.walkLimit`, where the watched nodes' ancestors are
    /// not all known, every op projects.
    func testFieldsBesideWhatTheProjectionReadsProjectNothing() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "navigation projects a route only in a window") }
        let session = ExactApp.shared.makeSession(label: "fields-beside-reads")
        let view = ExactView(session: session), host = UIViewController()
        let window = UIWindow(windowScene: scene)
        window.rootViewController = host
        window.makeKeyAndVisible()
        defer { window.isHidden = true; session.destroy() }
        view.frame = host.view.bounds
        host.view.addSubview(view)
        view.layoutIfNeeded()
        // The wire batches below replace the plan the layout booted, whose runner hears nothing more
        let p = session.presenter
        p.onCovers = nil; p.onIntrinsic = nil; p.onScrolled = nil
        p.reset()
        // Ids above those the booted plan's parked views keep in the pool
        func make(_ id: Int, _ kind: String, _ props: [String: Any] = [:], style: [String: Any] = [:]) -> [String: Any] {
            ["op": "create", "id": 900 + id, "kind": kind, "props": props, "style": style]
        }
        func op(_ kind: String, _ id: Int, _ fields: [String: Any] = [:]) -> [String: Any] {
            fields.merging(["op": kind, "id": 900 + id]) { $1 }
        }
        func children(_ id: Int, _ ids: [Int]) -> [String: Any] { op("children", id, ["ids": ids.map { 900 + $0 }]) }
        let box: [String: Any] = ["x": 0.0, "y": 0.0, "w": 390.0, "h": 844.0]
        // Route 2: a header whose search controls column 14, a form list 6 with field 8, and scroller 9 whose row 10
        // holds tablist 11 and field 13
        p.apply(wireBatch([
            make(1, "view", ["navigationBack": "back", "navigationKey": "home"]), make(2, "view", ["navigationKey": "home"]),
            make(3, "view", ["semanticTag": "header"]), make(4, "text", ["semanticTag": "h1", "text": "Form"]),
            make(5, "input", ["type": "search", "accessibilityControls": "found", "value": ""]),
            make(6, "list"), make(7, "view"), make(8, "input", ["value": ""]),
            make(9, "scroll", style: ["overflow_y": "scroll"]), make(10, "view"),
            make(11, "view", ["accessibilityRole": "tablist", "accessibilityLabel": "Show"]),
            make(12, "button", ["accessibilityRole": "tab", "accessibilitySelected": "true"]), make(13, "input", ["value": ""]),
            make(14, "view", ["id": "found"]), make(15, "text", ["text": ""]),
            children(3, [4, 5]), children(7, [8]), children(6, [7]), children(11, [12]), children(10, [11, 13]), children(9, [10]),
            children(14, [15]), children(2, [3, 6, 9, 14]), children(1, [2]), ["op": "roots", "ids": [901]],
            op("frame", 1, box), op("frame", 2, box),
        ]))
        XCTAssertTrue(p.navigation.routeSurfaces[902]?.node === p.views[902], "the route projects")
        let projects = { (ops: [[String: Any]]) -> Bool in
            defer { p.listRowDependencies = nil }
            return !p.onlyListRows(wireBatch(ops))
        }
        XCTAssertFalse(projects([op("props", 8, ["set": ["value": "a"]])]), "a field in a form's list")
        XCTAssertFalse(projects([op("frame", 6, box)]), "the form list's box")
        XCTAssertFalse(projects([children(6, [7])]), "the form list's rows")
        XCTAssertTrue(projects([op("style", 6, ["style": ["display": "none"]])]), "the form list, the route's own child")
        XCTAssertFalse(projects([op("props", 13, ["set": ["value": "a"]])]), "a field beside a tablist")
        XCTAssertTrue(projects([op("props", 12, ["set": ["accessibilitySelected": "false"]])]), "the tablist")
        XCTAssertTrue(projects([op("style", 10, ["style": ["display": "none"]])]), "the row that holds the tablist")
        XCTAssertFalse(projects([children(14, [15])]), "the children of the column the search controls")

        // A radiogroup the column holds lifted out of its children (`position: fixed`)
        p.apply(wireBatch([make(16, "view", ["accessibilityRole": "radiogroup", "fixedHost": "viewport:914"]), children(14, [15, 16])]))
        XCTAssertTrue(p.fixedOverlay.isLifted(try XCTUnwrap(p.views[916])), "the radiogroup is lifted")
        XCTAssertTrue(projects([children(14, [15])]), "the column, leaving its lifted radiogroup")
        // A radiogroup in the column's children, ahead of the results the search shows
        p.apply(wireBatch([op("destroy", 16), make(22, "view", ["accessibilityRole": "radiogroup"]), children(14, [22, 15])]))
        XCTAssertFalse(projects([make(18, "text", ["text": "a"]), children(14, [22, 15, 18])]), "a result after the radiogroup")
        XCTAssertFalse(projects([children(14, [22])]), "the results after the radiogroup going")
        XCTAssertTrue(projects([children(14, [15, 22])]), "the radiogroup, moved after a result")
        XCTAssertTrue(projects([children(14, [15])]), "the radiogroup, leaving the column")

        // A tablist below a chain of views deeper than the walk's limit, which ends short of the chain's top
        let depth = RowWatch.walkLimit + 8, top = 100
        let chain = [make(17, "view"), make(top + depth, "view", ["accessibilityRole": "tablist"])] + (0..<depth).map { make(top + $0, "view") }
            + (0..<depth).map { children(top + $0, [top + $0 + 1]) }
        p.apply(wireBatch(chain + [children(17, [top]), children(2, [3, 6, 9, 14, 17])]))
        XCTAssertTrue(p.views[UInt32(900 + top + depth)]?.isDescendant(of: try XCTUnwrap(p.views[917])) == true, "the chain is built")
        XCTAssertTrue(projects([op("style", top, ["style": ["display": "none"]])]), "the chain's top, which holds the tablist")
        XCTAssertTrue(projects([op("props", 8, ["set": ["value": "b"]])]), "a field, while a watched node is past the limit")
    }
}

/// The projections that followed the batches with an op on some nodes (`projections(in:by:_:)`), and each batch of the
/// run with the projections run before it, for a failure to name.
private struct Projections {
    let count: Int, batches: [String]
}

extension XCTestCase {
    /// Runs `act` and answers how many projections the batches with an op on one of `nodes` ran, counting those from
    /// each such batch up to the next batch. A batch with none, such as the keyboard's arrival makes as late as it
    /// likes, is not counted.
    fileprivate func projections(in session: ExactSession, by nodes: [NodeView], _ act: () -> Void) -> Projections {
        let p = session.presenter, traced = Set(nodes.map(\.id))
        var batches: [String] = [], applied: [(syncs: Int, traced: Bool)] = []
        session.onApplyForTests = { batch in
            batches.append("\(p.navigationHost.syncCalls): " + batch.ops.map { "\($0.op) \(p.views[$0.id]?.props["testId"] ?? String($0.id))" }.joined(separator: ", "))
            applied.append((p.navigationHost.syncCalls, batch.ops.contains { traced.contains($0.id) }))
        }
        defer { session.onApplyForTests = nil }
        act()
        waitForMainQueue("the turn after the last batch")
        let ends = applied.dropFirst().map(\.syncs) + [p.navigationHost.syncCalls]
        return Projections(count: zip(applied, ends).reduce(0) { sum, run in sum + (run.0.traced ? run.1 - run.0.syncs : 0) },
                           batches: batches)
    }

    /// Waits for what focusing a field sets in motion: UIKit's search and keys animate layers in the scene's windows
    /// (`LayerMotion.inFlight`), and the covers they change come back in a batch that projects. A key typed sooner would
    /// be counted with that batch.
    fileprivate func waitForRest(_ what: String, in scene: UIWindowScene, settled: () -> Bool) {
        func moving(_ layer: CALayer, now: CFTimeInterval, _ budget: inout Int) -> Bool {
            guard budget > 0 else { return true }
            budget -= 1
            if (layer.animationKeys() ?? []).contains(where: { key in
                layer.animation(forKey: key).map { LayerMotion.inFlight($0, on: layer, key: key, now: now) } == true
            }) { return true }
            return (layer.sublayers ?? []).contains { moving($0, now: now, &budget) }
        }
        // Twice: the covers a last move changes are reported on the turn after it.
        for _ in 0..<2 {
            waitFor(what) {
                var budget = 20_000
                let now = CACurrentMediaTime()
                return settled() && !scene.windows.contains { moving($0.layer, now: now, &budget) }
            }
            waitForMainQueue("the turn after \(what)")
        }
    }
}

extension SearchLevelsIOSTests {
    /// Keys typed in a paired search whose results the detail column shows, and which the results show, project
    /// nothing: UIKit holds the results out of the route whose own child they are, which reads them for what they are.
    func testKeysTheResultsInTheDetailShowProjectNothing() throws {
        guard let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene else { throw missing("scene", "UIKit presents a search only in a window scene") }
        let fixture = try boot(regular: true, detailSearch: true)
        try fixture.openQuery("Fuji")
        try fixture.navigate("/alternate")
        let results = try XCTUnwrap(fixture.search.results), field = try fixture.node("search"), heard = try fixture.node("other-heard")
        XCTAssertTrue(results.root === (try fixture.node("other-results")) && results.parent === fixture.split.detail && results.visible,
                      fixture.searchFacts)
        let editor = fixture.search.bindEditor()
        if !editor.isFirstResponder { XCTAssertTrue(editor.becomeFirstResponder()) }
        waitForRest("the results settle in the detail", in: scene) { !fixture.agent.nativeInFlight() }
        var typed = try fixture.value()
        let run = projections(in: fixture.session, by: [field, heard]) {
            for key in "kawa" {
                fixture.search.bindEditor().insertText(String(key))
                typed.append(key)
                waitFor("the results show \(typed.debugDescription)") { field.props["value"] == typed && heard.props["text"] == typed }
            }
        }
        XCTAssertEqual(run.count, 0, "the keys project nothing: \(run.batches)")
        XCTAssertEqual(fixture.search.controller.searchBar.text, typed)
    }

    /// A batch that writes the query, renames the results and removes their focused result returns focus to the search
    /// control: the result resigns it as the batch applies, before the projection lets the results go.
    func testResultsRenamedAsTheirFocusedResultGoesReturnFocusToTheSearch() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents a search only in a window scene") }
        try unbindResultsAsTheirFocusedResultGoes { root, _ in ["op": "props", "id": root.id, "set": ["id": "renamed"]] }
    }

    /// The same when a sibling takes the results' id, which then names neither (`searchResult(named:in:)`).
    func testResultsWhoseIDASiblingTakesAsTheirFocusedResultGoesReturnFocusToTheSearch() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents a search only in a window scene") }
        try unbindResultsAsTheirFocusedResultGoes { root, sibling in ["op": "props", "id": sibling.id, "set": ["id": root.props["id"] ?? ""]] }
    }

    /// The same while a split's move holds the projection, through a later batch that changes neither the results nor
    /// the focus: the projection the move releases still finds the focus the results had.
    func testResultsRenamedAsTheirFocusedResultGoesInAMoveReturnFocusToTheSearch() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents a search only in a window scene") }
        try unbindResultsAsTheirFocusedResultGoes(inAMove: true) { root, _ in ["op": "props", "id": root.id, "set": ["id": "renamed"]] }
    }

    /// Applies a batch that writes the query, `unbind`'s op on the results' root or a sibling of it, and the removal of
    /// the result that holds the focus, and awaits the focus's return to the search control. `inAMove`: a move of the
    /// split holds that batch's projection, and a batch that writes a label follows before the move's pass.
    private func unbindResultsAsTheirFocusedResultGoes(inAMove: Bool = false,
                                                       _ unbind: (_ root: NodeView, _ sibling: NodeView) -> [String: Any]) throws {
        let fixture = try boot()
        try fixture.openQuery("Fuji")
        try fixture.navigate("/alternate")
        let results = try XCTUnwrap(fixture.search.results), root = try fixture.node("other-results")
        let focus = try fixture.node("other-result"), heard = try fixture.node("other-heard"), sibling = try fixture.node("results")
        XCTAssertTrue(results.root === root && results.visible, fixture.searchFacts)
        XCTAssertTrue(focus.becomeFirstResponder())
        let focuses = try XCTUnwrap(fixture.count("searchFocuses")), p = fixture.session.presenter
        // A move UIKit made of the split, whose pass on the next turn follows it, holds each projection until then
        if inAMove { fixture.host.splitRest.records.append(.pops([], withDetail: false)) }
        p.apply(wireBatch([
            ["op": "props", "id": try fixture.node("search").id, "set": ["value": "Fuji!"]], unbind(root, sibling),
            ["op": "children", "id": root.id, "ids": [heard.id]], ["op": "destroy", "id": focus.id],
        ]))
        if inAMove {
            XCTAssertTrue(fixture.host.projectionHeld && results.root === root, "the move holds the projection: \(fixture.searchFacts)")
            p.apply(wireBatch([["op": "props", "id": heard.id, "set": ["text": "held"]]]))
        }
        waitFor("focus returns to the search control", facts: { fixture.searchFacts }) { fixture.count("searchFocuses") == focuses + 1 }
        XCTAssertNil(results.root, fixture.searchFacts)
    }

    /// Focus that another control took after a batch found it in the results stays there when the projection a split's
    /// move held binds other results: the results' mark from that batch does not outlast the focus.
    func testResultsBoundInAMoveAfterAnotherControlTookTheFocusLeaveItThere() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents a search only in a window scene") }
        let fixture = try boot(regular: true)
        try fixture.navigate("/book/a")
        try fixture.openQuery("Fuji")
        try fixture.navigate("/alternate")
        let results = try XCTUnwrap(fixture.search.results), root = try fixture.node("other-results"), p = fixture.session.presenter
        XCTAssertTrue(results.root === root && results.visible, fixture.searchFacts)
        XCTAssertTrue(try fixture.node("other-result").becomeFirstResponder())
        let focuses = try XCTUnwrap(fixture.count("searchFocuses"))
        fixture.host.splitRest.records.append(.pops([], withDetail: false))
        p.apply(wireBatch([["op": "props", "id": root.id, "set": ["accessibilityLabel": "Other results"]]]))
        XCTAssertTrue(fixture.host.projectionHeld && results.root === root, "the move holds the projection: \(fixture.searchFacts)")
        let contact = try fixture.node("held-contact")
        XCTAssertTrue(contact.becomeFirstResponder(), "the detail's control takes the focus")
        p.apply(wireBatch([["op": "props", "id": try fixture.node("search").id, "set": ["accessibilityControls": "found"]]]))
        let found = try fixture.node("results")
        waitFor("the move's projection binds the results the search names", facts: { fixture.searchFacts }) {
            results.root === found && !fixture.host.projectionHeld
        }
        fixture.settle("the focus events the projection sent")
        waitForMainQueue("the turn after the projection")
        XCTAssertTrue(contact.isFirstResponder, fixture.searchFacts)
        XCTAssertEqual(fixture.count("searchFocuses"), focuses, "the search control takes no focus")
    }
}
#endif
