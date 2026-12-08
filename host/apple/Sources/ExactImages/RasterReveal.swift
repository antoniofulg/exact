import Foundation
import QuartzCore
import ExactKit
import ExactCore
import CExact
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// Per-loader coordinator for LLP 1145 D6: affected-picture ready delivery,
/// one-allowance-per-frame accounting, scoped subtree layout, bounded 4 ms
/// sequence-checked barrier waits, and dev-build journaling.
final class RevealCoordinator {
    static let allowanceSeconds: Double = 0.004
    static let maxPictures = 16
    static let maxEncodedBytes = 512 * 1024
    static let maxSourcePixels: UInt64 = 1024 * 1024
    static let maxOutputPixels: UInt64 = 2 * 1024 * 1024
    static let waitFlag: UInt64 = UInt64(1) << 63
    static let seqMask: UInt64 = 0xFFFF_FFFF_FFFF

    struct WeakContainer {
        weak var view: NodeView?
    }

    var affectedViews = Set<UInt32>()
    private(set) var affectedSubtrees: [WeakContainer] = []
    private var subtreeIndex: [ObjectIdentifier: Int] = [:]
    var affectedAll = false

    /// Ready results taken from delivery cells for views outside the current
    /// reveal/affected pass, held until their normal wake reconcile turn.
    var stagedReady: [UInt64: NativeRasterLease] = [:]

    /// Unsubmitted-frame allowance state. Armed once on the first check that
    /// can delay this frame's publication (before any scoped layout), shared
    /// across takeovers in the same frame, and cleared once the frame submits.
    private var allowanceEnd: Double?
    private var allowanceFrameID: UInt64 = 0
    private var resetScheduled = false
    var frameWaitedPictures = 0
    var frameOutputPixels: UInt64 = 0

    /// Carried identity when a discrete-input reveal awaits a projection laid
    /// out on a later turn/frame (such as expanded split search results) or
    /// the first fill of a newly revealed list viewport.
    var carriedRevealID: UInt64 = 0
    var carriedSource: RevealSource?
    private var nextRevealID: UInt64 = 0

    /// Metrics exposed in `RasterLoader.diagnostics["reveal"]` for tests & §4.
    private(set) var waits = 0
    private(set) var lastWaitMs: Double = 0
    private(set) var lastWaitedCount = 0
    private(set) var lastLandedCount = 0
    private(set) var misses: [(view: UInt32, reason: String)] = []
    #if DEBUG
    var testReadyPixelScans = 0
    #endif

    func noteAffected(under root: NodeView?) {
        if let root {
            let identity = ObjectIdentifier(root)
            if let at = subtreeIndex[identity], affectedSubtrees[at].view === root { return }
            // A later view may reuse a released root's address within this batch.
            subtreeIndex[identity] = affectedSubtrees.count
            affectedSubtrees.append(WeakContainer(view: root))
        } else {
            affectedAll = true
        }
    }

    func takeStaged(_ request: UInt64) -> NativeRasterLease? {
        guard request != 0 else { return nil }
        return stagedReady.removeValue(forKey: request)
    }

    func hasStaged(_ request: UInt64) -> Bool {
        request != 0 && stagedReady[request] != nil
    }

    func beginOrTakeOverReveal(_ source: RevealSource) {
        nextRevealID &+= 1
        carriedRevealID = nextRevealID
        carriedSource = source
    }

    func clearCarriedReveal() {
        carriedRevealID = 0
        carriedSource = nil
    }

    /// Arm the single 4 ms frame allowance (clamped to frame deadline) if not
    /// already armed for this unsubmitted frame.
    func armAllowance(now: Double, deadline: Double?) -> Double {
        let frameID = RevealFrameClock.shared.frameID
        if frameID != allowanceFrameID {
            allowanceEnd = nil
            allowanceFrameID = frameID
            frameWaitedPictures = 0
            frameOutputPixels = 0
        }
        if let existing = allowanceEnd {
            return existing
        }
        let limit = min(now + Self.allowanceSeconds, deadline ?? .infinity)
        allowanceEnd = limit
        scheduleFrameReset(for: frameID)
        return limit
    }

    func resetFrameAllowance() {
        allowanceEnd = nil
        resetScheduled = false
        frameWaitedPictures = 0
        frameOutputPixels = 0
    }

