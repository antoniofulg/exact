// @ref LLP 1115 D5; LLP 1035.001 D1 — the platform's Back, route hatching,
// prepare-pass snapshot coordination, and navigation bar-item projection on iOS and tvOS:
// how Back goes from the selected route (the authored control, the root's
// `navigate`, or the router's own pop), and the agent's `back`, which takes
// it as a person does, More's Back to its list included (LLP 1075.003 §3.7).
#if os(iOS) || os(tvOS)
import UIKit
import ExactKit

extension NavigationHost {
    func invokeBack(from source: NodeView) {
        guard presenter.session?.view?.window != nil,
              presenter.views[source.id] === source, routeIDSet.contains(source.id),
              source.props["navigationKey"] == selectedKey else { return }
        goBack()
    }

    /// Whether the platform's Back goes from the selected route (LLP 1115 D5).
    var canInvokeBack: Bool { back != nil }

    /// Whether Back goes from `route` once it is on top: a covered route's
    /// bar item shows the Back its own control allows, so a pop does not
    /// bring in the Back of the route it leaves.
    func canInvokeBack(from route: NodeView) -> Bool { back(from: route) != nil }

    /// The agent's `back` from a pushed route (LLP 1116.006 D4): UIKit's
    /// Back button, ending where its pop ends (`goBack`), as tvOS's Menu
    /// does; over a tab's root or a plain tab that More shows, More's Back
    /// to its list (`moreListBack`). nil when the stack in front has nothing
    /// beneath its top (a sheet's own root is the sheet's); "" when it went,
    /// else why not.
    func agentBack() -> String? {
        #if os(iOS)
        if let split, let search = split.pairedSearch, modalNavigation == nil {
            if let inspector = split.inspecting, inspector.key == selectedKey {
                guard back != nil else { return backRefusal }
                split.inspectorClosed()
                return ""
            }
            if split.searchState.primaryForeground && (splitPrimaryExposed || !split.searchState.detailExposed) {
                guard splitPrimaryExposed, search.controller.isActive || search.open else { return "the list has no Back action" }
                search.closeFromAgent()
                return ""
            }
            let nav = split.controller.isCollapsed && split.detail.viewControllers.count == 1 ? split.list : split.detail
            let bar = split.nested ? split.list.navigationBar : split.detail.navigationBar
            guard split.searchState.detailExposed, nav.viewControllers.count > 1, bar.window != nil, !bar.isHidden, bar.alpha > 0.01,
                  (split.detail.topViewController as? RouteController)?.navigationItem.hidesBackButton == false else {
                return "the detail has no visible Back action"
            }
            guard back != nil else { return backRefusal }
            nav.popViewController(animated: !ExactEnv.agentFreezes)
            return ""
        }
        #endif
        if modalNavigation == nil, let search = activeRoute?.search, search.controller.isActive {
            search.controller.isActive = false
            return ""
        }
        if let more = moreListBack {
            more.popViewController(animated: !ExactEnv.agentFreezes)
            return ""
        }
        #if os(iOS)
        // The Back a person has (LLP 1127 D20): none from the detail's first route expanded, where UIKit shows no
        // Back; folded, UIKit's own pop of the detail where that pop only shows the list (D11, D12)
        if modalNavigation == nil, let split {
            if !split.controller.isCollapsed, split.detailRoutes.count <= 1 { return nil }
            if split.controller.isCollapsed, split.nested, split.detailRoutes.count == 1, popOnlyShowsList(split) {
                split.list.popViewController(animated: !ExactEnv.agentFreezes)
                return ""
            }
        }
        #endif
        let depth = modalNavigation == nil ? split?.shown.count : nil
        guard (depth ?? navigation?.viewControllers.count ?? 0) > 1 else { return nil }
        guard back != nil else { return backRefusal }
        // The detail's Back pops the detail's top, and the inspector's route above it with it (LLP 1127 D14)
        if let selected = selectedKey, let to = NavigationRules.beneathPoppedTop(selected: selected, inspecting: inspectorKey, shownKeys: shownKeys) {
            goBack(from: selected, to: to)
        } else {
            goBack()
        }
        return ""
    }

    /// More, while it shows a tab's root or a plain tab over its list with
    /// nothing presented over it (iOS): its Back pops to the list. No router
    /// visit is beneath that root, so `back` has no way there; the pop is
    /// UIKit's own, as More's Back button and its swipe are, and the router
    /// keeps the tab's root.
    var moreListBack: UINavigationController? {
        #if os(iOS)
        guard let more, presentedNavigations.isEmpty, more.viewIfLoaded?.window != nil, more.transitionCoordinator == nil,
              more.viewControllers.count == 2, more.topViewController is PlainTab || more.stackRoutes.count == 1 else { return nil }
        return more
        #else
        return nil
        #endif
    }

    /// The platform's Back, completed: the authored control pressed, else
    /// the root's `navigate` with the location beneath (LLP 1115 D5).
    func goBack() {
        switch back {
        case .press(let id)?: presenter.press(id)
        case .navigate(let location)?:
            guard let root = container, let session = presenter.session else { return }
            session.navigate(location, at: root)
        case .pop?:
            guard let key = selectedRoute?.props["navigationKey"], let session = presenter.session else { return }
            session.hostBack(key)
        case nil: break
        }
    }

    /// A history jump uses navigation; the authored Back control handles the adjacent intent.
    func goBack(from source: String, to destination: String) {
        projectionHeld = true
        guard let session = presenter.session, let root = container,
              let location = session.runtime.visitLocation(destination) else {
            presenter.session?.log("Back history refused: the destination has no router visit; the declared stack is restored")
            return
        }
        if root.handlers.contains("navigate") {
            session.navigate(location, at: root)
            if selectedKey == source { session.log("Back history: the navigation handler has not changed the selected visit; the declared stack is restored") }
        } else {
            session.hostBack(from: source, to: destination)
            if selectedKey != destination { session.log("Back history: the requested destination is not selected; the declared stack is restored") }
        }
    }

    /// How dismissing the sheet of `route` (a swipe down, a tap behind it,
    /// the agent's `back`) goes back: the whole sheet goes, with the routes
    /// pushed inside it (LLP 1008 "Presented routes"). With the sheet's own
    /// route selected it is that route's Back. With routes pushed inside the
    /// sheet it is a history jump to the route beneath the sheet, as a pop of
    /// several routes is (`followPops`). nil when the sheet's route is not in
    /// the stack shown, or when Back from the selected route is refused (its
    /// `navigationBack` control is disabled or has no `press`).
    func sheetBack(from route: NodeView) -> (() -> Void)? {
        guard let key = route.props["navigationKey"], let at = shownKeys.firstIndex(of: key), at > 0,
              let top = selectedKey, shownKeys.last == top, back != nil else { return nil }
        if top == key {
            return { [weak self, weak presenter = livePresenter] in
                guard let self, presenter != nil else { return }
                invokeBack(from: route)
            }
        }
        let beneath = shownKeys[at - 1]
        return { [weak self, weak presenter = livePresenter] in
            guard let self, presenter != nil else { return }
            goBack(from: top, to: beneath)
        }
    }

    /// The `id` the root's `navigationBack` names, or `nil` when unnamed.
    var backName: String? { NavigationBack.name(container?.props["navigationBack"]) }

    /// D1: resolved at use, by HTML id, among live enabled press controls —
    /// never captured at a gesture's start (`NavigationBack.control`).
    private func backControl(in route: NodeView) -> NodeView? {
        let routes = routeIDs.compactMap { presenter.views[$0] }
        return NavigationBack.control(named: backName, among: presenter.carrying("id"),
                                           id: \.id, htmlID: { $0.props["id"] }, pressable: { $0.handlers.contains("press") }, disabled: \.disabled,
                                           inActiveRoute: { $0 === route || $0.isDescendant(of: route) },
                                           inAnyRoute: { control in routes.contains { control === $0 || control.isDescendant(of: $0) } })
    }

    private var selectedRoute: NodeView? {
        guard let key = selectedKey else { return nil }
        return routeIDs.compactMap({ presenter.views[$0] }).first(where: { $0.props["navigationKey"] == key })
    }

    /// How Back goes from the selected route, resolved at use as its
    /// control is (`NavigationBack.way`, LLP 1115 D5).
    var back: NavigationBack.Way? { selectedRoute.flatMap { back(from: $0) } }

    private func back(from route: NodeView) -> NavigationBack.Way? {
        guard let root = container else { return nil }
        return NavigationBack.way(control: backControl(in: route)?.id, declared: declaresBack(route), hearsNavigate: root.handlers.contains("navigate"),
                                    beneath: { [presenter] in route.props["navigationKey"].flatMap { presenter.session?.locationBeneath($0) } })
    }

