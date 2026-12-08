// CSS overflow-wrap on Apple: lines break at UAX #14 opportunities (the last
// that fits); a word that cannot fit on a line by itself overflows under
// `normal` and breaks inside under `break-word` and `anywhere`; min-content
// counts only `anywhere`'s extra breaks (CSS Text 3 §5.5).
import XCTest
import CoreText
import CExact
@testable import ExactCore
@testable import ExactKit

final class OverflowWrapTests: XCTestCase {
    private let engine = TextEngine(resolve: { _ in nil })
    private let url = "https://www.nps.gov/goga/planyourvisit/muir-woods.htm"

    private func spec(_ text: String, wrap: Int) -> Spec {
        var s = Spec(runs: [Run(text: text, size: 17, weight: 400, family: 0, italic: false, lineHeight: 20, letterSpacing: 0)],
                     align: 0, lineClamp: 0, color: [0, 0, 0, 255])
        s.overflowWrap = wrap
        return s
    }
    private func lines(_ s: Spec, width: CGFloat) -> [String] {
        let text = s.runs.map(\.text).joined() as NSString
        return engine.paragraph(s, width: width).lines.map {
            let r = CTLineGetStringRange($0)
            return text.substring(with: NSRange(location: r.location, length: r.length))
        }
    }
    private func width(_ text: String) -> CGFloat {
        CGFloat(CTLineGetTypographicBounds(engine.paragraph(spec(text, wrap: 0), width: .infinity).lines[0], nil, nil, nil))
    }

    /// The bubble's text at 280. Chrome's tailoring of UAX #14 keeps a URL
    /// whole up to its hyphen (no break after a solidus before a letter), so
    /// the URL goes to a line of its own; a piece wider than the box
    /// overflows under `normal` and breaks inside under `break-word` and
    /// `anywhere`, so no line is wider than the box.
    func testAnOverlongWordBreaksInsideUnderBreakWordOnly() {
        let text = "Look " + url
        let lined = lines(spec(text, wrap: 1), width: 280)
        XCTAssertEqual(lined.joined(), text)
        XCTAssertEqual(lined.first, "Look ", "the last opportunity that fits")
        let long = "Look " + String(repeating: "a", count: 60)
        let normal = lines(spec(long, wrap: 0), width: 200)
        XCTAssertEqual(normal.first, "Look ", "the word goes to a line of its own")
        XCTAssertGreaterThan(width(normal[1]), 200, "and overflows under normal: \(normal)")
        for wrap in [1, 2] {
            let broken = lines(spec(long, wrap: wrap), width: 200)
            XCTAssertEqual(broken.joined(), long)
            for line in broken {
                XCTAssertLessThanOrEqual(width(line.trimmingCharacters(in: .whitespaces)), 200.5, "wrap \(wrap): \(broken)")
            }
        }
        XCTAssertEqual(lines(spec(long, wrap: 1), width: 200).first, "Look ", "break-word still prefers the opportunity")
    }

    #if os(iOS)
    func testAnOverlongWordHyphenatesOnlyWhenItCannotFitOnItsOwnLine() throws {
        let word = "antidisestablishmentarianism"
        var emergency = spec(word, wrap: 1)
        emergency.language = "en"
        emergency.hyphenateAuto()
        XCTAssertFalse(emergency.source.inserted.isEmpty, "prepare syllable opportunities for an emergency break")
        let room = width("antidisestabli")
        let broken = lines(emergency, width: room)
        XCTAssertTrue(try XCTUnwrap(broken.first).hasSuffix("\u{ad}"), "an overlong word breaks at a syllable: \(broken)")
        for line in engine.paragraph(emergency, width: room).lines {
            XCTAssertLessThanOrEqual(CTLineGetTypographicBounds(line, nil, nil, nil), Double(room) + 0.5, "the visible hyphen fits too")
        }
        XCTAssertEqual(engine.minContentWidth(emergency), engine.minContentWidth(spec(word, wrap: 0)), accuracy: 0.5,
                       "emergency hyphens add no min-content opportunities")
        var phrase = spec("Work " + word, wrap: 1)
        phrase.hyphenateAuto()
        XCTAssertEqual(lines(phrase, width: room).first, "Work ", "move the whole word to its own line before breaking it")
        XCTAssertNotEqual(lines(spec(phrase.runs[0].text, wrap: 1), width: room).first, "Work ",
                          "authored soft hyphens have a distinct metric identity")
        XCTAssertEqual(phrase.source.source(phrase.runs[0].text.utf16.count), ("Work " + word).utf16.count)
        var authored = spec("anti\u{ad}disestablishmentarianism", wrap: 1)
        authored.hyphenateAuto()
        XCTAssertTrue(authored.source.inserted.isEmpty, "an authored soft hyphen keeps its own opportunities")
        var unknown = spec(word, wrap: 1)
        unknown.language = "zz"
        unknown.hyphenateAuto()
        XCTAssertTrue(unknown.source.inserted.isEmpty, "without a dictionary the letter break remains")
        for (wrap, hyphens) in [(1, 1), (2, 0), (0, 0)] {
            var unchanged = spec(word, wrap: wrap)
            unchanged.hyphens = hyphens
            unchanged.hyphenateAuto()
            XCTAssertEqual(unchanged.runs[0].text, word, "none, anywhere and normal keep their authored behavior")
        }
    }

