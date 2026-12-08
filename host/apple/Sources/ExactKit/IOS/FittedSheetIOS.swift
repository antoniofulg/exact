// @ref LLP 1123 D7 — fitted-sheet transaction on iOS.
// UIKit stays in charge of the sheet: each sample it gives decides one candidate in D9's private
// copy (`Kernel::step_owner_fit`), the custom detent's resolver reads only the cached value, and
// publication sends the accepted stop's allocation, unsettled flag, and carried trial inputs once.
#if os(iOS)
import UIKit

/// What `OwnersIOS.take()` should publish for a sheet owner (LLP 1123 D7).
package enum FittedPublication {
    /// First presentation's transaction has not ended yet: keep pending (or keep last block if already placed).
    case waitFirst
    /// A later transaction is stepping across UIKit samples: keep the last accepted layout.
    case holdLast
    /// Publish `block` and the live owner update, with optional one-shot `fitUnsettled` / `fitAdopt`.
    case publish(block: HostBlock, unsettled: Bool?, adopt: Bool?)
}

/// One sheet owner's multi-sample fitted transaction state (LLP 1123 D7).
@MainActor
package final class FittedSheetTransaction {
    /// Independent inputs that start a new fitted transaction when changed (LLP 1123 D7, "What starts
    /// one"). Strictly excludes candidate-dependent outputs (`bounds.height`, per-candidate bar frames,
    /// `presentationBottomSafeArea`, `windowMap`, detent drags, presentation motion, and `OwnersIOS.tell()`).
    package struct Inputs: Equatable {
        package var contentEpoch: UInt64
        package var nodeID: UInt32
        package var incarnation: UInt64
        package var presentation: String?
        package var detent: String?
        package var grabber: String?
        package var sizing: String?
        package var edgeAttached: String?
        package var widthFollows: String?
        package var barProp: String?
        package var extendedLayout: String?
        package var extendsUnderOpaqueBars: String?
        package var verticalBar: String?
        package var maximumQ: Int
        package var containerWidthQ: Int
        package var extraAboveQ: Int
        package var barHidden: Bool
        package var toolbarHidden: Bool
        package var liftedCovers: [UInt32]
        package var hClass: UIUserInterfaceSizeClass
        package var vClass: UIUserInterfaceSizeClass
        package var scaleQ: Int
        package var rtl: Bool
        package var contentSize: UIContentSizeCategory
        package var orientation: Int
        package var windowW: Int
        package var windowH: Int
        package var windowSafe: [Int]
        package var foldSignature: [Int]
        package var keyboardPolicy: String
        package var windowKeyboard: [Int]?
        package var windowKeyboardDocked: Bool
        package var minimumMargins: [Int]
        package var readableWidthQ: Int
        package var barRegions: [Int]
        package var externalTargets: [Int]

        package static func quantize(_ value: CGFloat) -> Int {
            value.isFinite ? Int((value * 64).rounded()) : 0
        }

        package init(
            presenter: Presenter,
            node: NodeView,
            detent: String?,
            grabber: String?,
            maximum: CGFloat,
            containerWidth: CGFloat,
            extraAbove: CGFloat = 0,
            barHidden: Bool,
            toolbarHidden: Bool,
            liftedCovers: [UInt32],
            controller: UIViewController,
            traits: UITraitCollection,
            rtl: Bool,
            window: UIWindow?
        ) {
            let q = Self.quantize
            let fold = presenter.fold
            let sessionView = presenter.session?.view
            let windowKeyboard = window.flatMap { KeyboardSampleIOS.existing(in: $0)?.sample }
            self.contentEpoch = presenter.owners.contentEpoch
            self.nodeID = node.id
            self.incarnation = node.incarnation
            self.presentation = node.props["navigationPresentation"]
            self.detent = detent
            self.grabber = grabber
            self.sizing = node.props["navigationSizing"]
            self.edgeAttached = node.props["navigationEdgeAttachedInCompactHeight"]
            self.widthFollows = node.props["navigationWidthFollowsPreferredContentSize"]
            self.barProp = node.props["navigationBar"]
            self.extendedLayout = node.props["navigationExtendedLayout"]
            self.extendsUnderOpaqueBars = node.props["navigationExtendsUnderOpaqueBars"]
            self.verticalBar = node.props["navigationVerticalBar"]
            self.maximumQ = q(maximum)
            self.containerWidthQ = q(containerWidth)
            self.extraAboveQ = q(extraAbove)
            self.barHidden = barHidden
            self.toolbarHidden = toolbarHidden
            self.liftedCovers = liftedCovers
            self.hClass = traits.horizontalSizeClass
            self.vClass = traits.verticalSizeClass
            self.scaleQ = q(traits.displayScale)
            self.rtl = rtl
            self.contentSize = traits.preferredContentSizeCategory
            self.orientation = window?.windowScene?.effectiveGeometry.interfaceOrientation.rawValue ?? 0
            self.windowW = q(window?.bounds.width ?? 0)
            self.windowH = q(window?.bounds.height ?? 0)
            let s = window?.safeAreaInsets ?? .zero
            self.windowSafe = [q(s.top), q(s.right), q(s.bottom), q(s.left)]
            var foldSig: [Int] = []
            foldSig.append(Int(fold.cols))
            foldSig.append(Int(fold.rows))
            for r in fold.rects {
                foldSig.append(q(r.minX)); foldSig.append(q(r.minY))
                foldSig.append(q(r.width)); foldSig.append(q(r.height))
            }
            if let window, let regions = ReservedRegions.all(of: window) {
                foldSig.append(regions.count)
                for r in regions {
                    foldSig.append(r.active ? 1 : 0)
                    foldSig.append(q(r.frame.minX)); foldSig.append(q(r.frame.minY))
                    foldSig.append(q(r.frame.width)); foldSig.append(q(r.frame.height))
                }
            }
            self.foldSignature = foldSig
            self.keyboardPolicy = presenter.keyboardPolicy
            self.windowKeyboard = windowKeyboard.map { k in
                [q(k.frame.minX), q(k.frame.minY), q(k.frame.width), q(k.frame.height)]
            }
            self.windowKeyboardDocked = windowKeyboard?.docked ?? false
            let minM = controller.systemMinimumLayoutMargins
            self.minimumMargins = [q(minM.top), q(minM.leading), q(minM.bottom), q(minM.trailing)]
            let readableHost = sessionView.flatMap { $0.window === window ? $0 : nil }
                ?? (window != nil ? controller.viewIfLoaded : nil)
            self.readableWidthQ = q(readableHost.map { ReadableWidthIOS.of(in: $0) } ?? 0)
            var barSig: [Int] = []
            if #available(iOS 27.1, *), let window {
                for r in OwnerUpdateIOS.barRegions(of: window) {
                    if let r {
                        barSig.append(1)
                        barSig.append(q(r.distance)); barSig.append(q(r.sides.0)); barSig.append(q(r.sides.1))
                    } else {
                        barSig.append(0)
                    }
                }
            }
            self.barRegions = barSig
            var targetSig: [Int] = []
            let externals: [UIView?] = [
                controller.presentingViewController?.viewIfLoaded,
                sessionView,
                window?.rootViewController?.viewIfLoaded,
                window,
            ]
            for v in externals {
                let t = OwnerUpdateIOS.target(v)
                targetSig.append(Int(truncatingIfNeeded: t.id))
                if let i = t.insets {
                    targetSig.append(1)
                    targetSig.append(q(i.top)); targetSig.append(q(i.right))
                    targetSig.append(q(i.bottom)); targetSig.append(q(i.left))
                } else {
                    targetSig.append(0)
                }
                if let f = t.frame {
                    targetSig.append(1)
                    targetSig.append(q(f.minX)); targetSig.append(q(f.minY))
                    targetSig.append(q(f.width)); targetSig.append(q(f.height))
                } else {
                    targetSig.append(0)
                }
            }
            self.externalTargets = targetSig
        }
    }

    package enum StepOutcome {
        case busy
        case refused
        case nextCandidate(CGFloat)
        case finished(value: CGFloat, natural: CGFloat, settled: Bool, changed: Bool)
    }

    /// Cached detent value read by UIKit's custom detent resolver (pure read; mutates nothing).
    package private(set) var cachedValue: CGFloat?
    /// Committed unrounded natural value used by terminal `fit-content` to drop static stops (LLP 1075.003 §9.11, D7).
    /// Never updated by intermediate unaccepted candidates.
    package private(set) var naturalValue: CGFloat?
    /// Last accepted value from a completed transaction; next transaction seeds from `min(acceptedValue, max)`.
    package private(set) var acceptedValue: CGFloat?
    /// Last maximum allocation height with no keyboard (`maximumDetentValue + below`), for `BlockAxis::AtMost`.
    package private(set) var basis: CGFloat = 0
    /// Whether the last finished transaction settled (`false` lists the owner in `exactSafeAreaUnsettled()`).
    package private(set) var settled = true
    /// Whether the sheet has finished its first presentation's transaction.
    package private(set) var hasAccepted = false
    /// Whether a multi-sample transaction is currently stepping across UIKit samples.
    package private(set) var running = false
    /// Whether the host invalidated detents and is waiting for UIKit's next layout sample.
    package var awaitingSample = false
    /// Whether the next `step(...)` starts a fresh kernel transaction (`reset = true`).
    private var needsReset = true
    /// Candidate detent value currently laid out by UIKit.
    package private(set) var currentCandidate: CGFloat = 0
    /// Independent inputs that produced the current accepted or running transaction.
    package private(set) var acceptedInputs: Inputs?
    /// Whether the sheet was resting at the fitted stop on the previous accepted/settled check.
    package var wasShowingFitted = false
    /// One-shot unsettled/adopt record pair queued for the next publication batch.
    package private(set) var pendingPublish: (unsettled: Bool, adopt: Bool)?
    /// Saved `pendingPublish` for rollback if `exact_host_covers` or `exact_view` is refused.
    private var rolledBackPublish: (unsettled: Bool, adopt: Bool)?

    /// Extra height added above the content by a dialog sheet's navigation bar (`0` for route sheets,
    /// whose navigation bar is already inside their owner's `safeAreaInsets.top`).
    package var extraAbove: CGFloat = 0
    /// `extraAbove` last reflected by UIKit's detent invalidation / accepted stop.
    private var lastDetentExtraAbove: CGFloat?
    private var acceptedExtraAbove: CGFloat?

    package init() {}

    /// Whether the runtime is currently serving a main-thread callback (so synchronous bridge calls must defer).
    package static var isServingMain: Bool { Owner.shared.isServingMain }

    /// Whether the sheet is currently being interactively dragged (on either `presentedView` or `containerView`).
    package static func isSheetDragging(_ sheet: UISheetPresentationController, rootView: UIView? = nil) -> Bool {
        let views: [UIView] = [sheet.presentedView, sheet.containerView, rootView].compactMap { $0 }
        for v in views {
            if v.gestureRecognizers?.contains(where: {
                $0 is UIPanGestureRecognizer && ($0.state == .began || $0.state == .changed)
            }) == true {
                return true
            }
        }
        return false
    }

    /// Pure read for UIKit's custom `.content` detent resolver (D7): never mutates layout, detents, or selection.
    package func detentValue(maximum: CGFloat) -> CGFloat {
        guard let cached = cachedValue, cached.isFinite else { return maximum }
        return min(max(0, cached + extraAbove), maximum)
    }

    /// Pure read for terminal `fit-content` static-stop membership (D7): committed unrounded natural value,
    /// or the accepted value when unsettled.
    package func membershipValue(maximum: CGFloat, above: CGFloat? = nil) -> CGFloat {
        guard let v = naturalValue ?? acceptedValue ?? cachedValue, v.isFinite else { return maximum }
        return min(max(0, v + (above ?? extraAbove)), maximum)
    }

    /// Start a new fitted transaction from `acceptedValue` (within `maximum`) or `maximum` on first presentation.
    /// Returns whether `cachedValue` moved from what UIKit last resolved (so the host must invalidate first).
    @discardableResult
    package func begin(inputs: Inputs, maximum: CGFloat, below: CGFloat) -> Bool {
        let prev = cachedValue
        let prevExtra = lastDetentExtraAbove
        let seed = acceptedValue.map { min(max(0, $0), maximum) } ?? maximum
        cachedValue = seed
        currentCandidate = seed
        lastDetentExtraAbove = extraAbove
        basis = maximum + below
        running = true
        needsReset = true
        awaitingSample = false
        acceptedInputs = inputs
        pendingPublish = nil
        rolledBackPublish = nil
        let valueMoved = prev.map { abs($0 - seed) > 0.001 } ?? false
        let extraMoved = prevExtra.map { abs($0 - extraAbove) > 0.001 } ?? false
        return valueMoved || extraMoved
    }

    /// Abort a running transaction cleanly (e.g. on refusal or retry cap).
    package func cancel() {
        running = false
        awaitingSample = false
        needsReset = true
        acceptedInputs = nil
    }

    /// Step the running transaction by ONE candidate against UIKit's current sample (`Kernel::step_owner_fit`).
    package func step(
        runtime: Runtime,
        view: UInt32,
        maximum: CGFloat,
        below: CGFloat,
        width: CGFloat,
        covers: [(UInt32, UInt32)],
        liveUpdate: OwnerUpdateIOS? = nil,
        shownFitted: Bool
    ) -> StepOutcome {
        guard !Owner.shared.isServingMain else {
            awaitingSample = false
            return .busy
        }
        let maxAlloc = max(0, maximum + below)
        basis = maxAlloc
        // Candidates carry no keyboard (`dismissed`, or `unreported` where the host reports none; D7).
        var candidateUpdate = liveUpdate ?? OwnerUpdateIOS()
        if case .shown = candidateUpdate.keyboard { candidateUpdate.keyboard = .dismissed }
        let block = HostBlock(width: .size(width), height: .atMost(maxAlloc))
        let result: Runtime.FitStepResult
        switch runtime.stepOwnerFit(
            view,
            candidate: currentCandidate,
            maximum: maximum,
            below: below,
            block: block,
            covers: covers,
            update: candidateUpdate.encode(),
            shownFitted: shownFitted,
            reset: needsReset
        ) {
        case .busy:
            awaitingSample = false
            return .busy
        case .refused:
            cancel()
            return .refused
        case .ok(let ok):
            result = ok
        }
        needsReset = false
        if result.done {
            let prevCached = cachedValue
            let prevNatural = naturalValue
            let prevAcceptedExtra = acceptedExtraAbove
            running = false
            awaitingSample = false
            hasAccepted = true
            settled = result.settled
            cachedValue = result.value
            acceptedValue = result.value
            naturalValue = result.natural
            currentCandidate = result.value
            acceptedExtraAbove = extraAbove
            lastDetentExtraAbove = extraAbove
            pendingPublish = (unsettled: !result.settled, adopt: shownFitted)
            let changed = (prevCached.map { abs($0 - result.value) > 0.001 } ?? true)
                || (prevNatural.map { abs($0 - result.natural) > 0.001 } ?? true)
                || (prevAcceptedExtra.map { abs($0 - extraAbove) > 0.001 } ?? false)
            return .finished(value: result.value, natural: result.natural, settled: result.settled, changed: changed)
        }
        // Intermediate unaccepted candidate: advance only the cached candidate value for UIKit's next sample,
        // never mutating committed `naturalValue` or live stops until accepted (LLP 1123 D7).
        cachedValue = result.value
        currentCandidate = result.value
        awaitingSample = true
        return .nextCandidate(result.value)
    }

    /// Consume any one-shot publication payload for `OwnersIOS.take()`, saving it for rollback on refusal.
    package func takePendingPublish() -> (unsettled: Bool, adopt: Bool)? {
        rolledBackPublish = pendingPublish
        let out = pendingPublish
        pendingPublish = nil
        return out
    }

    /// Restore a consumed publication payload when `exact_host_covers` or `exact_view` is refused.
    package func restorePendingPublish() {
        if let saved = rolledBackPublish, pendingPublish == nil {
            pendingPublish = saved
        }
        rolledBackPublish = nil
    }

    /// Confirm publication succeeded; drop rollback copy.
    package func commitPendingPublish() {
        rolledBackPublish = nil
    }
}

#endif