    /// Whether a route holds an element named by the root's `navigationBack`.
    func declaresBack(_ route: NodeView) -> Bool {
        guard let name = backName else { return false }
        return presenter.carrying("id").contains { $0.props["id"] == name && ($0 === route || $0.isDescendant(of: route)) }
    }

    /// Why Back does not go from the selected route, for the journal.
    var backRefusal: String {
        if let route = selectedRoute, declaresBack(route) { return "its navigationBack control is disabled or has no press handler" }
        return "no visit beneath the active route"
    }

    #if os(iOS)
    /// Identifier assigned to Exact's `UINavigationItem.backAction`; ownership is tracked by
    /// stored `UIAction` object identity (`ProjectedBackAction.owns(_:)`) so a hatch-built
    /// action reusing this identifier is neither overwritten nor cleared.
    static let exactBackActionID = UIAction.Identifier("exact.navigation.back")

    /// Route UIKit's navigation-bar Back tap through Exact before UIKit pops:
    /// track Back eligibility (`canGoBack`) apart from stack/split posture (`ownsBack`)
    /// so split expand/collapse preserves a hatch-cleared or hatch-owned `backAction`,
    /// while a `canGoBack` change projects again. Clears only Exact's own action and
    /// returns whether `navigationItem.backAction` changed so `routeHatch` runs again.
    @discardableResult
    func projectBackAction(_ route: RouteController, canGoBack: Bool, ownsBack: Bool) -> Bool {
        // Re-entry while UIKit's `backAction` setter is notifying observers (Exact's own or external)
        // is kept and replayed once the outer setter finishes so ownership tracking never sees partial writes.
        if route.writingBackAction || route.inBackActionKVO {
            route.pendingBackProjection = (canGoBack, ownsBack, isLiveRoute(route))
            let origin = route.stack ?? route.arriving
            route.pendingBackOriginStack = origin
            route.pendingBackOriginRegistered = (origin as? UINavigationController).map { stacks[ObjectIdentifier($0)] != nil } == true
            route.pendingBackProjectionHost = self
            return false
        }
        let entryStack = route.stack ?? route.arriving
        let entryRegistered = (entryStack as? UINavigationController).map { stacks[ObjectIdentifier($0)] != nil } == true
        route.backActionRequestEpoch &+= 1
        var changed = projectBackActionOnce(route, canGoBack: canGoBack, ownsBack: ownsBack)
        // Bound synchronous replay passes; carry any remaining observer-requested update to the next turn.
        var passes = 0
        while passes < 8, let pending = route.pendingBackProjection {
            passes += 1
            let pendingOrigin = route.pendingBackOriginStack ?? entryStack
            let pendingRegistered = route.pendingBackOriginRegistered || entryRegistered
            route.pendingBackProjection = nil
            route.pendingBackOriginStack = nil
            route.pendingBackOriginRegistered = false
            route.pendingBackProjectionHost = nil
            guard isProjectableRoute(route, wasManaged: pending.wasManaged) else { break }
            if pendingRegistered {
                if let entryNav = entryStack as? UINavigationController, stacks[ObjectIdentifier(entryNav)] == nil { break }
                if let origNav = pendingOrigin as? UINavigationController, stacks[ObjectIdentifier(origNav)] == nil { break }
                if let activeNav = (route.stack ?? route.arriving) as? UINavigationController, stacks[ObjectIdentifier(activeNav)] == nil { break }
            }
            if projectBackActionOnce(route, canGoBack: pending.canGoBack, ownsBack: pending.ownsBack) {
                changed = true
            }
        }
        if let overflow = route.pendingBackProjection {
            let originStack = route.pendingBackOriginStack ?? entryStack ?? route.stack ?? route.arriving
            let wasRegistered = route.pendingBackOriginRegistered || entryRegistered
                || (originStack as? UINavigationController).map { stacks[ObjectIdentifier($0)] != nil } == true
            route.pendingBackProjection = nil
            route.pendingBackOriginStack = nil
            route.pendingBackOriginRegistered = false
            route.pendingBackProjectionHost = nil
            if route.backActionOverflowRetries < 8 {
                route.backActionOverflowRetries += 1
                let wasManaged = overflow.wasManaged
                let prepareEpoch = route.prepareEpoch
                let requestEpoch = route.backActionRequestEpoch
                DispatchQueue.main.async { [weak self, weak presenter = livePresenter, weak route, weak originStack] in
                    guard let self, presenter != nil, let route,
                          self.isProjectableRoute(route, wasManaged: wasManaged),
                          route.prepareEpoch == prepareEpoch,
                          route.backActionRequestEpoch == requestEpoch else { return }
                    let activeStack = route.stack ?? route.arriving ?? originStack
                    if wasRegistered {
                        if let origNav = originStack as? UINavigationController, self.stacks[ObjectIdentifier(origNav)] == nil { return }
                        if let nav = activeStack as? UINavigationController, self.stacks[ObjectIdentifier(nav)] == nil { return }
                        if activeStack == nil { return }
                    }
                    let mutated = self.projectBackAction(route, canGoBack: overflow.canGoBack, ownsBack: overflow.ownsBack)
                    guard self.isProjectableRoute(route, wasManaged: wasManaged) else { return }
                    route.reconcileHostedBarEdges()
                    if mutated, route.hatched, let source = route.projectedSource, let stack = route.stack ?? route.arriving ?? originStack {
                        if wasRegistered, stack is UINavigationController, self.stacks[ObjectIdentifier(stack)] == nil { return }
                        self.hatchRouteReapplyingHeaderFamily(route, in: stack, source: source)
                    }
                }
            }
        } else {
            route.backActionOverflowRetries = 0
        }
        return changed
    }

    /// Replay any `projectBackAction` or deferred `hatchRoute` requested while an external
    /// `navigationItem.backAction` KVO notification was mid-flight (`depthAfter == 0`).
    func finishDeferredBackActionKVO(_ route: RouteController,
                                     pending: (canGoBack: Bool, ownsBack: Bool, wasManaged: Bool)?,
                                     deferredPrepare: RouteController.DeferredPrepareAfterBackKVO?,
                                     originStack: UIViewController?,
                                     originRegistered: Bool) {
        let wasManaged = pending?.wasManaged ?? isLiveRoute(route)
        guard isProjectableRoute(route, wasManaged: wasManaged) else { return }
        func stackIsRetired(_ stack: UIViewController?, expectedOrigin: UIViewController?, expectedRegistered: Bool) -> Bool {
            if expectedRegistered {
                if let origNav = expectedOrigin as? UINavigationController, stacks[ObjectIdentifier(origNav)] == nil { return true }
                if let nav = stack as? UINavigationController, stacks[ObjectIdentifier(nav)] == nil { return true }
                if stack == nil { return true }
            }
            if wasManaged, let nav = stack as? UINavigationController, stacks[ObjectIdentifier(nav)] == nil { return true }
            return false
        }
        if let deferredPrepare {
            route.reconcileHostedBarEdges()
            if let targetStack = deferredPrepare.stack,
               !stackIsRetired(targetStack, expectedOrigin: targetStack, expectedRegistered: deferredPrepare.registered),
               stackPrepareRevision(of: targetStack) == deferredPrepare.stackRevision {
                let currentInstalled = targetStack.stackRoutes.compactMap { $0 as? RouteController }
                var handledRoute = false
                if deferredPrepare.replacesRoutes {
                    let baselineValid = deferredPrepare.baselineRoutes.allSatisfy { $0.route != nil }
                    let targetValid = deferredPrepare.routes.allSatisfy { $0.route != nil }
                    let baselineMatches = baselineValid
                        && currentInstalled.count == deferredPrepare.baselineRoutes.count
                        && zip(currentInstalled, deferredPrepare.baselineRoutes).allSatisfy { $0 === $1.route }
                    let targetMatches = targetValid
                        && currentInstalled.count == deferredPrepare.routes.count
                        && zip(currentInstalled, deferredPrepare.routes).allSatisfy { $0 === $1.route }
                    if baselineMatches || targetMatches {
                        if targetValid {
                            let targetRoutes = deferredPrepare.routes.compactMap(\.route)
                            if targetRoutes.contains(where: { $0 === route }) {
                                prepareRoutes(targetRoutes, in: targetStack, splitDetail: deferredPrepare.splitDetail.projection,
                                              splitListRoot: deferredPrepare.splitListRoot, replacesRoutes: true)
                                handledRoute = true
                            }
                        }
                    } else if !currentInstalled.isEmpty {
                        // Direct UIKit mutation superseded `targetStack` after deferral: reproject the
                        // surviving live stack even if `route` itself left `targetStack`.
                        prepareRoutes(currentInstalled, in: targetStack, splitDetail: deferredPrepare.splitDetail.projection,
                                      splitListRoot: deferredPrepare.splitListRoot, replacesRoutes: false)
                        if currentInstalled.contains(where: { $0 === route }) {
                            handledRoute = true
                        }
                    }
                } else if currentInstalled.contains(where: { $0 === route }) {
                    prepareRoutes(currentInstalled, in: targetStack, splitDetail: deferredPrepare.splitDetail.projection,
                                  splitListRoot: deferredPrepare.splitListRoot, replacesRoutes: false)
                    handledRoute = true
                }
                if handledRoute { return }
            }
        }
        var mutated = false
        if let pending {
            let initialStack = route.stack ?? route.arriving ?? originStack
            guard !stackIsRetired(initialStack, expectedOrigin: originStack, expectedRegistered: originRegistered) else { return }
            mutated = projectBackAction(route, canGoBack: pending.canGoBack, ownsBack: pending.ownsBack)
            guard isProjectableRoute(route, wasManaged: wasManaged) else { return }
        }
        route.reconcileHostedBarEdges()
        let liveStack = route.stack ?? route.arriving ?? originStack
        guard mutated, let stack = liveStack,
              !stackIsRetired(stack, expectedOrigin: originStack, expectedRegistered: originRegistered) else { return }
        if route.hatched, let source = route.projectedSource {
            hatchRouteReapplyingHeaderFamily(route, in: stack, source: source)
        }
    }

