#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactImages

extension TextRasterIOSTests {
    /// A worker's glyphs are its engine's and font catalog's (`TextNamespace`).
    /// One that finishes after the catalog changed is neither taken for the
    /// paragraph's urgent pixels nor published over a newer job's, even when
    /// the paragraph's new words collapse to its old ones and ask for its key.
    func testAWorkerFromAnEarlierFontCatalogIsNeitherTakenNorPublished() throws {
        let session = fixture("text-catalog")
        defer { session.destroy(); RegionTextExecutor.queue.isSuspended = false }
        let p = session.presenter, rasters = p.textRasters
        let node = try XCTUnwrap(p.views[2]), engine = try XCTUnwrap(node.text)
        let words = "Why a magazine measures first and draws second"
        p.apply(wireBatch([["op": "style", "id": 2, "style": ["font_family": 8.0, "font_size": 16.0]]]))
        func ink(_ family: String) -> CGRect {
            engine.installPictureFonts([[(false, family)]])
            node.dropTextRaster()
            TextRasterizer().ensure(node, urgent: true)
            XCTAssertTrue(node.textRasterReady)
            return node.textMore.rasterInk.ink
        }
        let serif = ink("serif")
        XCTAssertNotEqual(ink("monospace"), serif, "the two catalogs paint different glyphs")
        // A worker paints the paragraph in monospace, and its result waits
        // for main while the catalog changes to serif and the words to ones
        // that collapse to the same.
        func finishWorkerThenChangeCatalog() {
            engine.installPictureFonts([[(false, "monospace")]])
            node.props["text"] = words
            node.invalidateText()
            node.dropTextRaster()
            RegionTextExecutor.queue.isSuspended = true
            rasters.ensure(node, urgent: false)
            XCTAssertEqual(rasters.inFlight, 1)
            RegionTextExecutor.queue.isSuspended = false
            RegionTextExecutor.queue.waitUntilAllOperationsAreFinished()
            RegionTextExecutor.queue.isSuspended = true
            engine.installPictureFonts([[(false, "serif")]])
            node.props["text"] = "  \(words)  "
            node.invalidateText()
        }

        finishWorkerThenChangeCatalog()
        rasters.ensure(node, urgent: true)
        XCTAssertEqual(rasters.inFlight, 1, "the urgent paint neither waits for nor takes the worker's job")
        XCTAssertTrue(node.textRasterReady)
        XCTAssertEqual(node.textMore.rasterInk.ink, serif, "the urgent paint is the new catalog's")
        drain(p)
        XCTAssertEqual(node.textMore.rasterInk.ink, serif)

        finishWorkerThenChangeCatalog()
        rasters.ensure(node, urgent: false)
        XCTAssertEqual(rasters.inFlight, 2, "a job in the new catalog")
        drain(p)
        XCTAssertTrue(node.textRasterReady)
        XCTAssertEqual(node.textMore.rasterInk.ink, serif, "the earlier catalog's worker publishes nothing")
    }

