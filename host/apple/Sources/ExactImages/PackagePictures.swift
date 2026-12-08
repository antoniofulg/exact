// Pictures of a package's `img` scheme (LLP 1133.019 D2, D11 item 1): a
// source such as `photos:<id>`, whose scheme an interface declares
// (`images`), is never opened as a file. The raster loader asks the runner
// to admit it when a view loads it (a read: never a ticket), and a refusal
// is that view's unresolved image. An admitted source is read as a download
// is: a worker's inspection hands it to the main thread, which asks the
// bound implementation through the module's `image` entry with the box's
// device pixels and `object-fit`; its decoded image comes back on any thread
// and goes through the loader's metadata, plan and budget as a decoded input
// (`RasterInput.picture`). An implementation may say a picture changed (the
// host loads it again) or revoke it (the host clears it from every view and
// its cache, cancels its loads, drops a later reply, and fires `error`).
import CoreGraphics
import ExactKit
import ExactCore
import Foundation

/// Why a package picture did not come: the implementation's error code, or
/// the runner's refusal, as the image's `error` says it.
struct PackagePictureFailure: Error, CustomStringConvertible {
    let description: String
}

/// The admitted sources and their revocations, shared by a loader's main
/// thread and its workers.
final class PackagePictures: @unchecked Sendable {
    private let lock = NSLock()
    /// Each admitted source's extension and whether it is let through as the
    /// app's own item only.
    private var admitted: [String: (extension: String, owned: Bool)] = [:]
    /// Schemes answered by admission (including tests), so a denied or revoked
    /// package source is never opened as a file.
    private var schemes: Set<String> = []
    /// Each source's generation: a revocation moves it, and a reply asked
    /// under an older one is dropped.
    private var generations: [String: Int] = [:]
    #if DEBUG
    var testAdmit: ((_ source: String, _ count: Bool) -> [String: Any]?)?
    var testAsk: ((_ source: String, _ width: Int, _ height: Int, _ fit: String, _ done: @escaping (Result<RasterInput, Error>) -> Void) -> Void)?
    #endif

    /// The runner's admission of `source`, main thread: nil to load it
    /// (admitted, or no package's scheme), else why not. A retry checks
    /// without counting a new view/source admission.
    func admit(_ source: String, session: ExactSession, count: Bool = true) -> String? {
        #if DEBUG
        let answer = testAdmit.map { $0(source, count) } ?? (packageMayServe(source) ? session.runtime.picture(source, count: count) : nil)
        #else
        let answer = packageMayServe(source) ? session.runtime.picture(source, count: count) : nil
        #endif
        guard let answer else { return nil }
        let scheme = source.split(separator: ":", maxSplits: 1).first.map(String.init)
        guard let name = answer["extension"] as? String else {
            lock.lock(); if let scheme { schemes.insert(scheme) }; admitted[source] = nil; lock.unlock()
            return answer["message"] as? String ?? answer["error"] as? String ?? "refused"
        }
        lock.lock(); if let scheme { schemes.insert(scheme) }; admitted[source] = (name, answer["owned"] as? Bool ?? false); lock.unlock()
        return nil
    }

    /// Whether `source` belongs to a package picture scheme; any thread.
    func isPackage(_ source: String) -> Bool {
        lock.lock(); defer { lock.unlock() }
        if admitted[source] != nil || packageMayServe(source) { return true }
        guard let colon = source.firstIndex(of: ":") else { return false }
        return schemes.contains(String(source[..<colon]))
    }

    /// The extension serving `source`, once admitted; any thread.
    func serving(_ source: String) -> (extension: String, owned: Bool)? {
        lock.lock(); defer { lock.unlock() }; return admitted[source]
    }

    func generation(_ source: String) -> Int {
        lock.lock(); defer { lock.unlock() }; return generations[source] ?? 0
    }

    /// `source` was revoked: its admission is forgotten and a reply in
    /// flight is dropped.
    func revoke(_ source: String) {
        lock.lock(); admitted[source] = nil; generations[source, default: 0] += 1; lock.unlock()
    }