    private func projectBackActionOnce(_ route: RouteController, canGoBack: Bool, ownsBack: Bool) -> Bool {
        let existing = route.navigationItem.backAction
        let active = canGoBack && ownsBack
        var state = route.projectedBackAction

        if let prev = state, prev.allowed != canGoBack {
            state?.overriddenByHatch = false
        } else if let prev = state, prev.active, !prev.owns(existing) {
            state?.overriddenByHatch = true
        }
        if let prev = state, prev.allowed == canGoBack, prev.active == active {
            route.projectedBackAction = state
            return false
        }

        let overridden = state?.overriddenByHatch ?? false
        route.projectedBackAction = ProjectedBackAction(allowed: canGoBack, active: active, overriddenByHatch: overridden,
                                                        exactAction: active ? state?.exactAction : nil)

        if active {
            guard !overridden, existing == nil else { return false }
            // Clear `projected` before writing `backAction` so the outer `prepareRoutes` /
            // `syncSplitBack` runs `hatchRoute` once after the setter and any pending replay settle.
            route.projected = nil
            let result = installExactBackAction(on: route)
            if result.replaced {
                route.projectedBackAction?.exactAction = nil
                route.projectedBackAction?.overriddenByHatch = true
            } else {
                route.projectedBackAction?.exactAction = result.installed
            }
            return true
        } else if existing != nil, state?.owns(existing) == true {
            route.projected = nil
            let replacedByObserver = route.clearExactBackAction()
            if replacedByObserver {
                route.projectedBackAction?.overriddenByHatch = true
            }
            return true
        }
        return false
    }

    private func installExactBackAction(on route: RouteController) -> (installed: UIAction?, replaced: Bool) {
        let action = UIAction(title: "", identifier: Self.exactBackActionID) { [weak self, weak presenter = livePresenter, weak route] _ in
            guard let self, presenter != nil, let route else { return }
            self.backActionTriggered(from: route)
        }
        return route.installExactBackAction(action)
    }

    /// Invoked when UIKit's navigation-bar Back button fires Exact's `backAction`.
    /// Defers one main-queue turn (matching `BarPress`) so UIKit finishes button
    /// dispatch before Exact runs the authored Back action or root `navigate`,
    /// letting the app refuse, open confirmation UI, redirect, or pop cleanly.
    private func backActionTriggered(from route: RouteController) {
        guard !syncing, !changing, !presenter.modalHost.inTransition, !backActionPending else { return }
        backActionPending = true
        presenter.enqueueBarWork { [weak self, weak presenter = livePresenter, weak route] in
            guard let self, let presenter else { return }
            self.backActionPending = false
            guard let route,
                  !self.syncing, !self.changing, !presenter.modalHost.inTransition,
                  let nav = route.navigationController,
                  nav.topViewController === route,
                  self.follows(nav) else { return }
            self.invokeBack(from: route.node)
        }
    }

    @discardableResult
    func applyHidesBackButton(_ c: RouteController, canGoBack: Bool, authoredBack: Bool) -> Bool {
        let hidesBack = authoredBack || (c.pushed && !canGoBack) // Keep UIKit's Back on stack/list roots
        // Re-entry while UIKit notifies `hidesBackButton` observers returns false; the enclosing
        // `prepareRoutes` settle loop re-resolves and re-applies once the outer setter returns.
        guard !c.writingHidesBack, c.projectedHidesBack != hidesBack else { return false }
        c.projectedHidesBack = hidesBack
        c.projected = nil
        c.writingHidesBack = true
        defer { c.writingHidesBack = false }
        c.navigationItem.hidesBackButton = hidesBack
        return true
    }

    struct ResolvedRouteHeader {
        let transparent: Bool
        let shape: HeaderShape?
        let bar: NavigationRules.Bar
        let shows: Bool
        let authoredBack: Bool
        let canGoBack: Bool
    }

    enum BackSettleOutcome {
        case settled(ResolvedRouteHeader)
        case deferNextTurn
        case dropped
    }

    private enum BackStepOutcome {
        case settled(ResolvedRouteHeader)
        case changed(ResolvedRouteHeader)
        case dropped
    }

    private func reconcileBackStep(
        _ c: RouteController,
        resolved: ResolvedRouteHeader,
        wasManaged: Bool,
        columns: SplitIOS?,
        detail: Bool,
        resolve: () -> ResolvedRouteHeader,
        position: () -> (index: Int, front: Int, routes: [RouteController], listRoot: RouteController?),
        syncPosition: (_ force: Bool) -> Bool,
        stackRetired: () -> Bool
    ) -> BackStepOutcome {
        let beforePrepareEpoch = c.prepareEpoch
        let before = position()
        let beforePushed = c.pushed, beforeExpanded = c.expandedSplitRoot
        let wroteHides = applyHidesBackButton(c, canGoBack: resolved.canGoBack, authoredBack: resolved.authoredBack)
        guard !stackRetired() else { return .dropped }
        let hidesDirty = wroteHides || c.prepareEpoch != beforePrepareEpoch
        if hidesDirty, (!isProjectableRoute(c, wasManaged: wasManaged) || !syncPosition(true)) { return .dropped }
        let mid = position()
        let posAfterHides = mid.index != before.index || mid.front != before.front
            || c.pushed != beforePushed || c.expandedSplitRoot != beforeExpanded
        var current = resolved
        if hidesDirty || posAfterHides {
            let afterHides = resolve()
            if c.prepareEpoch != beforePrepareEpoch || posAfterHides
                || afterHides.canGoBack != current.canGoBack
                || afterHides.authoredBack != current.authoredBack {
                return .changed(afterHides)
            }
            current = afterHides
        }
        let ownsBack = routerOwnsBack(at: mid.index, in: columns,
                                      detailRoutes: detail ? mid.routes : nil,
                                      listRoot: mid.listRoot)
        let wroteBack = projectBackAction(c, canGoBack: current.canGoBack, ownsBack: ownsBack)
        guard !stackRetired() else { return .dropped }
        let backDirty = wroteBack || c.prepareEpoch != beforePrepareEpoch
        if backDirty, (!isProjectableRoute(c, wasManaged: wasManaged) || !syncPosition(true)) { return .dropped }
        let after = position()
        let ownsAfterBack = backDirty
            ? routerOwnsBack(at: after.index, in: columns,
                             detailRoutes: detail ? after.routes : nil,
                             listRoot: after.listRoot)
            : ownsBack
        let posAfterBack = after.index != before.index || after.front != before.front
            || c.pushed != beforePushed || c.expandedSplitRoot != beforeExpanded
            || ownsAfterBack != ownsBack
        if !backDirty && !posAfterBack { return .settled(current) }
        let afterBack = resolve()
        let unchanged = c.prepareEpoch == beforePrepareEpoch && !posAfterBack
            && afterBack.canGoBack == current.canGoBack
            && afterBack.authoredBack == current.authoredBack
        return unchanged ? .settled(afterBack) : .changed(afterBack)
    }