    private func scheduleFrameReset(for frameID: UInt64) {
        guard !resetScheduled else { return }
        resetScheduled = true
        // Resets once the current run-loop turn's implicit transaction commits
        // (or on the next frame if CATransaction completion runs first).
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.resetScheduled = false
            if self.allowanceFrameID == frameID {
                self.allowanceEnd = nil
                self.frameWaitedPictures = 0
                self.frameOutputPixels = 0
            }
        }
    }

    func recordWait(ms: Double, waited: Int, landed: Int) {
        waits += 1
        lastWaitMs = ms
        lastWaitedCount = waited
        lastLandedCount = landed
    }

    func recordMiss(view: UInt32, reason: String, session: ExactSession?) {
        misses.append((view, reason))
        if misses.count > 64 { misses.removeFirst(misses.count - 64) }
        if let session {
            HostLog.note(session, "reveal sync miss view \(view): \(reason)")
        }
    }

    func clearBatchAffected() {
        affectedViews.removeAll()
        affectedSubtrees.removeAll()
        subtreeIndex.removeAll()
        affectedAll = false
    }

    func reset() {
        clearBatchAffected()
        stagedReady.removeAll()
        allowanceEnd = nil
        resetScheduled = false
        frameWaitedPictures = 0
        frameOutputPixels = 0
        clearCarriedReveal()
        misses.removeAll()
    }

    var diagnostics: [String: Any] {
        [
            "waits": waits,
            "lastWaitMs": lastWaitMs,
            "lastWaited": lastWaitedCount,
            "lastLanded": lastLandedCount,
            "misses": misses.map { ["view": $0.view, "reason": $0.reason] },
        ]
    }
}

extension RasterLoader {
    func affected(under root: NodeView) {
        reveal.noteAffected(under: root)
    }

    func cancelReveal(reason: String) {
        if reveal.carriedRevealID != 0 {
            reveal.clearCarriedReveal()
            detachRevealWork()
        }
    }

    /// Put already-ready pixels onto `view` inside `resized` (such as a
    /// collection view cell bound during UIKit commit) without forcing layout.
    func acceptReadyIfAvailable(_ view: NodeView) {
        reveal.affectedViews.insert(view.id)
        guard !destroyed, !paused, view.raster == nil,
              view.bounds.width > 0, view.bounds.height > 0,
              var item = interests[view.id], !item.delivered, item.failure == nil,
              view.loadGeneration == item.generation, view.presenter?.views[view.id] === view,
              Self.hasDestination(view) else { return }
        // A view parked off screen (`park`) takes its picture back only on
        // screen: laid out off screen, it would hold again the room it gave up.
        if item.parked {
            guard viewOrder(view).onScreen else { return }
            item.parked = false; interests[view.id] = item; unpark(view.id)
        }
        if item.request == 0, case (let metadata?, nil) = backend.metadata(item.source), !metadata.svg {
            let offered = requestedPixel(view, metadata)
            let hdr = Self.wantsHDR(view, metadata)
            let aspect = Self.svgAspect(view, metadata)
            if let plan = RasterDecodePlan.fit(metadata, pixel: offered, available: Int(budget), hdr: hdr, aspect: aspect) {
                let order = viewOrder(view)
                var demand = ExactRasterDemand()
                demand.view = UInt64(view.id); demand.view_generation = UInt64(item.generation)
                demand.source = item.source.id; demand.generation = item.source.id
                demand.width = UInt32(plan.width); demand.height = UInt32(plan.height)
                demand.priority = order.priority; demand.rank = order.rank
                demand.natural_width = UInt32(metadata.naturalSize.width)
                demand.natural_height = UInt32(metadata.naturalSize.height)
                demand.encoded_bytes = UInt64(metadata.encodedBytes)
                demand.header_bytes = UInt64(metadata.headerBytes)
                demand.stride = UInt64(plan.stride); demand.scratch_bytes = UInt64(plan.scratchBytes)
                demand.variant = plan.variant
                let submitted = submitDemand(demand)
                if submitted.request != 0 {
                    item.request = submitted.request; item.demand = demand
                    item.requestedPixel = offered; item.offeredPixel = offered
                    item.variant = plan.variant
                    item.decode = RasterDecodeKey(width: plan.width, height: plan.height, variant: plan.variant)
                    item.admissionDeferred = false
                    interests[view.id] = item
                }
            }
        }
        guard item.request != 0 else { return }
        let lease = reveal.takeStaged(item.request)
            ?? (exact_raster_status(id, item.request) == 4
                ? NativeRasterLease(exact_raster_take_ready(id, item.request))
                : nil)
        guard let lease else { return }
        var landed: [(view: NodeView, generation: Int, size: CGSize?)] = []
        var settled: [(view: NodeView, generation: Int?, failure: String?)] = []
        var deliveredPresenter: Presenter?
        acceptPixels(viewID: view.id, item: &item, view: view, lease: lease,
                     landed: &landed, settled: &settled, tookFor: &deliveredPresenter)
        if !landed.isEmpty || !settled.isEmpty || deliveredPresenter != nil {
            DispatchQueue.main.async { [weak self, landed, settled, weak deliveredPresenter] in
                self?.publish(landed, settled, presenter: deliveredPresenter)
            }
        }
    }

