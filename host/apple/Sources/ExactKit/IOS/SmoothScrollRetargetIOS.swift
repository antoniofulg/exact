// Workaround: UIKit's `UIScrollView.setContentOffset(_:animated: true)` fixes its destination when the
// animation starts, so collapsing a large title, minimizing a vertical-bar header (iPhone Duo), or dropping
// a page filter bar mid-flight leaves UIKit's animation short of the authored CSS `scrollTop`/`scrollLeft`.
// Relying solely on UIKit's public API is the goal: delete this file and remove the call sites and helpers
// listed below once UIKit provides a public way to retarget a running scroll animation.
//
// How it works and adapts: while UIKit animates an authored smooth write, each settled change of the
// scroller's `adjustedContentInset` (after Exact's safe-area steps, never while a D14 rewrite is pending)
// shifts `contentOffset` by the destination delta inside `UIView.performWithoutAnimation`. On iOS/tvOS
// 27.0–27.1 this relies on measured, undocumented delta-based integration inside UIKit's scroll animator
// (`UIScrollView` and `UICollectionView`).
//
// Why layout-pass rewrites defer one main-queue turn (and why no platform event serves):
// - Shifting synchronously inside `layoutSubviews()` feeds Duo's 1:1 bar minimization back into Core
//   Animation's layout pass, spinning 58–174 layout passes inside Frame 1 and snapping the bar shut.
// - Draining on the animation's next `scrollViewDidScroll(_:)` was measured on Duo (iOS 27.1) and iPhone
//   18 Pro (iOS 27.0): on iPhone 18 Pro, waiting for Frame N+1's `UIAnimator` tick leaves a full display
//   frame after Frame N's `layoutSubviews()` inset drop, exposing a `-33` to `-59 pt` CSS `scrollTop`
//   reversal to any `CADisplayLink` registered before the animation (including Exact's `FrameClock`) across
//   all 8 claimed large-title variants (`claimed-auto-140`, `claimed-never-140`, `bare-300`, `subtitle-140`,
//   `pinned-search-140`, `extra-safe-140`, `manual-scope-140`, `grouped-300`); on Duo `0 -> 5` it also
//   took 101 samples (vs 74 with one async turn) while still needing the bounded fallback.
// - One coalesced `DispatchQueue.main.async` (scoped by `fromLayout` and a sticky `needsDefer` flag so
//   `.never` rewrites and `SafeAreaSteps.after` deduplication cannot bypass deferral) exits `layoutSubviews()`
//   cleanly with zero layout spin, needs no `scrollViewDidScroll` hook, and keeps `0 -> 25`, `0 -> 140`,
//   `0 -> 300`, `claimed-never`, `GroupedCollectionView`, unfolded Duo (`180°`), `SearchScopeIOSTests`, and
//   all 8 claimed iPhone 18 Pro bar variants in one monotonic motion landing on target.
//
// To adapt dynamically if another OS version, device, or setting behaves differently:
// 1. After each shift on iOS/tvOS 17.4+, we check `sv.isScrollAnimating`; if UIKit stopped animating, we
//    stop shifting for the rest of this scroll and finish via bounded UIKit animated scrolls (`afterScrollAnimation`).
// 2. When UIKit's animation ends (`afterScrollAnimation`), if the port did not land at the live target, we
//    stop shifting and finish via bounded UIKit animated scrolls (up to 7 follow-up passes, matching instant
//    `writeScrollPosition`'s 8-pass fixed-point bound) until the port lands on the settled target.
// 3. On iOS/tvOS 17.0–17.3 (where `isScrollAnimating` is unavailable), we never shift and rely solely on
//    the bounded end check.
//
// Call sites and helpers outside this file (delete each if this file is removed):
// - `ScrollViewIOS.swift` (`SafeIndicators.hasPendingRewrite`, `ScrollView.hasPendingRewrite`)
// - `GroupedCollectionIOS.swift` (`GroupedCollectionView.hasPendingRewrite`)
// - `ScrollViewIOS.swift` (`NodeView.writeScrollPosition`): `SmoothScrollRetarget.begin`
// - `ScrollViewIOS.swift` (`NodeView.scrollInsetMoved`): `SmoothScrollRetarget.insetsChanged`
// - `NodeExtrasIOS.swift` (`NodeView.afterScrollAnimation` setter): `SmoothScrollRetarget.end`
// - `ScrollInsetsIOS.swift` (`ScrollInsetsIOS.write` `fromLayout`, `NodeView.restoreScrollOffset`):
//   `SmoothScrollRetarget.withLayoutRewrite`, `SmoothScrollRetarget.rewriteSettled`, `SmoothScrollRetarget.offsetShifted`
#if os(iOS) || os(tvOS)
import UIKit

