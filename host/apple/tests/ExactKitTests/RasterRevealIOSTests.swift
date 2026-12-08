#if os(iOS)
import ImageIO
import UIKit
import XCTest
import CExact
@testable import ExactKit
@testable import ExactImages

/// LLP 1145 D6 on iOS: ready pixels on affected/laid-out views, bounded 4 ms
/// reveal waits for `decoding="sync"` pictures on discrete inputs, shared
/// per-frame allowance, expanded projection fresh allowance, scroll
/// cancellation, and ineligible picture miss journaling.
final class RasterRevealIOSTests: XCTestCase {
    private func makeAppPNG(in dir: URL, name: String, width: Int, height: Int, padBytes: Int = 0) throws -> String {
        let url = dir.appendingPathComponent(name)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let data = UIGraphicsImageRenderer(size: CGSize(width: width, height: height), format: format).pngData { ctx in
            UIColor.systemTeal.setFill()
            ctx.fill(CGRect(x: 0, y: 0, width: width, height: height))
        }
        var bytes = data
        if padBytes > 0 {
            bytes.append(Data(repeating: 0, count: padBytes))
        }
        try bytes.write(to: url)
        AppFiles.learn(["roots": ["tmp": dir.path]])
        return "app:/tmp/\(name)"
    }

    private func show(_ presenter: Presenter, in scene: UIWindowScene) -> UIWindow {
        let window = UIWindow(windowScene: scene)
        let controller = UIViewController()
        window.rootViewController = controller
        window.makeKeyAndVisible()
        presenter.viewport.frame = window.bounds
        controller.view.addSubview(presenter.viewport)
        return window
    }

    private func mountBatch(id: UInt32, source: String, decoding: String?, size: Int = 48, hidden: Bool = false) -> Batch {
        var props: [String: Any] = ["imageSource": source]
        if let decoding { props["decoding"] = decoding }
        var style: [String: Any] = ["width": "\(size)px", "height": "\(size)px"]
        if hidden { style["display"] = "none" }
        return wireBatch([
            ["op": "create", "id": id, "kind": "image", "props": props, "style": style],
            ["op": "roots", "ids": [id]],
            ["op": "frame", "id": id, "x": 8.0, "y": 8.0, "w": Double(size), "h": Double(size)],
        ])
    }