    func settleRouteBack(
        _ c: RouteController,
        wasManaged: Bool,
        columns: SplitIOS?,
        detail: Bool,
        resolve: () -> ResolvedRouteHeader,
        position: () -> (index: Int, front: Int, routes: [RouteController], listRoot: RouteController?),
        syncPosition: (_ force: Bool) -> Bool,
        stackRetired: () -> Bool
    ) -> BackSettleOutcome {
        var resolved = resolve()
        var settled = false
        for _ in 0..<8 {
            switch reconcileBackStep(c, resolved: resolved, wasManaged: wasManaged, columns: columns,
                                     detail: detail, resolve: resolve, position: position,
                                     syncPosition: syncPosition, stackRetired: stackRetired) {
            case .settled(let header):
                resolved = header
                settled = true
            case .changed(let header):
                resolved = header
            case .dropped:
                return .dropped
            }
            if settled { break }
        }
        guard !stackRetired(), isProjectableRoute(c, wasManaged: wasManaged) else { return .dropped }
        if settled {
            c.hidesBackDeferCount = 0
            return .settled(resolved)
        }
        // Defer projection and hatch to the next turn while under budget so finite observers converge cleanly.
        if c.hidesBackDeferCount < Self.hidesBackDeferLimit {
            c.hidesBackDeferCount += 1
            let prepareEpoch = c.prepareEpoch
            let originStack = c.stack ?? c.arriving
            let wasRegistered = (originStack as? UINavigationController).map { stacks[ObjectIdentifier($0)] != nil } == true
            DispatchQueue.main.async { [weak self, weak presenter = livePresenter, weak c] in
                guard let self, presenter != nil, let c,
                      self.isProjectableRoute(c, wasManaged: wasManaged),
                      c.prepareEpoch == prepareEpoch,
                      let stack = c.stack ?? c.arriving else { return }
                if wasRegistered, stack is UINavigationController, self.stacks[ObjectIdentifier(stack)] == nil { return }
                self.prepareRoutes(stack.stackRoutes.compactMap { $0 as? RouteController }, in: stack)
            }
            return .deferNextTurn
        }
        // Retry budget exhausted by a non-converging observer: run one final step and keep
        // `backAction` consistent with `hidesBackButton`, then let header/items project.
        switch reconcileBackStep(c, resolved: resolved, wasManaged: wasManaged, columns: columns,
                                 detail: detail, resolve: resolve, position: position,
                                 syncPosition: syncPosition, stackRetired: stackRetired) {
        case .settled(let header):
            c.hidesBackDeferCount = 0
            return .settled(header)
        case .changed(let header):
            resolved = header
            let after = position()
            let finalOwns = routerOwnsBack(at: after.index, in: columns,
                                           detailRoutes: detail ? after.routes : nil,
                                           listRoot: after.listRoot)
            let effectiveCanGoBack = resolved.canGoBack && !c.navigationItem.hidesBackButton
            _ = projectBackAction(c, canGoBack: effectiveCanGoBack, ownsBack: finalOwns)
            guard !stackRetired(), isProjectableRoute(c, wasManaged: wasManaged), syncPosition(true) else { return .dropped }
            return .settled(resolve())
        case .dropped:
            return .dropped
        }
    }

    static let hidesBackDeferLimit = 16

    /// Set or clear Exact's `backAction` on each of the detail column's routes as the split collapses, expands or takes
    /// a new stack, once UIKit holds it: the projection before the write read the detail installed then. A changed
    /// `backAction` runs the route hatch again for live already-hatched routes and reapplies any header font family.
    /// A route that has left the router only loses Exact's action.
    func syncSplitBack(_ columns: SplitIOS) {
        let detailWasRegistered = stacks[ObjectIdentifier(columns.detail)] != nil
        func detailStackRetired() -> Bool { detailWasRegistered && stacks[ObjectIdentifier(columns.detail)] == nil }
        let detailRoutes = columns.detailRoutes
        let detailHasFront = !columns.detail.stackFront.isEmpty
        let listRoot = liveSplitListRoot(columns)
        let initialCollapsed = columns.nested || columns.settledCollapsed
        let initialRootOwnsBack = detailRoutes.isEmpty ? false
            : routerOwnsBack(at: 0, in: columns, detailRoutes: detailRoutes, listRoot: listRoot)
        func snapshotDiverged() -> [RouteController]? {
            let postDetailRoutes = columns.detailRoutes
            let postDetailHasFront = !columns.detail.stackFront.isEmpty
            let postListRoot = liveSplitListRoot(columns)
            let postCollapsed = columns.nested || columns.settledCollapsed
            let postRootOwnsBack = postDetailRoutes.isEmpty ? false
                : routerOwnsBack(at: 0, in: columns, detailRoutes: postDetailRoutes, listRoot: postListRoot)
            guard !postDetailRoutes.elementsEqual(detailRoutes, by: ===)
                || postDetailHasFront != detailHasFront
                || postListRoot !== listRoot
                || postCollapsed != initialCollapsed
                || postRootOwnsBack != initialRootOwnsBack else { return nil }
            return postDetailRoutes
        }
        for (index, c) in detailRoutes.enumerated() {
            guard !detailStackRetired() else { return }
            c.expandedSplitRoot = index == 0 && !detailHasFront && !columns.nested && !columns.settledCollapsed
            guard isLiveRoute(c) else {
                projectBackAction(c, canGoBack: false, ownsBack: false)
                guard !detailStackRetired() else { return }
                if let diverged = snapshotDiverged() {
                    prepareRoutes(diverged, in: columns.detail)
                    return
                }
                continue
            }
            let (initialShape, _) = barShape(of: c, in: columns.detail)
            let liveAuthoredBack = authoredBack(of: c, shape: initialShape)
            let liveCanGoBack = canInvokeBack(from: c.node) && !liveAuthoredBack
            if let projected = c.projectedSource,
               projected.canGoBack != liveCanGoBack || projected.authoredBack != liveAuthoredBack {
                prepareRoutes(columns.detailRoutes, in: columns.detail)
                return
            }
            let ownsBack = routerOwnsBack(at: index, in: columns, detailRoutes: detailRoutes, listRoot: listRoot)
            let changed = projectBackAction(c, canGoBack: liveCanGoBack, ownsBack: ownsBack)
            guard !detailStackRetired() else { return }
            guard isLiveRoute(c) else {
                if let diverged = snapshotDiverged() {
                    prepareRoutes(diverged, in: columns.detail)
                    return
                }
                continue
            }
            if changed {
                if let diverged = snapshotDiverged() {
                    prepareRoutes(diverged, in: columns.detail)
                    return
                }
                let postExpanded = index == 0 && !detailHasFront && !initialCollapsed
                let (liveShape, liveBar) = barShape(of: c, in: columns.detail)
                let postAuthoredBack = authoredBack(of: c, shape: liveShape)
                let postCanGoBack = canInvokeBack(from: c.node) && !postAuthoredBack
                if postExpanded != c.expandedSplitRoot
                    || postCanGoBack != liveCanGoBack
                    || postAuthoredBack != liveAuthoredBack {
                    prepareRoutes(detailRoutes, in: columns.detail)
                    return
                }
                c.reconcileHostedBarEdges()
                guard !detailStackRetired() else { return }
                if c.hatched, let source = c.projectedSource {
                    hatchRouteReapplyingHeaderFamily(c, in: columns.detail, source: source, shape: liveShape, shows: liveBar != .hidden)
                    guard !detailStackRetired() else { return }
                    if let diverged = snapshotDiverged() {
                        prepareRoutes(diverged, in: columns.detail)
                        return
                    }
                }
            } else {
                c.reconcileHostedBarEdges()
            }
        }
    }

    func reapplyLiveHeaderFamily(_ c: RouteController, in nav: UINavigationController?,
                                 resolved: (shape: HeaderShape?, shows: Bool)? = nil) {
        guard let source = c.projectedSource, source.bar != .hidden, c.titleInk.hasHeaderFamily else { return }
        let shape: HeaderShape?
        let shows: Bool
        if let resolved {
            (shape, shows) = resolved
        } else {
            let (computedShape, bar) = barShape(of: c, in: nav)
            (shape, shows) = (computedShape, bar != .hidden)
        }
        guard shows, source.family == shape?.family,
              let family = shape.flatMap(HeaderFamily.init) else { return }
        c.titleInk.updateFamily(family, shape: shape, route: c, bar: nav?.navigationBar,
                                color: shape?.heading?.ownUIColor("text_color"),
                                fonts: barFonts(of: shape, in: c),
                                transparent: RouteGeometry.transparentBar(c.node), afterHatch: true)
    }