enum SmoothScrollRetarget {
    private final class Flight {
        weak var node: NodeView?
        weak var scroll: UIScrollView?
        let incarnation: UInt64
        let afterToken: UInt64
        let left: Double?
        let top: Double?
        /// Native offset UIKit's running animation is headed toward, updated by each applied shift.
        var destination: CGPoint
        /// Sticky flag set when an inset change arrives while a D14 rewrite is pending, inside a layout-pass
        /// rewrite (`layoutRewriteDepth > 0`), or re-entrantly during our own shift, so `SafeAreaSteps.after`
        /// deduplication can never overwrite it back to synchronous execution.
        var needsDefer = false
        /// Set when an inset change was parked for a pending D14 rewrite so `rewriteSettled` resumes it even
        /// if `contentInset` itself did not change.
        var waitingForRewrite = false
        /// Coalesces `DispatchQueue.main.async` dispatch after a layout-pass rewrite or re-entrant shift.
        var asyncScheduled = false
        /// Re-entrancy guard around our `contentOffset` write: a nested inset change sets `needsDefer = true`
        /// and schedules one next-turn recheck instead of shifting synchronously; nested `rewriteSettled` and
        /// `offsetShifted` calls during the write are skipped.
        var shifting = false

        init(node: NodeView, scroll: UIScrollView, afterToken: UInt64, left: Double?, top: Double?, initial: CGPoint) {
            self.node = node
            self.scroll = scroll
            self.incarnation = node.incarnation
            self.afterToken = afterToken
            self.left = left
            self.top = top
            self.destination = initial
        }
    }

    /// Keyed by `ObjectIdentifier(scrollView)`. Empty whenever no smooth `scrollTop`/`scrollLeft` write is in flight.
    nonisolated(unsafe) private static var flights: [ObjectIdentifier: Flight] = [:]
    /// Nesting depth of layout-pass D14 rewrites (`ScrollInsetsIOS.write(..., fromLayout: true)`).
    nonisolated(unsafe) private static var layoutRewriteDepth = 0

    /// Number of currently tracked flights (empty when idle; read by tests).
    static var activeFlightCount: Int { flights.count }

    /// Looks up `sv`'s flight only if its weak scroller reference is the exact same object (preventing
    /// `ObjectIdentifier` address reuse from attaching an old flight to a newly allocated scroll view).
    private static func liveFlight(for sv: UIScrollView) -> Flight? {
        guard !flights.isEmpty else { return nil }
        let key = ObjectIdentifier(sv)
        guard let flight = flights[key] else { return nil }
        if flight.scroll === sv { return flight }
        flights.removeValue(forKey: key)
        return nil
    }

    /// Starts tracking a newly launched UIKit animated scroll (`setContentOffset(initial, animated: true)`).
    /// Returns `false` if UIKit declined to animate (iOS/tvOS 17.4+ `!isScrollAnimating`), leaving no state behind.
    @discardableResult
    static func begin(for node: NodeView, in sv: UIScrollView, left: Double?, top: Double?, initial: CGPoint) -> Bool {
        end(sv)
        if #available(iOS 17.4, tvOS 17.4, *), !sv.isScrollAnimating { return false }
        // Arm the bounded end check (serves both dynamic fallbacks and iOS/tvOS 17.0–17.3).
        // Assigning `afterScrollAnimation` also invokes `end(sv)` through its setter before inserting below.
        node.afterScrollAnimation = { [weak node, weak sv] in
            guard let node, let sv else { return nil }
            return finishCheck(for: node, in: sv, left: left, top: top, remaining: 7)
        }
        guard #available(iOS 17.4, tvOS 17.4, *) else { return true }
        // Prune any stale entries (deallocated, detached, or no longer animating) before inserting.
        if !flights.isEmpty {
            flights = flights.filter { _, other in
                guard let scroll = other.scroll else { return false }
                return validNode(for: other, on: scroll) != nil
            }
        }
        let token = node.extras?.afterScrollToken ?? 0
        flights[ObjectIdentifier(sv)] = Flight(node: node, scroll: sv, afterToken: token, left: left, top: top, initial: initial)
        return true
    }