    /// Take ready pixels for laid-out views under `root` (or all affected
    /// views when `root == nil`) without forcing layout. Used for projections
    /// and transition destination snapshots before they show (LLP 1145 D6).
    func takeReadyPixels(under root: NodeView?) {
        guard !destroyed, !paused else { return }
        guard !reveal.stagedReady.isEmpty || !liveWants.isEmpty
            || interests.values.contains(where: { !$0.delivered && $0.failure == nil && $0.request != 0 }) else { return }
        #if DEBUG
        reveal.testReadyPixelScans &+= 1
        #endif
        var landed: [(view: NodeView, generation: Int, size: CGSize?)] = []
        var settled: [(view: NodeView, generation: Int?, failure: String?)] = []
        var tookFor: Presenter?
        let targetIDs = affectedInterestIDs(under: root)
        drainReadyDeliveries(accepting: targetIDs, landed: &landed, settled: &settled, tookFor: &tookFor)
        for viewID in targetIDs {
            acceptReadyForInterest(viewID, landed: &landed, settled: &settled, tookFor: &tookFor)
        }
        if !landed.isEmpty || !settled.isEmpty || tookFor != nil {
            DispatchQueue.main.async { [weak self, landed, settled, weak tookFor] in
                self?.publish(landed, settled, presenter: tookFor)
            }
        }
    }

    /// Outermost post-`Presenter.apply` hook (LLP 1145 D6).
    func finishBatchReveal(in session: ExactSession, cause: RevealSource?) {
        guard !destroyed, !paused else { reveal.clearBatchAffected(); return }
        // The batch's layout may have moved pictures off screen.
        picturesMoved()
        let affectedIDs = affectedInterestIDs(under: nil)
        let affectedContainers = reveal.affectedSubtrees.compactMap(\.view)
        let hadAffectedAll = reveal.affectedAll
        reveal.clearBatchAffected()

        var landed: [(view: NodeView, generation: Int, size: CGSize?)] = []
        var settled: [(view: NodeView, generation: Int?, failure: String?)] = []
        var tookFor: Presenter?
        defer {
            if !landed.isEmpty || !settled.isEmpty || tookFor != nil {
                DispatchQueue.main.async { [weak self, landed, settled, weak tookFor] in
                    self?.publish(landed, settled, presenter: tookFor)
                }
            }
        }

        // 1. Always take ready results from delivery cells first, freeing them
        //    and putting ready pixels on affected already-laid-out views.
        drainReadyDeliveries(accepting: affectedIDs, landed: &landed, settled: &settled, tookFor: &tookFor)
        for viewID in affectedIDs {
            acceptReadyForInterest(viewID, landed: &landed, settled: &settled, tookFor: &tookFor)
        }

        // 2. Decide whether this batch brings or continues a discrete-input reveal.
        if let cause {
            reveal.beginOrTakeOverReveal(cause)
        }
        guard reveal.carriedRevealID != 0 else { return }
        if session.revealState.scrolling {
            reveal.clearCarriedReveal()
            return
        }
        #if os(iOS) || os(tvOS)
        if Presenter.animationMayBeOpen || session.presenter.navigation.revealTransitionOpen {
            reveal.clearCarriedReveal()
            return
        }
        // If an expanded split projection is scheduled for a later turn/frame,
        // keep the reveal identity open without arming this frame's allowance yet.
        if session.presenter.navigation.hasPendingSplitProjection {
            return
        }
        #endif

        // Check whether any affected view or affected subtree holds `decoding="sync"`.
        let syncScope = collectSyncCandidates(affectedIDs: affectedIDs, containers: affectedContainers,
                                              all: hadAffectedAll, under: nil, presenter: session.presenter)
        guard !syncScope.syncViews.isEmpty || syncScope.needsContainerLayout else {
            // No sync pictures in this reveal; keep carried identity only if a
            // newly shown collection has not yet had its first fill.
            if !syncScope.hasUnfilledCollection { reveal.clearCarriedReveal() }
            return
        }

        runRevealWait(in: session, containers: affectedContainers, projectionRoot: nil,
                      initialSyncViews: syncScope.syncViews,
                      landed: &landed, settled: &settled, tookFor: &tookFor)
    }

