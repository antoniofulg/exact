#if os(iOS)
import XCTest
@testable import ExactKit
@testable import ExactGroupedLists
import UIKit

/// User-visible behavior of smooth `scrollTop` writes across UIKit bar minimization, large-title
/// collapse, grouped lists, D14 `.never` adjustment, in-flight inset/anchoring changes, dynamic
/// fallback when UIKit does not carry an offset shift, and superseding/same-offset/touch/recycle/
/// Reduce Motion lifecycle paths (`SmoothScrollRetargetIOS.swift`).
final class SmoothScrollRetargetIOSTests: XCTestCase {
    private var window: UIWindow!
    override func tearDown() { window?.isHidden = true; window = nil; super.tearDown() }

    private final class DisplaySampler: NSObject {
        weak var scroll: UIScrollView?
        private let clampedTarget: () -> CGFloat
        var samples: [(offset: CGFloat, css: CGFloat)] = []
        var stoppedShortAt: CGFloat? = nil
        private var link: CADisplayLink?

        init(scroll: UIScrollView, clampedTarget: @escaping () -> CGFloat) {
            self.scroll = scroll
            self.clampedTarget = clampedTarget
            super.init()
            let dl = scroll.window?.screen.displayLink(withTarget: self, selector: #selector(tick))
                ?? CADisplayLink(target: self, selector: #selector(tick))
            dl.add(to: .main, forMode: .common)
            link = dl
        }

        @objc private func tick() {
            guard let sv = scroll, !SafeAreaSteps.isStepping else { return }
            let animating: Bool
            if #available(iOS 17.4, *) { animating = sv.isScrollAnimating } else { animating = false }
            let css = sv.contentOffset.y + sv.adjustedContentInset.top
            if !animating, stoppedShortAt == nil, abs(css - clampedTarget()) > 1.0 {
                stoppedShortAt = css
            }
            let next = (sv.contentOffset.y, css)
            if let last = samples.last,
               abs(last.offset - next.0) < 0.01, abs(last.css - next.1) < 0.01 { return }
            samples.append(next)
        }

        func stop() {
            link?.invalidate()
            link = nil
        }
    }

    /// Minimal `UICollectionViewDelegate` forwarding scroll callbacks to `NodeView` as `GroupedListIOS` does.
    private final class CollectionScrollDelegate: NSObject, UICollectionViewDelegate {
        weak var node: NodeView?
        init(node: NodeView) { self.node = node }
        func scrollViewDidScroll(_ scrollView: UIScrollView) { node?.scrollViewDidScroll(scrollView) }
        func scrollViewWillBeginDragging(_ scrollView: UIScrollView) { node?.scrollViewWillBeginDragging(scrollView) }
        func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate decelerate: Bool) {
            node?.scrollViewDidEndDragging(scrollView, willDecelerate: decelerate)
        }
        func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) { node?.scrollViewDidEndDecelerating(scrollView) }
        func scrollViewDidEndScrollingAnimation(_ scrollView: UIScrollView) { node?.scrollViewDidEndScrollingAnimation(scrollView) }
    }

    /// Samples presented display frames across a smooth `scrollTop` write and asserts one monotonic
    /// UIKit motion that lands at `expected` (defaulting to `target`) with a single `scrollend` at rest.
    private func assertOneMotionSmoothTop(
        _ label: String,
        session: ExactSession,
        node: NodeView,
        scroll: UIScrollView,
        to target: Double,
        expected: Double? = nil,
        clampedAtEnd: Bool = false,
        onMidFlight: (() -> Void)? = nil,
        file: StaticString = #filePath,
        line: UInt = #line
    ) throws {
        guard #available(iOS 17.4, *) else { throw XCTSkip("`isScrollAnimating` tells UIKit's scroll flight") }
        let p = session.presenter
        let agent = Agent(session: session)
        let startOffset = scroll.contentOffset.y
        let startCSS = scroll.contentOffset.y + scroll.adjustedContentInset.top
        let goal = expected ?? target
        let direction: CGFloat = CGFloat(goal) >= startCSS ? 1 : -1

        var scrollEnds = 0
        var scrollEndPositions: [CGFloat] = []
        let prevHandler = p.onScrollend
        p.onScrollend = { id in
            if id == node.id {
                scrollEnds += 1
                scrollEndPositions.append(scroll.contentOffset.y + scroll.adjustedContentInset.top)
            }
            prevHandler?(id)
        }
        defer { p.onScrollend = prevHandler }

        let clampedTarget = { () -> CGFloat in
            if let expected { return CGFloat(expected) }
            let i = scroll.adjustedContentInset
            let minY = -i.top, maxY = max(minY, scroll.contentSize.height + i.bottom - scroll.bounds.height)
            return min(max(CGFloat(target) - i.top, minY), maxY) + i.top
        }

        let sampler = DisplaySampler(scroll: scroll, clampedTarget: clampedTarget)
        defer { sampler.stop() }

        node.applyProps(set: ["scrollTop": String(format: "%.2f", target)], clear: [])
        node.applyPendingScroll()
        XCTAssertTrue(scroll.isScrollAnimating && node.authoredScrollAnimating,
                      "\(label): smooth write starts a UIKit scroll animation", file: file, line: line)

        if let onMidFlight {
            waitFor("\(label): moved in flight") { abs(scroll.contentOffset.y - startOffset) > 20 || !scroll.isScrollAnimating }
            XCTAssertTrue(scroll.isScrollAnimating, "\(label): still animating before mid-flight change", file: file, line: line)
            onMidFlight()
        }

        // Catch any mid-flight stop-and-restart short of the live clamped target both per display frame and in `waitFor`.
        var stoppedShortAt: CGFloat? = nil
        waitFor("\(label): settled at \(goal)") {
            let css = scroll.contentOffset.y + scroll.adjustedContentInset.top
            if !scroll.isScrollAnimating, stoppedShortAt == nil, abs(css - clampedTarget()) > 1.0 { stoppedShortAt = css }
            return !scroll.isScrollAnimating && !scroll.isDecelerating && !node.authoredScrollAnimating
                && !agent.nativeInFlight() && scrollEnds >= 1
        }
        sampler.stop()
        let finalCSS = scroll.contentOffset.y + scroll.adjustedContentInset.top
        let wantCSS = clampedTarget()
        let firstStop = sampler.stoppedShortAt ?? stoppedShortAt
        XCTAssertEqual(finalCSS, wantCSS, accuracy: 0.5, "\(label): landed on target", file: file, line: line)
        XCTAssertNil(firstStop, "\(label): completed in one motion without stopping short (stopped at \(firstStop ?? -1), want \(wantCSS), adjT=\(scroll.adjustedContentInset.top), samples=\(sampler.samples.count))", file: file, line: line)
        XCTAssertEqual(scrollEnds, 1, "\(label): emitted scrollend once at rest", file: file, line: line)
        if let lastEnd = scrollEndPositions.last {
            XCTAssertEqual(lastEnd, wantCSS, accuracy: 0.5, "\(label): scrollend reported settled position", file: file, line: line)
        }
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "\(label): no stale flight after settling", file: file, line: line)
        XCTAssertGreaterThanOrEqual(sampler.samples.count, 2, "\(label): animated across multiple frames", file: file, line: line)