    /// Stops tracking `sv` (called from `NodeView.afterScrollAnimation`'s setter on every end or cancel path).
    static func end(_ sv: UIScrollView) {
        guard !flights.isEmpty else { return }
        let key = ObjectIdentifier(sv)
        if let flight = flights[key], flight.scroll === sv || flight.scroll == nil {
            flights.removeValue(forKey: key)
        }
    }

    /// Scopes a layout-pass `ScrollInsetsIOS.write` so any inset change it causes defers one turn out of layout.
    static func withLayoutRewrite(_ fromLayout: Bool, _ body: () -> Void) {
        guard fromLayout else { return body() }
        layoutRewriteDepth += 1
        defer { layoutRewriteDepth -= 1 }
        body()
    }

    /// Called when `sv.adjustedContentInset` changes (`NodeView.scrollInsetMoved`).
    static func insetsChanged(on sv: UIScrollView) {
        guard !flights.isEmpty else { return }
        guard #available(iOS 17.4, tvOS 17.4, *) else { return }
        guard let flight = liveFlight(for: sv) else { return }
        if (sv as? any SafeIndicators)?.hasPendingRewrite == true {
            flight.waitingForRewrite = true
            flight.needsDefer = true
            return
        }
        if layoutRewriteDepth > 0 || flight.shifting {
            flight.needsDefer = true
        }
        scheduleAfterStepping(flight, on: sv)
    }

    /// Called at the end of `ScrollInsetsIOS.write` (inside `SafeAreaSteps.stepping`) so a shift parked for
    /// `hasPendingRewrite` still runs even when D14 kept `contentInset` unchanged during a collapsing-bar layout.
    static func rewriteSettled(on sv: UIScrollView) {
        guard !flights.isEmpty else { return }
        guard #available(iOS 17.4, tvOS 17.4, *) else { return }
        guard let flight = liveFlight(for: sv), flight.waitingForRewrite, !flight.shifting else { return }
        flight.waitingForRewrite = false
        if layoutRewriteDepth > 0 { flight.needsDefer = true }
        scheduleAfterStepping(flight, on: sv)
    }

    /// Called when `NodeView.restoreScrollOffset` shifts `sv.contentOffset` by a screen-origin move during a
    /// live animation, keeping `destination` synchronized with UIKit's carried destination.
    static func offsetShifted(by shift: CGPoint, on sv: UIScrollView) {
        guard !flights.isEmpty, shift != .zero else { return }
        guard #available(iOS 17.4, tvOS 17.4, *) else { return }
        guard let flight = liveFlight(for: sv), !flight.shifting else { return }
        flight.destination.x += shift.x
        flight.destination.y += shift.y
        if layoutRewriteDepth > 0 || (sv as? any SafeIndicators)?.hasPendingRewrite == true {
            flight.needsDefer = true
        }
        scheduleAfterStepping(flight, on: sv)
    }

    @available(iOS 17.4, tvOS 17.4, *)
    private static func scheduleAfterStepping(_ flight: Flight, on sv: UIScrollView) {
        SafeAreaSteps.after(sv) { [weak sv] in
            guard let sv, let current = liveFlight(for: sv), current === flight else { return }
            if current.needsDefer || layoutRewriteDepth > 0 {
                current.needsDefer = false
                guard !current.asyncScheduled else { return }
                current.asyncScheduled = true
                // Exit `layoutSubviews` before shifting `contentOffset` so Core Animation does not spin
                // repeated layout passes inside one frame while Duo's header minimizes.
                DispatchQueue.main.async { [weak sv] in
                    current.asyncScheduled = false
                    guard let sv, liveFlight(for: sv) === current else { return }
                    applyShift(current, on: sv)
                }
            } else {
                applyShift(current, on: sv)
            }
        }
    }

