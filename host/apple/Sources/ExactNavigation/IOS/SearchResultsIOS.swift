// @ref LLP 1127.000 D1–D3 — project the list's authored results into UIKit's search viewport.
#if os(iOS) || os(tvOS)
import ExactKit
import UIKit

#if os(iOS)
final class HeaderSearchResults: UIViewController {
    private weak var hostRef: NavigationHost?
    var host: NavigationHost? {
        get { hostRef?.livePresenter != nil ? hostRef : nil }
        set { hostRef = newValue }
    }
    weak var owner: RouteController?
    private(set) weak var root: NodeView?
    private(set) var visible = false
    private(set) var covered: [NodeView] = []
    private let mount = PresentationMount()
    private var focusedBeforeChange = false
    private weak var movingAccessibilityFocus: UIView?

    init(host: NavigationHost, owner: RouteController) {
        self.hostRef = host
        self.owner = owner
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemGroupedBackground
        view.addSubview(mount)
        if let presenter = host?.presenter { mount.relay = MountRelay(presenter, mount: mount) }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        visibilityChanged()
        host?.presenter.owners.publishSearchResults()
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        visibilityChanged()
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        visibilityChanged()
    }

    var exposed: Bool {
        guard let owner, let search = owner.search, let host,
              authoredVisible, let view = viewIfLoaded,
              view.window != nil, !view.bounds.isEmpty else { return false }
        if let split = host.split, parent === split.detail {
            // N1's whenever the split is expanded, the list beside it, over it or hidden (LLP 1127.000 D2)
            guard search.open, split.detail.topViewController === self, split.resultsInDetail, host.modalNavigation == nil,
                  !host.presenter.modalHost.inTransition, host.presenter.dialogs.top == nil else { return false }
        } else {
            // Over the list, they show where the list does
            guard host.splitPrimaryExposed, !search.placesResultsInDetail || host.presenter.dialogs.top == nil,
                  search.controller.isActive, search.controller.showsSearchResultsController else { return false }
        }
        return view.isHitTestVisibleInAncestry()
    }

    private func visibilityChanged() {
        if visible != exposed { host?.scheduleSplitProjection() }
    }

    var coversList: Bool { visible && parent !== host?.split?.detail }

    var block: (root: NodeView, view: UIView, block: CGRect, shown: Bool)? {
        guard let root, let owner else { return nil }
        return (root, mount, mount.bounds.isEmpty ? owner.surface.bounds : mount.bounds, visible)
    }

    /// Whether the results hold the session's focus, or nil where nothing holds it, as when a batch removed the result
    /// that held it.
    private var focusInResults: Bool? {
        guard let presenter = host?.presenter else { return nil }
        let holders = [presenter.focusedNode, presenter.keyboardEditor].compactMap { $0 }
        guard !holders.isEmpty else { return nil }
        guard let root else { return false }
        return holders.contains { $0 === root || $0.isDescendant(of: root) }
    }

    /// Whether the focus goes back to the search control as the results go: they hold it, or nothing holds it and they
    /// did when a batch last read it (`readFocus`).
    private var returnsFocus: Bool { focusInResults ?? focusedBeforeChange }

    /// Marks whether the results hold the focus before a batch a projection follows: the projection can bind other
    /// results or hide them (`bind`, `publishVisibility`), and the batch can resign a result's responder as it applies,
    /// before then. While nothing holds the focus the mark stays, so a projection a transition holds still finds it
    /// after later batches.
    func readFocus() {
        guard visible, root != nil, let inResults = focusInResults else { return }
        focusedBeforeChange = inResults
    }

    /// The results root is physically mounted here and keeps its authored parent for input and inheritance.
    func bind(_ next: NodeView?) {
        guard root !== next, let owner, let host else { return }
        let previous = root
        let restoreFocus = returnsFocus
        focusedBeforeChange = false
        root = next
        if let previous {
            let siblings = host.searchChildIDs(of: owner.node)
            if host.presenter.views[previous.id] === previous, let index = siblings.firstIndex(of: previous.id) {
                let parent = owner.node.container
                let following = siblings.dropFirst(index + 1).compactMap { host.presenter.views[$0] }.first { $0.superview === parent }
                if let following { parent.insertSubview(previous, belowSubview: following) }
                else { parent.addSubview(previous) }
                host.presenter.regrid(previous)
            } else {
                previous.removeFromSuperview()
            }
        }
        if let next {
            loadViewIfNeeded()
            mount.addSubview(next)
            host.presenter.regrid(next)
            refit()
        }
        if restoreFocus { owner.search?.returnAccessibilityFocus() }
    }