        if clampedAtEnd {
            // When already aimed at `maxOffset`, collapsing the title shrinks `adjustedContentInset.top` without
            // shifting past the bottom; physical `contentOffset.y` (screen position of the content) stays monotonic.
            var previousOffset = startOffset
            for sample in sampler.samples {
                let step = (sample.offset - previousOffset) * direction
                XCTAssertGreaterThanOrEqual(step, -0.5, "\(label): contentOffset.y reversed from \(previousOffset) to \(sample.offset)", file: file, line: line)
                previousOffset = sample.offset
            }
        } else {
            var previousCSS = startCSS
            for sample in sampler.samples {
                let step = (sample.css - previousCSS) * direction
                XCTAssertGreaterThanOrEqual(step, -0.5, "\(label): CSS scrollTop reversed from \(previousCSS) to \(sample.css)", file: file, line: line)
                previousCSS = sample.css
            }
        }
    }

    private func mountNavigationScroller(
        in scene: UIWindowScene,
        label: String,
        contentHeight: Double = 2400,
        claimTerms: Bool = true,
        adjustment: UIScrollView.ContentInsetAdjustmentBehavior = .automatic,
        configure: (UIViewController, UINavigationController) -> Void
    ) throws -> (ExactSession, NodeView, ScrollView, UIViewController, UINavigationController) {
        let session = ExactApp.shared.makeSession(label: label)
        let p = session.presenter
        let vc = UIViewController()
        vc.title = "Library"
        vc.navigationItem.largeTitleDisplayMode = .always
        let nav = UINavigationController(rootViewController: vc)
        nav.navigationBar.prefersLargeTitles = true
        configure(vc, nav)
        window?.isHidden = true
        window = UIWindow(windowScene: scene)
        window.rootViewController = nav
        window.makeKeyAndVisible()
        let size = vc.view.bounds.size
        p.viewport.frame = vc.view.bounds
        p.viewport.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        vc.view.addSubview(p.viewport)
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "scroll", "style": ["overflow_y": "scroll", "scroll_behavior": "smooth"],
             "handlers": ["scrollend"]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
            ["op": "content", "id": 1, "w": Double(size.width), "h": contentHeight]
        ]))
        let node = try XCTUnwrap(p.views[1]), scroll = try XCTUnwrap(node.scroll)
        vc.setContentScrollView(scroll, for: .top)
        nav.view.layoutIfNeeded()
        if claimTerms {
            var rows = ScrollInsetsIOS.Rows()
            rows.adjustment = adjustment
            XCTAssertTrue(ScrollInsetsIOS.write(scroll, in: vc.view, terms: .init(), rows: rows),
                          "\(label): D14 writer claimed the scroller")
        } else {
            scroll.contentInsetAdjustmentBehavior = adjustment
        }
        nav.view.layoutIfNeeded()
        waitFor("\(label): bar insets the scroller") { scroll.adjustedContentInset.top > 20 }
        scroll.contentOffset = CGPoint(x: 0, y: -scroll.adjustedContentInset.top)
        nav.view.layoutIfNeeded()
        waitForMainQueue()
        return (session, node, scroll, vc, nav)
    }

    /// A smooth `scrollTop` write stays UIKit-animated and lands in one monotonic motion with one `scrollend`
    /// across bare large titles (claimed `.automatic`, claimed `.never`, unclaimed, `0 -> 25/140/300`, minimizing
    /// Duo's top bar and collapsing 18 Pro's large title), subtitles, pinned search fields, extra top safe area,
    /// manual scope bars, clamped short lists, and `GroupedCollectionView`.
    func testASmoothScrollTopLandsInOneMotionAcrossBarVariantsAndMinimizesDuoBar() throws {
        guard let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene else {
            throw missing("scene", "the navigation bar is a scene window's")
        }
        if ExactEnv.agentFreezes { throw XCTSkip("frozen agent timing sets a write at once") }
        if DisplayPreferences.reducedMotion { throw XCTSkip("Reduce Motion lands smooth writes at once") }

        // 1. Bare large title (claimed `.automatic`, claimed `.never`, unclaimed): minimizes Duo top bar & collapses 18 Pro large title.
        for (tag, claimTerms, adjustment) in [
            ("claimed-auto", true, UIScrollView.ContentInsetAdjustmentBehavior.automatic),
            ("claimed-never", true, UIScrollView.ContentInsetAdjustmentBehavior.never),
            ("unclaimed", false, UIScrollView.ContentInsetAdjustmentBehavior.automatic),
        ] {
            let (session, node, scroll, _, _) = try mountNavigationScroller(
                in: scene, label: "smooth-\(tag)", claimTerms: claimTerms, adjustment: adjustment
            ) { _, _ in }
            defer { session.destroy() }
            let expanded = scroll.adjustedContentInset.top
            try assertOneMotionSmoothTop("\(tag)-25", session: session, node: node, scroll: scroll, to: 25)
            try assertOneMotionSmoothTop("\(tag)-140", session: session, node: node, scroll: scroll, to: 140)
            XCTAssertLessThan(scroll.adjustedContentInset.top, expanded - 1,
                              "navigation bar minimized or collapsed during UIKit's smooth scroll (\(tag))")
        }

        // 1b. Direct `0 -> 300` across bare minimizing/collapsing bar.
        do {
            let (session, node, scroll, _, _) = try mountNavigationScroller(in: scene, label: "smooth-bare-300") { _, _ in }
            defer { session.destroy() }
            let expanded = scroll.adjustedContentInset.top
            try assertOneMotionSmoothTop("bare-300", session: session, node: node, scroll: scroll, to: 300)
            XCTAssertLessThan(scroll.adjustedContentInset.top, expanded - 1, "navigation bar minimized/collapsed on 0 -> 300")
        }

        // 2. Large title with subtitle / prompt.
        do {
            let (session, node, scroll, _, _) = try mountNavigationScroller(in: scene, label: "smooth-subtitle") { vc, _ in
                if #available(iOS 26, *) {
                    vc.navigationItem.subtitle = "30 books"
                } else {
                    vc.navigationItem.prompt = "30 books"
                }
            }
            defer { session.destroy() }
            try assertOneMotionSmoothTop("subtitle-140", session: session, node: node, scroll: scroll, to: 140)
        }

        // 3. Large title with pinned search field (`hidesSearchBarWhenScrolling = false`).
        do {
            let search = UISearchController(searchResultsController: nil)
            search.obscuresBackgroundDuringPresentation = false
            let (session, node, scroll, _, _) = try mountNavigationScroller(in: scene, label: "smooth-pinned-search") { vc, _ in
                vc.navigationItem.searchController = search
                vc.navigationItem.hidesSearchBarWhenScrolling = false
            }
            defer { session.destroy() }
            try assertOneMotionSmoothTop("pinned-search-140", session: session, node: node, scroll: scroll, to: 140)
        }

        // 4. Large title with extra top safe area (`additionalSafeAreaInsets.top`).
        do {
            let (session, node, scroll, _, _) = try mountNavigationScroller(in: scene, label: "smooth-extra-safe-area") { vc, _ in
                vc.additionalSafeAreaInsets = UIEdgeInsets(top: 30, left: 0, bottom: 0, right: 0)
            }
            defer { session.destroy() }
            try assertOneMotionSmoothTop("extra-safe-140", session: session, node: node, scroll: scroll, to: 140)
        }

        // 5. Large title with manual scope bar.
        do {
            let search = UISearchController(searchResultsController: nil)
            search.obscuresBackgroundDuringPresentation = false
            search.scopeBarActivation = .manual
            search.searchBar.scopeButtonTitles = ["All", "Mine", "Done"]
            search.searchBar.showsScopeBar = true
            let (session, node, scroll, _, _) = try mountNavigationScroller(in: scene, label: "smooth-manual-scope") { vc, _ in
                vc.navigationItem.searchController = search
                vc.navigationItem.hidesSearchBarWhenScrolling = true
            }
            defer { session.destroy() }
            try assertOneMotionSmoothTop("manual-scope-140", session: session, node: node, scroll: scroll, to: 140)
        }

        // 6. Short list clamped at its scrollable end: must not shift past maxOffset as the bar shrinks.
        do {
            let shortHeight = Double(scene.screen.bounds.height + 60)
            let (session, node, scroll, _, _) = try mountNavigationScroller(
                in: scene, label: "smooth-short-clamped", contentHeight: shortHeight
            ) { _, _ in }
            defer { session.destroy() }
            let i0 = scroll.adjustedContentInset
            let maxOff = max(-i0.top, scroll.contentSize.height + i0.bottom - scroll.bounds.height)
            let initialClamped = maxOff + i0.top
            XCTAssertGreaterThan(initialClamped, 30, "short list still has scrollable range")
            try assertOneMotionSmoothTop("short-clamped-300", session: session, node: node, scroll: scroll, to: 300, clampedAtEnd: true)
            let i1 = scroll.adjustedContentInset
            let maxOffEnd = max(-i1.top, scroll.contentSize.height + i1.bottom - scroll.bounds.height)
            XCTAssertLessThanOrEqual(scroll.contentOffset.y, maxOffEnd + 0.5, "short list never shifted past bottom range")
        }

        // 7. GroupedCollectionView (`UICollectionView`) under a collapsing/minimizing bar.
        do {
            let session = ExactApp.shared.makeSession(label: "smooth-grouped-collection")
            defer { session.destroy() }
            let p = session.presenter
            let vc = UIViewController()
            vc.title = "Grouped"
            vc.navigationItem.largeTitleDisplayMode = .always
            let nav = UINavigationController(rootViewController: vc)
            nav.navigationBar.prefersLargeTitles = true
            window?.isHidden = true
            window = UIWindow(windowScene: scene)
            window.rootViewController = nav
            window.makeKeyAndVisible()
            let size = vc.view.bounds.size
            p.viewport.frame = vc.view.bounds
            p.viewport.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            vc.view.addSubview(p.viewport)
            p.apply(wireBatch([
                ["op": "create", "id": 1, "kind": "scroll", "style": ["overflow_y": "scroll", "scroll_behavior": "smooth"],
                 "handlers": ["scrollend"]],
                ["op": "roots", "ids": [1]],
                ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
                ["op": "content", "id": 1, "w": Double(size.width), "h": 2400.0]
            ]))
            let node = try XCTUnwrap(p.views[1])
            let layout = UICollectionViewCompositionalLayout.list(using: UICollectionLayoutListConfiguration(appearance: .insetGrouped))
            let collection = GroupedCollectionView(frame: node.bounds, collectionViewLayout: layout)
            let reg = UICollectionView.CellRegistration<UICollectionViewListCell, Int> { cell, _, item in
                var cfg = cell.defaultContentConfiguration()
                cfg.text = "Row \(item)"
                cell.contentConfiguration = cfg
            }
            let dataSource = UICollectionViewDiffableDataSource<Int, Int>(collectionView: collection) { view, path, item in
                view.dequeueConfiguredReusableCell(using: reg, for: path, item: item)
            }
            let forwardDelegate = CollectionScrollDelegate(node: node)
            collection.delegate = forwardDelegate
            node.addSubview(collection)
            node.mountNativeScrollView(collection)
            var snap = NSDiffableDataSourceSnapshot<Int, Int>()
            snap.appendSections([0])
            snap.appendItems(Array(0..<60))
            dataSource.applySnapshotUsingReloadData(snap)
            vc.setContentScrollView(collection, for: .top)
            nav.view.layoutIfNeeded()
            XCTAssertTrue(ScrollInsetsIOS.write(collection, in: vc.view, terms: .init(), rows: .init()),
                          "grouped-collection: D14 writer claimed the collection")
            nav.view.layoutIfNeeded()
            waitFor("grouped-collection: bar insets the collection") { collection.adjustedContentInset.top > 20 && collection.contentSize.height > 1500 }
            collection.contentOffset = CGPoint(x: 0, y: -collection.adjustedContentInset.top)
            nav.view.layoutIfNeeded()
            waitForMainQueue()
            let expanded = collection.adjustedContentInset.top
            try assertOneMotionSmoothTop("grouped-25", session: session, node: node, scroll: collection, to: 25)
            try assertOneMotionSmoothTop("grouped-300", session: session, node: node, scroll: collection, to: 300)
            XCTAssertLessThan(collection.adjustedContentInset.top, expanded - 1, "grouped collection minimized/collapsed bar")
            withExtendedLifetime((dataSource, forwardDelegate)) {
                node.mountNativeScrollView(nil)
                collection.removeFromSuperview()
            }
        }
    }

    /// On an unfolded iPhone Duo (`180°`, regular width/height), a smooth `scrollTop` write minimizes the
    /// top bar like UIKit's animated scroll and lands on target in one monotonic motion with one `scrollend`.
    func testASmoothScrollTopLandsInOneMotionUnderAnUnfoldedDuoBar() throws {
        guard let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene else {
            throw missing("scene", "the navigation bar is a scene window's")
        }
        let traits = scene.traitCollection
        guard UIDevice.current.userInterfaceIdiom == .phone,
              traits.horizontalSizeClass == .regular,
              traits.verticalSizeClass == .regular else {
            throw missing("hinge", "the scene must be the unfolded display's")
        }
        if ExactEnv.agentFreezes { throw XCTSkip("frozen agent timing sets a write at once") }
        if DisplayPreferences.reducedMotion { throw XCTSkip("Reduce Motion lands smooth writes at once") }
        do {
            let (session, node, scroll, _, _) = try mountNavigationScroller(in: scene, label: "smooth-unfolded-duo") { _, _ in }
            defer { session.destroy() }
            let expanded = scroll.adjustedContentInset.top
            try assertOneMotionSmoothTop("unfolded-25", session: session, node: node, scroll: scroll, to: 25)
            try assertOneMotionSmoothTop("unfolded-140", session: session, node: node, scroll: scroll, to: 140)
            XCTAssertLessThan(scroll.adjustedContentInset.top, expanded - 1, "unfolded Duo top bar minimized during UIKit's smooth scroll")
        }
        do {
            let (session, node, scroll, _, _) = try mountNavigationScroller(in: scene, label: "smooth-unfolded-duo-300") { _, _ in }
            defer { session.destroy() }
            let expanded = scroll.adjustedContentInset.top
            try assertOneMotionSmoothTop("unfolded-300", session: session, node: node, scroll: scroll, to: 300)
            XCTAssertLessThan(scroll.adjustedContentInset.top, expanded - 1, "unfolded Duo top bar minimized on 0 -> 300")
        }
    }

    /// When a D14 band (`ScrollInsetsIOS.write`), controller safe-area inset, or scroll anchor changes mid-flight,
    /// the running UIKit animation stays on its authored target in one monotonic motion with one `scrollend`.
    func testASmoothScrollTopAdaptsInOneMotionToInFlightInsetAndSafeAreaChanges() throws {
        guard let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene else {
            throw missing("scene", "smooth scroll animations run in a scene window")
        }
        if ExactEnv.agentFreezes { throw XCTSkip("frozen agent timing sets a write at once") }
        if DisplayPreferences.reducedMotion { throw XCTSkip("Reduce Motion lands smooth writes at once") }

        // A. Mid-flight top band drop driven through `ScrollInsetsIOS.write`.
        do {
            let session = ExactApp.shared.makeSession(label: "smooth-retarget-d14-in-flight")
            defer { session.destroy() }
            let p = session.presenter
            let root = UIViewController()
            window = UIWindow(windowScene: scene)
            window.rootViewController = root
            window.makeKeyAndVisible()
            let size = root.view.bounds.size
            p.viewport.frame = root.view.bounds
            root.view.addSubview(p.viewport)
            p.apply(wireBatch([
                ["op": "create", "id": 1, "kind": "scroll", "style": ["overflow_y": "scroll", "scroll_behavior": "auto"],
                 "handlers": ["scrollend"]],
                ["op": "roots", "ids": [1]],
                ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
                ["op": "content", "id": 1, "w": Double(size.width), "h": 2400.0]
            ]))
            let node = try XCTUnwrap(p.views[1]), scroll = try XCTUnwrap(node.scroll)
            let band = root.view.safeAreaInsets
            ScrollInsetsIOS.write(scroll, in: root.view, terms: .init(reserved: [band.top + 50, nil, nil, nil]), rows: .init())
            node.applyProps(set: ["scrollTop": "600"], clear: [])
            node.applyPendingScroll()
            waitFor("initial instant scrollend settled") { !Agent(session: session).nativeInFlight() }
            XCTAssertEqual(scroll.contentOffset.y + scroll.adjustedContentInset.top, 600, accuracy: 0.5)
            var smooth = node.style
            smooth["scroll_behavior"] = .string("smooth")
            node.applyStyle(smooth)
            try assertOneMotionSmoothTop("d14-drop-50", session: session, node: node, scroll: scroll, to: 100) {
                ScrollInsetsIOS.write(scroll, in: root.view, terms: .init(), rows: .init())
            }
            XCTAssertEqual(scroll.adjustedContentInset.top, band.top, accuracy: 0.5, "D14 band cleared")
        }

        // B. Mid-flight `additionalSafeAreaInsets.top` drop on a real controller.
        do {
            let session = ExactApp.shared.makeSession(label: "smooth-retarget-safe-area-in-flight")
            defer { session.destroy() }
            let p = session.presenter
            let root = UIViewController()
            root.additionalSafeAreaInsets = UIEdgeInsets(top: 40, left: 0, bottom: 0, right: 0)
            window?.isHidden = true
            window = UIWindow(windowScene: scene)
            window.rootViewController = root
            window.makeKeyAndVisible()
            let size = root.view.bounds.size
            p.viewport.frame = root.view.bounds
            root.view.addSubview(p.viewport)
            p.apply(wireBatch([
                ["op": "create", "id": 1, "kind": "scroll", "style": ["overflow_y": "scroll", "scroll_behavior": "auto"],
                 "handlers": ["scrollend"]],
                ["op": "roots", "ids": [1]],
                ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
                ["op": "content", "id": 1, "w": Double(size.width), "h": 2400.0]
            ]))
            let node = try XCTUnwrap(p.views[1]), scroll = try XCTUnwrap(node.scroll)
            scroll.contentInsetAdjustmentBehavior = .automatic
            root.view.layoutIfNeeded()
            waitFor("extra top safe area applied") { scroll.adjustedContentInset.top >= 40 }
            node.applyProps(set: ["scrollTop": "600"], clear: [])
            node.applyPendingScroll()
            XCTAssertEqual(scroll.contentOffset.y + scroll.adjustedContentInset.top, 600, accuracy: 0.5)
            var smooth = node.style
            smooth["scroll_behavior"] = .string("smooth")
            node.applyStyle(smooth)
            try assertOneMotionSmoothTop("safe-area-drop-40", session: session, node: node, scroll: scroll, to: 100) {
                root.additionalSafeAreaInsets = .zero
                root.view.layoutIfNeeded()
            }
        }

        // C. Mid-flight content growth above the viewport must not let scroll anchoring shift an authored smooth write.
        do {
            let session = ExactApp.shared.makeSession(label: "smooth-retarget-scroll-anchoring")
            defer { session.destroy() }
            let p = session.presenter
            let root = UIViewController()
            window?.isHidden = true
            window = UIWindow(windowScene: scene)
            window.rootViewController = root
            window.makeKeyAndVisible()
            let size = root.view.bounds.size
            p.viewport.frame = root.view.bounds
            root.view.addSubview(p.viewport)
            p.apply(wireBatch([
                ["op": "create", "id": 1, "kind": "scroll", "style": ["overflow_y": "scroll", "scroll_behavior": "auto"],
                 "handlers": ["scrollend"]],
                ["op": "create", "id": 2, "kind": "view", "style": [:]],
                ["op": "create", "id": 3, "kind": "view", "style": [:]],
                ["op": "roots", "ids": [1]],
                ["op": "children", "id": 1, "ids": [2, 3]],
                ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
                ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": 120.0],
                ["op": "frame", "id": 3, "x": 0.0, "y": 120.0, "w": Double(size.width), "h": 1800.0],
                ["op": "content", "id": 1, "w": Double(size.width), "h": 2400.0]
            ]))
            let node = try XCTUnwrap(p.views[1]), scroll = try XCTUnwrap(node.scroll)
            scroll.contentInsetAdjustmentBehavior = .never
            node.applyProps(set: ["scrollTop": "600"], clear: [])
            node.applyPendingScroll()
            waitFor("anchoring initial scroll settled") { !Agent(session: session).nativeInFlight() }
            XCTAssertEqual(scroll.contentOffset.y, 600, accuracy: 0.5)
            var smooth = node.style
            smooth["scroll_behavior"] = .string("smooth")
            node.applyStyle(smooth)
            try assertOneMotionSmoothTop("anchoring-growth-120", session: session, node: node, scroll: scroll, to: 100) {
                p.apply(wireBatch([
                    ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": 240.0],
                    ["op": "frame", "id": 3, "x": 0.0, "y": 240.0, "w": Double(size.width), "h": 1800.0],
                    ["op": "content", "id": 1, "w": Double(size.width), "h": 2520.0]
                ]))
            }
        }
    }

    /// Dynamic adaptation when another OS version or device behaves differently on an offset shift:
    /// (A) shifting stops UIKit's running animation (`!isScrollAnimating`), (B) shifting does not carry the
    /// animation's destination (ends off target), and (C) fallback under a real minimizing/collapsing bar.
    /// In every case, shifting stops for the rest of that scroll and bounded UIKit animations land on target
    /// with a single `scrollend` at rest and zero remaining flights.
    func testFallbackFinishesOnTargetWhenShiftStopsOrDoesNotCarryAnimation() throws {
        guard let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene else {
            throw missing("scene", "smooth scroll animations run in a scene window")
        }
        guard #available(iOS 17.4, *) else { throw XCTSkip("`isScrollAnimating` tells UIKit's scroll flight") }
        if ExactEnv.agentFreezes { throw XCTSkip("frozen agent timing sets a write at once") }
        if DisplayPreferences.reducedMotion { throw XCTSkip("Reduce Motion lands smooth writes at once") }

        // A. Subclass ends UIKit's animation when the workaround shifts `contentOffset` mid-flight.
        // `SmoothScrollRetarget.applyShift` writes inside `UIView.performWithoutAnimation` (`!UIView.areAnimationsEnabled`),
        // whereas UIKit's own scroll animation ticks run with animations enabled, identifying shifts in either direction.
        final class AbortOnShiftScroll: ScrollView {
            var armed = false
            var inAnimatedStart = false
            var animatedStarts = 0
            var abortedShifts = 0
            override func setContentOffset(_ contentOffset: CGPoint, animated: Bool) {
                let was = inAnimatedStart
                inAnimatedStart = animated
                if armed, animated { animatedStarts += 1 }
                defer { inAnimatedStart = was }
                super.setContentOffset(contentOffset, animated: animated)
            }
            override var contentOffset: CGPoint {
                get { super.contentOffset }
                set {
                    if armed, !inAnimatedStart, !SafeAreaSteps.isStepping, !UIView.areAnimationsEnabled, isScrollAnimating {
                        abortedShifts += 1
                        super.setContentOffset(newValue, animated: false)
                        return
                    }
                    super.contentOffset = newValue
                }
            }
        }

        // B. Subclass keeps animating on a shift, but ignores the shift so UIKit ends off target.
        final class IgnoreShiftScroll: ScrollView {
            var armed = false
            var inAnimatedStart = false
            var animatedStarts = 0
            var ignoredShifts = 0
            override func setContentOffset(_ contentOffset: CGPoint, animated: Bool) {
                let was = inAnimatedStart
                inAnimatedStart = animated
                if armed, animated { animatedStarts += 1 }
                defer { inAnimatedStart = was }
                super.setContentOffset(contentOffset, animated: animated)
            }
            override var contentOffset: CGPoint {
                get { super.contentOffset }
                set {
                    if armed, !inAnimatedStart, !SafeAreaSteps.isStepping, !UIView.areAnimationsEnabled, isScrollAnimating {
                        ignoredShifts += 1
                        return
                    }
                    super.contentOffset = newValue
                }
            }
        }

        // Two-stage band drop (+60 -> +30 in animation 1, then +30 -> 0 once fallback animation 2 starts) so
        // `shifts(custom) == 1` genuinely fails if shifting were not disabled for the rest of the scroll.
        func runFallback(
            label: String,
            makeScroll: (CGRect) -> ScrollView,
            arm: (ScrollView) -> Void,
            shifts: (ScrollView) -> Int,
            starts: (ScrollView) -> Int
        ) throws {
            let session = ExactApp.shared.makeSession(label: label)
            defer { session.destroy() }
            let p = session.presenter
            let root = UIViewController()
            window?.isHidden = true
            window = UIWindow(windowScene: scene)
            window.rootViewController = root
            window.makeKeyAndVisible()
            let size = root.view.bounds.size
            p.viewport.frame = root.view.bounds
            root.view.addSubview(p.viewport)
            p.apply(wireBatch([
                ["op": "create", "id": 1, "kind": "scroll", "style": ["overflow_y": "scroll", "scroll_behavior": "auto"],
                 "handlers": ["scrollend"]],
                ["op": "roots", "ids": [1]],
                ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
                ["op": "content", "id": 1, "w": Double(size.width), "h": 2400.0]
            ]))
            let node = try XCTUnwrap(p.views[1])
            let custom = makeScroll(node.bounds)
            custom.contentSize = CGSize(width: size.width, height: 2400)
            custom.delegate = node
            node.addSubview(custom)
            node.mountNativeScrollView(custom)
            let band = root.view.safeAreaInsets
            ScrollInsetsIOS.write(custom, in: root.view, terms: .init(reserved: [band.top + 60, nil, nil, nil]), rows: .init())
            node.applyProps(set: ["scrollTop": "600"], clear: [])
            node.applyPendingScroll()
            XCTAssertEqual(custom.contentOffset.y + custom.adjustedContentInset.top, 600, accuracy: 0.5)

            var scrollEnds = 0
            p.onScrollend = { id in if id == node.id { scrollEnds += 1 } }
            var smooth = node.style
            smooth["scroll_behavior"] = .string("smooth")
            node.applyStyle(smooth)

            let startOff = custom.contentOffset.y
            arm(custom)
            node.applyProps(set: ["scrollTop": "100"], clear: [])
            node.applyPendingScroll()
            XCTAssertTrue(custom.isScrollAnimating, "\(label): UIKit animation began")
            waitFor("\(label): moved in flight") { abs(custom.contentOffset.y - startOff) > 20 || !custom.isScrollAnimating }
            // Drop stage 1 (+60 -> +30) during animation 1 to trigger the fallback.
            ScrollInsetsIOS.write(custom, in: root.view, terms: .init(reserved: [band.top + 30, nil, nil, nil]), rows: .init())
            waitFor("\(label): fallback animation 2 started") { starts(custom) >= 2 }
            // Drop stage 2 (+30 -> 0) during animation 2: shifting must stay disabled (`shifts == 1`),
            // while bounded multi-step `finishCheck` still lands on exact `100`.
            ScrollInsetsIOS.write(custom, in: root.view, terms: .init(), rows: .init())

            let agent = Agent(session: session)
            waitFor("\(label): fallback landed at 100") {
                !custom.isScrollAnimating && !custom.isDecelerating && !node.authoredScrollAnimating
                    && !agent.nativeInFlight() && scrollEnds >= 1
            }
            XCTAssertEqual(shifts(custom), 1, "\(label): stopped shifting after the one fallback trigger")
            XCTAssertGreaterThanOrEqual(starts(custom), 2, "\(label): finished via fallback UIKit animation")
            XCTAssertEqual(custom.contentOffset.y + custom.adjustedContentInset.top, 100, accuracy: 0.5, "\(label): fallback landed on target")
            XCTAssertEqual(scrollEnds, 1, "\(label): emitted scrollend once at rest")
            XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "\(label): no stale flight left")
            node.mountNativeScrollView(nil)
            custom.removeFromSuperview()
        }

        // Fallback under a real minimizing/collapsing navigation bar (Duo 1:1 top-bar minimization & 18 Pro large title).
        func runBarFallback(
            label: String,
            target: Double,
            makeScroll: (CGRect) -> ScrollView,
            arm: (ScrollView) -> Void,
            shifts: (ScrollView) -> Int
        ) throws {
            let session = ExactApp.shared.makeSession(label: label)
            defer { session.destroy() }
            let p = session.presenter
            let vc = UIViewController()
            vc.title = "Library"
            vc.navigationItem.largeTitleDisplayMode = .always
            let nav = UINavigationController(rootViewController: vc)
            nav.navigationBar.prefersLargeTitles = true
            window?.isHidden = true
            window = UIWindow(windowScene: scene)
            window.rootViewController = nav
            window.makeKeyAndVisible()
            let size = vc.view.bounds.size
            p.viewport.frame = vc.view.bounds
            p.viewport.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            vc.view.addSubview(p.viewport)
            p.apply(wireBatch([
                ["op": "create", "id": 1, "kind": "scroll", "style": ["overflow_y": "scroll", "scroll_behavior": "smooth"],
                 "handlers": ["scrollend"]],
                ["op": "roots", "ids": [1]],
                ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
                ["op": "content", "id": 1, "w": Double(size.width), "h": 2400.0]
            ]))
            let node = try XCTUnwrap(p.views[1])
            let custom = makeScroll(node.bounds)
            custom.contentSize = CGSize(width: size.width, height: 2400)
            custom.delegate = node
            node.addSubview(custom)
            node.mountNativeScrollView(custom)
            vc.setContentScrollView(custom, for: .top)
            nav.view.layoutIfNeeded()
            XCTAssertTrue(ScrollInsetsIOS.write(custom, in: vc.view, terms: .init(), rows: .init()),
                          "\(label): D14 writer claimed scroller")
            nav.view.layoutIfNeeded()
            waitFor("\(label): bar insets scroller") { custom.adjustedContentInset.top > 20 }
            custom.contentOffset = CGPoint(x: 0, y: -custom.adjustedContentInset.top)
            nav.view.layoutIfNeeded()
            waitForMainQueue()

            var scrollEnds = 0
            p.onScrollend = { id in if id == node.id { scrollEnds += 1 } }
            arm(custom)
            node.applyProps(set: ["scrollTop": String(format: "%.2f", target)], clear: [])
            node.applyPendingScroll()
            XCTAssertTrue(custom.isScrollAnimating, "\(label): UIKit animation began")
            let agent = Agent(session: session)
            waitFor("\(label): bar fallback landed at \(target)") {
                !custom.isScrollAnimating && !custom.isDecelerating && !node.authoredScrollAnimating
                    && !agent.nativeInFlight() && scrollEnds >= 1
            }
            XCTAssertEqual(custom.contentOffset.y + custom.adjustedContentInset.top, CGFloat(target), accuracy: 0.5,
                           "\(label): bar fallback landed on target")
            XCTAssertEqual(scrollEnds, 1, "\(label): bar fallback emitted scrollend once")
            XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "\(label): no stale flight after bar fallback")
            if target >= 140 {
                XCTAssertGreaterThanOrEqual(shifts(custom), 1, "\(label): shift path was exercised before falling back")
            }
            node.mountNativeScrollView(nil)
            custom.removeFromSuperview()
        }

        try runFallback(
            label: "fallback-abort-on-shift",
            makeScroll: { AbortOnShiftScroll(frame: $0) },
            arm: { ($0 as! AbortOnShiftScroll).armed = true },
            shifts: { ($0 as! AbortOnShiftScroll).abortedShifts },
            starts: { ($0 as! AbortOnShiftScroll).animatedStarts }
        )
        try runFallback(
            label: "fallback-ignore-shift",
            makeScroll: { IgnoreShiftScroll(frame: $0) },
            arm: { ($0 as! IgnoreShiftScroll).armed = true },
            shifts: { ($0 as! IgnoreShiftScroll).ignoredShifts },
            starts: { ($0 as! IgnoreShiftScroll).animatedStarts }
        )
        try runBarFallback(
            label: "bar-fallback-abort-25",
            target: 25,
            makeScroll: { AbortOnShiftScroll(frame: $0) },
            arm: { ($0 as! AbortOnShiftScroll).armed = true },
            shifts: { ($0 as! AbortOnShiftScroll).abortedShifts }
        )
        try runBarFallback(
            label: "bar-fallback-ignore-140",
            target: 140,
            makeScroll: { IgnoreShiftScroll(frame: $0) },
            arm: { ($0 as! IgnoreShiftScroll).armed = true },
            shifts: { ($0 as! IgnoreShiftScroll).ignoredShifts }
        )
    }

    /// Superseding smooth writes preserve `authoredScrollAnimating` and emit `scrollend` once at rest;
    /// same-offset writes, touches, Reduce Motion, and `NodePool` recycle/rebind stop or bypass cleanly
    /// and immediately leave zero tracked flights.
    func testSupersedingWriteSameOffsetTouchRecycleAndReduceMotion() throws {
        guard let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene else {
            throw missing("scene", "smooth scroll animations run in a scene window")
        }
        guard #available(iOS 17.4, *) else { throw XCTSkip("`isScrollAnimating` tells UIKit's scroll flight") }
        if ExactEnv.agentFreezes { throw XCTSkip("frozen agent timing sets a write at once") }
        if DisplayPreferences.reducedMotion { throw XCTSkip("Reduce Motion lands smooth writes at once") }

        let session = ExactApp.shared.makeSession(label: "smooth-retarget-lifecycle")
        defer { session.destroy() }
        let p = session.presenter
        window = UIWindow(windowScene: scene)
        window.makeKeyAndVisible()
        let size = window.bounds.size
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "scroll", "style": ["overflow_y": "scroll", "scroll_behavior": "smooth"],
             "handlers": ["scrollend"]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
            ["op": "content", "id": 1, "w": Double(size.width), "h": 2400.0]
        ]))
        let node = try XCTUnwrap(p.views[1]), scroll = try XCTUnwrap(node.scroll)
        scroll.contentInsetAdjustmentBehavior = .never
        let agent = Agent(session: session)
        let css = { scroll.contentOffset.y + scroll.adjustedContentInset.top }
        let setBehavior = { (value: String) in
            var s = node.style; s["scroll_behavior"] = .string(value); node.applyStyle(s)
        }
        var scrollEnds = 0
        p.onScrollend = { id in if id == node.id { scrollEnds += 1 } }

        // 1. Superseding smooth write does not clear `authoredScrollAnimating` or emit a premature `scrollend`.
        scrollEnds = 0
        node.applyProps(set: ["scrollTop": "600"], clear: [])
        node.applyPendingScroll()
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 1, "smooth write tracks one active flight")
        waitFor("first write moved in flight") { css() > 25 }
        node.applyProps(set: ["scrollTop": "300"], clear: [])
        node.applyPendingScroll()
        XCTAssertTrue(scroll.isScrollAnimating && node.authoredScrollAnimating,
                      "superseding smooth write keeps authored motion active")
        XCTAssertEqual(scrollEnds, 0, "superseding smooth write does not emit premature scrollend")
        waitFor("retargeted write settled at 300") { !scroll.isScrollAnimating && !agent.nativeInFlight() && scrollEnds >= 1 }
        XCTAssertEqual(css(), 300, accuracy: 0.5, "retargeted smooth write landed at 300")
        XCTAssertEqual(scrollEnds, 1, "retargeted smooth write emitted scrollend once at rest")
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "settled smooth write leaves no flight")

        // 2. Smooth write to the current offset during a motion stops it and emits `scrollend` once.
        scrollEnds = 0
        node.applyProps(set: ["scrollTop": "900"], clear: [])
        node.applyPendingScroll()
        waitFor("second write moved in flight") { css() > 340 }
        let midSmooth = css()
        node.applyProps(set: ["scrollTop": String(format: "%.2f", midSmooth)], clear: [])
        node.applyPendingScroll()
        XCTAssertFalse(scroll.isScrollAnimating, "same-offset smooth write stops UIKit's animation")
        XCTAssertFalse(node.authoredScrollAnimating, "same-offset smooth write clears authoredScrollAnimating")
        XCTAssertFalse(agent.nativeInFlight(), "same-offset smooth write clears nativeInFlight")
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "same-offset smooth stop leaves no flight")
        waitForMainQueue()
        XCTAssertEqual(css(), midSmooth, accuracy: 0.5, "port stays at midSmooth after same-offset smooth stop")
        XCTAssertEqual(scrollEnds, 1, "same-offset smooth stop emits scrollend once")

        // 3. Instant write to the current offset during a motion also stops it and emits `scrollend` once.
        scrollEnds = 0
        node.applyProps(set: ["scrollTop": "900"], clear: [])
        node.applyPendingScroll()
        waitFor("third write moved in flight") { css() > midSmooth + 30 }
        let midInstant = css()
        setBehavior("auto")
        node.applyProps(set: ["scrollTop": String(format: "%.2f", midInstant)], clear: [])
        node.applyPendingScroll()
        XCTAssertFalse(scroll.isScrollAnimating || node.authoredScrollAnimating || agent.nativeInFlight(),
                       "same-offset instant write stops running smooth animation")
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "same-offset instant stop leaves no flight")
        waitForMainQueue()
        XCTAssertEqual(css(), midInstant, accuracy: 0.5, "port stays at midInstant after same-offset instant stop")
        XCTAssertEqual(scrollEnds, 1, "same-offset instant stop emits scrollend once")

        // 4. Touch / drag beginning during a motion lets UIKit cancel cleanly and immediately drops the flight.
        setBehavior("smooth")
        node.applyProps(set: ["scrollTop": "1200"], clear: [])
        node.applyPendingScroll()
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 1, "flight tracked before drag")
        waitFor("fourth write moved in flight") { css() > midInstant + 30 }
        let caughtAt = css()
        scroll.setContentOffset(scroll.contentOffset, animated: false)
        node.scrollViewWillBeginDragging(scroll)
        XCTAssertFalse(scroll.isScrollAnimating, "touch stops UIKit animation")
        XCTAssertNil(node.afterScrollAnimation, "drag drops afterScrollAnimation")
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "drag immediately removes flight")
        scroll.contentInset.top = 20
        waitForMainQueue()
        XCTAssertEqual(scroll.contentOffset.y, caughtAt, accuracy: 0.5, "inset change after touch does not shift")
        scroll.contentInset.top = 0

        // 5. Reduce Motion lands smooth `scrollTop` writes immediately without starting an animation.
        let prevPrefs = DisplayPreferences.agent
        DisplayPreferences.agent = (reducedMotion: true, reducedTransparency: false)
        defer { DisplayPreferences.agent = prevPrefs }
        node.applyProps(set: ["scrollTop": "1500"], clear: [])
        node.applyPendingScroll()
        XCTAssertFalse(scroll.isScrollAnimating, "Reduce Motion starts no smooth animation")
        XCTAssertEqual(css(), 1500, accuracy: 0.5, "Reduce Motion lands immediately on target")
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "Reduce Motion tracks no flight")
        DisplayPreferences.agent = prevPrefs

        // 6. Direct `rebind` (without prior `recycleScroll`) drops the flight immediately so a shrinking
        // top inset (`30 -> 0`, which would shift `+30 pt` opposite the upward scroll) does not move the offset.
        scroll.contentInset.top = 30
        scroll.contentOffset = CGPoint(x: 0, y: 1470)
        node.applyProps(set: ["scrollTop": "200"], clear: [])
        node.applyPendingScroll()
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 1, "flight tracked before rebind")
        waitFor("fifth write moved in flight") { scroll.isScrollAnimating && css() < 1470 }
        node.rebind(99)
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "rebind immediately removes flight")
        let beforeDrop = scroll.contentOffset.y
        scroll.contentInset.top = 0
        waitForMainQueue()
        // Assert BEFORE `recycleScroll()` zeroes `contentOffset.y`: a live flight would have shifted `+30 pt`.
        XCTAssertLessThanOrEqual(scroll.contentOffset.y, beforeDrop + 0.5, "rebind did not shift on inset shrink")
        node.recycleScroll()
        XCTAssertFalse(scroll.isScrollAnimating, "recycle stops UIKit animation")
        XCTAssertNil(node.afterScrollAnimation, "recycle clears afterScrollAnimation")
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "recycle leaves no flight")

        // 7. Direct `recycleScroll` (without prior `rebind`) also drops the flight immediately.
        node.applyStyle(["overflow_y": .string("scroll"), "scroll_behavior": .string("smooth")])
        scroll.contentSize = CGSize(width: size.width, height: 2400)
        node.applyProps(set: ["scrollTop": "900"], clear: [])
        node.applyPendingScroll()
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 1, "flight tracked before direct recycle")
        node.recycleScroll()
        XCTAssertFalse(scroll.isScrollAnimating, "direct recycle stops UIKit animation")
        XCTAssertNil(node.afterScrollAnimation, "direct recycle clears afterScrollAnimation")
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "direct recycle immediately removes flight")

        // 8. Smooth write while a finger actively drags lands immediately without starting a UIKit animation.
        final class DraggingScroll: ScrollView {
            var fakeDragging = false
            override var isTracking: Bool { fakeDragging || super.isTracking }
            override var isDragging: Bool { fakeDragging || super.isDragging }
        }
        let dragging = DraggingScroll(frame: node.bounds)
        dragging.contentSize = CGSize(width: size.width, height: 2400)
        dragging.contentInsetAdjustmentBehavior = .never
        dragging.delegate = node
        node.addSubview(dragging)
        node.mountNativeScrollView(dragging)
        dragging.fakeDragging = true
        node.applyProps(set: ["scrollTop": "400"], clear: [])
        node.applyPendingScroll()
        XCTAssertFalse(dragging.isScrollAnimating, "active drag lands smooth write immediately without animating")
        XCTAssertEqual(dragging.contentOffset.y, 400, accuracy: 0.5, "active drag still lands on target")
        XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "active drag tracks no flight")
        dragging.fakeDragging = false
        node.mountNativeScrollView(nil)
        dragging.removeFromSuperview()
    }

    /// Mid-flight unmount (`mountNativeScrollView`), D14-claimed recycle (`recycleScroll`), and unpooled
    /// destroy (`NodeView.forget`) must each drop tracking before releasing insets so no shift runs and
    /// `SmoothScrollRetarget.activeFlightCount` returns immediately to zero.
    func testMidFlightUnmountRecycleAndDestroyLeaveNoFlightOrShift() throws {
        guard let scene = UIApplication.shared.connectedScenes.first as? UIWindowScene else {
            throw missing("scene", "smooth scroll animations run in a scene window")
        }
        guard #available(iOS 17.4, *) else { throw XCTSkip("`isScrollAnimating` tells UIKit's scroll flight") }
        if ExactEnv.agentFreezes { throw XCTSkip("frozen agent timing sets a write at once") }
        if DisplayPreferences.reducedMotion { throw XCTSkip("Reduce Motion lands smooth writes at once") }

        let session = ExactApp.shared.makeSession(label: "smooth-retarget-teardown")
        defer { session.destroy() }
        let p = session.presenter
        window = UIWindow(windowScene: scene)
        window.makeKeyAndVisible()
        let size = window.bounds.size
        p.viewport.frame = window.bounds
        window.addSubview(p.viewport)
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "scroll", "style": ["overflow_y": "scroll", "scroll_behavior": "auto"],
             "handlers": ["scrollend"]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
            ["op": "content", "id": 1, "w": Double(size.width), "h": 2400.0]
        ]))
        let node = try XCTUnwrap(p.views[1]), scroll = try XCTUnwrap(node.scroll)
        let band = window.safeAreaInsets
        let setBehavior = { (target: NodeView, value: String) in
            var s = target.style; s["scroll_behavior"] = .string(value); target.applyStyle(s)
        }

        // 1. Mid-flight unmount of a D14-claimed native scroller: clearing before `ScrollInsetsIOS.release`
        // prevents the inset drop from firing `applyShift` on the outgoing scroller.
        do {
            let mounted = ScrollView(frame: node.bounds)
            mounted.contentSize = CGSize(width: size.width, height: 2400)
            mounted.delegate = node
            node.addSubview(mounted)
            node.mountNativeScrollView(mounted)
            XCTAssertTrue(
                ScrollInsetsIOS.write(mounted, in: window, terms: .init(reserved: [band.top + 60, nil, nil, nil]), rows: .init()),
                "D14 claimed mounted scroller"
            )
            let claimedTop = mounted.adjustedContentInset.top
            XCTAssertGreaterThanOrEqual(claimedTop, band.top + 59.5, "mounted scroller holds reserved top inset")
            setBehavior(node, "auto")
            node.applyProps(set: ["scrollTop": "600"], clear: [])
            node.applyPendingScroll()
            XCTAssertEqual(mounted.contentOffset.y + mounted.adjustedContentInset.top, 600, accuracy: 0.5)
            setBehavior(node, "smooth")
            node.applyProps(set: ["scrollTop": "100"], clear: [])
            node.applyPendingScroll()
            XCTAssertTrue(mounted.isScrollAnimating && node.authoredScrollAnimating, "mounted smooth write began")
            XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 1, "mounted flight tracked")
            waitFor("mounted write moved in flight") {
                mounted.isScrollAnimating && mounted.contentOffset.y + mounted.adjustedContentInset.top < 580
            }
            let beforeUnmount = mounted.contentOffset.y
            var unmountShifts = 0
            let obs = mounted.observe(\.contentOffset, options: [.old, .new]) { _, change in
                if let old = change.oldValue, let new = change.newValue, old != new { unmountShifts += 1 }
            }
            node.mountNativeScrollView(nil)
            obs.invalidate()
            XCTAssertEqual(unmountShifts, 0, "unmount did not shift outgoing scroller during ScrollInsetsIOS.release")
            XCTAssertLessThanOrEqual(mounted.adjustedContentInset.top, claimedTop - 50, "release dropped reserved inset")
            XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "unmount immediately removed flight")
            XCTAssertNil(node.afterScrollAnimation, "unmount cleared afterScrollAnimation")
            XCTAssertFalse(node.authoredScrollAnimating, "unmount cleared authoredScrollAnimating")
            waitForMainQueue()
            XCTAssertLessThanOrEqual(mounted.contentOffset.y, beforeUnmount + 0.5, "no deferred shift after unmount")
            mounted.setContentOffset(mounted.contentOffset, animated: false)
            mounted.removeFromSuperview()
            node.dropCarriedScroll()
        }

        // 2. Mid-flight `recycleScroll` on a D14-claimed scroller: clearing before `ScrollInsetsIOS.release`
        // prevents the inset drop from shifting `contentOffset` or firing `scrollend` before reset.
        do {
            scroll.contentInsetAdjustmentBehavior = .never
            XCTAssertTrue(
                ScrollInsetsIOS.write(scroll, in: window, terms: .init(reserved: [band.top + 60, nil, nil, nil]), rows: .init()),
                "D14 claimed plain scroller"
            )
            let claimedTop = scroll.adjustedContentInset.top
            XCTAssertGreaterThanOrEqual(claimedTop, band.top + 59.5, "plain scroller holds reserved top inset")
            setBehavior(node, "auto")
            node.applyProps(set: ["scrollTop": "600"], clear: [])
            node.applyPendingScroll()
            XCTAssertEqual(scroll.contentOffset.y + scroll.adjustedContentInset.top, 600, accuracy: 0.5)
            var scrollEnds = 0
            p.onScrollend = { id in if id == node.id { scrollEnds += 1 } }
            setBehavior(node, "smooth")
            node.applyProps(set: ["scrollTop": "100"], clear: [])
            node.applyPendingScroll()
            XCTAssertTrue(scroll.isScrollAnimating && node.authoredScrollAnimating, "claimed smooth write began")
            XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 1, "claimed flight tracked")
            waitFor("claimed write moved in flight") {
                scroll.isScrollAnimating && scroll.contentOffset.y + scroll.adjustedContentInset.top < 580
            }
            var recycleShifts = 0
            let obs = scroll.observe(\.contentOffset, options: [.old, .new]) { _, change in
                if let old = change.oldValue, let new = change.newValue, old != new, new != .zero { recycleShifts += 1 }
            }
            node.recycleScroll()
            obs.invalidate()
            XCTAssertEqual(recycleShifts, 0, "recycleScroll did not shift scroller during ScrollInsetsIOS.release")
            XCTAssertLessThanOrEqual(scroll.adjustedContentInset.top, claimedTop - 50, "recycle release dropped reserved inset")
            XCTAssertFalse(scroll.isScrollAnimating, "recycle stopped UIKit animation")
            XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "recycle immediately removed flight")
            XCTAssertNil(node.afterScrollAnimation, "recycle cleared afterScrollAnimation")
            XCTAssertFalse(node.authoredScrollAnimating, "recycle cleared authoredScrollAnimating")
            XCTAssertEqual(scrollEnds, 0, "recycle emitted no scrollend")
            p.onScrollend = nil
        }

        // 3. Mid-flight unpooled destroy (`Presenter` destroy -> `NodeView.forget`): drops the flight
        // immediately instead of leaving a dead entry in `flights`, and causes no shift on later inset changes.
        do {
            p.apply(wireBatch([
                ["op": "create", "id": 2, "kind": "scroll", "style": ["overflow_y": "scroll", "scroll_behavior": "smooth"],
                 "handlers": ["scrollend"]],
                ["op": "roots", "ids": [1, 2]],
                ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": Double(size.width), "h": Double(size.height)],
                ["op": "content", "id": 2, "w": Double(size.width), "h": 2400.0]
            ]))
            let doomedNode = try XCTUnwrap(p.views[2]), doomedScroll = try XCTUnwrap(doomedNode.scroll)
            doomedScroll.contentInsetAdjustmentBehavior = .never
            doomedScroll.contentInset.top = 30
            doomedScroll.contentOffset = CGPoint(x: 0, y: 570)
            doomedNode.applyProps(set: ["scrollTop": "100"], clear: [])
            doomedNode.applyPendingScroll()
            XCTAssertTrue(doomedScroll.isScrollAnimating && doomedNode.authoredScrollAnimating, "unpooled smooth write began")
            XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 1, "unpooled flight tracked")
            waitFor("unpooled write moved in flight") {
                doomedScroll.isScrollAnimating && doomedScroll.contentOffset.y + doomedScroll.adjustedContentInset.top < 580
            }
            p.apply(wireBatch([
                ["op": "roots", "ids": [1]],
                ["op": "destroy", "id": 2]
            ]))
            XCTAssertNil(p.views[2], "unpooled node removed from presenter")
            XCTAssertEqual(SmoothScrollRetarget.activeFlightCount, 0, "NodeView.forget immediately removed flight")
            XCTAssertNil(doomedNode.afterScrollAnimation, "NodeView.forget cleared afterScrollAnimation")
            XCTAssertFalse(doomedNode.authoredScrollAnimating, "NodeView.forget cleared authoredScrollAnimating")
            let beforeDrop = doomedScroll.contentOffset.y
            doomedScroll.contentInset.top = 0
            waitForMainQueue()
            XCTAssertLessThanOrEqual(doomedScroll.contentOffset.y, beforeDrop + 0.5, "inset drop after forget did not shift")
            doomedScroll.setContentOffset(doomedScroll.contentOffset, animated: false)
        }
    }
}
#endif