    /// Expanded split search projection laid out on its own turn/frame, before
    /// the commit that first shows it (LLP 1145 D6).
    func presentProjection(_ root: NodeView, in session: ExactSession) {
        guard !destroyed, !paused else { return }
        var landed: [(view: NodeView, generation: Int, size: CGSize?)] = []
        var settled: [(view: NodeView, generation: Int?, failure: String?)] = []
        var tookFor: Presenter?
        defer {
            if !landed.isEmpty || !settled.isEmpty || tookFor != nil {
                DispatchQueue.main.async { [weak self, landed, settled, weak tookFor] in
                    self?.publish(landed, settled, presenter: tookFor)
                }
            }
        }
        let targetIDs = affectedInterestIDs(under: root)
        drainReadyDeliveries(accepting: targetIDs, landed: &landed, settled: &settled, tookFor: &tookFor)
        for viewID in targetIDs {
            acceptReadyForInterest(viewID, landed: &landed, settled: &settled, tookFor: &tookFor)
        }
        guard reveal.carriedRevealID != 0, !session.revealState.scrolling else { return }
        #if os(iOS) || os(tvOS)
        if Presenter.animationMayBeOpen || session.presenter.navigation.revealTransitionOpen {
            reveal.clearCarriedReveal()
            return
        }
        #endif
        let scope = collectSyncCandidates(affectedIDs: targetIDs, containers: [root],
                                          all: false, under: root, presenter: session.presenter)
        guard !scope.syncViews.isEmpty else {
            reveal.clearCarriedReveal()
            return
        }
        runRevealWait(in: session, containers: [root], projectionRoot: root,
                      initialSyncViews: scope.syncViews,
                      landed: &landed, settled: &settled, tookFor: &tookFor)
    }

