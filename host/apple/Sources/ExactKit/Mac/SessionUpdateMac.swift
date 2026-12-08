// The session's update on AppKit (LLP 1123 D2): what the session view reports in the document's space, which the boxes
// outside every owner read, sampled from the same AppKit values as an owner's update (`OwnerUpdateMac`).
#if os(macOS)
import AppKit

extension Presenter {
    /// The session's update for the session view `view`, in the document's space as the kernel reads each field.
    ///
    /// The band is the session view's safe area, the title bar and toolbar over a full-size content view, in CSS pixels
    /// at the page's zoom: the page's viewport fills the view and fits nothing inside its safe area, so the document
    /// covers all of it. For the same reason the session has no margins on AppKit (LLP 1123 D13, D17). The chain and the
    /// relations are the view's, as an owner's are, the session view among them, and the configuration is its window's.
    /// AppKit has no software keyboard and no reserved regions, so neither is reported, nor a keyboard policy; no window
    /// map is reported, as on iOS.
    package func sessionUpdate(of view: NSView) -> SessionUpdateWire {
        var update = SessionUpdateWire()
        let context = OwnerUpdateMac.sessionContext(view)
        let zoom = max(viewport.magnification, 0.01), safe = view.safeAreaInsets
        update.band = .init(top: safe.top / zoom, right: safe.right / zoom, bottom: safe.bottom / zoom, left: safe.left / zoom)
        update.chain = context.chain
        update.relations = context.relations
        update.configuration = context.configuration
        if let window = view.window {
            update.chrome = OwnerUpdateMac.chrome(of: view, in: window)
            update.ownerMargins = OwnerUpdateMac.margins(of: view, less: [])
            let map = OwnerUpdateMac.map(of: view, in: window)
            update.windowMap = zoom == 1 ? map : CGAffineTransform(a: map.a * zoom, b: map.b * zoom, c: map.c * zoom, d: map.d * zoom, tx: map.tx, ty: map.ty)
            var facts: [OwnerUpdateWire.ScrollFact] = []
            for (id, node) in views {
                guard let sv = node.scroll, sv.window === window, sv.isDescendant(of: view),
                      !blocks.isInsideOwner(sv) else { continue }
                facts.append(.init(view: id, geometry: OwnerUpdateMac.scrollGeometry(of: sv)))
            }
            facts.sort { $0.view < $1.view }
            update.scrollFacts = facts
        }
        return update
    }
}
#endif