    /// Ask `session`'s implementation for `source` at `width` by `height`
    /// device pixels; `done` once, on any thread. Main thread.
    func ask(_ source: String, session: ExactSession, width: Int, height: Int, fit: String,
             done: @escaping (Result<RasterInput, Error>) -> Void) {
        guard let (name, owned) = serving(source) else { return done(.failure(RasterFailure.unresolved)) }
        #if DEBUG
        if let testAsk { testAsk(source, width, height, fit, done); return }
        #endif
        guard let (module, entry) = session.packageImageEntry() else {
            return done(.failure(PackagePictureFailure(description: "this build's module serves no pictures")))
        }
        let asked = generation(source)
        let reply = PackagePictureReply { [weak self] image, error in
            guard let self, self.generation(source) == asked else {
                return done(.failure(PackagePictureFailure(description: "revoked")))
            }
            guard let image else { return done(.failure(PackagePictureFailure(description: error ?? "UnknownError"))) }
            done(.success(RasterInput.picture(image)))
        }
        let request: [String: Any] = ["extension": name, "source": source, "width": width, "height": height,
                                      "fit": fit, "owned": owned]
        let json = (try? JSONSerialization.data(withJSONObject: request)) ?? Data()
        let ctx = Unmanaged.passRetained(reply).toOpaque()
        json.withUnsafeBytes { entry(module, $0.bindMemory(to: UInt8.self).baseAddress, json.count, ctx, packageImageDone) }
    }
}

private final class PackagePictureReply {
    let then: (CGImage?, String?) -> Void
    init(_ then: @escaping (CGImage?, String?) -> Void) { self.then = then }
}

/// The module's answer to `image`, from any thread: taken there, as a
/// download's body is.
private let packageImageDone: @convention(c) (UnsafeMutableRawPointer?, UnsafeMutableRawPointer?, UnsafePointer<UInt8>?, Int) -> Void = { ctx, image, error, len in
    guard let ctx else { return }
    let reply = Unmanaged<PackagePictureReply>.fromOpaque(ctx).takeRetainedValue()
    let picture = image.map { Unmanaged<CGImage>.fromOpaque($0).takeRetainedValue() }
    let code = error.map { String(decoding: UnsafeBufferPointer(start: $0, count: len), as: UTF8.self) }
    reply.then(picture, code)
}

/// A package picture waiting until its view shows and has been laid out (LLP 1145 D5).
struct PackageWait {
    let view: () -> NodeView?
    let generation: Int
    let source: String
    let resolver: AssetResolver
    var announced = false
    var sizeReported = false
    var shown = false
    /// Its view let its picture go off screen (`park`): admitted, it asks
    /// for it again only on screen.
    var parked = false
}

/// A package picture refused admission, retried after subsequent commits (LLP 1133.019 D2).
struct RefusedPicture {
    let view: () -> NodeView?
    let generation: Int
    let source: String
    let resolver: AssetResolver
    let counted: Bool
    let announced: Bool
    let sizeReported: Bool
    /// Its view let its picture go off screen (`park`): readmitted, it asks
    /// for it again only on screen.
    var parked = false
}