    /// When a worker for text A stays in flight behind a worker for text B on
    /// the same offscreen paragraph and the font catalog changes, B finishing
    /// before A must still clear the pending request so the paragraph repaints
    /// text B in the new catalog rather than keeping an earlier raster.
    func testObsoleteWorkerForNewerTextFinishingBeforeOlderWorkerStillRepaints() throws {
        let session = fixture("text-catalog-order")
        let aRendered = DispatchSemaphore(value: 0)
        var leaveA: (() -> Void)?
        defer {
            RegionTextExecutor.queue.isSuspended = false
            RegionTextExecutor.queue.waitUntilAllOperationsAreFinished()
            if let leave = leaveA { leaveA = nil; leave() }
            session.destroy()
        }
        let p = session.presenter, rasters = p.textRasters
        let node = try XCTUnwrap(p.views[2]), engine = try XCTUnwrap(node.text)
        let earlier = "Earlier paragraph covering the frame"
        let textA = "Alpha paragraph replaced before finishing"
        let textB = "Beta paragraph that finishes before alpha"
        p.apply(wireBatch([["op": "style", "id": 2, "style": ["font_family": 8.0, "font_size": 16.0]]]))
        func ink(_ text: String, family: String) -> CGRect {
            engine.installPictureFonts([[(false, family)]])
            node.props["text"] = text
            node.invalidateText()
            node.dropTextRaster()
            TextRasterizer().ensure(node, urgent: true)
            XCTAssertTrue(node.textRasterReady)
            return node.textMore.rasterInk.ink
        }
        let serifB = ink(textB, family: "serif")
        XCTAssertNotEqual(ink(textB, family: "monospace"), serifB, "the two catalogs paint different glyphs")

        // Paint an earlier raster covering the paragraph's bounds while offscreen.
        engine.installPictureFonts([[(false, "monospace")]])
        node.props["text"] = earlier
        node.invalidateText()
        node.dropTextRaster()
        rasters.dropKept()
        rasters.ensure(node, urgent: true)
        XCTAssertTrue(node.textRasterReady)
        XCTAssertTrue(node.textRasterFrame.contains(node.bounds))

        // Start worker A for text A, and hold its completion after rendering so
        // it cannot be abandoned when worker B is submitted.
        node.props["text"] = textA
        node.invalidateText()
        p.scrollPump.reset()
        RegionTextExecutor.queue.isSuspended = true
        XCTAssertTrue(rasters.ensure(node, urgent: false))
        XCTAssertEqual(rasters.inFlight, 1)
        XCTAssertEqual(RegionTextExecutor.queue.operationCount, 1)
        let opA = try XCTUnwrap(RegionTextExecutor.queue.operations.first)
        leaveA = try XCTUnwrap(opA.completionBlock)
        opA.completionBlock = { aRendered.signal() }
        RegionTextExecutor.queue.isSuspended = false
        XCTAssertEqual(aRendered.wait(timeout: .now() + 10), .success, "worker A finished rendering")
        RegionTextExecutor.queue.isSuspended = true

        // Switch to text B and start worker B while A is still in flight.
        node.props["text"] = textB
        node.invalidateText()
        p.scrollPump.reset()
        XCTAssertTrue(rasters.ensure(node, urgent: false))
        XCTAssertEqual(rasters.inFlight, 2, "worker A stays in flight behind worker B")

        // Reinstall the font catalog, then let B finish and publish before A.
        // Stop the scroll pump inside `slotFreed` so it cannot refill `node`
        // before we check the post-completion state and drive the next pass.
        engine.installPictureFonts([[(false, "serif")]])
        var bPublished = false
        var keyAfterB: TextRasterKey?
        rasters.slotFreed = {
            if !bPublished {
                bPublished = true
                keyAfterB = node.textRasterKey
                p.scrollPump.reset()
            }
        }
        RegionTextExecutor.queue.isSuspended = false
        waitFor("worker B publishes before worker A") { bPublished }
        XCTAssertEqual(rasters.inFlight, 1, "worker A is still in flight when B publishes")
        XCTAssertNil(keyAfterB, "rejected worker B clears the pending request even while A is in flight")

        let leave = try XCTUnwrap(leaveA)
        leaveA = nil
        leave()
        drain(p)
        XCTAssertEqual(rasters.inFlight, 0)
        XCTAssertNil(node.textRasterKey, "worker A leaves the cleared request unpinned")
        XCTAssertNil(node.textRasterNamespace)

        // Scrolling into view must paint text B in the new catalog rather than
        // keeping the earlier raster, painted in the old one, that covers the viewport.
        rasters.slotFreed = nil
        RegionTextExecutor.queue.isSuspended = true
        move(p, y: 100)
        XCTAssertTrue(p.textIsVisible(node))
        p.paintVisibleText()
        p.refreshVisibleText()
        XCTAssertEqual(rasters.inFlight, 0, "text B is painted as it shows, with no worker")
        XCTAssertTrue(node.textRasterReady)
        XCTAssertEqual(node.textRasterNamespace, engine.namespace)
        XCTAssertEqual(node.textRasterSpec?.runs.first?.text, textB)
        XCTAssertEqual(node.textMore.rasterInk.ink, serifB)
    }