    private func runRevealWait(in session: ExactSession, containers: [NodeView], projectionRoot: NodeView?,
                               initialSyncViews: [NodeView],
                               landed: inout [(view: NodeView, generation: Int, size: CGSize?)],
                               settled: inout [(view: NodeView, generation: Int?, failure: String?)],
                               tookFor: inout Presenter?) {
        let now = CACurrentMediaTime()
        let deadline = reveal.armAllowance(now: now, deadline: RevealFrameClock.shared.currentDeadline)
        if now >= deadline {
            for view in initialSyncViews where view.raster == nil {
                reveal.recordMiss(view: view.id, reason: "allowance spent", session: session)
            }
            reveal.clearCarriedReveal()
            return
        }

        // Scoped layout of the revealed subtree / compact search container so
        // visible cells are bound and views have frames, never during animation.
        let epochBefore = session.revealState.applyEpoch
        if projectionRoot == nil {
            #if os(iOS) || os(tvOS)
            if let searchContainer = session.presenter.navigation.compactSearchResultsContainer {
                searchContainer.layoutIfNeeded()
            }
            for container in containers {
                container.layoutIfNeeded()
            }
            #else
            for container in containers {
                container.layoutSubtreeIfNeeded()
            }
            #endif
        }
        // If scoped layout triggered presentation work of its own (such as a
        // geometry commit), give up the wait and let pictures land as usual.
        if session.revealState.applyEpoch != epochBefore {
            for view in initialSyncViews where view.raster == nil {
                reveal.recordMiss(view: view.id, reason: "layout triggered presentation", session: session)
            }
            reveal.clearCarriedReveal()
            return
        }
        guard !destroyed, !paused, !session.revealState.scrolling else {
            reveal.clearCarriedReveal()
            return
        }
        if CACurrentMediaTime() >= deadline {
            for view in initialSyncViews where view.raster == nil {
                reveal.recordMiss(view: view.id, reason: "deadline after layout", session: session)
            }
            reveal.clearCarriedReveal()
            return
        }

        // Re-collect on-screen `sync` views after scoped layout bound cells.
        let syncViews: [NodeView]
        if let projectionRoot {
            syncViews = collectSyncViews(under: [projectionRoot], affectedIDs: affectedInterestIDs(under: projectionRoot),
                                         all: false, presenter: session.presenter)
        } else {
            let refreshedIDs = Set(initialSyncViews.map(\.id)).union(reveal.affectedViews)
            syncViews = collectSyncViews(under: containers, affectedIDs: refreshedIDs,
                                         all: false, presenter: session.presenter)
        }
        reveal.affectedViews.removeAll()

        // Filter eligible pictures and register reveal interest before checking.
        var barrier: [UInt32: Int] = [:] // viewID -> loadGeneration
        var waitedTotal = 0
        var landedInWait = 0

        var ancestorCache: [ObjectIdentifier: RasterScrollTracker.AncestorOrder] = [:]
        let orderNow = CFAbsoluteTimeGetCurrent()
        for view in syncViews {
            guard view.raster == nil, view.presenter?.views[view.id] === view else { continue }
            guard let sourceName = view.imageSource, !sourceName.isEmpty, !sourceName.hasPrefix("symbol:") else { continue }
            guard Self.hasDestination(view) else { continue }
            let order = scrollTracker.viewOrder(view, cache: &ancestorCache, now: orderNow)
            guard order.onScreen else { continue }

            // Promote from ordinary `deferred` admission using the reveal header reserve.
            if let def = deferred[view.id], def.generation == view.loadGeneration, let resolver = def.resolver {
                if !pictures.isPackage(def.source) {
                    var snap = Self.snapshot(view, generation: def.generation, order: order)
                    snap.reveal = true
                    let want = RasterWant(snap)
                    if case .source(let src, let registered) = backend.acquire(def.source, resolver: resolver, order: order, want: want, reveal: true) {
                        deferred.removeValue(forKey: view.id)
                        backend.setHasDeferred(!deferred.isEmpty)
                        var interest = Interest(view: view, generation: def.generation, source: src, order: order,
                                                announced: def.announced, sizeReported: def.sizeReported, shown: def.shown)
                        if registered { interest.want = want; liveWants.insert(view.id) }
                        interests[view.id] = interest
                        timings.admitted(view.id)
                    }
                }
            }

            if pictures.isPackage(sourceName) {
                reveal.recordMiss(view: view.id, reason: "package picture", session: session); continue
            }
            guard var item = interests[view.id], item.generation == view.loadGeneration, !item.delivered else {
                if deferred[view.id] != nil {
                    reveal.recordMiss(view: view.id, reason: "reveal header reserve full", session: session)
                }
                continue
            }
            if let failure = item.failure {
                reveal.recordMiss(view: view.id, reason: failure, session: session); continue
            }
            if !backend.isOnDevice(item.source) {
                reveal.recordMiss(view: view.id, reason: "download in flight", session: session); continue
            }
            if backend.isCatalog(item.source) {
                reveal.recordMiss(view: view.id, reason: "asset catalog", session: session); continue
            }

            adoptWant(view.id, &item, view: view)
            let (metadata, headerFailure) = backend.metadata(item.source)
            if let headerFailure {
                reveal.recordMiss(view: view.id, reason: headerFailure, session: session); continue
            }
            if metadata == nil && Self.dependsOnNaturalSize(view) {
                reveal.recordMiss(view: view.id, reason: "depends on natural size", session: session); continue
            }
            if let metadata {
                if let why = Self.ineligibleReason(metadata) {
                    reveal.recordMiss(view: view.id, reason: why, session: session); continue
                }
            }
            if reveal.frameWaitedPictures >= RevealCoordinator.maxPictures {
                reveal.recordMiss(view: view.id, reason: "over 16 pictures", session: session); continue
            }

            let estPixels = Self.estimatedOutputPixels(view: view, metadata: metadata)
            if reveal.frameOutputPixels + estPixels > RevealCoordinator.maxOutputPixels {
                reveal.recordMiss(view: view.id, reason: "over 2 megapixels", session: session); continue
            }

            // Register reveal interest on header read or exact decode key.
            if let metadata {
                let offered = requestedPixel(view, metadata)
                let hdr = Self.wantsHDR(view, metadata)
                let aspect = Self.svgAspect(view, metadata)
                guard let plan = RasterDecodePlan.fit(metadata, pixel: offered, available: Int(budget), hdr: hdr, aspect: aspect) else {
                    reveal.recordMiss(view: view.id, reason: "budget", session: session); continue
                }
                let outPx = UInt64(plan.width) * UInt64(plan.height)
                if reveal.frameOutputPixels + outPx > RevealCoordinator.maxOutputPixels {
                    reveal.recordMiss(view: view.id, reason: "over 2 megapixels", session: session); continue
                }
                var demand = ExactRasterDemand()
                demand.view = UInt64(view.id); demand.view_generation = UInt64(item.generation)
                demand.source = item.source.id; demand.generation = item.source.id
                demand.width = UInt32(plan.width); demand.height = UInt32(plan.height)
                demand.priority = 0; demand.rank = order.rank; demand.reveal = 1
                demand.natural_width = UInt32(metadata.naturalSize.width)
                demand.natural_height = UInt32(metadata.naturalSize.height)
                demand.encoded_bytes = UInt64(metadata.encodedBytes)
                demand.header_bytes = UInt64(metadata.headerBytes)
                demand.stride = UInt64(plan.stride); demand.scratch_bytes = UInt64(plan.scratchBytes)
                demand.variant = plan.variant
                let submitted = submitDemand(demand)
                guard submitted.request != 0 else {
                    reveal.recordMiss(view: view.id, reason: "core refused", session: session); continue
                }
                item.request = submitted.request
                item.demand = demand
                item.requestedPixel = offered; item.offeredPixel = offered
                item.variant = plan.variant
                item.decode = RasterDecodeKey(width: plan.width, height: plan.height, variant: plan.variant)
                item.admissionDeferred = false
                interests[view.id] = item
                let st = exact_raster_status(id, item.request)
                if st == 4, let lease = reveal.takeStaged(item.request) ?? NativeRasterLease(exact_raster_take_ready(id, item.request)) {
                    acceptPixels(viewID: view.id, item: &item, view: view, lease: lease,
                                 landed: &landed, settled: &settled, tookFor: &tookFor)
                    landedInWait += 1
                    continue
                }
                if st == 2 {
                    watchHolderScrolls()
                    reveal.recordMiss(view: view.id, reason: "budget", session: session); continue
                }
                if st >= 100 {
                    reveal.recordMiss(view: view.id, reason: "decode failed", session: session); continue
                }
                reveal.frameOutputPixels += outPx
                reveal.frameWaitedPictures += 1
                barrier[view.id] = item.generation
                waitedTotal += 1
            } else {
                var snap = Self.snapshot(view, generation: item.generation, order: order)
                snap.reveal = true
                let want: RasterWant
                if let existing = item.want {
                    existing.promoteReveal(snap)
                    want = existing
                } else {
                    want = RasterWant(snap)
                    item.want = want
                    liveWants.insert(view.id)
                    interests[view.id] = item
                }
                _ = backend.promoteReveal(item.source, want: want)
                reveal.frameOutputPixels += estPixels
                reveal.frameWaitedPictures += 1
                barrier[view.id] = item.generation
                waitedTotal += 1
            }
        }

        guard !barrier.isEmpty else {
            reveal.clearCarriedReveal()
            detachRevealWork()
            return
        }

        // Sequence-checked monotonic timed wait until barrier empties or deadline.
        let waitBegan = CACurrentMediaTime()
        backend.setRevealWaitActive(true)
        defer {
            detachRevealWork()
            let elapsedMs = (CACurrentMediaTime() - waitBegan) * 1000
            reveal.recordWait(ms: elapsedMs, waited: waitedTotal, landed: landedInWait)
            reveal.clearCarriedReveal()
        }

        var seenSeq = exact_raster_take_ready(id, 0).sequence
        // Drain any deliveries already ready before the first wait.
        while !barrier.isEmpty {
            let barrierSet = Set(barrier.keys)
            seenSeq = drainReadyDeliveries(accepting: barrierSet, landed: &landed, settled: &settled, tookFor: &tookFor,
                                           onBarrierHit: { hitID in
                                               if barrier.removeValue(forKey: hitID) != nil { landedInWait += 1 }
                                           })
            for (viewID, gen) in Array(barrier) {
                guard var item = interests[viewID], let view = item.view,
                      item.generation == gen, view.loadGeneration == gen,
                      view.presenter?.views[viewID] === view else {
                    barrier.removeValue(forKey: viewID)
                    reveal.recordMiss(view: viewID, reason: "superseded", session: session)
                    continue
                }
                if let want = item.want {
                    switch want.poll() {
                    case .pending:
                        break
                    case .ineligible(let why):
                        item.want = nil; liveWants.remove(viewID); interests[viewID] = item
                        barrier.removeValue(forKey: viewID)
                        reveal.recordMiss(view: viewID, reason: why, session: session)
                        continue
                    case .deferred:
                        item.want = nil; liveWants.remove(viewID); interests[viewID] = item
                        if item.request == 0 {
                            let (_, hFail) = backend.metadata(item.source)
                            barrier.removeValue(forKey: viewID)
                            reveal.recordMiss(view: viewID, reason: hFail ?? "deferred to main", session: session)
                            continue
                        }
                    case .completed(let outcome):
                        item.want = nil; liveWants.remove(viewID)
                        if item.request == 0 {
                            item.request = outcome.request; item.demand = outcome.demand
                            item.requestedPixel = outcome.requestedPixel; item.offeredPixel = outcome.offeredPixel
                            item.variant = outcome.variant; item.decode = outcome.decode; item.aspect = outcome.aspect
                            item.admissionDeferred = false; timings.requested(viewID, at: outcome.requestedAt)
                        } else if outcome.request != item.request {
                            cancelRequest(outcome.request)
                        }
                        interests[viewID] = item
                    }
                }
                if item.delivered {
                    barrier.removeValue(forKey: viewID)
                    continue
                }
                if let failure = backend.metadata(item.source).1 {
                    barrier.removeValue(forKey: viewID)
                    reveal.recordMiss(view: viewID, reason: failure, session: session)
                    continue
                }
                if item.request != 0 {
                    let st = exact_raster_status(id, item.request)
                    if st == 4 || reveal.hasStaged(item.request) {
                        if let lease = reveal.takeStaged(item.request) ?? NativeRasterLease(exact_raster_take_ready(id, item.request)) {
                            acceptPixels(viewID: viewID, item: &item, view: view, lease: lease,
                                         landed: &landed, settled: &settled, tookFor: &tookFor)
                            barrier.removeValue(forKey: viewID)
                            landedInWait += 1
                            continue
                        }
                    } else if st == 2 {
                        watchHolderScrolls()
                        barrier.removeValue(forKey: viewID)
                        reveal.recordMiss(view: viewID, reason: "budget", session: session)
                        continue
                    } else if st >= 100 || st == 0 {
                        barrier.removeValue(forKey: viewID)
                        reveal.recordMiss(view: viewID, reason: st == 0 ? "cancelled" : "refused", session: session)
                        continue
                    }
                }
            }
            if barrier.isEmpty { break }
            let remaining = deadline - CACurrentMediaTime()
            if remaining <= 0 || destroyed || paused || session.revealState.scrolling { break }
            let timeoutUs = UInt64(min(32767.0, max(1.0, ceil(remaining * 1_000_000.0))))
            let waitArg = RevealCoordinator.waitFlag | (timeoutUs << 48) | (seenSeq & RevealCoordinator.seqMask)
            seenSeq = exact_raster_take_ready(id, waitArg).sequence
        }

        for (viewID, _) in barrier {
            reveal.recordMiss(view: viewID, reason: "deadline", session: session)
        }
    }

