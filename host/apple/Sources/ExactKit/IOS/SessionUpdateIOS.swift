// The session's update on iOS (LLP 1123 D2): what the session view reports in the document's space, which the boxes
// outside every owner read, sampled from the same UIKit values as an owner's update.
#if os(iOS) || os(tvOS)
import UIKit

extension Presenter {
    /// The session's update for the session view `view`, in the document's space as the kernel reads each field.
    ///
    /// The band is how far the session view's unsafe area reaches into the document on each edge (`band(document:safe:)`);
    /// the margins, how far the view's safe area sets the page's area in from the view's edges where the page is fitted
    /// inside it (`pageMargins`, LLP 1123 D13, "The session's margins"), at most the band's depth there and 0 where the
    /// document covers the view or the keys end the page.
    /// The targets are the chain of the controller holding the session view, its own entry that controller's view, and
    /// the relations beside it, the session view among them; with no controller the chain is empty. The keyboard and
    /// the reserved regions are where a person sees them in the document (`documentRect`), as an owner's are in its
    /// view. No window map is reported: the runner applies the session's map to the keyboard and the regions, where a
    /// person sees them, and to laid-out frames alike, which a scrolled page tells apart, so a map waits for the runner
    /// to take the page's scroll off laid-out frames. The policy is always sent, `resizes-content` where the page names
    /// none, which is UIKit's own behavior. Out of a window there is no keyboard, configuration or regions, and the
    /// chain's targets have no frame; with no controller holding the session view the chain is empty, the session
    /// view still a relation.
    package func sessionUpdate(of view: UIView) -> SessionUpdateWire {
        var update = SessionUpdateWire()
        let safe = viewport.convert(view.bounds.inset(by: view.safeAreaInsets), from: view)
        let page = viewport.bounds.inset(by: pageMargins)
        update.band = Self.band(document: page, safe: safe)
        update.margins = Self.margins(page: page, whole: viewport.convert(view.bounds, from: view), safe: safe, scale: view.traitCollection.displayScale)
        var responder = view.next
        while let next = responder, !(next is UIViewController) { responder = next.next }
        let controller = responder as? UIViewController
        let targets = OwnerUpdateIOS.targets(controller: controller, view: controller?.viewIfLoaded ?? view, session: view)
        update.chain = targets.chain.map { (OwnerUpdateIOS.wire($0.target), $0.kinds) }
        update.relations = targets.relations.map { ($0.relation, OwnerUpdateIOS.wire($0.target)) }
        let policy: SessionUpdateWire.KeyboardPolicy = switch keyboardPolicy {
        case "resizes-visual": .resizesVisual
        case "overlays-content": .overlaysContent
        default: .resizesContent
        }
        update.keyboardPolicy = policy
        guard let window = view.window else { return update }
        // tvOS's keyboard is a screen of its own, which the document never lies under
        #if os(iOS)
        if let sampler = KeyboardSampleIOS.existing(in: window) {
            update.keyboard = sampler.sample.map { .shown(frame: documentRect($0.frame, from: window), docked: $0.docked) } ?? .dismissed
            update.keyboardTracking = sampler.tracking
        }
        #endif
        if let controller {
            let tabs = sequence(first: controller, next: \.parent).lazy.compactMap { $0 as? UITabBarController }.first
            update.configuration = OwnerUpdateIOS.configuration(of: controller, view: view, tabs: tabs)
        }
        update.regions = ReservedRegions.all(of: view)?.map { documentRegion($0, of: view) }
        update.scrollFacts = sessionScrollFacts(in: view, controller: controller)
        return update
    }

    /// Native insets and guides of mounted box scrollers belonging to `view`'s session space (outside hosted owner blocks).
    private func sessionScrollFacts(in view: UIView, controller: UIViewController?) -> [OwnerUpdateWire.ScrollFact] {
        var facts: [OwnerUpdateWire.ScrollFact] = []
        for (id, node) in views {
            guard let sv = node.scrollView, sv.window === view.window, sv.isDescendant(of: view) else { continue }
            if let owner = ViewPresentation.controller(for: node, layout: true), owner !== controller { continue }
            facts.append(.init(view: id, geometry: OwnerUpdateIOS.scrollGeometry(of: sv)))
        }
        facts.sort { $0.view < $1.view }
        return facts
    }

    /// `region`, as `ReservedRegions.all(of: view)` gives it, where a person sees it in the document: its margins
    /// converted with its frame, so they scale with it under the agent's explicit size.
    package func documentRegion(_ region: ReservedRegions.Region, of view: UIView) -> OwnerUpdateWire.Region {
        let frame = region.frame.offsetBy(dx: view.bounds.minX, dy: view.bounds.minY)
        let whole = documentRect(frame, from: view), inner = documentRect(frame.inset(by: region.margins), from: view)
        let margins = OwnerUpdateWire.Edges(top: inner.minY - whole.minY, right: whole.maxX - inner.maxX, bottom: whole.maxY - inner.maxY, left: inner.minX - whole.minX)
        return .init(id: region.id, kind: region.kind, frame: whole, margins: margins, active: region.active)
    }

    /// `rect` in `view`'s coordinates (the window's for `nil`) where a person sees it in the document: in the viewport,
    /// less the page's origin, its scroll and margins (`viewportPoints`), scaled as the viewport is.
    package func documentRect(_ rect: CGRect, from view: UIView?) -> CGRect {
        viewportPoints(viewport.convert(rect, from: view))
    }

    /// How far the page's area `page` lies in from the view's edges `whole` on each edge where the view's safe area `safe`
    /// sets it in, all in one space: the session's margins, at most the safe-area inset there, 0 where the page reaches
    /// the view's edge, and 0 where something else sets it in past the safe area, as the keys do under `resizes-content`,
    /// since the band then lies beyond what ends the page and reach stops there (LLP 1123 D13). `scale` is the display's,
    /// whose half pixel is D9's tolerance.
    package static func margins(page: CGRect, whole: CGRect, safe: CGRect, scale: CGFloat) -> OwnerUpdateWire.Edges {
        let tolerance = 0.5 / max(1, scale)
        let inset = { (depth: CGFloat, band: CGFloat) in depth > max(0, band) + tolerance ? 0 : min(max(0, depth), max(0, band)) }
        return .init(top: inset(page.minY - whole.minY, safe.minY - whole.minY), right: inset(whole.maxX - page.maxX, whole.maxX - safe.maxX),
                     bottom: inset(whole.maxY - page.maxY, whole.maxY - safe.maxY), left: inset(page.minX - whole.minX, safe.minX - whole.minX))
    }

    /// How far the unsafe area reaches into `document` on each edge, both in one space: `safe` is the safe area's
    /// rectangle. The safe area where the document takes the whole view, none where the document is already inside it.
    package static func band(document: CGRect, safe: CGRect) -> OwnerUpdateWire.Edges {
        let reach = { (depth: CGFloat, extent: CGFloat) in min(max(0, depth), extent) }
        return .init(top: reach(safe.minY - document.minY, document.height), right: reach(document.maxX - safe.maxX, document.width),
                     bottom: reach(document.maxY - safe.maxY, document.height), left: reach(safe.minX - document.minX, document.width))
    }
}
#endif