extension RasterLoader {
    /// Both sides of the view's box are positive (LLP 1145 D5).
    static func hasPositiveBox(_ view: NodeView) -> Bool {
        view.bounds.width > 0 && view.bounds.height > 0
    }
    /// Whether a shown package view is ready to ask its implementation:
    /// positive bounds, or a settled presenter layout (`applyFrame`) that left
    /// an empty box while outside an unfinished batch.
    static func packageReady(_ view: NodeView) -> Bool {
        hasDestination(view) && (hasPositiveBox(view) || (view.hasPresenterFrame && view.presenter?.applying != true))
    }
    var hasRefusedPictures: Bool { !refusedPictures.isEmpty }
    func rasterCleared(_ view: UInt32) { displayedPictures[view] = nil }
    #if DEBUG
    var testDisplayedPictures: Int { displayedPictures.count }
    #endif
    /// A package admission refusal leaves the picture unresolved (LLP 1133.019 D2):
    /// withdraw any previous backing, queue retry after later commits, and emit
    /// `error` at most once for this assignment.
    func refusePackage(_ view: NodeView, generation: Int, source: String, resolver: AssetResolver?,
                       reason: String, counted: Bool, announced: Bool, parked: Bool = false) {
        view.presenter?.session?.log("image refused: \(sourceWithoutQuery(source)): \(reason) (LLP 1133.019 D2)")
        withdraw(view)
        if let resolver {
            refusedPictures[view.id] = RefusedPicture(view: { [weak view] in view }, generation: generation,
                                                      source: source, resolver: resolver, counted: counted,
                                                      announced: true, sizeReported: false, parked: parked)
        }
        if !announced, refused[view.id] != source {
            refused[view.id] = source
            announce([(view, generation, reason)])
        }
    }
    /// Each refused package picture whose admission now passes loads. Main
    /// thread, after a commit applied.
    func readmitPictures() {
        for (id, refusal) in refusedPictures {
            guard let view = refusal.view(), view.loadGeneration == refusal.generation,
                  view.presenter?.views[id] === view, let session = view.presenter?.session else { refusedPictures[id] = nil; continue }
            guard pictures.admit(refusal.source, session: session, count: false) == nil else { continue }
            refused[id] = nil
            load(view, source: refusal.source, resolver: refusal.resolver, countPicture: !refusal.counted,
                 announced: refusal.announced, sizeReported: refusal.sizeReported, parked: refusal.parked)
        }
    }
    /// Ask the implementation for package picture `name` (source `sourceID`) at
    /// a shown view's positive box, falling back to the 512-point thumbnail size
    /// for a shown view whose settled presenter layout left an empty box.
    /// Revalidates admission at the implementation boundary without recounting.
    /// Returns false when denied or when no shown view is ready to ask. Main thread.
    func askPicture(_ name: String, sourceID: UInt64, done: @escaping (Result<RasterInput, Error>) -> Void) -> Bool {
        var matching: [(id: UInt32, item: Interest, view: NodeView)] = []
        var chosen: NodeView?
        var fallback: NodeView?
        for (viewID, item) in interests where item.source.id == sourceID {
            guard let view = item.view, view.loadGeneration == item.generation, view.presenter?.views[viewID] === view else { continue }
            matching.append((viewID, item, view))
            guard Self.hasDestination(view) else { continue }
            if Self.hasPositiveBox(view) { if chosen == nil { chosen = view } }
            else if Self.packageReady(view), fallback == nil { fallback = view }
        }
        if let view = chosen ?? fallback, let session = view.presenter?.session {
            if let refusal = pictures.admit(name, session: session, count: false) {
                for (_, item, live) in matching {
                    refusePackage(live, generation: item.generation, source: name, resolver: item.source.resolver,
                                  reason: refusal, counted: true, announced: item.announced, parked: item.parked)
                }
                return false
            }
            let s = Self.displayScale(view)
            let box = Self.hasPositiveBox(view) ? view.bounds.size : CGSize(width: 512, height: 512)
            pictures.ask(name, session: session, width: max(1, Int((box.width * s).rounded(.up))),
                         height: max(1, Int((box.height * s).rounded(.up))),
                         fit: view.style["object_fit"]?.string ?? "fill", done: done)
            return true
        }
        for (viewID, item, view) in matching where item.source.resolver != nil {
            drop(viewID)
            pictureWaits[viewID] = PackageWait(view: { [weak view] in view }, generation: item.generation, source: name,
                                               resolver: item.source.resolver!, announced: item.announced,
                                               sizeReported: item.sizeReported, shown: item.shown, parked: item.parked)
        }
        return false
    }
    /// Once a batch finishes, any shown package wait whose settled layout gave
    /// it positive bounds or an empty box (`hasPresenterFrame` / `grid != nil`) wakes.
    func schedulePackageBatchCheck(on presenter: Presenter) {
        guard !packageBatchCheckQueued else { return }
        packageBatchCheckQueued = true
        presenter.afterBatch { [weak self] in
            guard let self else { return }
            packageBatchCheckQueued = false
            var wake = false
            for (viewID, wait) in pictureWaits {
                guard let view = wait.view(), view.loadGeneration == wait.generation, view.presenter?.views[viewID] === view else {
                    pictureWaits[viewID] = nil; continue
                }
                guard Self.hasDestination(view) else { continue }
                if Self.hasPositiveBox(view) { wake = true }
                else if view.hasPresenterFrame || view.grid != nil { view.hasPresenterFrame = true; wake = true }
            }
            if wake { backend.wake() }
        }
    }
    /// Clear a view's natural size on the next turn only if its current
    /// assignment has not reported a natural size of its own.
    private func clearNaturalSizeIfUnreported(_ view: NodeView, generation: Int) {
        #if os(iOS) || os(tvOS)
        let reported = view.buttonRasterView ?? view.id
        #else
        let reported = view.id
        #endif
        DispatchQueue.main.async { [weak self, weak view, weak presenter = view.presenter] in
            guard let self, let view, let presenter, view.loadGeneration == generation, presenter.views[view.id] === view else { return }
            if interests[view.id]?.sizeReported == true || deferred[view.id]?.sizeReported == true || pictureWaits[view.id]?.sizeReported == true { return }
            presenter.onIntrinsic?([(reported, nil)])
        }
    }
    /// The implementation took package picture `source` back (LLP 1133.019
    /// D2): every view showing or waiting on it is emptied and fires `error`,
    /// any view still displaying it while a replacement loads withdraws the
    /// revoked pixels without cancelling the replacement, its loads and cache
    /// entries go, and a reply in flight is dropped.
    func revokePicture(_ source: String) {
        pictures.revoke(source); backend.invalidate(source)
        var gone: [(view: NodeView, generation: Int?, failure: String?)] = []
        var revokedIDs = Set<UInt32>()
        func retire(_ id: UInt32, view: NodeView?, generation: Int, announced: Bool, shown: Bool) {
            guard let view, view.presenter?.views[id] === view, view.loadGeneration == generation else { return }
            revokedIDs.insert(id)
            let wasDisplayed = view.displayedSource == source && view.raster != nil
            withdraw(view)
            refused[id] = source
            if wasDisplayed || shown || !announced { gone.append((view, generation, "revoked")) }
        }
        for (id, interest) in interests where interest.source.name == source {
            retire(id, view: interest.view, generation: interest.generation, announced: interest.announced, shown: interest.shown)
            if interests[id] != nil { drop(id) }
        }
        for (id, item) in deferred where item.source == source {
            deferred[id] = nil
            retire(id, view: item.view, generation: item.generation, announced: item.announced, shown: item.shown)
        }
        backend.setHasDeferred(!deferred.isEmpty)
        for (id, wait) in pictureWaits where wait.source == source {
            pictureWaits[id] = nil
            retire(id, view: wait.view(), generation: wait.generation, announced: wait.announced, shown: wait.shown)
        }
        for (id, refusal) in refusedPictures where refusal.source == source {
            refusedPictures[id] = nil
            retire(id, view: refusal.view(), generation: refusal.generation, announced: refusal.announced, shown: false)
        }
        for (id, entry) in displayedPictures where entry.source == source {
            displayedPictures[id] = nil
            guard !revokedIDs.contains(id), let view = entry.view(), view.presenter?.views[id] === view,
                  view.displayedSource == source, view.raster != nil else { continue }
            view.withdrawRaster()
            let replacementSized = interests[id]?.sizeReported == true || deferred[id]?.sizeReported == true || pictureWaits[id]?.sizeReported == true
            if !replacementSized { clearNaturalSizeIfUnreported(view, generation: view.loadGeneration) }
        }
        announce(gone)
    }
    /// The implementation says package picture `source` changed: each view
    /// showing it loads fresh pixels and natural size while preserving its
    /// first-event accounting (LLP 1145 D5). A view that let its picture go
    /// off screen (`park`) asks for the fresh one only on screen.
    func pictureChanged(_ source: String) {
        backend.invalidate(source)
        for (id, interest) in interests where interest.source.name == source {
            guard let view = interest.view, view.loadGeneration == interest.generation,
                  view.presenter?.views[id] === view, let resolver = interest.source.resolver else { continue }
            let announced = interest.announced, shown = interest.shown, parked = interest.parked
            cancel(id)
            load(view, source: source, resolver: resolver, countPicture: false,
                 announced: announced, sizeReported: false, shown: shown, parked: parked)
        }
    }
}