    /// Free delivery cells currently held ready by the core (up to snapshot
    /// bound `DELIVERY_CELLS`). Results for views in `accepting` go straight on
    /// their layers if laid out; all others are staged as leases for their
    /// normal wake turn (scheduled on the first staged result).
    @discardableResult
    private func drainReadyDeliveries(accepting: Set<UInt32>,
                                      landed: inout [(view: NodeView, generation: Int, size: CGSize?)],
                                      settled: inout [(view: NodeView, generation: Int?, failure: String?)],
                                      tookFor: inout Presenter?,
                                      onBarrierHit: ((UInt32) -> Void)? = nil) -> UInt64 {
        var lastSeq: UInt64 = 0
        var stagedAny = false
        for _ in 0..<RasterWorkers.deliveryCells {
            let ready = exact_raster_take_ready(id, 0)
            lastSeq = ready.sequence
            guard let lease = NativeRasterLease(ready), ready.request != 0 else { break }
            if let viewID = viewID(forRequest: ready.request), accepting.contains(viewID),
               var item = interests[viewID], let view = item.view,
               view.loadGeneration == item.generation, view.presenter?.views[viewID] === view,
               view.bounds.width > 0, view.bounds.height > 0 {
                adoptWant(viewID, &item, view: view)
                acceptPixels(viewID: viewID, item: &item, view: view, lease: lease,
                             landed: &landed, settled: &settled, tookFor: &tookFor)
                onBarrierHit?(viewID)
            } else {
                let firstStaged = reveal.stagedReady.isEmpty
                reveal.stagedReady[ready.request] = lease
                if firstStaged { stagedAny = true }
            }
        }
        if stagedAny { backend.wake() }
        return lastSeq
    }

