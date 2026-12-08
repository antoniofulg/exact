#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

final class NavigationScrollerIOSTests: XCTestCase {
    private var session: ExactSession?
    private var window: UIWindow?

    override func tearDown() {
        window?.endEditing(true)
        session?.destroy()
        session = nil
        window?.isHidden = true
        window = nil
        super.tearDown()
    }

    private func fixture(_ scene: UIWindowScene, plan: String = "NAVIGATION_SCROLLER") throws -> ExactSession {
        let session = ExactApp.shared.makeSession(label: "navigation-scroller")
        self.session = session
        let view = ExactView(session: session), host = UIViewController()
        let window = UIWindow(windowScene: scene)
        window.frame = scene.coordinateSpace.bounds
        window.rootViewController = host
        window.makeKeyAndVisible()
        self.window = window
        view.frame = host.view.bounds
        view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        host.view.addSubview(view)
        XCTAssertNil(session.boot(plan: try fixturePlan(plan), size: view.bounds.size).error)
        view.layoutIfNeeded()
        settle(session)
        return session
    }

    private func settle(_ session: ExactSession) {
        waitFor("navigation settles") {
            session.presenter.navigationHost.activeRoute != nil && !Agent(session: session).nativeInFlight()
        }
    }

    private func node(_ session: ExactSession, _ name: String) throws -> NodeView {
        let route = try XCTUnwrap(session.presenter.navigationHost.activeRoute?.node)
        return try XCTUnwrap(session.presenter.views.values.first {
            $0.props["testId"] == name && $0.isDescendant(of: route)
        }, name)
    }

    private func press(_ session: ExactSession, _ name: String) throws {
        session.presenter.press(try node(session, name).id)
        settle(session)
    }