    /// A font catalog can move a fixed-width rolling label (`content-transition:
    /// numeric`) between the Numerals capability and a raster with no change to
    /// the label. Every reader of `owedText` (the scroll's paint, which asserts
    /// it whole, and the pump's refresh) notes and draws it again first.
    func testARollingLabelMovesBetweenNumeralsAndARasterWhenTheFontCatalogChanges() throws {
        final class StubNumerals: NumeralCapability {
            var shown: Set<UInt32> = []
            func show(_ node: NodeView, attributed: NSAttributedString, box: CGRect, baseline: CGFloat?, lead: CGFloat?, align: Int, mode: String) {
                shown.insert(node.id)
            }
            func hide(_ node: NodeView) { shown.remove(node.id) }
        }
        let previous = NumeralLink.installed
        let stub = StubNumerals()
        NumeralLink.installed = stub
        let session = fixture("text-rolling-namespace")
        defer {
            RegionTextExecutor.queue.isSuspended = false
            RegionTextExecutor.queue.waitUntilAllOperationsAreFinished()
            session.destroy()
            NumeralLink.installed = previous
        }
        let p = session.presenter, rasters = p.textRasters
        let node = try XCTUnwrap(p.views[2]), engine = try XCTUnwrap(node.text)
        engine.installPictureFonts([[(false, "sans-serif")]])
        p.apply(wireBatch([
            ["op": "props", "id": 2, "set": ["text": "11111111 11111111"]],
            ["op": "style", "id": 2, "style": ["font_family": 8.0, "font_size": 16.0, "content_transition": "numeric"]],
            ["op": "frame", "id": 2, "x": 0.0, "y": 20.0, "w": 300.0, "h": 80.0],
        ]))
        let width = try XCTUnwrap(node.paragraphLayout()).width
        p.apply(wireBatch([["op": "frame", "id": 2, "x": 0.0, "y": 20.0, "w": Double(ceil(width) + 2), "h": 80.0]]))
        p.paintVisibleText()
        node.layer.displayIfNeeded()
        XCTAssertEqual(try XCTUnwrap(node.paragraphLayout()).lines.count, 1)
        XCTAssertTrue(node.rollsNumerals)
        XCTAssertTrue(stub.shown.contains(node.id))
        XCTAssertNil(node.textRaster)
        XCTAssertTrue(p.owedText.isEmpty)

        // Monospace is wider: the label wraps at the same width and rasters.
        engine.installPictureFonts([[(false, "monospace")]])
        p.scrollPump.scrolled(nil)
        node.layer.displayIfNeeded()
        XCTAssertGreaterThan(try XCTUnwrap(node.paragraphLayout()).lines.count, 1)
        XCTAssertFalse(node.rollsNumerals)
        XCTAssertFalse(stub.shown.contains(node.id), "a wrapped label lets the Numerals capability go")
        XCTAssertTrue(node.textRasterReady, "the scroll paints the wrapped label's raster")
        XCTAssertEqual(node.textRasterNamespace, engine.namespace)
        XCTAssertTrue(p.owedText.isEmpty)

        // Owing a raster, it fits on one line again and owes none.
        node.dropTextRaster()
        XCTAssertTrue(p.owedText.contains(node.id))
        engine.installPictureFonts([[(false, "sans-serif")]])
        p.scrollPump.scrolled(nil)
        node.layer.displayIfNeeded()
        XCTAssertTrue(node.rollsNumerals)
        XCTAssertTrue(p.owedText.isEmpty)
        XCTAssertNil(node.textRaster)
        XCTAssertTrue(stub.shown.contains(node.id), "a label on one line rolls again")

        // Below the port, inside the lead, the pump's refresh finds it owed.
        move(p, y: 500)
        p.scrollPump.reset()
        engine.installPictureFonts([[(false, "monospace")]])
        RegionTextExecutor.queue.isSuspended = true
        p.refreshVisibleText()
        XCTAssertEqual(rasters.inFlight, 1, "the refresh asks a worker for the wrapped label")
        drain(p)
        XCTAssertTrue(node.textRasterReady)
        XCTAssertEqual(node.textRasterNamespace, engine.namespace)
    }