    #endif

    /// Min-content's pieces are Chrome's opportunities, not only spaces: the
    /// URL's hyphen is one (its solidi are not), so its min-content is the
    /// widest piece, not the whole URL; `anywhere` adds every grapheme,
    /// `break-word` adds none.
    func testMinContentCutsAtUnicodeOpportunitiesAndOnlyAnywhereAddsMore() {
        let pieces = engine.unbreakablePieces(url)
        XCTAssertEqual(pieces, ["https://www.nps.gov/goga/planyourvisit/muir-", "woods.htm"])
        XCTAssertEqual(TextEngine.unbreakablePieces(url), pieces, "a worker's are the same")
        let widest = pieces.map { CSSLineBox.layoutWidth(width($0)) }.max()!
        XCTAssertEqual(engine.minContentWidth(spec(url, wrap: 0)), widest, accuracy: 0.5)
        XCTAssertEqual(engine.minContentWidth(spec(url, wrap: 1)), widest, accuracy: 0.5)
        XCTAssertLessThan(widest, CSSLineBox.layoutWidth(width(url)))
        XCTAssertLessThan(engine.minContentWidth(spec(url, wrap: 2)), 20)
        XCTAssertEqual(engine.unbreakablePieces("two\u{00A0}words here"), ["two\u{00A0}words", "here"], "a no-break space joins")
    }

    /// A run's end inside a word is no break (CSS Text 3, "Line Breaking
    /// Details"): a word a span cuts has the min-content of the same text in
    /// one run, as in Chrome, and a `break-word` paragraph laid out at it
    /// keeps the word whole.
    func testMinContentDoesNotBreakAWordAtARunBoundary() {
        for (text, split, expected) in [
            ("See example.", ["See ", "example", "."], ["See ", "example."]),
            ("an unbreakable word", ["an un", "break", "able word"], ["an ", "unbreakable ", "word"]),
        ] {
            let whole = engine.minContentWidth(spec(text, wrap: 1))
            var s = spec(text, wrap: 1)
            s.runs = split.map { var r = s.runs[0]; r.text = $0; return r }
            XCTAssertEqual(engine.minContentWidth(s), whole, accuracy: 0.01, "\(split)")
            XCTAssertEqual(lines(s, width: engine.minContentWidth(s)), expected)
        }
    }

    /// #128: a path under `pre-wrap` breaks where Chrome's does. No line ends
    /// after a solidus before a letter (CFStringTokenizer's and CoreText's
    /// opportunity); a word too long for its line breaks inside at the room
    /// under `break-word` and `anywhere` alike, and the rest goes on to the
    /// hyphen, the next opportunity.
    func testAPathBreaksWhereChromeDoes() {
        let path = "/Users/someone/projects/example-repository/src/components/sidebar/ThreadRowActions.tsx --flag=value"
        let text = path as NSString
        let ends = engine.lineBoundaries(text, length: text.length)
        XCTAssertEqual(ends.map { text.substring(to: $0) }.first, "/Users/someone/projects/example-")
        for end in ends where end < text.length {
            XCTAssertFalse(text.character(at: end - 1) == 0x2F, "a break after the solidus at \(end)")
        }
        let room = width("/Users/someone/projects/e") + 0.5
        for wrap in [1, 2] {
            var s = spec(path, wrap: wrap); s.whiteSpace = 1
            let lined = lines(s, width: room)
            XCTAssertEqual(lined.joined(), path)
            XCTAssertEqual(Array(lined.prefix(2)), ["/Users/someone/projects/e", "xample-"], "wrap \(wrap): \(lined)")
        }
    }