    func testBottomToolbarFollowsTheLiveRowsOnScreen() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "UIKit places the route toolbar in a window") }
        let session = try fixture(scene, plan: "BOTTOM_TOOLBAR_LIVE"), navigation = session.presenter.navigationHost
        let route = try XCTUnwrap(navigation.activeRoute), nav = try XCTUnwrap(route.navigationController)
        func tap(_ name: String) throws {
            let id = try node(session, name).id
            XCTAssertNil(Agent(session: session).tap(["id": Int(id)])["error"], name)
        }
        XCTAssertNil(navigation.split)
        XCTAssertTrue(try node(session, "load-tools").isHidden)
        let initial = try XCTUnwrap(route.toolbarItems)
        XCTAssertEqual(initial.count, 2)
        XCTAssertNil(initial.first?.action, "a spacer with a button role still makes a flexible space")
        XCTAssertNotNil(initial.last?.frame(in: route.view))
        try tap("load")
        let line = "route \(route.key) has multiple bottom toolbars"
        func notices() -> Int { session.agent(#"{"op":"logs","since":0}"#).components(separatedBy: line).count - 1 }
        for (name, rows) in [("equal", 1), ("unequal", 1), ("filtered", 1), ("unequal", 2)] {
            waitFor("one toolbar item for \(name)") {
                route.toolbarItems?.count == 1 && route.toolbarItems?.first?.accessibilityIdentifier == name
            }
            let item = try XCTUnwrap(route.toolbarItems?.first)
            XCTAssertNotNil(item.frame(in: route.view), "UIKit presents the route's item")
            XCTAssertEqual(route.liftedBottomRows.count, rows)
            XCTAssertEqual(notices(), rows == 2 ? 1 : 0)
            if rows == 2 {
                XCTAssertEqual(route.liftedBottomRows.map { $0.props["testId"] }, ["unequal-tools", "loop-tools"])
                XCTAssertTrue(route.liftedBottomRows.allSatisfy(\.isHidden))
            }
            try tap(name)
        }
        waitFor("only the spacer row is live") { route.liftedBottomRows.first?.props["testId"] == "space-tools" }
        let space = try XCTUnwrap(route.bottomToolbar?.barSpaces.values.first)
        XCTAssertEqual(route.toolbarItems?.count, 1)
        XCTAssertTrue(route.toolbarItems?.first === space)
        XCTAssertFalse(nav.isToolbarHidden)
        XCTAssertEqual(notices(), 1)
        try tap("advance")
        waitFor("removing the final row clears its items") { route.liftedBottomRows.isEmpty && (route.toolbarItems ?? []).isEmpty }
        XCTAssertTrue(nav.isToolbarHidden)
    }

    func testBottomToolbarBelongsToItsRouteAndClearsItsLastRow() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "UIKit places the tab bar and toolbar in a window") }
        let session = try fixture(scene, plan: "BOTTOM_TOOLBAR"), navigation = session.presenter.navigationHost
        let route = try XCTUnwrap(navigation.activeRoute), nav = try XCTUnwrap(route.navigationController)
        let items = try XCTUnwrap(route.toolbarItems)
        XCTAssertFalse(nav.isToolbarHidden)
        XCTAssertEqual(items.count, 3)
        let star = try XCTUnwrap(items.first), add = try XCTUnwrap(items.last)
        XCTAssertEqual(star.accessibilityIdentifier, "favorite")
        XCTAssertEqual(star.accessibilityLabel, "Favorite")
        XCTAssertNotNil(star.image)
        XCTAssertEqual(add.accessibilityIdentifier, "add")
        XCTAssertEqual(add.title, "Add")
        let traits = route.traitCollection
        XCTAssertEqual(try XCTUnwrap(add.tintColor).resolvedColor(with: traits), try XCTUnwrap(route.node.ownAccent).resolvedColor(with: traits))
        for item in [star, add] {
            XCTAssertTrue(UIApplication.shared.sendAction(try XCTUnwrap(item.action), to: item.target, from: item, for: nil))
        }
        let counts = try node(session, "counts")
        waitFor("both toolbar actions reach the route") { counts.drawnContent == "Favorites 1, additions 1" && route.toolbarItems?.last?.isEnabled == false && route.toolbarItems?.first?.menu != nil }
        XCTAssertTrue(try node(session, "tools").isHidden)
        XCTAssertTrue(try XCTUnwrap(route.toolbarItems?.last).accessibilityTraits.contains(.notEnabled))
        let scroll = try XCTUnwrap(try node(session, "content").scrollView)
        let last = try node(session, "row-30")
        scroll.setContentOffset(CGPoint(x: 0, y: max(0, scroll.contentSize.height - scroll.bounds.height + scroll.adjustedContentInset.bottom)), animated: false)
        let starBox = try XCTUnwrap(route.toolbarItems?.first?.frame(in: route.view)), addBox = try XCTUnwrap(route.toolbarItems?.last?.frame(in: route.view))
        if route.traitCollection.userInterfaceIdiom == .pad {
            XCTAssertGreaterThan(min(starBox.midY, addBox.midY), route.view.bounds.midY)
            XCTAssertLessThan(starBox.midX, route.view.bounds.width / 4)
            XCTAssertGreaterThan(addBox.midX, route.view.bounds.width * 3 / 4)
        } else if !nav.navigationBar.traitCollection.placesVerticalBar {
            let tabs = try XCTUnwrap(navigation.tabController?.tabBar)
            let agent = Agent(session: session)
            for item in try XCTUnwrap(tabs.items) {
                let control = try XCTUnwrap(agent.drawnTabControl(item, in: tabs))
                let button = control.convert(control.bounds, to: route.view)
                XCTAssertGreaterThan(button.midX, starBox.maxX)
                XCTAssertLessThan(button.midX, addBox.minX)
                XCTAssertEqual(button.midY, starBox.midY, accuracy: 2)
            }
        }
        let lastBox = last.convert(last.bounds, to: route.view)
        // On the Duo one item can be in the rail beside the list.
        let overList = [starBox, addBox].filter { $0.minX < lastBox.maxX && lastBox.minX < $0.maxX }
        let visibleBottom = try XCTUnwrap(overList.map(\.minY).min())
        let lastBottom = lastBox.maxY
        XCTAssertLessThanOrEqual(lastBottom, visibleBottom + 1)
        XCTAssertEqual(lastBottom, route.view.safeAreaLayoutGuide.layoutFrame.maxY, accuracy: 1, "the last row scrolls to UIKit's safe area")
        scroll.setContentOffset(CGPoint(x: 0, y: -scroll.adjustedContentInset.top), animated: false)
        try press(session, "detail-link")
        XCTAssertNil(nav.topViewController?.toolbarItems)
        XCTAssertTrue(nav.isToolbarHidden)
        nav.popViewController(animated: true)
        settle(session)
        XCTAssertTrue(nav.topViewController === route)
        XCTAssertFalse(nav.isToolbarHidden)
        XCTAssertEqual(route.toolbarItems?.map(\.accessibilityIdentifier), ["favorite", nil, "add"])
        XCTAssertNotNil(route.toolbarItems?.first?.menu)
        XCTAssertEqual(route.toolbarItems?.last?.isEnabled, false)
    }

    func testThreeTabsPlaceAndCoverTheRouteToolbarAsUIKitDoes() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "UIKit places the toolbar and tabs in a window") }
        let size = scene.coordinateSpace.bounds.size
        // Portrait, default text size, iOS 26.5 (23F77). Each stock tab holds a navigation
        // controller. The selected one pushes a route with flexible spaces between the titled items.
        typealias Button = (name: String, x: CGFloat, width: CGFloat, centerHits: Bool)
        let cases: [[Button]], y: CGFloat, height: CGFloat
        let os = ProcessInfo.processInfo.operatingSystemVersion
        let traits = scene.traitCollection
        let measured = (os.majorVersion, os.minorVersion) == (26, 5) && traits.preferredContentSizeCategory == .large
            && traits.layoutDirection == .leftToRight && !UIAccessibility.isBoldTextEnabled
        switch measured ? size : .zero {
        case CGSize(width: 402, height: 874): // iPhone 17
            (y, height) = (803, 38)
            cases = [[("reshape", 33, 89.67, false), ("widget", 290.67, 78.33, false)],
                     [("reshape", 21.33, 89.67, false), ("animate", 127.33, 147.33, false), ("widget", 302.33, 78.33, true)],
                     [("widget", 162, 78.33, false)]]
        case CGSize(width: 440, height: 956): // iPhone 17 Pro Max
            (y, height) = (885, 38)
            cases = [[("reshape", 33, 89.67, true), ("widget", 328.67, 78.33, true)],
                     [("reshape", 33, 89.67, true), ("animate", 146.33, 147.33, false), ("widget", 328.67, 78.33, true)],
                     [("widget", 181, 78.33, false)]]
        case CGSize(width: 820, height: 1180): // iPad (A16)
            (y, height) = (1115, 36)
            cases = [[("reshape", 14, 92, true), ("widget", 725.5, 80.5, true)],
                     [("reshape", 14, 92, true), ("animate", 335.5, 149.5, true), ("widget", 725.5, 80.5, true)],
                     [("widget", 370, 80.5, true)]]
        default: (cases, y, height) = ([], 0, 0)
        }
        let session = try fixture(scene, plan: "BOTTOM_TOOLBAR_TABS")
        let window = try XCTUnwrap(window), agent = Agent(session: session)
        let home = try XCTUnwrap(session.presenter.navigationHost.activeRoute)
        var pressed: [UInt32] = []
        let send = session.presenter.onPress
        session.presenter.onPress = { pressed.append($0); send?($0) }
        let routes = [("open-type", ["reshape", "widget"]), ("open-swift", ["reshape", "animate", "widget"]), ("open-single", ["widget"])]
        for (index, (link, names)) in routes.enumerated() {
            let buttons = cases.isEmpty ? [] : cases[index]
            try press(session, link)
            let route = try XCTUnwrap(session.presenter.navigationHost.activeRoute)
            let items = try XCTUnwrap(route.toolbarItems).filter { $0.action != nil }
            if !buttons.isEmpty {
                waitFor("UIKit places the measured toolbar items") {
                    route.transitionCoordinator == nil && !agent.nativeInFlight()
                        && items.allSatisfy { $0.frame(in: window)?.isEmpty == false && $0.projectedControl(in: window) != nil }
                }
            }
            XCTAssertEqual(items.compactMap(\.accessibilityIdentifier), names)
            for (i, item) in items.enumerated() {
                let name = try XCTUnwrap(item.accessibilityIdentifier), node = try node(session, name)
                guard let control = item.projectedControl(in: window), let frame = item.frame(in: window), !frame.isEmpty else {
                    XCTAssertTrue(buttons.isEmpty, name)
                    XCTAssertNotNil(agent.tap(["id": Int(node.id)])["error"], name)
                    continue
                }
                if !buttons.isEmpty, i < buttons.count {
                    let expected = buttons[i]
                    XCTAssertEqual(name, expected.name)
                    XCTAssertEqual(frame.minX, expected.x, accuracy: 1, name)
                    XCTAssertEqual(frame.minY, y, accuracy: 1, name)
                    XCTAssertEqual(frame.width, expected.width, accuracy: 1, name)
                    XCTAssertEqual(frame.height, height, accuracy: 1, name)
                }
                let box = try XCTUnwrap(agent.drawnBarBoxes()[node.id], "layout must include an item that the tab bar covers")
                let measured = box.view.convert(box.region, to: window)
                XCTAssertEqual(measured.midX, frame.midX, accuracy: 1)
                XCTAssertEqual(measured.midY, frame.midY, accuracy: 1)
                node.handlers.formUnion(["pointerdown", "pointerup"])
                var samples: [PointerSample] = []
                session.presenter.onPointer = { _, _, sample in samples.append(sample) }
                func checkTap(at offset: [Double]? = nil, stockHits: Bool? = nil, file: StaticString = #filePath, line: UInt = #line) {
                    let at = offset ?? [Double(frame.width / 2), Double(frame.height / 2)]
                    let point = CGPoint(x: frame.minX + at[0], y: frame.minY + at[1])
                    let hit = window.hitTest(point, with: nil)
                    let hits = hit === control || hit?.isDescendant(of: control) == true
                    if let stockHits { XCTAssertEqual(hits, stockHits, name, file: file, line: line) }
                    pressed.removeAll()
                    samples.removeAll()
                    var request: [String: Any] = ["id": Int(node.id)]
                    request["at"] = offset
                    let error = agent.tap(request)["error"] as? String
                    if hits { XCTAssertNil(error, name, file: file, line: line) }
                    else {
                        let reason = offset != nil ? "covers the requested point" : "covers its middle"
                        XCTAssertTrue(error?.contains(reason) == true, "\(name): \(String(describing: error))", file: file, line: line)
                    }
                    XCTAssertEqual(pressed, hits ? [node.id] : [], file: file, line: line)
                    XCTAssertEqual(samples.count, hits ? 2 : 0, file: file, line: line)
                    let client = session.presenter.client(point)
                    for sample in samples {
                        XCTAssertEqual(sample.clientX, client.x, accuracy: 1, file: file, line: line)
                        XCTAssertEqual(sample.clientY, client.y, accuracy: 1, file: file, line: line)
                    }
                }
                checkTap(stockHits: i < buttons.count ? buttons[i].centerHits : nil)
                let left = name == "reshape"
                let width = Double(frame.width), middle = Double(frame.height / 2)
                let flank = names.count > 1 && name != "animate"
                checkTap(at: [left ? 8 : width - 8, middle], stockHits: !buttons.isEmpty && flank ? true : nil)
                checkTap(at: [left ? width - 8 : 8, middle], stockHits: !buttons.isEmpty && flank && size.width == 402 ? false : nil)
                session.presenter.onPointer = nil
            }
            route.navigationController?.popViewController(animated: false)
            waitFor("back at the tab root") { session.presenter.navigationHost.activeRoute === home && !agent.nativeInFlight() }
        }
    }

    func testToolbarButtonsJoinTheirAuthoredNodesAndReportAnUnjoinedControl() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "UIKit places the toolbar in a window") }
        guard Presenter.axRuntimeLoaded else { throw missing("accessibility", "UIKit exposes the toolbar buttons through its accessibility runtime") }
        let session = try fixture(scene, plan: "BOTTOM_TOOLBAR_TABS"), agent = Agent(session: session)
        let window = try XCTUnwrap(window)
        try press(session, "open-type")
        let route = try XCTUnwrap(session.presenter.navigationHost.activeRoute)
        let reshape = try node(session, "reshape"), widget = try node(session, "widget")
        let reshapeItem = try XCTUnwrap(route.bottomToolbar?.barItemsMade[reshape.id]?.bar)
        let widgetItem = try XCTUnwrap(route.bottomToolbar?.barItemsMade[widget.id]?.bar)
        waitFor("UIKit shows both toolbar buttons") {
            route.transitionCoordinator == nil && !agent.nativeInFlight()
                && [reshapeItem, widgetItem].allSatisfy { RouteGeometry.shownBar($0.projectedControl(in: window)) != nil }
        }
        let shown = try readAX(agent)
        checkBarButton("Reshape", testId: "reshape", id: reshape.id, in: shown.elements)
        checkBarButton("Widget", testId: "widget", id: widget.id, in: shown.elements)
        XCTAssertTrue(barItemLimits(shown.coverage).isEmpty)

        let control = try XCTUnwrap(reshapeItem.projectedControl(in: window))
        let parent = try XCTUnwrap(control.superview), declared = parent.accessibilityElements
        do {
            // The control's container declares an element of its own in the control's place: the walk never meets the control.
            let stand = UIAccessibilityElement(accessibilityContainer: parent)
            stand.accessibilityLabel = "Reshape"
            stand.accessibilityIdentifier = "reshape"
            stand.accessibilityTraits = .button
            stand.accessibilityFrameInContainerSpace = control.frame
            parent.accessibilityElements = parent.subviews.map { $0 === control ? stand : $0 }
            defer { parent.accessibilityElements = declared }
            let unjoined = try readAX(agent)
            let limits = barItemLimits(unjoined.coverage)
            XCTAssertEqual(limits.count, 1)
            XCTAssertEqual(limits.first?["reason"] as? String, "UIKit shows 1 bar button control the walk could not join to its authored node")
            XCTAssertEqual(unjoined.coverage["complete"] as? Bool, false)
            XCTAssertTrue(unjoined.elements.contains { $0["name"] as? String == "Reshape" })
            XCTAssertFalse(unjoined.elements.contains { $0["id"] as? UInt32 == reshape.id })
            checkBarButton("Widget", testId: "widget", id: widget.id, in: unjoined.elements)

            let scoped = try readAX(agent, target: widget.id)
            XCTAssertEqual(scoped.coverage["complete"] as? Bool, true)
            checkBarButton("Widget", testId: "widget", id: widget.id, in: scoped.elements)
            XCTAssertFalse(scoped.elements.contains { $0["name"] as? String == "Reshape" })

            let scopedUnjoined = try readAX(agent, target: reshape.id)
            XCTAssertEqual(scopedUnjoined.coverage["complete"] as? Bool, false)
            XCTAssertEqual(barItemLimits(scopedUnjoined.coverage).count, 1)
        }
        do {
            // Accessibility hidden above the control: no element is owed.
            let wasHidden = parent.accessibilityElementsHidden
            parent.accessibilityElementsHidden = true
            defer { parent.accessibilityElementsHidden = wasHidden }
            let hidden = try readAX(agent)
            XCTAssertTrue(barItemLimits(hidden.coverage).isEmpty)
            XCTAssertFalse(hidden.elements.contains { $0["id"] as? UInt32 == reshape.id })
        }
        do {
            // A fading bar platter whose ancestor spring overshoots negative or rings below UIKit's 0.01 hit-test
            // cutoff after UIKit stops exposing the departing control owes no `bar-items` coverage limit; note that
            // `CALayer.opacity` is 32-bit `Float`, so assigning `0.01` rounds to `0.0099999998 < 0.01` (where UIKit's
            // own `hitTest(_:with:)` returns nil), while `Float(0.01).nextUp` (`0.0100000007 >= 0.01`) is hit-tested
            // and still owes coverage.
            let wasAlpha = parent.alpha
            let stand = UIAccessibilityElement(accessibilityContainer: parent)
            stand.accessibilityLabel = "Other"
            stand.accessibilityTraits = .button
            stand.accessibilityFrameInContainerSpace = control.frame
            parent.accessibilityElements = parent.subviews.map { $0 === control ? stand : $0 }
            defer { parent.accessibilityElements = declared; parent.alpha = wasAlpha }
            for alpha in [CGFloat(-0.009), CGFloat(0.0005), UIView.hitTestAlphaFloor] {
                parent.alpha = alpha
                let faded = try readAX(agent)
                XCTAssertTrue(barItemLimits(faded.coverage).isEmpty, "alpha \(alpha) (stored \(parent.alpha)) is below UIKit's 0.01 hit-test cutoff")
                XCTAssertFalse(faded.elements.contains { $0["id"] as? UInt32 == reshape.id }, "alpha \(alpha)")
            }
            parent.alpha = CGFloat(Float(UIView.hitTestAlphaFloor).nextUp)
            let boundary = try readAX(agent)
            XCTAssertEqual(barItemLimits(boundary.coverage).count, 1, "smallest CALayer opacity >= 0.01 still owes bar-items coverage")
            XCTAssertFalse(boundary.elements.contains { $0["id"] as? UInt32 == reshape.id })
        }
        checkBarButton("Reshape", testId: "reshape", id: reshape.id, in: try readAX(agent).elements)
    }

    /// A header's button and its heading each join what UIKit shows for them (LLP 1080.002 D5): the button's control,
    /// and the title, large (Library, which UIKit can hang in the scroller the bar follows, beside a title view too) or
    /// inline (Notes). A label that says the title in the scroller's content or in a subtitle view, a title view a
    /// hatch sets, and a title clipped out of sight are not the heading's. A bar, or a scroller the title hangs in, too
    /// crowded to search leaves the heading's coverage incomplete.
    func testNavigationBarButtonAndTitleJoinTheirAuthoredNodes() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "UIKit places the navigation bar in a window") }
        guard Presenter.axRuntimeLoaded else { throw missing("accessibility", "UIKit exposes the navigation bar buttons through its accessibility runtime") }
        let session = try fixture(scene, plan: "HEADER_FAMILY"), agent = Agent(session: session)
        let window = try XCTUnwrap(window)
        @discardableResult func checkTitle(_ words: String, file: StaticString = #filePath, line: UInt = #line) throws -> UInt32 {
            let route = try XCTUnwrap(session.presenter.navigationHost.activeRoute?.node, file: file, line: line)
            let heading = try XCTUnwrap(session.presenter.views.values.first { $0.props["text"] == words && $0.isDescendant(of: route) }, file: file, line: line)
            waitFor("UIKit shows the title \(words)") { session.presenter.navigation.drawnTitles().contains { $0.id == heading.id } }
            let scoped = try readAX(agent, target: heading.id)
            XCTAssertEqual(scoped.coverage["complete"] as? Bool, true, file: file, line: line)
            XCTAssertEqual(scoped.elements.map { [$0["id"] as? UInt32, $0["via"] as? String, $0["name"] as? String] as [AnyHashable?] },
                           [[heading.id, "owner", words]], file: file, line: line)
            return heading.id
        }
        /// The title, while the item's subtitle view in `slot` shows a heading that says the same words.
        func checkTitle(_ words: String, withSubtitleIn slot: ReferenceWritableKeyPath<UINavigationItem, UIView?>,
                        file: StaticString = #filePath, line: UInt = #line) throws {
            let item = try XCTUnwrap(session.presenter.navigationHost.activeRoute?.navigationItem, file: file, line: line)
            let says = UILabel()
            says.text = words
            says.accessibilityTraits = .header
            let subtitle = UIStackView(arrangedSubviews: [UISegmentedControl(items: ["All", "Mine", "Done", "Shared", "Old"]), says])
            subtitle.axis = .vertical
            item[keyPath: slot] = subtitle
            waitFor("UIKit shows the subtitle view") { RouteGeometry.shownBar(says) != nil }
            try checkTitle(words, file: file, line: line)
            item[keyPath: slot] = nil
            waitFor("UIKit takes the subtitle view away") { subtitle.window == nil }
        }
        let library = try XCTUnwrap(session.presenter.navigationHost.activeRoute?.contentScrollView(for: .top))
        let content = UILabel(frame: CGRect(x: 16, y: library.bounds.midY, width: 200, height: 40))
        content.text = "Library"
        content.accessibilityTraits = .header
        library.addSubview(content)
        let heading = try checkTitle("Library")
        content.removeFromSuperview()
        if #available(iOS 26.0, *) { try checkTitle("Library", withSubtitleIn: \.largeSubtitleView) }
        let title = try XCTUnwrap(agent.drawnBarBoxes()[heading]?.view as? UILabel)
        let holder = try XCTUnwrap(title.superview), clips = holder.clipsToBounds
        holder.clipsToBounds = true
        title.transform = CGAffineTransform(translationX: 0, y: holder.bounds.maxY - title.frame.minY + 1)
        XCTAssertTrue(title.convert(title.bounds, to: library).intersects(library.bounds), "out of sight only by its clipping view")
        XCTAssertFalse(session.presenter.navigation.drawnTitles().contains { $0.id == heading })
        holder.clipsToBounds = clips
        title.transform = .identity
        // A title in the bar (an iPhone Duo on iOS 27.2 shows it there) is found before the scroller is read.
        let hung = title.isDescendant(of: library)
        let crowd = (0...TitleLookupLimit.limit).map { _ in UIView() }
        for view in crowd { view.isHidden = true; library.addSubview(view) }
        let crowded = try readAX(agent, target: heading)
        for view in crowd { view.removeFromSuperview() }
        let gaps = (crowded.coverage["excluded"] as? [[String: Any]] ?? []).compactMap { $0["root"] as? String }
        XCTAssertEqual(gaps, hung ? ["bar-title"] : [])
        XCTAssertEqual(crowded.elements.contains { $0["id"] as? UInt32 == heading }, !hung)
        // UIKit can still show the title large beside another title view (a tablist's segments, a hatch's own). An
        // iPhone Duo on iOS 27.2 shows none.
        let libraryItem = try XCTUnwrap(session.presenter.navigationHost.activeRoute?.navigationItem)
        let segments = UISegmentedControl(items: ["All", "Mine"])
        libraryItem.titleView = segments
        waitFor("UIKit mounts the segments") { segments.window != nil && !agent.nativeInFlight() }
        if says("Library", in: window) {
            try checkTitle("Library")
            XCTAssertTrue(agent.drawnBarBoxes()[heading]?.view is UILabel, "layout boxes the large title, not the segments")
        } else {
            XCTAssertFalse(session.presenter.navigation.drawnTitles().contains { $0.id == heading })
        }
        libraryItem.titleView = nil
        try press(session, "open")
        let route = try XCTUnwrap(session.presenter.navigationHost.activeRoute)
        let save = try node(session, "save")
        let item = try XCTUnwrap(route.barItemsMade[save.id]?.bar)
        waitFor("UIKit shows the Save button") {
            route.transitionCoordinator == nil && !agent.nativeInFlight() && RouteGeometry.shownBar(item.projectedControl(in: window)) != nil
        }
        let shown = try readAX(agent)
        checkBarButton("Save", testId: "save", id: save.id, in: shown.elements)
        XCTAssertTrue(barItemLimits(shown.coverage).isEmpty)
        let notes = try checkTitle("Notes")
        let bar = try XCTUnwrap(route.navigationController?.navigationBar)
        // A same-frame copy hidden from accessibility (Liquid Glass draws copies at one frame) must not hide the
        // exposed title from `tree --ax` in either subview order.
        let notesLabel = try XCTUnwrap(agent.drawnBarBoxes()[notes]?.view as? UILabel)
        let hiddenCopy = UIControl(frame: notesLabel.convert(notesLabel.bounds, to: bar))
        hiddenCopy.accessibilityElementsHidden = true
        let copyLabel = UILabel(frame: hiddenCopy.bounds)
        copyLabel.text = "Notes"
        hiddenCopy.addSubview(copyLabel)
        bar.insertSubview(hiddenCopy, at: 0)
        try checkTitle("Notes")
        XCTAssertNotNil(agent.drawnBarBoxes()[notes])
        hiddenCopy.removeFromSuperview()
        bar.addSubview(hiddenCopy)
        try checkTitle("Notes")
        XCTAssertNotNil(agent.drawnBarBoxes()[notes])
        hiddenCopy.removeFromSuperview()
        if #available(iOS 26.0, *) { try checkTitle("Notes", withSubtitleIn: \.subtitleView) }
        // A bar too crowded to search leaves its heading's coverage incomplete.
        let decoration = UIView(frame: bar.bounds)
        for _ in 0...TitleLookupLimit.limit { decoration.addSubview(UIView()) }
        bar.addSubview(decoration)
        let barCrowded = try readAX(agent, target: notes)
        decoration.removeFromSuperview()
        XCTAssertEqual((barCrowded.coverage["excluded"] as? [[String: Any]] ?? []).compactMap { $0["root"] as? String }, ["bar-title"])
        XCTAssertFalse(barCrowded.elements.contains { $0["id"] as? UInt32 == notes })

        let hatch = UIButton(configuration: .plain())
        hatch.configuration?.title = "Filter"
        route.navigationItem.titleView = hatch
        defer { route.navigationItem.titleView = nil }
        waitFor("UIKit shows the hatch's title view") { RouteGeometry.shownBar(hatch) != nil }
        XCTAssertFalse(session.presenter.navigation.drawnTitles().contains { $0.id == notes })
        XCTAssertFalse(try readAX(agent).elements.contains { $0["id"] as? UInt32 == notes })
        // An inline bar carrying a non-Exact `titleView` cannot draw `item.title`, so crowding it reports no gap.
        bar.addSubview(decoration)
        let hatchCrowded = try readAX(agent, target: notes)
        decoration.removeFromSuperview()
        XCTAssertEqual(hatchCrowded.coverage["complete"] as? Bool, true)
        XCTAssertEqual((hatchCrowded.coverage["excluded"] as? [[String: Any]] ?? []).compactMap { $0["root"] as? String }, [])
        XCTAssertFalse(session.presenter.navigation.drawnTitles().contains { $0.id == notes })
    }

    /// LLP 1080.002 D5: a level-1 heading whose plain subtitle says the same words still joins UIKit's title (in the
    /// scroller or in the bar), and a level-1 heading drawn by `HeaderTitleView` joins only that view, never UIKit's
    /// large title beside it.
    func testLargeTitleWithEqualSubtitleAndLevelOneHeaderTitleView() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "UIKit places the navigation bar in a window") }
        guard Presenter.axRuntimeLoaded else { throw missing("accessibility", "UIKit exposes the navigation bar title through its accessibility runtime") }
        func mountRoute(subtitle: String? = nil, headingStyle: [String: Any] = [:], withScroll: Bool = true) throws -> (ExactSession, RouteController, UIWindow) {
            self.session?.destroy()
            window?.isHidden = true
            let session = ExactApp.shared.makeSession(label: "title-edge-\(UUID().uuidString)")
            self.session = session
            let w = UIWindow(windowScene: scene)
            w.frame = scene.coordinateSpace.bounds
            let host = UIViewController()
            w.rootViewController = host
            w.makeKeyAndVisible()
            window = w
            let size = host.view.bounds.size
            _ = session.boot(plan: Data(), size: size)
            let p = session.presenter
            let view = ExactView(session: session)
            view.frame = host.view.bounds
            host.view.addSubview(view)
            var headerKids = [4]
            var ops: [[String: Any]] = [
                ["op": "create", "id": 1, "kind": "view", "props": ["navigationKey": "home", "navigationBack": "back"], "handlers": []],
                ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
                ["op": "create", "id": 2, "kind": "view", "props": ["navigationKey": "home"], "handlers": []],
                ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
                ["op": "create", "id": 3, "kind": "view", "props": ["semanticTag": "header"], "handlers": []],
                ["op": "frame", "id": 3, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": 44.0],
                ["op": "create", "id": 4, "kind": "text", "props": ["text": "Library", "accessibilityRole": "heading", "accessibilityHeadingLevel": "1", "testId": "title"], "style": headingStyle, "handlers": []],
                ["op": "frame", "id": 4, "x": 16.0, "y": 8.0, "w": 200.0, "h": 34.0],
            ]
            if let subtitle {
                ops += [
                    ["op": "create", "id": 5, "kind": "text", "props": ["text": subtitle], "handlers": []],
                    ["op": "frame", "id": 5, "x": 16.0, "y": 42.0, "w": 200.0, "h": 16.0],
                ]
                headerKids.append(5)
            }
            var routeKids = [3]
            if withScroll {
                ops += [
                    ["op": "create", "id": 6, "kind": "view", "style": ["overflow_y": "scroll"], "handlers": []],
                    ["op": "frame", "id": 6, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
                    ["op": "create", "id": 7, "kind": "text", "props": ["text": "Body"], "handlers": []],
                    ["op": "frame", "id": 7, "x": 16.0, "y": 0.0, "w": 200.0, "h": 1200.0],
                    ["op": "children", "id": 6, "ids": [7]],
                    ["op": "content", "id": 6, "w": Double(size.width), "h": 1200.0],
                ]
                routeKids.append(6)
            }
            ops += [
                ["op": "children", "id": 3, "ids": headerKids],
                ["op": "children", "id": 2, "ids": routeKids],
                ["op": "children", "id": 1, "ids": [2]],
                ["op": "roots", "ids": [1]],
            ]
            p.apply(wireBatch(ops))
            view.layoutIfNeeded()
            let route = try XCTUnwrap(p.navigationHost.activeRoute)
            if withScroll {
                let sv = try XCTUnwrap(p.views[6]?.scrollView)
                route.setContentScrollView(sv, for: .top)
            }
            waitFor("route mounts in window") { route.viewIfLoaded?.window != nil && RouteGeometry.shownBar(route.navigationController?.navigationBar) != nil }
            route.navigationController?.view.layoutIfNeeded()
            waitForMainQueue()
            return (session, route, w)
        }
        final class CountingLabel: UILabel {
            var reads = 0
            override var text: String? {
                get { reads += 1; return super.text }
                set { super.text = newValue }
            }
        }
        // 1. Equal heading and plain subtitle, with a scroller (large title in scroller) and without (large title in bar).
        for withScroll in [true, false] {
            let (session, route, w) = try mountRoute(subtitle: "Library", withScroll: withScroll)
            let p = session.presenter
            if withScroll { XCTAssertNotNil(route.contentScrollView(for: .top), "withScroll must register a top scroller") }
            if #available(iOS 26.0, *) { XCTAssertEqual(route.navigationItem.subtitle, "Library") }
            waitFor("UIKit renders the large title (scroll=\(withScroll))") { self.says("Library", in: w) }
            XCTAssertTrue(p.navigation.drawnTitles().contains { $0.id == 4 }, "scroll=\(withScroll): large title must join heading")
            let ax = p.axElements(roots: p.accessibilitySurfaces, scope: [4])
            XCTAssertEqual((ax["coverage"] as? [String: Any])?["complete"] as? Bool, true, "scroll=\(withScroll): \(ax)")
            let elements = ax["elements"] as? [[String: Any]] ?? []
            XCTAssertEqual(elements.map { [$0["id"] as? UInt32, $0["via"] as? String, $0["name"] as? String] as [AnyHashable?] },
                           [[UInt32(4), "owner", "Library"]], "scroll=\(withScroll): \(elements)")
            // 1a. 300 same-frame sibling title labels beside a matching large subtitle must read each label's text at most once.
            let titleLabel = try XCTUnwrap(Agent(session: session).drawnBarBoxes()[4]?.view as? UILabel)
            let holder = try XCTUnwrap(titleLabel.superview)
            let bar = try XCTUnwrap(route.navigationController?.navigationBar)
            let inBar = titleLabel.isDescendant(of: bar)
            if #available(iOS 26.0, *), !bar.traitCollection.placesVerticalBar {
                XCTAssertEqual(inBar, !withScroll, "scroll=\(withScroll): iOS 26+ hosts large title in scroller when scrolled, else in bar")
            }
            let copies = (0..<300).map { _ -> CountingLabel in
                let copy = CountingLabel(frame: titleLabel.frame)
                copy.text = "Library"
                copy.accessibilityTraits = .header
                holder.addSubview(copy)
                return copy
            }
            defer { for copy in copies { copy.removeFromSuperview() } }
            for copy in copies { copy.reads = 0 }
            let lookup: Result<[UILabel], TitleLookupLimit>? = inBar
                ? bar.drawnTitleLabels("Library")
                : route.contentScrollView(for: .top).flatMap { bar.drawnLargeTitleLabels("Library", in: $0) }
            let matched = try XCTUnwrap(lookup, "scroll=\(withScroll) inBar=\(inBar)").get()
            let totalReads = copies.reduce(0) { $0 + $1.reads }
            for copy in copies { copy.removeFromSuperview() }
            XCTAssertEqual(matched.count, 301, "scroll=\(withScroll): all 301 same-frame title labels must join without the subtitle")
            XCTAssertLessThanOrEqual(totalReads, TitleLookupLimit.limit, "scroll=\(withScroll): label text reads (\(totalReads)) must stay within one bounded walk")
        }
        // 1b. iOS 26+ largeTitle != title with largeSubtitle == title must join the displayed largeTitle, never the subtitle,
        // in both scroller-hosted and bar-hosted large presentations (and when largeTitle == largeSubtitle).
        if #available(iOS 26.0, *) {
            for withScroll in [true, false] {
                for largeSubtitle in ["Library", "All books"] {
                    let (session, route, w) = try mountRoute(withScroll: withScroll)
                    let p = session.presenter
                    route.navigationItem.largeTitle = "All books"
                    route.navigationItem.largeSubtitle = largeSubtitle
                    route.navigationController?.view.layoutIfNeeded()
                    waitForMainQueue()
                    waitFor("UIKit renders largeTitle and largeSubtitle=\(largeSubtitle) (scroll=\(withScroll))") {
                        self.says("All books", in: w) && self.says(largeSubtitle, in: w)
                    }
                    let drawn = try XCTUnwrap(Agent(session: session).drawnBarBoxes()[4]?.view as? UILabel, "scroll=\(withScroll) sub=\(largeSubtitle)")
                    XCTAssertEqual(drawn.text, "All books", "scroll=\(withScroll) sub=\(largeSubtitle): must match effective largeTitle, not largeSubtitle")
                    let ax = p.axElements(roots: p.accessibilitySurfaces, scope: [4])
                    XCTAssertEqual((ax["coverage"] as? [String: Any])?["complete"] as? Bool, true, "scroll=\(withScroll) sub=\(largeSubtitle): \(ax)")
                    let elements = ax["elements"] as? [[String: Any]] ?? []
                    XCTAssertEqual(elements.map { [$0["id"] as? UInt32, $0["via"] as? String, $0["name"] as? String] as [AnyHashable?] },
                                   [[UInt32(4), "owner", "All books"]], "scroll=\(withScroll) sub=\(largeSubtitle): \(elements)")
                    if withScroll, largeSubtitle == "Library",
                       !(route.navigationController?.navigationBar.traitCollection.placesVerticalBar ?? false),
                       let scroll = route.contentScrollView(for: .top) {
                        // Scrolling down collapses to the inline bar title ("Library"), not `largeTitle`.
                        scroll.contentOffset.y = 200
                        route.navigationController?.view.layoutIfNeeded()
                        waitForMainQueue()
                        waitFor("UIKit collapses to inline title") {
                            (Agent(session: session).drawnBarBoxes()[4]?.view as? UILabel)?.text == "Library"
                        }
                        let collapsed = p.axElements(roots: p.accessibilitySurfaces, scope: [4])
                        XCTAssertEqual((collapsed["coverage"] as? [String: Any])?["complete"] as? Bool, true, "\(collapsed)")
                        let collapsedElements = collapsed["elements"] as? [[String: Any]] ?? []
                        XCTAssertEqual(collapsedElements.map { [$0["id"] as? UInt32, $0["via"] as? String, $0["name"] as? String] as [AnyHashable?] },
                                       [[UInt32(4), "owner", "Library"]], "\(collapsedElements)")
                    }
                }
            }
            // 1c. A bar-hosted large title with empty `largeTitle` and `largeSubtitle == title` must not join the subtitle.
            let (blankSession, blankRoute, blankWindow) = try mountRoute(subtitle: "Library", withScroll: false)
            let blankPresenter = blankSession.presenter
            let blankBar = try XCTUnwrap(blankRoute.navigationController?.navigationBar)
            if !blankBar.traitCollection.placesVerticalBar {
                blankRoute.navigationItem.largeTitle = ""
                blankRoute.navigationItem.largeSubtitle = "Library"
                blankRoute.navigationController?.view.layoutIfNeeded()
                waitForMainQueue()
                waitFor("UIKit renders bar-hosted largeSubtitle with blank largeTitle") {
                    self.says("Library", in: blankWindow) && self.says(" ", in: blankWindow)
                }
                var hasHeaderSubtitle = false
                var visited = 0
                var pending: [UIView] = [blankBar]
                while let view = pending.popLast(), visited < TitleLookupLimit.limit {
                    visited += 1
                    guard !view.isHidden, view.alpha > 0.01 else { continue }
                    if let label = view as? UILabel, label.text == "Library", label.accessibilityTraits.contains(.header) {
                        hasHeaderSubtitle = true
                        break
                    }
                    pending += view.subviews
                }
                XCTAssertTrue(hasHeaderSubtitle, "precondition: bar must expose a visible .header largeSubtitle label saying Library")
                XCTAssertNil(blankBar.drawnTitleLabels("Library"), "blank largeTitle must not match largeSubtitle in bar")
                XCTAssertNil(Agent(session: blankSession).drawnBarBoxes()[4], "heading must get no box from largeSubtitle when largeTitle is empty")
                let blankAX = blankPresenter.axElements(roots: blankPresenter.accessibilitySurfaces, scope: [4])
                XCTAssertEqual((blankAX["coverage"] as? [String: Any])?["complete"] as? Bool, true, "\(blankAX)")
                let blankElements = blankAX["elements"] as? [[String: Any]] ?? []
                XCTAssertTrue(blankElements.isEmpty, "largeSubtitle must not join the heading when largeTitle is empty: \(blankElements)")
            }
        }
        // 2. Non-pressable level-1 HeaderTitleView: joins only HeaderTitleView, never UIKit's large title beside it.
        let (session, route, _) = try mountRoute(headingStyle: ["opacity": 0.99, "written": ["opacity"]], withScroll: true)
        let p = session.presenter
        let titleView = try XCTUnwrap(route.navigationItem.titleView as? HeaderTitleView)
        waitFor("HeaderTitleView shows in the bar") { RouteGeometry.shownBar(titleView) != nil }
        XCTAssertEqual(route.navigationItem.largeTitleDisplayMode, .always)
        let titles = p.navigation.drawnTitles().filter { $0.id == 4 }
        XCTAssertEqual(titles.count, 1, "must not join both HeaderTitleView and UIKit's large title")
        let ax = p.axElements(roots: p.accessibilitySurfaces, scope: [4])
        XCTAssertEqual((ax["coverage"] as? [String: Any])?["complete"] as? Bool, true, "\(ax)")
        let elements = ax["elements"] as? [[String: Any]] ?? []
        XCTAssertEqual(elements.map { [$0["id"] as? UInt32, $0["via"] as? String, $0["name"] as? String] as [AnyHashable?] },
                       [[UInt32(4), "owner", "Library"]], "\(elements)")
        XCTAssertTrue(Agent(session: session).drawnBarBoxes()[4]?.view === titleView)
    }

    /// Whether a label in sight in `window` says `words`, read without the title lookups under test.
    private func says(_ words: String, in window: UIWindow) -> Bool {
        var pending: [UIView] = [window]
        while let view = pending.popLast() {
            guard !view.isHidden, view.alpha > 0.01 else { continue }
            if (view as? UILabel)?.text == words, view.convert(view.bounds, to: window).intersects(window.bounds) { return true }
            pending += view.subviews
        }
        return false
    }

    private func readAX(_ agent: Agent, target: UInt32? = nil) throws -> (elements: [[String: Any]], coverage: [String: Any]) {
        var request: [String: Any] = ["ax": true]
        if let target { request["target"] = target }
        let ax = try XCTUnwrap(agent.accessibilityElementsTree(request)["ax"] as? [String: Any])
        return (try XCTUnwrap(ax["elements"] as? [[String: Any]]), try XCTUnwrap(ax["coverage"] as? [String: Any]))
    }

    private func barItemLimits(_ coverage: [String: Any]) -> [[String: Any]] {
        (coverage["excluded"] as? [[String: Any]] ?? []).filter { $0["root"] as? String == "bar-items" }
    }

    private func checkBarButton(_ name: String, testId: String, id: UInt32, in elements: [[String: Any]],
                                file: StaticString = #filePath, line: UInt = #line) {
        let matches = elements.filter { $0["name"] as? String == name || $0["testId"] as? String == testId }
        XCTAssertEqual(matches.count, 1, name, file: file, line: line)
        let button = matches.first
        XCTAssertEqual(button?["role"] as? String, "button", file: file, line: line)
        XCTAssertEqual(button?["id"] as? UInt32, id, file: file, line: line)
        XCTAssertEqual(button?["name"] as? String, name, file: file, line: line)
        XCTAssertEqual(button?["testId"] as? String, testId, file: file, line: line)
        XCTAssertEqual(button?["via"] as? String, "owner", file: file, line: line)
    }

    func testToolbarPointerDeliveryDoesNotWaitForGlassToFadeIn() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "UIKit draws the toolbar button in its window") }
        let session = try fixture(scene, plan: "BOTTOM_TOOLBAR"), agent = Agent(session: session)
        let button = try node(session, "favorite")
        guard case .success(let place)? = agent.barItem(button) else { return XCTFail("favorite needs a projected button") }
        let glass = try XCTUnwrap(place.bar.superview)
        let alpha = glass.alpha
        glass.alpha = 0
        defer { glass.alpha = alpha }
        var nextTurn = false
        DispatchQueue.main.async { glass.alpha = alpha; nextTurn = true }
        XCTAssertTrue(agent.nativePointer(button, request: ["id": Int(button.id)]))
        XCTAssertFalse(nextTurn, "pointer delivery must stay in the turn that checked the target")
    }

    func testACompletedProjectedTransitionDoesNotMakeContentUpdatesOweNavigation() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "native navigation completion needs a scene") }
        let session = try fixture(scene), p = session.presenter
        try press(session, "open-detail")
        let navigation = p.navigationHost
        let stack = try XCTUnwrap(navigation.navigation), top = try XCTUnwrap(stack.topViewController)
        let before = navigation.syncCalls
        navigation.navigationController(stack, didShow: top, animated: false)
        XCTAssertNil(navigation.restDifference)
        XCTAssertFalse(navigation.syncOwed, "UIKit finished the stack already projected")
        let field = try node(session, "field")
        let batch = wireBatch([["op": "style", "id": Int(field.id), "style": ["opacity": 0.9]]])
        XCTAssertTrue(p.onlyListRows(batch))
        p.apply(batch)
        XCTAssertEqual(navigation.syncCalls, before)
        stack.popViewController(animated: true)
        settle(session)
        XCTAssertEqual(navigation.activeRoute?.node.props["testId"], "route-home", "native Back still reaches the router")
        XCTAssertNil(navigation.restDifference)
    }

    func testTheContainerKeepsItsAuthoredFrameAndScrollsWithItsOuterScroller() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "authored navigation scrolling needs UIKit containment") }
        let session = try fixture(scene)
        let p = session.presenter, owner = try XCTUnwrap(p.navigationHost.primaryOwner)
        let root = try XCTUnwrap(p.navigationHost.container), outer = try XCTUnwrap(root.scroll)
        XCTAssertTrue(owner.view.isDescendant(of: outer), "the authored scroller holds the native container")
        XCTAssertEqual(owner.view.bounds.size, root.bounds.size)
        XCTAssertEqual(owner.view.bounds.width, 320, accuracy: 0.5)
        XCTAssertEqual(owner.view.bounds.height, 620, accuracy: 0.5)
        let before = owner.view.convert(owner.view.bounds, to: window)
        outer.contentOffset.y = 120
        p.navigationHost.fitOwner()
        XCTAssertEqual(owner.view.convert(owner.view.bounds, to: window).minY, before.minY - 120, accuracy: 0.5)
        XCTAssertEqual(owner.view.frame.origin, .zero, "refitting must not pin the container over scrolling content")
        XCTAssertGreaterThan(outer.contentSize.height, outer.bounds.height)
        let route = try XCTUnwrap(p.navigationHost.activeRoute)
        waitFor("the runner receives the scrolled route placement") {
            guard let placed = p.owners.told[route.node.id]?.placement?.rect else { return false }
            let actual = route.view.convert(route.view.bounds, to: root)
            return abs(placed.minY - actual.minY) < 0.5
        }
        outer.contentOffset = .zero
        try press(session, "contain")
        XCTAssertNil(root.scroll)
        XCTAssertTrue(p.navigationHost.primaryOwner === owner)
        XCTAssertTrue(owner.view.isDescendant(of: root))
        XCTAssertEqual(owner.view.convert(owner.view.bounds, to: p.viewport), p.viewport.pageBounds)
        try press(session, "contain")
        let recreated = try XCTUnwrap(root.scroll)
        XCTAssertTrue(owner.view.isDescendant(of: recreated))
        XCTAssertEqual(owner.view.bounds.size, root.bounds.size)
    }

    func testPushPopAndSheetsKeepTheAuthoredContainer() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "authored navigation scrolling needs UIKit containment") }
        let session = try fixture(scene)
        let p = session.presenter, nav = try XCTUnwrap(p.navigationHost.navigation)
        let root = try XCTUnwrap(p.navigationHost.container), outer = try XCTUnwrap(root.scroll)
        XCTAssertTrue(nav.view.isDescendant(of: outer))
        let frame = nav.view.frame
        let home = try XCTUnwrap(nav.topViewController)
        try press(session, "open-detail")
        XCTAssertEqual(nav.viewControllers.count, 2)
        XCTAssertEqual(p.navigationHost.activeRoute?.node.props["testId"], "route-detail")
        nav.popViewController(animated: false)
        settle(session)
        XCTAssertTrue(nav.topViewController === home)
        XCTAssertEqual(p.navigationHost.activeRoute?.node.props["testId"], "route-home")
        try press(session, "open-sheet")
        let sheet = try XCTUnwrap(p.navigationHost.modalNavigation)
        XCTAssertNotNil(sheet.view.window)
        XCTAssertFalse(sheet.view.isDescendant(of: outer), "a presentation escapes authored scrolling")
        XCTAssertEqual(nav.view.frame, frame)
        let close = try XCTUnwrap(session.presenter.views.values.first { $0.props["id"] == "back" })
        p.press(close.id)
        settle(session)
        XCTAssertNil(p.navigationHost.modalNavigation)
        XCTAssertTrue(nav.view.isDescendant(of: outer))
        XCTAssertEqual(nav.view.frame, frame)
    }

    func testASidebarPaintsAndTakesTouchesWhenTheRoutesMoveClearOfIt() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "authored navigation scrolling needs UIKit containment") }
        try sidebarPaintsBesideTheRoutes(try fixture(scene))
    }

    private func sidebarPaintsBesideTheRoutes(_ session: ExactSession) throws {
        let p = session.presenter, owner = try XCTUnwrap(p.navigationHost.primaryOwner)
        let root = try XCTUnwrap(p.navigationHost.container), outer = try XCTUnwrap(root.scroll)
        let sidebar = try XCTUnwrap(p.views.values.first { $0.props["testId"] == "sidebar" })
        let route = try XCTUnwrap(p.navigationHost.activeRoute)
        XCTAssertTrue(sidebar.superview === outer.content && owner.view.superview === outer.content)
        XCTAssertEqual(sidebar.bounds.width, 80, accuracy: 0.5)
        XCTAssertEqual(route.node.convert(route.node.bounds, to: root).minX, 0, accuracy: 0.5)
        XCTAssertEqual(sidebar.navigationPaint, .sibling)
        XCTAssertLessThanOrEqual(sidebar.layer.zPosition, owner.view.layer.zPosition)

        try press(session, "inset")
        XCTAssertEqual(route.node.convert(route.node.bounds, to: root).minX, 80, accuracy: 0.5)
        XCTAssertEqual(sidebar.navigationPaint, .besideRoutes)
        // Set off past the sidebar by its own inset, the route's scroller reaches nothing under the sidebar once the
        // sidebar's clearance grows the container's band to 80 (LLP 1123 D3, D13)
        let content = try XCTUnwrap(p.views.values.first { $0.props["testId"] == "content" && $0.window != nil }?.scrollView)
        waitFor("the sidebar's clearance reaches the routes") { owner.additionalSafeAreaInsets.left >= 80 - 0.5 }
        settle(session)
        XCTAssertGreaterThanOrEqual(content.convert(content.bounds, to: root).minX, 80 - 0.5, "the route's scroller keeps clear of the sidebar")
        XCTAssertGreaterThan(sidebar.layer.zPosition, owner.view.layer.zPosition, "the sidebar paints above the native container")
        let point = sidebar.convert(CGPoint(x: sidebar.bounds.midX, y: sidebar.bounds.midY), to: window)
        let hit = try XCTUnwrap(window?.hitTest(point, with: nil))
        XCTAssertTrue(hit.isDescendant(of: sidebar), "the sidebar takes the touch: \(type(of: hit))")
        let reply = Agent(session: session).tap(["id": Int(sidebar.id)])
        XCTAssertEqual(reply["pressed"] as? Int, Int(sidebar.id), "\(reply)")
        settle(session)
        // The route takes the sidebar's clearance back with its next update
        waitFor("the route lies at the leading edge again") { abs(route.node.convert(route.node.bounds, to: root).minX) < 0.5 }
        XCTAssertEqual(sidebar.navigationPaint, .sibling)
        XCTAssertLessThanOrEqual(sidebar.layer.zPosition, owner.view.layer.zPosition, "overlapping restores the sidebar's authored paint order")
        let covered = try XCTUnwrap(window?.hitTest(point, with: nil))
        XCTAssertFalse(covered.isDescendant(of: sidebar))
    }

    func testSearchAndKeyboardAvoidanceStayInsideTheAuthoredColumn() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "authored navigation scrolling needs UIKit containment") }
        let session = try fixture(scene)
        let p = session.presenter
        try press(session, "open-find")
        let route = try XCTUnwrap(p.navigationHost.activeRoute), nav = try XCTUnwrap(p.navigationHost.navigation)
        let outer = try XCTUnwrap(p.navigationHost.container?.scroll)
        XCTAssertTrue(nav.view.isDescendant(of: outer))
        XCTAssertFalse(nav.isNavigationBarHidden)
        let search = try XCTUnwrap(route.search?.controller)
        search.isActive = true
        let field = search.searchBar.searchTextField
        XCTAssertTrue(field.becomeFirstResponder())
        waitFor("the search keyboard appears") { p.keyboardTop != nil && field.isFirstResponder }
        let column = nav.view.convert(nav.view.bounds, to: window)
        XCTAssertIdentical(try XCTUnwrap(field.window), window)
        // On iPad Pro 13-inch (M5), iPadOS 26.5 scales the focused bar to x=22…358 inside a column at x=24…344.
        var visible = field.convert(field.bounds, to: window)
        for parent in sequence(first: field as UIView, next: \.superview).dropFirst() where parent.clipsToBounds {
            visible = visible.intersection(parent.convert(parent.bounds, to: window))
        }
        let center = field.convert(CGPoint(x: field.bounds.midX, y: field.bounds.midY), to: window)
        XCTAssertTrue(visible.contains(center))
        let layoutCenter = nav.view.convert(center, from: window)
        XCTAssertGreaterThanOrEqual(layoutCenter.x - field.bounds.width / 2, nav.view.bounds.minX - 1)
        XCTAssertLessThanOrEqual(layoutCenter.x + field.bounds.width / 2, nav.view.bounds.maxX + 1)
        XCTAssertLessThanOrEqual(visible.maxY, try XCTUnwrap(p.keyboardTop) + 1)
        XCTAssertGreaterThanOrEqual(visible.minX, column.minX - 1)
        XCTAssertLessThanOrEqual(visible.maxX, column.maxX + 1)
        XCTAssertEqual(nav.view.bounds.width, 320, accuracy: 0.5)
        search.isActive = false
        field.resignFirstResponder()
        waitFor("search stops editing") { !field.isFirstResponder }
        settle(session)
        let editorNode = try node(session, "field"), editor = try XCTUnwrap(editorNode.field)
        XCTAssertTrue(editor.becomeFirstResponder())
        waitFor("the authored editor is revealed above the keys") {
            guard let top = p.keyboardTop else { return false }
            let rect = editor.convert(editor.bounds, to: self.window)
            return editor.isFirstResponder && rect.minY >= 0 && rect.maxY <= top + 1
        }
        XCTAssertTrue(nav.view.isDescendant(of: outer))
        XCTAssertEqual(nav.view.bounds.size, CGSize(width: 320, height: 620))
        editor.resignFirstResponder()
    }
}
#endif
