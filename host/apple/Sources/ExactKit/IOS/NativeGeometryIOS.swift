#if os(iOS) || os(tvOS)
import UIKit

/// Publishes native presentation movement independently of runner input.
package final class NativeGeometry {
    private weak var presenter: Presenter?
    private var pending = false
    private var fresh = true
    private struct Box: Equatable {
        let id: UInt32
        let frame: CGRect
        let clip: CGRect?
    }
    private var boxes: [Box] = []
    private var modal: Int?
    private var backdrop: Box?
    init(_ presenter: Presenter) { self.presenter = presenter }

    func reset() {
        FrameClock.shared.drop(self)
        pending = false; fresh = true; boxes = []; modal = nil; backdrop = nil
    }

    /// Native containers animate above authored nodes. Their presentation layers
    /// carry the current position; authored transforms remain the runner's.
    package static func convert(_ rect: CGRect, from source: UIView, to destination: UIView) -> CGRect {
        guard animates(source.layer) || animates(destination.layer),
              let from = source.layer.presentation(), let to = destination.layer.presentation() else {
            return source.convert(rect, to: destination)
        }
        return from.convert(rect, to: to)
    }

    /// A native clip changes size as well as position during UIKit animations.
    package static func bounds(of source: UIView, in destination: UIView) -> CGRect {
        guard animates(source.layer) || animates(destination.layer),
              let from = source.layer.presentation(), let to = destination.layer.presentation() else {
            return source.convert(source.bounds, to: destination)
        }
        return from.convert(from.bounds, to: to)
    }

    /// A native modal surface accepts input only within its visible,
    /// enabled ancestors. Dialog CSS does not gate its sibling backdrop, and
    /// an authored node gates it as its hit test does (`NodeView.hitTest`):
    /// not by its opacity, which changes painting only, and beyond its box
    /// only on an axis its overflow clips.
    package static func hitRegion(of source: UIView, in destination: UIView) -> CGRect? {
        guard source.window != nil else { return nil }
        var rect = bounds(of: source, in: destination), at: UIView? = source
        while let view = at {
            guard !view.isHidden, view.isUserInteractionEnabled, let reach = reach(of: view, in: destination, within: rect) else { return nil }
            rect = rect.intersection(reach)
            at = view.superview
        }
        return rect.isNull || rect.isEmpty ? nil : rect
    }

    /// Where a view's hit test reaches its subviews, as much of `rect` as it does, or nil where it takes no touch: a
    /// UIKit view's bounds, unless it is all but transparent; an authored node whatever its opacity, limited on each
    /// axis its overflow clips to its padding box (`NodeView.reachesChildren`) or a scroller's scroll view, drawn
    /// past its box by its outset
    private static func reach(of view: UIView, in destination: UIView, within rect: CGRect) -> CGRect? {
        guard let node = view as? NodeView else { return view.alpha > 0.01 ? bounds(of: view, in: destination) : nil }
        let x = (node.style["overflow_x"]?.string ?? "visible") != "visible", y = (node.style["overflow_y"]?.string ?? "visible") != "visible"
        guard x || y else { return rect }
        let outset = node.scrollOutset
        let local = node.scrollView == nil ? node.overflowPaddingBox
            : (node.surface?.frame ?? node.laidOutBox).inset(by: UIEdgeInsets(top: -outset.top, left: -outset.left, bottom: -outset.bottom, right: -outset.right))
        let box = convert(local, from: node, to: destination)
        var reach = rect
        if x { reach.origin.x = box.minX; reach.size.width = box.width }
        if y { reach.origin.y = box.minY; reach.size.height = box.height }
        return reach
    }

    /// UIKit's backdrop gestures exclude the presented view's hit bounds,
    /// even when the content's animated clip is smaller than that view.
    package static func sheetBackdrop(of presentation: UIPresentationController, in destination: UIView) -> (bounds: CGRect, excluding: CGRect?)? {
        guard let container = presentation.containerView, let presented = presentation.presentedView,
              let bounds = hitRegion(of: container, in: destination) else { return nil }
        return (bounds, presented.convert(presented.bounds, to: destination))
    }

    private static func isSpatialName(_ name: String) -> Bool {
        name.hasPrefix("position") || name.hasPrefix("bounds") || name.hasPrefix("transform")
    }

    private static func isSpatial(_ animation: CAAnimation, key: String) -> Bool {
        if isSpatialName(key) { return true }
        if let property = animation as? CAPropertyAnimation, let path = property.keyPath { return isSpatialName(path) }
        if let group = animation as? CAAnimationGroup {
            return (group.animations ?? []).contains { isSpatial($0, key: "") }
        }
        return false
    }

    /// Whether any non-`NodeView` layer between `layer` and its window has an in-flight spatial
    /// animation (`position`, `bounds`, or `transform`), read as `NativeCrop.moving` reads one.
    package static func animates(_ layer: CALayer) -> Bool {
        let now = CACurrentMediaTime()
        LayerMotion.pruneUnbegun(now: now)
        return animates(layer, now: now)
    }

    private static func animates(_ layer: CALayer, now: CFTimeInterval) -> Bool {
        var at: CALayer? = layer
        while let current = at {
            if current.delegate is UIWindow { break }
            if !(current.delegate is NodeView), let keys = current.animationKeys(), !keys.isEmpty {
                for key in keys {
                    if let animation = current.animation(forKey: key),
                       isSpatial(animation, key: key),
                       LayerMotion.inFlight(animation, on: current, key: key, now: now) {
                        return true
                    }
                }
            }
            at = current.superlayer
        }
        return false
    }

    private func followAnimations() {
        guard let presenter else { FrameClock.shared.drop(self); return }
        let routes = presenter.navigation.routeSurfaces.values.compactMap(\.viewIfLoaded)
        let surfaces = presenter.presentations(includingRetiring: true) + presenter.navigation.topLayerBoxes.map(\.view)
        let now = CACurrentMediaTime()
        LayerMotion.pruneUnbegun(now: now)
        let moving = (routes + surfaces).contains { $0.window != nil && Self.animates($0.layer, now: now) }
        guard moving else { FrameClock.shared.drop(self); return }
        FrameClock.shared.want(self, .navigationReveal, rate: FrameClock.full(on: presenter.viewport.window?.screen)) { [weak self] _ in
            guard let self, !pending, let presenter = self.presenter else { return }
            presenter.owners.publish()
            changed()
        }
    }

    package func changed() {
        guard !pending else { return }
        pending = true
        DispatchQueue.main.async { [weak self] in
            guard let self, let session = presenter?.session, session.state == .ready else {
                if let self { pending = false; FrameClock.shared.drop(self) }
                return
            }
            session.afterBootOwner { session.whenIdle(bound: true, { [weak self, weak session] in
                guard let self else { return }
                pending = false
                guard let session, session.state == .ready else { FrameClock.shared.drop(self); return }
                guard let presenter, !presenter.applying, !Owner.shared.isServingMain, !session.runtime.held else { changed(); return } // (held: after the reset, its caches and frame clock untouched: ResetGate)
                followAnimations()
                let shown = presenter.openTopLayer
                let now = shown.frames.map { Box(id: $0.0, frame: $0.1, clip: $0.2) }
                let region = shown.backdrop.map { Box(id: $0.0, frame: $0.1, clip: $0.2) }
                guard fresh || boxes != now || modal != shown.modal || backdrop != region else { return }
                fresh = false; boxes = now; modal = shown.modal; backdrop = region
                // Runtime.on samples the top layer before the pump; its emit wakes intersections.
                session.applyUnlessEmpty(session.runtime.pump(now: session.now()))
            }, cancelled: { [weak self] in self?.pending = false }) }
        }
    }
}
#endif