    /// A forced break still ends its line, whatever fits after it: CR LF as
    /// one, the spaces before it hanging, the spaces after it the next line's.
    func testForcedBreaksStillEndLines() {
        for wrap in [0, 1] {
            var s = spec("a\nb c", wrap: wrap); s.whiteSpace = 1
            XCTAssertEqual(lines(s, width: 300), ["a\n", "b c"])
            s = spec("aa hello\r\nworld", wrap: wrap); s.whiteSpace = 1
            XCTAssertEqual(lines(s, width: 400), ["aa hello\r\n", "world"], "CR LF is one break")
            s = spec("hi\n   world", wrap: wrap); s.whiteSpace = 1
            XCTAssertEqual(lines(s, width: 400), ["hi\n", "   world"], "the next line keeps its indent")
            s = spec("aa hello   \nworld", wrap: wrap); s.whiteSpace = 1
            let w = width("aa hello") + 2
            XCTAssertEqual(lines(s, width: w), ["aa hello   \n", "world"], "spaces before a forced break hang")
        }
    }

    /// A no-break space is content: it neither hangs at a break nor drops
    /// from min-content; a soft hyphen's piece counts its visible hyphen.
    func testNoBreakSpacesStayAndSoftHyphensCount() {
        let w = width("hi hello") + 1
        XCTAssertEqual(lines(spec("hi hello\u{00A0}", wrap: 1), width: w).count, 2, "the NBSP does not hang")
        XCTAssertEqual(engine.unbreakablePieces("hello\u{00A0}"), ["hello\u{00A0}"])
        XCTAssertEqual(engine.unbreakablePieces("\u{00A0}hello"), ["\u{00A0}hello"])
        XCTAssertEqual(engine.unbreakablePieces("WWW\u{00AD}q"), ["WWW-", "q"])
        XCTAssertGreaterThanOrEqual(engine.minContentWidth(spec("WWW\u{00AD}q", wrap: 0)), CSSLineBox.layoutWidth(width("WWW-")) - 0.01)
        // A soft hyphen followed by a space, a tab or a forced break is not
        // where its line breaks: no hyphen shows, none is counted.
        for after in [" ", "\t", "\n"] {
            XCTAssertEqual(engine.unbreakablePieces("WWW\u{00AD}\(after)q").first, "WWW\u{00AD}", "after \(after.unicodeScalars.first!.value)")
        }
    }

    /// A soft hyphen's break that cannot show its hyphen gives way to an
    /// earlier opportunity measured against the whole room, not the room
    /// less the hyphen.
    func testAnEarlierOpportunityKeepsTheWholeRoom() {
        for wrap in [0, 1] {
            let text = "hi WWW \u{00AD}q"
            let w = width("hi WWW") + 1
            XCTAssertEqual(lines(spec(text, wrap: wrap), width: w).first, "hi WWW ", "wrap \(wrap)")
        }
    }

    /// Other space separators hang as U+0020 does, out of the fit and out of
    /// min-content; an ideographic space is one.
    func testOtherSpaceSeparatorsHang() {
        let w = width("hi hello") + 1
        XCTAssertEqual(lines(spec("hi hello\u{3000}x", wrap: 1), width: w), ["hi hello\u{3000}", "x"])
        XCTAssertEqual(engine.unbreakablePieces("hello\u{3000}x"), ["hello", "x"])
    }