    @available(iOS 17.4, tvOS 17.4, *)
    private static func applyShift(_ flight: Flight, on sv: UIScrollView) {
        guard liveFlight(for: sv) === flight, !flight.shifting else { return }
        if (sv as? any SafeIndicators)?.hasPendingRewrite == true {
            flight.waitingForRewrite = true
            flight.needsDefer = true
            return
        }
        guard let node = validNode(for: flight, on: sv) else {
            end(sv)
            return
        }
        let wanted = node.scrollTarget(in: sv, left: flight.left, top: flight.top)
        let dx = flight.left != nil ? wanted.x - flight.destination.x : 0
        let dy = flight.top != nil ? wanted.y - flight.destination.y : 0
        guard !PixelGrid.same(dx, 0, in: sv) || !PixelGrid.same(dy, 0, in: sv) else { return }

        let i = sv.adjustedContentInset
        let minX = -i.left, maxX = max(minX, sv.contentSize.width + i.right - sv.bounds.width)
        let minY = -i.top, maxY = max(minY, sv.contentSize.height + i.bottom - sv.bounds.height)
        let old = sv.contentOffset
        let nextX = dx == 0 ? old.x : (dx > 0 ? min(old.x + dx, max(old.x, maxX)) : max(old.x + dx, min(old.x, minX)))
        let nextY = dy == 0 ? old.y : (dy > 0 ? min(old.y + dy, max(old.y, maxY)) : max(old.y + dy, min(old.y, minY)))
        let appliedX = nextX - old.x, appliedY = nextY - old.y
        guard !PixelGrid.same(appliedX, 0, in: sv) || !PixelGrid.same(appliedY, 0, in: sv) else { return }

        flight.destination.x += appliedX
        flight.destination.y += appliedY
        flight.shifting = true
        UIView.performWithoutAnimation {
            ScrollView.writingOffset { sv.contentOffset = CGPoint(x: nextX, y: nextY) }
        }
        flight.shifting = false

        // Dynamic adaptation: if UIKit stopped animating on our offset write (without synchronously ending
        // via `scrollViewDidEndScrollingAnimation`, which would already have removed `flight`), stop shifting
        // for the rest of this scroll and let the bounded `afterScrollAnimation` fallback finish to target.
        if liveFlight(for: sv) === flight, !sv.isScrollAnimating {
            end(sv)
            node.scrollViewDidEndScrollingAnimation(sv)
        }
    }

    @available(iOS 17.4, tvOS 17.4, *)
    private static func validNode(for flight: Flight, on sv: UIScrollView) -> NodeView? {
        guard flight.scroll === sv,
              sv.window != nil,
              !sv.isTracking, !sv.isDragging, !sv.isDecelerating,
              !sv.isZooming, !sv.isZoomBouncing, !sv.isZoomAnimating,
              sv.isScrollAnimating,
              let node = flight.node,
              node.incarnation == flight.incarnation,
              node.scrollView === sv,
              node.authoredScrollAnimating,
              (node.extras?.afterScrollToken ?? 0) == flight.afterToken,
              node.presenter?.elementScrolls.revealing(sv) == nil,
              node.presenter?.collections.drivesOffset(node.id) != true else { return nil }
        return node
    }

    /// End check invoked once UIKit finishes its scroll animation (`afterScrollAnimation`).
    /// Always keeps mid-flight shifting disabled for this scroll; if the port ended off target, returns the live
    /// target and re-arms up to `remaining` passes so dynamic fallbacks (and iOS/tvOS 17.0–17.3) converge on target.
    private static func finishCheck(for node: NodeView, in sv: UIScrollView, left: Double?, top: Double?, remaining: Int) -> CGPoint? {
        end(sv)
        // Inside `scrollViewDidEndScrollingAnimation`, `isScrollAnimating` is still true for the finishing
        // animation; check user/zoom motion here (`ScrollEndIOS` checks `scrollsItself` on the next turn).
        guard sv.window != nil,
              !sv.isTracking, !sv.isDragging, !sv.isDecelerating,
              !sv.isZooming, !sv.isZoomBouncing else { return nil }
        let next = node.scrollTarget(in: sv, left: left, top: top)
        guard !PixelGrid.same(next, sv.contentOffset, in: sv) else { return nil }
        if remaining > 1 {
            node.afterScrollAnimation = { [weak node, weak sv] in
                guard let node, let sv else { return nil }
                return finishCheck(for: node, in: sv, left: left, top: top, remaining: remaining - 1)
            }
        }
        return next
    }
}
#endif