    func update(_ search: HeaderSearch) {
        let shown = search.controller.isActive && authoredVisible &&
            (!search.placesResultsInDetail || isInSearchContainer(search))
        if search.controller.showsSearchResultsController != shown { search.controller.showsSearchResultsController = shown }
        if search.placesResultsInDetail, let split = host?.split, split.pairedSearch === search, split.needsResultsProjection {
            host?.scheduleSplitProjection()
        }
        visibilityChanged()
    }

    var authoredVisible: Bool {
        root.map { $0.style["display"]?.string != "none" && $0.style["visibility"]?.string != "hidden" } == true
    }

    func isInSearchContainer(_ search: HeaderSearch) -> Bool {
        guard let container = search.resultsContainer else { return true }
        return parent === container
    }

    var isDetached: Bool { parent == nil && navigationController == nil && viewIfLoaded?.superview == nil }

    /// Takes the view out of a stack's wrapper that no longer holds the controller: UIKit leaves it there when the
    /// stack drops the results off screen, and with no parent left nothing else removes it
    func releaseOrphanedView() {
        guard parent == nil, navigationController == nil, transitionCoordinator == nil,
              let view = viewIfLoaded, view.superview != nil, view.window == nil else { return }
        view.removeFromSuperview()
    }

    func rememberAccessibilityFocus() {
        guard UIAccessibility.isVoiceOverRunning, let view = viewIfLoaded,
              let focused = UIAccessibility.focusedElement(using: .notificationVoiceOver) as? UIView,
              focused.isDescendant(of: view) else { return }
        movingAccessibilityFocus = focused
    }

    func moveIntoSearchContainer(_ search: HeaderSearch) -> Bool {
        guard let container = search.resultsContainer, isDetached, container.transitionCoordinator == nil,
              !container.children.contains(where: { $0 === self }) else { return false }
        container.addChild(self)
        view.frame = container.view.bounds
        view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        container.view.addSubview(view)
        didMove(toParent: container)
        return true
    }

    func leaveSearchContainer(_ search: HeaderSearch) -> Bool {
        guard let container = search.resultsContainer, parent === container else { return true }
        guard transitionCoordinator == nil else { return false }
        rememberAccessibilityFocus()
        willMove(toParent: nil)
        view.removeFromSuperview()
        removeFromParent()
        return true
    }

    func prepareDetailBar() {
        if navigationItem.title == nil {
            navigationItem.title = NSLocalizedString("Search Results", comment: "Back landing for a result opened from split search")
            navigationItem.largeTitleDisplayMode = .never
        }
    }

    /// Publish coverage together with the placed block once UIKit settles.
    func publishVisibility() {
        guard let host, let owner else { return }
        let wasVisible = visible
        visible = exposed
        let inDetail = parent === host.split?.detail
        if !visible {
            covered = root.map { [$0] } ?? []
        } else if !inDetail {
            let header = HeaderShape.bar(of: owner.node)?.header
            covered = host.searchBody(of: owner.node).filter { $0 !== root && $0 !== header }
        } else {
            covered = []
        }
        // The router can still select the detail visit while the results occupy its column.
        if let split = host.split, split.detail.topViewController === self, let retained = split.projectedDetailTop {
            covered.append(retained.node)
        }
        if owner.search?.placesResultsInDetail == true {
            viewIfLoaded?.accessibilityElementsHidden = !visible
            viewIfLoaded?.isUserInteractionEnabled = visible
        }
        if let focused = movingAccessibilityFocus {
            movingAccessibilityFocus = nil
            if visible, focused.window != nil, focused.isDescendant(of: view),
               UIAccessibility.focusedElement(using: .notificationVoiceOver) as? UIView !== focused {
                UIAccessibility.post(notification: .layoutChanged, argument: focused)
            } else if !visible {
                owner.search?.returnAccessibilityFocus()
            }
        }
        if wasVisible && !visible, returnsFocus {
            owner.search?.returnAccessibilityFocus()
        }
        focusedBeforeChange = false
    }

