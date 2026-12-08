#if os(iOS) || os(tvOS)
import ObjectiveC
import UIKit

/// An owner's enclosing corner container's rounded corners as UIKit gives them (LLP 1123 D8, D10),
/// which the kernel places each box against for its corner variants. UIKit names no radius on a
/// screen, a trait collection, or a scene: a view with a container-concentric corner configuration
/// reports its own, and one filling the window or a presented sheet/popover card reports that
/// container's corners. Each measured container holds one such view, clear and behind its others,
/// made on first owner sample.
package enum WindowCornersIOS {
    nonisolated(unsafe) private static var key: UInt8 = 0

    /// The window's size and its corner radii, top left, top right, bottom right, bottom left; `nil` before iOS 26.
    package static func corners(of window: UIWindow) -> OwnerUpdateWire.Corners? {
        guard #available(iOS 26.0, tvOS 26.0, *) else { return nil }
        let reader = reader(in: window)
        if reader.frame != window.bounds { reader.frame = window.bounds }
        reader.layoutIfNeeded()
        let radii = [UIRectCorner.topLeft, .topRight, .bottomRight, .bottomLeft].map { reader.effectiveRadius(corner: $0) }
        return OwnerUpdateWire.Corners(size: window.bounds.size, radii: radii)
    }

    /// The enclosing corner container's origin, size, and radii in `window` coordinates for
    /// `controller`; `nil` before iOS 26. Presented sheets and popovers adapt corners against their
    /// presentation card's own container-concentric corners rather than the display's corners, while
    /// unpresented routes, fullscreen modals, and split columns adapt against the window's corners.
    package static func corners(for controller: UIViewController?, in window: UIWindow) -> OwnerUpdateWire.Corners? {
        guard #available(iOS 26.0, tvOS 26.0, *) else { return nil }
        guard let container = presentedContainer(for: controller, in: window) else {
            return corners(of: window)
        }
        let reader = reader(in: container)
        if reader.frame != container.bounds { reader.frame = container.bounds }
        reader.layoutIfNeeded()
        let rect = container.convert(container.bounds, to: window)
        let sx = container.bounds.width > 0 ? rect.width / container.bounds.width : 1
        let sy = container.bounds.height > 0 ? rect.height / container.bounds.height : 1
        let scale = min(sx, sy)
        let radii = [UIRectCorner.topLeft, .topRight, .bottomRight, .bottomLeft].map {
            reader.effectiveRadius(corner: $0) * scale
        }
        return OwnerUpdateWire.Corners(origin: rect.origin, size: rect.size, radii: radii)
    }

    /// Whether `view` is a corner reader this file put in its container.
    package static func isReader(_ view: UIView) -> Bool {
        view.superview.flatMap { objc_getAssociatedObject($0, &key) as? UIView } === view
    }

    private static func presentedContainer(for controller: UIViewController?, in window: UIWindow) -> UIView? {
        guard let controller else { return nil }
        for ancestor in sequence(first: controller, next: \.parent) where ancestor.presentingViewController != nil {
            guard let view = ancestor.viewIfLoaded, view !== window, view.window === window else { return nil }
            switch ancestor.modalPresentationStyle {
            case .pageSheet, .formSheet, .popover, .automatic:
                return view
            default:
                return nil
            }
        }
        return nil
    }

    @available(iOS 26.0, tvOS 26.0, *)
    private static func reader(in container: UIView) -> UIView {
        if let reader = objc_getAssociatedObject(container, &key) as? UIView, reader.superview === container { return reader }
        let reader = UIView(frame: container.bounds)
        reader.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        reader.isUserInteractionEnabled = false
        reader.accessibilityElementsHidden = true
        reader.cornerConfiguration = .corners(radius: .containerConcentric())
        container.insertSubview(reader, at: 0)
        objc_setAssociatedObject(container, &key, reader, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        return reader
    }
}
#endif
