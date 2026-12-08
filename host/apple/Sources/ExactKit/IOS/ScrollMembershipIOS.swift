#if os(iOS) || os(tvOS)
import UIKit

/// A subsystem's membership beneath each scroller. Geometry does not change
/// ancestry; attachment and changes to the subsystem's members invalidate it.
final class ScrollMembership {
    static var epoch: UInt64 = 0
    private struct Entry {
        weak var owner: UIView?
        let epoch: UInt64
        let contains: Bool
    }
    private var entries: [ObjectIdentifier: Entry] = [:]
    private var epoch = ScrollMembership.epoch

    func contains(
        _ owner: UIView,
        members: @autoclosure () -> [UIView],
        test: (UIView, UIView) -> Bool = { $0.isDescendant(of: $1) }
    ) -> Bool {
        if epoch != Self.epoch {
            entries.removeAll(keepingCapacity: true)
            epoch = Self.epoch
        }
        let key = ObjectIdentifier(owner)
        if let entry = entries[key], entry.owner === owner, entry.epoch == Self.epoch { return entry.contains }
        let found = members().contains { test($0, owner) }
        entries[key] = Entry(owner: owner, epoch: Self.epoch, contains: found)
        return found
    }
}

extension Presenter {
    func noteFixedGradient(_ node: NodeView, fixed: Bool) {
        guard fixedGradients.contains(node) != fixed else { return }
        if fixed { fixedGradients.add(node) } else { fixedGradients.remove(node) }
        ScrollMembership.epoch &+= 1
    }
    func gradientsMove(in scroll: UIScrollView) -> Bool {
        guard fixedGradients.count > 0 else { return false }
        return gradientScrolls.contains(scroll, members: fixedGradients.allObjects)
    }
    func noteIntersectNode(_ node: NodeView, listening: Bool) {
        guard intersectNodes.contains(node) != listening else { return }
        if listening { intersectNodes.add(node) } else { intersectNodes.remove(node) }
        ScrollMembership.epoch &+= 1
    }
    func intersectionsMove(in id: UInt32?) -> Bool {
        guard intersectNodes.count > 0 else { return false }
        guard let id else { return !intersectNodes.allObjects.isEmpty }
        guard let owner = views[id], owner.scrollView != nil else { return false }
        return intersectScrolls.contains(owner, members: intersectNodes.allObjects) { member, scroller in
            scrollsInside(member, owner: scroller)
        }
    }
    /// Whether `view` scrolls with `owner`, following grouped-list logical
    /// parents so rows sent home under the hidden scroll view or carried into
    /// a detached cell before `willDisplay` still belong to their list.
    private func scrollsInside(_ view: UIView, owner: UIView) -> Bool {
        var current = groupedLists?.logicalParent(of: view) ?? view.superview
        while let parent = current {
            if parent === owner { return true }
            current = groupedLists?.logicalParent(of: parent) ?? parent.superview
        }
        return false
    }
}

extension ScrollView {
    package override func didMoveToSuperview() {
        super.didMoveToSuperview()
        ScrollMembership.epoch &+= 1
        NodeView.scrollLayoutEpoch &+= 1
    }
}

#endif