    /// The results lie at their allocation: the kernel's content root clears their ordinary band, and D14's writer
    /// insets their scrollers for the keys and the field (LLP 1123, "Paired search").
    func refit() {
        // A hidden results viewport keeps the allocation that owns its scroll position.
        guard let host, let root, let view = viewIfLoaded, exposed else { return }
        let frame = clippedAtSidebar(view.bounds, in: view)
        if mount.frame != frame { mount.frame = frame }
        if !host.presenter.applying { host.presenter.session?.rasters?.takeReadyPixels(under: root) }
    }

    /// `rect`, in `view`, less what a sidebar UIKit shows over the detail covers of it, which UIKit's safe area leaves
    /// out; a hidden sidebar's view keeps its frame and covers nothing.
    private func clippedAtSidebar(_ rect: CGRect, in view: UIView) -> CGRect {
        guard let split = host?.split, parent === split.detail, split.overlaysDetail, let sidebar = split.list.viewIfLoaded else { return rect }
        let overlap = rect.intersection(view.convert(sidebar.bounds, from: sidebar))
        guard !overlap.isEmpty else { return rect }
        if overlap.minX <= rect.minX { return CGRect(x: overlap.maxX, y: rect.minY, width: rect.maxX - overlap.maxX, height: rect.height) }
        if overlap.maxX >= rect.maxX { return CGRect(x: rect.minX, y: rect.minY, width: overlap.minX - rect.minX, height: rect.height) }
        return rect
    }

    /// The results as a D2 owner (LLP 1123, "Paired search"), while UIKit shows them: their root,
    /// this controller, the view their block lies in, its ordinary bottom band and the eligible search field there,
    /// none for a root whose `keyboardAvoidance` is `none`. Where UIKit adds the search field to the results' bottom
    /// safe area (keys down or up), `searchOccupancy(in:ordinaryBottom:)` reads that band directly.
    /// UIKit's band under the results can hold the keys and a toolbar's search field, so the ordinary bottom band is
    /// the receiving container's, the split's detail column holding the results or else the stack of the route that
    /// searches, projected into their allocation. The view's ordinary band, which D14's writer reads
    /// (`UIView.ordinaryBand`), is set here, and taken away while they hide.
    func sampleAsOwner() -> (root: NodeView, controller: UIViewController, view: UIView, bottom: CGFloat, field: CGRect?)? {
        guard visible, let host, let root, let view = viewIfLoaded, view.window != nil else {
            viewIfLoaded?.ordinaryBand = nil
            return nil
        }
        var bottom = mount.safeAreaInsets.bottom
        let inDetail = host.split.map { parent === $0.detail } == true
        let receiving = (inDetail ? host.split?.detail : owner?.navigationController)?.viewIfLoaded
        if let receiving, receiving.window === view.window {
            let foot = receiving.convert(CGPoint(x: receiving.bounds.minX, y: receiving.bounds.maxY - receiving.safeAreaInsets.bottom), to: mount)
            bottom = max(0, mount.bounds.maxY - foot.y)
        }
        var band = view.safeAreaInsets
        band.bottom = max(0, bottom - (mount.convert(mount.bounds, to: view).maxY - view.bounds.maxY))
        view.ordinaryBand = band
        let occupancy = host.searchOccupancy(in: mount, ordinaryBottom: inDetail ? nil : bottom)
        let bar = occupancy?.bar ?? .null
        return (root, self, mount, bottom, bar.isNull || root.props["keyboardAvoidance"] == "none" ? nil : bar)
    }
}

extension NavigationHost {
    var pairedSearch: HeaderSearch? {
        split?.pairedSearch
    }