    /// Run `hatchRoute` and reapply any active header `font_family` afterward.
    func hatchRouteReapplyingHeaderFamily(_ c: RouteController, in stack: UIViewController, source: BarSource,
                                          shape: HeaderShape? = nil, shows: Bool? = nil) {
        let nav = stack as? UINavigationController
        hatchRoute(c, in: stack, source: source, scroll: contentScrollView(of: c), afterHatch: {
            self.reapplyLiveHeaderFamily(c, in: nav, resolved: shows.map { (shape, $0) })
        })
    }
    #endif

    #if os(iOS)
    func flushDeferredSearchHatch(for c: RouteController, in stack: UIViewController) {
        guard livePresenter != nil, isProjectableRoute(c, wasManaged: isLiveRoute(c)) else { return }
        if let nav = stack as? UINavigationController, stacks[ObjectIdentifier(nav)] == nil { return }
        let liveRoutes = stack.stackRoutes.compactMap { $0 as? RouteController }
        guard liveRoutes.contains(where: { $0 === c }) else { return }
        prepareRoutes(liveRoutes, in: stack)
    }
    #endif

    @discardableResult
    func hatchRoute(_ c: RouteController, in stack: UIViewController, source: BarSource, scroll: UIScrollView?,
                    deferredPrepare: (() -> RouteController.DeferredPrepareAfterBackKVO)? = nil,
                    afterHatch: () -> Void = {}) -> Bool {
        #if os(iOS)
        // Re-entry while UIKit notifies `backAction` or `hidesBackButton` observers returns early;
        // external `backAction` KVO schedules a synchronous replay at `depthAfter == 0`.
        if c.writingBackAction || c.writingHidesBack { return false }
        if c.writingSearchControllerDepth > 0 || c.searchControllerKVODepth > 0 || c.searchControllerAttachPending {
            c.deferredSearchHatchStack = stack
            c.deferredSearchHatchHost = self
            return false
        }
        if c.inBackActionKVO {
            let registered = (stack as? UINavigationController).map { stacks[ObjectIdentifier($0)] != nil } == true
            c.pendingBackProjection = nil
            let installed = stack.stackRoutes.compactMap { ($0 as? RouteController).map(RouteController.WeakRouteBox.init) }
            c.deferredPrepareAfterBackKVO = deferredPrepare?() ?? RouteController.DeferredPrepareAfterBackKVO(
                stack: stack,
                registered: registered,
                stackRevision: stackPrepareRevision(of: stack),
                routes: installed,
                baselineRoutes: installed,
                splitDetail: .installed,
                splitListRoot: nil,
                replacesRoutes: false
            )
            c.pendingBackOriginStack = stack
            c.pendingBackOriginRegistered = registered
            c.pendingBackProjectionHost = self
            return false
        }
        #endif
        let wasManaged = isLiveRoute(c)
        guard isProjectableRoute(c, wasManaged: wasManaged) else { return false }
        let dataset = c.node.props["dataset"]
        let nav = stack as? UINavigationController
        let signature = HatchSource(bar: source, navigation: ObjectIdentifier(stack), dataset: dataset ?? "",
                                    scroll: scroll.map(ObjectIdentifier.init))
        guard c.projected != signature || !c.hatched else { return false }
        c.projected = signature
        guard presenter.session?.natives.hatchesConnected == true else { return false }
        let event: RouteHatchEvent = c.hatched ? .changed : .built
        c.hatched = true
        c.hatchEpoch &+= 1
        let epoch = c.hatchEpoch
        #if os(iOS)
        let prepareEpoch = c.prepareEpoch
        #endif
        hatching(nav) { presenter.session?.natives.routeHatch(event, controller: c, navigation: nav, scroll: scroll,
                                                              key: c.key, dataset: dataset) }
        guard c.hatched, isProjectableRoute(c, wasManaged: wasManaged) else { return true }
        #if os(iOS)
        c.reconcileHostedBarEdges()
        if c.hatchEpoch == epoch && c.prepareEpoch == prepareEpoch {
            afterHatch()
        } else {
            reapplyLiveHeaderFamily(c, in: (c.stack as? UINavigationController) ?? nav)
        }
        #else
        if c.hatchEpoch == epoch { afterHatch() }
        #endif
        c.ownedScroll = contentScroller(of: c)
        // A selection the hatch made can owe the edge passes before UIKit lays out the stack.
        if !changing, !moreChanging, !presenter.modalHost.inTransition { runOwedScrollEdges(of: c) }
        return true
    }

    enum SplitDetailProjection: Equatable {
        /// Read the detail column's currently installed first route.
        case installed
        /// Project from the incoming first detail route before `split.show(...)` installs it (or `nil` to clear).
        case incoming(RouteController?)

        static func == (lhs: Self, rhs: Self) -> Bool {
            switch (lhs, rhs) {
            case (.installed, .installed): true
            case (.incoming(let a), .incoming(let b)): a === b
            default: false
            }
        }
    }

    /// The detail column's first route, whose authored Back control the list column's root carries as UIKit's Back
    /// item for it: the installed one where the split shows N1, else none, or the one about to be installed
    func splitFirstDetail(of nav: UINavigationController, _ splitDetail: SplitDetailProjection = .installed) -> RouteController? {
        guard let columns = split?.list === nav ? split : tabSplits.values.first(where: { $0.list === nav }) else { return nil }
        switch splitDetail {
        case .installed: return columns.showsDetail ? columns.detailRoutes.first : nil
        case .incoming(let detail): return detail
        }
    }

    func stackPrepareRevision(of stack: UIViewController) -> UInt64 {
        stackPrepareRevisions.object(forKey: stack)?.uint64Value ?? 0
    }

    @discardableResult
    func bumpStackPrepareRevision(of stack: UIViewController) -> UInt64 {
        let next = stackPrepareRevision(of: stack) &+ 1
        stackPrepareRevisions.setObject(NSNumber(value: next), forKey: stack)
        return next
    }

    struct PreparePass {
        var depth = 0
        var epoch: UInt64 = 0
        var revision: UInt64 = 0
        var routes: [RouteController] = []
        var replacesRoutes = false
        var retryRouteIDs: Set<ObjectIdentifier> = []
        var splitListRoot: RouteController?
        var baselineListRoot: RouteController?
        var splitDetail: SplitDetailProjection = .installed
        var baselineNavRoutes: [RouteController] = []
    }

    struct PrepareSweepState {
        var stagnantDefers = 0
        var totalDefers = 0
        var scheduled = false
        var seenRoutes: Set<ObjectIdentifier> = []
    }

    struct PrepareSnapshot {
        var seenEpoch: UInt64
        var seenNavRoutes: [RouteController]
        var seenNavFront: Int
        var activeRoutes: [RouteController]
        var activeIndices: [ObjectIdentifier: Int] = [:]
        var activeListRoot: RouteController?
        var activeSplitDetail: SplitDetailProjection
        var activeFront: Int
        var dirty = false

        mutating func rebuildIndices() {
            activeIndices.removeAll(keepingCapacity: true)
            for (i, r) in activeRoutes.enumerated() {
                let id = ObjectIdentifier(r)
                if activeIndices[id] == nil { activeIndices[id] = i }
            }
        }
    }

    func liveSplitListRoot(_ columns: SplitIOS?) -> RouteController? {
        columns.flatMap { ($0.list.stackRoutes.first as? RouteController) ?? $0.held.first }
    }