    /// `overflow-wrap: anywhere` min-content subtracts trailing `breakRoom`
    /// (the next span's start padding kerned onto this grapheme) before adding
    /// this grapheme's own start padding.
    func testMinContentAnywhereDoesNotOvercountAdjacentInlineStartPadding() {
        var base = Run(text: "", size: 17, weight: 400, family: 0, italic: false, lineHeight: 20, letterSpacing: 0)
        var a = base; a.text = "A"; a.inlineStart = 20
        var b = base; b.text = "B"; b.inlineStart = 20
        var c = base; c.text = "CCCCCC"
        let s = Spec(runs: [a, b, c], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2)
        let expected = CSSLineBox.layoutWidth(max(width("A") + 20, max(width("B") + 20, width("C"))))
        XCTAssertEqual(engine.minContentWidth(s), expected, accuracy: 0.5,
                       "A's line counts only A's own 20px start padding, not B's trailing breakRoom too")

        // `A`'s own end padding stays on `A`'s line, while `B`'s start padding still moves to `B`'s line.
        a.inlineEnd = 10
        let withEnd = Spec(runs: [a, b, c], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2)
        let expectedWithEnd = CSSLineBox.layoutWidth(max(width("A") + 30, max(width("B") + 20, width("C"))))
        XCTAssertEqual(engine.minContentWidth(withEnd), expectedWithEnd, accuracy: 0.5,
                       "A keeps its own start+end padding (30px) without B's start padding (20px)")
        base.text = ""
        _ = base
    }

    /// Under `overflow-wrap: anywhere` a hanging space adds no advance to
    /// min-content, but the inline box edges beside it still count.
    func testMinContentAnywhereKeepsTheBoxEdgesBesideAHangingSpace() {
        var clonedEnd = Run(text: "  ", size: 17, weight: 400, family: 0, italic: false, lineHeight: 20, letterSpacing: 0)
        clonedEnd.inlineEnd = 40
        clonedEnd.cloneEdges = InlineCloneEdges(start: 0, end: 40)
        var s = Spec(runs: [clonedEnd], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), 40, accuracy: 0.5,
                       "pre-wrap two spaces with cloned 40px inline-end padding keeps 40px min-content")