    func searchChildIDs(of owner: NodeView) -> [UInt32] {
        if let split, split.searchOwner?.node === owner, let children = split.searchState.children { return children }
        return presenter.flats.children(of: owner.id) ?? mountedChildIDs(of: owner)
    }

    func searchBody(of owner: NodeView) -> [NodeView] {
        searchChildIDs(of: owner).compactMap { presenter.views[$0] }
    }

    /// Find the authored results child before projecting the header or asking for the split rule.
    func candidateSearchResult(in owner: RouteController) -> NodeView? {
        let field = HeaderShape.bar(of: owner.node)?.search
        return searchResult(named: field?.props["accessibilityControls"], in: owner.node)
    }

    func searchResult(named controls: String?, in owner: NodeView) -> NodeView? {
        let ids = (controls ?? "").split { $0.isWhitespace }
        guard ids.count == 1, let name = ids.first else { return nil }
        let matches = presenter.carrying("id").filter {
            $0.props["id"] == String(name) && presenter.logicalAncestry(of: $0).contains { $0 === owner }
        }
        guard matches.count == 1, let root = matches.first,
              searchBody(of: owner).contains(where: { $0 === root }),
              ["view", "scroll", "list"].contains(root.kind), root.props["semanticTag"] != "header",
              root.props["navigationKey"] == nil, root.props["popover"] == nil,
              root.props["navigationSplit"] != "placeholder",
              !["dialog", "alertdialog"].contains(root.props["accessibilityRole"] ?? "") else { return nil }
        return root
    }

    func searchOwns(_ node: NodeView, under parent: NodeView) -> Bool {
        guard let results = pairedSearch?.results else { return false }
        return results.root === node && results.owner?.node === parent
    }
}

extension RouteController {
    func withSearchControllerWrite<T>(_ body: () -> T) -> T {
        writingSearchControllerDepth += 1
        defer {
            writingSearchControllerDepth = max(0, writingSearchControllerDepth - 1)
            if writingSearchControllerDepth == 0, searchControllerKVODepth == 0,
               let stack = deferredSearchHatchStack, let flushHost = deferredSearchHatchHost {
                deferredSearchHatchStack = nil
                deferredSearchHatchHost = nil
                flushHost.flushDeferredSearchHatch(for: self, in: stack)
            }
        }
        return body()
    }

    func detachSearch() {
        guard let search else { return }
        searchEpoch &+= 1
        self.search = nil
        searchControllerAttachPending = false
        search.field = nil
        search.editorBoundsObservation = nil
        search.results?.bind(nil)
        search.close()
        if self.search == nil, navigationItem.searchController === search.controller {
            withSearchControllerWrite {
                if let host {
                    let wasManaged = host.isLiveRoute(self)
                    _ = host.writePriorSafe(
                        navigationItem, \.searchController, to: nil,
                        epoch: { self.searchEpoch },
                        isLive: { [weak host, weak self] in
                            guard let host, let self else { return false }
                            return host.isProjectableRoute(self, wasManaged: wasManaged)
                        },
                        kvoDepth: { self.searchControllerKVODepth },
                        onOverflow: { [weak self, weak controller = search.controller] in
                            guard let self, self.search == nil else { return }
                            self.pendingDetachedSearchController = controller
                        }
                    )
                } else {
                    navigationItem.searchController = nil
                }
            }
        }
    }
}
#endif

extension NavigationHost {
    func mountedChildIDs(of node: NodeView) -> [UInt32] {
        node.container.subviews.compactMap { ($0 as? NodeView)?.id }
    }

    var searchInUseRoute: RouteController? {
        controllers.values.first { c in c.search.map { $0.presenting || $0.editor.isFirstResponder } == true }
    }

    func searchCovered(by stack: [RouteController], pressed: Bool) -> HeaderSearch? {
        guard let route = searchInUseRoute, let search = route.search, let index = stack.firstIndex(of: route) else { return nil }
        if search.paired { return nil }
        if let split, split.settledExpanded {
            return pressed && !stack.elementsEqual(split.shown, by: ===) ? search : nil
        }
        return index < stack.count - 1 ? search : nil
    }

    func settleSearches() {
        for search in controllers.values.compactMap(\.search) { search.settle() }
    }
}
#endif
