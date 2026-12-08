#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

/// LLP 1127 D17 (`navigationSplit="placeholder"`), LLP 1084.000 D3 & D4 (semantic row
/// disclosures hidden in expanded split sidebars), and LLP 1134 (sidebar filter tablist
/// stays out of the search bar's scope bar so rows never overlap).
final class SplitPlaceholderIOSTests: XCTestCase {
    private var window: UIWindow?
    private var session: ExactSession?

    override func tearDown() {
        session?.destroy()
        window?.isHidden = true
        window = nil
        session = nil
        super.tearDown()
    }

    private func boot(in scene: UIWindowScene, size: CGSize = CGSize(width: 951, height: 669),
                      width: UIUserInterfaceSizeClass = .regular) throws -> ExactSession {
        if ExactEnv.authoredChrome { throw XCTSkip("under the agent's chrome the stack is not split") }
        let plan = try fixturePlan("SPLIT_PLACEHOLDER")
        let session = ExactApp.shared.makeSession(label: "split-placeholder-\(UUID().uuidString)")
        self.session = session
        let view = ExactView(session: session), host = UIViewController()
        let window = UIWindow(windowScene: scene)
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

    private func until(_ what: String, _ done: () -> Bool) { waitFor(what, cap: 15, done) }

    private func node(_ session: ExactSession, _ testId: String) throws -> NodeView {
        try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == testId }, testId)
    }

    private func tap(_ session: ExactSession, _ testId: String) throws {
        let target = try node(session, testId)
        XCTAssertNil(Agent(session: session).tap(["id": Int(target.id)])["error"], "tap \(testId)")
    }

    private func splitState(_ session: ExactSession) -> [String: Any]? {
        (Agent(session: session).stateSections()["window"] as? [String: Any])?["split"] as? [String: Any]
    }

    private func move(_ width: UIUserInterfaceSizeClass, size: CGSize) {
        guard let window else { return }
        window.frame = CGRect(origin: .zero, size: size)
        window.traitOverrides.horizontalSizeClass = width
        window.layoutIfNeeded()
    }

    func testPlaceholderShowsExpandedAtRootHidesOnDetailAndCollapse() throws {
        guard let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene else {
            throw missing("scene", "a split view needs a scene window")
        }
        let session = try boot(in: scene, size: CGSize(width: 951, height: 669), width: .regular)
        let nav = session.presenter.navigationHost, agent = Agent(session: session)
        until("expanded split settles at root") {
            nav.split != nil && nav.split?.controller.isCollapsed == false && !agent.nativeInFlight()
        }
        let split = try XCTUnwrap(nav.split)
        let placeholder = try node(session, "placeholder")
        until("placeholder mounts in empty detail column") {
            split.empty.shown && placeholder.window != nil && !placeholder.isHidden && placeholder.bounds.width > 100
        }
        XCTAssertEqual(splitState(session)?["empty"] as? Bool, true)
        XCTAssertEqual(splitState(session)?["placeholder"] as? Int, Int(placeholder.id))

        // A button inside the placeholder is live and opens a detail route, hiding the placeholder.
        try tap(session, "placeholder-choose")
        until("detail opens and placeholder hides") {
            !split.empty.shown && placeholder.isHidden && !agent.nativeInFlight()
                && session.presenter.views.values.contains { $0.props["testId"] == "book-a" }
        }
        XCTAssertEqual(splitState(session)?["empty"] as? Bool, false)
        XCTAssertTrue(splitState(session)?["placeholder"] is NSNull)

        // Going back to root restores the placeholder in the empty detail pane.
        try tap(session, "back-book")
        until("returning to root restores placeholder") {
            split.empty.shown && placeholder.window != nil && !placeholder.isHidden && !agent.nativeInFlight()
        }
        XCTAssertEqual(splitState(session)?["empty"] as? Bool, true)
        XCTAssertEqual(splitState(session)?["placeholder"] as? Int, Int(placeholder.id))

        // Collapsing to compact hides the placeholder and shows the list column (root nav).
        move(.compact, size: CGSize(width: 402, height: 874))
        until("collapse hides placeholder and keeps list on top") {
            split.controller.isCollapsed && !split.empty.shown && placeholder.isHidden && !agent.nativeInFlight()
        }
        XCTAssertFalse(split.nested, "collapsed at root launches/stays on the primary list")

        // Expanding back restores the placeholder.
        move(.regular, size: CGSize(width: 951, height: 669))
        until("re-expanding restores placeholder") {
            !split.controller.isCollapsed && split.empty.shown && !placeholder.isHidden && !agent.nativeInFlight()
        }
    }

    /// UIKit mounts the placeholder out of its route, whose own child it is, which the projection reads for what it
    /// is and nothing below (#3290): a text in the mounted placeholder changes nothing the projection reads, and
    /// hiding the placeholder does.
    func testTheMountedPlaceholderIsReadAsItsRoutesOwnChild() throws {
        guard let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene else {
            throw missing("scene", "a split view needs a scene window")
        }
        let session = try boot(in: scene, size: CGSize(width: 951, height: 669), width: .regular)
        let p = session.presenter, nav = p.navigationHost, agent = Agent(session: session)
        let placeholder = try node(session, "placeholder"), message = try node(session, "placeholder-message")
        until("the placeholder mounts in the empty detail column") {
            nav.split?.empty.shown == true && nav.split?.empty.root === placeholder && !agent.nativeInFlight()
        }
        let projects = { (ops: [[String: Any]]) -> Bool in
            defer { p.listRowDependencies = nil }
            return !p.onlyListRows(wireBatch(ops))
        }
        XCTAssertFalse(projects([["op": "props", "id": message.id, "set": ["text": "Searching"]]]), "a text in the placeholder")
        XCTAssertTrue(projects([["op": "style", "id": placeholder.id, "style": ["display": "none"]]]), "the placeholder")
    }

    func testSemanticDisclosuresHideInSidebarAndReturnOnCollapse() throws {
        guard let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene else {
            throw missing("scene", "a split view needs a scene window")
        }
        let session = try boot(in: scene, size: CGSize(width: 951, height: 669), width: .regular)
        let nav = session.presenter.navigationHost, agent = Agent(session: session)
        until("expanded split settles") {
            nav.split != nil && nav.split?.controller.isCollapsed == false && !agent.nativeInFlight()
        }
        let split = try XCTUnwrap(nav.split)
        let chevA = try node(session, "chev-a")
        let chevB = try node(session, "chev-b")
        let chevAlways = try node(session, "chev-always")
        until("semantic chevrons hide in sidebar while disclosure=always stays visible") {
            chevA.disclosureHidden && chevA.isHidden && chevA.frame.width < 0.5
                && chevB.disclosureHidden && chevB.isHidden
                && !chevAlways.disclosureHidden && !chevAlways.isHidden && chevAlways.frame.width > 0.5
        }

        // Dynamically added row in the sidebar hides its semantic chevron too.
        try tap(session, "add-item")
        until("newly added sidebar row hides its semantic chevron") {
            guard let chevC = session.presenter.views.values.first(where: { $0.props["testId"] == "chev-c" }) else { return false }
            return chevC.disclosureHidden && chevC.isHidden
        }

        // A list inside the detail column keeps its semantic chevron.
        try tap(session, "row-a")
        until("detail list keeps its semantic chevron") {
            guard let detailChev = session.presenter.views.values.first(where: { $0.props["testId"] == "detail-chev" }) else { return false }
            return !detailChev.disclosureHidden && !detailChev.isHidden && detailChev.frame.width > 0.5
        }

        // Collapsing to compact restores the primary list's semantic chevrons.
        try tap(session, "back-book")
        until("back to root") { !agent.nativeInFlight() && split.empty.shown }
        move(.compact, size: CGSize(width: 402, height: 874))
        until("collapse restores semantic chevrons") {
            split.controller.isCollapsed && !chevA.disclosureHidden && !chevA.isHidden && chevA.frame.width > 0.5
                && !chevB.disclosureHidden && !chevB.isHidden
        }
    }

    func testSidebarFilterStaysOutOfScopeBarWithNoRowOverlap() throws {
        guard let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene else {
            throw missing("scene", "a split view needs a scene window")
        }
        let session = try boot(in: scene, size: CGSize(width: 951, height: 669), width: .regular)
        let nav = session.presenter.navigationHost, agent = Agent(session: session)
        until("expanded split settles with search bar") {
            nav.split != nil && nav.split?.controller.isCollapsed == false && !agent.nativeInFlight()
                && (nav.split?.list.topViewController as? RouteController)?.search != nil
        }
        let route = try XCTUnwrap(nav.split?.list.topViewController as? RouteController)
        let search = try XCTUnwrap(route.search)
        let filter = try node(session, "filter")
        let rowA = try node(session, "row-a")
        until("filter stays in page as segmented control with no overlap") {
            !search.controller.searchBar.showsScopeBar && !filter.isHidden
                && session.presenter.segments.projects(filter.id)
                && filter.window != nil && rowA.window != nil
        }
        let win = try XCTUnwrap(window)
        let filterRect = filter.convert(filter.bounds, to: win)
        let rowRect = rowA.convert(rowA.bounds, to: win)
        XCTAssertGreaterThanOrEqual(rowRect.minY, filterRect.maxY - 0.5,
                                    "sidebar filter must not overlap the first row")
    }
}
#endif