    func testDiscreteInputRevealWaitsAndPutsSyncPixelsInSameFrame() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "hosted test app required") }
        ExactImages.install()
        let session = ExactApp.shared.makeSession(label: "d6-reveal-sync")
        let presenter = session.presenter
        let window = show(presenter, in: scene)
        defer { session.destroy(); window.isHidden = true }
        let loader = try XCTUnwrap(session.rasters as? RasterLoader)

        // Warm ImageIO dylibs in a fresh simulator test process without touching
        // the loader or our cold test image.
        let warmData = UIGraphicsImageRenderer(size: CGSize(width: 2, height: 2)).pngData { _ in }
        if let src = CGImageSourceCreateWithData(warmData as CFData, nil) {
            _ = CGImageSourceCreateImageAtIndex(src, 0, nil)
        }

        // Small cold PNG under app:/tmp/ so encoded size <= 512 KiB and <= 1 MP.
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("d6-reveal-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let appPath = try makeAppPNG(in: dir, name: "thumb-\(UUID().uuidString).png", width: 64, height: 64)

        // Discrete input (key) revealing a `decoding="sync"` image waits up to 4 ms and lands pixels in the same frame.
        session.withRevealSource(.key) {
            session.applyNow(mountBatch(id: 10, source: appPath, decoding: "sync", size: 48))
        }
        let view = try XCTUnwrap(presenter.views[10])
        XCTAssertNotNil(view.raster, "discrete-input reveal should wait for small sync thumbnail in the same frame")
        XCTAssertNotNil(view.imageContentLayer?.contents, "pixels should be placed on layer before frame commit")
        let revealDiag = try XCTUnwrap(loader.diagnostics["reveal"] as? [String: Any])
        if let waits = revealDiag["waits"] as? Int, waits > 0 {
            XCTAssertGreaterThanOrEqual(revealDiag["lastLanded"] as? Int ?? 0, 1)
        }
    }

    func testNonDiscreteBatchDoesNotWaitForSyncImage() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "hosted test app required") }
        ExactImages.install()
        let session = ExactApp.shared.makeSession(label: "d6-reveal-non-discrete")
        let presenter = session.presenter
        let window = show(presenter, in: scene)
        defer { session.destroy(); window.isHidden = true }
        let loader = try XCTUnwrap(session.rasters as? RasterLoader)

        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("d6-nondisc-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let appPath = try makeAppPNG(in: dir, name: "nondisc-\(UUID().uuidString).png", width: 64, height: 64)

        // Timer / reply / boot batch has no discrete RevealSource -> must never arm a wait.
        session.applyNow(mountBatch(id: 11, source: appPath, decoding: "sync", size: 48))
        let revealDiag = try XCTUnwrap(loader.diagnostics["reveal"] as? [String: Any])
        XCTAssertEqual(revealDiag["waits"] as? Int, 0, "non-discrete batch must not run a reveal wait")
        waitFor("ordinary async decode completes") { presenter.views[11]?.raster != nil }
    }

    func testTwoEligibleChangesShareOneFrameAllowanceAndProjectionArmsFreshFrame() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "hosted test app required") }
        ExactImages.install()
        let session = ExactApp.shared.makeSession(label: "d6-reveal-allowance")
        let presenter = session.presenter
        let window = show(presenter, in: scene)
        defer { session.destroy(); window.isHidden = true }
        let loader = try XCTUnwrap(session.rasters as? RasterLoader)

        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("d6-allow-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let p1 = try makeAppPNG(in: dir, name: "a-\(UUID().uuidString).png", width: 64, height: 64)
        let p2 = try makeAppPNG(in: dir, name: "b-\(UUID().uuidString).png", width: 64, height: 64)

        // Exhaust the current frame's allowance before the second change in the same frame.
        _ = loader.reveal.armAllowance(now: CACurrentMediaTime() - 0.010, deadline: nil)
        session.withRevealSource(.press) {
            session.applyNow(mountBatch(id: 20, source: p1, decoding: "sync", size: 48))
        }
        let diag1 = try XCTUnwrap(loader.diagnostics["reveal"] as? [String: Any])
        XCTAssertEqual(diag1["waits"] as? Int, 0, "spent frame allowance skips waiting")
        let misses = (diag1["misses"] as? [[String: Any]]) ?? []
        XCTAssertTrue(misses.contains { ($0["reason"] as? String) == "allowance spent" }, "should journal spent allowance: \(misses)")

        // Next frame submission resets allowance; a carried projection arms that frame's fresh allowance.
        RevealFrameClock.shared.noteFrameSubmitted()
        loader.reveal.beginOrTakeOverReveal(.key)
        session.applyNow(mountBatch(id: 21, source: p2, decoding: "sync", size: 48))
        let root = try XCTUnwrap(presenter.views[21])
        loader.presentProjection(root, in: session)
        XCTAssertNotNil(root.raster, "expanded projection on next display tick arms fresh allowance and lands sync pixels")
    }

    func testScrollCancelsUnpresentedRevealAndCapRejectsSeventeenthPicture() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "hosted test app required") }
        ExactImages.install()
        let session = ExactApp.shared.makeSession(label: "d6-reveal-scroll-cap")
        let presenter = session.presenter
        let window = show(presenter, in: scene)
        defer { session.destroy(); window.isHidden = true }
        let loader = try XCTUnwrap(session.rasters as? RasterLoader)

        // Starting a scroll clears any carried unpresented reveal.
        loader.reveal.beginOrTakeOverReveal(.key)
        XCTAssertNotEqual(loader.reveal.carriedRevealID, 0)
        session.noteScrollForReveal(active: true)
        XCTAssertEqual(loader.reveal.carriedRevealID, 0)
        session.noteScrollForReveal(active: false)

        // 17 distinct small sync images in one reveal: at most 16 waited for, 17th records miss.
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("d6-cap17-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        var ops: [[String: Any]] = []
        var ids: [UInt32] = []
        let tag = UUID().uuidString
        for i in 1...17 {
            let ap = try makeAppPNG(in: dir, name: "cap-\(tag)-\(i).png", width: 16, height: 16)
            let id = UInt32(100 + i)
            ids.append(id)
            ops.append(["op": "create", "id": id, "kind": "image",
                        "props": ["imageSource": ap, "decoding": "sync"],
                        "style": ["width": "16px", "height": "16px"]])
        }
        ops.append(["op": "roots", "ids": ids])
        for (idx, id) in ids.enumerated() {
            ops.append(["op": "frame", "id": id, "x": Double((idx % 5) * 20), "y": Double((idx / 5) * 20), "w": 16.0, "h": 16.0])
        }
        // Hold worker inspection until after the reveal pass so all 17 sync images
        // enter the barrier cold and deterministically exercise the 16-picture cap
        // and the 4 ms deadline bound.
        let gate = DispatchSemaphore(value: 0)
        var waiters = 0
        let lock = NSLock()
        loader.backend.testBeforeInspect = { _ in
            lock.lock(); waiters += 1; lock.unlock()
            _ = gate.wait(timeout: .now() + 2)
        }
        defer {
            loader.backend.testBeforeInspect = nil
            lock.lock(); let n = waiters; lock.unlock()
            for _ in 0..<max(n, 32) { gate.signal() }
        }
        RevealFrameClock.shared.noteFrameSubmitted()
        session.withRevealSource(.press) {
            session.applyNow(wireBatch(ops))
        }
        let diag = try XCTUnwrap(loader.diagnostics["reveal"] as? [String: Any])
        XCTAssertEqual(diag["waits"] as? Int, 1, "bounded reveal wait should run once")
        let misses = (diag["misses"] as? [[String: Any]]) ?? []
        XCTAssertTrue(misses.contains { ($0["reason"] as? String) == "over 16 pictures" }, "17th sync image should journal cap miss: \(misses)")
    }

    func testTakeReadyPixelsReturnsImmediatelyWhenNoDeliveryWaits() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "hosted test app required") }
        ExactImages.install()
        let session = ExactApp.shared.makeSession(label: "d6-ready-pixels-noop")
        let presenter = session.presenter
        let window = show(presenter, in: scene)
        defer { session.destroy(); window.isHidden = true }
        let loader = try XCTUnwrap(session.rasters as? RasterLoader)

        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("d6-noop-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let appPath = try makeAppPNG(in: dir, name: "settled-\(UUID().uuidString).png", width: 32, height: 32)

        session.applyNow(mountBatch(id: 30, source: appPath, decoding: "sync", size: 32))
        waitFor("settled image delivered") { presenter.views[30]?.raster != nil }
        let root = try XCTUnwrap(presenter.views[30])

        let before = loader.reveal.testReadyPixelScans
        for _ in 0..<10 {
            loader.takeReadyPixels(under: root)
        }
        XCTAssertEqual(loader.reveal.testReadyPixelScans, before,
                       "takeReadyPixels(under:) must return immediately without scanning interests when no delivery waits")
    }
}
#endif