    private func acceptReadyForInterest(_ viewID: UInt32,
                                        landed: inout [(view: NodeView, generation: Int, size: CGSize?)],
                                        settled: inout [(view: NodeView, generation: Int?, failure: String?)],
                                        tookFor: inout Presenter?) {
        guard var item = interests[viewID], let view = item.view,
              !item.delivered, item.failure == nil,
              view.loadGeneration == item.generation, view.presenter?.views[viewID] === view,
              view.bounds.width > 0, view.bounds.height > 0, Self.hasDestination(view) else { return }
        adoptWant(viewID, &item, view: view)
        guard item.request != 0 else { return }
        let lease = reveal.takeStaged(item.request)
            ?? (exact_raster_status(id, item.request) == 4
                ? NativeRasterLease(exact_raster_take_ready(id, item.request))
                : nil)
        guard let lease else { return }
        acceptPixels(viewID: viewID, item: &item, view: view, lease: lease,
                     landed: &landed, settled: &settled, tookFor: &tookFor)
    }

    private func acceptPixels(viewID: UInt32, item: inout Interest, view: NodeView, lease: NativeRasterLease,
                              landed: inout [(view: NodeView, generation: Int, size: CGSize?)],
                              settled: inout [(view: NodeView, generation: Int?, failure: String?)],
                              tookFor: inout Presenter?) {
        let restored = item.restoring
        item.delivered = true; item.declines = 0; item.restoring = false
        if item.retrying || item.watching { unwatch(viewID, &item) }
        timings.decoded(viewID)
        if let size = view.acceptRaster(lease, generation: item.generation) {
            view.displayedSource = item.source.name
            displayedPictures[viewID] = pictures.isPackage(item.source.name) ? (item.source.name, { [weak view] in view }) : nil
            if !item.sizeReported { item.sizeReported = true; landed.append((view, item.generation, size)) }
            if !restored, item.requestedPixel > 0 { item.lastLanded = LandedDecode(item) }
            item.shown = true; tookFor = view.presenter
            if !item.announced { item.announced = true; settled.append((view, item.generation, nil)) }
        }
        timings.delivered(viewID)
        interests[viewID] = item; noteLanded(viewID, item)
    }

    private func detachRevealWork() {
        exact_raster_session_control(id, 8)
        let ejectedSources = backend.detachAllReveals()
        guard !ejectedSources.isEmpty else { return }
        // Move interests whose unstarted reveal-reserved header read was
        // evicted back to ordinary admission, preserving source assignments.
        for (viewID, var item) in interests where ejectedSources.contains(item.source.id) {
            guard let view = item.view, let resolver = item.source.resolver else { continue }
            killWant(viewID, &item)
            interests.removeValue(forKey: viewID)
            deferred[viewID] = DeferredInterest(view: view, resolver: resolver, source: item.source.name,
                                                announced: item.announced, sizeReported: item.sizeReported, shown: item.shown,
                                                parked: item.parked)
        }
        backend.setHasDeferred(!deferred.isEmpty)
        backend.wake()
    }