    /// The layout a tap reads and the pixels that show it are both the
    /// namespace's (`TextNamespace`). A font catalog that moves a link to the
    /// next line, with no change to its paragraph, paints it again where it
    /// shows, with no worker, in the text pass or batch that meets it first.
    func testAFontCatalogChangeRedrawsASettledParagraphWhereATapFindsItsLink() throws {
        let session = fixture("text-catalog-link")
        defer {
            RegionTextExecutor.queue.isSuspended = false
            RegionTextExecutor.queue.waitUntilAllOperationsAreFinished()
            session.destroy()
        }
        let p = session.presenter
        let engine = try XCTUnwrap(p.views[2]?.text)
        let href = "https://example.com/"
        engine.installPictureFonts([[(false, "sans-serif")]])
        let style = ["font_family": 8.0, "font_size": 16.0]
        p.apply(wireBatch([
            ["op": "create", "id": 5, "kind": "text", "style": style],
            ["op": "children", "id": 1, "ids": [2, 5]],
            ["op": "paragraph", "id": 5, "runs": [
                ["id": 6, "parent": 5, "paint": true, "props": ["text": "11111111 "], "style": style],
                ["id": 7, "parent": 5, "paint": true, "props": ["text": "link", "href": href], "style": style],
            ]],
            ["op": "frame", "id": 5, "x": 0.0, "y": 20.0, "w": 300.0, "h": 80.0],
        ]))
        let node = try XCTUnwrap(p.views[5])
        let width = try XCTUnwrap(node.paragraphLayout()).width
        p.apply(wireBatch([["op": "frame", "id": 5, "x": 0.0, "y": 20.0, "w": Double(ceil(width) + 2), "h": 80.0]]))
        func ink(_ family: String) -> CGRect {
            engine.installPictureFonts([[(false, family)]])
            node.dropTextRaster()
            TextRasterizer().ensure(node, urgent: true)
            XCTAssertTrue(node.textRasterReady)
            return node.textMore.rasterInk.ink
        }
        let monospace = ink("monospace"), sans = ink("sans-serif")
        XCTAssertNotEqual(monospace, sans, "the two catalogs paint different glyphs")
        func settle() { p.paintVisibleText(); drain(p); p.refreshVisibleText(); drain(p) }
        func link() throws -> CGRect { try XCTUnwrap(node.inlineRects(try XCTUnwrap(p.inlineText(7))).first) }

        node.dropTextRaster()
        settle()
        XCTAssertTrue(node.textRasterSettled)
        XCTAssertEqual(node.textMore.rasterInk.ink, sans)
        let first = try link()
        XCTAssertEqual(node.inlineLink(at: CGPoint(x: first.midX, y: first.midY)), href, "a tap on line one finds the link")

        // Monospace is wider: the link moves to the next line.
        RegionTextExecutor.queue.isSuspended = true
        engine.installPictureFonts([[(false, "monospace")]])
        p.paintVisibleText()
        let moved = try link()
        XCTAssertGreaterThanOrEqual(moved.minY, first.maxY, "the layout puts the link on the next line")
        XCTAssertEqual(p.textRasters.inFlight, 0, "no worker paints it")
        XCTAssertEqual(node.textRasterNamespace, engine.namespace, "the settled paragraph is painted again")
        XCTAssertTrue(node.textRasterSettled)
        XCTAssertEqual(node.textMore.rasterInk.ink, monospace, "the pixels show the link on the next line")
        XCTAssertEqual(node.inlineLink(at: CGPoint(x: moved.midX, y: moved.midY)), href, "where a tap finds it")

        // A batch that first meets a catalog paints it in its own frame.
        engine.installPictureFonts([[(false, "sans-serif")]])
        p.apply(wireBatch([["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 2000.0]]))
        XCTAssertTrue(node.textRasterSettled && p.textRasters.inFlight == 0)
        XCTAssertEqual(node.textMore.rasterInk.ink, sans)
        XCTAssertEqual(node.inlineLink(at: CGPoint(x: first.midX, y: first.midY)), href)

        // A collection-snapshot-only batch declines its fast path when the
        // text namespace changed, so it reconciles and paints in its own frame too.
        engine.installPictureFonts([[(false, "monospace")]])
        p.apply(wireBatch([["op": "collections", "items": []]]))
        XCTAssertTrue(node.textRasterSettled && p.textRasters.inFlight == 0)
        XCTAssertEqual(node.textRasterNamespace, engine.namespace)
        XCTAssertEqual(node.textMore.rasterInk.ink, monospace)
        XCTAssertEqual(node.inlineLink(at: CGPoint(x: moved.midX, y: moved.midY)), href)
    }

    /// A latched `textRasterFailed` belongs to its key and namespace:
    /// - invalidating an offscreen paragraph clears its key, so `NodeLayer.display()`
    ///   must not fall back to backing-store drawing (`super.display()`);
    /// - changing the font catalog before `reconcileTextNamespace()` runs must let
    ///   `ensure` and `settleVisible` retry rasterizing in the new namespace.
    func testFailedRasterClearsOnNamespaceChangeAndDoesNotFallbackDrawWhenInvalidatedOffscreen() throws {
        let session = fixture("text-failed-namespace")
        defer {
            RegionTextExecutor.queue.isSuspended = false
            RegionTextExecutor.queue.waitUntilAllOperationsAreFinished()
            session.destroy()
        }
        let p = session.presenter, rasters = p.textRasters
        let node = try XCTUnwrap(p.views[2]), engine = try XCTUnwrap(node.text)
        p.apply(wireBatch([["op": "style", "id": 2, "style": ["font_family": 8.0, "font_size": 16.0]]]))
        func ink(_ family: String) -> CGRect {
            engine.installPictureFonts([[(false, family)]])
            node.dropTextRaster()
            TextRasterizer().ensure(node, urgent: true)
            XCTAssertTrue(node.textRasterReady)
            return node.textMore.rasterInk.ink
        }
        let serif = ink("serif")
        XCTAssertNotEqual(ink("monospace"), serif, "the two catalogs paint different glyphs")

        // 1. Force a raster failure in monospace, move offscreen, invalidateText(),
        //    and display: must not allocate a backing store or draw fallback text.
        engine.installPictureFonts([[(false, "monospace")]])
        node.dropTextRaster()
        rasters.dropKept()
        RegionTextExecutor.queue.isSuspended = true
        XCTAssertTrue(rasters.ensure(node, urgent: false))
        let failedKey1 = try XCTUnwrap(node.textRasterKey)
        node.showTextRaster(nil, for: failedKey1)
        XCTAssertTrue(node.textRasterFailed)
        XCTAssertFalse(node.canRasterText)
        move(p, y: 1200)
        XCTAssertFalse(p.textIsVisible(node))
        node.invalidateText()
        XCTAssertTrue(node.textRasterFailed)
        XCTAssertNil(node.textRasterKey)
        node.setNeedsDisplay()
        node.layer.displayIfNeeded()
        XCTAssertFalse(node.drewFallbackText, "an invalidated offscreen paragraph must not fall back to super.display()")
        XCTAssertNil(node.layer.contents)
        drain(p)

        // 2. Move back onscreen, force a raster failure in monospace, then switch
        //    the font catalog to serif without reconciling first: `canRasterText`
        //    and `settleVisible` must retry and paint serif pixels.
        move(p, y: 0)
        XCTAssertTrue(p.textIsVisible(node))
        node.dropTextRaster()
        rasters.dropKept()
        RegionTextExecutor.queue.isSuspended = true
        XCTAssertTrue(rasters.ensure(node, urgent: false))
        let failedKey2 = try XCTUnwrap(node.textRasterKey)
        node.showTextRaster(nil, for: failedKey2)
        XCTAssertTrue(node.textRasterFailed)
        XCTAssertNotNil(node.textRasterKey)
        XCTAssertTrue(node.textRasterNamespaceCurrent)
        XCTAssertFalse(node.canRasterText)

        engine.installPictureFonts([[(false, "serif")]])
        XCTAssertFalse(node.textRasterNamespaceCurrent)
        XCTAssertTrue(node.canRasterText, "a failed raster from an earlier namespace must not block the new namespace")
        RegionTextExecutor.queue.isSuspended = false
        rasters.settleVisible([node])
        drain(p)
        XCTAssertFalse(node.textRasterFailed)
        XCTAssertTrue(node.textRasterReady)
        XCTAssertEqual(node.textRasterNamespace, engine.namespace)
        XCTAssertEqual(node.textMore.rasterInk.ink, serif)
    }
}
#endif
