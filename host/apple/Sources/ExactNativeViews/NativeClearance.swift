// A native view's clearance and lent scroll views (LLP 1123 D15): what is still owed in the view after
// reach, written to its own controller's `additionalSafeAreaInsets` as Exact's tagged contribution
// beside the app's, where its declaration consents, and the scroll views it lends, which D14's writer
// writes; both given back before the controller moves, the module resets the view or the view goes.
#if os(iOS) || os(tvOS)
import ExactKit
import UIKit

extension NativeViews {
    /// Clear `owed` in node `id`'s native view, in the view's own coordinates, through its
    /// controller, where its declaration consents and it has one; whether it did. `syncSafeArea`
    /// writes the same from the kernel's terms; tests call this directly.
    @discardableResult
    package func clear(_ id: UInt32, owed: UIEdgeInsets) -> Bool {
        guard let entry = entries[id], entry.safeArea?.adjustsAdditionalSafeAreaInsets == true, let controller = entry.screen else { return false }
        ContributionsIOS.of(controller).write(Self.clearance(of: id), owed)
        return true
    }

    /// Give back what the host wrote and borrowed for `entry`'s view, its clearance and its lent
    /// scroll views' properties, then run its declaration's release.
    func releaseSafeArea(_ entry: NativeEntry) {
        guard let declared = entry.safeArea else { return }
        if let controller = entry.screen, let ledger = ContributionsIOS.existing(on: controller) {
            ledger.write(Self.clearance(of: entry.id), .zero)
        }
        entry.lent.forEach { $0.release() }
        declared.release()
    }

    /// The scroll views node `id`'s native view lends, which `syncSafeArea` writes through D14's writer.
    package func lent(of id: UInt32) -> [LentScrollIOS] { entries[id]?.lent ?? [] }

    /// Applies D15 safe-area clearance and lent scroll view writes for `owner` from the kernel's
    /// `nativeTerms` (LLP 1123 D15), or releases them when `terms` is `nil`.
    func syncSafeArea(_ owner: NodeView, terms: ScrollTerms?) {
        guard let entry = entries[owner.id] else { return }
        guard let terms else {
            if let controller = entry.screen, let ledger = ContributionsIOS.existing(on: controller) {
                ledger.write(Self.clearance(of: entry.id), .zero)
            }
            entry.lent.forEach { $0.release() }
            return
        }
        guard owner.window != nil,
              let ownerController = ViewPresentation.controller(for: owner, layout: true),
              let ownerView = (ownerController as? any RouteSurface)?.surface ?? ownerController.viewIfLoaded else { return }
        for (i, lent) in entry.lent.enumerated() {
            let anchor = i < (entry.safeArea?.scrollViews.count ?? 0) ? entry.safeArea?.scrollViews[i].anchor : nil
            let policyNode = anchor.flatMap { id in owner.presenter?.views.values.first { $0.props["id"] == id } } ?? owner
            let refused = lent.list(policyNode.style)
            for word in refused {
                session?.log("safe-area: refused -exact-list-section-insets-reference \"\(word)\" on native view \(entry.name)")
            }
            lent.write(in: ownerView, terms: terms, rows: .init(style: policyNode.style))
        }
        if entry.safeArea?.adjustsAdditionalSafeAreaInsets == true,
           let controller = entry.screen, let view = controller.viewIfLoaded, view.window != nil {
            let band = ownerView.ordinaryBand.map { ScrollInsetsIOS.band(of: view, in: ownerView, insets: $0) }
                ?? ScrollInsetsIOS.band(of: view, in: ownerView)
            let containers = terms.container(band: band)
            let ownEffect = ContributionsIOS.existing(on: controller)?.effect(of: Self.clearance(of: entry.id)) ?? .zero
            let inherited = [
                max(0, view.safeAreaInsets.top - ownEffect.top),
                max(0, view.safeAreaInsets.right - ownEffect.right),
                max(0, view.safeAreaInsets.bottom - ownEffect.bottom),
                max(0, view.safeAreaInsets.left - ownEffect.left),
            ]
            let owed = (0..<4).map { e in max(0, max(containers[e], terms.keyboard[e], 0) - inherited[e]) }
            clear(entry.id, owed: UIEdgeInsets(top: owed[0], left: owed[3], bottom: owed[2], right: owed[1]))
        }
    }

    private static func clearance(of id: UInt32) -> ContributionsIOS.Identity { .init(node: id, operation: .nativeViewInsets) }
}
#endif