    func refreshPrepareSnapshot(_ snap: inout PrepareSnapshot, stackID: ObjectIdentifier,
                                nav: UINavigationController?, columns: SplitIOS?, force: Bool = false) {
        let currentPass = preparePasses[stackID]
        let epoch = currentPass?.epoch ?? 0
        let currentListRoot = liveSplitListRoot(columns)
        if epoch != snap.seenEpoch, let currentPass {
            let currentNav = nav?.stackRoutes.compactMap { $0 as? RouteController } ?? []
            let currentFront = nav?.stackFront.count ?? 0
            snap.seenEpoch = epoch
            snap.seenNavRoutes = currentNav
            snap.seenNavFront = currentFront
            snap.activeSplitDetail = currentPass.splitDetail
            snap.activeFront = currentFront
            let listRootMutated = columns != nil && currentListRoot !== currentPass.baselineListRoot
            let navMutatedAfterEpoch = nav != nil
                && !currentNav.elementsEqual(currentPass.baselineNavRoutes, by: ===)
                && !currentNav.elementsEqual(currentPass.routes, by: ===)
            if navMutatedAfterEpoch || listRootMutated {
                var updated = currentPass
                updated.epoch &+= 1
                if navMutatedAfterEpoch {
                    updated.routes = currentNav
                    updated.baselineNavRoutes = currentNav
                    updated.replacesRoutes = false
                    if let nav { updated.revision = bumpStackPrepareRevision(of: nav) }
                }
                if listRootMutated {
                    updated.baselineListRoot = currentListRoot
                    updated.splitListRoot = nil
                }
                preparePasses[stackID] = updated
                snap.seenEpoch = updated.epoch
                snap.activeRoutes = updated.routes
                snap.activeListRoot = updated.splitListRoot
            } else {
                if nav != nil && currentNav.elementsEqual(currentPass.routes, by: ===) {
                    var updated = currentPass
                    updated.baselineNavRoutes = currentNav
                    preparePasses[stackID] = updated
                }
                snap.activeRoutes = currentPass.routes
                snap.activeListRoot = currentPass.splitListRoot
            }
            snap.rebuildIndices()
            snap.dirty = false
            return
        }
        guard force || snap.dirty else { return }
        snap.dirty = false
        guard let nav else { return }
        let currentNav = nav.stackRoutes.compactMap { $0 as? RouteController }
        let currentFront = nav.stackFront.count
        let routesChanged = !currentNav.elementsEqual(snap.seenNavRoutes, by: ===)
        let listRootMutated = columns != nil && currentPass.map { currentListRoot !== $0.baselineListRoot } == true
        guard routesChanged || currentFront != snap.seenNavFront || listRootMutated else { return }
        snap.seenNavRoutes = currentNav
        snap.seenNavFront = currentFront
        snap.activeFront = currentFront
        if routesChanged || listRootMutated {
            if var updated = preparePasses[stackID] {
                let superseded = routesChanged && !currentNav.elementsEqual(updated.routes, by: ===)
                if superseded || listRootMutated {
                    updated.epoch &+= 1
                    if superseded {
                        updated.routes = currentNav
                        updated.baselineNavRoutes = currentNav
                        updated.replacesRoutes = false
                        updated.revision = bumpStackPrepareRevision(of: nav)
                    }
                    if listRootMutated {
                        updated.baselineListRoot = currentListRoot
                        updated.splitListRoot = nil
                    }
                    preparePasses[stackID] = updated
                    snap.seenEpoch = updated.epoch
                    snap.activeListRoot = updated.splitListRoot
                } else if routesChanged {
                    updated.baselineNavRoutes = currentNav
                    preparePasses[stackID] = updated
                }
            } else if routesChanged {
                _ = bumpStackPrepareRevision(of: nav)
            }
            if routesChanged {
                snap.activeRoutes = currentNav
                snap.rebuildIndices()
            }
        }
    }

    func finishPrepareSweeps(stackID: ObjectIdentifier, stack: UIViewController,
                             pending: [RouteController], updatesAuthoritative: Bool,
                             progressedIDs: Set<ObjectIdentifier>) {
        if pending.isEmpty {
            prepareSweeps.removeValue(forKey: stackID)
            return
        }
        guard updatesAuthoritative else { return }
        var state = prepareSweeps[stackID] ?? PrepareSweepState()
        let sawNew = progressedIDs.contains { !state.seenRoutes.contains($0) }
            || pending.contains { !state.seenRoutes.contains(ObjectIdentifier($0)) }
        state.seenRoutes.formUnion(progressedIDs)
        state.seenRoutes.formUnion(pending.map(ObjectIdentifier.init))
        if sawNew {
            state.stagnantDefers = 0
        } else {
            state.stagnantDefers += 1
        }
        guard state.stagnantDefers < 4, state.totalDefers < 64 else {
            prepareSweeps.removeValue(forKey: stackID)
            return
        }
        guard !state.scheduled else {
            prepareSweeps[stackID] = state
            return
        }
        state.totalDefers += 1
        state.scheduled = true
        prepareSweeps[stackID] = state
        let wasRegistered = stack is UINavigationController && stacks[stackID] != nil
        DispatchQueue.main.async { [weak self, weak presenter = livePresenter, weak stack] in
            guard let self, presenter != nil else { return }
            guard let stack else {
                self.prepareSweeps.removeValue(forKey: stackID)
                return
            }
            if wasRegistered, self.stacks[stackID] == nil {
                self.prepareSweeps.removeValue(forKey: stackID)
                return
            }
            guard var current = self.prepareSweeps[stackID] else { return }
            current.scheduled = false
            self.prepareSweeps[stackID] = current
            let liveRoutes = stack.stackRoutes.compactMap { $0 as? RouteController }
            guard !liveRoutes.isEmpty else {
                self.prepareSweeps.removeValue(forKey: stackID)
                return
            }
            self.prepareRoutes(liveRoutes, in: stack)
        }
    }

    func isLiveRoute(_ c: RouteController) -> Bool {
        !c.ended && controllers[c.node.id] === c && presenter.views[c.node.id] === c.node && routeIDSet.contains(c.node.id)
    }

    func isProjectableRoute(_ c: RouteController, wasManaged: Bool) -> Bool {
        !c.ended && presenter.views[c.node.id] === c.node && (wasManaged ? isLiveRoute(c) : container == nil || isLiveRoute(c))
    }

    func authoredBack(of c: RouteController, shape: HeaderShape?) -> Bool {
        shape?.authoredBack ?? HeaderShape.hasAuthoredBack(of: c.node, back: backName, backIsUIKits: c.pushed)
    }

    /// Whether Back from the route at `index` of a stack is the router's: any pushed route's, and the detail column's
    /// first route's while N0's pop of it is its own Back (LLP 1127 D9, D11)
    func routerOwnsBack(at index: Int, in columns: SplitIOS?, detailRoutes: [RouteController]? = nil,
                        listRoot: RouteController? = nil) -> Bool {
        index > 0 || columns.map { ($0.nested || $0.settledCollapsed) && !popOnlyShowsList($0, detailRoutes: detailRoutes, listRoot: listRoot) } == true
    }

    enum EnableOutcome {
        case applied
        case skipped
        case aborted
    }

    @MainActor
    private final class PriorWriteState<Value> {
        var sawPriorReentry = false
        var inPostSet = false
        var sawPostSetWrite = false
        var priorCommitted: Value?
        var obs: NSKeyValueObservation?
    }

    /// Assign `target[keyPath: keyPath] = value` while guarding against a `.prior` KVO observer
    /// running a nested projection before UIKit commits the outer setter. Returns `true` when
    /// `isLive()` holds and `epoch()` stayed unchanged; when a `.prior` observer bumped `epoch()`
    /// and the outer setter overwrote the nested value (without a subsequent post-set write),
    /// restores the nested committed value without disturbing post-set observers or `routeHatch` overrides.
    func writePriorSafe<Target: NSObject, Value: Equatable>(
        _ target: Target,
        _ keyPath: ReferenceWritableKeyPath<Target, Value>,
        to value: Value,
        epoch: @escaping @MainActor () -> UInt64,
        isLive: @MainActor () -> Bool,
        kvoDepth: (@MainActor () -> Int)? = nil,
        onOverflow: (@MainActor () -> Void)? = nil
    ) -> Bool {
        let entryEpoch = epoch()
        var currentEpoch = entryEpoch
        var desired = value
        // Bound synchronous recovery retries when a `.prior` observer advances the authored value
        // again during recovery itself; overflow invalidates cached projection state for repair.
        for attempt in 0..<4 {
            let outerDepth = kvoDepth.map { $0() + 1 }
            let state = PriorWriteState<Value>()
            let watchEpoch = currentEpoch
            state.obs = target.observe(keyPath, options: [.prior]) { observed, change in
                MainActor.assumeIsolated {
                    if change.isPrior {
                        guard !state.inPostSet else { return }
                        if let outerDepth, kvoDepth?() != outerDepth { return }
                        if epoch() != watchEpoch {
                            state.sawPriorReentry = true
                            state.priorCommitted = observed[keyPath: keyPath]
                        }
                    } else if state.inPostSet {
                        state.sawPostSetWrite = true
                    } else if let outerDepth {
                        if kvoDepth?() == outerDepth {
                            state.inPostSet = true
                        }
                    } else if observed[keyPath: keyPath] == desired {
                        state.inPostSet = true
                    }
                }
            }
            target[keyPath: keyPath] = desired
            state.obs?.invalidate()
            state.obs = nil
            guard state.sawPriorReentry, !state.sawPostSetWrite, isLive(),
                  let committed = state.priorCommitted,
                  target[keyPath: keyPath] == desired, committed != desired else {
                break
            }
            if attempt == 3 {
                onOverflow?()
                break
            }
            desired = committed
            currentEpoch = epoch()
        }
        return isLive() && epoch() == entryEpoch
    }