    private func viewID(forRequest request: UInt64) -> UInt32? {
        for (viewID, item) in interests {
            if item.request == request || item.want?.peekSubmitted()?.request == request { return viewID }
        }
        return nil
    }

    private func affectedInterestIDs(under root: NodeView?) -> Set<UInt32> {
        if let root {
            var ids = Set<UInt32>()
            for (viewID, item) in interests {
                if let view = item.view, view === root || view.isDescendant(of: root) { ids.insert(viewID) }
            }
            return ids
        }
        if reveal.affectedAll { return Set(interests.keys) }
        var ids = reveal.affectedViews.filter { interests[$0] != nil }
        let subtrees = reveal.affectedSubtrees.compactMap(\.view)
        if !subtrees.isEmpty {
            for (viewID, item) in interests where !ids.contains(viewID) {
                if let view = item.view, subtrees.contains(where: { view === $0 || view.isDescendant(of: $0) }) {
                    ids.insert(viewID)
                }
            }
        }
        return ids
    }

    private func collectSyncCandidates(affectedIDs: Set<UInt32>, containers: [NodeView], all: Bool,
                                       under root: NodeView?, presenter: Presenter)
        -> (syncViews: [NodeView], needsContainerLayout: Bool, hasUnfilledCollection: Bool) {
        let syncViews = collectSyncViews(under: root.map { [$0] } ?? containers, affectedIDs: affectedIDs,
                                         all: all, presenter: presenter)
        var needsLayout = false
        var hasCollection = false
        #if os(iOS) || os(tvOS)
        if presenter.navigation.compactSearchResultsContainer != nil { needsLayout = true }
        #endif
        for c in containers {
            if c.kind == "list" || c.kind == "scroll" { hasCollection = true; needsLayout = true }
            if !syncViews.isEmpty { needsLayout = true }
        }
        return (syncViews, needsLayout, hasCollection)
    }

    private func collectSyncViews(under containers: [NodeView], affectedIDs: Set<UInt32>,
                                  all: Bool, presenter: Presenter) -> [NodeView] {
        var result: [NodeView] = []
        var seen = Set<UInt32>()
        func consider(_ view: NodeView) {
            guard !seen.contains(view.id), view.kind == "image", view.props["decoding"] == "sync" else { return }
            seen.insert(view.id)
            result.append(view)
        }
        for id in affectedIDs {
            if let view = presenter.views[id] { consider(view) }
        }
        if all {
            for view in presenter.views.values { consider(view) }
        } else if !containers.isEmpty {
            for (id, item) in interests where !seen.contains(id) {
                if let view = item.view, containers.contains(where: { view === $0 || view.isDescendant(of: $0) }) {
                    consider(view)
                }
            }
            for (id, item) in deferred where !seen.contains(id) {
                if let view = item.view, containers.contains(where: { view === $0 || view.isDescendant(of: $0) }) {
                    consider(view)
                }
            }
        }
        return result
    }

    private static func ineligibleReason(_ metadata: RasterMetadata) -> String? {
        if metadata.svg { return "svg" }
        if metadata.animated { return "animated" }
        if metadata.encodedBytes > RevealCoordinator.maxEncodedBytes { return "over 512 KiB" }
        if UInt64(metadata.sourceWidth) * UInt64(metadata.sourceHeight) > RevealCoordinator.maxSourcePixels {
            return "over 1 megapixel"
        }
        return nil
    }

    /// Whether an unread-header image's box depends on its natural size
    /// (missing a definite size on either axis without aspect-ratio).
    private static func dependsOnNaturalSize(_ view: NodeView) -> Bool {
        if view.bounds.width <= 0 || view.bounds.height <= 0 { return true }
        let definite = { (key: String) -> Bool in
            guard let v = view.style[key] else { return false }
            return v.string != "auto"
        }
        let hasW = definite("width") || view.style["flex_grow"] != nil
        let hasH = definite("height") || view.style["flex_grow"] != nil
        let hasAR = definite("aspect_ratio")
        return !((hasW && hasH) || (hasAR && (hasW || hasH)))
    }

    private static func estimatedOutputPixels(view: NodeView, metadata: RasterMetadata?) -> UInt64 {
        let scale = displayScale(view)
        let w = max(1, Int(ceil(view.bounds.width * scale)))
        let h = max(1, Int(ceil(view.bounds.height * scale)))
        if let metadata {
            return UInt64(min(w, metadata.sourceWidth)) * UInt64(min(h, metadata.sourceHeight))
        }
        return UInt64(w) * UInt64(h)
    }
}
