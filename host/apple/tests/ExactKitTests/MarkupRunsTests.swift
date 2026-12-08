// Markdown source becomes the engine's runs through the archive's seam
// (LLP 1045 D3): what measure expands is what paint expands.
import XCTest
import CoreText
import CExact
@testable import ExactKit
@testable import ExactMarkdown
#if os(macOS)
import AppKit
#else
import UIKit
#endif

final class MarkupRunsTests: XCTestCase {
    override func setUp() {
        super.setUp()
        ExactMarkdown.install() // LLP 1047.001 D4: the capability this tests
    }

    func testNavigationTargetsUseSupportedParsedAbsoluteSchemes() {
        let unsafe = ["javascript:probe", "JaVaScRiPt:probe", "\u{0}\u{1f} javascript:probe",
                      "java\tscript:probe", "java\nscript:probe", "java\rscript:probe",
                      "data:text/html,probe", "vbscript:probe", "file:///tmp/probe", "custom:probe",
                      "blob:https://example.test/id", "about:blank", "ftp://example.test/file",
                      "http://[invalid", "/relative/path", "../sibling", "//example.test/path", "#local"]
        for href in unsafe { XCTAssertNil(MarkupRuns.navigationURL(href), href) }
        for href in ["https://example.test/x", "HTTP://example.test/x", "mailto:test@example.test", "tel:+15551234567"] {
            XCTAssertNotNil(MarkupRuns.navigationURL(href), href)
        }
        let base = Run(text: "", size: 16, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        for href in ["javascript:probe", "data:text/plain,probe", "file:///tmp/probe", "custom:probe", "relative", "../sibling", "//example.test/path"] {
            let runs = MarkupRuns.expand("[visible](\(href))", base: base, color: nil)
            XCTAssertEqual(runs.map(\.text).joined(), "visible", href)
            XCTAssertTrue(runs.allSatisfy { $0.href.isEmpty }, href)
            XCTAssertTrue(runs.allSatisfy { !$0.decoration.contains("underline") }, href)
        }
        // An absolute path needs no document base: a location in the app,
        // followed through the navigation root (notes diary, LLP 1045 D4).
        let path = MarkupRuns.expand("[Ideas](/note/3)", base: base, color: nil)
        XCTAssertEqual(path.first { $0.text == "Ideas" }?.href, "/note/3")
        XCTAssertEqual(path.first { $0.text == "Ideas" }?.decoration, "underline")
    }

    func testASourceExpandsIntoStyledRunsAgainstTheNodesFont() {
        let base = Run(text: "", size: 16, weight: 400, family: 0, italic: false, lineHeight: 24, letterSpacing: 0)
        let runs = MarkupRuns.expand("# Title\n\nSome **bold** and `code` and [a link](https://e.dev).", base: base, color: [10, 20, 30, 255])
        XCTAssertEqual(runs.map(\.text).joined(), "Title\n\nSome bold and code and a link.")
        let title = runs[0]
        XCTAssertEqual(title.size, 26); XCTAssertEqual(title.weight, 700)
        XCTAssertEqual(title.lineHeight, 24, "a length does not scale with the heading")
        XCTAssertEqual(runs.first { $0.text == "bold" }?.weight, 700)
        XCTAssertEqual(runs.first { $0.text == "code" }?.family, MarkupRuns.monospaceFamily)
        let link = runs.first { $0.text == "a link" }!
        XCTAssertEqual(link.href, "https://e.dev"); XCTAssertEqual(link.decoration, "underline")
        XCTAssertEqual(link.color, [10, 20, 30, 255])
        // The gap between blocks is a short line free of the node's line height.
        let gap = runs.first { $0.text == "\n" && $0.size < 16 }!
        XCTAssertNil(gap.lineHeight)
        XCTAssertEqual(MarkupRuns.expand("", base: base, color: nil), [])
    }

    /// A wrapped heading's lines are its own leading apart: 1.5 times its 26
    /// points, where the body's 16 would give 24.
    private func assertAWrappedHeadingKeepsItsOwnLeading(in session: ExactSession) throws {
        let node = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-wrapped" })
        let layout = try XCTUnwrap(node.paragraphLayout())
        XCTAssertEqual(Array(layout.lineBottoms.prefix(2)), [39, 78])
        XCTAssertEqual(layout.baselines.dropFirst().first.map { $0 - layout.baselines[0] }, 39)
        XCTAssertEqual(try XCTUnwrap(layout.lineBottoms.last), node.layoutBounds.height, accuracy: 0.01)
    }

    #if os(iOS)
    func testMarkdownHeadingUsesItsOwnSizeToResolveBodyLeading() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let session = ExactApp.shared.makeSession(label: "markdown-leading")
        defer { session.destroy() }
        XCTAssertNil(session.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)),
                                  size: CGSize(width: 320, height: 800)).error)
        session.apply(session.runtime.setRootFontSize(17))
        for name in ["markdown", "markdown-length"] {
            let node = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == name }, name)
            let spec = node.paragraphSpec()
            let heading = try XCTUnwrap(spec.runs.first { $0.text.hasPrefix("Heading") })
            let paragraph = try XCTUnwrap(spec.runs.first { $0.text.hasPrefix("Paragraph") })
            let numeric = name == "markdown"
            let pitch = numeric ? CGFloat(Float(22.0 / 17.0 * Double(heading.size))) : 30
            XCTAssertEqual(heading.lineHeight, pitch)
            XCTAssertEqual(paragraph.lineHeight, numeric ? 22 : 30)
            let layout = try XCTUnwrap(node.paragraphLayout())
            XCTAssertGreaterThan(try XCTUnwrap(layout.lineBottoms.first), heading.size)
            let bottom = try XCTUnwrap(layout.lineBottoms.last)
            XCTAssertEqual(bottom - (try XCTUnwrap(layout.lineBottoms.dropLast().last)), numeric ? 22 : 30)
            XCTAssertEqual(bottom, node.layoutBounds.height, accuracy: 0.01)
        }
        try assertAWrappedHeadingKeepsItsOwnLeading(in: session)
    }
    #endif

    #if os(macOS)
    func testMarkdownHeadingResolvesARatioAtItsOwnSizeButKeepsALength() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let session = ExactApp.shared.makeSession(label: "markdown-leading")
        defer { session.destroy() }
        XCTAssertNil(session.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)),
                                  size: CGSize(width: 320, height: 800)).error)
        let cases: [(String, CGFloat)] = [("markdown-authored-ratio", 39), ("markdown-authored-length", 24)]
        for (name, pitch) in cases {
            let node = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == name }, name)
            let spec = node.paragraphSpec()
            let heading = try XCTUnwrap(spec.runs.first { $0.text.hasPrefix("Heading") })
            let paragraph = try XCTUnwrap(spec.runs.first { $0.text.hasPrefix("Paragraph") })
            XCTAssertEqual(heading.size, 26, name)
            XCTAssertEqual(heading.lineHeight, pitch, name)
            XCTAssertEqual(paragraph.lineHeight, 24, name)
            let layout = try XCTUnwrap(node.paragraphLayout())
            XCTAssertEqual(try XCTUnwrap(layout.lineBottoms.last), node.layoutBounds.height, accuracy: 0.01, name)
        }
        try assertAWrappedHeadingKeepsItsOwnLeading(in: session)
    }
    #endif

    /// LLP 1115.000 D12.3: under Bold Text the kernel steps the node's
    /// weight; a piece's own bold takes the same step (700 to 900).
    func testBoldTextStepsAPiecesOwnWeight() {
        let base = Run(text: "", size: 16, weight: 600, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        let runs = MarkupRuns.expand("Some **bold**", base: base, color: nil, boldText: true)
        XCTAssertEqual(runs.first { $0.text == "Some " }?.weight, 600)
        XCTAssertEqual(runs.first { $0.text == "bold" }?.weight, 900)
        XCTAssertEqual([400, 450, 700, 1000].map(TextEngine.bolder), [600, 650, 900, 1000])
    }

    func testMarkersTakeTheInkAtReducedOpacity() {
        let base = Run(text: "", size: 16, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        let runs = MarkupRuns.expand("- one\n\n> quoted", base: base, color: [0, 0, 0, 255])
        let bullet = runs.first { $0.text.hasPrefix("•") }!
        XCTAssertEqual(bullet.color?[3], 255 * 0.62)
        XCTAssertEqual(runs.first { $0.text == "quoted" }?.color?[3], 255 * 0.62)
        // The item's text is its own run, followed by the block's newline glyph.
        XCTAssertEqual(runs.first { $0.text == "one" }?.color?[3], 255)
        // The item's runs carry its indent, its marker hung before it (LLP 1045 D4).
        XCTAssertTrue(bullet.hang); XCTAssertEqual(bullet.indent, 40)
        XCTAssertEqual(runs.first { $0.text == "one" }?.indent, 40)
        XCTAssertEqual(runs.first { $0.text == "quoted" }?.indent, 0)
    }

    /// Gate 1 (LLP 1045 D3, D5): a `field-sizing: content` Markdown editor
    /// measures the same height and line widths that TextKit 2 draws — with a
    /// heading, a wrapped list (including continuation indent) and a link —
    /// when unfocused and with the caret in each block.
    @MainActor func testContentSizedMarkdownEditorMeasuresWhatItDrawsInEveryBlockAndWhenUnfocused() throws {
        #if os(macOS)
        _ = NSApplication.shared
        #endif
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let session = ExactApp.shared.makeSession(label: "markdown-content-sized")
        defer { session.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 800)
        #if os(macOS)
        let window = NSWindow(contentRect: bounds, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = ExactView(session: session)
        defer { window.makeFirstResponder(nil); window.close() }
        #else
        let window = UIWindow(frame: bounds)
        session.presenter.viewport.frame = bounds
        window.addSubview(session.presenter.viewport)
        window.makeKeyAndVisible()
        defer { window.endEditing(true); window.isHidden = true }
        #endif
        XCTAssertNil(session.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)
        let node = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let after = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-after" })
        let f = try XCTUnwrap(node.textArea as? TextArea)
        let engine = try XCTUnwrap(node.text)
        let source = node.props["value"] ?? ""
        let text = source as NSString
        let width = node.contentBox().width
        XCTAssertEqual(width, 136, accuracy: 0.5)
        let headingPos = text.range(of: "heading").location
        let listPos = text.range(of: "list item").location
        let linkPos = text.range(of: "a link").location

        func drawnGeometry() throws -> (height: CGFloat, lineWidths: [CGFloat], lineCount: Int) {
            let manager = try XCTUnwrap(f.textLayoutManager)
            manager.ensureLayout(for: manager.documentRange)
            var height: CGFloat = 0
            var widths: [CGFloat] = []
            manager.enumerateTextLayoutFragments(from: manager.documentRange.location, options: [.ensuresLayout]) { fragment in
                height = max(height, fragment.layoutFragmentFrame.maxY)
                let frameX = fragment.layoutFragmentFrame.minX
                for line in fragment.textLineFragments {
                    widths.append(frameX + line.typographicBounds.maxX)
                }
                return true
            }
            return (height, widths, widths.count)
        }

        func measuredGeometry(reveal: NSRange?) -> (height: CGFloat, lineWidths: [CGFloat], lineCount: Int) {
            let base = Run(text: "", size: 16, weight: 400, family: 0, italic: false, lineHeight: node.usedLineHeight, letterSpacing: 0)
            let runs = MarkupRuns.editor(source, base: base, atoms: MarkdownAtoms(), width: width, reveal: reveal, font: { engine.font($0) })
            var spec = Spec(runs: runs, align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 1, direction: 0, whiteSpace: 1, strut: base)
            spec.textKitLines = true
            let p = engine.paragraph(spec, width: width)
            let widths = p.lines.indices.map { i -> CGFloat in
                let line = p.lines[i]
                let range = CTLineGetStringRange(line)
                let indent = p.insets.at(range.location).width
                let drawn = CGFloat(CTLineGetTypographicBounds(line, nil, nil, nil))
                return drawn + indent
            }
            return (p.height, widths, p.lines.count)
        }

        func assertParity(_ label: String, reveal: NSRange?) throws {
            let drawn = try drawnGeometry()
            let measured = measuredGeometry(reveal: reveal)
            XCTAssertEqual(measured.lineCount, drawn.lineCount, "\(label): line count")
            XCTAssertEqual(node.layoutBounds.height, measured.height, accuracy: 1.0, "\(label): frame height matches engine measure")
            XCTAssertEqual(node.layoutBounds.height, drawn.height, accuracy: 2.0, "\(label): frame height matches TextKit 2 drawn height")
            for (i, (m, d)) in zip(measured.lineWidths, drawn.lineWidths).enumerated() {
                XCTAssertEqual(m, d, accuracy: 2.5, "\(label): line \(i) width")
            }
            #if os(macOS)
            let savedScale = engine.lineScale
            _ = engine.setLineScale(savedScale == 2 ? 1 : 2)
            defer { _ = engine.setLineScale(savedScale) }
            XCTAssertEqual(node.layoutBounds.height, measuredGeometry(reveal: reveal).height, accuracy: 1.0, "\(label): alternate scale engine measure")
            #endif
        }

        // 1. Unfocused: heading is 1 line, link paragraph is 1 line.
        let unfocusedHeight = node.layoutBounds.height
        let unfocusedAfterY = after.frame.minY
        let unfocusedDrawn = try drawnGeometry()
        try assertParity("unfocused", reveal: nil)

        // 2. Focus with caret in heading: `# ` reveals and wraps heading onto 2 lines.
        let headingSel = NSRange(location: headingPos, length: 0)
        #if os(macOS)
        XCTAssertTrue(window.makeFirstResponder(f))
        f.setSelectedRange(headingSel)
        #else
        XCTAssertTrue(f.becomeFirstResponder())
        f.selectedRange = headingSel
        #endif
        let headingHeight = node.layoutBounds.height
        XCTAssertGreaterThan(headingHeight, unfocusedHeight + 10, "revealing `# ` wraps the heading and grows the field")
        XCTAssertEqual(after.frame.minY - unfocusedAfterY, headingHeight - unfocusedHeight, accuracy: 1.0, "sibling moves with the field")
        try assertParity("caret in heading", reveal: headingSel)

        // 3. Caret in list item: heading unwraps; list keeps continuation indent on wrapped lines.
        let listSel = NSRange(location: listPos, length: 0)
        #if os(macOS)
        f.setSelectedRange(listSel)
        #else
        f.selectedRange = listSel
        #endif
        XCTAssertLessThan(node.layoutBounds.height, headingHeight - 10, "leaving the heading unwraps it")
        XCTAssertEqual(node.layoutBounds.height, unfocusedHeight, accuracy: 1.0)
        try assertParity("caret in list", reveal: listSel)

        // 4. Caret in link paragraph: `**` and `[` reveal (destination stays hidden) and wrap.
        let linkSel = NSRange(location: linkPos, length: 0)
        #if os(macOS)
        f.setSelectedRange(linkSel)
        #else
        f.selectedRange = linkSel
        #endif
        XCTAssertGreaterThan(node.layoutBounds.height, unfocusedHeight + 10, "revealing marks in the link paragraph wraps it")
        try assertParity("caret in link", reveal: linkSel)

        // 5. Blur: returns to unfocused height and line count.
        #if os(macOS)
        window.makeFirstResponder(nil)
        #else
        XCTAssertTrue(f.resignFirstResponder())
        #endif
        XCTAssertEqual(node.layoutBounds.height, unfocusedHeight, accuracy: 1.0)
        XCTAssertEqual(after.frame.minY, unfocusedAfterY, accuracy: 1.0)
        XCTAssertEqual(try drawnGeometry().lineCount, unfocusedDrawn.lineCount)
        try assertParity("blurred", reveal: nil)

        // 6. Authored `line-height: 100px`: TextKit clears authored line-height
        // on headings, so revealing `# ` adds one natural-height heading line,
        // not a 100 px strut line.
        let tallNode = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized-tall-leading" })
        let tallField = try XCTUnwrap(tallNode.textArea as? TextArea)
        func tallDrawnHeight() throws -> CGFloat {
            let manager = try XCTUnwrap(tallField.textLayoutManager)
            manager.ensureLayout(for: manager.documentRange)
            var height: CGFloat = 0
            manager.enumerateTextLayoutFragments(from: manager.documentRange.location, options: [.ensuresLayout]) {
                height = max(height, $0.layoutFragmentFrame.maxY); return true
            }
            return height
        }
        let tallUnfocused = tallNode.layoutBounds.height
        let tallUnfocusedDrawn = try tallDrawnHeight()
        #if os(macOS)
        XCTAssertTrue(window.makeFirstResponder(tallField))
        tallField.setSelectedRange(headingSel)
        #else
        XCTAssertTrue(tallField.becomeFirstResponder())
        tallField.selectedRange = headingSel
        #endif
        let tallHeading = tallNode.layoutBounds.height
        let tallHeadingDrawn = try tallDrawnHeight()
        let drawnGrowth = tallHeadingDrawn - tallUnfocusedDrawn
        let measuredGrowth = tallHeading - tallUnfocused
        XCTAssertGreaterThan(drawnGrowth, 10, "revealing `# ` wraps the heading onto a second natural-height line")
        XCTAssertLessThan(drawnGrowth, 50, "heading line is natural height, not 100 px")
        XCTAssertEqual(measuredGrowth, drawnGrowth, accuracy: 2.0, "authored line-height heading wrap grows by one natural heading line")
        #if os(macOS)
        tallField.setSelectedRange(linkSel)
        #else
        tallField.selectedRange = linkSel
        #endif
        let tallLink = tallNode.layoutBounds.height
        XCTAssertEqual(tallLink - tallUnfocused, 100, accuracy: 2.0, "wrapping a body paragraph still grows by the authored 100 px line-height")
        #if os(macOS)
        window.makeFirstResponder(nil)
        #else
        XCTAssertTrue(tallField.resignFirstResponder())
        #endif
        XCTAssertEqual(tallNode.layoutBounds.height, tallUnfocused, accuracy: 1.0)
    }

    /// A run's continuation indent and another's clone edges, with the
    /// rest of their specs arranged to write the same bytes after them, key
    /// different answers.
    func testAContinuationIndentAndCloneEdgesKeyDifferentAnswers() {
        var r1 = Run(text: "a", size: 16, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        r1.continuationIndent = 20
        var s1 = Spec(runs: [r1], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0, direction: 0, whiteSpace: 0, strut: nil)
        s1.emergencyBreaks = [0, 0, 0, 0]

        var r2 = Run(text: "a", size: 16, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        r2.cloneEdges = InlineCloneEdges(start: 0, end: 20, joinStart: 0, joinEnd: 0)
        let s2 = Spec(runs: [r2], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0, direction: 0, whiteSpace: 4, strut: nil)

        var k1: [UInt8] = [], k2: [UInt8] = []
        _ = TextAnswerKey.write(s1, into: &k1)
        _ = TextAnswerKey.write(s2, into: &k2)
        XCTAssertNotEqual(k1, k2)
    }

    /// The editor's measure breaks lines where its shown text may break,
    /// between ideographs and after a hyphen, whatever syntax is hidden
    /// there; a heading with no text keeps its line.
    func testTheEditorsMeasureBreaksWhereItsShownTextMay() {
        let engine = TextEngine(resolve: { _ in nil })
        let base = Run(text: "", size: 16, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        func measure(_ source: String, width: CGFloat, plain: Bool) -> Paragraph {
            let runs: [Run]
            if plain {
                var r = base; r.text = source
                runs = [r]
            } else {
                runs = MarkupRuns.editor(source, base: base, atoms: MarkdownAtoms(), width: width, reveal: nil, font: { engine.font($0) })
            }
            let spec = Spec(runs: runs, align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0, direction: 0, whiteSpace: 1, strut: base)
            return engine.paragraph(spec, width: width)
        }
        // CJK ideographs break after each character despite hidden `**`.
        let cjk = measure("甲**乙**丙", width: 22, plain: false)
        let cjkPlain = measure("甲乙丙", width: 22, plain: true)
        XCTAssertEqual(cjk.lines.count, 3)
        XCTAssertEqual(cjk.lines.count, cjkPlain.lines.count)
        // Hyphenated word breaks after `pre-` despite hidden `**` or link destination.
        let hyph = measure("pre-**formatted**", width: 80, plain: false)
        let hyphLink = measure("[pre-](https://example.com)formatted", width: 80, plain: false)
        let hyphPlain = measure("pre-formatted", width: 80, plain: true)
        XCTAssertEqual(hyph.lines.count, 2)
        XCTAssertEqual(hyphLink.lines.count, 2)
        XCTAssertEqual(hyph.lines.count, hyphPlain.lines.count)
        // An empty unfocused heading keeps its heading line height.
        let emptyHeading = measure("# \nBody", width: 200, plain: false)
        let titledHeading = measure("# X\nBody", width: 200, plain: false)
        XCTAssertEqual(emptyHeading.lines.count, 2)
        XCTAssertEqual(emptyHeading.height, titledHeading.height, accuracy: 0.5)
    }

    /// A footnote mark outside the blocks the selection touches is drawn at
    /// 0.75 of the size, and at full size in a touched block: hiding no
    /// syntax, focus and blur still change how the field wraps, and a field
    /// sized by its text is measured again for each.
    @MainActor func testAFootnoteMarksSizeOnFocusAndBlurRemeasuresTheField() throws {
        #if os(macOS)
        _ = NSApplication.shared
        #endif
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let session = ExactApp.shared.makeSession(label: "markdown-footnote")
        defer { session.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 800)
        #if os(macOS)
        let window = NSWindow(contentRect: bounds, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = ExactView(session: session)
        defer { window.makeFirstResponder(nil); window.close() }
        #else
        let window = UIWindow(frame: bounds)
        session.presenter.viewport.frame = bounds
        window.addSubview(session.presenter.viewport)
        window.makeKeyAndVisible()
        defer { window.endEditing(true); window.isHidden = true }
        #endif
        XCTAssertNil(session.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)
        let node = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-footnote" })
        let f = try XCTUnwrap(node.textArea as? TextArea)
        func drawn() throws -> (height: CGFloat, lines: Int) {
            let manager = try XCTUnwrap(f.textLayoutManager)
            manager.ensureLayout(for: manager.documentRange)
            var height: CGFloat = 0, lines = 0
            manager.enumerateTextLayoutFragments(from: manager.documentRange.location, options: [.ensuresLayout]) {
                height = max(height, $0.layoutFragmentFrame.maxY); lines += $0.textLineFragments.count; return true
            }
            return (height, lines)
        }
        let unfocused = node.layoutBounds.height
        let unfocusedDrawn = try drawn()
        XCTAssertEqual(unfocusedDrawn.lines, 1, "the small mark fits one line")
        XCTAssertEqual(unfocused, unfocusedDrawn.height, accuracy: 1.0, "unfocused raised footnote matches TextKit 2 drawn height")
        #if os(macOS)
        XCTAssertTrue(window.makeFirstResponder(f))
        f.setSelectedRange(NSRange(location: 5, length: 0))
        #else
        XCTAssertTrue(f.becomeFirstResponder())
        f.selectedRange = NSRange(location: 5, length: 0)
        #endif
        let focusedDrawn = try drawn()
        XCTAssertEqual(focusedDrawn.lines, 2, "the full-size mark wraps")
        XCTAssertEqual(node.layoutBounds.height, focusedDrawn.height, accuracy: 2.0, "measured again on focus")
        #if os(macOS)
        window.makeFirstResponder(nil)
        #else
        XCTAssertTrue(f.resignFirstResponder())
        #endif
        let blurredDrawn = try drawn()
        XCTAssertEqual(blurredDrawn.lines, 1)
        XCTAssertEqual(node.layoutBounds.height, unfocused, accuracy: 1.0, "measured again on blur")
        XCTAssertEqual(node.layoutBounds.height, blurredDrawn.height, accuracy: 1.0, "blurred raised footnote matches TextKit 2 drawn height")
    }

    /// An empty Markdown text area sized by its text measures its placeholder
    /// as the plain text the field draws: `\*` keeps its backslash.
    @MainActor func testAMarkdownTextAreasPlaceholderMeasuresAsPlainText() throws {
        #if os(macOS)
        _ = NSApplication.shared
        #endif
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let session = ExactApp.shared.makeSession(label: "markdown-placeholder")
        defer { session.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 800)
        XCTAssertNil(session.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: bounds.size).error)
        let md = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-placeholder" })
        let plain = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "plain-placeholder" })
        XCTAssertEqual(md.props["placeholder"], "\\* \\* \\*")
        XCTAssertEqual(md.layoutBounds.width, plain.layoutBounds.width, accuracy: 0.5, "literal placeholder measures as plain text")
        XCTAssertEqual(md.layoutBounds.height, plain.layoutBounds.height, accuracy: 0.5)
    }

    /// A restart (`boot(plan:)` over a running app) measures the new tree
    /// before the old views are let go: the old field's teardown leaves the
    /// new one's measure alone, so revealing its heading measures it again.
    @MainActor func testARestartKeepsTheNewFieldsMeasure() throws {
        #if os(macOS)
        _ = NSApplication.shared
        #endif
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let bytes = try Data(contentsOf: URL(fileURLWithPath: path))
        let session = ExactApp.shared.makeSession(label: "markdown-restart")
        defer { session.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 800)
        #if os(macOS)
        let window = NSWindow(contentRect: bounds, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = ExactView(session: session)
        defer { window.makeFirstResponder(nil); window.close() }
        #else
        let window = UIWindow(frame: bounds)
        session.presenter.viewport.frame = bounds
        window.addSubview(session.presenter.viewport)
        window.makeKeyAndVisible()
        defer { window.endEditing(true); window.isHidden = true }
        #endif
        func revealHeading(_ label: String) throws -> TextArea {
            let node = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" }, label)
            let f = try XCTUnwrap(node.textArea as? TextArea, label)
            let unfocused = node.layoutBounds.height
            #if os(macOS)
            XCTAssertTrue(window.makeFirstResponder(f), label)
            f.setSelectedRange(NSRange(location: 4, length: 0))
            #else
            XCTAssertTrue(f.becomeFirstResponder(), label)
            f.selectedRange = NSRange(location: 4, length: 0)
            #endif
            XCTAssertGreaterThan(node.layoutBounds.height, unfocused + 10, "\(label): the shown `# ` wraps the heading")
            return f
        }
        XCTAssertNil(session.boot(plan: bytes, size: bounds.size).error)
        let first = try revealHeading("first boot")
        XCTAssertNil(session.boot(plan: bytes, size: bounds.size).error)
        XCTAssertFalse(try revealHeading("restart") === first, "the restart's field is a new view")
    }

    /// Hot reload (`session.apply`) retains a focused Markdown text area on a
    /// fresh text engine: its frame keeps the revealed heading's extra line,
    /// and later caret moves still measure as drawn.
    @MainActor func testAHotReloadKeepsARetainedFocusedEditorsHeight() throws {
        #if os(macOS)
        _ = NSApplication.shared
        #endif
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let bytes = try Data(contentsOf: URL(fileURLWithPath: path))
        let session = ExactApp.shared.makeSession(label: "markdown-hot-reload")
        defer { session.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 800)
        #if os(macOS)
        let window = NSWindow(contentRect: bounds, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = ExactView(session: session)
        defer { window.makeFirstResponder(nil); window.close() }
        #else
        let window = UIWindow(frame: bounds)
        session.presenter.viewport.frame = bounds
        window.addSubview(session.presenter.viewport)
        window.makeKeyAndVisible()
        defer { window.endEditing(true); window.isHidden = true }
        #endif
        XCTAssertNil(session.boot(plan: bytes, size: bounds.size).error)
        let node = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let f = try XCTUnwrap(node.textArea as? TextArea)
        let source = (node.props["value"] ?? "") as NSString
        let listPos = source.range(of: "list item").location
        let unfocused = node.layoutBounds.height
        #if os(macOS)
        XCTAssertTrue(window.makeFirstResponder(f))
        f.setSelectedRange(NSRange(location: 4, length: 0))
        #else
        XCTAssertTrue(f.becomeFirstResponder())
        f.selectedRange = NSRange(location: 4, length: 0)
        #endif
        let headingHeight = node.layoutBounds.height
        XCTAssertGreaterThan(headingHeight, unfocused + 10, "revealing `# ` grows the field before hot reload")

        XCTAssertTrue(session.apply(bytes), "hot reload applies the plan")
        waitForMainQueue()
        let after = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let active = try XCTUnwrap(after.textArea as? TextArea)
        #if os(macOS)
        XCTAssertTrue(active === f, "hot reload retains the live text view")
        #else
        XCTAssertTrue(active.isFirstResponder, "hot reload restores focus on iOS")
        #endif
        XCTAssertEqual(after.layoutBounds.height, headingHeight, accuracy: 1.0, "retained focused editor keeps its revealed height immediately after hot reload")

        #if os(macOS)
        active.setSelectedRange(NSRange(location: 5, length: 0))
        #else
        active.selectedRange = NSRange(location: 5, length: 0)
        #endif
        XCTAssertEqual(after.layoutBounds.height, headingHeight, accuracy: 1.0, "caret move inside the revealed block keeps its height")

        #if os(macOS)
        active.setSelectedRange(NSRange(location: listPos, length: 0))
        #else
        active.selectedRange = NSRange(location: listPos, length: 0)
        #endif
        XCTAssertEqual(after.layoutBounds.height, unfocused, accuracy: 1.0, "moving out of the heading shrinks the field after hot reload")
    }

    /// A candidate text engine measures a retained focused editor before the
    /// live text view owns its entry: reclaiming ownership with a live reveal
    /// must request a remeasure even when the view's own `layoutChanged` says
    /// its pre-reload syntax was unchanged.
    func testUpdateEditorRevealRemeasuresWhenOwnershipMovesToAFreshEngine() {
        let presented = PresentedText()
        var request = ExactMeasureRequest()
        request.view = 42
        request.node_index = 7
        request.node_generation = 3
        request.revision = 11
        XCTAssertNil(presented.editorRevealAndStamp(request), "fresh candidate measures without a reveal")

        let ownerObject = NSObject(), otherObject = NSObject()
        let owner = ObjectIdentifier(ownerObject)
        let reveal = NSRange(location: 4, length: 0)
        XCTAssertTrue(presented.updateEditorReveal(42, owner: owner, reveal, layoutChanged: false),
                      "reclaiming ownership onto a fresh engine remeasures when measuredReveal != reveal")
        XCTAssertEqual(presented.editorRevealAndStamp(request), reveal)
        XCTAssertFalse(presented.updateEditorReveal(42, owner: owner, reveal, layoutChanged: false),
                       "once measured with the same owner and reveal, unchanged syntax skips remeasure")

        let other = ObjectIdentifier(otherObject)
        var unfocused = ExactMeasureRequest()
        unfocused.view = 43
        unfocused.node_index = 8
        unfocused.node_generation = 1
        unfocused.revision = 1
        XCTAssertNil(presented.editorRevealAndStamp(unfocused))
        XCTAssertFalse(presented.updateEditorReveal(43, owner: other, nil, layoutChanged: false),
                       "an unfocused retained editor whose candidate already measured unfocused skips remeasure")
    }

    /// Introducing a runtime `font-family` stack on a sibling installs a new
    /// font catalog asynchronously on main without erasing live editors'
    /// measurement stamps.
    @MainActor func testInstallingARuntimeFontStackPreservesALiveEditorsMeasureStamp() throws {
        #if os(macOS)
        _ = NSApplication.shared
        #endif
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let bytes = try Data(contentsOf: URL(fileURLWithPath: path))
        let session = ExactApp.shared.makeSession(label: "markdown-runtime-font")
        defer { session.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 800)
        #if os(macOS)
        let window = NSWindow(contentRect: bounds, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = ExactView(session: session)
        defer { window.makeFirstResponder(nil); window.close() }
        #else
        let window = UIWindow(frame: bounds)
        session.presenter.viewport.frame = bounds
        window.addSubview(session.presenter.viewport)
        window.makeKeyAndVisible()
        defer { window.endEditing(true); window.isHidden = true }
        #endif
        XCTAssertNil(session.boot(plan: bytes, size: bounds.size).error)
        let node = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let button = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "install-runtime-font" })
        let f = try XCTUnwrap(node.textArea as? TextArea)
        let unfocused = node.layoutBounds.height

        session.presenter.press(button.id)
        waitForMainQueue()

        #if os(macOS)
        XCTAssertTrue(window.makeFirstResponder(f))
        f.setSelectedRange(NSRange(location: 4, length: 0))
        #else
        XCTAssertTrue(f.becomeFirstResponder())
        f.selectedRange = NSRange(location: 4, length: 0)
        #endif
        XCTAssertGreaterThan(node.layoutBounds.height, unfocused + 10, "revealing `# ` still remeasures after a runtime font stack installs")
    }

    /// Many consecutive backslash escapes measure in one pass without
    /// quadratic string copying, each backslash a hidden filler run of its
    /// own as TextKit 2 draws it, flushing cleanly across style changes.
    func testMeasuringManyEscapesTakesEachBackslashAsAFiller() {
        let engine = TextEngine(resolve: { _ in nil })
        let base = Run(text: "", size: 16, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        let count = 10_000
        let source = String(repeating: "\\!", count: count)
        let runs = MarkupRuns.editor(source, base: base, atoms: MarkdownAtoms(), width: 300, reveal: nil, font: { engine.font($0) })
        XCTAssertEqual(runs.count, 2 * count)
        XCTAssertEqual(runs.map(\.text).joined(), String(repeating: "\u{2060}!", count: count))
        XCTAssertEqual(runs.filter(\.hidden).count, count, "each filler is a run of its own")

        let mixed = MarkupRuns.editor("\\!a **\\!b** \\!c", base: base, atoms: MarkdownAtoms(), width: 300, reveal: nil, font: { engine.font($0) })
        let shown = mixed.filter { !$0.hidden }
        XCTAssertEqual(shown.map(\.text), ["!a ", "!b", " ", "!c"])
        XCTAssertEqual(shown.map(\.weight), [400, 700, 400, 400])
        XCTAssertTrue(mixed.filter(\.hidden).allSatisfy { $0.text == "\u{200B}" || $0.text == "\u{2060}" })
    }

    /// A run's `baselineOffset` keys a distinct answer and enlarges a normal
    /// line box to cover the raised glyphs without affecting explicit line-height.
    func testBaselineOffsetKeysDifferentAnswersAndEnlargesNormalLines() {
        let engine = TextEngine(resolve: { _ in nil })
        let plain = Run(text: "x", size: 12, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        var raised = plain
        raised.baselineOffset = 16 * 0.33
        let sPlain = Spec(runs: [plain], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0, direction: 0, whiteSpace: 1, strut: Run(text: "", size: 16, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0))
        let sRaised = Spec(runs: [raised], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0, direction: 0, whiteSpace: 1, strut: sPlain.strut)

        var kPlain: [UInt8] = [], kRaised: [UInt8] = []
        _ = TextAnswerKey.write(sPlain, into: &kPlain)
        _ = TextAnswerKey.write(sRaised, into: &kRaised)
        XCTAssertNotEqual(kPlain, kRaised)
        XCTAssertFalse(sRaised.reusesMeasuredGlyphs)

        let pPlain = engine.paragraph(sPlain, width: 200)
        let pRaised = engine.paragraph(sRaised, width: 200)
        XCTAssertGreaterThan(pRaised.height, pPlain.height + 1.5, "raised mark enlarges a normal line box")
    }

    /// Hot reload while a press/drag is active keeps the frozen pre-press
    /// revealed height on screen until the press ends.
    @MainActor func testAHotReloadDuringAPressKeepsTheFrozenRevealedHeight() throws {
        #if os(macOS)
        _ = NSApplication.shared
        #endif
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_BODY_LEADING_PLAN"])
        let bytes = try Data(contentsOf: URL(fileURLWithPath: path))
        let session = ExactApp.shared.makeSession(label: "markdown-hot-reload-press")
        defer { session.destroy() }
        let bounds = CGRect(x: 0, y: 0, width: 320, height: 800)
        #if os(macOS)
        let window = NSWindow(contentRect: bounds, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = ExactView(session: session)
        defer { window.makeFirstResponder(nil); window.close() }
        #else
        let window = UIWindow(frame: bounds)
        session.presenter.viewport.frame = bounds
        window.addSubview(session.presenter.viewport)
        window.makeKeyAndVisible()
        defer { window.endEditing(true); window.isHidden = true }
        #endif
        XCTAssertNil(session.boot(plan: bytes, size: bounds.size).error)
        let node = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let f = try XCTUnwrap(node.textArea as? TextArea)
        let source = (node.props["value"] ?? "") as NSString
        let listPos = source.range(of: "list item").location
        let unfocused = node.layoutBounds.height
        #if os(macOS)
        XCTAssertTrue(window.makeFirstResponder(f))
        f.setSelectedRange(NSRange(location: 4, length: 0))
        #else
        XCTAssertTrue(f.becomeFirstResponder())
        f.selectedRange = NSRange(location: 4, length: 0)
        #endif
        let headingHeight = node.layoutBounds.height
        XCTAssertGreaterThan(headingHeight, unfocused + 10)

        // Start a drag with the revealed 2-line heading frozen on screen.
        f.markup?.pressing = true
        #if os(macOS)
        f.setSelectedRange(NSRange(location: listPos, length: 0))
        XCTAssertTrue(session.apply(bytes), "hot reload applies during press")
        waitForMainQueue()
        let after = try XCTUnwrap(session.presenter.views.values.first { $0.props["testId"] == "markdown-content-sized" })
        let active = try XCTUnwrap(after.textArea as? TextArea)
        XCTAssertTrue(active === f, "hot reload retains the live text view during press")
        XCTAssertEqual(after.layoutBounds.height, headingHeight, accuracy: 1.0, "pressing editor keeps its frozen 2-line revealed height across hot reload")

        // Ending the press unfreezes and shrinks to the list item's 1-line heading height.
        active.markup?.pressing = false
        after.restyleMarkup(selectionMoved: true)
        waitForMainQueue()
        XCTAssertEqual(after.layoutBounds.height, unfocused, accuracy: 1.0, "releasing the press remeasures for the new block")
        #else
        // On iOS, `session.apply` replaces the tree (abi.rs:832), so test
        // `syncRetainedEditors` directly over a fresh unfocused measure while
        // the editor is pressing with the heading frozen on screen.
        f.selectedRange = NSRange(location: listPos, length: 0)
        if let stamp = session.text.editorStamp(for: node.id) {
            session.text.clearAllEditorReveals()
            var req = ExactMeasureRequest()
            req.view = node.id
            req.node_index = stamp.index
            req.node_generation = stamp.generation
            req.revision = stamp.revision
            XCTAssertNil((session.text.presentation as? PresentedText)?.editorRevealAndStamp(req))
        }
        session.syncRetainedEditors()
        waitForMainQueue()
        XCTAssertEqual(node.layoutBounds.height, headingHeight, accuracy: 1.0, "pressing editor keeps its frozen 2-line revealed height after syncRetainedEditors")

        f.markup?.pressing = false
        node.restyleMarkup(selectionMoved: true)
        waitForMainQueue()
        XCTAssertEqual(node.layoutBounds.height, unfocused, accuracy: 1.0, "releasing the press remeasures for the new block")
        #endif
    }

    /// A plain borrowed `ExactMeasureRequest` never matches a Markdown `Spec`
    /// whose run carries list indent, continuation indent, hang, or strut override,
    /// and `ignoresStrut` keys a distinct answer.
    func testPlainMeasureRequestDoesNotMatchIndentedOrHangingSpec() {
        var text = "item"
        let base = Run(text: text, size: 16, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        let strut = Run(text: "", size: 16, weight: 400, family: 0, italic: false, lineHeight: 100, letterSpacing: 0)
        var indented = base; indented.indent = 20
        var cont = base; cont.continuationIndent = 20
        var hung = base; hung.hang = true
        var noStrut = base; noStrut.ignoresStrut = true
        text.withUTF8 { bytes in
            var run = ExactTextRun()
            run.text = bytes.baseAddress; run.len = bytes.count; run.font_size = 16; run.font_weight = 400; run.font_stretch = 100
            var cStrut = run; cStrut.text = nil; cStrut.len = 0; cStrut.has_line_height = 1; cStrut.line_height = 100
            withUnsafePointer(to: &run) { ptr in
                var req = ExactMeasureRequest()
                req.runs = ptr; req.count = 1; req.strut = cStrut
                let sBase = Spec(runs: [base], align: 0, lineClamp: 0, color: [0, 0, 0, 255], strut: strut)
                let sNoStrut = Spec(runs: [noStrut], align: 0, lineClamp: 0, color: [0, 0, 0, 255], strut: strut)
                var sTextKitLines = sBase; sTextKitLines.textKitLines = true
                XCTAssertTrue(TextMetricKey.matches(req, sBase))
                XCTAssertFalse(TextMetricKey.matches(req, Spec(runs: [indented], align: 0, lineClamp: 0, color: [0, 0, 0, 255], strut: strut)))
                XCTAssertFalse(TextMetricKey.matches(req, Spec(runs: [cont], align: 0, lineClamp: 0, color: [0, 0, 0, 255], strut: strut)))
                XCTAssertFalse(TextMetricKey.matches(req, Spec(runs: [hung], align: 0, lineClamp: 0, color: [0, 0, 0, 255], strut: strut)))
                XCTAssertFalse(TextMetricKey.matches(req, sNoStrut))
                XCTAssertFalse(TextMetricKey.matches(req, sTextKitLines))
                var kBase: [UInt8] = [], kNoStrut: [UInt8] = []
                _ = TextAnswerKey.write(sBase, into: &kBase)
                _ = TextAnswerKey.write(sNoStrut, into: &kNoStrut)
                XCTAssertNotEqual(kBase, kNoStrut)
                XCTAssertFalse(sNoStrut.reusesMeasuredGlyphs)
            }
        }
    }

    private func measureMarkdown(_ engine: TextEngine, _ source: String, width: Float = -1, view: UInt32 = 0,
                                 overflowWrap: UInt8 = 0, atoms: String = "", faces: String = "") -> ExactMetrics {
        var text = source, atomsStr = atoms, facesStr = faces
        return text.withUTF8 { bytes in
            atomsStr.withUTF8 { atomBytes in
                facesStr.withUTF8 { faceBytes in
                    var run = ExactTextRun()
                    run.text = bytes.baseAddress; run.len = bytes.count
                    run.font_size = 16; run.font_weight = 400; run.font_stretch = 100
                    var strut = run; strut.text = nil; strut.len = 0
                    return withUnsafePointer(to: &run) { ptr in
                        var req = ExactMeasureRequest()
                        req.view = view; req.runs = ptr; req.count = 1; req.strut = strut
                        req.width = width; req.height = -1; req.white_space = 1; req.overflow_wrap = overflowWrap; req.markup = 2
                        if atomBytes.count > 0 { req.atoms = atomBytes.baseAddress; req.atoms_len = atomBytes.count }
                        if faceBytes.count > 0 { req.faces = faceBytes.baseAddress; req.faces_len = faceBytes.count }
                        return engine.measure(req)
                    }
                }
            }
        }
    }

    /// A Markdown text area measures a link without `[` or destination when
    /// unfocused, and with `[` (still hiding the destination) when focused.
    func testAMarkdownTextAreaMeasuresLinksUnfocusedAndFocused() {
        let session = ExactApp.shared.makeSession(label: "markdown-link-measure")
        defer { session.destroy() }
        let engine = session.text
        func measure(_ source: String, view: UInt32 = 0) -> ExactMetrics { measureMarkdown(engine, source, view: view) }
        let source = "Fix [the docs](https://example.com/a/long/path) now"
        let unfocused = measure(source)
        let plainUnfocused = measure("Fix the docs now")
        XCTAssertEqual(unfocused.width, plainUnfocused.width, accuracy: 0.5, "unfocused: both `[` and destination are hidden")

        let owner = ObjectIdentifier(self)
        engine.setEditorReveal(7, owner: owner, NSRange(location: 4, length: 0))
        defer { engine.clearEditorReveal(7, owner: owner) }
        let focused = measure(source, view: 7)
        let plainFocused = measure("Fix [the docs now")
        XCTAssertEqual(focused.width, plainFocused.width, accuracy: 0.5, "focused: the destination stays hidden, its `[` shows")
    }

    /// The filler of the hidden span right after the first run `after` picks.
    private func filler(_ runs: [Run], after: (Run) -> Bool) -> String? {
        guard let i = runs.firstIndex(where: after), i + 1 < runs.count, runs[i + 1].hidden, runs[i + 1].box == nil else { return nil }
        return runs[i + 1].text
    }

    /// Build a styled Markdown `TextArea` at `width` with optional `line-height`
    /// and `letter-spacing`, returning its TextKit 2 drawn geometry and
    /// `TextEngine.measure` metrics over the same `ExactSession`.
    @MainActor
    private func markdownFieldAndMeasure(_ source: String, width: CGFloat, lineHeight: Double? = nil,
                                         letterSpacing: Double = 0, focused: Bool = false, caret: Int = 0,
                                         atoms: String = "", atomFaces: String = "", lineScale: CGFloat? = nil)
        throws -> (drawnHeight: CGFloat, drawnWidth: CGFloat, drawnLines: Int, measured: ExactMetrics, area: TextArea, cleanup: () -> Void) {
        #if os(macOS)
        _ = NSApplication.shared
        #endif
        let session = ExactApp.shared.makeSession(label: "markdown-measure-parity")
        let p = session.presenter
        let bounds = CGRect(x: 0, y: 0, width: max(width + 40, 240), height: 800)
        #if os(macOS)
        let window = NSWindow(contentRect: bounds, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        p.viewport.frame = bounds
        window.contentView = p.viewport
        #else
        let window = UIWindow(frame: bounds)
        p.viewport.frame = bounds
        window.addSubview(p.viewport)
        window.makeKeyAndVisible()
        #endif
        var style: [String: Any] = ["appearance": "none", "font_size": 16.0]
        if let lineHeight { style["line_height"] = "\(lineHeight)px" }
        if letterSpacing != 0 { style["letter_spacing"] = letterSpacing }
        var props: [String: Any] = ["id": "editor", "value": source, "markup": "markdown"]
        if !atoms.isEmpty { props["atoms"] = atoms }
        if !atomFaces.isEmpty { props["atomFaces"] = atomFaces }
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "textarea",
             "props": props,
             "style": style, "handlers": ["input"]],
            ["op": "children", "id": 1, "ids": [2]],
            ["op": "roots", "ids": [1]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": Double(bounds.width), "h": Double(bounds.height)],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": Double(width), "h": 600.0],
        ]))
        let node = try XCTUnwrap(p.views[2])
        let f = try XCTUnwrap(node.textArea as? TextArea)
        #if os(macOS)
        if focused {
            XCTAssertTrue(window.makeFirstResponder(f))
            f.setSelectedRange(NSRange(location: caret, length: 0))
        }
        #else
        if focused {
            XCTAssertTrue(f.becomeFirstResponder())
            f.selectedRange = NSRange(location: caret, length: 0)
        }
        #endif
        node.restyleMarkup()
        let manager = try XCTUnwrap(f.textLayoutManager)
        manager.ensureLayout(for: manager.documentRange)
        var drawnHeight: CGFloat = 0, drawnWidth: CGFloat = 0, drawnLines = 0
        manager.enumerateTextLayoutFragments(from: manager.documentRange.location, options: [.ensuresLayout]) { fragment in
            drawnHeight = max(drawnHeight, fragment.layoutFragmentFrame.maxY)
            for line in fragment.textLineFragments {
                drawnWidth = max(drawnWidth, fragment.layoutFragmentFrame.minX + line.typographicBounds.maxX)
                drawnLines += 1
            }
            return true
        }
        if let lineScale { _ = session.text.setLineScale(lineScale) }
        var text = source, atomsStr = atoms, facesStr = atomFaces
        let measured: ExactMetrics = text.withUTF8 { bytes in
            atomsStr.withUTF8 { atomBytes in
                facesStr.withUTF8 { faceBytes in
                    var run = ExactTextRun()
                    run.text = bytes.baseAddress; run.len = bytes.count
                    run.font_size = 16; run.font_weight = 400; run.font_stretch = 100
                    if let lineHeight { run.has_line_height = 1; run.line_height = Float(lineHeight) }
                    run.letter_spacing = Float(letterSpacing)
                    var strut = run; strut.text = nil; strut.len = 0
                    return withUnsafePointer(to: &run) { ptr in
                        var req = ExactMeasureRequest()
                        req.view = node.id; req.runs = ptr; req.count = 1; req.strut = strut
                        req.width = Float(width); req.height = -1; req.white_space = 1; req.markup = 2
                        if atomBytes.count > 0 { req.atoms = atomBytes.baseAddress; req.atoms_len = atomBytes.count }
                        if faceBytes.count > 0 { req.faces = faceBytes.baseAddress; req.faces_len = faceBytes.count }
                        return session.text.measure(req)
                    }
                }
            }
        }
        let cleanup = {
            #if os(macOS)
            window.makeFirstResponder(nil); window.close()
            #else
            window.endEditing(true); window.isHidden = true
            #endif
            session.destroy()
        }
        return (drawnHeight, drawnWidth, drawnLines, measured, f, cleanup)
    }

    /// A narrow Markdown field wraps an overlong word across lines in
    /// TextKit 2 even under default `overflow-wrap: normal`; the definite-width
    /// measurer matches that multi-line height.
    @MainActor func testANarrowMarkdownFieldMeasuresOverlongWordsAcrossLinesAsDrawn() throws {
        let source = "**" + String(repeating: "W", count: 80) + "**"
        for (focused, label) in [(false, "unfocused"), (true, "focused")] {
            let r = try markdownFieldAndMeasure(source, width: 120, focused: focused, caret: 4)
            defer { r.cleanup() }
            XCTAssertGreaterThan(r.drawnLines, 3, "\(label): TextKit wraps 80 Ws across several lines")
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.0,
                           "\(label): measured height matches TextKit fragments")
        }
    }

    /// Authored `letter-spacing` applies to visible runs and typing attributes
    /// while hidden markers keep zero advance, matching the measurer's width
    /// and wrapped height.
    @MainActor func testAuthoredLetterSpacingMatchesMeasuredAndDrawnWidthsWithZeroWidthHiddenMarks() throws {
        let source = "**a b c d e f g h**"
        for (focused, label) in [(false, "unfocused"), (true, "focused")] {
            // Single-line width parity (no trailing space at a wrap point).
            let wide = try markdownFieldAndMeasure(source, width: 400, letterSpacing: 8, focused: focused, caret: 4)
            defer { wide.cleanup() }
            let kern = (wide.area.typingAttributes[.kern] as? NSNumber)?.doubleValue
            XCTAssertEqual(kern ?? 0, 8, accuracy: 0.01, "\(label): typingAttributes keeps authored letter-spacing")
            XCTAssertEqual(wide.drawnLines, 1)
            XCTAssertEqual(CGFloat(wide.measured.width), wide.drawnWidth, accuracy: 1.5,
                           "\(label): single-line measured and drawn width match with letter-spacing")
            XCTAssertEqual(CGFloat(wide.measured.height), wide.drawnHeight, accuracy: 1.5,
                           "\(label): single-line measured and drawn height match with letter-spacing")
            if !focused {
                #if os(macOS)
                let markW = wide.area.firstRect(forCharacterRange: NSRange(location: 0, length: 1), actualRange: nil).width
                #else
                let start = wide.area.beginningOfDocument
                let end = wide.area.position(from: start, offset: 1)!
                let markW = wide.area.firstRect(for: wide.area.textRange(from: start, to: end)!).width
                #endif
                XCTAssertLessThan(markW, 0.5, "hidden `*` keeps zero advance under letter-spacing")
            }
            // Wrapped height parity when letter-spacing pushes the line past 180 pt.
            let wrapped = try markdownFieldAndMeasure(source, width: 180, letterSpacing: 8, focused: focused, caret: 4)
            defer { wrapped.cleanup() }
            XCTAssertEqual(wrapped.drawnLines, 2, "\(label): letter-spacing wraps into 2 lines at 180 pt")
            XCTAssertEqual(CGFloat(wrapped.measured.height), wrapped.drawnHeight, accuracy: 2.0,
                           "\(label): wrapped measured and drawn height match with letter-spacing")
        }
    }

    /// CRLF Markdown headings clear authored `line-height` on `\r\n` and keep
    /// empty unfocused heading height, matching TextKit 2.
    @MainActor func testCRLFHeadingsMatchMeasuredAndDrawnHeight() throws {
        do {
            let r = try markdownFieldAndMeasure("# A heading\r\nBody", width: 240, lineHeight: 100, focused: false)
            defer { r.cleanup() }
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.0,
                           "CRLF heading clears authored 100px line-height like TextKit 2")
            XCTAssertLessThan(r.measured.height, 160, "heading line is natural height, not 100px")
        }
        do {
            let r = try markdownFieldAndMeasure("# \r\nBody", width: 240, focused: false)
            defer { r.cleanup() }
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.0,
                           "empty unfocused CRLF heading keeps heading height like TextKit 2")
        }
    }

    /// `minContentWidth` includes `Run.continuationIndent` for continuation
    /// pieces of list and task items so laying out at min-content neither
    /// under-reports width nor adds spurious wrap lines.
    func testMinContentWidthIncludesListAndTaskContinuationIndent() {
        let session = ExactApp.shared.makeSession(label: "markdown-min-content-indent")
        defer { session.destroy() }
        let engine = session.text
        func measure(_ source: String, width: Float, overflowWrap: UInt8 = 0) -> ExactMetrics {
            measureMarkdown(engine, source, width: width, overflowWrap: overflowWrap)
        }
        let wordWidth = measure("supercalifragilistic", width: -1).width
        let charW = measure("W", width: -1).width
        let taskIndent = Float(TaskBoxAttachment.width(for: engine.font(size: 16, weight: 400, family: 0, italic: false)))
        for wrap: UInt8 in [0, 1] {
            let listMin = measure("- a supercalifragilistic", width: EXACT_MIN_CONTENT, overflowWrap: wrap)
            let listAtOwn = measure("- a supercalifragilistic", width: listMin.width, overflowWrap: wrap)
            XCTAssertGreaterThanOrEqual(listMin.width, wordWidth + 19.5, "wrap \(wrap): list min-content includes 20pt continuationIndent")
            XCTAssertEqual(listMin.height, listAtOwn.height, accuracy: 0.5, "wrap \(wrap): list does not add extra line at its own min-content width")

            let taskMin = measure("- [ ] a supercalifragilistic", width: EXACT_MIN_CONTENT, overflowWrap: wrap)
            let taskAtOwn = measure("- [ ] a supercalifragilistic", width: taskMin.width, overflowWrap: wrap)
            XCTAssertGreaterThanOrEqual(taskMin.width, wordWidth + taskIndent - 0.5, "wrap \(wrap): task min-content includes checkbox continuationIndent")
            XCTAssertEqual(taskMin.height, taskAtOwn.height, accuracy: 0.5, "wrap \(wrap): task does not add extra line at its own min-content width")

            let shortMin = measure("- a b short", width: EXACT_MIN_CONTENT, overflowWrap: wrap)
            let shortAtOwn = measure("- a b short", width: shortMin.width, overflowWrap: wrap)
            XCTAssertEqual(shortMin.height, shortAtOwn.height, accuracy: 0.5, "wrap \(wrap): short list item matches line count at its reported width")
        }
        // `overflow-wrap: anywhere` (2) breaks to individual graphemes, whose
        // continuation lines still require the list or task indent.
        let anywhereListMin = measure("- a WWWW", width: EXACT_MIN_CONTENT, overflowWrap: 2)
        let anywhereListAtOwn = measure("- a WWWW", width: anywhereListMin.width, overflowWrap: 2)
        XCTAssertGreaterThanOrEqual(anywhereListMin.width, charW + 19.5, "wrap 2: list min-content includes 20pt continuationIndent")
        XCTAssertEqual(anywhereListMin.height, anywhereListAtOwn.height, accuracy: 0.5, "wrap 2: list does not add extra line at its own min-content width")

        let anywhereTaskMin = measure("- [ ] a WWWW", width: EXACT_MIN_CONTENT, overflowWrap: 2)
        let anywhereTaskAtOwn = measure("- [ ] a WWWW", width: anywhereTaskMin.width, overflowWrap: 2)
        XCTAssertGreaterThanOrEqual(anywhereTaskMin.width, charW + taskIndent - 0.5, "wrap 2: task min-content includes checkbox continuationIndent")
        XCTAssertEqual(anywhereTaskMin.height, anywhereTaskAtOwn.height, accuracy: 0.5, "wrap 2: task does not add extra line at its own min-content width")

        let anywhereShortMin = measure("- a b short", width: EXACT_MIN_CONTENT, overflowWrap: 2)
        let anywhereShortAtOwn = measure("- a b short", width: anywhereShortMin.width, overflowWrap: 2)
        XCTAssertEqual(anywhereShortMin.height, anywhereShortAtOwn.height, accuracy: 0.5, "wrap 2: short list item matches line count at its reported width")

        // A second paragraph's first piece starts fresh without continuationIndent.
        for wrap: UInt8 in [1, 2] {
            let twoTasks = measure("- a\n- [ ] supercalifragilistic", width: EXACT_MIN_CONTENT, overflowWrap: wrap)
            let oneTask = measure("- [ ] supercalifragilistic", width: EXACT_MIN_CONTENT, overflowWrap: wrap)
            XCTAssertEqual(twoTasks.width, oneTask.width, accuracy: 0.5, "wrap \(wrap): second paragraph's first piece has no extra continuationIndent")
        }
    }

    /// An unfocused heading containing only a footnote reference (`# [^n]`)
    /// preserves the hidden `# `'s heading vertical metrics at zero advance so
    /// measured height matches TextKit 2's drawn heading height.
    @MainActor func testUnfocusedHeadingWithOnlyFootnoteReferenceMatchesDrawnHeight() throws {
        for letterSpacing: Double in [0, 8] {
            let r = try markdownFieldAndMeasure("# [^n]", width: 240, letterSpacing: letterSpacing, focused: false)
            defer { r.cleanup() }
            XCTAssertGreaterThan(r.drawnHeight, 24, "TextKit keeps heading height on `# [^n]`")
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 1.5,
                           "letterSpacing \(letterSpacing): measured height keeps heading height")
            XCTAssertEqual(CGFloat(r.measured.width), r.drawnWidth, accuracy: 1.5,
                           "letterSpacing \(letterSpacing): hidden `# ` adds zero advance")
        }
        let multi = try markdownFieldAndMeasure("# [^n]\nBody", width: 240, focused: false)
        defer { multi.cleanup() }
        XCTAssertEqual(CGFloat(multi.measured.height), multi.drawnHeight, accuracy: 2.0,
                       "multi-line document with `# [^n]` matches drawn height")
    }

    /// Tabs in a Markdown editor use the same tab interval (`TextEngine.tabInterval`)
    /// in TextKit 2 and the measurer, so `A\t**B**` with authored `letter-spacing`
    /// places `B` at the same position and wraps identically on both sides.
    @MainActor func testTabStopsMatchMeasuredAndDrawnPositionsWithLetterSpacing() throws {
        let source = "A\t**B**"
        for letterSpacing: Double in [0, 8] {
            for (focused, label) in [(false, "unfocused"), (true, "focused")] {
                let wide = try markdownFieldAndMeasure(source, width: 400, letterSpacing: letterSpacing, focused: focused, caret: 0)
                defer { wide.cleanup() }
                XCTAssertEqual(wide.drawnLines, 1)
                XCTAssertEqual(CGFloat(wide.measured.width), wide.drawnWidth, accuracy: 1.5,
                               "\(label) letterSpacing \(letterSpacing): single-line width matches across tab stop")
                XCTAssertEqual(CGFloat(wide.measured.height), wide.drawnHeight, accuracy: 1.5,
                               "\(label) letterSpacing \(letterSpacing): single-line height matches across tab stop")
            }
        }
        // At a width between platform 28pt tab stops and eight spaced spaces
        // (~99pt at letter-spacing 8px), `B` wraps on both sides identically.
        let narrow = try markdownFieldAndMeasure("A\t**BBBB**", width: 110, letterSpacing: 8, focused: false)
        defer { narrow.cleanup() }
        XCTAssertEqual(narrow.drawnLines, 2, "eight-spaced-spaces tab stop pushes BBBB onto line 2 at 110pt")
        XCTAssertEqual(CGFloat(narrow.measured.height), narrow.drawnHeight, accuracy: 2.0,
                       "narrow wrapped height matches across tab stop")
    }

    /// Zero-width vertical-metric stubs emitted by `MarkupRuns.editor` choose
    /// U+200B vs U+2060 from TextKit 2's line breaks over the full displayed
    /// paragraph (atoms and task checkboxes as U+FFFC), for context-sensitive
    /// rules, non-BMP surrogate pairs, inline atoms adjacent to styled syntax,
    /// task prefixes, and multi-line paragraphs.
    @MainActor func testHiddenVerticalMetricStubsUseFullDisplayedParagraphLineBreaks() throws {
        let session = ExactApp.shared.makeSession(label: "markdown-stub-breaks")
        defer { session.destroy() }
        let engine = session.text
        let base = Run(text: "", size: 16, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        let citationAtoms = #"[{"name":"citation","link":"t3-citation:"}]"#
        let citationFaces = #"[{"source":"[Quote](t3-citation:1)","label":"Quote","icon":"","title":""}]"#
        let atomConfig = MarkdownAtoms(kinds: citationAtoms, faces: citationFaces)

        func measure(_ source: String, width: Float, atoms: String = "", faces: String = "") -> ExactMetrics {
            measureMarkdown(engine, source, width: width, atoms: atoms, faces: faces)
        }

        // 1. `x `a-`**2**`: TextKit 2 does not break `x a-2` after `-`
        // before a digit (UAX #14 LB25), so neither does the field.
        do {
            let source = "x `a-`**2**"
            let runs = MarkupRuns.editor(source, base: base, atoms: MarkdownAtoms(), width: nil, reveal: nil, font: { engine.font($0) })
            XCTAssertEqual(filler(runs) { $0.text.hasSuffix("a-") }, "\u{2060}", "`x `a-`**2**` must emit U+2060 after hyphen")
            let fitPrefix = CGFloat(measure("x `a-`", width: -1).width) + 2
            let fullWidth = CGFloat(measure(source, width: -1).width)
            XCTAssertLessThan(fitPrefix, fullWidth)
            let r = try markdownFieldAndMeasure(source, width: fitPrefix, focused: false)
            defer { r.cleanup() }
            XCTAssertEqual(r.drawnLines, 2, "TextKit breaks `x a-2` into 2 lines at \(fitPrefix)pt")
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.0,
                           "`x `a-`**2**` measured height matches TextKit")
            let spec = Spec(runs: runs, align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 1, direction: 0, whiteSpace: 1, strut: base)
            let p = engine.paragraph(spec, width: fitPrefix)
            XCTAssertEqual(p.lines.count, 2, "measurer breaks `x a-2` into 2 lines")
            let joined = runs.map(\.text).joined() as NSString
            let lineRange = CTLineGetStringRange(p.lines[0])
            let first = joined.substring(with: NSRange(location: lineRange.location, length: lineRange.length))
                .replacingOccurrences(of: "\u{200B}", with: "")
                .replacingOccurrences(of: "\u{2060}", with: "")
            XCTAssertEqual(first, "x ", "`a-2` wraps together, as in the shown text")
        }

        // 2. `a `foo-`**12345678**`: no break after `-` before a digit; the
        // word too wide for its line breaks between clusters, as TextKit 2
        // breaks `a foo-12345678`.
        do {
            let source = "a `foo-`**12345678**"
            let firstW = CGFloat(measure("a `foo-`", width: -1).width)
            let secondW = CGFloat(measure("**12345678**", width: -1).width)
            let fullW = CGFloat(measure(source, width: -1).width)
            let wrapW = max(firstW, secondW) + 4
            XCTAssertLessThan(wrapW, fullW)
            let r = try markdownFieldAndMeasure(source, width: wrapW, focused: false)
            defer { r.cleanup() }
            XCTAssertEqual(r.drawnLines, 3)
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.0,
                           "`a `foo-`**12345678**` measured height matches drawn height")
            let minW = measure(source, width: EXACT_MIN_CONTENT).width
            let joinedW = measure("`foo-`**12345678**", width: -1).width
            XCTAssertEqual(minW, joinedW, accuracy: 1.5, "min-content glues `foo-12345678`")
        }

        // 3. Reviewer B #1 (context-sensitive currency): `a `€`**(1)**` keeps `€(1)` unbroken.
        do {
            let source = "a `€`**(1)**"
            let runs = MarkupRuns.editor(source, base: base, atoms: MarkdownAtoms(), width: nil, reveal: nil, font: { engine.font($0) })
            XCTAssertEqual(filler(runs) { $0.text.hasSuffix("€") }, "\u{2060}", "`a `€`**(1)**` must emit U+2060 so `€(1)` does not break")
            let betweenW = CGFloat(measure("a `€`", width: -1).width) + 2
            let r = try markdownFieldAndMeasure(source, width: betweenW, focused: false)
            defer { r.cleanup() }
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.0,
                           "`a `€`**(1)**` measured height matches drawn height")
            let minW = measure(source, width: EXACT_MIN_CONTENT).width
            let groupW = measure("`€`**(1)**", width: -1).width
            XCTAssertEqual(minW, groupW, accuracy: 1.5, "min-content keeps `€(1)` unbroken")
        }

        // 4. Reviewer B #1 (non-BMP surrogate pairs): `a `😀`**🎉**` breaks between emoji.
        do {
            let source = "a `😀`**🎉**"
            let runs = MarkupRuns.editor(source, base: base, atoms: MarkdownAtoms(), width: nil, reveal: nil, font: { engine.font($0) })
            XCTAssertEqual(filler(runs) { $0.text.hasSuffix("😀") }, "\u{200B}", "`a `😀`**🎉**` must emit U+200B between non-BMP emoji")
            let prefixW = CGFloat(measure("a `😀`", width: -1).width) + 2
            let r = try markdownFieldAndMeasure(source, width: prefixW, focused: false)
            defer { r.cleanup() }
            XCTAssertEqual(r.drawnLines, 2)
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.0,
                           "`a `😀`**🎉**` measured height matches drawn height")
            let minW = measure(source, width: EXACT_MIN_CONTENT).width
            let bothEmojiW = measure("`😀`**🎉**", width: -1).width
            XCTAssertLessThan(minW, bothEmojiW - 4, "min-content breaks between `😀` and `🎉`")
        }

        // 5. Reviewer B #1 (inline atom beside styled hidden syntax): breaks between `word` and pill.
        for source in ["a **word**[Quote](t3-citation:1)", "[Quote](t3-citation:1)**word**"] {
            let runs = MarkupRuns.editor(source, base: base, atoms: atomConfig, width: nil, reveal: nil, font: { engine.font($0) })
            XCTAssertEqual(filler(runs) { $0.text.hasSuffix("word") || $0.box != nil }, "\u{200B}", "\(source): stub beside inline atom must emit U+200B")
            let wordW = measure("**word**", width: -1).width
            let pillW = measure("[Quote](t3-citation:1)", width: -1, atoms: citationAtoms, faces: citationFaces).width
            let minW = measure(source, width: EXACT_MIN_CONTENT, atoms: citationAtoms, faces: citationFaces).width
            XCTAssertLessThan(minW, wordW + pillW - 4, "\(source): min-content breaks between word and atom pill")
            let narrowW = CGFloat(max(wordW, pillW)) + 16
            let r = try markdownFieldAndMeasure(source, width: narrowW, focused: false, atoms: citationAtoms, atomFaces: citationFaces)
            defer { r.cleanup() }
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.5,
                           "\(source): measured height matches TextKit 2 at narrow width")
        }

        // 6. Task checkbox followed by bold syntax keeps checkbox attached (U+2060, never U+200B).
        do {
            let source = "- [ ] **bold**"
            let runs = MarkupRuns.editor(source, base: base, atoms: MarkdownAtoms(), width: nil, reveal: nil, font: { engine.font($0) })
            XCTAssertFalse(runs.contains { $0.text == "\u{200B}" }, "task checkbox stays glued to bold text")
        }

        // 7. Second paragraph starting with hidden syntax never emits U+200B at line start.
        do {
            let source = "First\n**bold**"
            let runs = MarkupRuns.editor(source, base: base, atoms: MarkdownAtoms(), width: nil, reveal: nil, font: { engine.font($0) })
            XCTAssertFalse(runs.contains { $0.text == "\u{200B}" }, "leading hidden syntax on paragraph 2 emits U+2060, never U+200B")
        }
    }

    /// Reviewer A #4: a Unicode paragraph separator (`\u{2029}`) starts a new
    /// TextKit paragraph at first-line indent (`0` rather than continuation
    /// indent `+20`), in both finite-width line layout and min-content
    /// measurement (including `overflow-wrap: anywhere`).
    @MainActor func testUnicodeParagraphSeparatorResetsListIndentInLayoutAndMinContent() throws {
        let source = "- intro\u{2029}**wide words**"
        let session = ExactApp.shared.makeSession(label: "markdown-ps-indent")
        defer { session.destroy() }
        let engine = session.text

        func measure(_ s: String, width: Float, overflowWrap: UInt8 = 0) -> ExactMetrics {
            measureMarkdown(engine, s, width: width, overflowWrap: overflowWrap)
        }

        let wideWordsW = CGFloat(measure("**wide words**", width: -1).width)
        let wideW = CGFloat(measure("**wide**", width: -1).width)
        // Offer width fits `wide words` at indent 0, but NOT with a bogus +20pt continuation indent.
        let offer = wideWordsW + 6
        XCTAssertLessThan(offer, wideWordsW + 20, "offer separates indent 0 from indent 20")

        let r = try markdownFieldAndMeasure(source, width: offer, focused: false)
        defer { r.cleanup() }
        XCTAssertEqual(r.drawnLines, 2, "TextKit lays `- intro` and `wide words` on 2 lines at \(offer)pt")
        XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.0,
                       "measured height matches TextKit 2 across U+2029 paragraph separator")

        // Min-content (normal/break-word) must NOT add +20pt continuation indent to the first word after U+2029.
        let singleWordSource = "- a\u{2029}**supercalifragilistic**"
        let wordW = CGFloat(measure("**supercalifragilistic**", width: -1).width)
        let minNormal = CGFloat(measure(singleWordSource, width: EXACT_MIN_CONTENT, overflowWrap: 0).width)
        XCTAssertEqual(minNormal, wordW, accuracy: 1.5,
                       "first piece after U+2029 has indent 0, not +20 continuation indent")

        // Min-content under `overflow-wrap: anywhere`: first grapheme after U+2029 has indent 0.
        let singleGlyphSource = "- a\u{2029}**W**"
        let glyphW = CGFloat(measure("**W**", width: -1).width)
        let minAnywhere = CGFloat(measure(singleGlyphSource, width: EXACT_MIN_CONTENT, overflowWrap: 2).width)
        // `a` after `- ` is still on line 1 (continuation indent 20), while `W` after U+2029 is at indent 0.
        let line1MinAnywhere = CGFloat(measure("- a", width: EXACT_MIN_CONTENT, overflowWrap: 2).width)
        XCTAssertEqual(minAnywhere, max(line1MinAnywhere, glyphW), accuracy: 1.5,
                       "first grapheme after U+2029 does not get +20 continuation indent")
        XCTAssertLessThan(minAnywhere, glyphW + 19, "W after U+2029 is not inflated by +20pt")
        // By contrast, U+2028 (Line Separator) stays inside the same TextKit paragraph and keeps +20pt headIndent.
        let lineSepSource = "- a\u{2028}**supercalifragilistic**"
        let minLineSep = CGFloat(measure(lineSepSource, width: EXACT_MIN_CONTENT, overflowWrap: 0).width)
        XCTAssertEqual(minLineSep, wordW + 20, accuracy: 1.5,
                       "U+2028 keeps +20 continuation indent inside the same paragraph")
        _ = wideW
    }

    /// Reviewer A #5: hidden syntax separating characters that would combine
    /// when adjacent (such as regional indicators `[🇺](a)[🇸](b)`, 4-indicator
    /// `[🇺](a)[🇸](b)[🇬](c)[🇧](d)`, emoji skin tone `[👍](a)[🏽](b)`, or
    /// keycap `[1](a)[\u{FE0F}\u{20E3}](b)`) keeps a shaping boundary in the
    /// measurer so intrinsic width and wrapping agree with TextKit 2.
    @MainActor func testHiddenSyntaxPreservesShapingBoundariesInMeasuredWidthAndWrapping() throws {
        let cases: [(label: String, source: String, letterSpacing: CGFloat)] = [
            ("regional indicators", "[🇺](a)[🇸](b)", 0),
            ("regional indicators with letter-spacing", "[🇺](a)[🇸](b)", 8),
            ("four regional indicators", "[🇺](a)[🇸](b)[🇬](c)[🇧](d)", 0),
            ("emoji skin-tone modifier", "[👍](a)[🏽](b)", 0),
            ("keycap sequence", "[1](a)[\u{FE0F}\u{20E3}](b)", 0),
            ("hangul jamo", "[\u{1100}](a)[\u{1161}](b)", 0),
            ("mixed-style regional indicators", "[🇺](a)**[🇸](b)**", 0),
            ("arabic lam and alef", "ل[ا](u)", 0),
        ]
        for (label, source, spacing) in cases {
            let wide = try markdownFieldAndMeasure(source, width: 400, letterSpacing: spacing, focused: false)
            defer { wide.cleanup() }
            XCTAssertEqual(CGFloat(wide.measured.width), wide.drawnWidth, accuracy: 1.5,
                           "\(label): measured width must match TextKit 2 drawn width (no spurious combining)")
        }

        // Narrow wrapping parity: `[🇺](a)[🇸](b)` draws on 2 lines when only one indicator fits.
        let singleFlag = try markdownFieldAndMeasure("[🇺](a)[🇸](b)", width: 400, focused: false)
        let halfWidth = singleFlag.drawnWidth * 0.65
        singleFlag.cleanup()
        let narrow = try markdownFieldAndMeasure("[🇺](a)[🇸](b)", width: halfWidth, focused: false)
        defer { narrow.cleanup() }
        XCTAssertEqual(narrow.drawnLines, 2, "TextKit wraps two separate regional indicators onto 2 lines")
        XCTAssertEqual(CGFloat(narrow.measured.height), narrow.drawnHeight, accuracy: 2.0,
                       "measurer wraps `[🇺](a)[🇸](b)` onto 2 lines as drawn")
    }

    /// A hidden run after a space draws as U+200B wherever the shown text
    /// breaks after those spaces or ends its line, so the spaces hang as in
    /// the shown text, and the measure, which has the same filler, agrees: a
    /// trailing space fits a heading on one line, and spaces on either side
    /// of a hidden run wrap no extra line.
    @MainActor func testAHiddenRunAfterASpaceLetsTheSpaceHangAsInTheShownText() throws {
        let session = ExactApp.shared.makeSession(label: "markdown-trailing-space-hidden")
        defer { session.destroy() }
        let base = Run(text: "", size: 16, weight: 400, family: 0, italic: false, lineHeight: nil, letterSpacing: 0)
        func text(_ source: String) -> String {
            MarkupRuns.editor(source, base: base, atoms: MarkdownAtoms(), width: nil, reveal: nil, font: { session.text.font($0) })
                .map(\.text).joined()
        }
        XCTAssertEqual(text("### [a a a a ](u)"), "\u{2060}a a a a \u{200B}")
        XCTAssertEqual(text("[a ](u)\nb"), "\u{2060}a \u{200B}\nb")
        XCTAssertEqual(text("a [b ](u) c"), "a \u{200B}b \u{200B} c")
        // The filler of each hidden run of `source`, its link's `[` and `](u)`.
        func fillers(_ source: String) -> [Character] {
            let units = Array(source.utf16), destination = Array("](u)".utf16)
            let open = units.firstIndex(of: 0x5B)!
            let close = units.indices.first { Array(units[$0...].prefix(destination.count)) == destination }!
            var kind = [UInt8](repeating: MarkupUnitKind.visible, count: units.count)
            kind[open] = MarkupUnitKind.hiddenSyntax
            for i in close..<close + 4 { kind[i] = MarkupUnitKind.hiddenSyntax }
            let breaks = MarkupShownBreaks(units: units, kind: kind)
            return [open, close].map { breaks.fillerCharacter(at: $0, afterTask: false) }
        }
        XCTAssertEqual(fillers("a [b ](u)"), ["\u{200B}", "\u{200B}"], "after a space that ends the text")
        XCTAssertEqual(fillers("ab [ ](u) cd"), ["\u{200B}", "\u{200B}"], "between spaces the shown text breaks after")
        XCTAssertEqual(fillers("a [b ](u)\nc"), ["\u{200B}", "\u{200B}"], "after a space before a forced break")
        XCTAssertEqual(fillers("a[b](u)c"), ["\u{2060}", "\u{2060}"], "inside a word")
        XCTAssertEqual(fillers("a [b ](u)\u{0301}c"), ["\u{200B}", "\u{200B}"],
                       "after a space a combining mark follows, where TextKit 2 breaks the shown text")
        let cases: [(source: String, width: CGFloat, focused: Bool, lines: Int)] = [
            ("### [a a ](u)", 26, false, 1), ("### [a a ](u)", 29, false, 1),
            ("### [a a a a ](u)", 29, false, 2), ("### [a a a a ](u)\nSecond", 29, false, 4),
            ("### [a a a a ](u) b", 29, false, 3), ("### [a a a a a a ](u)", 29, false, 3),
            ("ab [ ](u) cd", 19, false, 2), ("[hello ](u)", 36.6, false, 1), ("[hello ](u)", 42, true, 1),
        ]
        for c in cases {
            let r = try markdownFieldAndMeasure(c.source, width: c.width, focused: c.focused, caret: 1)
            defer { r.cleanup() }
            let label = "\(c.source) at \(c.width) pt\(c.focused ? ", focused" : "")"
            XCTAssertEqual(r.drawnLines, c.lines, "\(label): TextKit 2 lays out the shown text's lines")
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.0, "\(label): measured as drawn")
        }
    }

    /// A Markdown field's lines break where TextKit 2's do, at UAX #14's
    /// opportunities, not CSS's: after a URL's slashes. A no-break space
    /// hangs, before hidden syntax too, and a word too wide for its line
    /// breaks after one. Hidden syntax shares a line with the cluster or
    /// checkbox beside it, however wide, at a heading's start, an indented
    /// quote's in a later paragraph, a task's box or a word's end. A link
    /// whose title holds a line or paragraph separator keeps it shown.
    /// A fallback font does not grow a line. A word with a soft hyphen
    /// breaks at the hyphenator's points too, its locale's, so those cases
    /// check only that it is measured as drawn.
    @MainActor func testAMarkdownFieldMeasuresTheLinesTextKitBreaks() throws {
        let hebrew = "\u{05E9}\u{05DC}\u{05D5}\u{05DD}", hindi = "\u{0939}\u{093F}\u{0928}\u{094D}\u{0926}\u{0940}"
        let cases: [(source: String, width: CGFloat, lines: Int?)] = [
            ("[https://www.example.com/long/path](x) then", 160, 3), ("# 👨", 20, 1), ("# 👨 a", 20, 2), ("a\n\n> 👨", 20, 3),
            ("**aa\u{00A0}bb cc**", 37, 3), ("[a](b \"x\u{2028}y\") tail", 240, 2), ("[a](b \"x\u{2029}y\") tail", 240, 2),
            ("- [ ] 👨", 20, 2), ("- [ ] **👨** a", 20, 3), ("**👨**", 20, 1), ("W**W**", 8, 2), ("a **W**", 8, 2),
            ("# " + hebrew, 20, 4), ("hello [world\u{00A0}](u)", 80, 1),
            ("# " + Array(repeating: hebrew + " " + hebrew, count: 5).joined(separator: " "), 160, 5),
            (Array(repeating: hindi, count: 12).joined(separator: " "), 160, 3),
            ("**co\u{00AD}operate**", 52, nil), ("x co\u{00AD}operate", 65, nil), ("aaaa\u{00AD}bbbbbbbb", 35, nil),
            ("Die Schiff\u{00AD}fahrts\u{00AD}gesellschaft f\u{00E4}hrt", 75, nil), ("Die Schiff\u{00AD}fahrts\u{00AD}gesellschaft f\u{00E4}hrt", 110, nil),
            ("hello extraordi\u{00AD}nary", 95, nil), ("extraordi\u{00AD}nary", 55, nil), ("x **extraordi\u{00AD}nary**", 65, nil),
            ("interna\u{00AD}immmm", 57, nil), ("**extraordi\u{00AD}narily** beautiful", 70, nil),
            ("hello [world ](u)\u{00A0}superlong", 85, 2), ("hello [world ](u) \u{00A0}superlong", 85, 2),
            ("[a ](u)\u{0301}i", 3, 3), ("[a](u)\u{0301}i", 4, 2), ("> one\tZ", 70, 2), ("> a\tco\u{00AD}oper", 65, 2),
            ("one\u{000B}**two**", 160, 2), ("one\u{000B}\u{000B}**two**", 160, 3),
            ("[^1]: footnote", 60, nil), (Array(repeating: "[^1]: footnote", count: 6).joined(separator: "\n"), 60, nil),
        ]
        for c in cases {
            let r = try markdownFieldAndMeasure(c.source, width: c.width)
            defer { r.cleanup() }
            if let lines = c.lines { XCTAssertEqual(r.drawnLines, lines, "\(c.source) at \(c.width) pt: TextKit 2's lines") }
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.0, "\(c.source) at \(c.width) pt: measured as drawn")
            if c.source == "[a](u)\u{0301}i", let markup = r.area.markup {
                #if os(macOS)
                let storage = try XCTUnwrap(r.area.textStorage)
                #else
                let storage = r.area.textStorage
                #endif
                XCTAssertLessThanOrEqual(markup.leastLineWidth(at: 6, in: storage, line: 4), 2, "combining mark after hidden `)` does not measure `)`")
            }
        }
        let spacedVTab = try markdownFieldAndMeasure("one\u{000B}**two**", width: 160, letterSpacing: 8)
        defer { spacedVTab.cleanup() }
        XCTAssertEqual(spacedVTab.drawnLines, 2, "letter-spaced vertical tab before hidden syntax stays on 2 lines")
        XCTAssertEqual(CGFloat(spacedVTab.measured.height), spacedVTab.drawnHeight, accuracy: 2.0, "letter-spaced vertical tab measured as drawn")
    }

    #if os(macOS)
    /// AppKit TextKit 2 rounds normal font line metrics to whole points even on
    /// Retina displays (`lineScale == 2`).
    @MainActor func testMarkdownFieldNormalLinesRoundToWholePointsAtRetinaScale() throws {
        let cases: [(label: String, source: String, width: CGFloat)] = [
            ("20 lines of 16 pt body text", Array(repeating: "Body line", count: 20).joined(separator: "\n"), 200),
            ("20 lines of 15 pt fenced code", "```\n" + Array(repeating: "code()", count: 18).joined(separator: "\n") + "\n```", 200),
            ("6 footnote definitions", Array(repeating: "[^1]: footnote", count: 6).joined(separator: "\n"), 60),
        ]
        for c in cases {
            let r = try markdownFieldAndMeasure(c.source, width: c.width, lineScale: 2)
            defer { r.cleanup() }
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 1.5, "\(c.label) at lineScale 2")
        }
    }
    #endif

    /// Hidden syntax leaves the shown text's lines as TextKit 2 breaks them:
    /// after a `/` before a link's label, the hidden `[` goes with the line
    /// it ends, and the label starts the next.
    @MainActor func testHiddenSyntaxKeepsTheShownTextsBreaks() throws {
        let width: CGFloat = 41
        let shown = NSTextContentStorage(), layout = NSTextLayoutManager()
        shown.addTextLayoutManager(layout)
        layout.textContainer = NSTextContainer(size: CGSize(width: width, height: 1e6))
        layout.textContainer?.lineFragmentPadding = 0
        shown.attributedString = NSAttributedString(string: "aa abc/def gh", attributes: [.font: PlatformFont.systemFont(ofSize: 16)])
        XCTAssertEqual(lineStarts(layout), [0, 3, 7, 11], "the shown text breaks after the `/`")
        let r = try markdownFieldAndMeasure("aa abc/[def](x) gh", width: width)
        defer { r.cleanup() }
        XCTAssertEqual(lineStarts(try XCTUnwrap(r.area.textLayoutManager)), [0, 3, 8, 16], "the label starts a line, as `def` does")
        XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 2.0, "measured as drawn")
    }

    /// Where each line a layout manager laid out starts, in its document.
    private func lineStarts(_ manager: NSTextLayoutManager) -> [Int] {
        manager.ensureLayout(for: manager.documentRange)
        var starts: [Int] = []
        manager.enumerateTextLayoutFragments(from: manager.documentRange.location, options: [.ensuresLayout]) { fragment in
            let base = manager.textContentManager?.offset(from: manager.documentRange.location, to: fragment.rangeInElement.location) ?? 0
            for line in fragment.textLineFragments { starts.append(base + line.characterRange.location) }
            return true
        }
        return starts
    }

    /// Choosing each hidden span's filler finds the end of a run of shown
    /// spaces once, however many hidden spans sit in it.
    func testFillersAlongALongRunOfSpacesTakeLinearTime() {
        let links = 40_000
        let units = Array((String(repeating: "[ ](u)", count: links) + "b").utf16)
        let kind = units.map { $0 == 0x20 || $0 == 0x62 ? MarkupUnitKind.visible : MarkupUnitKind.hiddenSyntax }
        let started = ProcessInfo.processInfo.systemUptime
        let breaks = MarkupShownBreaks(units: units, kind: kind)
        var allowed = 0
        for link in 0..<links where breaks.allowsBreak(at: link * 6 + 2, afterTask: false) { allowed += 1 }
        let took = ProcessInfo.processInfo.systemUptime - started
        XCTAssertEqual(allowed, links, "each `](u)` follows a space the shown text breaks after")
        // Rescanning the spaces for each span took seconds here; one pass takes hundredths.
        XCTAssertLessThan(took, 5, "\(took) s")
    }

    /// Normal-width Markdown fields stay rectangular even with hidden syntax
    /// and non-ASCII clusters so UIKit TextKit 2 keeps mixed line heights;
    /// narrow lines with overflowing clusters switch to widening.
    @MainActor func testNormalWidthMarkdownFieldsKeepSimpleRectangularContainer() throws {
        for source in ["**Read** [^longreference] here.", "**Caf\u{00E9}** [^longreference] here."] {
            let r = try markdownFieldAndMeasure(source, width: 185, focused: false); defer { r.cleanup() }
            let c: NSTextContainer? = r.area.textContainer
            XCTAssertTrue(try XCTUnwrap(c).isSimpleRectangularTextContainer, "\(source) stays rectangular at 185pt")
            XCTAssertEqual(CGFloat(r.measured.height), r.drawnHeight, accuracy: 1.0, "\(source) matches drawn height")
        }
        let narrow = try markdownFieldAndMeasure("# 👨", width: 20, focused: false); defer { narrow.cleanup() }
        let nc: NSTextContainer? = narrow.area.textContainer
        XCTAssertFalse(try XCTUnwrap(nc).isSimpleRectangularTextContainer, "# 👨 at 20pt enables line widening")
        XCTAssertEqual(narrow.drawnLines, 1)
    }
}