    /// Each of `shape`'s items enabled as it says, on the item made for it; `.skipped` when one has none,
    /// or `.aborted` when a KVO observer re-entered projection or retired the stack.
    func enable(_ shape: HeaderShape, in c: any BarItemStore,
                epoch: (@MainActor () -> UInt64)? = nil,
                stillCurrent: (@MainActor () -> Bool)? = nil,
                isLive: (@MainActor () -> Bool)? = nil) -> EnableOutcome {
        let items = shape.leading + shape.trailing
        guard items.allSatisfy({ ($0.hosted || c.barItemsMade[$0.id] != nil) && !c.dirtyBarItemIDs.contains($0.id) }) else { return .skipped }
        for i in items {
            if stillCurrent?() == false { return .aborted }
            if i.hosted {
                #if os(iOS)
                if i.actionable {
                    let onOverflow: (@MainActor () -> Void)? = (c as? RouteController).map { route in
                        { route.projectedSource = nil; route.projectedFaces = nil }
                    }
                    guard barHosted.style(i, epoch: epoch, isLive: isLive, onOverflow: onOverflow) else { return .aborted }
                }
                #endif
                if stillCurrent?() == false { return .aborted }
                continue
            }
            guard let item = c.barItemsMade[i.id]?.bar else { continue }
            if let epoch, let isLive {
                let depth: (@MainActor () -> Int)? = item.kvoDepths.map { d in { d.enabledKVODepth } }
                let onOverflow: @MainActor () -> Void = {
                    c.dirtyBarItemIDs.insert(i.id)
                    (c as? RouteController).map { $0.projectedSource = nil; $0.projectedFaces = nil }
                }
                guard writePriorSafe(item, \.isEnabled, to: !i.disabled, epoch: epoch, isLive: isLive, kvoDepth: depth,
                                     onOverflow: onOverflow),
                      stillCurrent?() != false else { return .aborted }
            } else {
                item.isEnabled = !i.disabled
                if stillCurrent?() == false { return .aborted }
            }
            #if os(iOS)
            let spring = i.springload && !i.disabled
            if item.isSpringLoaded != spring { item.isSpringLoaded = spring }
            #endif
            if i.disabled || i.accessibilityDisabled { item.accessibilityTraits.insert(.notEnabled) }
            else { item.accessibilityTraits.remove(.notEnabled) }
            // The kept item now shows `i`, so a later projection that finds it unchanged keeps it as it is.
            c.barItemsMade[i.id]?.item = i
        }
        return stillCurrent?() == false ? .aborted : .applied
    }