        var clonedBoth = clonedEnd
        clonedBoth.inlineStart = 20
        clonedBoth.cloneEdges = InlineCloneEdges(start: 20, end: 40)
        s = Spec(runs: [clonedBoth], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), 60, accuracy: 0.5,
                       "cloned start (20) + end (40) padding over spaces keeps 60px min-content")

        var sliced = clonedBoth
        sliced.cloneEdges = InlineCloneEdges()
        s = Spec(runs: [sliced], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), 40, accuracy: 0.5,
                       "non-cloned start (20) + end (40) across two spaces yields max(20, 40) = 40px")

        let plain = Run(text: "  ", size: 17, weight: 400, family: 0, italic: false, lineHeight: 20, letterSpacing: 0)
        s = Spec(runs: [plain], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), 0, accuracy: 0.5, "unpadded hanging spaces keep 0 min-content")

        // A space at a run's end keeps that run's end room (30) and leaves the
        // next run's start room (10) to that run's line, `b`'s.
        var a = plain; a.text = "a "; a.inlineEnd = 30
        var b = plain; b.text = "b"; b.inlineStart = 10
        XCTAssertLessThan(width("b") + 10, 30)
        s = Spec(runs: [a, b], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), CSSLineBox.layoutWidth(30), accuracy: 0.5)
    }

    /// Under `overflow-wrap: anywhere` and `pre-wrap`, forced breaks have zero
    /// advance themselves, while inline box edges (including cloned break
    /// padding on empty lines) still count toward min-content.
    func testMinContentAnywhereCountsBoxEdgesOnForcedBreaks() {
        let base = Run(text: "", size: 17, weight: 400, family: 0, italic: false, lineHeight: 20, letterSpacing: 0)
        var x = base; x.text = "x"
        XCTAssertLessThan(width("x"), 20)

        var clonedEnd = base; clonedEnd.text = "\n\n"; clonedEnd.inlineEnd = 40
        clonedEnd.cloneEdges = InlineCloneEdges(start: 0, end: 40)
        var s = Spec(runs: [clonedEnd, x], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), 40, accuracy: 0.5,
                       "two newlines in a cloned 40px end-padded box reserve 40px, neither width(x) nor 80px")

        var clonedBoth = clonedEnd; clonedBoth.inlineStart = 20
        clonedBoth.cloneEdges = InlineCloneEdges(start: 20, end: 40)
        s = Spec(runs: [clonedBoth, x], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), 60, accuracy: 0.5,
                       "cloned start (20) + end (40) on empty lines reserves 60px")

        var crlf = clonedEnd; crlf.text = "\r\n\r\n"
        s = Spec(runs: [crlf, x], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), 40, accuracy: 0.5, "CRLF forced breaks behave the same")

        var sliced = base; sliced.text = "\n"; sliced.inlineEnd = 40
        var paddedX = x; paddedX.inlineStart = 10
        s = Spec(runs: [sliced, paddedX], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), 40, accuracy: 0.5,
                       "a forced break at a run's end keeps its own end room without the next run's start room")

        var plainBreaks = base; plainBreaks.text = "\n\nx"
        s = Spec(runs: [plainBreaks], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), CSSLineBox.layoutWidth(width("x")), accuracy: 0.5,
                       "unpadded forced breaks add zero advance")

        var indented = base; indented.text = "a\n"; indented.indent = 20; indented.continuationIndent = 20
        s = Spec(runs: [indented], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), CSSLineBox.layoutWidth(width("a") + 20), accuracy: 0.5,
                       "a trailing newline after text does not invent a continuation-indented line")

        // LB6 forbids breaking before a forced break, so a non-break grapheme or
        // hanging space before a run starting with a forced break keeps that run's
        // inline-start padding on its own line.
        var a = base; a.text = "a"
        var paddedBreak = base; paddedBreak.text = "\n"; paddedBreak.inlineStart = 40
        s = Spec(runs: [a, paddedBreak, x], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), CSSLineBox.layoutWidth(width("a") + 40), accuracy: 0.5,
                       "a non-break character keeps the following forced-break run's start padding")

        var space = base; space.text = " "
        s = Spec(runs: [space, paddedBreak, x], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), 40, accuracy: 0.5,
                       "a hanging space keeps the following forced-break run's start padding")

        var paddedCRLF = base; paddedCRLF.text = "\r\n"; paddedCRLF.inlineStart = 40
        s = Spec(runs: [a, paddedCRLF, x], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 2, whiteSpace: 1)
        XCTAssertEqual(engine.minContentWidth(s), CSSLineBox.layoutWidth(width("a") + 40), accuracy: 0.5,
                       "CRLF forced break keeps inline-start padding on the preceding character's line")
    }

    /// Under `overflow-wrap: normal`, an inline span containing only U+200B (or
    /// preceded by text or space) preserves its inline-start and cloned box
    /// edges in min-content, while an unpadded trailing space before U+200B
    /// still hangs.
    func testMinContentNormalPreservesInlineEdgesOnZeroWidthSpace() {
        let base = Run(text: "", size: 17, weight: 400, family: 0, italic: false, lineHeight: 20, letterSpacing: 0)

        var startOnly = base; startOnly.text = "\u{200B}"; startOnly.inlineStart = 40
        var s = Spec(runs: [startOnly], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0)
        XCTAssertEqual(engine.minContentWidth(s), 40, accuracy: 0.5,
                       "inline span containing only U+200B keeps its 40px start padding")

        var x = base; x.text = "x"
        s = Spec(runs: [startOnly, x], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0)
        XCTAssertEqual(engine.minContentWidth(s), 40, accuracy: 0.5,
                       "leading padded U+200B consumes first-line indent instead of leaking onto `x`")

        var cloned = startOnly; cloned.text = "\u{200B}x"; cloned.inlineStart = 20; cloned.cloneEdges = InlineCloneEdges(start: 20, end: 15)
        s = Spec(runs: [cloned], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0)
        XCTAssertEqual(engine.minContentWidth(s), 35, accuracy: 0.5,
                       "cloned break end on a U+200B-only piece stays counted with its start padding")

        var a = base; a.text = "a"
        var b = base; b.text = "b"
        s = Spec(runs: [a, startOnly, b], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0)
        XCTAssertEqual(engine.minContentWidth(s), CSSLineBox.layoutWidth(width("a") + 40), accuracy: 0.5,
                       "padded U+200B after `a` keeps its 40px start padding on `a`'s piece")

        // Unpadded space before U+200B still hangs (e.g. Markdown stub after space).
        var wordSpace = base; wordSpace.text = "word "
        var plainZWS = base; plainZWS.text = "\u{200B}"
        var next = base; next.text = "go"
        s = Spec(runs: [wordSpace, plainZWS, next], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0)
        XCTAssertEqual(engine.minContentWidth(s), CSSLineBox.layoutWidth(width("word")), accuracy: 0.5,
                       "unpadded trailing space before U+200B hangs out of min-content")

        // Padded U+200B after a space keeps its 40px start padding on its own piece (40 > width("word")).
        XCTAssertLessThan(width("word"), 40)
        s = Spec(runs: [wordSpace, startOnly, next], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0)
        XCTAssertEqual(engine.minContentWidth(s), 40, accuracy: 0.5,
                       "padded U+200B after a space preserves its 40px inline-start padding")
    }

    /// Finite-width layout preserves an edge-bearing U+200B span's start
    /// padding rather than folding it into the preceding line's hanging space.
    func testFiniteWidthPreservesStartPaddingOnZeroWidthSpaceSpan() {
        let base = Run(text: "", size: 17, weight: 400, family: 0, italic: false, lineHeight: 20, letterSpacing: 0)
        var wordSpace = base; wordSpace.text = "word "
        var paddedZWS = base; paddedZWS.text = "\u{200B}"; paddedZWS.inlineStart = 40
        var plainZWS = base; plainZWS.text = "\u{200B}"
        var next = base; next.text = "go"

        let wordW = width("word")
        let goW = width("go")
        XCTAssertLessThan(wordW, 40)

        // Width fits `word` (~37.8) and fits the 40pt padded span alone, but not `word` + 40pt.
        let s = Spec(runs: [wordSpace, paddedZWS, next], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0)
        let narrow = engine.paragraph(s, width: 45)
        XCTAssertEqual(lines(s, width: 45), ["word ", "\u{200B}", "go"],
                       "padded U+200B must wrap off line 1 when less than 40pt remains after `word`")
        XCTAssertEqual(narrow.width, 40, accuracy: 0.5, "line 2 keeps the 40pt start padding")

        // Width fits `40pt + go` (~59) on line 2, still less than `word + 40pt`.
        let medium = engine.paragraph(s, width: 65)
        XCTAssertEqual(lines(s, width: 65), ["word ", "\u{200B}go"])
        XCTAssertEqual(medium.width, CSSLineBox.layoutWidth(40 + goW), accuracy: 0.5)

        // Width fits `word ` + 40pt padding (~82.3) on line 1, wrapping `go` onto line 2;
        // line 1 keeps the 40pt padding instead of discarding it as trailing whitespace.
        let wide = engine.paragraph(s, width: 90)
        XCTAssertEqual(lines(s, width: 90), ["word \u{200B}", "go"])
        XCTAssertGreaterThan(wide.width, wordW + 40, "line 1 retains the 40pt padding before wrapping `go`")

        // A trailing space after the padded U+200B hangs, while the padded U+200B
        // and the space before it stay counted on line 1.
        var spaceAfter = base; spaceAfter.text = " "
        let spaced = Spec(runs: [wordSpace, paddedZWS, spaceAfter, next], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0)
        let spacedWide = engine.paragraph(spaced, width: 90)
        XCTAssertEqual(lines(spaced, width: 90), ["word \u{200B} ", "go"])
        XCTAssertEqual(spacedWide.width, wide.width, accuracy: 0.5, "space after padded U+200B hangs without dropping the 40pt padding")

        // Unpadded U+200B (e.g. Markdown stub after a space) still hangs with the space.
        let plain = Spec(runs: [wordSpace, plainZWS, next], align: 0, lineClamp: 0, color: [0, 0, 0, 255], overflowWrap: 0)
        XCTAssertEqual(lines(plain, width: 45), ["word \u{200B}", "go"])

        // Region worker agrees with `TextEngine.paragraph` for padded U+200B.
        #if os(macOS)
        let source = RegionTextSource.capture(s, engine: engine)
        let done = DispatchSemaphore(value: 0)
        var workerRanges: [NSRange] = []
        DispatchQueue(label: "overflow-wrap-zws-region").async {
            workerRanges = RegionWorkerLayout.shape(source, width: 45).lines.map {
                let r = CTLineGetStringRange($0)
                return NSRange(location: r.location, length: r.length)
            }
            done.signal()
        }
        done.wait()
        let ordinaryRanges = narrow.lines.map { let r = CTLineGetStringRange($0); return NSRange(location: r.location, length: r.length) }
        XCTAssertEqual(workerRanges, ordinaryRanges, "region worker breaks padded U+200B the same as paragraph layout")
        #endif
    }

    /// Alternating tabs and spaces are one forward pass, not a scan per opportunity.
    func testContentEndsAreLinear() {
        let text = String(repeating: "\t ", count: 20_000) as NSString
        let started = Date()
        let boundaries = engine.lineBoundaries(text, length: text.length)
        let (content, _) = TextEngine.breakEnds(text, boundaries: boundaries, length: text.length)
        XCTAssertEqual(content.count, boundaries.count)
        XCTAssertLessThan(Date().timeIntervalSince(started), 1)
    }

    func testHyphenationCacheAndMaxContentShrinkWrapPublish() {
        var first = spec("internationalization café antidisestablishmentarianism", wrap: 1)
        first.hyphens = 2; first.language = "en"
        var second = first
        first.hyphenateAuto()
        second.hyphenateAuto()
        XCTAssertEqual(first.runs[0].text, second.runs[0].text, "cached hyphenation matches first run")
        XCTAssertEqual(first.source.inserted, second.source.inserted)

        let painter = TextEngine(resolve: { _ in nil })
        let measuring = TextEngine(resolve: { _ in nil })
        painter.connect(measurer: measuring, answerBytes: 1 << 20)
        var plain = spec("Short chat bubble", wrap: 0)
        plain.strut = plain.runs[0]
        var req = ExactMeasureRequest()
        let utf8 = Array(plain.runs[0].text.utf8)
        let metrics = utf8.withUnsafeBufferPointer { buf -> ExactMetrics in
            var run = ExactTextRun()
            run.text = buf.baseAddress; run.len = buf.count
            run.font_size = 17; run.font_weight = 400; run.font_stretch = 100; run.has_line_height = 1; run.line_height = 20
            return withUnsafePointer(to: run) { ptr in
                req.runs = ptr; req.count = 1; req.strut = run; req.width = EXACT_MAX_CONTENT
                return measuring.measure(req)
            }
        }
        let published = painter.measuredBreaks(plain, width: CGFloat(metrics.width) + 2)
        XCTAssertNotNil(published, "maxContent publish satisfies greedy shrink-wrap width")
        XCTAssertEqual(published?.ranges.count, 1)
    }

    #if os(macOS)
    /// The region worker breaks as the ordinary paragraph does, forced
    /// breaks and emergency breaks included.
    func testRegionWorkerBreaksAsTheParagraphDoes() {
        for wrap in [0, 1, 2] {
            for text in ["Look " + url, "hi\n   world", "aa hello\r\nworld", "aa hello   \nworld", "Look " + String(repeating: "a", count: 60), "WWW\u{00AD}q", "hi WWW \u{00AD}q"] {
                var s = spec(text, wrap: wrap); s.whiteSpace = 1
                let source = RegionTextSource.capture(s, engine: engine)
                s.hyphenateAuto()
                for width: CGFloat in [50, 83.25, 200, 280] {
                    let ordinary = engine.paragraph(s, width: width).lines.map { CTLineGetStringRange($0) }
                    let done = DispatchSemaphore(value: 0)
                    var worker: [NSRange] = []
                    DispatchQueue(label: "overflow-wrap-region").async {
                        worker = RegionWorkerLayout.shape(source, width: width).lines.map { let r = CTLineGetStringRange($0); return NSRange(location: r.location, length: r.length) }
                        done.signal()
                    }
                    done.wait()
                    XCTAssertEqual(worker, ordinary.map { NSRange(location: $0.location, length: $0.length) }, "\(wrap) \(width) \(text)")
                }
            }
        }
    }
    #endif
}