    /// UIKit's zero-width fixed space splits shared glass without authored metrics.
    func barItems(_ items: [HeaderShape.Item], _ route: any BarItemStore,
                  epoch: (@MainActor () -> UInt64)? = nil,
                  stillCurrent: (@MainActor () -> Bool)? = nil,
                  isLive: (@MainActor () -> Bool)? = nil) -> [UIBarButtonItem] {
        var result: [UIBarButtonItem] = []
        var previous: UInt32?
        for (index, item) in items.enumerated() {
            if stillCurrent?() == false { return [] }
            #if !os(tvOS)
            if #available(iOS 26.0, *), index > 0, previous != item.toolbarGroup {
                // The space before a group stays the same space.
                let space = route.barSpaces[item.id] ?? UIBarButtonItem(barButtonSystemItem: .fixedSpace, target: nil, action: nil)
                route.barSpaces[item.id] = space
                result.append(space)
            }
            #endif
            let made = barItem(item, route, epoch: epoch, stillCurrent: stillCurrent, isLive: isLive)
            if stillCurrent?() == false { return [] }
            result.append(made)
            previous = item.toolbarGroup
        }
        return result
    }

    func barItem(_ i: HeaderShape.Item, _ c: any BarItemStore,
                 epoch: (@MainActor () -> UInt64)? = nil,
                 stillCurrent: (@MainActor () -> Bool)? = nil,
                 isLive: (@MainActor () -> Bool)? = nil) -> UIBarButtonItem {
        let item = barItemMade(i, c, epoch: epoch, stillCurrent: stillCurrent, isLive: isLive)
        #if EXACT_INSPECT
        if stillCurrent?() != false {
            c.itemNodes[ObjectIdentifier(item)] = i.id // (inspect mode's bar walk, InspectIOS.swift)
        }
        #endif
        return item
    }

    private func barItemMade(_ i: HeaderShape.Item, _ c: any BarItemStore,
                             epoch: (@MainActor () -> UInt64)? = nil,
                             stillCurrent: (@MainActor () -> Bool)? = nil,
                             isLive: (@MainActor () -> Bool)? = nil) -> UIBarButtonItem {
        // A hosted item draws its element as written, its `:active` look too.
        #if os(iOS)
        if i.hosted, let c = c as? RouteController {
            c.barItemsMade[i.id] = nil
            return barHosted.item(i, in: c, epoch: epoch, stillCurrent: stillCurrent, isLive: isLive,
                                  onOverflow: { c.projectedSource = nil; c.projectedFaces = nil })
        }
        #endif
        presenter.views[i.id]?.rejectNativeActiveProperties(on: "UIBarButtonItem", supporting: i.supportsActiveColor ? ["press_color"] : [])
        // A menu reads its rows through the button's view: a new view, a new menu.
        let button = i.menu ? presenter.views[i.id] : nil
        if let made = c.barItemsMade[i.id], made.item == i, button?.incarnation == made.menuFrom,
           !c.dirtyBarItemIDs.contains(i.id) {
            c.barPresses.append(made.press)
            #if os(iOS)
            if (made.bar as? BadgeBarItem)?.paintBadge != nil { ensureBadgeOverlay(for: c, prepare: true) }
            #endif
            return made.bar
        }
        let dimmed = c.navigationController?.navigationBar.tintAdjustmentMode == .dimmed
        let image = i.image(dimmed: dimmed)
        let accent = presenter.views[i.id]?.ownAccent
        let onOverflow: @MainActor () -> Void = {
            c.dirtyBarItemIDs.insert(i.id)
            (c as? RouteController).map { $0.projectedSource = nil; $0.projectedFaces = nil }
        }
        // The same control as last time, still a menu or not and still a
        // picture or words: its item is kept and changed, as a hand-built
        // bar's is, so the glass animates what changed (a heart filling).
        if let made = c.barItemsMade[i.id], made.item.menu == i.menu, (made.bar.image != nil) == (image != nil) {
            if let image, !made.item.hasSameImage(as: i) {
                if #available(iOS 17.0, tvOS 17.0, *), image.isSymbolImage {
                    made.bar.setSymbolImage(image, contentTransition: .replace)
                } else { made.bar.image = image }
                if stillCurrent?() == false { return made.bar }
            }
            if image == nil {
                if let epoch, let isLive {
                    let depth: (@MainActor () -> Int)? = made.bar.kvoDepths.map { d in { d.titleKVODepth } }
                    guard writePriorSafe(made.bar, \.title, to: i.title, epoch: epoch, isLive: isLive, kvoDepth: depth,
                                         onOverflow: onOverflow),
                          stillCurrent?() != false else { return made.bar }
                } else {
                    made.bar.title = i.title
                    if stillCurrent?() == false { return made.bar }
                }
            }
            if let button {
                // The menu reads its rows through this incarnation of the
                // button's view, so it is made again; an item made before the
                // view existed had a press, and a tap now opens the menu.
                made.bar.menu = presenter.menus.pullDown(of: button, titled: i.menuTitle, bar: { [weak self, weak c] in c?.navigationController.flatMap { self?.shownBar(of: $0) } })
                if stillCurrent?() == false { return made.bar }
                made.bar.target = nil
                made.bar.action = nil
            }
            let configured = configure(made.bar, i, image: image, press: made.press,
                                       epoch: epoch, stillCurrent: stillCurrent, isLive: isLive, onOverflow: onOverflow)
            if stillCurrent?() == false { return configured }
            c.dirtyBarItemIDs.remove(i.id)
            c.barPresses.append(made.press)
            c.barItemsMade[i.id] = (i, made.bar, made.press, button?.incarnation)
            #if os(iOS)
            updateBadgeOverlay(made.bar, for: i, in: c, accent: accent)
            #endif
            return configured
        }
        #if os(iOS)
        let hadOverlayBadge = (c.barItemsMade[i.id]?.bar as? BadgeBarItem)?.paintBadge != nil
        #endif
        let press = BarPress(i.id, self)
        c.barPresses.append(press)
        let action = #selector(BarPress.press)
        let item: UIBarButtonItem
        if let button {
            // A pull-down: UIKit opens it on tap (`MenuHost.pullDown`).
            let menu = presenter.menus.pullDown(of: button, titled: i.menuTitle, bar: { [weak self, weak c] in c?.navigationController.flatMap { self?.shownBar(of: $0) } })
            item = image.map { BadgeBarItem(image: $0, menu: menu) } ?? BadgeBarItem(title: i.title, menu: menu)
        } else {
            item = image.map { BadgeBarItem(image: $0, style: .plain, target: press, action: action) }
                ?? BadgeBarItem(title: i.title, style: .plain, target: press, action: action)
        }
        item.trackBarItemKVODepths(trackTitle: true)
        c.barItemsMade[i.id] = (i, item, press, button?.incarnation)
        #if os(iOS)
        updateBadgeOverlay(item, for: i, in: c, accent: accent)
        if hadOverlayBadge, !i.paintsAuthoredBadge { ensureBadgeOverlay(for: c, prepare: false) }
        #endif
        let configured = configure(item, i, image: image, press: press, epoch: epoch, stillCurrent: stillCurrent, isLive: isLive, onOverflow: onOverflow)
        if stillCurrent?() != false { c.dirtyBarItemIDs.remove(i.id) }
        return configured
    }

    /// What a bar item says of its control besides its face.
    private func configure(_ item: UIBarButtonItem, _ i: HeaderShape.Item, image: UIImage?, press: BarPress,
                           epoch: (@MainActor () -> UInt64)? = nil,
                           stillCurrent: (@MainActor () -> Bool)? = nil,
                           isLive: (@MainActor () -> Bool)? = nil,
                           onOverflow: (@MainActor () -> Void)? = nil) -> UIBarButtonItem {
        guard stillCurrent?() != false else { return item }
        // `aria-hidden` on a button is not followed (LLP 1141.004 D3): UIKit takes an item's control from VoiceOver
        // only by `accessibilityElementsHidden` on the control's view, which the item does not give, and an item
        // that is no accessibility element leaves its symbol or title a stop under UIKit's name for it.
        if let epoch, let isLive {
            let idDepth: (@MainActor () -> Int)? = item.kvoDepths.map { d in { d.accessibilityIdentifierKVODepth } }
            guard writePriorSafe(item, \.accessibilityIdentifier, to: i.testId, epoch: epoch, isLive: isLive,
                                 kvoDepth: idDepth, onOverflow: onOverflow),
                  stillCurrent?() != false else { return item }
        } else {
            item.accessibilityIdentifier = i.testId
            guard stillCurrent?() != false else { return item }
        }
        if let epoch, let isLive {
            let depth: (@MainActor () -> Int)? = item.kvoDepths.map { d in { d.enabledKVODepth } }
            guard writePriorSafe(item, \.isEnabled, to: !i.disabled, epoch: epoch, isLive: isLive, kvoDepth: depth,
                                 onOverflow: onOverflow),
                  stillCurrent?() != false else { return item }
        } else {
            item.isEnabled = !i.disabled
            if stillCurrent?() == false { return item }
        }
        #if os(iOS)
        let spring = i.springload && !i.disabled
        if item.isSpringLoaded != spring { item.isSpringLoaded = spring }
        #endif
        if i.menu { item.preferredMenuElementOrder = MenuHost.order(i.menuOrder) }
        if i.disabled || i.accessibilityDisabled { item.accessibilityTraits.insert(.notEnabled) }
        else { item.accessibilityTraits.remove(.notEnabled) }
        // `aria-pressed` on a bar item maps to accessibility state only, never `isSelected` (which forces capsule chrome; #2489).
        // A painted authored-geometry badge without `UIBarButtonItem.Badge` supplies its spoken count via `accessibilityValue`
        // (or appends to `accessibilityLabel` when `aria-pressed` owns the value) unless the item's content name already includes it.
        let paintedBadgeText = i.paintsAuthoredBadge && !i.nameIncludesBadge ? i.itemBadge?.accessibilityText : nil
        let baseLabel = i.label ?? (i.title.isEmpty ? nil : i.title)
        let targetLabel: String?
        if let pressed = i.pressed {
            item.accessibilityTraits.insert(.toggleButton)
            item.accessibilityValue = pressed == "mixed" ? "2" : pressed == "true" ? "1" : "0"
            targetLabel = paintedBadgeText.map { text in baseLabel.map { "\($0), \(text)" } ?? text } ?? baseLabel
        } else {
            item.accessibilityTraits.remove(.toggleButton)
            item.accessibilityValue = paintedBadgeText
            targetLabel = baseLabel
        }
        guard stillCurrent?() != false else { return item }
        if let epoch, let isLive {
            let depth: (@MainActor () -> Int)? = item.kvoDepths.map { d in { d.accessibilityLabelKVODepth } }
            guard writePriorSafe(item, \.accessibilityLabel, to: targetLabel, epoch: epoch, isLive: isLive, kvoDepth: depth,
                                 onOverflow: onOverflow),
                  stillCurrent?() != false else { return item }
        } else {
            item.accessibilityLabel = targetLabel
            if stillCurrent?() == false { return item }
        }
        // A plain item's face in its authored `color`, else in its own accent; a prominent item's
        // tint is its fill, which `color` is not and its accent is. A painted face keeps the bar's.
        var prominent = false
        if #available(iOS 26.0, tvOS 26.0, *) { prominent = i.prominent }
        let color = prominent || i.hasPaintedFace ? nil : i.followsTint ? i.accent ?? presenter.views[i.id]?.ownAccent ?? SystemColor.tint(1)
            : i.tint.map { tint in UIColor { TextEngine.color(tint[$0.userInterfaceStyle == .dark ? 1 : 0]) } }
        item.tintColor = i.hasPaintedFace ? nil : color ?? i.accent
        // UIKit's font where none is written, also once a kept item's author removes theirs.
        let font = image == nil ? i.font : nil
        if item.titleTextAttributes(for: .normal)?[.font] as? UIFont != font {
            for state: UIControl.State in [.normal, .highlighted, .disabled, .selected, .focused] {
                var attributes = item.titleTextAttributes(for: state) ?? [:]
                attributes[.font] = font
                item.setTitleTextAttributes(attributes.isEmpty ? nil : attributes, for: state)
            }
        }
        var highlighted = item.titleTextAttributes(for: .highlighted) ?? [:]
        if let value = i.activeTitleColor, let button = presenter.views[i.id] {
            if press.activeForeground == nil { press.activeForeground = .init(value: highlighted[.foregroundColor]) }
            highlighted[.foregroundColor] = SystemColor.native(value) ?? UIColor { [weak button] traits in
                ButtonConfigurationIOS.color(value, traits: traits, accent: button?.carriedTint) ?? .clear
            }
            item.setTitleTextAttributes(highlighted, for: .highlighted)
        } else if let saved = press.activeForeground {
            highlighted[.foregroundColor] = saved.value
            item.setTitleTextAttributes(highlighted.isEmpty ? nil : highlighted, for: .highlighted)
            press.activeForeground = nil
        }
        if #available(iOS 26.0, tvOS 26.0, *) {
            item.style = prominent ? .prominent : .plain
            // A drawn face is its own shape: no glass capsule around it, unless its button asks for glass.
            #if !os(tvOS)
            item.hidesSharedBackground = i.badge != nil && !i.ownGlass
            item.sharesBackground = !i.ownGlass
            let badgeAccent = i.accent ?? presenter.views[i.id]?.ownAccent
            item.badge = i.usesSystemBadge ? i.itemBadge?.nativeBadge(accent: badgeAccent) : nil
            #endif
        }
        return item
    }

    #if !os(iOS)
    func syncSplitBack(_ columns: SplitIOS) {}
    #endif
}

#if os(tvOS)
extension NavigationHost {
    /// Whether the Siri Remote's Menu goes back: a route to pop and a Back control.
    var menuGoesBack: Bool { (navigation?.viewControllers.count ?? 0) > 1 && canInvokeBack }
    func menuBack() {
        guard menuGoesBack, !changing else { return }
        goBack()
    }
}
#endif
#endif
